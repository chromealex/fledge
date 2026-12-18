//! Value structs (spec/values.md): which structs compiled code passes, returns and stores by value.
//!
//! Structs are shared in Fledge, so this must not be visible. A struct qualifies when nothing can change it after
//! it was made, so that a copy and the original can never differ: no field of it is ever assigned, also not
//! through an inline field of a struct that holds it, and C never sees it. Vectors and matrices are values in the
//! language anyway (spec/shaders.md), so they qualify even though their fields are assigned. Its fields must be
//! numbers, bools, enums without values or value structs, so that it holds no pointers and the memory regions of
//! own.rs never need to look at it; and it must be small, at most `MAX` bytes (matrices may be larger).
//!
//! The interpreter and the bytecode VM ignore this and keep every struct on the heap. The backends read
//! `Struct::value` and the layouts `vat`, in which value structs are stored in place.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// Largest user struct that is a value, in bytes.
pub const MAX: i64 = 64;

/// The vectors and matrices of the shader prelude (spec/shaders.md).
pub fn is_vector(name: &str) -> bool {
    let n = name.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('_');
    crate::shader::VEC_NAMES[..15].contains(&n)
}

/// Sets `value` and `vat` of every struct and `vat` of every variant.
pub fn decide(p: &mut Prog) {
    let n = p.structs.len();
    // structs whose fields are assigned somewhere, or that C sees
    let mut changed = vec![false; n];
    for f in &p.funcs {
        match &f.ext {
            Some(_) => {
                let mut seen = vec![false; n];
                for t in f.locals[..f.nparams].iter().chain([&f.ret_ty]) {
                    reach(p, t, &mut seen);
                }
                for (i, s) in seen.into_iter().enumerate() {
                    changed[i] |= s;
                }
            }
            None => block(&f.body, p, &mut changed),
        }
    }
    let scalar = |t: &Ty| matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::Bool | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32) || t.is_plain_enum();
    // grows from nothing, so that a struct that holds itself never qualifies
    let mut value = vec![false; n];
    loop {
        let mut more = false;
        for i in 0..n {
            if value[i] {
                continue;
            }
            let s = &p.structs[i];
            let vector = is_vector(&s.name);
            if !s.tys.is_empty() && (vector || !changed[i]) && s.tys.iter().all(|t| scalar(t) || matches!(t, Ty::Struct(j) if value[*j])) {
                let l = Layout::sized(&sizes(p, &s.tys, &value), 0);
                if vector || l.size <= MAX {
                    p.structs[i].vat = l;
                    value[i] = true;
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
    for i in 0..n {
        p.structs[i].value = value[i];
        if !value[i] {
            let tys = p.structs[i].tys.clone();
            p.structs[i].vat = place(p, &tys, &value, 0, &p.structs[i].at);
        }
    }
    for e in 0..p.enums.len() {
        for v in 0..p.enums[e].variants.len() {
            let x = &p.enums[e].variants[v];
            p.enums[e].variants[v].vat = place(p, &x.tys, &value, 4, &x.at);
        }
    }
}

/// The layout of fields in compiled code: `at` unless a field is a value struct.
fn place(p: &Prog, tys: &[Ty], value: &[bool], start: i64, at: &Layout) -> Layout {
    if tys.iter().any(|t| matches!(t, Ty::Struct(j) if value[*j])) {
        let mut l = Layout::sized(&sizes(p, tys, value), start);
        l.align = l.align.max(8);
        l
    } else {
        at.clone()
    }
}

/// Size and alignment of each type in compiled code.
fn sizes(p: &Prog, tys: &[Ty], value: &[bool]) -> Vec<(i64, i64)> {
    tys.iter()
        .map(|t| match t {
            Ty::Struct(j) if value[*j] => (p.structs[*j].vat.size, p.structs[*j].vat.align),
            t => (t.size(), t.size().min(8)),
        })
        .collect()
}

/// Marks the structs that data of type `t` can hold.
fn reach(p: &Prog, t: &Ty, seen: &mut Vec<bool>) {
    match t {
        Ty::Arr(x) => reach(p, x, seen),
        Ty::Map(k, v) => {
            reach(p, k, seen);
            reach(p, v, seen);
        }
        Ty::Fn(a, r) => a.iter().chain([&**r]).for_each(|x| reach(p, x, seen)),
        Ty::Struct(i) if !seen[*i] => {
            seen[*i] = true;
            for x in &p.structs[*i].tys {
                reach(p, x, seen);
            }
        }
        Ty::Enum(i, 0) => {
            for v in &p.enums[*i].variants {
                for x in &v.tys {
                    reach(p, x, seen);
                }
            }
        }
        _ => {}
    }
}

fn block(b: &[Stmt], p: &Prog, changed: &mut [bool]) {
    for s in b {
        if let SK::Assign(l, ..) = &s.k {
            if let EK::Field(x, ..) = &l.k {
                inside(x, changed);
            }
        }
        for (e, _) in exprs(s) {
            expr(e, p, changed);
        }
        for b in blocks(s) {
            block(b, p, changed);
        }
    }
}

/// `x` changes in place: so do the structs it is a field of, which hold it in place.
fn inside(x: &Expr, changed: &mut [bool]) {
    let mut e = x;
    loop {
        if let Ty::Struct(i) = e.ty {
            changed[i] = true;
        }
        match &e.k {
            EK::Field(b, ..) => e = b,
            _ => return,
        }
    }
}

fn expr(e: &Expr, p: &Prog, changed: &mut [bool]) {
    if let EK::Call(_, _, a, Callee::User(f)) = &e.k {
        // the prelude functions that change a vector or matrix in place, see shader/lower.rs
        let n = &p.funcs[*f].name;
        if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|s| n.starts_with(s)) {
            if let EK::Field(x, ..) = &a[0].k {
                inside(x, changed);
            }
        }
    }
    if let EK::Match(m) = &e.k {
        for a in &m.arms {
            block(&a.body, p, changed);
        }
    }
    parts(e, &mut |x| expr(x, p, changed));
}
