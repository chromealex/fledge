//! Fused multiply-add, opt-in (spec/numbers.md): in a function marked `@fma`, or in the whole program with
//! `--fast-math`, `a * b + c` on f64 or f32 becomes one fused multiply-add, rounded once. Nothing else changes: no
//! reassociation, no other algebra. Without either, every mode rounds the product and the sum on their own.
//! Runs after the checker, on typed code, so that every backend (Cranelift, C, the interpreters) gets the same
//! `fma` calls: their results agree with each other, but they may differ in the last bits from the same code
//! without `@fma`.
use crate::ast::*;
use crate::conc::walk;
use crate::diag::Diag;
use std::sync::atomic::{AtomicBool, Ordering};

/// `--fast-math`: contract in every function. Set once, before the program is read.
pub static ALL: AtomicBool = AtomicBool::new(false);

/// Errors for misplaced `@fma`; `on` tells whether a span is that of a function.
pub fn check(p: &Prog) -> Vec<Diag> {
    let mut out = vec![];
    for a in p.attrs.iter().filter(|a| a.name == "fma") {
        let on_fn = p.funcs.iter().any(|f| f.sp == a.on);
        if !on_fn || !a.args.is_empty() {
            out.push(Diag::new("FDG0015", a.sp, "@fma stands before a function and takes no arguments: @fma fn name(...)"));
        }
    }
    out
}

/// Contracts `a * b + c` in the functions it applies to.
pub fn contract(p: &mut Prog) {
    let all = ALL.load(Ordering::Relaxed);
    let marked: Vec<crate::diag::Span> = p.attrs.iter().filter(|a| a.name == "fma" && a.args.is_empty()).map(|a| a.on).collect();
    if !all && marked.is_empty() {
        return;
    }
    for f in &mut p.funcs {
        if all || marked.contains(&f.sp) {
            assigns(&mut f.body);
            walk(&mut f.body, &mut fuse, &mut |_| {});
        }
    }
}

fn float(t: &Ty) -> bool {
    matches!(t, Ty::Float | Ty::F32)
}

fn product(e: &Expr) -> bool {
    matches!(&e.k, EK::Bin(Op::Mul, ..)) && float(&e.ty)
}

fn make(a: Expr, b: Expr, c: Expr, ty: &Ty, sp: crate::diag::Span) -> Expr {
    let mut e = crate::parser::ex(EK::Call("fma".into(), sp, vec![a, b, c], Callee::Builtin(B::Fma)), sp);
    e.ty = ty.clone();
    e
}

fn neg(x: Expr) -> Expr {
    let (sp, ty) = (x.sp, x.ty.clone());
    let mut e = crate::parser::ex(EK::Neg(Box::new(x)), sp);
    e.ty = ty;
    e
}

/// `a * b + c`, `c + a * b`, `a * b - c` and `c - a * b` of floats, after their parts.
fn fuse(e: &mut Expr) {
    let EK::Bin(op @ (Op::Add | Op::Sub), l, r) = &mut e.k else { return };
    if !float(&e.ty) || l.ty != e.ty || r.ty != e.ty {
        return;
    }
    let (op, sp, ty) = (*op, e.sp, e.ty.clone());
    let take = |x: &mut Box<Expr>| std::mem::replace(&mut **x, crate::parser::ex(EK::Known, sp));
    let parts = |x: Expr| match x.k {
        EK::Bin(Op::Mul, a, b) => (*a, *b),
        _ => unreachable!(),
    };
    let new = if product(l) {
        let (a, b) = parts(take(l));
        let c = take(r);
        make(a, b, if op == Op::Sub { neg(c) } else { c }, &ty, sp)
    } else if product(r) {
        let (a, b) = parts(take(r));
        let c = take(l);
        make(if op == Op::Sub { neg(a) } else { a }, b, c, &ty, sp)
    } else {
        return;
    };
    *e = new;
}

/// `x += a * b` and `x -= a * b` become `x = fma(a, b, x)` and `x = fma(-a, b, x)`, when reading `x` twice is
/// harmless.
fn assigns(b: &mut [Stmt]) {
    for s in b {
        match &mut s.k {
            SK::Assign(l, op @ Some(Op::Add | Op::Sub), r) if float(&l.ty) && l.ty == r.ty && product(r) && l.is_simple() => {
                let sub = *op == Some(Op::Sub);
                let (sp, ty) = (r.sp, r.ty.clone());
                let EK::Bin(Op::Mul, a, bb) = std::mem::replace(&mut r.k, EK::Known) else { unreachable!() };
                let a = if sub { neg(*a) } else { *a };
                *r = make(a, *bb, l.clone(), &ty, sp);
                *op = None;
            }
            SK::If(_, x, y) => {
                assigns(x);
                assigns(y);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => assigns(x),
            SK::Match(m) => m.arms.iter_mut().for_each(|a| assigns(&mut a.body)),
            SK::Conc(c) => match &mut **c {
                Conc::For { body, .. } | Conc::Lock { body, .. } => assigns(body),
                Conc::Block { .. } => {}
            },
            _ => {}
        }
    }
}
