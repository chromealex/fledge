//! Fledge source of the vector types and of each `shader_...` function the program needs. A function's name
//! says what it does, so this file writes it from the name alone: `shader_add_vec3_float` adds a float to
//! each lane of a vec3. The GPU backends read the same names (emit.rs).
use super::*;
use crate::diag::Span;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

const L: [&str; 4] = ["x", "y", "z", "w"];

/// The Fledge type of a value of `g`, as a variable or parameter.
fn ft(g: &G) -> String {
    match g {
        G::V(S::U, 1) => "long".into(),
        G::V(S::L, 1) => "i128".into(),
        // an f16 is an f64 on the CPU, rounded by shader_hr
        G::V(S::H, 1) => "f64".into(),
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
/// A struct literal of `g` with these lanes or columns.
fn build(g: &G, parts: &[String]) -> String {
    let mut s = g.name();
    s.push_str(" { ");
    for i in 0..g.lanes() as usize {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(L[i]);
        s.push_str(": ");
        match parts.get(i) {
            Some(p) => s.push_str(p),
            None => s.push_str(&format!("{{{i}}}")),
        }
    }
    s.push_str(" }");
    s
}
/// `e`, a scalar of kind `from`, as kind `to`.
fn conv(e: &str, from: S, to: S, more: &mut Vec<String>) -> String {
    const M64: &str = "18446744073709551615";
    match (from, to) {
        (S::F, S::F) | (S::I, S::I) | (S::U, S::U) | (S::B, S::B) | (S::L, S::L) | (S::Q, S::Q) | (S::H, S::H) => e.into(),
        // f16: an f64 rounded by shader_hr
        (S::F | S::I | S::U | S::L | S::Q, S::H) => {
            more.push("shader_hr".into());
            format!("shader_hr(f64({e}))")
        }
        (S::H, S::F) => format!("f32({e})"),
        (S::H, S::I) => format!("int({e})"),
        (S::H, S::U) => {
            more.push("shader_cvt_u32_float".into());
            format!("shader_cvt_u32_float(f32({e}))")
        }
        (S::H, S::L) => format!("i128(long({e}))"),
        (S::H, S::Q) => format!("u64(long({e}))"),
        (S::H, S::B) => format!("{e} != 0.0"),
        // i64 is an i128 on the CPU, u64 a u64
        (S::I | S::U, S::L) => format!("i128({e})"),
        (S::F, S::L) => format!("i128(long({e}))"),
        (S::Q, S::L) => format!("((i128({e}) ^ 9223372036854775808) - 9223372036854775808)"),
        (S::L | S::Q, S::I) => format!("int(((i128({e}) + 2147483648) & 4294967295) - 2147483648)"),
        (S::L, S::U) => format!("long(i128({e}) & 4294967295)"),
        (S::Q, S::U) => format!("long({e} & 4294967295)"),
        (S::L | S::Q, S::F) => format!("f32({e})"),
        (S::L, S::Q) => format!("u64(i128({e}) & {M64})"),
        (S::I, S::Q) => format!("u64(i128({e}) & {M64})"),
        (S::U, S::Q) => format!("u64({e})"),
        (S::F, S::Q) => format!("u64(long({e}))"),
        (S::L | S::Q, S::B) => format!("{e} != 0"),
        (S::B, S::L | S::Q) => {
            let n = format!("shader_cvt_{}_bool", G::V(to, 1).name());
            more.push(n.clone());
            format!("{n}({e})")
        }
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
/// The function that copies a value of the type `g`. The key of a struct may have a `.` (`shapes.Body`).
pub fn copy_name(g: &G) -> String {
    format!("shader_copy_{}", g.name().replace('.', "__"))
}

/// The code of the prelude, and for each struct of `homes` that is copied a function for the file at its place.
pub fn source(need: &BTreeSet<String>, structs: &HashMap<String, Vec<(String, G)>>, homes: &HashMap<String, (String, Span)>, bodies: bool) -> Vec<(Option<Span>, String)> {
    let mut out = String::new();
    let mut apart = vec![];
    let copies: HashMap<String, &String> = structs.keys().map(|k| (copy_name(&G::St(k.clone())), k)).collect();
    for (p, t) in [("", "float"), ("i", "int"), ("u", "u32"), ("b", "bool")] {
        for n in 2..=4 {
            let fs: Vec<String> = L[..n].iter().map(|l| format!("{l}: {t}")).collect();
            let _ = writeln!(out, "struct {p}vec{n} {{ {} }}", fs.join(", "));
        }
    }
    for n in 2..=4 {
        let fs: Vec<String> = L[..n].iter().map(|l| format!("{l}: f64")).collect();
        let _ = writeln!(out, "struct half{n} {{ {} }}", fs.join(", "));
    }
    for n in 2..=4 {
        let fs: Vec<String> = L[..n].iter().map(|l| format!("{l}: vec{n}")).collect();
        let _ = writeln!(out, "struct mat{n} {{ {} }}", fs.join(", "));
    }
    out.push_str("struct texture2d { w: int, h: int, data: [float], levels: int }\nstruct texturecube { size: int, levels: int, data: [float] }\nstruct image2d { w: int, h: int, data: [float] }\nstruct sampler { linear: bool, repeat: bool }\n");
    out.push_str("struct texture2d_array { w: int, h: int, n: int, data: [float] }\nstruct texture3d { w: int, h: int, d: int, data: [float] }\nstruct depth2d { w: int, h: int, data: [float] }\nstruct depth2d_array { w: int, h: int, n: int, data: [float] }\nstruct sampler_cmp { linear: bool }\n");
    for (n, fs) in INDIRECT {
        let fs: Vec<String> = fs.iter().map(|(f, t)| format!("{f}: {t}")).collect();
        let _ = writeln!(out, "struct {n} {{ {} }}", fs.join(", "));
    }
    // ray tracing on the CPU: the triangles, three corners each, and a query that walks them in order
    out.push_str("struct acceleration_structure { v: [vec3] }\nstruct ray_query { a: acceleration_structure, o: vec3, d: vec3, tmin: float, tmax: float, flags: long, mask: long, i: int, done: bool, cand: ray_hit, hit: ray_hit }\n");
    // the address of a buffer: the array that is there, of u32 (1) or float (2), or none (0)
    out.push_str("struct buffer_address { k: int, words: [u32], reals: [float] }\n");
    // draws encoded by a compute shader: the arguments, and for each of 31 slots the offset of its buffer, -1 for none
    out.push_str("struct draw_commands { draws: [draw_indexed_args], vertex_offsets: [int], fragment_offsets: [int] }\n");
    let mut todo: Vec<String> = need.iter().cloned().collect();
    let mut done = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !n.starts_with("shader_") || !done.insert(n.clone()) {
            continue;
        }
        let mut more = vec![];
        if let Some(home) = copies.get(&n).and_then(|k| homes.get(*k)) {
            let f = copy(&n, copies[&n], &home.0, &mut more, structs);
            apart.push((Some(home.1), if bodies { f } else { format!("{}{{}}", &f[..f.find('{').unwrap()]) }));
            if bodies {
                todo.extend(more);
            }
            continue;
        }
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
    apart.insert(0, (None, out));
    apart
}

/// The types named by `parts`; a type may have a `_` in its name (texture2d_array).
fn tys(parts: &[&str]) -> Vec<G> {
    let mut out = vec![];
    let mut i = 0;
    while i < parts.len() {
        if let Some(g) = parts.get(i + 1).and_then(|q| G::builtin(&format!("{}_{q}", parts[i]))) {
            out.push(g);
            i += 2;
            continue;
        }
        out.push(G::builtin(parts[i]).unwrap_or_else(|| panic!("shader prelude: no type {}", parts[i])));
        i += 1;
    }
    out
}

fn func(name: &str, more: &mut Vec<String>, structs: &HashMap<String, Vec<(String, G)>>) -> String {
    let rest = &name["shader_".len()..];
    if let Some(d) = rest.strip_prefix("draw_") {
        return draw(name, d);
    }
    if let Some(t) = rest.strip_prefix("copy_") {
        return copy(name, t, t, more, structs);
    }
    let parts: Vec<&str> = rest.split('_').collect();
    let sig = |ps: &[G], r: &G| {
        let names = ["a", "b", "c", "d"];
        let ps: Vec<String> = ps.iter().enumerate().map(|(i, g)| format!("{}: {}", names.get(i).map_or(format!("a{i}"), |s| s.to_string()), ft(g))).collect();
        format!("fn {name}({}){}", ps.join(", "), if *r == G::Void { String::new() } else { format!(" -> {}", ft(r)) })
    };
    let args = |n: usize| -> Vec<String> { (0..n).map(|i| ["a", "b", "c", "d"].get(i).map_or(format!("a{i}"), |s| s.to_string())).collect() };
    if parts[0] == "tex" {
        if let Some(t) = tex_more(name, &parts, more) {
            return t;
        }
    }
    match parts[0] {
        "low" => {
            let t = G::builtin(parts[2]).unwrap();
            format!("{} {{\n    return a & {}\n}}", sig(std::slice::from_ref(&t), &t), parts[1])
        }
        "u32" => "fn shader_u32(a: long) -> long { return a & 4294967295 }".into(),
        "cvt" => {
            let (to, from) = (G::builtin(parts[1]).unwrap(), G::builtin(parts[2]).unwrap());
            let body = match (to.kind().unwrap(), from.kind().unwrap()) {
                (S::U, S::F) => "return long(a) & 4294967295".to_string(),
                (S::U, S::I | S::U) => "return long(a) & 4294967295".into(),
                (S::F | S::H, S::B) => "if a { return 1.0 }\n    return 0.0".into(),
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
                    let half = r.kind() == Some(S::H);
                    if half {
                        more.push("shader_hr".into());
                    }
                    let ls: Vec<String> = (0..n)
                        .map(|i| {
                            let x = format!("{} {sym} {}", lane("a", a, i), lane("b", b, i));
                            if wrap {
                                format!("({x}) & 4294967295")
                            } else if half {
                                format!("shader_hr({x})")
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
                    // a u32 is a long on the CPU
                    G::V(S::U, _) => format!("-a.{} & 4294967295", L[i]),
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
            // all lanes are read before the first is written: in `v.yx = v` both are one vector
            let read = l.chars().enumerate().skip(1).map(|(i, _)| format!("    let {0}{0} = b.{0}", L[i]));
            let write = l.chars().enumerate().map(|(i, c)| if i == 0 { format!("    a.{c} = b.x") } else { format!("    a.{c} = {0}{0}", L[i]) });
            let st: Vec<String> = read.chain(write).collect();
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
        // lane c of the column b
        "put" if parts[1] == "lane" => {
            let t = G::builtin(parts[2]).unwrap();
            let n = t.lanes() as usize;
            let put = format!("shader_put_vec{n}");
            more.push(put.clone());
            let s: String = (0..n)
                .map(|i| if i + 1 == n { format!("    {put}(a.{}, c, d)\n", L[i]) } else { format!("    if b == {i} {{\n        {put}(a.{}, c, d)\n        return\n    }}\n", L[i]) })
                .collect();
            format!("{} {{\n{s}}}", sig(&[t.clone(), I1, I1, F1], &G::Void))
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
            "acceleration" => "fn shader_mk_acceleration_structure(v: [vec3]) -> acceleration_structure {\n    return acceleration_structure { v: v }\n}".into(),
            "texturecube" => "fn shader_mk_texturecube(size: int, levels: int, data: [float]) -> texturecube {\n    return texturecube { size: size, levels: levels, data: data }\n}".into(),
            "image2d" => "fn shader_mk_image2d(w: int, h: int) -> image2d {\n    return image2d { w: w, h: h, data: array(w * h * 4, 0.0) }\n}".into(),
            "texture2d" if parts.get(2) == Some(&"array") => "fn shader_mk_texture2d_array(w: int, h: int, n: int, data: [float]) -> texture2d_array {\n    return texture2d_array { w: w, h: h, n: n, data: data }\n}".into(),
            "texture2d" => "fn shader_mk_texture2d(w: int, h: int, data: [float]) -> texture2d {\n    return texture2d { w: w, h: h, data: data, levels: 1 }\n}".into(),
            "texture2dmip" => "fn shader_mk_texture2dmip(w: int, h: int, levels: int, data: [float]) -> texture2d {\n    return texture2d { w: w, h: h, data: data, levels: levels }\n}".into(),
            "texture3d" => "fn shader_mk_texture3d(w: int, h: int, d: int, data: [float]) -> texture3d {\n    return texture3d { w: w, h: h, d: d, data: data }\n}".into(),
            "depth2d" if parts.get(2) == Some(&"array") => "fn shader_mk_depth2d_array(w: int, h: int, n: int, data: [float]) -> depth2d_array {\n    return depth2d_array { w: w, h: h, n: n, data: data }\n}".into(),
            "depth2d" => "fn shader_mk_depth2d(w: int, h: int, data: [float]) -> depth2d {\n    return depth2d { w: w, h: h, data: data }\n}".into(),
            "sampler" if parts.get(2) == Some(&"cmp") => "fn shader_mk_sampler_cmp(linear: bool) -> sampler_cmp {\n    return sampler_cmp { linear: linear }\n}".into(),
            _ => "fn shader_mk_sampler(linear: bool, repeat: bool) -> sampler {\n    return sampler { linear: linear, repeat: repeat }\n}".into(),
        },
        "addr" => match (parts[1], parts[2..].first().copied().unwrap_or("")) {
            ("new", "u32") => "fn shader_addr_new_u32(items: [u32]) -> buffer_address {\n    return buffer_address { k: 1, words: items, reals: [] }\n}".into(),
            ("new", "float") => "fn shader_addr_new_float(items: [float]) -> buffer_address {\n    return buffer_address { k: 2, words: [], reals: items }\n}".into(),
            ("new", _) => "fn shader_addr_new_none() -> buffer_address {\n    return buffer_address { k: 0, words: [], reals: [] }\n}".into(),
            ("null", _) => "fn shader_addr_null(a: buffer_address) -> bool {\n    return a.k == 0\n}".into(),
            ("u32", i) => {
                more.push("shader_x_bcu_float".into());
                format!("fn {name}(a: buffer_address, i: {}) -> long {{\n    if a.k == 2 {{\n        return shader_x_bcu_float(a.reals[i])\n    }}\n    return long(a.words[i])\n}}", if i == "u32" { "long" } else { "int" })
            }
            (_, i) => {
                more.push("shader_x_bcf_u32".into());
                format!("fn {name}(a: buffer_address, i: {}) -> float {{\n    if a.k == 1 {{\n        return shader_x_bcf_u32(long(a.words[i]))\n    }}\n    return a.reals[i]\n}}", if i == "u32" { "long" } else { "int" })
            }
        },
        "x" => intrinsic(name, parts[1], &tys(&parts[2..]), more),
        "rq" => {
            if parts[1] == "next" {
                more.push("shader_rq_tri".into());
            }
            match parts[1] {
                "new" => RQ_NEW.into(),
                "tri" => RQ_TRI.into(),
                "next" => RQ_NEXT.into(),
                "cand" => "fn shader_rq_cand(q: ray_query) -> ray_hit {\n    return q.cand\n}".into(),
                "hit" => "fn shader_rq_hit(q: ray_query) -> ray_hit {\n    return q.hit\n}".into(),
                "ok" => "fn shader_rq_ok(q: ray_query) {\n    q.hit = q.cand\n    if q.flags & 4 != 0 {\n        q.done = true\n    }\n}".into(),
                _ => "fn shader_rq_end(q: ray_query) {\n    q.done = true\n}".into(),
            }
        }
        "cubelevel" => {
            more.push("shader_fn_mix_vec4_vec4_float".into());
            format!("{CUBE_LEVEL}")
        }
        "hr" => HALF_R.into(),
        "i64" => "fn shader_i64(a: i128) -> i128 {\n    return ((a + 9223372036854775808) & 18446744073709551615) - 9223372036854775808\n}".into(),
        "rd" => "fn shader_rd_i64(a: long) -> i128 {\n    return i128(a)\n}".into(),
        "wr" => "fn shader_wr_i64(a: i128) -> long {\n    return long(a)\n}".into(),
        "px" => "fn shader_px(d: [float], i: int) -> vec4 {\n    return vec4 { x: d[i], y: d[i + 1], z: d[i + 2], w: d[i + 3] }\n}".into(),
        "wrap" => "fn shader_wrap(x: int, n: int, rep: bool) -> int {\n    if rep {\n        return (x % n + n) % n\n    }\n    return min(max(x, 0), n - 1)\n}".into(),
        "le" => "fn shader_le(r: float, d: float) -> float {\n    if r <= d {\n        return 1.0\n    }\n    return 0.0\n}".into(),
        "h" => {
            more.push("shader_hr".into());
            HALF.into()
        }
        "s2d" => {
            more.extend(["shader_px", "shader_wrap", "shader_fn_mix_vec4_vec4_float"].map(String::from));
            S2D.into()
        }
        "c2d" => {
            more.push("shader_le".into());
            C2D.into()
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

/// Functions of the texture types that came after texture2d and texturecube: `parts` of `name` are tex,
/// the function, then the type (with a `_` in some names) and the format of an image.
fn tex_more(name: &str, parts: &[&str], more: &mut Vec<String>) -> Option<String> {
    let f = parts[1];
    let rest = parts[2..].join("_");
    let (t, fmt) = match G::builtin(&rest) {
        Some(t) => (t, "rgba32float"),
        None => (G::builtin(parts[2])?, *parts.get(3)?),
    };
    let tn = t.name();
    let sig = |t: &G| match t {
        G::Cube => ("vec3", "", "uv"),
        G::Tex3 => ("vec3", "", "uv"),
        G::TexArr => ("vec2", ", l: int", "uv, l"),
        _ => ("vec2", "", "uv"),
    };
    Some(match (f, &t) {
        // one invocation has no neighbours, so the level is 0, or below it with a bias
        ("bias", _) => {
            let (v, l, a) = sig(&t);
            more.push(format!("shader_tex_sample_{tn}"));
            format!("fn {name}(t: {tn}, s: sampler, uv: {v}{l}, b: float) -> vec4 {{\n    return shader_tex_sample_{tn}(t, s, {a})\n}}")
        }
        ("grad", G::Tex) => {
            more.push("shader_x_lod_texture2d_sampler_vec2_float".into());
            more.push("shader_fn_log2_float".into());
            format!("fn {name}(t: {tn}, s: sampler, uv: vec2, dx: vec2, dy: vec2) -> vec4 {{
    let w = float(t.w)
    let h = float(t.h)
    let x = dx.x * dx.x * w * w + dx.y * dx.y * h * h
    let y = dy.x * dy.x * w * w + dy.y * dy.y * h * h
    let m = max(x, y)
    if m <= 1.0 {{
        return shader_x_lod_texture2d_sampler_vec2_float(t, s, uv, 0.0)
    }}
    return shader_x_lod_texture2d_sampler_vec2_float(t, s, uv, 0.5 * shader_fn_log2_float(m))
}}")
        }
        // these have one level on the CPU
        ("grad", _) => {
            let (v, l, a) = sig(&t);
            more.push(format!("shader_tex_sample_{tn}"));
            format!("fn {name}(t: {tn}, s: sampler, uv: {v}{l}, dx: {v}, dy: {v}) -> vec4 {{\n    return shader_tex_sample_{tn}(t, s, {a})\n}}")
        }
        ("sample", G::TexArr) => {
            more.push("shader_s2d".into());
            format!("fn {name}(t: {tn}, s: sampler, uv: vec2, l: int) -> vec4 {{\n    let k = min(max(l, 0), t.n - 1)\n    return shader_s2d(t.data, k * t.w * t.h * 4, t.w, t.h, s, uv)\n}}")
        }
        ("sample", G::Tex3) => {
            more.push("shader_px".into());
            more.push("shader_wrap".into());
            more.push("shader_fn_mix_vec4_vec4_float".into());
            S3D.replace("NAME", name)
        }
        ("cmp", G::Depth) => {
            more.push("shader_c2d".into());
            format!("fn {name}(t: {tn}, s: sampler_cmp, uv: vec2, r: float) -> float {{\n    return shader_c2d(t.data, 0, t.w, t.h, s.linear, uv, r)\n}}")
        }
        ("cmp", G::DepthArr) => {
            more.push("shader_c2d".into());
            format!("fn {name}(t: {tn}, s: sampler_cmp, uv: vec2, l: int, r: float) -> float {{\n    let k = min(max(l, 0), t.n - 1)\n    return shader_c2d(t.data, k * t.w * t.h, t.w, t.h, s.linear, uv, r)\n}}")
        }
        ("load", G::TexArr) => {
            more.push("shader_px".into());
            format!("fn {name}(t: {tn}, c: ivec2, l: int) -> vec4 {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let k = min(max(l, 0), t.n - 1)\n    return shader_px(t.data, ((k * t.h + y) * t.w + x) * 4)\n}}")
        }
        ("load", G::Tex3) => {
            more.push("shader_px".into());
            format!("fn {name}(t: {tn}, c: ivec3) -> vec4 {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let z = min(max(c.z, 0), t.d - 1)\n    return shader_px(t.data, ((z * t.h + y) * t.w + x) * 4)\n}}")
        }
        ("load", G::Depth) => format!("fn {name}(t: {tn}, c: ivec2) -> float {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    return t.data[y * t.w + x]\n}}"),
        ("load", G::DepthArr) => format!("fn {name}(t: {tn}, c: ivec2, l: int) -> float {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let k = min(max(l, 0), t.n - 1)\n    return t.data[(k * t.h + y) * t.w + x]\n}}"),
        ("size", G::Tex3) => format!("fn {name}(t: {tn}) -> ivec3 {{\n    return ivec3 {{ x: t.w, y: t.h, z: t.d }}\n}}"),
        ("size", G::TexArr | G::Depth | G::DepthArr) => format!("fn {name}(t: {tn}) -> ivec2 {{\n    return ivec2 {{ x: t.w, y: t.h }}\n}}"),
        ("layers", _) => format!("fn {name}(t: {tn}) -> int {{\n    return t.n\n}}"),
        ("store", G::Img) if fmt != "rgba32float" => {
            let (k, q, n) = format_of(fmt);
            if q == "h" {
                more.push("shader_h".into());
                more.push("shader_hr".into());
            }
            let vt = G::V(k, 4).name();
            let ls: Vec<String> = (0..4)
                .map(|i| {
                    let x = if k == S::F { format!("v.{}", L[i]) } else { format!("float(v.{})", L[i]) };
                    let x = match q {
                        "h" => format!("shader_h({x})"),
                        "unorm8" => format!("floor(min(max({x}, 0.0), 1.0) * 255.0 + 0.5) / 255.0"),
                        "snorm8" => format!("floor(min(max({x}, -1.0), 1.0) * 127.0 + 0.5) / 127.0"),
                        _ => x,
                    };
                    if i < n {
                        x
                    } else if i == 3 {
                        "1.0".into()
                    } else {
                        "0.0".into()
                    }
                })
                .collect();
            format!(
                "fn {name}(t: image2d, c: ivec2, v: {vt}) {{\n    if c.x < 0 || c.y < 0 || c.x >= t.w || c.y >= t.h {{\n        return\n    }}\n    let i = (c.y * t.w + c.x) * 4\n    t.data[i] = {}\n    t.data[i + 1] = {}\n    t.data[i + 2] = {}\n    t.data[i + 3] = {}\n}}",
                ls[0], ls[1], ls[2], ls[3]
            )
        }
        ("load", G::Img) if fmt != "rgba32float" => {
            let (k, _, _) = format_of(fmt);
            let vt = G::V(k, 4);
            let ls: Vec<String> = (0..4).map(|i| conv(&format!("t.data[i + {i}]"), S::F, k, more)).collect();
            format!("fn {name}(t: image2d, c: ivec2) -> {} {{\n    let x = min(max(c.x, 0), t.w - 1)\n    let y = min(max(c.y, 0), t.h - 1)\n    let i = (y * t.w + x) * 4\n    return {}\n}}", vt.name(), build(&vt, &ls))
        }
        _ => return None,
    })
}

/// Kind of the lanes of an image format, how a value is rounded when stored (f32, h: f16, unorm8, snorm8), and
/// how many lanes it keeps.
fn format_of(f: &str) -> (S, &'static str, usize) {
    let k = lower::FORMATS.iter().find(|x| x.0 == f).map_or(S::F, |x| x.1);
    let n = if f.starts_with("rgba") { 4 } else if f.starts_with("rg") { 2 } else { 1 };
    let q = if f.contains("16float") {
        "h"
    } else if f.contains("8unorm") {
        "unorm8"
    } else if f.contains("8snorm") {
        "snorm8"
    } else {
        "f32"
    };
    (k, q, n)
}

/// A float rounded to the nearest f16, ties to even, as a GPU stores it.
/// A ray query of the CPU: no hit yet.
const RQ_NEW: &str = "fn shader_rq_new(a: acceleration_structure, o: vec3, d: vec3, tmin: float, tmax: float, flags: long, mask: long) -> ray_query {
    let none = ray_hit { kind: 0, t: 0.0, instance_custom_index: 0, instance_index: 0, geometry_index: 0, primitive_index: 0, barycentrics: vec2 { x: 0.0, y: 0.0 }, front_face: false }
    return ray_query { a: a, o: o, d: d, tmin: tmin, tmax: tmax, flags: flags, mask: mask, i: 0, done: false, cand: none, hit: none }
}";
/// Triangle k against the ray, Moller-Trumbore: a hit of kind 1 between tmin and the nearest hit so far, else kind 0.
/// Front facing: clockwise as seen from the ray's origin, as in Vulkan, Direct3D and Metal.
const RQ_TRI: &str = "fn shader_rq_tri(q: ray_query, k: int) -> ray_hit {
    let a = q.a.v[k * 3]
    let b = q.a.v[k * 3 + 1]
    let c = q.a.v[k * 3 + 2]
    let none = ray_hit { kind: 0, t: 0.0, instance_custom_index: 0, instance_index: 0, geometry_index: 0, primitive_index: 0, barycentrics: vec2 { x: 0.0, y: 0.0 }, front_face: false }
    let e1x = b.x - a.x
    let e1y = b.y - a.y
    let e1z = b.z - a.z
    let e2x = c.x - a.x
    let e2y = c.y - a.y
    let e2z = c.z - a.z
    let px = q.d.y * e2z - q.d.z * e2y
    let py = q.d.z * e2x - q.d.x * e2z
    let pz = q.d.x * e2y - q.d.y * e2x
    let det = e1x * px + e1y * py + e1z * pz
    if abs(det) < 0.000000000001 {
        return none
    }
    let inv = 1.0 / det
    let sx = q.o.x - a.x
    let sy = q.o.y - a.y
    let sz = q.o.z - a.z
    let u = (sx * px + sy * py + sz * pz) * inv
    if u < 0.0 || u > 1.0 {
        return none
    }
    let qx = sy * e1z - sz * e1y
    let qy = sz * e1x - sx * e1z
    let qz = sx * e1y - sy * e1x
    let v = (q.d.x * qx + q.d.y * qy + q.d.z * qz) * inv
    if v < 0.0 || u + v > 1.0 {
        return none
    }
    let t = (e2x * qx + e2y * qy + e2z * qz) * inv
    var limit = q.tmax
    if q.hit.kind != 0 {
        limit = q.hit.t
    }
    if t < q.tmin || t > limit {
        return none
    }
    return ray_hit { kind: 1, t: t, instance_custom_index: 0, instance_index: 0, geometry_index: 0, primitive_index: k, barycentrics: vec2 { x: u, y: v }, front_face: det > 0.0 }
}";
/// The next candidate of a query on the CPU. The triangles are opaque: a hit is committed at once, unless the flags
/// make it not opaque (2); then it is a candidate for ray_confirm. Flags 4 (first hit), 16 and 32 (cull back and
/// front faces), 64 and 128 (cull opaque and not opaque) as in Vulkan; the instance mask is 255.
const RQ_NEXT: &str = "fn shader_rq_next(q: ray_query) -> bool {
    if q.done || q.mask & 255 == 0 {
        return false
    }
    let n = len(q.a.v) / 3
    while q.i < n {
        let k = q.i
        q.i += 1
        let h = shader_rq_tri(q, k)
        let opaque = q.flags & 2 == 0
        let culled = (h.front_face && q.flags & 32 != 0) || (!h.front_face && q.flags & 16 != 0) || (opaque && q.flags & 64 != 0) || (!opaque && q.flags & 128 != 0)
        if h.kind == 1 && !culled {
            if !opaque {
                q.cand = h
                return true
            }
            q.hit = h
            if q.flags & 4 != 0 {
                q.done = true
                return false
            }
        }
    }
    q.done = true
    return false
}";
const HALF: &str = "fn shader_h(a: float) -> float {
    return f32(shader_hr(f64(a)))
}";
/// The f16 nearest to `x`, ties to even, as an f64.
const HALF_R: &str = "fn shader_hr(x: f64) -> f64 {
    let ax = abs(x)
    if ax != ax || ax == 0.0 {
        return x
    }
    if ax >= 65520.0 {
        if x > 0.0 {
            return 1.0e300 * 1.0e300
        }
        return -1.0e300 * 1.0e300
    }
    var q = 5.960464477539063e-8
    var p = 6.103515625e-5
    while p * 2.0 <= ax {
        p = p * 2.0
    }
    if ax >= 6.103515625e-5 {
        q = p / 1024.0
    }
    let y = x / q
    let fl = floor(y)
    let d = y - fl
    var r = fl
    if d > 0.5 {
        r = fl + 1.0
    } else if d == 0.5 && fl - 2.0 * floor(fl / 2.0) != 0.0 {
        r = fl + 1.0
    }
    return r * q
}";

/// A linear or nearest sample of the 2D image of `w` by `h` pixels that starts at `base` in `d`.
const S2D: &str = "fn shader_s2d(d: [float], base: int, w: int, h: int, s: sampler, uv: vec2) -> vec4 {
    if !s.linear {
        let x = shader_wrap(int(floor(uv.x * float(w))), w, s.repeat)
        let y = shader_wrap(int(floor(uv.y * float(h))), h, s.repeat)
        return shader_px(d, base + (y * w + x) * 4)
    }
    let fx = uv.x * float(w) - 0.5
    let fy = uv.y * float(h) - 0.5
    let ax = fx - floor(fx)
    let ay = fy - floor(fy)
    let x0 = shader_wrap(int(floor(fx)), w, s.repeat)
    let x1 = shader_wrap(int(floor(fx)) + 1, w, s.repeat)
    let y0 = shader_wrap(int(floor(fy)), h, s.repeat)
    let y1 = shader_wrap(int(floor(fy)) + 1, h, s.repeat)
    let a = shader_px(d, base + (y0 * w + x0) * 4)
    let b = shader_px(d, base + (y0 * w + x1) * 4)
    let c = shader_px(d, base + (y1 * w + x0) * 4)
    let e = shader_px(d, base + (y1 * w + x1) * 4)
    return shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(a, b, ax), shader_fn_mix_vec4_vec4_float(c, e, ax), ay)
}";

/// A trilinear or nearest sample of a texture3d.
const S3D: &str = "fn NAME(t: texture3d, s: sampler, p: vec3) -> vec4 {
    if !s.linear {
        let x = shader_wrap(int(floor(p.x * float(t.w))), t.w, s.repeat)
        let y = shader_wrap(int(floor(p.y * float(t.h))), t.h, s.repeat)
        let z = shader_wrap(int(floor(p.z * float(t.d))), t.d, s.repeat)
        return shader_px(t.data, ((z * t.h + y) * t.w + x) * 4)
    }
    let fx = p.x * float(t.w) - 0.5
    let fy = p.y * float(t.h) - 0.5
    let fz = p.z * float(t.d) - 0.5
    let ax = fx - floor(fx)
    let ay = fy - floor(fy)
    let az = fz - floor(fz)
    let x0 = shader_wrap(int(floor(fx)), t.w, s.repeat)
    let x1 = shader_wrap(int(floor(fx)) + 1, t.w, s.repeat)
    let y0 = shader_wrap(int(floor(fy)), t.h, s.repeat)
    let y1 = shader_wrap(int(floor(fy)) + 1, t.h, s.repeat)
    let z0 = shader_wrap(int(floor(fz)), t.d, s.repeat)
    let z1 = shader_wrap(int(floor(fz)) + 1, t.d, s.repeat)
    let w = t.w
    let hw = t.h * t.w
    let c000 = shader_px(t.data, (z0 * hw + y0 * w + x0) * 4)
    let c100 = shader_px(t.data, (z0 * hw + y0 * w + x1) * 4)
    let c010 = shader_px(t.data, (z0 * hw + y1 * w + x0) * 4)
    let c110 = shader_px(t.data, (z0 * hw + y1 * w + x1) * 4)
    let c001 = shader_px(t.data, (z1 * hw + y0 * w + x0) * 4)
    let c101 = shader_px(t.data, (z1 * hw + y0 * w + x1) * 4)
    let c011 = shader_px(t.data, (z1 * hw + y1 * w + x0) * 4)
    let c111 = shader_px(t.data, (z1 * hw + y1 * w + x1) * 4)
    let lo = shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(c000, c100, ax), shader_fn_mix_vec4_vec4_float(c010, c110, ax), ay)
    let hi = shader_fn_mix_vec4_vec4_float(shader_fn_mix_vec4_vec4_float(c001, c101, ax), shader_fn_mix_vec4_vec4_float(c011, c111, ax), ay)
    return shader_fn_mix_vec4_vec4_float(lo, hi, az)
}";

/// A depth comparison (less-equal: 1.0 where r <= the depth) of the nearest pixel, or of the 4 nearest mixed.
const C2D: &str = "fn shader_c2d(d: [float], base: int, w: int, h: int, lin: bool, uv: vec2, r: float) -> float {
    if !lin {
        let x = min(max(int(floor(uv.x * float(w))), 0), w - 1)
        let y = min(max(int(floor(uv.y * float(h))), 0), h - 1)
        return shader_le(r, d[base + y * w + x])
    }
    let fx = uv.x * float(w) - 0.5
    let fy = uv.y * float(h) - 0.5
    let ax = fx - floor(fx)
    let ay = fy - floor(fy)
    let x0 = min(max(int(floor(fx)), 0), w - 1)
    let x1 = min(max(int(floor(fx)) + 1, 0), w - 1)
    let y0 = min(max(int(floor(fy)), 0), h - 1)
    let y1 = min(max(int(floor(fy)) + 1, 0), h - 1)
    let a = shader_le(r, d[base + y0 * w + x0])
    let b = shader_le(r, d[base + y0 * w + x1])
    let c = shader_le(r, d[base + y1 * w + x0])
    let e = shader_le(r, d[base + y1 * w + x1])
    let top = a + (b - a) * ax
    let bot = c + (e - c) * ax
    return top + (bot - top) * ay
}";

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
    let names = ["a", "b", "c", "d", "e"];
    let sig = |r: &G| {
        let ps: Vec<String> = ts.iter().enumerate().map(|(i, g)| format!("{}: {}", names[i], ft(g))).collect();
        format!("fn {name}({}){}", ps.join(", "), if *r == G::Void { String::new() } else { format!(" -> {}", ft(r)) })
    };
    let zero = |s: S| match s {
        S::F | S::H => "0.0",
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
    if op.starts_with("at") && !ts.is_empty() {
        return atomic(name, op, &ts[0]);
    }
    match op {
        "barrier" | "sbarrier" | "discard" => format!("fn {name}() {{
}}"),
        // the counts of a mesh shader: on the CPU the test reads the arrays it wrote
        "meshn" => format!("{} {{
}}", sig(&G::Void)),
        // one invocation has no neighbours: the change across pixels is 0
        d if lower::DERIV.contains(&d) => {
            let t = &ts[0];
            let z = if t.is_scalar() { "0.0".to_string() } else { build(t, &vec!["0.0".to_string(); t.lanes() as usize]) };
            format!("{} {{
    return {z}
}}", sig(t))
        }
        "lod" if ts[0] == G::TexArr => {
            let s = format!("shader_tex_sample_{}", ts[0].name());
            more.push(s.clone());
            format!("{} {{
    return {s}(a, b, c, d)
}}", sig(&G::V(S::F, 4)))
        }
        "lod" if ts[0] == G::Tex3 => {
            let s = format!("shader_tex_sample_{}", ts[0].name());
            more.push(s.clone());
            format!("{} {{
    return {s}(a, b, c)
}}", sig(&G::V(S::F, 4)))
        }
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
        _ => {
            more.push("shader_tex_sample_texture2d".into());
            more.push("shader_s2d".into());
            more.push("shader_fn_mix_vec4_vec4_float".into());
            format!(
                "{} {{
    if a.levels <= 1 || d <= 0.0 {{
        return shader_tex_sample_texture2d(a, b, c)
    }}
    var l = min(d, float(a.levels - 1))
    if !b.linear {{
        l = floor(l + 0.5)
    }}
    var base = 0
    var w = a.w
    var h = a.h
    for i in 0..int(floor(l)) {{
        base += w * h * 4
        w = max(w / 2, 1)
        h = max(h / 2, 1)
    }}
    let p = shader_s2d(a.data, base, w, h, b, c)
    let fr = l - floor(l)
    if fr == 0.0 {{
        return p
    }}
    return shader_fn_mix_vec4_vec4_float(p, shader_s2d(a.data, base + w * h * 4, max(w / 2, 1), max(h / 2, 1), b, c), fr)
}}",
                sig(&G::V(S::F, 4))
            )
        }
    }
}

/// An atomic operation `op` (lower::ATOMICS) on item `b` of the array `a` of `t`, on the CPU, where an
/// invocation runs alone.
fn atomic(name: &str, op: &str, t: &G) -> String {
    let (arr, v) = (format!("[{}]", t.name()), ft(t));
    let u = *t == U1;
    let wrap = |e: &str| if u { format!("({e}) & 4294967295") } else { e.to_string() };
    let new = |e: String| format!("fn {name}(a: {arr}, b: int, c: {v}) -> {v} {{\n    let n = {e}\n    a[b] = n\n    return n\n}}");
    match op {
        "atadd" => new(wrap("a[b] + c")),
        "atsub" => new(wrap("a[b] - c")),
        "atmin" => new("min(a[b], c)".into()),
        "atmax" => new("max(a[b], c)".into()),
        "atand" => new("a[b] & c".into()),
        "ator" => new("a[b] | c".into()),
        "atxor" => new("a[b] ^ c".into()),
        "atxchg" => format!("fn {name}(a: {arr}, b: int, c: {v}) -> {v} {{\n    let o = a[b]\n    a[b] = c\n    return o\n}}"),
        "atcas" => format!("fn {name}(a: {arr}, b: int, c: {v}, d: {v}) -> bool {{\n    if a[b] == c {{\n        a[b] = d\n        return true\n    }}\n    return false\n}}"),
        "atget" => format!("fn {name}(a: {arr}, b: int) -> {v} {{\n    return a[b]\n}}"),
        _ => format!("fn {name}(a: {arr}, b: int, c: {v}) {{\n    a[b] = c\n}}"),
    }
}

/// The bits of the f32 `a` as a u32 (a long below 2^32), in arithmetic that is exact in f64.
const FLOAT_BITS: &str = "    var x = f64(a)
    var s: long = 0
    if x < 0.0 || x == 0.0 && 1.0 / x < 0.0 {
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

/// `name` copies the type with the key `key`, which is called `t` in its file.
/// The functions of draw_commands on the CPU, which only note what was encoded.
fn draw(name: &str, d: &str) -> String {
    let none = "draw_indexed_args { index_count: 0, instance_count: 0, first_index: 0, base_vertex: 0, first_instance: 0 }";
    match d {
        "vertex" | "fragment" => {
            format!("fn {name}[T](c: draw_commands, i: long, b: [T], offset: long, slot: long) {{\n    assert slot >= 0 && slot < 31\n    assert offset >= 0\n    c.{d}_offsets[i * 31 + slot] = int(offset)\n}}")
        }
        "new" => format!("fn {name}(n: int) -> draw_commands {{\n    let draws: [draw_indexed_args] = []\n    for i in 0..n {{\n        push(draws, {none})\n    }}\n    return draw_commands {{ draws: draws, vertex_offsets: array(n * 31, -1), fragment_offsets: array(n * 31, -1) }}\n}}"),
        "reset" => format!("fn {name}(c: draw_commands, i: long) {{\n    c.draws[i] = {none}\n    for k in 0..31 {{\n        c.vertex_offsets[i * 31 + k] = -1\n        c.fragment_offsets[i * 31 + k] = -1\n    }}\n}}"),
        _ => format!("fn {name}(c: draw_commands, i: long, indices: [u32], count: long, instances: long, first: long, base: long, instance: long) {{\n    assert first + count <= len(indices)\n    c.draws[i] = draw_indexed_args {{ index_count: count, instance_count: instances, first_index: first, base_vertex: int(base), first_instance: instance }}\n}}"),
    }
}

fn copy(name: &str, key: &str, t: &str, more: &mut Vec<String>, structs: &HashMap<String, Vec<(String, G)>>) -> String {
    let part = |e: String, g: &G, more: &mut Vec<String>| -> String {
        if g.is_value() || matches!(g, G::St(_)) {
            more.push(copy_name(g));
            format!("{}({e})", copy_name(g))
        } else {
            e
        }
    };
    let body = match G::builtin(key) {
        Some(g @ G::V(..)) => build(&g, &(0..g.lanes() as usize).map(|i| format!("a.{}", L[i])).collect::<Vec<_>>()),
        Some(g @ G::M(n)) => {
            let v = G::V(S::F, n);
            build(&g, &(0..n as usize).map(|i| part(format!("a.{}", L[i]), &v, more)).collect::<Vec<_>>())
        }
        _ => {
            // a type that no file declares: the check of the program reports it where it stands
            let Some(fs) = structs.get(key) else { return format!("fn {name}(a: {t}) -> {t} {{\n    return a\n}}") };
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
                    "sqrt" if sc[0] == H1 => call(f, &sc, &a, more),
                    "sqrt" | "floor" | "abs" | "min" | "max" => format!("{f}({})", a.join(", ")),
                    _ => call(f, &sc, &a, more),
                }
            })
            .collect();
        let r = if f == "select" { ts[0].clone() } else { wide.with(ts[0].kind().unwrap()) };
        return format!("{} {{\n    return {}\n}}", head(&r), build(&r, &ls));
    }
    if FROM_C.contains(&f) && ts[0] == H1 {
        // an f16 is an f64 on the CPU: sin of C, rounded
        more.push("shader_hr".into());
        let a: Vec<&str> = ["a", "b", "c"][..ts.len()].to_vec();
        return format!("extern fn {name}_c({}) -> f64 = \"{f}\"\nfn {name}({}) -> f64 {{\n    return shader_hr({name}_c({}))\n}}", ps.join(", "), ps.join(", "), a.join(", "));
    }
    if FROM_C.contains(&f) {
        // a float is an f32, so sinf of C
        return format!("extern fn {name}({}) -> float = \"{f}f\"", ps.join(", "));
    }
    let t = &ts[0];
    let n = t.lanes() as usize;
    let vn = t.name();
    // the scalar of the lanes: float or f16
    let sn = G::V(t.kind().unwrap_or(S::F), 1).name();
    let half = t.kind() == Some(S::H);
    if half {
        more.push("shader_hr".into());
    }
    let body: String = match f {
        "sqrt" => "return sqrt(a)".into(),
        "inversesqrt" => "return 1.0 / sqrt(a)".into(),
        "fract" => "return a - floor(a)".into(),
        "radians" => "return a * 0.017453292519943295".into(),
        "degrees" => "return a * 57.29577951308232".into(),
        "saturate" => "return min(max(a, 0.0), 1.0)".into(),
        "sign" if *t == F1 || *t == H1 => "if a > 0.0 {\n        return 1.0\n    }\n    if a < 0.0 {\n        return -1.0\n    }\n    return 0.0".into(),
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
        "normalize" if t.is_scalar() => {
            more.push(format!("shader_fn_sign_{sn}"));
            format!("return shader_fn_sign_{sn}(a)")
        }
        "normalize" => {
            more.push(format!("shader_mul_{vn}_{sn}"));
            format!("return shader_mul_{vn}_{sn}(a, 1.0 / {})", call("length", &[t.clone()], &["a".into()], more))
        }
        "cross" => {
            let ls = ["a.y * b.z - a.z * b.y", "a.z * b.x - a.x * b.z", "a.x * b.y - a.y * b.x"].map(|x| if half { format!("shader_hr({x})") } else { x.to_string() });
            format!("return {}", build(t, &ls))
        }
        "reflect" => {
            more.push(format!("shader_sub_{vn}_{vn}"));
            more.push(format!("shader_mul_{vn}_{sn}"));
            format!("return shader_sub_{vn}_{vn}(a, shader_mul_{vn}_{sn}(b, 2.0 * {}))", call("dot", &[t.clone(), t.clone()], &["b".into(), "a".into()], more))
        }
        "refract" => {
            more.push(format!("shader_sub_{vn}_{vn}"));
            more.push(format!("shader_mul_{vn}_{sn}"));
            let d = call("dot", &[t.clone(), t.clone()], &["b".into(), "a".into()], more);
            format!("let d = {d}\n    let k = 1.0 - c * c * (1.0 - d * d)\n    if k < 0.0 {{\n        return shader_mul_{vn}_{sn}(a, 0.0)\n    }}\n    return shader_sub_{vn}_{vn}(shader_mul_{vn}_{sn}(a, c), shader_mul_{vn}_{sn}(b, c * d + sqrt(k)))")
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
        "dot" | "length" | "distance" | "determinant" => G::V(t.kind().unwrap_or(S::F), 1),
        _ => t.clone(),
    };
    // an f16 result is rounded as the GPU keeps it
    let body = if r == H1 {
        body.lines().map(|l| match l.trim_start().strip_prefix("return ") {
            Some(x) => format!("{}return shader_hr({x})", &l[..l.len() - l.trim_start().len()]),
            None => l.to_string(),
        }).collect::<Vec<_>>().join("\n")
    } else {
        body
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
