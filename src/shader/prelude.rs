//! Fledge source of the vector types and of each `shader_...` function the program needs. A function's name
//! says what it does, so this file writes it from the name alone: `shader_add_vec3_float` adds a float to
//! each lane of a vec3. The GPU backends read the same names (emit.rs).
use super::*;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

const L: [&str; 4] = ["x", "y", "z", "w"];

/// The Fledge type of a value of `g`, as a variable or parameter.
fn ft(g: &G) -> String {
    match g {
        G::V(S::U, 1) => "long".into(),
        g => g.name(),
    }
}
/// Lane `i` of the expression `e` of type `g`; a scalar is the same in every lane.
fn lane(e: &str, g: &G, i: usize) -> String {
    if g.is_scalar() {
        e.into()
    } else {
        format!("{e}.{}", L[i])
    }
}
fn lit(g: &G) -> String {
    let n = g.lanes() as usize;
    match g {
        G::M(_) => format!("mat{n} {{ {} }}", (0..n).map(|i| format!("{}: {{{i}}}", L[i])).collect::<Vec<_>>().join(", ")),
        _ => format!("{} {{ {} }}", g.name(), (0..n).map(|i| format!("{}: {{{i}}}", L[i])).collect::<Vec<_>>().join(", ")),
    }
}
/// A struct literal of `g` with these lanes or columns.
fn build(g: &G, parts: &[String]) -> String {
    let mut s = lit(g);
    for (i, p) in parts.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), p);
    }
    s
}
/// `e`, a scalar of kind `from`, as kind `to`.
fn conv(e: &str, from: S, to: S, more: &mut Vec<String>) -> String {
    match (from, to) {
        (S::F, S::F) | (S::I, S::I) | (S::U, S::U) | (S::B, S::B) => e.into(),
        (S::I | S::U, S::F) => format!("float({e})"),
        (S::F, S::I) => format!("int({e})"),
        (S::U, S::I) => format!("int(((({e}) + 2147483648) & 4294967295) - 2147483648)"),
        (S::F, S::U) => {
            more.push("shader_cvt_u32_float".into());
            format!("shader_cvt_u32_float({e})")
        }
        (S::I, S::U) => {
            more.push("shader_cvt_u32_int".into());
            format!("shader_cvt_u32_int({e})")
        }
        (S::B, t) => {
            let n = format!("shader_cvt_{}_bool", G::V(t, 1).name());
            more.push(n.clone());
            format!("{n}({e})")
        }
        (S::F, S::B) => format!("{e} != 0.0"),
        (_, S::B) => format!("{e} != 0"),
    }
}

/// Source of the prelude: all types, and the functions in `need` with those they call.
/// Without `bodies` (only the GPU backends follow) each function is only declared, with an empty body that the
/// checker skips, and the functions that the bodies call are left out.
pub fn source(need: &BTreeSet<String>, structs: &HashMap<String, Vec<(String, G)>>, bodies: bool) -> String {
    let mut out = String::new();
    for (p, t) in [("", "float"), ("i", "int"), ("u", "u32"), ("b", "bool")] {
        for n in 2..=4 {
            let fs: Vec<String> = L[..n].iter().map(|l| format!("{l}: {t}")).collect();
            let _ = writeln!(out, "struct {p}vec{n} {{ {} }}", fs.join(", "));
        }
    }
    for n in 2..=4 {
        let fs: Vec<String> = L[..n].iter().map(|l| format!("{l}: vec{n}")).collect();
        let _ = writeln!(out, "struct mat{n} {{ {} }}", fs.join(", "));
    }
    out.push_str("struct texture2d { w: int, h: int, data: [float] }\nstruct image2d { w: int, h: int, data: [float] }\nstruct sampler { linear: bool }\n");
    let mut todo: Vec<String> = need.iter().cloned().collect();
    let mut done = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !n.starts_with("shader_") || !done.insert(n.clone()) {
            continue;
        }
        let mut more = vec![];
        let f = func(&n, &mut more, structs);
        match f.find('{') {
            // the signature: all up to the `{` of the body (types have no braces)
            Some(i) if !bodies => {
                out.push_str(&f[..i]);
                out.push_str("{}");
            }
            // with the body, or an `extern fn` of C, which has none
            _ => {
                out.push_str(&f);
                todo.extend(more);
            }
        }
        out.push('\n');
    }
    out
}

fn tys(parts: &[&str]) -> Vec<G> {
    parts.iter().map(|p| G::builtin(p).unwrap_or_else(|| panic!("shader prelude: no type {p}"))).collect()
}

fn func(name: &str, more: &mut Vec<String>, structs: &HashMap<String, Vec<(String, G)>>) -> String {
    let rest = &name["shader_".len()..];
    if let Some(t) = rest.strip_prefix("copy_") {
        return copy(t, more, structs);
    }
    let parts: Vec<&str> = rest.split('_').collect();
    let sig = |ps: &[G], r: &G| {
        let names = ["a", "b", "c", "d"];
        let ps: Vec<String> = ps.iter().enumerate().map(|(i, g)| format!("{}: {}", names.get(i).map_or(format!("a{i}"), |s| s.to_string()), ft(g))).collect();
        format!("fn {name}({}){}", ps.join(", "), if *r == G::Void { String::new() } else { format!(" -> {}", ft(r)) })
    };
    let args = |n: usize| -> Vec<String> { (0..n).map(|i| ["a", "b", "c", "d"].get(i).map_or(format!("a{i}"), |s| s.to_string())).collect() };
    match parts[0] {
        "u32" => "fn shader_u32(a: long) -> long { return a & 4294967295 }".into(),
        "cvt" => {
            let (to, from) = (G::builtin(parts[1]).unwrap(), G::builtin(parts[2]).unwrap());
            let body = match (to.kind().unwrap(), from.kind().unwrap()) {
                (S::U, S::F) => "return long(a) & 4294967295".to_string(),
                (S::U, _) => "return long(a) & 4294967295".into(),
                (S::F, S::B) => "if a { return 1.0 }\n    return 0.0".into(),
                (_, S::B) => "if a { return 1 }\n    return 0".into(),
                (t, f) => format!("return {}", conv("a", f, t, more)),
            };
            format!("{} {{\n    {body}\n}}", sig(&[from], &to))
        }
        "add" | "sub" | "mul" | "div" | "rem" => {
            let ts = tys(&parts[1..]);
            let (a, b) = (&ts[0], &ts[1]);
            let op = match parts[0] {
                "add" => Op::Add,
                "sub" => Op::Sub,
                "mul" => Op::Mul,
                "div" => Op::Div,
                _ => Op::Rem,
            };
            let r = lower::vec_op(op, a, b).unwrap();
            let sym = lower::op_sym(op);
            let body = match (a, b) {
                (G::V(..), G::V(..)) => {
                    let n = r.lanes() as usize;
                    let wrap = r.kind() == Some(S::U) && matches!(op, Op::Add | Op::Sub | Op::Mul);
                    let ls: Vec<String> = (0..n)
                        .map(|i| {
                            let x = format!("{} {sym} {}", lane("a", a, i), lane("b", b, i));
                            if wrap {
                                format!("({x}) & 4294967295")
                            } else {
                                x
                            }
                        })
                        .collect();
                    build(&r, &ls)
                }
                (G::M(n), G::V(..)) if !b.is_scalar() => {
                    let n = *n as usize;
                    let ls: Vec<String> = (0..n).map(|r| (0..n).map(|c| format!("a.{}.{} * b.{}", L[c], L[r], L[c])).collect::<Vec<_>>().join(" + ")).collect();
                    build(&r, &ls)
                }
                (G::V(..), G::M(n)) if !a.is_scalar() => {
                    let n = *n as usize;
                    let ls: Vec<String> = (0..n).map(|c| (0..n).map(|r| format!("a.{} * b.{}.{}", L[r], L[c], L[r])).collect::<Vec<_>>().join(" + ")).collect();
                    build(&r, &ls)
                }
                _ => {
                    // matrices: column by column
                    let n = r.lanes() as usize;
                    let v = G::V(S::F, n as u8);
                    let cols: Vec<String> = (0..n)
                        .map(|c| match (a, b) {
                            (G::M(_), G::M(_)) if op == Op::Mul => {
                                more.push(format!("shader_mul_{}_{}", a.name(), v.name()));
                                format!("shader_mul_{}_{}(a, b.{})", a.name(), v.name(), L[c])
                            }
                            (G::M(_), G::M(_)) => {
                                let f = format!("shader_{}_{}_{}", parts[0], v.name(), v.name());
                                more.push(f.clone());
                                format!("{f}(a.{}, b.{})", L[c], L[c])
                            }
                            (G::M(_), _) => {
                                more.push(format!("shader_mul_{}_float", v.name()));
                                format!("shader_mul_{}_float(a.{}, b)", v.name(), L[c])
                            }
                            _ => {
                                more.push(format!("shader_mul_{}_float", v.name()));
                                format!("shader_mul_{}_float(b.{}, a)", v.name(), L[c])
                            }
                        })
                        .collect();
                    build(&r, &cols)
                }
            };
            format!("{} {{\n    return {body}\n}}", sig(&ts, &r))
        }
        "neg" => {
            let t = &tys(&parts[1..2])[0];
            let n = t.lanes() as usize;
            let ls: Vec<String> = (0..n)
                .map(|i| match t {
                    G::M(_) => {
                        let v = G::V(S::F, n as u8);
                        more.push(format!("shader_neg_{}", v.name()));
                        format!("shader_neg_{}(a.{})", v.name(), L[i])
                    }
                    _ => format!("-a.{}", L[i]),
                })
                .collect();
            format!("{} {{\n    return {}\n}}", sig(&[t.clone()], t), build(t, &ls))
        }
        "new" => {
            let r = G::builtin(parts[1]).unwrap();
            let ts = tys(&parts[2..]);
            let a = args(ts.len());
            let n = r.lanes() as usize;
            let body = match &r {
                G::M(_) => {
                    let v = G::V(S::F, n as u8);
                    let cols: Vec<String> = if ts.len() == n {
                        more.push(format!("shader_copy_{}", v.name()));
                        a.iter().map(|x| format!("shader_copy_{}({x})", v.name())).collect()
                    } else if ts.len() == 1 {
                        (0..n).map(|c| build(&v, &(0..n).map(|r| if r == c { "a".to_string() } else { "0.0".into() }).collect::<Vec<_>>())).collect()
                    } else {
                        (0..n).map(|c| build(&v, &(0..n).map(|r| a[c * n + r].clone()).collect::<Vec<_>>())).collect()
                    };
                    build(&r, &cols)
                }
                _ => {
                    let k = r.kind().unwrap();
                    let mut ls = vec![];
                    for (x, t) in a.iter().zip(&ts) {
                        for i in 0..t.lanes() as usize {
                            ls.push(conv(&lane(x, t, i), t.kind().unwrap(), k, more));
                        }
                    }
                    if ls.len() == 1 {
                        // a scalar for every lane, computed once
                        let one = ls[0].clone();
                        if one != "a" {
                            return format!("{} {{\n    let v = {one}\n    return {}\n}}", sig(&ts, &r), build(&r, &vec!["v".to_string(); n]));
                        }
                        ls = vec![one; n];
                    }
                    build(&r, &ls)
                }
            };
            format!("{} {{\n    return {body}\n}}", sig(&ts, &r))
        }
        "swz" => {
            let t = G::builtin(parts[1]).unwrap();
            let l = parts[2];
            let r = G::V(t.kind().unwrap(), l.len() as u8);
            let ls: Vec<String> = l.chars().map(|c| format!("a.{c}")).collect();
            format!("{} {{\n    return {}\n}}", sig(&[t], &r), if r.is_scalar() { ls[0].clone() } else { build(&r, &ls) })
        }
        "set" => {
            let t = G::builtin(parts[1]).unwrap();
            let l = parts[2];
            let v = G::V(t.kind().unwrap(), l.len() as u8);
            let st: Vec<String> = l.chars().enumerate().map(|(i, c)| format!("    a.{c} = b.{}", L[i])).collect();
            format!("{} {{\n{}\n}}", sig(&[t, v], &G::Void), st.join("\n"))
        }
        "assign" => {
            let t = G::builtin(parts[1]).unwrap();
            let n = t.lanes() as usize;
            let st: Vec<String> = (0..n)
                .map(|i| match &t {
                    G::M(_) => {
                        let v = G::V(S::F, n as u8);
                        more.push(format!("shader_assign_{}", v.name()));
                        format!("    shader_assign_{}(a.{}, b.{})", v.name(), L[i], L[i])
                    }
                    _ => format!("    a.{} = b.{}", L[i], L[i]),
                })
                .collect();
            format!("{} {{\n{}\n}}", sig(&[t.clone(), t], &G::Void), st.join("\n"))
        }
        "fill" => {
            let t = parts[1];
            more.push(format!("shader_copy_{t}"));
            format!("fn {name}(n: int, v: {t}) -> [{t}] {{\n    let out: [{t}] = []\n    for i in 0..n {{\n        push(out, shader_copy_{t}(v))\n    }}\n    return out\n}}")
        }
        "at" | "put" => {
            let t = G::builtin(parts[1]).unwrap();
            let n = t.lanes() as usize;
            let item = match &t {
                G::M(_) => G::V(S::F, n as u8),
                _ => G::V(t.kind().unwrap(), 1),
            };
            let mut s = String::new();
            for i in 0..n {
                let last = i + 1 == n;
                let val = if parts[0] == "at" {
                    if let G::M(_) = t {
                        more.push(format!("shader_copy_{}", item.name()));
                        format!("return shader_copy_{}(a.{})", item.name(), L[i])
                    } else {
                        format!("return a.{}", L[i])
                    }
                } else if let G::M(_) = t {
                    more.push(format!("shader_copy_{}", item.name()));
                    format!("a.{} = shader_copy_{}(c)", L[i], item.name())
                } else {
                    format!("a.{} = c", L[i])
                };
                if last {
                    let _ = writeln!(s, "    {val}");
                } else {
                    let _ = writeln!(s, "    if b == {i} {{\n        {val}\n{}    }}", if parts[0] == "put" { "        return\n" } else { "" });
                }
            }
            let ps = if parts[0] == "at" { vec![t.clone(), I1] } else { vec![t.clone(), I1, item.clone()] };
            let r = if parts[0] == "at" { item } else { G::Void };
            format!("{} {{\n{s}}}", sig(&ps, &r))
        }
        "fn" => builtin(name, parts[1], &tys(&parts[2..]), more),
        "mk" => match parts[1] {
            "texture2d" => "fn shader_mk_texture2d(w: int, h: int, data: [float]) -> texture2d {\n    return texture2d { w: w, h: h, data: data }\n}".into(),
            "image2d" => "fn shader_mk_image2d(w: int, h: int) -> image2d {\n    return image2d { w: w, h: h, data: array(w * h * 4, 0.0) }\n}".into(),
            _ => "fn shader_mk_sampler(linear: bool) -> sampler {\n    return sampler { linear: linear }\n}".into(),
        },
        "tex" => {
            let t = parts[2];
            match parts[1] {
                "load" => format!("fn {name}(t: {t}, c: ivec2) -> vec4 {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let i = (y * t.w + x) * 4\n    return vec4 {{ x: t.data[i], y: t.data[i + 1], z: t.data[i + 2], w: t.data[i + 3] }}\n}}"),
                "store" => format!("fn {name}(t: {t}, c: ivec2, v: vec4) {{\n    if c.x < 0 || c.y < 0 || c.x >= t.w || c.y >= t.h {{\n        return\n    }}\n    let i = (c.y * t.w + c.x) * 4\n    t.data[i] = v.x\n    t.data[i + 1] = v.y\n    t.data[i + 2] = v.z\n    t.data[i + 3] = v.w\n}}"),
                "size" => format!("fn {name}(t: {t}) -> ivec2 {{\n    return ivec2 {{ x: t.w, y: t.h }}\n}}"),
                _ => {
                    more.push("shader_tex_load_texture2d".into());
                    more.push("shader_fn_mix_vec4_vec4_float".into());
                    format!(
                        "fn {name}(t: texture2d, s: sampler, uv: vec2) -> vec4 {{
    if !s.linear {{
        return shader_tex_load_texture2d(t, ivec2 {{ x: int(floor(uv.x * float(t.w))), y: int(floor(uv.y * float(t.h))) }})
    }}
    let fx = uv.x * float(t.w) - 0.5
    let fy = uv.y * float(t.h) - 0.5
    let x0 = floor(fx)
    let y0 = floor(fy)
    let ax = fx - x0
    let ay = fy - y0
    let x = int(x0)
    let y = int(y0)
    let a = shader_tex_load_texture2d(t, ivec2 {{ x: x, y: y }})
    let b = shader_tex_load_texture2d(t, ivec2 {{ x: x + 1, y: y }})
    let c = shader_tex_load_texture2d(t, ivec2 {{ x: x, y: y + 1 }})
    let d = shader_tex_load_texture2d(t, ivec2 {{ x: x + 1, y: y + 1 }})
    return shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(a, b, ax), shader_fn_mix_vec4_vec4_float(c, d, ax), ay)
}}"
                    )
                }
            }
        }
        _ => panic!("shader prelude: unknown function {name}"),
    }
}

fn copy(t: &str, more: &mut Vec<String>, structs: &HashMap<String, Vec<(String, G)>>) -> String {
    let name = format!("shader_copy_{t}");
    let part = |e: String, g: &G, more: &mut Vec<String>| -> String {
        if g.is_value() || matches!(g, G::St(_)) {
            more.push(format!("shader_copy_{}", g.name()));
            format!("shader_copy_{}({e})", g.name())
        } else {
            e
        }
    };
    let body = match G::builtin(t) {
        Some(g @ G::V(..)) => build(&g, &(0..g.lanes() as usize).map(|i| format!("a.{}", L[i])).collect::<Vec<_>>()),
        Some(g @ G::M(n)) => {
            let v = G::V(S::F, n);
            build(&g, &(0..n as usize).map(|i| part(format!("a.{}", L[i]), &v, more)).collect::<Vec<_>>())
        }
        _ => {
            let fs = &structs[t];
            let inits: Vec<String> = fs.iter().map(|(f, g)| format!("{f}: {}", part(format!("a.{f}"), g, more))).collect();
            format!("{t} {{ {} }}", inits.join(", "))
        }
    };
    format!("fn {name}(a: {t}) -> {t} {{\n    return {body}\n}}")
}

/// C functions of the same name and meaning.
const FROM_C: &[&str] = &["sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "exp", "exp2", "log", "log2", "ceil", "round", "trunc", "pow", "atan2", "fma"];

/// A built-in function `f` of the argument types `ts`.
fn builtin(name: &str, f: &str, ts: &[G], more: &mut Vec<String>) -> String {
    let ps: Vec<String> = ts.iter().enumerate().map(|(i, g)| format!("{}: {}", ["a", "b", "c"][i], ft(g))).collect();
    let wide = ts.iter().max_by_key(|t| t.lanes()).unwrap().clone();
    let head = |r: &G| format!("fn {name}({}) -> {}", ps.join(", "), ft(r));
    let call = |name: &str, ts: &[G], args: &[String], more: &mut Vec<String>| -> String {
        let f = format!("shader_fn_{name}_{}", ts.iter().map(|t| t.name()).collect::<Vec<_>>().join("_"));
        more.push(f.clone());
        format!("{f}({})", args.join(", "))
    };
    let lanewise = lower::FUNCS.iter().find(|x| x.0 == f).is_some_and(|x| matches!(x.2, lower::Fk::Float | lower::Fk::Num)) || (f == "select" && !ts[2].is_scalar()) || (f == "select" && wide.is_vec());
    if lanewise && wide.is_vec() {
        // lane by lane, with the scalar function
        let n = wide.lanes() as usize;
        let sc: Vec<G> = ts.iter().map(|t| G::V(t.kind().unwrap(), 1)).collect();
        let ls: Vec<String> = (0..n)
            .map(|i| {
                let a: Vec<String> = ts.iter().enumerate().map(|(k, t)| lane(["a", "b", "c"][k], t, i)).collect();
                match f {
                    "sqrt" | "floor" | "abs" | "min" | "max" => format!("{f}({})", a.join(", ")),
                    _ => call(f, &sc, &a, more),
                }
            })
            .collect();
        let r = if f == "select" { ts[0].clone() } else { wide.with(ts[0].kind().unwrap()) };
        return format!("{} {{\n    return {}\n}}", head(&r), build(&r, &ls));
    }
    if FROM_C.contains(&f) {
        // a float is an f32, so sinf of C
        return format!("extern fn {name}({}) -> float = \"{f}f\"", ps.join(", "));
    }
    let t = &ts[0];
    let n = t.lanes() as usize;
    let vn = t.name();
    let body: String = match f {
        "inversesqrt" => "return 1.0 / sqrt(a)".into(),
        "fract" => "return a - floor(a)".into(),
        "radians" => "return a * 0.017453292519943295".into(),
        "degrees" => "return a * 57.29577951308232".into(),
        "saturate" => "return min(max(a, 0.0), 1.0)".into(),
        "sign" if *t == F1 => "if a > 0.0 {\n        return 1.0\n    }\n    if a < 0.0 {\n        return -1.0\n    }\n    return 0.0".into(),
        "sign" => "if a > 0 {\n        return 1\n    }\n    if a < 0 {\n        return -1\n    }\n    return 0".into(),
        "step" => "if b < a {\n        return 0.0\n    }\n    return 1.0".into(),
        "mix" => "return a + (b - a) * c".into(),
        "smoothstep" => "let t = min(max((c - a) / (b - a), 0.0), 1.0)\n    return t * t * (3.0 - 2.0 * t)".into(),
        "clamp" => "return min(max(a, b), c)".into(),
        "select" => "if c {\n        return b\n    }\n    return a".into(),
        "dot" => format!("return {}", (0..n).map(|i| format!("a.{} * b.{}", L[i], L[i])).collect::<Vec<_>>().join(" + ")),
        "length" if t.is_scalar() => "return abs(a)".into(),
        "length" => format!("return sqrt({})", call("dot", &[t.clone(), t.clone()], &["a".into(), "a".into()], more)),
        "distance" if t.is_scalar() => "return abs(a - b)".into(),
        "distance" => {
            more.push(format!("shader_sub_{vn}_{vn}"));
            format!("return {}", call("length", &[t.clone()], &[format!("shader_sub_{vn}_{vn}(a, b)")], more))
        }
        "normalize" if t.is_scalar() => "return shader_fn_sign_float(a)".to_string() + &{
            more.push("shader_fn_sign_float".into());
            String::new()
        },
        "normalize" => {
            more.push(format!("shader_mul_{vn}_float"));
            format!("return shader_mul_{vn}_float(a, 1.0 / {})", call("length", &[t.clone()], &["a".into()], more))
        }
        "cross" => "return vec3 { x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x }".into(),
        "reflect" => {
            more.push(format!("shader_sub_{vn}_{vn}"));
            more.push(format!("shader_mul_{vn}_float"));
            format!("return shader_sub_{vn}_{vn}(a, shader_mul_{vn}_float(b, 2.0 * {}))", call("dot", &[t.clone(), t.clone()], &["b".into(), "a".into()], more))
        }
        "refract" => {
            more.push(format!("shader_sub_{vn}_{vn}"));
            more.push(format!("shader_mul_{vn}_float"));
            let d = call("dot", &[t.clone(), t.clone()], &["b".into(), "a".into()], more);
            format!("let d = {d}\n    let k = 1.0 - c * c * (1.0 - d * d)\n    if k < 0.0 {{\n        return shader_mul_{vn}_float(a, 0.0)\n    }}\n    return shader_sub_{vn}_{vn}(shader_mul_{vn}_float(a, c), shader_mul_{vn}_float(b, c * d + sqrt(k)))")
        }
        "faceforward" => {
            more.push(format!("shader_neg_{vn}"));
            format!("if {} < 0.0 {{\n        return a\n    }}\n    return shader_neg_{vn}(a)", call("dot", &[t.clone(), t.clone()], &["c".into(), "b".into()], more))
        }
        "transpose" => {
            let v = G::V(S::F, n as u8);
            let cols: Vec<String> = (0..n).map(|c| build(&v, &(0..n).map(|r| format!("a.{}.{}", L[r], L[c])).collect::<Vec<_>>())).collect();
            format!("return {}", build(t, &cols))
        }
        "determinant" => {
            let all: Vec<usize> = (0..n).collect();
            format!("return {}", det(&all, &all))
        }
        _ => panic!("shader prelude: no function {name}"),
    };
    let r = match f {
        "dot" | "length" | "distance" | "determinant" => F1,
        _ => t.clone(),
    };
    format!("{} {{\n    {body}\n}}", head(&r))
}

/// Determinant of the columns `cs` and rows `rs` of `a`, by expansion along the first column.
fn det(cs: &[usize], rs: &[usize]) -> String {
    if cs.len() == 1 {
        return format!("a.{}.{}", L[cs[0]], L[rs[0]]);
    }
    let mut terms = vec![];
    for (k, &r) in rs.iter().enumerate() {
        let sub: Vec<usize> = rs.iter().copied().filter(|x| *x != r).collect();
        let sign = if k % 2 == 0 { "+" } else { "-" };
        terms.push(format!("{sign} a.{}.{} * ({})", L[cs[0]], L[r], det(&cs[1..], &sub)));
    }
    let s = terms.join(" ");
    s.strip_prefix("+ ").unwrap_or(&s).to_string()
}
