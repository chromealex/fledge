//! Value structs (spec/values.md): which structs compiled code passes, returns and stores by value.
//!
//! Structs are shared in Fledge, so this must not be visible. A struct qualifies when nothing can change it after
//! it was made, so that a copy and the original can never differ: no field of it is ever assigned, also not
//! through an inline field of a struct that holds it, and C never sees it. Vectors and matrices are values in the
//! language anyway (spec/shaders.md), so they qualify even though their fields are assigned. Its fields must be
//! numbers, bools, enums without values or value structs, so that it holds no pointers and the memory regions of
//! own.rs never need to look at it; and it must be small, at most `MAX` bytes (matrices may be larger).
//!
//! An enum with values is a value too when all its values are numbers or value structs and it is small, as a
//! `T?` of a number or a vector: a tag and the values of all its variants side by side, never overlapping, so
//! that code can copy all of them without looking at the tag.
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

/// Sets `value` and `vat` of every struct and enum and `vat` of every variant.
pub fn decide(p: &mut Prog) {
    let n = p.structs.len();
    // structs whose fields are assigned somewhere, or that C sees
    let mut changed = vec![false; n];
    let mut seen_enums = vec![false; p.enums.len()];
    for f in p.funcs.iter().filter(|f| f.ext.is_some()) {
        let mut seen = vec![false; n];
        for t in f.locals[..f.nparams].iter().chain([&f.ret_ty]) {
            reach(p, t, &mut seen, &mut seen_enums);
        }
        for (i, s) in seen.into_iter().enumerate() {
            changed[i] |= s;
        }
    }
    // the functions one by one (on all cores for a large program): the structs they change, the enums they receive
    let found = crate::modules::parallel(p.funcs.iter().filter(|f| f.ext.is_none()).collect(), p.funcs.len() >= 1000, |f| {
        let (mut ch, mut en) = (vec![], vec![]);
        block(&f.body, p, &mut ch);
        threads(&f.body, p, &mut en);
        (ch, en)
    });
    for (ch, en) in found {
        ch.into_iter().for_each(|i| changed[i] = true);
        en.into_iter().for_each(|i| seen_enums[i] = true);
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
                let l = Layout::sized(&sizes(p, &s.tys, &value, &[]), 0);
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
    }
    // enums with values: a value when all of them are numbers or value structs, as a T? of a number
    for e in 0..p.enums.len() {
        let en = &p.enums[e];
        let tys: Vec<Ty> = en.variants.iter().flat_map(|v| v.tys.clone()).collect();
        if tys.is_empty() || seen_enums[e] || !tys.iter().all(|t| scalar(t) || matches!(t, Ty::Struct(j) if value[*j])) {
            continue;
        }
        let l = Layout::sized(&sizes(p, &tys, &value, &[]), 4);
        if l.size > MAX {
            continue;
        }
        let mut k = 0;
        for v in &mut p.enums[e].variants {
            let n = v.tys.len();
            v.vat = Layout { off: l.off[k..k + n].to_vec(), order: (0..n).collect(), size: l.size, align: l.align.max(4) };
            k += n;
        }
        p.enums[e].vat = Layout { size: l.size, align: l.align.max(4), ..Layout::default() };
        p.enums[e].value = true;
    }
    let venums: Vec<bool> = p.enums.iter().map(|e| e.value).collect();
    for i in 0..n {
        if !value[i] {
            let tys = p.structs[i].tys.clone();
            p.structs[i].vat = place(p, &tys, &value, &venums, 0, &p.structs[i].at);
        }
    }
    for e in 0..p.enums.len() {
        if venums[e] {
            continue;
        }
        for v in 0..p.enums[e].variants.len() {
            let x = &p.enums[e].variants[v];
            p.enums[e].variants[v].vat = place(p, &x.tys, &value, &venums, 4, &x.at);
        }
    }
}

/// The layout of fields in compiled code: `at` unless a field is a value struct or enum.
fn place(p: &Prog, tys: &[Ty], value: &[bool], venums: &[bool], start: i64, at: &Layout) -> Layout {
    if tys.iter().any(|t| matches!(t, Ty::Struct(j) if value[*j]) || matches!(t, Ty::Enum(j, 0) if venums[*j])) {
        let mut l = Layout::sized(&sizes(p, tys, value, venums), start);
        l.align = l.align.max(8);
        l
    } else {
        at.clone()
    }
}

/// Size and alignment of each type in compiled code.
fn sizes(p: &Prog, tys: &[Ty], value: &[bool], venums: &[bool]) -> Vec<(i64, i64)> {
    tys.iter()
        .map(|t| match t {
            Ty::Struct(j) if value[*j] => (p.structs[*j].vat.size, p.structs[*j].vat.align),
            Ty::Enum(j, 0) if venums.get(*j) == Some(&true) => (p.enums[*j].vat.size, p.enums[*j].vat.align),
            t => (t.size(), t.size().min(8)),
        })
        .collect()
}

/// Marks the structs that data of type `t` can hold.
fn reach(p: &Prog, t: &Ty, seen: &mut Vec<bool>, enums: &mut Vec<bool>) {
    match t {
        Ty::Arr(x) => reach(p, x, seen, enums),
        Ty::Map(k, v) => {
            reach(p, k, seen, enums);
            reach(p, v, seen, enums);
        }
        Ty::Fn(a, r) => a.iter().chain([&**r]).for_each(|x| reach(p, x, seen, enums)),
        Ty::Handle(_, x) => reach(p, x, seen, enums),
        Ty::Struct(i) if !seen[*i] => {
            seen[*i] = true;
            for x in &p.structs[*i].tys {
                reach(p, x, seen, enums);
            }
        }
        Ty::Enum(i, 0) if !enums[*i] => {
            enums[*i] = true;
            for v in &p.enums[*i].variants {
                for x in &v.tys {
                    reach(p, x, seen, enums);
                }
            }
        }
        _ => {}
    }
}

/// Marks the enums that `receive` gives (op RECV of src/conc.rs): the runtime makes them, on the heap. All other
/// values go to other threads in place, see Desc in src/conc.rs.
fn threads(b: &[Stmt], p: &Prog, enums: &mut Vec<usize>) {
    fn expr(e: &Expr, p: &Prog, enums: &mut Vec<usize>) {
        if let (EK::Call(_, _, a, Callee::Builtin(B::Conc)), Ty::Enum(i, 0)) = (&e.k, &e.ty) {
            if matches!(a[0].k, EK::Int(o) if o == op::RECV) {
                enums.push(*i);
            }
        }
        if let EK::Match(m) = &e.k {
            for a in &m.arms {
                threads(&a.body, p, enums);
            }
        }
        parts(e, &mut |x| expr(x, p, enums));
    }
    for s in b {
        for (e, _) in exprs(s) {
            expr(e, p, enums);
        }
        for b in blocks(s) {
            threads(b, p, enums);
        }
    }
}

fn block(b: &[Stmt], p: &Prog, changed: &mut Vec<usize>) {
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
fn inside(x: &Expr, changed: &mut Vec<usize>) {
    let mut e = x;
    loop {
        if let Ty::Struct(i) = e.ty {
            changed.push(i);
        }
        match &e.k {
            EK::Field(b, ..) => e = b,
            _ => return,
        }
    }
}

fn expr(e: &Expr, p: &Prog, changed: &mut Vec<usize>) {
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
