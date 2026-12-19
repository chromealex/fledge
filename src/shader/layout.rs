//! Layout of structs in GPU buffers. Fledge asks for one layout that every target reads the same way: each
//! field starts at a multiple of its alignment, with no gaps the GPU would add by itself. Then std140
//! (uniforms of SPIR-V and WGSL), std430 (storage), HLSL constant buffers and Metal agree, and the CPU side
//! can write the bytes field after field. A struct that breaks this gets an error with padding fields to add.
use super::*;
use crate::diag::Diag;
use std::collections::{HashMap, HashSet};

/// Size and alignment of `g` in a buffer, in bytes; Err for what a buffer cannot hold.
pub fn size_align(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> Result<(u32, u32), String> {
    Ok(match g {
        G::V(S::B, _) => return Err("a bool cannot be in a GPU buffer; use an int, 0 or 1".into()),
        G::V(S::L | S::Q, 1) => (8, 8),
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

/// Structs used as uniforms or in storage buffers, with the structs inside them.
pub fn buffer_structs(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool) -> HashSet<String> {
    let mut out = HashSet::new();
    fn add(n: &str, structs: &HashMap<String, Vec<(String, G)>>, out: &mut HashSet<String>) {
        if out.insert(n.to_string()) {
            for (_, g) in structs.get(n).into_iter().flatten() {
                if let G::St(m) = g {
                    add(m, structs, out);
                }
            }
        }
    }
    for e in emit::entries(p, structs, lowered).into_iter().flatten() {
        for x in &e.params {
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

pub fn check(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>) -> Vec<Diag> {
    let mut errs = vec![];
    let used = buffer_structs(p, structs, false);
    // a struct inside another one, or an item of a uniform array: std140 rounds its size up to 16
    let mut inner: HashSet<String> = used.iter().flat_map(|n| structs[n].iter()).filter_map(|f| if let G::St(m) = &f.1 { Some(m.clone()) } else { None }).collect();
    for x in emit::entries(p, structs, false).into_iter().flatten().flat_map(|e| e.params) {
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
        for (k, (name, sp, _)) in s.fields.iter().enumerate() {
            // two structs of the same name (FDG0004, reported elsewhere) share one entry of `structs`
            let Some((_, g)) = structs.get(&s.name).and_then(|f| f.get(k)) else {
                bad = true;
                break;
            };
            let (size, align) = match size_align(g, structs) {
                Ok(x) => x,
                Err(m) => {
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
            let d = Diag::new("FDG0014", s.sp, format!("`{}` is {off} bytes, but in a GPU buffer its size is a multiple of {biggest}; add {} bytes of fields at the end", s.name, biggest - off % biggest));
            // after the type of the last field
            let end = match &s.fields.last().map(|f| &f.2) {
                Some(TyEx::Name(_, sp)) => sp.e,
                _ => last.e,
            };
            errs.push(d.fix(end, end, format!(", {}", fill.join(", "))));
        }
    }
    errs
}
