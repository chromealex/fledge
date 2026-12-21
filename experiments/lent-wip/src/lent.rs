//! Objects that Objective-C lends to a callback (spec/modules/objc.md): which parameters may still be needed after the
//! call returns. The others are only held until then, as ARC holds arguments, so they go when their owner lets them go.
//!
//! This is a list of what is known to be harmless. Every other use of a parameter counts as keeping it: a store, a
//! `let`, a `return`, a capture, a call of a function value, a built-in. Harmless is:
//! - an argument of a C function whose parameters and result are plain (`c_plain`): it cannot hand the object back;
//! - the same with a pointer as the result, when that goes on to a harmless place: `objc.take(msg(o, sel))`. A pointer
//!   out of the object that goes anywhere else (the bytes of an NSData) keeps the object;
//! - an argument of a Fledge function that does not keep that parameter by the same rules.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// What happens to a parameter of type objc.id or ptr.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Use {
    None,
    /// used, but not after the call
    Lent,
    Kept,
}
/// Where the value of an expression goes.
#[derive(Clone, Copy)]
enum To {
    Nowhere,
    Away,
    /// parameter m of function g
    Param(usize, usize),
}
struct Look<'a> {
    p: &'a Prog,
    uses: Vec<Use>,
    links: Vec<(usize, (usize, usize))>,
}

/// A C function that cannot give the caller a way to its objects, but by a pointer as its result.
fn c_plain(x: &Ext) -> bool {
    let number = |t: &Ty| t.is_integer() || t.is_float() || t.small() || *t == Ty::Bool;
    let param = |t: &Ty| number(t) || matches!(t, Ty::Str | Ty::Ptr | Ty::Obj) || matches!(t, Ty::Arr(i) if number(i));
    // the address of an object as a number stands for it in a map, so the object must not go while it is there
    x.sym != "fdg_objc_key" && x.params.iter().all(param) && (number(&x.ret) || matches!(x.ret, Ty::Void | Ty::Str | Ty::Ptr | Ty::Obj))
}

impl Look<'_> {
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            let to = if matches!(s.k, SK::Expr(_)) { To::Nowhere } else { To::Away };
            exprs(s).into_iter().for_each(|(e, _)| self.expr(e, to));
            blocks(s).into_iter().for_each(|b| self.block(b));
        }
    }
    fn expr(&mut self, e: &Expr, to: To) {
        match &e.k {
            EK::Var(_, k) if *k < self.uses.len() => match to {
                To::Away => self.uses[*k] = Use::Kept,
                _ => {
                    if self.uses[*k] == Use::None {
                        self.uses[*k] = Use::Lent;
                    }
                    if let To::Param(g, m) = to {
                        self.links.push((*k, (g, m)));
                    }
                }
            },
            EK::Call(_, _, a, Callee::User(g)) => match &self.p.funcs[*g].ext {
                Some(x) if c_plain(x) => {
                    // objc.take and objc.own give an object with a reference of its own
                    let own = matches!(x.sym.as_str(), "fdg_objc_take" | "fdg_objc_own");
                    let to = if matches!(x.ret, Ty::Ptr | Ty::Obj) && !own { to } else { To::Nowhere };
                    a.iter().for_each(|e| self.expr(e, to));
                }
                Some(_) => a.iter().for_each(|e| self.expr(e, To::Away)),
                None => a.iter().enumerate().for_each(|(m, e)| self.expr(e, To::Param(*g, m))),
            },
            _ => parts(e, &mut |x| self.expr(x, To::Away)),
        }
    }
}

/// For each function the use of each parameter.
pub fn uses(p: &Prog) -> Vec<Vec<Use>> {
    let mut links = vec![];
    let mut all: Vec<Vec<Use>> = Vec::with_capacity(p.funcs.len());
    for (i, f) in p.funcs.iter().enumerate() {
        let mut l = Look { p, uses: vec![Use::None; f.nparams], links: vec![] };
        l.block(&f.body);
        links.extend(l.links.into_iter().map(|(k, to)| (to, (i, k))));
        all.push(l.uses);
    }
    // a parameter that goes to one that is kept is kept
    links.sort_unstable();
    let mut todo: Vec<(usize, usize)> = all.iter().enumerate().flat_map(|(i, u)| u.iter().enumerate().filter(|u| *u.1 == Use::Kept).map(move |u| (i, u.0))).collect();
    while let Some(to) = todo.pop() {
        for (_, (i, k)) in links[links.partition_point(|l| l.0 < to)..].iter().take_while(|l| l.0 == to) {
            if all[*i][*k] != Use::Kept {
                all[*i][*k] = Use::Kept;
                todo.push((*i, *k));
            }
        }
    }
    all
}
