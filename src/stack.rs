//! Small local arrays that the C backend keeps on the stack: `let a = array(8, 0.0)`, `range(0, 8)` or
//! `[1, 2, 3]`, of numbers, with a constant length, when the function only reads and writes its items, loops over it or takes its
//! length. Nothing else then knows the array, so it costs no memory of the arena, its length is a constant (no
//! bounds check for a constant index), and the C compiler sees that two such arrays do not overlap and can keep
//! them in (vector) registers.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts, scalar, var};
use std::collections::HashMap;

/// Bytes of one array, and of all in a function: a thread's stack is small, and big arrays gain nothing.
const ONE: i64 = 1024;
const ALL: i64 = 4096;

fn stmts<'a>(b: &'a [Stmt], f: &mut dyn FnMut(&'a Stmt)) {
    for s in b {
        f(s);
        blocks(s).into_iter().for_each(|x| stmts(x, f));
    }
}
/// The functions that `f` may call; those called through function values are all that have become values.
fn calls(p: &Prog, f: usize, out: &mut Vec<usize>, values: &[usize]) {
    fn expr(e: &Expr, out: &mut Vec<usize>, unknown: &mut bool) {
        match &e.k {
            EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) | EK::Closure(g, _) => out.push(*g),
            EK::CallFn(..) => *unknown = true,
            _ => {}
        }
        parts(e, &mut |x| expr(x, out, unknown));
    }
    let mut unknown = p.funcs[f].ext.is_some(); // C may call what it was given
    stmts(&p.funcs[f].body, &mut |s| exprs(s).into_iter().for_each(|e| expr(e.0, out, &mut unknown)));
    if unknown {
        out.extend(values);
    }
}
/// May a call of `f` run inside another one? More stack for each would end deep recursion earlier.
fn recursive(p: &Prog, f: usize) -> bool {
    fn value(e: &Expr, out: &mut Vec<usize>) {
        if let EK::Func(g) | EK::Closure(g, _) = &e.k {
            out.push(*g);
        }
        parts(e, &mut |x| value(x, out));
    }
    let mut values = vec![];
    p.funcs.iter().for_each(|g| stmts(&g.body, &mut |s| exprs(s).into_iter().for_each(|e| value(e.0, &mut values))));
    let (mut seen, mut todo) = (vec![false; p.funcs.len()], vec![]);
    calls(p, f, &mut todo, &values);
    while let Some(g) = todo.pop() {
        if g == f {
            return true;
        }
        if g < seen.len() && !std::mem::replace(&mut seen[g], true) {
            calls(p, g, &mut todo, &values);
        }
    }
    false
}

/// The local ids of such arrays of function `i`, with their lengths.
pub fn arrays(p: &Prog, i: usize) -> HashMap<usize, i64> {
    let f = &p.funcs[i];
    let mut found = HashMap::new();
    let mut all = 0;
    stmts(&f.body, &mut |s| {
        if let SK::Let(.., e, id) = &s.k {
            let n = match &e.k {
                EK::Array(v) => v.len() as i64,
                EK::Call(_, _, a, Callee::Builtin(B::Array)) => if let EK::Int(n) = a[0].k { n.clamp(0, ONE as i128 + 1) as i64 } else { 0 },
                EK::Call(_, _, a, Callee::Builtin(B::Range)) => match (&a[0].k, &a[1].k) {
                    (EK::Int(x), EK::Int(y)) => (y - x).clamp(0, ONE as i128 + 1) as i64,
                    _ => 0,
                },
                _ => 0,
            };
            if let Ty::Arr(t) = &e.ty {
                let size = n * t.size();
                if n > 0 && scalar(t) && !matches!(**t, Ty::Ptr) && size <= ONE && all + size <= ALL {
                    all += size;
                    found.insert(*id, n);
                }
            }
        }
    });
    if found.is_empty() {
        return found;
    }
    // every use but these lets the array go somewhere else
    fn uses(e: &Expr, found: &mut HashMap<usize, i64>) {
        match &e.k {
            EK::Var(_, id) => drop(found.remove(id)),
            EK::Index(a, k) if var(a).is_some() => uses(k, found),
            EK::Call(_, _, a, Callee::Builtin(B::Len)) if var(&a[0]).is_some() => {}
            _ => parts(e, &mut |x| uses(x, found)),
        }
    }
    stmts(&f.body, &mut |s| {
        for (k, (e, _)) in exprs(s).into_iter().enumerate() {
            if !(k == 0 && matches!(s.k, SK::Each(..)) && var(e).is_some()) {
                uses(e, &mut found);
            }
        }
    });
    if !found.is_empty() && recursive(p, i) {
        found.clear();
    }
    found
}
