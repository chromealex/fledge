//! Layout of structs in GPU buffers. Fledge asks for one layout that every target reads the same way: each
//! field starts at a multiple of its alignment, with no gaps the GPU would add by itself. Then std140
//! (uniforms of SPIR-V and WGSL), std430 (storage), HLSL constant buffers and Metal agree, and the CPU side
//! can write the bytes field after field. A struct that breaks this gets an error with padding fields to add.
use super::*;
use crate::diag::{Diag, Span};
use std::collections::{HashMap, HashSet};

/// Size and alignment of `g` in a buffer, in bytes; Err for what a buffer cannot hold.
pub fn size_align(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> Result<(u32, u32), String> {
    Ok(match g {
        G::V(S::B, _) => return Err("a bool cannot be in a GPU buffer; use an int, 0 or 1".into()),
        G::V(S::L | S::Q, 1) | G::Addr => (8, 8),
        // f16: as WGSL's vec3<f16>, size 6 and alignment 8 (packed_half3 in Metal)
        G::V(S::H, 1) => (2, 2),
        G::V(S::H, 2) => (4, 4),
        G::V(S::H, 3) => (6, 8),
        G::V(S::H, _) => (8, 8),
        G::V(_, 1) => (4, 4),
        G::V(_, 2) => (8, 8),
        G::V(_, 3) => (12, 16),
        G::V(_, _) => (16, 16),
        G::M(2) => return Err("a mat2 has a different layout in uniforms of each target; use a vec4".into()),
        G::M(3) => (48, 16),
        G::M(_) => (64, 16),
        // the item is checked by `check`, which knows whether the buffer is a uniform
        G::Arr(t, n) => {
            let (size, align) = size_align(t, structs)?;
            let all = size as u64 * *n as u64;
            (u32::try_from(all).ok().filter(|b| *b < 1 << 31).ok_or_else(|| format!("{} is {all} bytes, more than a buffer holds", g.name()))?, align)
        }
        G::St(n) => {
            let mut size: u32 = 0;
            for (_, f) in &structs[n] {
                let (s, a) = size_align(f, structs)?;
                size = size.div_ceil(a) * a + s;
            }
            (size, 16)
        }
        _ => return Err(format!("a {} cannot be in a GPU buffer", g.name())),
    })
}

/// The type of the field at `sp`: `g`, or with a length if it is written `[T; N]`.
pub fn fixed(p: &Prog, sp: Span, g: G) -> G {
    let n = p.attrs.iter().find(|a| a.name == FIXED && a.on == sp).and_then(|a| a.args[0].parse().ok());
    match (g, n) {
        (G::Buf(t), Some(n)) => G::Arr(t, n),
        (g, _) => g,
    }
}

/// Gives each `[T; N]` its N as a number, and checks where they stand. Before the types of fields are read.
pub fn resolve_lengths(p: &mut Prog, file_of: &dyn Fn(usize) -> usize) -> Vec<Diag> {
    let mut errs = vec![];
    for a in p.attrs.iter_mut().filter(|a| a.name == FIXED) {
        let text = a.args[0].clone();
        let n: Option<i128> = text.parse().ok().or_else(|| {
            let c = p.consts.iter().find(|c| c.name == text && file_of(c.sp.s) == file_of(a.sp.s))?;
            if let EK::Int(v) = c.val.k { Some(v) } else { None }
        });
        // 2^28 items of 16 bytes do not overflow a u32
        match n {
            Some(n) if (1..1 << 24).contains(&n) => a.args[0] = n.to_string(),
            Some(n) => errs.push(Diag::new("FDG0014", a.sp, format!("the length of [T; N] is from 1 to {}, not {n}", (1 << 24) - 1))),
            None => errs.push(Diag::new("FDG0014", a.sp, format!("the length of [T; N] is a number or a constant of this file that is one, such as const N = 8; `{text}` is not"))),
        }
    }
    errs
}

/// A field that holds its own struct again (`struct Node { next: Node }`, also through other structs) gets no GPU type:
/// the functions here follow the fields to their end. Gives those fields: the key of the struct, and which one.
pub fn no_loops(structs: &mut HashMap<String, Vec<(String, G)>>) -> Vec<(String, usize)> {
    let loops = |a: &str, g: &G| {
        let (mut todo, mut seen) = (vec![inner(g)], HashSet::new());
        while let Some(n) = todo.pop() {
            let Some(n) = n else { continue };
            if n == a {
                return true;
            }
            if seen.insert(n) {
                todo.extend(structs.get(n).into_iter().flatten().map(|f| inner(&f.1)));
            }
        }
        false
    };
    let found: Vec<(String, usize)> = structs.iter().flat_map(|(n, fs)| fs.iter().enumerate().filter(|(_, f)| loops(n, &f.1)).map(|(k, _)| (n.clone(), k))).collect();
    for (n, k) in &found {
        if let Some(fs) = structs.get_mut(n) {
            fs[*k].1 = G::Other;
        }
    }
    found
}
/// The struct that a value of type `g` is or has in it as an array of fixed length.
fn inner(g: &G) -> Option<&String> {
    match g {
        G::St(n) => Some(n),
        G::Arr(t, _) => inner(t),
        _ => None,
    }
}
/// `g`, the type of a parameter or of the result of an entry point, with all structs inside it.
pub fn inside(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> HashSet<String> {
    let item = if let G::Buf(t) = g { t } else { g };
    let (mut todo, mut seen) = (vec![inner(item)], HashSet::new());
    while let Some(n) = todo.pop() {
        let Some(n) = n else { continue };
        if seen.insert(n.clone()) {
            todo.extend(structs.get(n).into_iter().flatten().map(|f| inner(&f.1)));
        }
    }
    seen
}

/// The arrays of fixed length in a value of type `g`, as paths of field names, with their lengths.
pub fn lengths(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> Vec<(Vec<String>, u32)> {
    let mut out = vec![];
    if let G::St(s) = g {
        for (n, f) in structs.get(s).into_iter().flatten() {
            if let G::Arr(_, len) = f {
                out.push((vec![n.clone()], *len));
            }
            out.extend(lengths(f, structs).into_iter().map(|(mut path, len)| {
                path.insert(0, n.clone());
                (path, len)
            }));
        }
    }
    out
}

/// Bytes from one item of `[T; N]` to the next, or why they differ between targets. `uniform`: in a uniform
/// buffer, where std140 and WGSL start each item at a multiple of 16.
fn stride(t: &G, uniform: bool, structs: &HashMap<String, Vec<(String, G)>>) -> Result<u32, String> {
    if matches!(t, G::Arr(..) | G::Buf(_)) || !lengths(t, structs).is_empty() {
        return Err("an array of arrays cannot be in a GPU buffer; make it one array and compute the index, as i*W+j".into());
    }
    let (size, align) = size_align(t, structs)?;
    let kind = t.kind().unwrap_or(S::F);
    // how many of the items fit into a vec4
    let per = if t.lanes() < 3 { 4 / t.lanes().max(1) } else { 1 };
    if uniform && size % 16 != 0 && !matches!(t, G::St(_)) {
        return Err(format!("in a uniform buffer an item is a multiple of 16 bytes, but a {} is {size}; write [{}; {}] and take the lanes apart, or use a storage buffer", t.name(), G::V(kind, 4).name(), if per == 1 { "N".into() } else { format!("N/{per}") }));
    }
    if size % align != 0 && !matches!(t, G::St(_)) {
        return Err(format!("an item of [{}] takes {} bytes on the GPU and {size} on the CPU; use [{}]", t.name(), size.div_ceil(align) * align, G::V(kind, 4).name()));
    }
    Ok(size)
}

/// Structs used as uniforms or in storage buffers, with the structs inside them.
pub fn buffer_structs(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool) -> HashSet<String> {
    structs_in(p, structs, lowered, true)
}
/// The same; without `storage`, only those used in uniform buffers.
fn structs_in(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool, storage: bool) -> HashSet<String> {
    let mut out = HashSet::new();
    fn add(n: &str, structs: &HashMap<String, Vec<(String, G)>>, out: &mut HashSet<String>) {
        if out.insert(n.to_string()) {
            for (_, g) in structs.get(n).into_iter().flatten() {
                match g {
                    G::St(m) => add(m, structs, out),
                    G::Arr(t, _) => {
                        if let G::St(m) = &**t {
                            add(m, structs, out)
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for e in emit::entries(p, structs, lowered).into_iter().flatten() {
        for x in e.params.iter().filter(|x| storage || x.kind != emit::PKind::Storage) {
            match (&x.kind, &x.g) {
                (emit::PKind::Uniform, G::St(n)) => add(n, structs, &mut out),
                (emit::PKind::Storage | emit::PKind::UniformArr(_), G::Buf(t)) => {
                    if let G::St(n) = &**t {
                        add(n, structs, &mut out)
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Fields that fill a gap of `bytes`: floats, and an f16 for 2 bytes; named from `_pad{first}`.
fn pads(bytes: u32, first: u32) -> Vec<String> {
    let mut v: Vec<String> = (0..bytes / 4).map(|i| format!("_pad{}: float", first + i)).collect();
    if bytes % 4 == 2 {
        v.insert(0, format!("_pad{}: f16", first + bytes / 4));
    }
    v
}

/// A struct whose name several files have is `file.Name` here: the name as written.
fn short(n: &str) -> &str {
    n.rsplit('.').next().unwrap_or(n)
}

pub fn check(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>) -> Vec<Diag> {
    let mut errs = vec![];
    let used = buffer_structs(p, structs, false);
    let uniform = structs_in(p, structs, false, false);
    // a struct inside another one, or an item of a uniform array: std140 rounds its size up to 16
    let mut inner: HashSet<String> = used
        .iter()
        .flat_map(|n| structs[n].iter())
        .filter_map(|f| match &f.1 {
            G::St(m) => Some(m.clone()),
            G::Arr(t, _) => if let G::St(m) = &**t { Some(m.clone()) } else { None },
            _ => None,
        })
        .collect();
    for x in emit::entries(p, structs, false).into_iter().flatten().flat_map(|e| e.params) {
        if let (emit::PKind::Uniform, G::St(n)) = (&x.kind, &x.g) {
            let size = size_align(&x.g, structs).map_or(0, |s| s.0);
            if size > 65536 {
                let sp = p.structs.iter().find(|s| s.name == *n).map_or(Span::default(), |s| s.sp);
                let n = short(n);
                errs.push(Diag::new("FDG0014", sp, format!("`{n}` is {size} bytes, but a uniform buffer holds at most 65536; pass it as [{n}], a storage buffer")));
            }
        }
        if let (emit::PKind::UniformArr(_), G::Buf(t)) = (&x.kind, &x.g) {
            if let G::St(m) = &**t {
                inner.insert(m.clone());
            }
        }
    }
    for s in p.structs.iter().filter(|s| used.contains(&s.name)) {
        let mut off: u32 = 0;
        let mut biggest = if inner.contains(&s.name) { 16 } else { 4 };
        let mut pad = 0;
        let mut bad = false;
        for (k, (name, sp, t)) in s.fields.iter().enumerate() {
            // two structs of the same name (FDG0004, reported elsewhere) share one entry of `structs`
            let Some((_, g)) = structs.get(&s.name).and_then(|f| f.get(k)) else {
                bad = true;
                break;
            };
            let item = if let G::Arr(t, _) = g { stride(t, uniform.contains(&s.name), structs).map(|_| ()) } else { Ok(()) };
            let (size, align) = match item.and_then(|_| size_align(g, structs)) {
                Ok(x) => x,
                Err(m) => {
                    // no type of the GPU: `size_align` does not know its name
                    let m = ["a ? ", "this type "].iter().fold(m, |m, x| m.replace(x, &format!("`{}` ", crate::parser::show_ty(t))));
                    errs.push(Diag::new("FDG0014", *sp, format!("field `{name}`: {m}")));
                    bad = true;
                    break;
                }
            };
            biggest = biggest.max(align);
            if off % align != 0 {
                let fill = pads(align - off % align, pad);
                let n = fill.len() as u32;
                let at = sp.s;
                let d = Diag::new("FDG0014", *sp, format!("`{name}` would start at byte {off}, but a {} starts at a multiple of {align} on the GPU, which would leave a gap of {} bytes; add the gap as fields before it", g.name(), align - off % align));
                errs.push(d.fix(at, at, format!("{}, ", fill.join(", "))));
                pad += n;
                off = off.div_ceil(align) * align;
            }
            off += size;
        }
        if !bad && off % biggest != 0 {
            let fill = pads(biggest - off % biggest, pad);
            let last = s.fields.last().map_or(s.sp, |f| f.1);
            let d = Diag::new("FDG0014", s.sp, format!("`{}` is {off} bytes, but in a GPU buffer its size is a multiple of {biggest}; add {} bytes of fields at the end", short(&s.name), biggest - off % biggest));
            // after the type of the last field
            let end = match &s.fields.last().map(|f| &f.2) {
                Some(TyEx::Name(_, sp)) => sp.e,
                // after the `]` of [T; N]
                _ => p.attrs.iter().find(|a| a.name == FIXED && a.on == last).map_or(last.e, |a| a.sp.e + 1),
            };
            errs.push(d.fix(end, end, format!(", {}", fill.join(", "))));
        }
    }
    errs
}
