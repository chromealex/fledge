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
