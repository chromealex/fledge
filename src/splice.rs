//! Three rewrites that let more loops free what their rounds make (spec/memory.md, "Replaced values"). They change no
//! result, and src/own.rs then plans the loops as if the program had been written so.
//!
//! - `splice`: a function that moves or stores a value which exists already (`push(w.dead, remove(w.alive, 0))`,
//!   `u.target = t`) cannot be planned on its own: only its caller knows how old that value is. So a loop that calls it
//!   gets the body of the function in place of the call. Where that cannot be, the loop looks at what it gives
//!   (`own::Lent`).
//! - `last_in_place`: `a[k] = a[len(a)-1]`, then `pop(a)` gives the last item two places for a moment. So it is taken out
//!   first, and stored when k is not its own place.
//! - `rebox`: `if let n = p.free { p.used = n }` stores the `Node?` that is there already, not a new one around `n`.
use crate::ast::*;
use crate::diag::Span;
use crate::fast::{blocks, exprs, parts, scalar, var, Facts};
use std::collections::HashSet;

/// Statements of a function that is called from several places, of one that is called from one place, and how many may
/// be added to one caller
const SMALL: usize = 40;
const ONCE: usize = 400;
const MOST: usize = 1000;
/// and to the whole program, besides half of what it has
const PROGRAM: usize = 2000;

/// For tests (tools/movefuzz.py): FLEDGE_SPLICE=all rewrites wherever it can be done, not only where it helps.
pub(crate) fn everything() -> bool {
    static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALL.get_or_init(|| std::env::var_os("FLEDGE_SPLICE").is_some_and(|v| v == "all"))
}

/// Calls in a loop, of functions that store what exists already into the data of their parameters, become the body of
/// the function. Only such calls: they stop all freeing in the loop as it is (`Facts::pkeep`), so nothing is lost by it.
pub fn splice(p: &mut Prog) {
    if !p.funcs.iter().any(|f| f.ext.is_none() && loops(&f.body)) {
        return;
    }
    // most programs have no function that could be meant: look before the facts are made
    let std = crate::inline::in_std(p);
    let could: Vec<bool> = p.funcs.iter().zip(&std).map(|(f, std)| !std && fits(p, f)).collect();
    if !could.iter().any(|c| *c) || crate::cgen::has_private_region(p) {
        return;
    }
    // a loop can also keep some calls of such functions as they are (`Facts::lent`), but the body in the loop is better: it
    // may get a value of the round. `calls`: the functions that stop nothing when their body cannot be there
    let facts = Facts::unlent(p);
    let calls = Facts::new(p).pkeep;
    let all = everything();
    let bad: Vec<bool> = (0..p.funcs.len()).map(|i| p.funcs[i].ext.is_none() && (all && could[i] || facts.info(i).0.keeps && !facts.pkeep[i])).collect();
    // a loop of the function that frees its rounds by itself would free less as a part of another loop
    let mut bodies: Vec<Option<Vec<Stmt>>> = (0..p.funcs.len()).map(|i| {
        let f = &p.funcs[i];
        if !could[i] || !bad[i] || !all && loops(&f.body) && !crate::own::plan(p, &facts, f, i).loops.is_empty() {
            return None;
        }
        straight(f)
    }).collect();
    let bad: Vec<bool> = bad.iter().zip(&calls).map(|(b, c)| *b && !*c).collect();
    // it helps only when nothing else in the function stops the freeing
    while !all {
        let hopeless: Vec<usize> = (0..bodies.len()).filter(|&i| bodies[i].as_ref().is_some_and(|b| stopped(b, &bad, &bodies))).collect();
        if hopeless.is_empty() {
            break;
        }
        hopeless.into_iter().for_each(|i| bodies[i] = None);
    }
    if bodies.iter().all(|b| b.is_none()) {
        return;
    }
    let mut sites = vec![0; p.funcs.len()];
    p.funcs.iter().for_each(|f| each_call(&f.body, &mut |g, _| sites[g] += 1));
    let sizes: Vec<usize> = bodies.iter().map(|b| b.as_ref().map_or(0, |b| size(b))).collect();
    for i in 0..bodies.len() {
        if sizes[i] > if sites[i] == 1 { ONCE } else { SMALL } {
            bodies[i] = None;
        }
    }
    let from: Vec<From> = p.funcs.iter().zip(bodies).map(|(f, body)| From { body, set: set(&f.body), locals: if f.ext.is_some() { vec![] } else { f.locals.clone() }, nparams: f.nparams, names: f.params.iter().map(|p| p.0.clone()).collect(), has: f.has }).collect();
    let values: Vec<bool> = (0..p.structs.len()).map(|s| p.is_value(&Ty::Struct(s))).collect();
    let venums: Vec<bool> = (0..p.enums.len()).map(|e| p.is_value(&Ty::Enum(e, 0))).collect();
    let value = |t: &Ty| match t {
        Ty::Struct(s) => values[*s],
        Ty::Enum(e, _) => venums[*e],
        _ => false,
    };
    let mut left = PROGRAM + p.funcs.iter().map(|f| size(&f.body)).sum::<usize>() / 2;
    for i in 0..p.funcs.len() {
        // parallel code and other functions that the compiler made stay as they are
        if std[i] || p.funcs[i].ext.is_some() || p.funcs[i].name.contains(" parallel ") || !loops(&p.funcs[i].body) {
            continue;
        }
        let mut body = std::mem::take(&mut p.funcs[i].body);
        let f = &mut p.funcs[i];
        let mut w = Work { from: &from, bad: &bad, value: &value, locals: &mut f.locals, has: &mut f.has, left: MOST.min(left), inside: vec![i] };
        w.block(&mut body, false);
        left -= MOST.min(left) - w.left;
        p.funcs[i].body = body;
    }
}

struct From {
    body: Option<Vec<Stmt>>,
    /// its variables that an assignment sets, also a field or an item of them
    set: HashSet<usize>,
    locals: Vec<Ty>,
    nparams: usize,
    names: Vec<String>,
    has: u8,
}

struct Work<'a> {
    from: &'a [From],
    bad: &'a [bool],
    value: &'a dyn Fn(&Ty) -> bool,
    locals: &'a mut Vec<Ty>,
    has: &'a mut u8,
    /// how many statements may still be added
    left: usize,
    /// the functions whose bodies this is in
    inside: Vec<usize>,
}
impl Work<'_> {
    fn block(&mut self, b: &mut Vec<Stmt>, in_loop: bool) {
        let mut at = 0;
        while at < b.len() {
            if in_loop {
                if let Some(mut new) = self.call(&b[at]) {
                    let g = called(&b[at]).unwrap().0;
                    self.inside.push(g);
                    self.block(&mut new, true);
                    self.inside.pop();
                    let n = new.len();
                    b.splice(at..=at, new);
                    at += n;
                    continue;
                }
            }
            match &mut b[at].k {
                SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => {
                    let free = in_loop || everything() || !self.stopped(x);
                    self.block(x, free);
                }
                SK::If(_, x, y) => {
                    self.block(x, in_loop);
                    self.block(y, in_loop);
                }
                SK::Match(m) => m.arms.iter_mut().for_each(|a| self.block(&mut a.body, in_loop)),
                _ => {}
            }
            at += 1;
        }
    }
    /// Does a call in the body of a loop stop its freeing that cannot be replaced?
    fn stopped(&self, b: &[Stmt]) -> bool {
        let mut stop = false;
        each_call(b, &mut |g, whole| stop |= self.bad[g] && (whole.is_none() || self.from[g].body.is_none() || self.inside.contains(&g)));
        stop
    }
    /// The statements for a call
    fn call(&mut self, s: &Stmt) -> Option<Vec<Stmt>> {
        let (g, args) = called(s)?;
        let f = &self.from[g];
        let body = f.body.as_ref()?;
        let n = size(body);
        if n > self.left || self.inside.contains(&g) || args.len() != f.nparams || args.iter().zip(&f.locals).any(|(a, t)| a.ty != *t) {
            return None;
        }
        self.left -= n;
        let start = self.locals.len();
        self.locals.extend(f.locals.iter().cloned());
        *self.has |= f.has;
        let sp = s.sp;
        // the arguments run once and in their order. A variable or a literal needs no `let`: a function cannot set the
        // variables of its caller
        let mut out = vec![];
        let mut place: Vec<Option<Expr>> = vec![];
        for (k, a) in args.iter().enumerate() {
            let same = matches!(a.k, EK::Var(..) | EK::Int(_) | EK::Bool(_) | EK::Str(_)) && !f.set.contains(&k) && !(self.value)(&a.ty);
            if !same {
                let name = f.names.get(k).cloned().unwrap_or_else(|| format!("arg{k}"));
                out.push(Stmt { k: SK::Let(name, sp, sp, f.set.contains(&k), None, a.clone(), start + k), sp });
            }
            place.push(same.then(|| a.clone()));
        }
        let mut body = body.clone();
        let mut rename = |x: &mut Expr| {
            if let EK::Var(_, v) = &mut x.k {
                match place.get(*v).and_then(|a| a.as_ref()) {
                    Some(a) => *x = Expr { sp: x.sp, ..a.clone() },
                    None => *v += start,
                }
            }
        };
        body.iter_mut().for_each(|s| crate::lift::stmt(s, &mut rename, &mut |v| *v += start));
        // what the function gives back
        if let SK::Return(Some(_)) = body.last()?.k {
            let Some(Stmt { k: SK::Return(Some(e)), .. }) = body.pop() else { unreachable!() };
            let k = match &s.k {
                SK::Let(n, a, b, m, t, _, v) => SK::Let(n.clone(), *a, *b, *m, t.clone(), e, *v),
                SK::Assign(l, op, _) => SK::Assign(l.clone(), *op, e),
                _ => unreachable!(),
            };
            body.push(Stmt { k, sp });
        }
        out.extend(body);
        Some(out)
    }
}

/// The function and the arguments of a statement that is a call of a function which gives nothing, or that puts what a
/// function gives into a variable
fn called(s: &Stmt) -> Option<(usize, &[Expr])> {
    let e = match &s.k {
        SK::Expr(e) if e.ty == Ty::Void => e,
        SK::Let(.., e, _) if e.ty != Ty::Void => e,
        SK::Assign(l, None, e) if var(l).is_some() => e,
        _ => return None,
    };
    match &e.k {
        EK::Call(_, _, a, Callee::User(g)) => Some((*g, a)),
        _ => None,
    }
}

/// Each function that a body calls, with the statement when that is only this call (`called`)
fn each_call(b: &[Stmt], f: &mut dyn FnMut(usize, Option<&Stmt>)) {
    fn expr(e: &Expr, f: &mut dyn FnMut(usize, Option<&Stmt>)) {
        if let EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) | EK::Closure(g, _) = &e.k {
            f(*g, None);
        }
        parts(e, &mut |x| expr(x, f));
    }
    for s in b {
        if let Some((g, args)) = called(s) {
            f(g, Some(s));
            args.iter().for_each(|a| expr(a, f));
        } else {
            exprs(s).into_iter().for_each(|(e, _)| expr(e, f));
        }
        blocks(s).into_iter().for_each(|b| each_call(b, f));
    }
}
fn stopped(b: &[Stmt], bad: &[bool], bodies: &[Option<Vec<Stmt>>]) -> bool {
    let mut stop = false;
    each_call(b, &mut |g, whole| stop |= bad[g] && (whole.is_none() || bodies[g].is_none()));
    stop
}

fn loops(b: &[Stmt]) -> bool {
    b.iter().any(|s| matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..)) || blocks(s).into_iter().any(loops))
}
fn size(b: &[Stmt]) -> usize {
    b.iter().map(|s| 1 + blocks(s).into_iter().map(size).sum::<usize>()).sum()
}
/// The variables that a body sets, or whose fields or items it sets
fn set(b: &[Stmt]) -> HashSet<usize> {
    fn root(e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, v) => Some(*v),
            EK::Field(x, ..) | EK::Index(x, _) => root(x),
            _ => None,
        }
    }
    fn go(b: &[Stmt], out: &mut HashSet<usize>) {
        for s in b {
            if let SK::Assign(l, ..) = &s.k {
                out.extend(root(l));
            }
            blocks(s).into_iter().for_each(|b| go(b, out));
        }
    }
    let mut out = HashSet::new();
    go(b, &mut out);
    out
}

/// May the body of this function stand in another one? Not with parallel code, captured values, objects of Objective-C
/// (their pools go with the function), `delete`, or the line of the call (`requires`).
fn fits(p: &Prog, f: &Func) -> bool {
    fn ok(e: &Expr) -> bool {
        let mut good = !matches!(&e.k, EK::Cap(..) | EK::Known | EK::Generic(..) | EK::Closure(LAMBDA, _) | EK::Call(_, _, _, Callee::Builtin(B::Delete | B::CallLine | B::Conc)));
        parts(e, &mut |x| good = good && ok(x));
        good
    }
    fn body(b: &[Stmt]) -> bool {
        b.iter().all(|s| !matches!(s.k, SK::Conc(_)) && exprs(s).iter().all(|(e, _)| ok(e)) && blocks(s).into_iter().all(body))
    }
    // stores a value that is there already into something
    fn stores(e: &Expr) -> bool {
        match &e.k {
            _ if scalar(&e.ty) || e.ty == Ty::Str => false,
            EK::Struct(_, v) => v.iter().any(|i| stores(&i.val)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().any(stores),
            _ => true,
        }
    }
    fn any(b: &[Stmt]) -> bool {
        b.iter().any(|s| match &s.k {
            SK::Assign(Expr { k: EK::Field(..) | EK::Index(..), .. }, _, r) => stores(r),
            SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push | B::Insert)), .. }) => stores(&a[a.len() - 1]),
            SK::Expr(_) | SK::Let(..) | SK::Assign(..) => called(s).is_some(), // that function may be such a one
            _ => false,
        } || blocks(s).into_iter().any(any))
    }
    f.ext.is_none() && !f.is_test && f.name != "main" && !f.name.contains(' ') && f.nparams == f.params.len()
        && !f.locals.contains(&Ty::Obj) && !p.locals_deleted(f) && any(&f.body) && body(&f.body)
}
impl Prog {
    fn locals_deleted(&self, f: &Func) -> bool {
        f.locals.iter().any(|t| self.deletes(t))
    }
}

/// How a block ends
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// always at its end
    Falls,
    /// always with a `return`
    Never,
    /// one or the other
    Mixed,
}
/// The body without its `return`s: `if c { return }`, `rest` becomes `if c { } else { rest }`. A function that gives a
/// value may have one `return`, at its end. None: it has others.
fn straight(f: &Func) -> Option<Vec<Stmt>> {
    if f.ret_ty != Ty::Void {
        let (last, before) = f.body.split_last()?;
        return (matches!(&last.k, SK::Return(Some(e)) if e.ty == f.ret_ty && !matches!(e.k, EK::Match(_))) && !before.iter().any(returns)).then(|| f.body.clone());
    }
    flat(f.body.clone()).map(|b| b.0)
}
fn returns(s: &Stmt) -> bool {
    // an expression may have a `return` too: `let x = f()? `
    matches!(s.k, SK::Return(_)) || blocks(s).into_iter().any(|b| b.iter().any(returns)) || exprs(s).iter().any(|(e, _)| inner(e))
}
fn inner(e: &Expr) -> bool {
    let mut found = matches!(&e.k, EK::Match(m) if m.arms.iter().any(|a| a.body.iter().any(returns)));
    parts(e, &mut |x| found = found || inner(x));
    found
}
fn flat(b: Vec<Stmt>) -> Option<(Vec<Stmt>, End)> {
    let mut out = vec![];
    let mut it = b.into_iter();
    while let Some(mut s) = it.next() {
        if !returns(&s) {
            out.push(s);
            continue;
        }
        let mut arms: Vec<&mut Vec<Stmt>> = match &mut s.k {
            SK::Return(None) => return Some((out, End::Never)), // nothing after it runs
            SK::If(c, x, y) if !inner(c) => vec![x, y],
            SK::Match(m) if !inner(&m.on) => m.arms.iter_mut().map(|a| &mut a.body).collect(),
            _ => return None, // in a loop or an expression
        };
        let mut ends = vec![];
        for a in &mut arms {
            let (new, end) = flat(std::mem::take(*a))?;
            **a = new;
            ends.push(end);
        }
        let rest: Vec<Stmt> = it.collect();
        let end = if ends.iter().all(|e| *e == End::Never) {
            End::Never
        } else if rest.is_empty() {
            End::Mixed
        } else {
            // the rest goes into the one branch that comes to its end
            let mut open = (0..ends.len()).filter(|i| ends[*i] != End::Never);
            let (k, None) = (open.next()?, open.next()) else { return None };
            if ends[k] == End::Mixed {
                return None;
            }
            let (rest, end) = flat(rest)?;
            arms[k].extend(rest);
            if end == End::Never { End::Never } else { End::Mixed }
        };
        out.push(s);
        return Some((out, end));
    }
    Some((out, End::Falls))
}

/// `a[k] = a[len(a)-1]`, then `pop(a)`, becomes `let last = pop(a)`, then `if k<len(a) { a[k] = last }`. Before it both items
/// are read, so that a wrong index stops the program where it did. Also with `if k<len(a)-1` or `!=` around the store, and
/// with `let n = len(a)-1` before it.
pub fn last_in_place(p: &mut Prog) {
    for i in 0..p.funcs.len() {
        if p.funcs[i].ext.is_some() {
            continue;
        }
        let mut body = std::mem::take(&mut p.funcs[i].body);
        let mut locals = std::mem::take(&mut p.funcs[i].locals);
        lasts(p, &mut body, &mut locals);
        p.funcs[i].body = body;
        p.funcs[i].locals = locals;
    }
}
fn lasts(p: &Prog, b: &mut Vec<Stmt>, locals: &mut Vec<Ty>) {
    let mut at = 0;
    while at < b.len() {
        match &mut b[at].k {
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => lasts(p, x, locals),
            SK::If(_, x, y) => {
                lasts(p, x, locals);
                lasts(p, y, locals);
            }
            SK::Match(m) => m.arms.iter_mut().for_each(|a| lasts(p, &mut a.body, locals)),
            _ => {}
        }
        if let Some(new) = b.get(at + 1).and_then(|next| last_out(p, &b[..at], &b[at], next, locals.len())) {
            let SK::Let(.., x, _) = &new[new.len() - 2].k else { unreachable!() };
            locals.push(x.ty.clone());
            let n = new.len();
            b.splice(at..at + 2, new);
            at += n;
        } else {
            at += 1;
        }
    }
}
/// The statements for the store `s` and the `pop` after it; `last` is the number of the new variable
fn last_out(p: &Prog, before: &[Stmt], s: &Stmt, next: &Stmt, last: usize) -> Option<Vec<Stmt>> {
    /// no item: the store or the `pop` could change it
    fn plain(e: &Expr) -> bool {
        matches!(e.k, EK::Var(..) | EK::Int(_)) || matches!(&e.k, EK::Field(x, ..) if plain(x))
    }
    /// Is the array e another one after an item of some `[T]` is replaced? `n.kids[0].kids` may be, when `n.kids[0]` is n.
    fn moves(e: &Expr, of: &Ty) -> bool {
        match &e.k {
            EK::Field(x, ..) => moves(x, of),
            EK::Index(x, _) => x.ty == *of || moves(x, of),
            _ => false,
        }
    }
    fn same(x: &Expr, y: &Expr) -> bool {
        match (&x.k, &y.k) {
            (EK::Var(_, v), EK::Var(_, w)) => v == w,
            (EK::Int(v), EK::Int(w)) => v == w,
            (EK::Field(x, .., f), EK::Field(y, .., g)) => f == g && same(x, y),
            (EK::Index(x, i), EK::Index(y, j)) => matches!(x.ty, Ty::Arr(_)) && same(x, y) && plain(i) && same(i, j),
            _ => false,
        }
    }
    let SK::Expr(out) = &next.k else { return None };
    let EK::Call(_, _, a, Callee::Builtin(B::Pop)) = &out.k else { return None };
    let a = &a[0];
    let Ty::Arr(item) = &a.ty else { return None };
    if p.is_value(item) || !matches!(**item, Ty::Struct(_) | Ty::Arr(_) | Ty::Map(..) | Ty::Enum(_, 0)) || p.deletes(item) || moves(a, &a.ty) {
        return None;
    }
    let end = |e: &Expr| -> Option<Expr> {
        let minus = |e: &Expr| match &e.k {
            EK::Bin(Op::Sub, l, one) if matches!(one.k, EK::Int(1)) => match &l.k {
                EK::Call(_, _, x, Callee::Builtin(B::Len)) if same(&x[0], a) => Some((**l).clone()),
                _ => None,
            },
            _ => None,
        };
        // other variables may stand between `let n = len(a)-1` and the store, when nothing runs there
        fn quiet(e: &Expr) -> bool {
            let mut ok = !matches!(e.k, EK::Match(_) | EK::CallFn(..) | EK::Call(..)) || matches!(&e.k, EK::Call(_, _, _, Callee::Builtin(B::Len)));
            crate::fast::parts(e, &mut |x| ok &= quiet(x));
            ok
        }
        let EK::Var(_, v) = &e.k else { return minus(e) };
        before.iter().rev().map_while(|s| match &s.k {
            SK::Let(_, _, _, set, _, e, w) if quiet(e) => Some((e, (w == v).then_some(*set))),
            _ => None,
        }).find_map(|(e, is)| is.map(|set| (e, set))).and_then(|(e, set)| if set { None } else { minus(e) })
    };
    let (guard, store) = match &s.k {
        SK::If(c, yes, no) if no.is_empty() && yes.len() == 1 => (Some(c), &yes[0]),
        _ => (None, s),
    };
    let SK::Assign(to, None, from) = &store.k else { return None };
    let (EK::Index(x, k), EK::Index(y, n)) = (&to.k, &from.k) else { return None };
    if !same(x, a) || !same(y, a) || !plain(k) || from.ty != **item {
        return None;
    }
    let len = end(n)?;
    if let Some(c) = guard {
        let EK::Bin(Op::Lt | Op::Ne, l, r) = &c.k else { return None };
        if !same(l, k) || end(r).is_none() {
            return None;
        }
    }
    let new = |k, sp| Stmt { k, sp };
    let reads = vec![new(SK::Expr(from.clone()), store.sp), new(SK::Expr(to.clone()), store.sp)];
    let mut b = match guard {
        Some(c) => vec![new(SK::If(c.clone(), reads, vec![]), s.sp)],
        None => reads,
    };
    let var = Expr { k: EK::Var("last".into(), last), rg: from.rg, ..from.clone() };
    b.push(new(SK::Let("last".into(), next.sp, next.sp, false, None, out.clone(), last), next.sp));
    let c = Expr { k: EK::Bin(Op::Lt, k.clone(), Box::new(len)), sp: store.sp, ty: Ty::Bool, paren: false, height: 1, rg: ANY };
    b.push(new(SK::If(c, vec![new(SK::Assign(to.clone(), None, var), store.sp)], vec![]), store.sp));
    Some(b)
}
/// `if let n = p.free { p.used = n }`: the value for `p.used` is a `Node?` with n in it. The one that `p.free` gave is
/// the same, as enums never change, so it goes there, and no new one of 16 bytes is made:
/// `let top = p.free`, `if let n = top { p.used = top }`. Only where the function stores a whole value of that type
/// already (`p.free = n.next`): loops do not free such values then (`own::aliases`), and else they would no more.
pub fn rebox(p: &mut Prog) {
    // enum types whose values are boxes that only the regions free
    let fits: Vec<bool> = (0..p.enums.len()).map(|e| {
        !p.is_value(&Ty::Enum(e, 0)) && p.enums[e].names == "some none" && matches!(&p.enums[e].variants[0].tys[..], [t @ (Ty::Struct(_) | Ty::Arr(_) | Ty::Map(..))] if !p.is_value(t) && !p.deletes(t))
    }).collect();
    if !fits.contains(&true) {
        return;
    }
    let mut looked = false;
    for i in 0..p.funcs.len() {
        let f = &p.funcs[i];
        if f.ext.is_some() || f.name.contains(" parallel ") {
            continue;
        }
        if !f.locals.iter().any(|t| matches!(t, Ty::Struct(_) | Ty::Arr(_) | Ty::Map(..))) {
            continue;
        }
        let mut whole = HashSet::new();
        stored(&f.body, &fits, &mut whole);
        if whole.is_empty() && !everything() {
            continue;
        }
        if !std::mem::replace(&mut looked, true) && crate::cgen::has_private_region(p) {
            return;
        }
        let f = &mut p.funcs[i];
        let set = set_whole(&f.body);
        let mut body = std::mem::take(&mut f.body);
        boxes(&mut body, &whole, &set, &mut f.locals);
        f.body = body;
    }
}
fn set_whole(b: &[Stmt]) -> HashSet<usize> {
    let mut out = HashSet::new();
    for s in b {
        if let SK::Assign(l, ..) = &s.k {
            out.extend(var(l));
        }
        blocks(s).into_iter().for_each(|b| out.extend(set_whole(b)));
    }
    out
}
/// The enums of which a value that exists already is stored into a field or an item
fn stored(b: &[Stmt], fits: &[bool], out: &mut HashSet<usize>) {
    fn value(e: &Expr, fits: &[bool], out: &mut HashSet<usize>) {
        match (&e.k, &e.ty) {
            (EK::Struct(_, v), _) => v.iter().for_each(|i| value(&i.val, fits, out)),
            (EK::Var(..) | EK::Field(..) | EK::Index(..), Ty::Enum(e, _)) if fits[*e] => { out.insert(*e); }
            _ => {}
        }
    }
    for s in b {
        match &s.k {
            SK::Assign(Expr { k: EK::Field(..) | EK::Index(..), .. }, None, r) => value(r, fits, out),
            SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push | B::Insert)), .. }) => value(&a[a.len() - 1], fits, out),
            _ => {}
        }
        blocks(s).into_iter().for_each(|b| stored(b, fits, out));
    }
}
fn boxes(b: &mut Vec<Stmt>, whole: &HashSet<usize>, set: &HashSet<usize>, locals: &mut Vec<Ty>) {
    let mut at = 0;
    while at < b.len() {
        let mut top = None;
        if let SK::Match(m) = &mut b[at].k {
            if let (Ty::Enum(en, _), EK::Var(..) | EK::Field(..) | EK::Index(..)) = (&m.on.ty, &m.on.k) {
                let en = *en;
                // a variable that nothing sets can be stored itself
                let own = var(&m.on).filter(|v| !set.contains(v));
                let (v, ty, sp) = (own.unwrap_or(locals.len()), m.on.ty.clone(), m.on.sp);
                let is = |x: &Expr, n: usize| x.ty == ty && matches!(&x.k, EK::Variant(e, 0, a) if *e == en && matches!(&a[..], [a] if var(a) == Some(n)));
                let name = match &m.on.k {
                    EK::Var(n, _) if own.is_some() => n.clone(),
                    _ => format!("top{v}"),
                };
                let new = Expr { k: EK::Var(name.clone(), v), sp, ty: ty.clone(), paren: false, height: 0, rg: m.on.rg };
                let mut found = false;
                if whole.contains(&en) || everything() {
                    for a in &mut m.arms {
                        let ([Key::Int(0)], [(0, n)]) = (&a.keys[..], &a.binds[..]) else { continue };
                        if !set.contains(n) {
                            let n = *n;
                            assigned(&mut a.body, &mut |x| if is(x, n) {
                                *x = Expr { sp: x.sp, ..new.clone() };
                                found = true;
                            });
                        }
                    }
                }
                if found && own.is_none() {
                    locals.push(ty.clone());
                    let on = std::mem::replace(&mut m.on, new);
                    top = Some((name, sp, on, v));
                }
            }
        }
        if let Some((name, sp, on, v)) = top {
            let s: Span = b[at].sp;
            b.insert(at, Stmt { k: SK::Let(name, sp, sp, false, None, on, v), sp: s });
            at += 1;
        }
        match &mut b[at].k {
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => boxes(x, whole, set, locals),
            SK::If(_, x, y) => {
                boxes(x, whole, set, locals);
                boxes(y, whole, set, locals);
            }
            SK::Match(m) => m.arms.iter_mut().for_each(|a| boxes(&mut a.body, whole, set, locals)),
            _ => {}
        }
        at += 1;
    }
}
/// Calls `f` for the values that go into a field or an item, and the fields of a struct literal there
fn assigned(b: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    fn value(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
        f(e);
        if let EK::Struct(_, v) = &mut e.k {
            v.iter_mut().for_each(|i| value(&mut i.val, f));
        }
    }
    for s in b {
        match &mut s.k {
            SK::Assign(Expr { k: EK::Field(..) | EK::Index(..), .. }, None, r) => value(r, f),
            SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push | B::Insert)), .. }) => {
                let n = a.len() - 1;
                value(&mut a[n], f);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => assigned(x, f),
            SK::If(_, x, y) => {
                assigned(x, f);
                assigned(y, f);
            }
            SK::Match(m) => m.arms.iter_mut().for_each(|a| assigned(&mut a.body, f)),
            _ => {}
        }
    }
}
