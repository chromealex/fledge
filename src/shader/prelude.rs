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
pub fn source(need: &BTreeSet<String>, structs: &HashMap<String, Vec<(String, G)>>) -> String {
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
    out.push_str("struct texture2d { w: int, h: int, data: [float] }\nstruct texturecube { size: int, levels: int, data: [float] }\nstruct image2d { w: int, h: int, data: [float] }\nstruct sampler { linear: bool, repeat: bool }\n");
    let mut todo: Vec<String> = need.iter().cloned().collect();
    let mut done = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !n.starts_with("shader_") || !done.insert(n.clone()) {
            continue;
        }
        let mut more = vec![];
        out.push_str(&func(&n, &mut more, structs));
        out.push('\n');
        todo.extend(more);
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
            "texturecube" => "fn shader_mk_texturecube(size: int, levels: int, data: [float]) -> texturecube {\n    return texturecube { size: size, levels: levels, data: data }\n}".into(),
            "image2d" => "fn shader_mk_image2d(w: int, h: int) -> image2d {\n    return image2d { w: w, h: h, data: array(w * h * 4, 0.0) }\n}".into(),
            _ => "fn shader_mk_sampler(linear: bool, repeat: bool) -> sampler {\n    return sampler { linear: linear, repeat: repeat }\n}".into(),
        },
        "x" => intrinsic(name, parts[1], &tys(&parts[2..]), more),
        "cubelevel" => {
            more.push("shader_fn_mix_vec4_vec4_float".into());
            format!("{CUBE_LEVEL}")
        }
        "tex" if parts[2] == "texturecube" => {
            more.push("shader_x_lod_texturecube_sampler_vec3_float".into());
            format!("fn {name}(t: texturecube, s: sampler, d: vec3) -> vec4 {{\n    return shader_x_lod_texturecube_sampler_vec3_float(t, s, d, 0.0)\n}}")
        }
        "tex" => {
            let t = parts[2];
            match parts[1] {
                "load" => format!("fn {name}(t: {t}, c: ivec2) -> vec4 {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let i = (y * t.w + x) * 4\n    return vec4 {{ x: t.data[i], y: t.data[i + 1], z: t.data[i + 2], w: t.data[i + 3] }}\n}}"),
                "store" => format!("fn {name}(t: {t}, c: ivec2, v: vec4) {{\n    if c.x < 0 || c.y < 0 || c.x >= t.w || c.y >= t.h {{\n        return\n    }}\n    let i = (c.y * t.w + c.x) * 4\n    t.data[i] = v.x\n    t.data[i + 1] = v.y\n    t.data[i + 2] = v.z\n    t.data[i + 3] = v.w\n}}"),
                "size" => format!("fn {name}(t: {t}) -> ivec2 {{\n    return ivec2 {{ x: t.w, y: t.h }}\n}}"),
                "sampleoff" => {
                    more.push("shader_tex_sample_texture2d".into());
                    format!("fn {name}(t: texture2d, s: sampler, uv: vec2, o: ivec2) -> vec4 {{\n    return shader_tex_sample_texture2d(t, s, vec2 {{ x: uv.x + float(o.x) / float(t.w), y: uv.y + float(o.y) / float(t.h) }})\n}}")
                }
                _ => {
                    more.push("shader_tex_load_texture2d".into());
                    more.push("shader_fn_mix_vec4_vec4_float".into());
                    format!(
                        "fn {name}(t: texture2d, s: sampler, uv: vec2) -> vec4 {{
    if !s.linear {{
        var x = int(floor(uv.x * float(t.w)))
        var y = int(floor(uv.y * float(t.h)))
        if s.repeat {{
            x = (x % t.w + t.w) % t.w
            y = (y % t.h + t.h) % t.h
        }}
        return shader_tex_load_texture2d(t, ivec2 {{ x: x, y: y }})
    }}
    let fx = uv.x * float(t.w) - 0.5
    let fy = uv.y * float(t.h) - 0.5
    let x0 = floor(fx)
    let y0 = floor(fy)
    let ax = fx - x0
    let ay = fy - y0
    var x = int(x0)
    var y = int(y0)
    var x1 = x + 1
    var y1 = y + 1
    if s.repeat {{
        x = (x % t.w + t.w) % t.w
        y = (y % t.h + t.h) % t.h
        x1 = (x1 % t.w + t.w) % t.w
        y1 = (y1 % t.h + t.h) % t.h
    }}
    let a = shader_tex_load_texture2d(t, ivec2 {{ x: x, y: y }})
    let b = shader_tex_load_texture2d(t, ivec2 {{ x: x1, y: y }})
    let c = shader_tex_load_texture2d(t, ivec2 {{ x: x, y: y1 }})
    let d = shader_tex_load_texture2d(t, ivec2 {{ x: x1, y: y1 }})
    return shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(a, b, ax), shader_fn_mix_vec4_vec4_float(c, d, ax), ay)
}}"
                    )
                }
            }
        }
        _ => panic!("shader prelude: unknown function {name}"),
    }
}

/// One mip level of a cube texture: the face of the direction, then a linear or nearest sample in it.
const CUBE_LEVEL: &str = "fn shader_cubelevel(t: texturecube, s: sampler, d: vec3, level: int) -> vec4 {
    let ax = abs(d.x)
    let ay = abs(d.y)
    let az = abs(d.z)
    var face = 0
    var sc: float = 0.0
    var tc: float = 0.0
    var ma: float = 0.0
    if az >= ax && az >= ay {
        ma = az
        tc = -d.y
        if d.z >= 0.0 {
            face = 4
            sc = d.x
        } else {
            face = 5
            sc = -d.x
        }
    } else if ay >= ax {
        ma = ay
        sc = d.x
        if d.y >= 0.0 {
            face = 2
            tc = d.z
        } else {
            face = 3
            tc = -d.z
        }
    } else {
        ma = ax
        tc = -d.y
        if d.x >= 0.0 {
            face = 0
            sc = -d.z
        } else {
            face = 1
            sc = d.z
        }
    }
    var base = 0
    var n = t.size
    for l in 0..level {
        base += 6 * n * n * 4
        n = max(n / 2, 1)
    }
    base += face * n * n * 4
    let u = (sc / ma + 1.0) * 0.5 * float(n)
    let v = (tc / ma + 1.0) * 0.5 * float(n)
    if !s.linear {
        let x = min(max(int(floor(u)), 0), n - 1)
        let y = min(max(int(floor(v)), 0), n - 1)
        let i = base + (y * n + x) * 4
        return vec4 { x: t.data[i], y: t.data[i + 1], z: t.data[i + 2], w: t.data[i + 3] }
    }
    let fx = u - 0.5
    let fy = v - 0.5
    let ax0 = fx - floor(fx)
    let ay0 = fy - floor(fy)
    let x0 = min(max(int(floor(fx)), 0), n - 1)
    let y0 = min(max(int(floor(fy)), 0), n - 1)
    let x1 = min(max(int(floor(fx)) + 1, 0), n - 1)
    let y1 = min(max(int(floor(fy)) + 1, 0), n - 1)
    let i00 = base + (y0 * n + x0) * 4
    let i10 = base + (y0 * n + x1) * 4
    let i01 = base + (y1 * n + x0) * 4
    let i11 = base + (y1 * n + x1) * 4
    let a = vec4 { x: t.data[i00], y: t.data[i00 + 1], z: t.data[i00 + 2], w: t.data[i00 + 3] }
    let b = vec4 { x: t.data[i10], y: t.data[i10 + 1], z: t.data[i10 + 2], w: t.data[i10 + 3] }
    let c = vec4 { x: t.data[i01], y: t.data[i01 + 1], z: t.data[i01 + 2], w: t.data[i01 + 3] }
    let e = vec4 { x: t.data[i11], y: t.data[i11 + 1], z: t.data[i11 + 2], w: t.data[i11 + 3] }
    return shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(a, b, ax0), shader_fn_mix_vec4_vec4_float(c, e, ax0), ay0)
}";

/// The CPU side of the functions of the GPU (lower::INTR). An invocation runs alone there: a barrier does
/// nothing and a subgroup is that one invocation.
fn intrinsic(name: &str, op: &str, ts: &[G], more: &mut Vec<String>) -> String {
    let names = ["a", "b", "c", "d"];
    let sig = |r: &G| {
        let ps: Vec<String> = ts.iter().enumerate().map(|(i, g)| format!("{}: {}", names[i], ft(g))).collect();
        format!("fn {name}({}){}", ps.join(", "), if *r == G::Void { String::new() } else { format!(" -> {}", ft(r)) })
    };
    let zero = |s: S| match s {
        S::F => "0.0",
        _ => "0",
    };
    // a vector: the scalar function of the same name on each lane
    let lanes = |to: S, more: &mut Vec<String>| -> String {
        let t = &ts[0];
        let one = format!("shader_x_{op}_{}", G::V(t.kind().unwrap(), 1).name());
        more.push(one.clone());
        let r = t.with(to);
        let ls: Vec<String> = (0..t.lanes() as usize).map(|i| format!("{one}(a.{})", L[i])).collect();
        format!("{} {{
    return {}
}}", sig(&r), build(&r, &ls))
    };
    match op {
        "barrier" | "sbarrier" => format!("fn {name}() {{
}}"),
        "sgexcl" => {
            let t = &ts[0];
            let z = zero(t.kind().unwrap()).to_string();
            let v = if t.is_scalar() { z } else { build(t, &vec![z; t.lanes() as usize]) };
            format!("{} {{
    return {v}
}}", sig(t))
        }
        "sgadd" | "sgincl" | "sgmin" | "sgmax" | "sgshuffle" | "sgbcast" => {
            let t = &ts[0];
            let v = if t.is_scalar() {
                "a".to_string()
            } else {
                more.push(format!("shader_copy_{}", t.name()));
                format!("shader_copy_{}(a)", t.name())
            };
            format!("{} {{
    return {v}
}}", sig(t))
        }
        "bcf" | "bcu" | "bci" | "popc" | "clz" | "ctz" | "rev" if ts[0].is_vec() => {
            let to = match op {
                "bcf" => S::F,
                "bcu" => S::U,
                "bci" => S::I,
                _ => ts[0].kind().unwrap(),
            };
            lanes(to, more)
        }
        "bcu" => match ts[0].kind().unwrap() {
            S::F => format!("{} {{
{FLOAT_BITS}
}}", sig(&U1)),
            _ => format!("{} {{
    return {}
}}", sig(&U1), conv("a", S::I, S::U, more)),
        },
        "bci" => match ts[0].kind().unwrap() {
            S::F => {
                more.push("shader_x_bcu_float".into());
                format!("{} {{
    return {}
}}", sig(&I1), conv("shader_x_bcu_float(a)", S::U, S::I, more))
            }
            _ => format!("{} {{
    return {}
}}", sig(&I1), conv("a", S::U, S::I, more)),
        },
        "bcf" => match ts[0].kind().unwrap() {
            S::U => format!("{} {{
{BITS_FLOAT}
}}", sig(&F1)),
            _ => {
                more.push("shader_x_bcf_u32".into());
                format!("{} {{
    return shader_x_bcf_u32({})
}}", sig(&F1), conv("a", S::I, S::U, more))
            }
        },
        "popc" | "clz" | "ctz" | "rev" => {
            let t = &ts[0];
            if t.kind() == Some(S::I) {
                let u = format!("shader_x_{op}_u32");
                more.push(u.clone());
                let inner = format!("{u}({})", conv("a", S::I, S::U, more));
                return format!("{} {{
    return {}
}}", sig(t), conv(&inner, S::U, S::I, more));
            }
            let body = match op {
                "popc" => "    var n: long = 0
    var x = a
    while x > 0 {
        n += x & 1
        x = x >> 1
    }
    return n",
                "clz" => "    var n: long = 32
    var x = a
    while x > 0 {
        n -= 1
        x = x >> 1
    }
    return n",
                "ctz" => "    if a == 0 {
        return 32
    }
    var n: long = 0
    var x = a
    while (x & 1) == 0 {
        n += 1
        x = x >> 1
    }
    return n",
                _ => "    var r: long = 0
    var x = a
    for i in 0..32 {
        r = (r << 1) | (x & 1)
        x = x >> 1
    }
    return r",
            };
            format!("{} {{
{body}
}}", sig(t))
        }
        "gather" => {
            more.push("shader_tex_load_texture2d".into());
            more.push("shader_at_vec4".into());
            format!(
                "{} {{
    let x = int(floor(c.x * float(a.w) - 0.5))
    let y = int(floor(c.y * float(a.h) - 0.5))
    let p = shader_tex_load_texture2d(a, ivec2 {{ x: x, y: y + 1 }})
    let q = shader_tex_load_texture2d(a, ivec2 {{ x: x + 1, y: y + 1 }})
    let r = shader_tex_load_texture2d(a, ivec2 {{ x: x + 1, y: y }})
    let s = shader_tex_load_texture2d(a, ivec2 {{ x: x, y: y }})
    return vec4 {{ x: shader_at_vec4(p, d), y: shader_at_vec4(q, d), z: shader_at_vec4(r, d), w: shader_at_vec4(s, d) }}
}}",
                sig(&G::V(S::F, 4))
            )
        }
        "lod" if ts[0] == G::Cube => {
            more.push("shader_cubelevel".into());
            more.push("shader_fn_mix_vec4_vec4_float".into());
            format!(
                "{} {{
    let l = min(max(d, 0.0), float(a.levels - 1))
    let l0 = int(floor(l))
    let fr = l - floor(l)
    let p = shader_cubelevel(a, b, c, l0)
    if fr == 0.0 || !b.linear {{
        return p
    }}
    return shader_fn_mix_vec4_vec4_float(p, shader_cubelevel(a, b, c, min(l0 + 1, a.levels - 1)), fr)
}}",
                sig(&G::V(S::F, 4))
            )
        }
        // a texture2d of the CPU has one level
        _ => {
            more.push("shader_tex_sample_texture2d".into());
            format!("{} {{
    return shader_tex_sample_texture2d(a, b, c)
}}", sig(&G::V(S::F, 4)))
        }
    }
}

/// The bits of the f32 `a` as a u32 (a long below 2^32), in arithmetic that is exact in f64.
const FLOAT_BITS: &str = "    var x = f64(a)
    var s: long = 0
    if x < 0.0 {
        s = 2147483648
        x = -x
    }
    if x == 0.0 {
        return s
    }
    if x != x {
        return 2143289344
    }
    if x > 3.4028235677973366e38 {
        return s | 2139095040
    }
    var p = 1.1754943508222875e-38
    if x < p {
        return s | long(x / 1.401298464324817e-45 + 0.5)
    }
    var e: long = 1
    while p * 2.0 <= x {
        p = p * 2.0
        e += 1
    }
    return s | (e << 23) | long((x / p - 1.0) * 8388608.0 + 0.5)";

/// The f32 of the bits `a`.
const BITS_FLOAT: &str = "    let e = (a >> 23) & 255
    let m = a & 8388607
    var v = 0.0
    if e == 255 {
        v = 1.0e300 * 1.0e300
        if m != 0 {
            v = v - v
        }
    } else if e == 0 {
        v = f64(m) * 1.401298464324817e-45
    } else {
        v = 1.0 + f64(m) / 8388608.0
        var k: long = 127
        while k < e {
            v = v * 2.0
            k += 1
        }
        while k > e {
            v = v * 0.5
            k -= 1
        }
    }
    if (a >> 31) & 1 == 1 {
        v = -v
    }
    return f32(v)";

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
