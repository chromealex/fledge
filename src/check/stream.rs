//! `for r in q { }` over a stream: a struct whose module has `fn next(q: Q) -> T?`, or `q_next` and `q_stop` for
//! a second stream type `Q` of a module (spec/streams.md). The loop
//! becomes the one that a program would write:
//!
//!     if true {                      // a block; src/conc.rs takes it away
//!         let q' = q                 // STREAM, a name that no program can use
//!         while true {
//!             if let r = next(q') { body } else { ended(q'); break }   // ended: when the module has it
//!         }
//!         stop(q')                   // when the module has it, and q is no variable, field or item
//!     }
//!
//! so that the passes and backends after the checker see nothing new. src/conc.rs also puts `stop(q')` before each
//! `return` out of the loop, once the checker has turned every `?` into one.
use super::*;

impl Checker<'_> {
    /// The loop over `a`, already checked, as plain statements; None (after an error) when `a` is no stream.
    pub(super) fn stream(&mut self, n: &str, nsp: Span, a: &mut Expr, body: &mut Vec<Stmt>) -> Option<SK> {
        let (asp, ty) = (a.sp, a.ty.clone());
        let Ty::Struct(i) = ty else { return None };
        let home = self.homes.0[i];
        let name = self.name(&ty);
        let base = self.structs[i].0.split('[').next().unwrap().to_string();
        let m = format!("`for` loops over an array, a str, a range or a value with a `next`, found {name}");
        let own = home == self.at;
        let write = format!("write `fn next(s: {base}) -> T?`, which gives the next value or none");
        // a module with more than one stream names the functions of the others after them: `files_next(w: Files)`
        let other = format!("{}_", base.to_lowercase());
        let pre = if !matches!(self.over(home, "next", i, &base), Some((true, _))) && matches!(self.over(home, &format!("{other}next"), i, &base), Some((true, _))) { other.as_str() } else { "" };
        let Some((takes, ret)) = self.over(home, &format!("{pre}next"), i, &base) else {
            let place = if own { String::new() } else { format!(" in {}", self.files.all[home].path.rsplit('/').next().unwrap()) };
            self.err("FDG0006", asp, if self.files.all[home].std { m } else { format!("{m}; {write}{place}") });
            return None;
        };
        if !takes {
            self.err("FDG0006", asp, format!("{m}; the function `next` of its module takes something else: {write}"));
            return None;
        }
        // a generic `next` is known only as it is written
        let optional = match &ret {
            Some(t) => matches!(self.wrap_of(t), Some((_, Wrap { err: None, .. }))),
            None => pre.is_empty() && self.generic_next(home).is_some_and(|f| matches!(f.ret, Some(TyEx::Opt(..)))),
        };
        if !optional {
            let got = ret.map_or(String::new(), |t| format!(", not {}", self.name(&t)));
            self.err("FDG0006", asp, format!("`for` over a {name} needs a `next` that returns a T?{got}: the next value, or none at the end"));
            return None;
        }
        let module = if own {
            String::new()
        } else {
            match self.files.all[self.at].uses.iter().find(|u| u.file == Some(home)) {
                Some(u) => format!("{}.", u.name),
                None => {
                    let f = self.files.all[home].path.rsplit('/').next().unwrap().trim_end_matches(".fdg").to_string();
                    self.err("FDG0006", asp, format!("a loop over a {name} calls `{f}.next`; add `use {f}`"));
                    return None;
                }
            }
        };
        // only the loop knows a value that it made itself; a named one may be read on after a `break`
        let named = matches!(a.k, EK::Var(..) | EK::Field(..) | EK::Index(..));
        let stop = !named && matches!(self.over(home, &format!("{pre}stop"), i, &base), Some((true, r)) if r.as_ref().is_none_or(|t| *t == Ty::Void));
        // an empty span: these calls are not in the text, so that editors neither show nor rename them
        let at = Span { e: asp.s, ..asp };
        let call = |f: &str| {
            let q = made(EK::Var(STREAM.into(), 0), asp, Ty::Err);
            made(EK::Call(format!("{module}{f}"), at, vec![q], Callee::Unresolved), asp, Ty::Err)
        };
        let arm = |name: &str, names, body| Arm {
            pats: vec![Pat { k: PK::Name(None, name.into(), nsp, names), sp: nsp }],
            body,
            value: None,
            sp: nsp,
            keys: vec![],
            rest: false,
            binds: vec![],
        };
        let st = |k| Stmt { k, sp: asp };
        let some = arm("?ok", Some(vec![(n.to_string(), nsp)]), std::mem::take(body));
        // `ended(q)` of the module, when it has one, runs when `next` gives none: a stream that ended by an error (fs.lines, csv), instead of looking like one that was read to its end
        // stops the program there (fs.lines, csv), instead of looking like one that was read to its end. It returns
        // a `!`: `ended(q')?` returns the error from a function that returns a T!, and stops the program elsewhere
        let ended = matches!(self.over(home, &format!("{pre}ended"), i, &base), Some((true, _)));
        let mut last = vec![st(SK::Break)];
        if ended {
            let q = made(EK::Call("?end".into(), at, vec![call(&format!("{pre}ended"))], Callee::Unresolved), asp, Ty::Err);
            last.insert(0, st(SK::Expr(q)));
        }
        let each = SK::Match(Match { on: call(&format!("{pre}next")), arms: vec![some, arm("?else", None, last)] });
        let yes = || made(EK::Bool(true), asp, Ty::Bool);
        self.scopes.push(vec![]);
        let q = std::mem::replace(a, made(EK::Known, asp, Ty::Err));
        let id = self.locals.len();
        self.ranges.push(ty.rg());
        self.locals.push(ty);
        self.scopes.last_mut().unwrap().push(Local { name: STREAM.into(), id, mutable: false, kw: None });
        let mut block = vec![st(SK::While(yes(), vec![st(each)]))];
        if stop {
            block.push(st(SK::Expr(call(&format!("{pre}stop")))));
        }
        block.iter_mut().for_each(|s| self.stmt(s));
        self.scopes.pop();
        block.insert(0, st(SK::Let(STREAM.into(), at, at, false, None, q, id)));
        // conc::lower inserts stop before early returns, even in a single-threaded function.
        self.has |= has::CONC;
        Some(SK::If(yes(), block, vec![]))
    }

    /// The type of the items of a stream `t`, from its `next` (or `q_next`) that gives a T?; none for any other type,
    /// and for a generic `next`, which is known only as it is written.
    pub(super) fn stream_item(&self, t: &Ty) -> Option<Ty> {
        let Ty::Struct(i) = t else { return None };
        let (home, base) = (self.homes.0[*i], self.structs[*i].0.split('[').next().unwrap().to_string());
        let other = format!("{}_next", base.to_lowercase());
        let r = [String::from("next"), other].iter().find_map(|f| match self.over(home, f, *i, &base) {
            Some((true, Some(r))) => Some(r),
            _ => None,
        })?;
        match self.wrap_of(&r) {
            Some((_, Wrap { err: None, val, .. })) => Some(val.clone()),
            _ => None,
        }
    }

    /// `map(q, x => f)`, `filter`, `sum`, `count`, `any` or `all` of a stream `q` (`a[0]`, already checked), in one
    /// pass and without an array of its items in between: the loop that a program would write, in a block that
    /// gives the result (spec/streams.md). The loop is that of `for x in q`, so the stream stops when `any` or
    /// `all` leaves early, and a read error is the error of the call, as of the loop.
    pub(super) fn fold(&mut self, e: &mut Expr, b: B, n: &str, item: Ty, mut a: Vec<Expr>) -> Ty {
        const FOLD: &str = "for fold"; // a name that no program can use
        let sp = e.sp;
        let at = Span { e: sp.s, ..sp };
        let mut q = a.remove(0);
        let EK::Fun(ps, body) = a.remove(0).k else { unreachable!() };
        let (x, xsp, _) = ps.into_iter().next().unwrap();
        let body = *body;
        // the type of the function's value, from a copy that is checked here and again in the loop: its errors show once
        let r = if matches!(b, B::Map | B::Sum) {
            let (ne, nw, nl) = (self.errs.len(), self.warns.len(), self.locals.len());
            let mut f = made(EK::Fun(vec![(x.clone(), xsp, 0)], Box::new(body.clone())), sp, Ty::Err);
            let r = self.inline(n, &mut f, std::slice::from_ref(&item), None);
            self.errs.truncate(ne);
            self.warns.truncate(nw);
            self.locals.truncate(nl);
            self.ranges.truncate(nl);
            r
        } else {
            Ty::Bool
        };
        if b == B::Map && r == Ty::Void {
            self.err("FDG0006", body.sp, "this call returns nothing; use a `for` loop");
            return Ty::Err;
        }
        if b == B::Sum && !r.is_integer() && !r.is_float() && !has_err(&r) {
            self.err("FDG0006", body.sp, format!("`sum` adds int or f64 values, found {}", self.name(&r)));
            return Ty::Err;
        }
        let (acc, init) = match b {
            B::Map => (Ty::Arr(Box::new(r.clone())), EK::Array(vec![])),
            B::Filter => (Ty::Arr(Box::new(item.clone())), EK::Array(vec![])),
            B::Sum if r.is_float() => (r.clone(), EK::Float(0.0)),
            B::Sum => (if r == Ty::Int { Ty::Long } else { r.clone() }, EK::Int(0)),
            B::Count => (Ty::Int, EK::Int(0)),
            _ => (Ty::Bool, EK::Bool(b == B::All)),
        };
        self.scopes.push(vec![]);
        let id = self.locals.len();
        self.ranges.push(acc.rg());
        self.locals.push(acc.clone());
        self.scopes.last_mut().unwrap().push(Local { name: FOLD.into(), id, mutable: true, kw: None });
        let st = |k| Stmt { k, sp };
        let v = || made(EK::Var(FOLD.into(), 0), sp, Ty::Err);
        let push = |x: Expr| st(SK::Expr(made(EK::Call("push".into(), at, vec![v(), x], Callee::Builtin(B::Push)), sp, Ty::Err)));
        let set = |x: bool| vec![st(SK::Assign(v(), None, made(EK::Bool(x), sp, Ty::Err))), st(SK::Break)];
        let cond = body.sp;
        let mut each = match b {
            B::Map => vec![push(body)],
            B::Sum => vec![st(SK::Assign(v(), Some(Op::Add), body))],
            B::Filter => vec![st(SK::If(body, vec![push(made(EK::Var(x.clone(), 0), xsp, Ty::Err))], vec![]))],
            B::Count => vec![st(SK::If(body, vec![st(SK::Assign(v(), Some(Op::Add), made(EK::Int(1), sp, Ty::Err)))], vec![]))],
            B::Any => vec![st(SK::If(body, set(true), vec![]))],
            _ => vec![st(SK::If(made(EK::Not(Box::new(body)), cond, Ty::Err), set(false), vec![]))],
        };
        let Some(lp) = self.stream(&x, xsp, &mut q, &mut each) else {
            self.scopes.pop();
            return Ty::Err;
        };
        self.scopes.pop();
        // `map` and `filter` only push into it: as a `let`, own.rs sees that it is one array
        let block = vec![st(SK::Let(FOLD.into(), at, at, !matches!(b, B::Map | B::Filter), None, made(init, sp, acc.clone()), id)), st(lp)];
        let value = made(EK::Var(FOLD.into(), id), sp, acc.clone());
        let arm = Arm { pats: vec![], body: block, value: Some(value), sp, keys: vec![], rest: true, binds: vec![] };
        e.k = EK::Match(Box::new(Match { on: made(EK::Int(0), sp, Ty::Int), arms: vec![arm] }));
        acc
    }

    /// The function `f` of a module: whether its one parameter is struct `i` (`base` without type arguments), and
    /// its result, none for a generic function.
    fn over(&self, home: usize, f: &str, i: usize, base: &str) -> Option<(bool, Option<Ty>)> {
        if let Some((_, ps, r)) = self.funcs.of(home, f) {
            return Some((matches!(&ps[..], [Ty::Struct(s)] if *s == i), Some(r.clone())));
        }
        let g = &self.gen.funcs[*self.gfuncs.of(home, f)?].1;
        Some((matches!(&g.params[..], [(_, _, TyEx::Gen(n, ..))] if n == base), None))
    }
    /// `err` for a struct of the standard library whose module has the function err(q): how to call it here.
    pub(super) fn field_call(&self, i: usize, f: &str) -> Option<String> {
        let home = self.homes.0[i];
        let base = self.structs[i].0.split('[').next().unwrap();
        if f != "err" || !self.files.all[home].std || !matches!(self.over(home, f, i, base), Some((true, _))) {
            return None;
        }
        let u = self.files.all[self.at].uses.iter().find(|u| u.file == Some(home))?;
        Some(format!("{}.{f}", u.name))
    }
    fn generic_next(&self, home: usize) -> Option<&Func> {
        Some(&self.gen.funcs[*self.gfuncs.of(home, "next")?].1)
    }
}
