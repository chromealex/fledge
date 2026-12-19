//! Which int and long variables are never negative, whatever happens in loops: their starting values are not, and
//! neither is what is ever stored in them if none of them is (a sum of ints that overflows stops the program). The
//! checker knows ranges only of `let`, loop variables and inside an `if`. With this, `(lo+hi)/2` is a shift, and
//! more overflow checks go away.
use crate::ast::*;
use crate::check::range_of;
use crate::conc::{each_stmt, walk};

pub fn run(p: &mut Prog) {
    for f in &mut p.funcs {
        func(f);
    }
}

fn both(a: Rg, b: Rg) -> Rg {
    let r = (a.0.max(b.0), a.1.min(b.1));
    if r.0 <= r.1 { r } else { a }
}

/// The values of `e` when the variables of `pos` are never negative.
fn rg(e: &Expr, pos: &[bool]) -> Rg {
    if !matches!(e.ty, Ty::Int | Ty::Long) {
        return e.rg;
    }
    match &e.k {
        EK::Var(_, i) if pos[*i] => both(e.rg, (0, i64::MAX)),
        EK::Var(..) => e.rg,
        _ => both(e.rg, range_of(e, &|x| rg(x, pos))),
    }
}

fn func(f: &mut Func) {
    let n = f.locals.len();
    let num = |i: usize| matches!(f.locals[i], Ty::Int | Ty::Long);
    let mut pos = vec![false; n];
    // variables with all the places that change them
    let mut sets: Vec<(usize, Option<Op>, &Expr)> = vec![];
    each_stmt(&f.body, &mut |s| match &s.k {
        SK::Let(.., e, i) | SK::For(_, _, e, _, _, i) if num(*i) => {
            pos[*i] = true;
            sets.push((*i, None, e));
        }
        SK::Assign(l, op, e) => {
            if let EK::Var(_, i) = l.k {
                if num(i) {
                    sets.push((i, *op, e));
                }
            }
        }
        _ => {}
    });
    if !pos.contains(&true) {
        return;
    }
    let params = f.nparams;
    pos.iter_mut().take(params).for_each(|x| *x = false);
    loop {
        let mut again = false;
        for (i, op, e) in &sets {
            if !pos[*i] {
                continue;
            }
            let ty = &f.locals[*i];
            let v = match op {
                // `+=` with a long on the right computes as a long
                Some(op) if e.ty == *ty || matches!(op, Op::Shl | Op::Shr) => op_range(*op, ty, (0, ty.rg().1), rg(e, &pos)),
                Some(_) => ANY,
                None => rg(e, &pos),
            };
            if v.0 < 0 {
                pos[*i] = false;
                again = true;
            }
        }
        if !again {
            break;
        }
    }
    drop(sets);
    if !pos.contains(&true) {
        return;
    }
    walk(&mut f.body, &mut |e| if matches!(e.ty, Ty::Int | Ty::Long) { e.rg = rg_of_parts(e, &pos) }, &mut |_| {});
}
/// As `rg`, when the parts of `e` have their new ranges.
fn rg_of_parts(e: &Expr, pos: &[bool]) -> Rg {
    match &e.k {
        EK::Var(..) => rg(e, pos),
        _ => both(e.rg, range_of(e, &|x| x.rg)),
    }
}
