//! FDG2005: an `int` sum that a loop with fixed bounds certainly takes past 32 bits.
//!
//! `var total = 0` followed by `for i in 0..3000 { total += 1000000 }` stops with FDG1017 at run time. When the start
//! value, the bounds and the step are literals, the loop's unconditional `+=` (or `x = x + k`) is the only change
//! to the variable in its block, and nothing in the loop leaves a round early (`break`, `continue`, `return`), the
//! result is known here: warn, with the fix `var total: long = 0`.
use crate::ast::{Op, Stmt, Ty, EK, SK, Expr};
use crate::diag::Diag;
use crate::wrap::Modes;

fn lit(e: &Expr) -> Option<i128> {
    match &e.k {
        EK::Int(v) => Some(*v),
        EK::Neg(x) => lit(x).map(|v| -v),
        _ => None,
    }
}

/// assignments to local `id` anywhere in `b`
fn writes(b: &[Stmt], id: usize) -> usize {
    b.iter()
        .map(|s| match &s.k {
            SK::Assign(Expr { k: EK::Var(_, v), .. }, ..) if *v == id => 1,
            SK::If(_, x, y) => writes(x, id) + writes(y, id),
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => writes(x, id),
            SK::Match(m) => m.arms.iter().map(|a| writes(&a.body, id)).sum(),
            _ => 0,
        })
        .sum()
}

/// whether `b` may end its loop early or skip the rest of a round: a `break` or `continue` of this loop (not of an
/// inner one), or a `return`
fn leaves(b: &[Stmt], inner: bool) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Return(_) => true,
        SK::Break | SK::Continue => !inner,
        SK::If(_, x, y) => leaves(x, inner) || leaves(y, inner),
        SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => leaves(x, true),
        SK::Match(m) => m.arms.iter().any(|a| leaves(&a.body, inner)),
        SK::Conc(_) => true,
        _ => false,
    })
}

/// the step of `x += k` or `x = x + k` (or `-`) on local `id`
fn step(s: &Stmt, id: usize, modes: &Modes) -> Option<i128> {
    let SK::Assign(Expr { k: EK::Var(_, v), .. }, op, r) = &s.k else { return None };
    if *v != id || modes.at(if op.is_some() { s.sp } else { r.sp }) == Some(false) {
        return None;
    }
    match (op, &r.k) {
        (Some(Op::Add), _) => lit(r),
        (Some(Op::Sub), _) => lit(r).map(|k| -k),
        (None, EK::Bin(o @ (Op::Add | Op::Sub), l, k)) if matches!(&l.k, EK::Var(_, w) if *w == id) => {
            lit(k).map(|k| if *o == Op::Sub { -k } else { k })
        }
        _ => None,
    }
}

pub fn overflow(b: &[Stmt], modes: &Modes, warns: &mut Vec<Diag>) {
    for (i, s) in b.iter().enumerate() {
        match &s.k {
            SK::Let(name, nsp, _, true, ty, init, id) if init.ty == Ty::Int => {
                let Some(start) = lit(init) else { continue };
                if writes(b, *id) != 1 {
                    continue;
                }
                for f in &b[i + 1..] {
                    let SK::For(_, _, lo, hi, body, _) = &f.k else { continue };
                    let (Some(lo), Some(hi)) = (lit(lo), lit(hi)) else { continue };
                    if leaves(body, false) {
                        continue;
                    }
                    let Some(k) = body.iter().find_map(|x| step(x, *id, modes)) else { continue };
                    let end = start + (hi - lo).max(0) * k;
                    if end > i32::MAX as i128 || end < i32::MIN as i128 {
                        let mut d = Diag::new(
                            "FDG2005",
                            *nsp,
                            format!("`{name}` is an int (32 bits) and reaches {end} in the loop below, which stops the program (FDG1017); use long"),
                        );
                        if ty.is_none() {
                            d = d.fix(nsp.e, nsp.e, ": long");
                        }
                        warns.push(d);
                    }
                }
            }
            SK::If(_, x, y) => {
                overflow(x, modes, warns);
                overflow(y, modes, warns);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => overflow(x, modes, warns),
            SK::Match(m) => m.arms.iter().for_each(|a| overflow(&a.body, modes, warns)),
            _ => {}
        }
    }
}
