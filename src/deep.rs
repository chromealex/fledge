//! Which functions of a library (`build --lib`) compare the stack with the limit of the thread when they start, so that
//! deep recursion is FDG1009 and not a crash of the host: the library has no signal handler that could catch one.
//! Those that may run inside another call of themselves, and one in each long chain of the others. The room below
//! the limit (TN_ROOM in runtime.c) is larger than what a chain without a check can take.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// Bytes of stack that functions which call each other may take until one of them has a check.
const CHAIN: i64 = 16 << 10;

fn stmts<'a>(b: &'a [Stmt], f: &mut dyn FnMut(&'a Stmt)) {
    for s in b {
        f(s);
        blocks(s).into_iter().for_each(|x| stmts(x, f));
    }
}

/// For each function: the functions it may call or hand out as values, and whether what it calls may call any function.
fn calls(p: &Prog, host: &[usize]) -> (Vec<Vec<usize>>, Vec<bool>) {
    fn expr(e: &Expr, out: &mut Vec<usize>, unknown: &mut bool) {
        match &e.k {
            EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) | EK::Closure(g, _) => out.push(*g),
            EK::CallFn(..) => *unknown = true,
            EK::Call(_, _, a, _) if a.iter().any(|x| matches!(x.ty, Ty::Fn(..))) => *unknown = true, // a built-in such as map
            _ => {}
        }
        parts(e, &mut |x| expr(x, out, unknown));
    }
    let std = crate::inline::in_std(p);
    p.funcs
        .iter()
        .map(|f| {
            let (mut out, mut unknown) = (vec![], false);
            stmts(&f.body, &mut |s| exprs(s).into_iter().for_each(|e| expr(e.0, &mut out, &mut unknown)));
            out.retain(|g| *g < p.funcs.len());
            out.sort_unstable();
            out.dedup();
            // C of the host or of a `link` line may call Fledge again
            unknown |= out.iter().any(|g| host.contains(g) || p.funcs[*g].ext.is_some() && !std[*g]);
            (out, unknown)
        })
        .unzip()
}

/// The functions that get a check. A circle through function values has a function that calls one, so all of those
/// have it; the other circles are found here (Tarjan's algorithm, with a stack of its own).
/// `host`: functions that an embedding host gives.
pub fn checked(p: &Prog, host: &[usize]) -> Vec<bool> {
    let (calls, mut check) = calls(p, host);
    let n = calls.len();
    let (mut num, mut low, mut on) = (vec![0usize; n], vec![0usize; n], vec![false; n]);
    let mut below = vec![0i64; n]; // bytes until the next check, with the function itself
    let (mut count, mut open, mut todo) = (0, vec![], vec![]);
    for start in 0..n {
        if num[start] > 0 {
            continue;
        }
        todo.push((start, 0));
        'next: while let Some((f, k)) = todo.pop() {
            if k == 0 {
                count += 1;
                (num[f], low[f], on[f]) = (count, count, true);
                open.push(f);
            } else {
                low[f] = low[f].min(low[calls[f][k - 1]]);
            }
            for k in k..calls[f].len() {
                let g = calls[f][k];
                if num[g] == 0 {
                    todo.push((f, k + 1));
                    todo.push((g, 0));
                    continue 'next;
                }
                if on[g] {
                    low[f] = low[f].min(num[g]);
                }
            }
            if low[f] == num[f] {
                // the functions from f on are a circle, or f alone; what they call is done
                let circle = open.split_off(open.iter().rposition(|g| *g == f).unwrap());
                for g in &circle {
                    on[*g] = false;
                    check[*g] |= circle.len() > 1 || calls[*g].contains(g);
                }
                let own = 256 + p.funcs[f].locals.iter().map(|t| t.size().max(8)).sum::<i64>();
                below[f] = own + calls[f].iter().filter(|g| !check[**g]).map(|g| below[*g]).max().unwrap_or(0);
                check[f] |= below[f] > CHAIN;
            }
        }
    }
    check
}
