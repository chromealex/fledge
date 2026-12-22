//! Regions of calls: `let a = read_log(path)?`, where the function reads a file and makes much that it does not give
//! back, becomes a loop of one round that keeps what the call gives (spec/memory.md, "Regions of calls"):
//!
//!     let box: [T] = []
//!     for REGION in 0..1 { push(box, read_log(path)) }
//!     let a = box[0]?
//!
//! The round's arena then holds all that the call made; at its end what it gave back moves below it (`Keep::made`,
//! own.rs `region_made`), and the rest is freed. Without this it stayed until the calling function returned.

use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// The name of the loop variable of a region
pub const REGION: &str = "\u{1}region";

pub fn is_region(s: &Stmt) -> bool {
    matches!(&s.k, SK::For(n, ..) if n == REGION)
}

pub fn regions(p: &mut Prog) {
    let heavy: Vec<bool> = p.funcs.iter().map(|f| f.ext.is_none() && reads_file(&f.body)).collect();
    for f in &mut p.funcs {
        if f.ext.is_some() || f.name.contains(' ') {
            continue; // parallel code and other functions that the compiler made
        }
        let mut locals = std::mem::take(&mut f.locals);
        block(&mut f.body, &mut locals, &heavy);
        f.locals = locals;
    }
}

/// Does the body call read_file itself? A file is the usual reason for a large temporary.
fn reads_file(b: &[Stmt]) -> bool {
    fn expr(e: &Expr) -> bool {
        let mut found = matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::ReadFile)));
        if !found && !matches!(e.k, EK::Fun(..)) {
            parts(e, &mut |x| found |= expr(x));
        }
        found
    }
    b.iter().any(|s| exprs(s).iter().any(|(e, _)| expr(e)) || blocks(s).into_iter().any(reads_file))
}

/// The call of `let a = f(x)` or `let a = f(x)?` when f is heavy and gives data
fn call<'a>(e: &'a Expr, heavy: &[bool]) -> Option<&'a Expr> {
    let c = match &e.k {
        EK::Call(..) => e,
        // `?`: the arms give the value of `Ok` or leave the function
        EK::Match(m) if m.arms.iter().all(|a| a.value.is_none() || a.body.is_empty() && a.value.as_ref().and_then(crate::fast::var).is_some_and(|v| a.binds.iter().any(|b| b.1 == v))) => &m.on,
        _ => return None,
    };
    let EK::Call(_, _, a, Callee::User(g)) = &c.k else { return None };
    let simple = a.iter().all(|x| matches!(x.k, EK::Var(..) | EK::Int(_) | EK::Str(_) | EK::Field(..) | EK::Bin(..)));
    (heavy[*g] && simple && !crate::fast::scalar(&c.ty) && c.ty != Ty::Str).then_some(c)
}

fn ex(k: EK, sp: crate::diag::Span, ty: Ty) -> Expr {
    Expr { k, sp, ty, paren: false, height: 1, rg: ANY }
}

fn block(b: &mut Vec<Stmt>, locals: &mut Vec<Ty>, heavy: &[bool]) {
    let mut i = 0;
    while i < b.len() {
        let SK::Let(_, _, _, _, _, init, _) = &b[i].k else {
            i += 1;
            continue;
        };
        let Some(c) = call(init, heavy) else {
            i += 1;
            continue;
        };
        let (sp, t) = (b[i].sp, c.ty.clone());
        let at = Ty::Arr(Box::new(t.clone()));
        locals.push(at.clone());
        let bx = locals.len() - 1;
        locals.push(Ty::Int);
        let r = locals.len() - 1;
        let var = |sp| ex(EK::Var(format!("{REGION} box"), bx), sp, at.clone());
        // the value of the `let` becomes box[0]: the call itself, or what `?` takes out of it
        let SK::Let(_, _, _, _, _, init, _) = &mut b[i].k else { unreachable!() };
        let item = ex(EK::Index(Box::new(var(sp)), Box::new(ex(EK::Int(0), sp, Ty::Int))), sp, t.clone());
        let c = match &mut init.k {
            EK::Match(m) => std::mem::replace(&mut m.on, item),
            _ => std::mem::replace(init, item),
        };
        let push = ex(EK::Call("push".into(), sp, vec![var(sp), c], Callee::Builtin(B::Push)), sp, Ty::Void);
        let round = Stmt { k: SK::For(REGION.into(), sp, ex(EK::Int(0), sp, Ty::Int), ex(EK::Int(1), sp, Ty::Int), vec![Stmt { k: SK::Expr(push), sp }], r), sp };
        let decl = Stmt { k: SK::Let(format!("{REGION} box"), sp, sp, false, None, ex(EK::Array(vec![]), sp, at.clone()), bx), sp };
        b.insert(i, round);
        b.insert(i, decl);
        i += 3;
    }
    for s in b.iter_mut() {
        if let SK::If(_, x, y) = &mut s.k {
            block(x, locals, heavy);
            block(y, locals, heavy);
        }
    }
}
