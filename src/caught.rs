//! A captured value that a loop of a closure reads goes into a local at the start of the function. Captured values
//! never change, but the backends know that only of locals: they then read the length and the address of an array
//! once before a loop, and leave out bounds checks that the loop cannot fail.
use crate::ast::*;
use crate::conc::{walk, walk_expr};

pub fn run(p: &mut Prog) {
    let values: Vec<bool> = p.structs.iter().map(|s| s.value).collect();
    for f in p.funcs.iter_mut().filter(|f| !f.env.off.is_empty()) {
        let Func { body, locals, .. } = f;
        // by offset: the local, and the expression that reads the closure
        let mut found: Vec<(i32, usize, Expr)> = vec![];
        let mut take = |e: &mut Expr| {
            let EK::Cap(_, off) = e.k else { return };
            match &e.ty {
                Ty::Arr(_) | Ty::Map(..) | Ty::Str | Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool => {}
                Ty::Struct(i) if !values[*i] => {}
                _ => return,
            }
            let id = match found.iter().find(|x| x.0 == off) {
                Some(x) => x.1,
                None => {
                    locals.push(e.ty.clone());
                    found.push((off, locals.len() - 1, e.clone()));
                    locals.len() - 1
                }
            };
            e.k = EK::Var(format!("v{id}"), id);
            e.height = 0;
        };
        loops(body, &mut take);
        let sp = f.sp;
        f.body.splice(0..0, found.into_iter().map(|(_, id, e)| Stmt { k: SK::Let(format!("v{id}"), sp, sp, false, None, e, id), sp }));
    }
}
/// The locals at the start of `f` that hold captured values, with their offsets in the closure.
pub fn locals(f: &Func) -> impl Iterator<Item = (usize, i32)> + '_ {
    f.body.iter().map_while(|s| match &s.k {
        SK::Let(.., Expr { k: EK::Cap(_, off), .. }, id) => Some((*id, *off)),
        _ => None,
    })
}
/// Calls `f` for all expressions that loops in `b` compute again.
fn loops(b: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    for s in b {
        match &mut s.k {
            SK::While(c, x) => {
                walk_expr(c, f, &mut |_| {});
                walk(x, f, &mut |_| {});
            }
            SK::For(.., x, _) | SK::Each(.., x, _) => walk(x, f, &mut |_| {}),
            SK::If(_, x, y) => {
                loops(x, f);
                loops(y, f);
            }
            SK::Match(m) => m.arms.iter_mut().for_each(|a| loops(&mut a.body, f)),
            _ => {}
        }
    }
}
