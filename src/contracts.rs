//! Contracts (spec/contracts.md): `requires`, `ensures` and struct `invariant` clauses become ordinary code
//! before checking, so the JIT, the C build and both interpreters run the same checks.
//!
//! - `requires`: `if !(cond) { ?contract(...) }` at the start of the body.
//! - `ensures`, and the invariant of a parameter whose fields the function assigns: checked at every `return`,
//!   which becomes `let ret'1: T = value`, the checks with `result` bound to it, `return ret'1`; and at the end of
//!   a function without a result. No extra call, so no extra cost in the JIT. `old(x)` is a `let` at the start.
//! - `invariant` of struct S: a function `S'inv(it') -> S` checks it and gives the value back; every literal of
//!   S is wrapped in a call of it. After type checking, stores to fields call the same check.
//!
//! `?contract(text, label, value, ...)` is turned by the checker into one message (check.rs `contract_text`).
use crate::ast::*;
use crate::conc::{walk, walk_expr};
use crate::diag::{Diag, Span};
use crate::parser::ex;
use std::collections::HashMap;

const KIND: [&str; 3] = ["requires", "ensures", "invariant"];
const IT: &str = "it'";

fn var(n: &str, sp: Span) -> Expr {
    ex(EK::Var(n.into(), 0), sp)
}
fn call(n: &str, sp: Span, args: Vec<Expr>) -> Expr {
    ex(EK::Call(n.into(), sp, args, Callee::Unresolved), sp)
}
fn st(k: SK, sp: Span) -> Stmt {
    Stmt { k, sp }
}

/// The source text of `sp` on one line.
fn text(src: &str, sp: Span) -> String {
    src.get(sp.s..sp.e).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An expression that is cheap and cannot fail, so the message may compute it again: names, fields, numbers,
/// `+ - *`, comparisons and len, abs, min and max.
fn simple(e: &Expr) -> bool {
    match &e.k {
        EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) => true,
        EK::Field(x, ..) | EK::Neg(x) | EK::Not(x) => simple(x),
        EK::Bin(op, a, b) => !matches!(op, Op::Div | Op::Rem) && simple(a) && simple(b),
        EK::Call(n, _, a, _) => matches!((n.as_str(), a.len()), ("len" | "abs", 1) | ("min" | "max", 2)) && a.iter().all(simple),
        _ => false,
    }
}
fn is_leaf(e: &Expr) -> bool {
    matches!(e.k, EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_))
}

/// Whether `e` uses the name `n` (not inside an inline function, whose parameters may hide it).
fn uses(e: &Expr, n: &str) -> bool {
    let mut found = false;
    let mut e = e.clone();
    walk_expr(&mut e, &mut |x| found |= matches!(&x.k, EK::Var(m, _) if m == n), &mut |_| {});
    found
}
fn calls(e: &Expr, n: &str) -> Option<Span> {
    let mut found = None;
    let mut e = e.clone();
    walk_expr(&mut e, &mut |x| {
        if let EK::Call(m, sp, _, _) = &x.k {
            if m == n {
                found = Some(*sp);
            }
        }
    }, &mut |_| {});
    found
}

/// Replaces each name for which `to` gives an expression.
fn rename(e: &mut Expr, to: &dyn Fn(&str, Span) -> Option<Expr>) {
    walk_expr(e, &mut |x| {
        if let EK::Var(n, _) = &x.k {
            if let Some(r) = to(n, x.sp) {
                *x = r;
            }
        }
    }, &mut |_| {});
}

/// A struct with an invariant: its name, the function that checks it, its fields and clauses.
struct Inv {
    name: String,
    sp: Span,
    fields: Vec<String>,
    clauses: Vec<Clause>,
}

struct Lower<'a> {
    src: &'a str,
    errs: Vec<Diag>,
    /// the function being lowered starts with `let at'line = ?call_line()`
    at_line: bool,
    /// the checks at the return of functions in other files than the struct, in the file of the struct
    made: Vec<Func>,
}
/// The invariants by file and name of the struct, and the file that a `use` of a file names.
struct Invs<'a> {
    all: HashMap<(usize, String), Inv>,
    used: &'a dyn Fn(usize, &str) -> Option<usize>,
}
impl Invs<'_> {
    /// The invariant of the struct that `file` calls `n`: `Range`, or `shapes.Range` of another file.
    fn find(&self, file: usize, n: &str) -> Option<&Inv> {
        let (file, n) = match n.split_once('.') {
            Some((m, x)) => ((self.used)(file, m)?, x),
            None => (file, n),
        };
        self.all.get(&(file, n.to_string()))
    }
}

impl Lower<'_> {
    /// `if !(cond) { ?contract(...) }` for clause `c` of `owner`. `cond` is the clause as it runs here; `names`
    /// are the names worth showing: as `cond` or the clause writes them, the label, and the value here.
    fn check(&self, c: &Clause, cond: Expr, owner: &str, names: &[(String, String, Expr)]) -> Stmt {
        let (cond, mut args) = self.parts(c, cond, owner, names);
        let sp = c.sp;
        // a false `requires` is the caller's mistake: the error shows the line of the call
        let at = if c.kind == REQUIRES && self.at_line { var("at'line", sp) } else { ex(EK::Int(0), sp) };
        args.insert(1, at);
        let fail = st(SK::Expr(call("?contract", sp, args)), sp);
        st(SK::If(ex(EK::Not(Box::new(cond)), sp), vec![fail], vec![]), sp)
    }
    /// The condition to test, and the arguments of `?contract` and `?contract_msg`: the message, then labels and values.
    fn parts(&self, c: &Clause, cond: Expr, owner: &str, names: &[(String, String, Expr)]) -> (Expr, Vec<Expr>) {
        let sp = c.sp;
        let mut labels: Vec<(String, Expr)> = vec![];
        let mut add = |l: String, v: Expr| {
            if !labels.iter().any(|x| x.0 == l) {
                labels.push((l, v));
            }
        };
        // names in the order they come
        let mut seen = vec![];
        for mut probe in [c.e.clone(), cond.clone()] {
            walk_expr(&mut probe, &mut |x| {
                if let EK::Var(n, _) = &x.k {
                    if !seen.contains(n) {
                        seen.push(n.clone());
                    }
                }
            }, &mut |_| {});
        }
        // sides of comparisons that are more than a name: `len(xs)`, `a + b`, `p.x`
        let mut sides = vec![];
        fn parts<'e>(e: &'e Expr, cond: &'e Expr, out: &mut Vec<(&'e Expr, &'e Expr)>) {
            match (&e.k, &cond.k) {
                (EK::Bin(Op::And | Op::Or, a, b), EK::Bin(_, x, y)) => {
                    parts(a, x, out);
                    parts(b, y, out);
                }
                (EK::Not(a), EK::Not(x)) => parts(a, x, out),
                (EK::Bin(op, a, b), EK::Bin(_, x, y)) if op.is_cmp() => {
                    for (s, t) in [(&**a, &**x), (&**b, &**y)] {
                        if !is_leaf(s) && simple(t) {
                            out.push((s, t));
                        }
                    }
                }
                _ => {}
            }
        }
        parts(&c.e, &cond, &mut sides);
        for n in &seen {
            if let Some((_, l, v)) = names.iter().find(|x| x.0 == *n) {
                add(l.clone(), v.clone());
            }
        }
        for (s, t) in sides {
            add(text(self.src, s.sp), t.clone());
        }
        // a broken promise: the arguments too
        if c.kind == ENSURES {
            for (n, l, v) in names {
                if !n.starts_with("old'") && n != "result" {
                    add(l.clone(), v.clone());
                }
            }
        }
        // "invariant lo <= hi of Range failed after widen": `owner` may hold a tab before what follows "failed"
        let (owner, after) = owner.split_once('\t').unwrap_or((owner, ""));
        let msg = format!("{} {} of {owner} failed{after}", KIND[c.kind as usize], text(self.src, c.e.sp));
        let mut args = vec![ex(EK::Str(msg), sp)];
        for (l, v) in labels {
            args.push(ex(EK::Str(l), sp));
            args.push(v);
        }
        (cond, args)
    }

    /// Contracts of function `f` (generic with `tps`). Gives the new function that checks them, if one is needed.
    fn func(&mut self, f: &mut Func, cs: &[&Clause], invs: &Invs, file: usize, shader: bool) {
        let req: Vec<&Clause> = cs.iter().copied().filter(|c| c.kind == REQUIRES).collect();
        let ens: Vec<&Clause> = cs.iter().copied().filter(|c| c.kind == ENSURES).collect();
        if shader && !cs.is_empty() {
            self.errs.push(Diag::new("FDG0002", cs[0].sp, "contracts do not work on shader functions; use `assert` in a test"));
            return;
        }
        let value = match &f.ret {
            None | Some(TyEx::Res(None, ..)) => false,
            Some(_) => true,
        };
        let mut bad = false;
        for c in &req {
            if uses(&c.e, "result") && !f.params.iter().any(|p| p.0 == "result") {
                self.errs.push(Diag::new("FDG0005", c.e.sp, "`result` is the result of the function, known only in `ensures`"));
                bad = true;
            }
            if let Some(sp) = calls(&c.e, "old") {
                self.errs.push(Diag::new("FDG0002", sp, "`old(x)` is the value of x when the function was called; it works only in `ensures`"));
                bad = true;
            }
        }
        for c in &ens {
            // Eiffel's Result
            if !f.params.iter().any(|p| p.0 == "Result") {
                let mut e = c.e.clone();
                walk_expr(&mut e, &mut |x| {
                    if matches!(&x.k, EK::Var(n, _) if n == "Result") {
                        self.errs.push(Diag::new("FDG0003", x.sp, "the result is called `result`").fix(x.sp.s, x.sp.e, "result"));
                        bad = true;
                    }
                }, &mut |_| {});
            }
            if let Some(p) = f.params.iter().find(|p| p.0 == "result") {
                self.errs.push(Diag::new("FDG0004", p.1, "in a function with `ensures`, `result` is the name of its result; rename this parameter"));
                bad = true;
            } else if !value && uses(&c.e, "result") {
                self.errs.push(Diag::new("FDG0005", c.e.sp, format!("`result`: {} gives no value", f.name)));
                bad = true;
            }
        }
        if bad {
            return;
        }
        // parameters of a struct with an invariant whose fields the function assigns
        let mut keep: Vec<(String, &Inv, Option<String>)> = vec![];
        for (n, _, t) in &f.params {
            if let TyEx::Name(t, _) = t {
                if let Some(inv) = invs.find(file, t).filter(|_| assigns(&f.body, n)) {
                    keep.push((n.clone(), inv, t.split_once('.').map(|m| m.0.to_string())));
                }
            }
        }
        let names: Vec<(String, String, Expr)> = f.params.iter().map(|p| (p.0.clone(), p.0.clone(), var(&p.0, p.1))).collect();
        let owner = f.name.clone();
        // the line of the call, which callers give by their last argument (check.rs `line_arg`)
        self.at_line = !req.is_empty() && !f.params.is_empty();
        let take = self.at_line.then(|| st(SK::Let("at'line".into(), f.sp, f.sp, false, None, call("?call_line", f.sp, vec![]), 0), f.sp));
        if ens.is_empty() && keep.is_empty() {
            let checks: Vec<Stmt> = take.into_iter().chain(req.iter().map(|c| self.check(c, c.e.clone(), &owner, &names))).collect();
            f.body.splice(0..0, checks);
            return;
        }
        let sp = f.sp;
        let mut pre: Vec<Stmt> = take.into_iter().chain(req.iter().map(|c| self.check(c, c.e.clone(), &owner, &names))).collect();
        // a parameter that the body hides with a name of its own: the checks at a return read a copy
        let mut copies: Vec<(String, String)> = vec![];
        for (n, psp, _) in &f.params {
            if hides(&f.body, n) {
                let c = format!("{n}'0");
                pre.push(st(SK::Let(c.clone(), *psp, *psp, false, None, var(n, *psp), 0), *psp));
                copies.push((n.clone(), c));
            }
        }
        let to = |x: &str, sp: Span| copies.iter().find(|c| c.0 == x).map(|c| var(&c.1, sp));
        let mut names: Vec<(String, String, Expr)> = f.params.iter().map(|p| (p.0.clone(), p.0.clone(), to(&p.0, p.1).unwrap_or_else(|| var(&p.0, p.1)))).collect();
        // old(x): its value at the call
        let mut ens_conds = vec![];
        for c in &ens {
            let mut cond = c.e.clone();
            let mut olds = vec![];
            walk_expr(&mut cond, &mut |x| {
                if let EK::Call(n, _, a, Callee::Unresolved) = &mut x.k {
                    if n == "old" && a.len() == 1 {
                        let k = format!("old'{}", olds.len() + names.len());
                        let v = a.pop().unwrap();
                        olds.push((k.clone(), v, x.sp, text(self.src, x.sp)));
                        *x = var(&k, x.sp);
                    }
                }
            }, &mut |_| {});
            for (k, v, osp, label) in olds {
                pre.push(st(SK::Let(k.clone(), osp, osp, false, None, v, 0), osp));
                names.push((k.clone(), label, var(&k, osp)));
            }
            rename(&mut cond, &to);
            ens_conds.push(cond);
        }
        if value {
            names.push(("result".into(), "result".into(), var("result", sp)));
        }
        // what is checked at every return
        let mut checks: Vec<Stmt> = ens.iter().zip(ens_conds).map(|(c, cond)| self.check(c, cond, &owner, &names)).collect();
        // the invariant of a struct whose fields the function changed, named after the function
        for (n, inv, module) in keep {
            let v = to(&n, sp).unwrap_or_else(|| var(&n, sp));
            let it = if module.is_some() { var(IT, inv.sp) } else { v.clone() };
            let field = |x: &str, sp: Span| inv.fields.iter().any(|f| f == x).then(|| ex(EK::Field(Box::new(Expr { sp, ..it.clone() }), x.into(), sp, 0), sp));
            let names: Vec<(String, String, Expr)> = inv.fields.iter().map(|f| (f.clone(), format!("{n}.{f}"), field(f, sp).unwrap())).collect();
            let mut own = vec![];
            for c in &inv.clauses {
                let mut cond = c.e.clone();
                rename(&mut cond, &field);
                own.push(self.check(c, cond, &format!("{}\t when {owner} returned", inv.name), &names));
            }
            let Some(m) = module else {
                checks.extend(own);
                continue;
            };
            // the clause means what its names mean in the file of the struct, so the check is a function there
            let name = format!("{}'after{}", inv.name, self.made.len());
            self.made.push(func(name.clone(), inv.sp, TyEx::Name(inv.name.clone(), inv.sp), None, own));
            checks.push(st(SK::Expr(call(&format!("{m}.{name}"), sp, vec![v])), sp));
        }
        let ret = f.ret.clone();
        let optional = matches!(ret, Some(TyEx::Opt(..) | TyEx::Res(..)));
        let mut k = 0;
        let mut make = |e: Option<Expr>, rsp: Span| -> Vec<Stmt> {
            let Some(e) = e.filter(|_| value) else {
                let mut v = checks.clone();
                v.push(st(SK::Return(None), rsp));
                return v;
            };
            k += 1;
            let r = format!("ret'{k}");
            let mut v = vec![st(SK::Let(r.clone(), rsp, rsp, false, ret.clone(), e, 0), rsp)];
            let ok = |body: Vec<Stmt>| Arm { pats: vec![Pat { k: PK::Name(None, "?ok".into(), rsp, Some(vec![("result".into(), rsp)])), sp: rsp }], body, value: None, sp: rsp, keys: vec![], rest: false, binds: vec![] };
            let no = Arm { pats: vec![Pat { k: PK::Name(None, "?else".into(), rsp, None), sp: rsp }], body: vec![], value: None, sp: rsp, keys: vec![], rest: false, binds: vec![] };
            if optional {
                // ensures hold when there is a value; a none or an error goes back unchecked
                v.push(st(SK::Match(Match { on: var(&r, rsp), arms: vec![ok(checks.clone()), no] }), rsp));
            } else {
                // in a block of its own: the body may have a `result` of its own
                let mut inner = vec![st(SK::Let("result".into(), rsp, rsp, false, None, var(&r, rsp), 0), rsp)];
                inner.extend(checks.iter().cloned());
                v.push(st(SK::If(ex(EK::Bool(true), rsp), inner, vec![]), rsp));
            }
            v.push(st(SK::Return(Some(var(&r, rsp))), rsp));
            v
        };
        returns(&mut f.body, &mut make);
        if !value && !matches!(f.body.last(), Some(Stmt { k: SK::Return(_), .. })) {
            f.body.extend(checks.iter().cloned());
        }
        f.body.splice(0..0, pre);
    }
}

/// Replaces every `return` in `b`, also in blocks and arms, by what `make` gives for its value.
fn returns(b: &mut Vec<Stmt>, make: &mut dyn FnMut(Option<Expr>, Span) -> Vec<Stmt>) {
    fn arms(e: &mut Expr, make: &mut dyn FnMut(Option<Expr>, Span) -> Vec<Stmt>) {
        if let EK::Match(m) = &mut e.k {
            m.arms.iter_mut().for_each(|a| returns(&mut a.body, make));
        }
    }
    let mut i = 0;
    while i < b.len() {
        match &mut b[i].k {
            SK::If(_, x, y) => {
                returns(x, make);
                returns(y, make);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => returns(x, make),
            SK::Match(m) => m.arms.iter_mut().for_each(|a| returns(&mut a.body, make)),
            SK::Let(.., e, _) | SK::Assign(_, _, e) | SK::Expr(e) | SK::Return(Some(e)) => arms(e, make),
            SK::Conc(c) => {
                if let Conc::Lock { body, .. } = &mut **c {
                    returns(body, make);
                }
            }
            _ => {}
        }
        if let SK::Return(e) = &mut b[i].k {
            let (e, sp) = (e.take(), b[i].sp);
            let new = make(e, sp);
            let n = new.len();
            b.splice(i..i + 1, new);
            i += n;
        } else {
            i += 1;
        }
    }
}

/// Whether `b` declares the name `n` anywhere: a `let`, a loop variable, a name in a pattern.
fn hides(b: &[Stmt], n: &str) -> bool {
    fn arms(m: &Match, n: &str) -> bool {
        m.arms.iter().any(|a| a.pats.iter().any(|p| matches!(&p.k, PK::Name(_, _, _, Some(v)) if v.iter().any(|x| x.0 == n))) || hides(&a.body, n))
    }
    fn value(e: &Expr, n: &str) -> bool {
        matches!(&e.k, EK::Match(m) if arms(m, n))
    }
    b.iter().any(|s| match &s.k {
        SK::Let(x, _, _, _, _, e, _) => x == n || value(e, n),
        SK::For(x, _, _, _, body, _) | SK::Each(x, _, _, body, _) => x == n || hides(body, n),
        SK::If(_, x, y) => hides(x, n) || hides(y, n),
        SK::While(_, x) => hides(x, n),
        SK::Match(m) => arms(m, n),
        SK::Assign(_, _, e) | SK::Expr(e) | SK::Return(Some(e)) => value(e, n),
        SK::Conc(c) => match &**c {
            Conc::For { name, body, .. } | Conc::Lock { name, body, .. } => name == n || hides(body, n),
            Conc::Block { lines, .. } => lines.iter().any(|l| l.name.as_ref().is_some_and(|x| x.0 == n)),
        },
        _ => false,
    })
}

impl Lower<'_> {
    /// Kotlin's `require(x > 0)` and Swift's `precondition(x > 0)` at the start of a body, unless the program has
    /// such a function: FDG0003 with fixes that move them into the signature as `requires x > 0`.
    fn preconditions(&mut self, p: &mut Prog, all: &mut Vec<Clause>) {
        let user = |n: &str| p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)).any(|f| f.name == n);
        let words: Vec<&str> = ["require", "precondition"].into_iter().filter(|w| !user(w)).collect();
        if words.is_empty() {
            return;
        }
        let src = self.src;
        for f in p.funcs.iter_mut().filter(|f| !f.is_test && f.ext.is_none()).chain(p.gfuncs.iter_mut().map(|g| &mut g.1)) {
            let mut conds = vec![];
            while let Some(s) = f.body.first() {
                let SK::Expr(Expr { k: EK::Call(n, _, a, Callee::Unresolved), .. }) = &s.k else { break };
                if !words.contains(&n.as_str()) || a.is_empty() || a.len() > 2 {
                    break;
                }
                let start = src[..s.sp.s].rfind('\n').map_or(0, |i| i + 1);
                let end = src[s.sp.e..].find('\n').map_or(src.len(), |i| s.sp.e + i + 1);
                let alone = src[start..s.sp.s].trim().is_empty() && src[s.sp.e..end].trim().is_empty();
                let (ds, de) = if alone { (start, end) } else { (s.sp.s, s.sp.e) };
                let m = format!("write `requires {}` after the signature of {}; `{n}` is not a function here", text(src, a[0].sp), f.name);
                self.errs.push(Diag::new("FDG0003", s.sp, m).fix(ds, de, ""));
                conds.push((a[0].clone(), s.sp));
                f.body.remove(0);
            }
            if conds.is_empty() {
                continue;
            }
            // one fix puts all of them before the `{` of the body
            if let Some(brace) = src[..conds[0].1.s].rfind('{') {
                let t: String = conds.iter().map(|(e, _)| format!("requires {} ", text(src, e.sp))).collect();
                let at = Span { s: brace, e: brace + 1, line: conds[0].1.line };
                self.errs.push(Diag::new("FDG0003", at, "preconditions go after the signature").fix(brace, brace, t));
            }
            for (e, sp) in conds {
                all.push(Clause { kind: REQUIRES, e, sp, on: f.sp });
            }
        }
    }
}

/// A function of one parameter, the struct, at the place of the struct.
fn func(name: String, sp: Span, ty: TyEx, ret: Option<TyEx>, body: Vec<Stmt>) -> Func {
    Func { name, sp, params: vec![(IT.into(), sp, ty)], ret, body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 }
}

/// Whether `b` assigns to a field of the variable `n` or of another name of it, as in `n.x = 1` or `n.a.b += 2`.
fn assigns(b: &[Stmt], n: &str) -> bool {
    fn root(e: &Expr) -> Option<&str> {
        match &e.k {
            EK::Var(n, _) => Some(n),
            EK::Field(x, ..) | EK::Index(x, _) => root(x),
            _ => None,
        }
    }
    fn scan(b: &[Stmt], aliases: &mut std::collections::HashSet<String>, changed: &mut bool) -> bool {
        let mut writes = false;
        for s in b {
            match &s.k {
                SK::Let(name, .., e, _) => {
                    if root(e).is_some_and(|r| aliases.contains(r)) {
                        *changed |= aliases.insert(name.clone());
                    }
                }
                SK::Assign(l, op, r) => {
                    if matches!(l.k, EK::Field(..) | EK::Index(..)) && root(l).is_some_and(|r| aliases.contains(r)) {
                        writes = true;
                    }
                    if op.is_none() {
                        if let EK::Var(name, _) = &l.k {
                            if root(r).is_some_and(|r| aliases.contains(r)) {
                                *changed |= aliases.insert(name.clone());
                            }
                        }
                    }
                }
                SK::If(_, x, y) => { writes |= scan(x, aliases, changed); writes |= scan(y, aliases, changed); }
                SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => writes |= scan(x, aliases, changed),
                SK::Match(m) => { for a in &m.arms { writes |= scan(&a.body, aliases, changed); } }
                SK::Conc(c) => match &**c {
                    Conc::For { body, .. } | Conc::Lock { body, .. } => writes |= scan(body, aliases, changed),
                    Conc::Block { .. } => {}
                },
                _ => {}
            }
        }
        writes
    }
    // Before type checking, names are not unique slots. Union rather than kill
    // aliases across branches/shadowing: extra checks are safer than missed ones.
    let mut aliases = std::collections::HashSet::from([n.to_string()]);
    loop {
        let mut changed = false;
        if scan(b, &mut aliases, &mut changed) { return true; }
        if !changed { break; }
    }
    // a function that only passes it on is not one of them: what it calls has a check of its own
    false
}

/// Turns the contracts of `p` into code. `level`: 0 none (`--no-contracts`), 1 only `requires` (release builds),
/// 2 all. `at` gives the file of a place in the source; `derived` is the file of json and config readers.
pub fn lower(p: &mut Prog, src: &str, level: u8, at: &dyn Fn(usize) -> usize, used: &dyn Fn(usize, &str) -> Option<usize>, derived: Option<usize>) -> Vec<Diag> {
    let mut all = std::mem::take(&mut p.contracts);
    p.specs = all.clone();
    all.retain(|c| c.kind <= INVARIANT);
    match level {
        0 => all.clear(),
        1 => all.retain(|c| c.kind == REQUIRES),
        _ => {}
    }
    let mut l = Lower { src, errs: vec![], at_line: false, made: vec![] };
    l.preconditions(p, &mut all);
    // invariants: file and name of the struct -> its check
    let mut invs = Invs { all: HashMap::new(), used };
    let mut made = vec![];
    for s in &p.structs {
        let cs: Vec<&Clause> = all.iter().filter(|c| c.kind == INVARIANT && c.on == s.sp).collect();
        if cs.is_empty() {
            continue;
        }
        let sp = s.sp;
        let fields: Vec<String> = s.fields.iter().map(|f| f.0.clone()).collect();
        let to = |n: &str, sp: Span| fields.iter().any(|f| f == n).then(|| ex(EK::Field(Box::new(var(IT, sp)), n.into(), sp, 0), sp));
        let names: Vec<(String, String, Expr)> = fields.iter().map(|f| (f.clone(), f.clone(), to(f, sp).unwrap())).collect();
        let mut body = vec![];
        for c in &cs {
            let mut cond = c.e.clone();
            rename(&mut cond, &to);
            body.push(l.check(c, cond, &s.name, &names));
        }
        body.push(st(SK::Return(Some(var(IT, sp))), sp));
        let name = format!("{}'inv", s.name);
        let ty = TyEx::Name(s.name.clone(), sp);
        made.push(func(name, sp, ty.clone(), Some(ty), body));
        // for the readers of json and config: the message, or "" when it holds
        let mut body = vec![];
        for c in &cs {
            let mut cond = c.e.clone();
            rename(&mut cond, &to);
            let (cond, args) = l.parts(c, cond, &s.name, &names);
            let give = st(SK::Return(Some(call("?contract_msg", c.sp, args))), c.sp);
            body.push(st(SK::If(ex(EK::Not(Box::new(cond)), c.sp), vec![give], vec![]), c.sp));
        }
        body.push(st(SK::Return(Some(ex(EK::Str(String::new()), sp))), sp));
        let ty = TyEx::Name(s.name.clone(), sp);
        let str_ty = TyEx::Name("str".into(), sp);
        made.push(func(format!("{}'broken", s.name), sp, ty, Some(str_ty), body));
        let clauses = cs.into_iter().cloned().collect();
        invs.all.insert((at(sp.s), s.name.clone()), Inv { name: s.name.clone(), sp, fields, clauses });
    }
    for (_, s) in &p.gstructs {
        if let Some(c) = all.iter().find(|c| c.kind == INVARIANT && c.on == s.sp) {
            l.errs.push(Diag::new("FDG0002", c.sp, "an `invariant` in a generic struct is not supported yet"));
        }
    }
    let shader = |sp: Span| p.attrs.iter().any(|a| a.on == sp && a.name != "verify");
    let mut shaders = vec![];
    for f in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)) {
        shaders.push(shader(f.sp));
    }
    let mut k = 0;
    for f in &mut p.funcs {
        let cs: Vec<&Clause> = all.iter().filter(|c| c.kind != INVARIANT && c.on == f.sp).collect();
        k += 1;
        if f.is_test || f.ext.is_some() || (cs.is_empty() && invs.all.is_empty()) {
            continue;
        }
        let file = at(f.sp.s);
        l.func(f, &cs, &invs, file, shaders[k - 1]);
    }
    for (_, f) in &mut p.gfuncs {
        let cs: Vec<&Clause> = all.iter().filter(|c| c.kind != INVARIANT && c.on == f.sp).collect();
        k += 1;
        if cs.is_empty() && invs.all.is_empty() {
            continue;
        }
        let file = at(f.sp.s);
        l.func(f, &cs, &invs, file, shaders[k - 1]);
    }
    p.funcs.extend(made);
    p.funcs.append(&mut l.made);
    // the readers of json and config (src/derive.rs) ask `_invariant(v, "shapes.Range")`: the message of a
    // broken invariant, which they turn into their error, or "" (also when there is no invariant to check)
    let has = |n: &str, file: usize| invs.find(file, n).is_some();
    for f in p.funcs.iter_mut().filter(|f| Some(at(f.sp.s)) == derived) {
        walk(&mut f.body, &mut |e| {
            let EK::Call(n, sp, a, Callee::Unresolved) = &mut e.k else { return };
            if n != "_invariant" || a.len() != 2 {
                return;
            }
            let EK::Str(t) = &a[1].k else { return };
            let (t, sp) = (t.clone(), *sp);
            *e = if has(&t, at(sp.s)) { call(&format!("{t}'broken"), sp, vec![a.remove(0)]) } else { ex(EK::Str(String::new()), sp) };
        }, &mut |_| {});
    }
    // every literal of a struct with an invariant goes through its check, except in the readers
    if !invs.all.is_empty() {
        let mut wrap_literal = |e: &mut Expr| {
            let EK::Struct(n, _) = &e.k else { return };
            if Some(at(e.sp.s)) == derived {
                return;
            }
            // `shapes.Range` of another file is checked by `shapes.Range'inv`
            let check = invs.find(at(e.sp.s), n).map(|_| format!("{n}'inv"));
            if let Some(c) = check {
                let sp = e.sp;
                let lit = std::mem::replace(e, ex(EK::Bool(false), sp));
                *e = call(&c, sp, vec![lit]);
            }
        };
        for g in &mut p.globals {
            walk_expr(&mut g.val, &mut wrap_literal, &mut |_| {});
        }
        for f in &mut p.funcs {
            walk(&mut f.body, &mut wrap_literal, &mut |_| {});
        }
        for (_, f) in &mut p.gfuncs {
            walk(&mut f.body, &mut wrap_literal, &mut |_| {});
        }
    }
    l.errs
}

/// Keep a removed reference and its enclosing checks together, even in
/// change(pop(refs), n) or let x = remove(refs, i).x. Make only the first
/// unconditional operation a local initializer. Moving the right operand
/// of && or an argument after the first would change program behaviour.
fn first_removal(body: &mut Vec<Stmt>, locals: &mut Vec<Ty>, structs: &[Struct]) {
    fn first<'a>(e: &'a mut Expr, outer: bool, structs: &[Struct]) -> Option<&'a mut Expr> {
        if !outer && matches!(&e.k, EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove))
            if matches!(a[0].ty, Ty::Arr(_)) && matches!(a[0].k, EK::Var(..))) {
            return (matches!(e.ty, Ty::Arr(_) | Ty::Map(..)) ||
                matches!(e.ty, Ty::Struct(i) if !structs[i].by_value)).then_some(e);
        }
        let x = match &mut e.k {
            EK::Field(x, ..) | EK::Index(x, _) | EK::Bin(_, x, _) | EK::Not(x) | EK::Neg(x) => x.as_mut(),
            EK::Call(_, _, args, Callee::User(_) | Callee::Builtin(B::Len)) => args.first_mut()?,
            _ => return None,
        };
        first(x, false, structs)
    }
    for mut s in std::mem::take(body) {
        let v = match &mut s.k {
            SK::If(e, yes, no) => {
                first_removal(yes, locals, structs);
                first_removal(no, locals, structs);
                first(e, false, structs)
            }
            SK::For(.., b, _) | SK::While(_, b) | SK::Each(.., b, _) => {
                first_removal(b, locals, structs);
                None
            }
            SK::Match(m) => {
                for arm in &mut m.arms { first_removal(&mut arm.body, locals, structs); }
                first(&mut m.on, false, structs)
            }
            SK::Let(.., e, _) | SK::Expr(e) => first(e, true, structs),
            SK::Return(Some(e)) | SK::Assert(e) | SK::Assign(Expr { k: EK::Var(..), .. }, None, e) => first(e, false, structs),
            _ => None,
        };
        if let Some(e) = v {
            let at = locals.len();
            locals.push(e.ty.clone());
            let name = format!("removed'{at}");
            let sp = e.sp;
            let item = Expr { ty: e.ty.clone(), rg: e.rg, ..ex(EK::Var(name.clone(), at), sp) };
            let init = std::mem::replace(e, item);
            body.push(st(SK::Let(name, sp, sp, false, None, init, at), sp));
        }
        body.push(s);
    }
}

/// A store can target an inferred local, a global, a loop item or the result of a call. Only now do we
/// know its struct, even when two modules define the same name. Check all owners from the inside out.
pub(crate) fn stores(p: &mut Prog) {
    let mut checks = HashMap::new();
    for (i, f) in p.funcs.iter().enumerate() {
        if let Ty::Struct(s) = f.ret_ty {
            if f.name.ends_with("'inv") {
                checks.insert(s, (i, f.name.clone()));
            }
        }
    }
    if checks.is_empty() {
        return;
    }
    for f in &mut p.funcs {
        if f.ext.is_none() && f.locals.iter().any(|t| matches!(t, Ty::Arr(x) if matches!(**x, Ty::Struct(_) | Ty::Arr(_) | Ty::Map(..)))) {
            first_removal(&mut f.body, &mut f.locals, &p.structs);
        }
    }
    let mut calls = Calls { templates: mutators(&p.funcs), next: p.funcs.len(), ..Default::default() };
    // A container may be forwarded only when the callee can maintain its
    // table on every path. Start with leaf functions, then their callers.
    loop {
        let mut more = false;
        for (&id, f) in &calls.templates {
            let params: Ids = (0..f.nparams).filter(|&i| matches!(f.locals[i], Ty::Arr(_) | Ty::Map(..))).collect();
            if params.is_empty() { continue; }
            let (_, safe, _) = candidates(&f.body, params, &calls.tables);
            let accepted = calls.tables.entry(id).or_default();
            if safe.len() > accepted.len() {
                *accepted = safe;
                more = true;
            }
        }
        if !more { break; }
    }
    let mut i = 0;
    while i < p.funcs.len() || !calls.todo.is_empty() {
        let bindings = if i < p.funcs.len() {
            Bindings::default()
        } else {
            let (f, bindings) = calls.todo.pop_front().unwrap();
            p.funcs.push(f);
            bindings
        };
        let f = &mut p.funcs[i];
        i += 1;
        if f.ext.is_some() { continue; }
        let (candidates, indexed, written) = candidates(&f.body, Ids::new(), &calls.tables);
        let mut stores = Stores { checks: &checks, structs: &p.structs, locals: &mut f.locals, aliases: bindings.aliases,
            candidates, indexed, written, tables: bindings.tables, named: HashMap::new(), choices: HashMap::new(), targets: HashMap::new(), dynamic: bindings.dynamic, path: bindings.path, calls: &mut calls };
        stores.targets(&f.body);
        stores.block(&mut f.body);
        if (!stores.dynamic.is_empty() || !stores.tables.is_empty()) && f.has != 0 { f.has |= has::INLINE | has::STORE; }
    }
}

#[derive(Default)]
struct Bindings {
    tables: HashMap<usize, Expr>,
    aliases: HashMap<usize, Vec<Stmt>>,
    dynamic: HashMap<usize, Expr>,
    path: Vec<usize>,
}

/// Allocate the id before descending. Equal signatures (including recursive
/// calls) share code, but pass their own receiver values at every call.
#[derive(Default)]
struct Calls {
    templates: HashMap<usize, Func>,
    tables: HashMap<usize, Ids>,
    known: HashMap<(usize, Vec<(usize, Ty)>), (usize, String)>,
    todo: std::collections::VecDeque<(Func, Bindings)>,
    next: usize,
}

/// Standalone mutations that can be replayed on an owner's table after
/// the real operation succeeds. Nested expressions stay conservative.
fn mirrored(op: Callee) -> bool {
    matches!(op, Callee::Builtin(B::Push | B::Pop | B::Insert | B::Remove | B::Reverse))
}

/// A callback in expression form can sort positions. Leave direct runtime comparators alone.
fn inline_sort(a: &[Expr]) -> bool {
    matches!(a[0].k, EK::Var(..)) && matches!(&a[1].k, EK::Fun(params, _) if matches!(params.len(), 1 | 2))
}

/// Keep a parallel table only while every use preserves its correspondence
/// with the actual container. A bare use may escape or reorder the items.
fn candidates(b: &[Stmt], mut indexed: Ids, tables: &HashMap<usize, Ids>) -> (Ids, Ids, Ids) {
    fn used(e: &Expr, changed: &mut Ids, written: &mut Ids, tables: &HashMap<usize, Ids>) {
        match &e.k {
            EK::Var(_, id) => { changed.insert(*id); }
            EK::Index(x, i) if matches!(x.k, EK::Var(..)) => used(i, changed, written, tables),
            EK::Call(_, _, a, Callee::Builtin(B::Len)) if matches!(a.first().map(|x| &x.k), Some(EK::Var(..))) => {}
            EK::Call(_, _, a, Callee::User(id)) if tables.contains_key(id) => {
                for (i, arg) in a.iter().enumerate() {
                    if tables[id].contains(&i) && matches!(arg.k, EK::Var(..)) {
                        written.extend(crate::fast::var(arg));
                    } else {
                        used(arg, changed, written, tables);
                    }
                }
            }
            // Bodies of closures are not rewritten by the store pass.
            EK::Closure(..) | EK::Fun(..) => {
                let none = HashMap::new();
                crate::fast::parts(e, &mut |part| used(part, changed, written, &none));
            }
            _ => crate::fast::parts(e, &mut |part| used(part, changed, written, tables)),
        }
    }
    fn find(b: &[Stmt], out: &mut Ids, indexed: &mut Ids, changed: &mut Ids, written: &mut Ids, tables: &HashMap<usize, Ids>) {
        for s in b {
            if let SK::Let(_, _, _, true, _, e, id) | SK::Assign(Expr { k: EK::Var(_, id), .. }, None, e) = &s.k {
                if matches!(e.k, EK::Field(..) | EK::Index(..) | EK::Var(..)) { out.insert(*id); }
            }
            match &s.k {
                SK::Let(_, _, _, false, _, Expr { k: EK::Array(_) | EK::Map(_), .. }, id) => { indexed.insert(*id); }
                SK::Assign(Expr { k: EK::Index(x, _), .. }, None, _) => written.extend(crate::fast::var(x)),
                SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::SortBy)), .. }) if inline_sort(a) => {
                    used(&a[1], changed, written, tables);
                    continue;
                }
                SK::Expr(Expr { k: EK::Call(_, _, a, op), .. })
                | SK::Let(.., Expr { k: EK::Call(_, _, a, op), .. }, _) if mirrored(*op) && matches!(a[0].k, EK::Var(..)) => {
                    written.extend(crate::fast::var(&a[0]));
                    for arg in &a[1..] { used(arg, changed, written, tables); }
                    continue;
                }
                _ => {}
            }
            for (e, _) in crate::fast::exprs(s) { used(e, changed, written, tables); }
            for part in crate::fast::blocks(s) { find(part, out, indexed, changed, written, tables); }
        }
    }
    let (mut out, mut changed, mut written) = (Ids::new(), Ids::new(), Ids::new());
    let params = indexed.clone();
    find(b, &mut out, &mut indexed, &mut changed, &mut written, tables);
    indexed.retain(|i| !changed.contains(i) && (params.is_empty() || params.contains(i)));
    (out, indexed, written)
}

type Ids = std::collections::HashSet<usize>;

/// Propagate writes back through direct calls, including a helper whose
/// only effect is a call to another helper. Do not copy read-only callees.
fn mutators(funcs: &[Func]) -> HashMap<usize, Func> {
    fn scan(e: &Expr, i: usize, callers: &mut [Vec<usize>], writes: &mut bool) {
        match &e.k {
            EK::Call(_, _, _, Callee::User(id)) => callers[*id].push(i),
            EK::Call(_, _, _, Callee::Builtin(B::Push | B::Pop | B::Insert | B::Remove | B::Reverse | B::Sort | B::SortBy)) => *writes = true,
            _ => {}
        }
        crate::fast::parts(e, &mut |x| scan(x, i, callers, writes));
    }
    fn body(b: &[Stmt], i: usize, callers: &mut [Vec<usize>], writes: &mut bool) {
        for s in b {
            *writes |= matches!(&s.k, SK::Assign(Expr { k: EK::Field(..) | EK::Index(..), .. }, ..));
            for (e, _) in crate::fast::exprs(s) { scan(e, i, callers, writes); }
            for part in crate::fast::blocks(s) { body(part, i, callers, writes); }
        }
    }
    let mut callers = vec![vec![]; funcs.len()];
    let mut todo = vec![];
    for (i, f) in funcs.iter().enumerate() {
        if f.is_test || f.nparams == 0 || f.may(has::INLINE | has::CONC) || f.ext.is_some() { continue; }
        let mut writes = false;
        body(&f.body, i, &mut callers, &mut writes);
        if writes { todo.push(i); }
    }
    let mut found = HashMap::new();
    while let Some(i) = todo.pop() {
        if found.contains_key(&i) { continue; }
        found.insert(i, funcs[i].clone());
        todo.append(&mut callers[i]);
    }
    found
}

struct Stores<'a> {
    checks: &'a HashMap<usize, (usize, String)>,
    structs: &'a [Struct],
    locals: &'a mut Vec<Ty>,
    /// Checks of the enclosing structs, keyed by local id, never by the spelling of a name.
    aliases: HashMap<usize, Vec<Stmt>>,
    candidates: Ids,
    indexed: Ids,
    written: Ids,
    tables: HashMap<usize, Expr>,
    dynamic: HashMap<usize, Expr>,
    named: HashMap<usize, usize>,
    choices: HashMap<usize, Expr>,
    targets: HashMap<usize, Vec<usize>>,
    calls: &'a mut Calls,
    path: Vec<usize>,
}

impl Stores<'_> {
    /// Evaluate a receiver or subscript once, in its original left-to-right order, before the right side.
    fn save(&mut self, e: &mut Expr, before: &mut Vec<Stmt>, capture: bool) {
        if matches!(e.k, EK::Int(_) | EK::Str(_)) || !capture && matches!(e.k, EK::Var(..)) {
            return;
        }
        let id = self.locals.len();
        let name = format!("place'{id}");
        let sp = e.sp;
        self.locals.push(e.ty.clone());
        let v = Expr { ty: e.ty.clone(), rg: e.rg, ..ex(EK::Var(name.clone(), id), sp) };
        let init = std::mem::replace(e, v);
        before.push(st(SK::Let(name, sp, sp, false, None, init, id), sp));
    }

    /// Taking a temporary of a value struct would write to a copy. Fix only the path to its storage.
    fn place(&mut self, e: &mut Expr, before: &mut Vec<Stmt>) {
        match &mut e.k {
            EK::Field(x, ..) if matches!(x.ty, Ty::Struct(i) if self.structs[i].by_value) => self.place(x, before),
            EK::Field(x, ..) => self.save(x, before, false),
            EK::Index(x, i) => {
                self.save(x, before, false);
                self.save(i, before, false);
            }
            _ => {}
        }
    }

    /// In `boxes[next()].r.lo = rhs()` keep the selected box (if it has an invariant), then r. The
    /// right side may replace either of them. A second lookup would check the wrong value.
    fn owners(&mut self, target: &mut Expr, before: &mut Vec<Stmt>, after: &mut Vec<Stmt>, capture: bool) {
        let x = match &mut target.k {
            EK::Var(_, id) => {
                if let Some(mut slot) = self.dynamic.get(id).cloned() {
                    if capture { self.save(&mut slot, before, true); }
                    self.each(slot, after, None);
                }
                if let Some(checks) = self.aliases.get(id) {
                    after.extend(checks.iter().cloned());
                }
                return;
            }
            EK::Index(x, i) => {
                if let Some(table) = crate::fast::var(x).and_then(|k| self.tables.get(&k)).cloned() {
                    self.save(i, before, capture);
                    let mut selected = Expr { ty: Self::list(), ..ex(EK::Index(Box::new(table), i.clone()), target.sp) };
                    // A saved alias outlives subsequent replacements at this index.
                    if capture { self.save(&mut selected, before, true); }
                    self.each(selected, after, None);
                }
                x
            }
            EK::Field(x, ..) => x,
            _ => return,
        };
        self.owners(x, before, after, capture);
        let Ty::Struct(i) = x.ty else { return };
        let Some((id, name)) = self.checks.get(&i) else { return };
        if self.structs[i].by_value {
            self.place(x, before);
        } else {
            self.save(x, before, capture);
        }
        let sp = target.sp;
        let mut check = ex(EK::Call(name.clone(), sp, vec![(**x).clone()], Callee::User(*id)), sp);
        check.ty = Ty::Struct(i);
        after.push(st(SK::Expr(check), sp));
    }

    /// The caller can replace or remove the first argument's slot in a
    /// later argument. For a standalone direct call, select the item and
    /// its checks together before evaluating anything to its right.
    fn first_item(&mut self, e: &mut Expr, before: &mut Vec<Stmt>) {
        let EK::Call(_, _, args, Callee::User(id)) = &mut e.k else { return };
        if !self.calls.templates.contains_key(id) { return; }
        let Some(arg) = args.first_mut() else { return };
        let EK::Index(x, _) = &arg.k else { return };
        if !crate::fast::var(x).is_some_and(|id| self.tables.contains_key(&id)) { return; }
        self.operand(arg, false);
        let mut checks = vec![];
        self.owners(arg, before, &mut checks, true);
        self.save(arg, before, true);
        self.aliases.insert(crate::fast::var(arg).unwrap(), checks);
    }

    fn operand(&mut self, e: &mut Expr, outer: bool) {
        if matches!(e.k, EK::Fun(..) | EK::Closure(..)) { return; }
        for x in crate::conc::kids(e) { self.operand(x, false); }
        if !outer || matches!(e.k, EK::Call(_, _, _, Callee::User(_)) | EK::CallFn(..)) { self.delegate(e); }
    }

    /// A direct call can change a subobject and repair it again before returning.
    /// Pass its enclosing checks to a local copy of that function, so they run
    /// after the store itself. The user's function and its public ABI stay as-is.
    fn delegate(&mut self, e: &mut Expr) {
        // The checker represents a named function as a forwarding closure.
        // Specialize only known immutable bindings, leaving genuine indirect
        // calls and calls without enclosing checks unchanged.
        if let EK::CallFn(f, args) = &mut e.k {
            let Some(id) = crate::fast::var(f).and_then(|i| self.named.get(&i)).copied() else { return };
            let Some(target) = self.calls.templates.get(&id) else { return };
            let mut direct = Expr { ty: e.ty.clone(), ..ex(EK::Call(target.name.clone(), f.sp, std::mem::take(args), Callee::User(id)), e.sp) };
            self.delegate(&mut direct);
            if let EK::Call(_, _, original, Callee::User(k)) = &mut direct.k {
                if *k == id { *args = std::mem::take(original); } else { e.k = direct.k; }
            }
            return;
        }
        let EK::Call(name, _, args, op) = &mut e.k else { return };
        let n = match op {
            Callee::User(id) if self.calls.templates.contains_key(id) => self.calls.templates[id].nparams,
            Callee::Builtin(B::Pop | B::Remove) if e.ty != Ty::Void => args.len(),
            _ => return,
        };
        if args.len() != n { return; }
        let mut extra = vec![];
        for (i, arg) in args.iter_mut().enumerate() {
            if !matches!(arg.ty, Ty::Arr(_) | Ty::Map(..)) &&
                !matches!(arg.ty, Ty::Struct(t) if !self.structs[t].by_value) {
                continue;
            }
            // Only already selected receivers. Never hoist an index or call
            // over another argument, or evaluate a receiver twice.
            if !matches!(&arg.k, EK::Var(..)) &&
                !matches!(&arg.k, EK::Field(x, ..) if matches!(x.k, EK::Var(..))) &&
                !matches!(&arg.k, EK::Index(x, _) if matches!(&x.k, EK::Field(y, ..) if matches!(y.k, EK::Var(..)))) &&
                !matches!(&arg.k, EK::Index(x, i) if matches!(x.k, EK::Var(..)) && matches!(i.k, EK::Var(..) | EK::Int(_) | EK::Str(_))) {
                continue;
            }
            if let (Callee::User(f), Some(table)) = (&*op, crate::fast::var(arg).and_then(|id| self.tables.get(&id))) {
                if self.calls.tables.get(f).is_some_and(|p| p.contains(&i)) {
                    extra.push((i, table.clone(), None));
                }
            }
            let mut selected = vec![];
            let mut before = vec![];
            self.owners(arg, &mut before, &mut selected, false);
            debug_assert!(before.is_empty());
            for check in selected {
                match check.k {
                    SK::Expr(Expr { k: EK::Call(check, sp, mut a, callee), .. }) => {
                        let owner = a.remove(0);
                        extra.push((i, owner, Some((check, sp, callee))));
                    }
                    SK::Each(.., list, _, _) => extra.push((i, list, None)),
                    _ => unreachable!(),
                }
            }
        }
        if extra.is_empty() { return; }
        let k = self.calls.next;
        let mut path = self.path.clone();
        let mut f = match op {
            Callee::User(id) => {
                let key = (*id, extra.iter().map(|(i, e, _)| (*i, e.ty.clone())).collect());
                if let Some((at, target)) = self.calls.known.get(&key) {
                    args.extend(extra.into_iter().map(|(_, x, _)| x));
                    *name = target.clone();
                    *op = Callee::User(*at);
                    return;
                }
                // A recursion that grows a new parent chain at every step
                // has no finite set of signatures. Keep the ordinary call.
                if path.contains(id) { return; }
                path.push(*id);
                let f = self.calls.templates[id].clone();
                self.calls.known.insert(key, (k, format!("{} owner'{k}", f.name)));
                f
            }
            Callee::Builtin(_) => {
                // Use a helper as the operand, so short-circuiting, the order
                // of arguments and the point of an early return stay intact.
                let sp = e.sp;
                let params: Vec<_> = (0..n).map(|k| (format!("arg'{k}"), sp, TyEx::Name("".into(), sp))).collect();
                let mut locals: Vec<_> = args.iter().map(|a| a.ty.clone()).collect();
                let refs = params.iter().enumerate().map(|(i, a)| Expr { ty: locals[i].clone(), ..ex(EK::Var(a.0.clone(), i), sp) }).collect();
                let value = Expr { ty: e.ty.clone(), ..ex(EK::Call(name.clone(), sp, refs, *op), sp) };
                let ret = Expr { ty: e.ty.clone(), ..ex(EK::Var("item'".into(), n), sp) };
                locals.push(e.ty.clone());
                let body = vec![st(SK::Let("item'".into(), sp, sp, false, None, value, n), sp), st(SK::Return(Some(ret)), sp)];
                Func { name: name.clone(), sp, params, ret: None, body, is_test: false, ext: None, nparams: n, locals,
                    ret_ty: e.ty.clone(), env: Layout::default(), has: 0 }
            }
            _ => unreachable!(),
        };
        self.calls.next += 1;
        f.name = format!("{} owner'{k}", f.name);
        let shift = |v: &mut usize| if *v >= n { *v += extra.len(); };
        walk(&mut f.body, &mut |x| if let EK::Var(_, i) = &mut x.k { shift(i); }, &mut |i| shift(i));
        let mut aliases: HashMap<usize, Vec<Stmt>> = HashMap::new();
        let mut dynamic = HashMap::new();
        let mut tables = HashMap::new();
        for (param, owner, check) in extra {
            let at = f.nparams;
            let sp = owner.sp;
            let hidden = format!("owner'{at}");
            let local = Expr { ty: owner.ty.clone(), ..ex(EK::Var(hidden.clone(), at), sp) };
            let written = if let Some((check, site, callee)) = check {
                let Ty::Struct(t) = owner.ty else { unreachable!() };
                let call = Expr { ty: owner.ty.clone(), ..ex(EK::Call(check, site, vec![local], callee), site) };
                aliases.entry(param).or_default().push(st(SK::Expr(call), site));
                TyEx::Name(self.structs[t].name.clone(), sp)
            } else {
                let list = TyEx::Arr(Box::new(TyEx::Fn(vec![], None)));
                if owner.ty == Self::list() {
                    dynamic.insert(param, local);
                    list
                } else {
                    tables.insert(param, local);
                    match &f.params[param].2 {
                        TyEx::Map(key, site, _) => TyEx::Map(key.clone(), *site, Box::new(list)),
                        _ => TyEx::Arr(Box::new(list)),
                    }
                }
            };
            f.params.push((hidden, sp, written));
            f.locals.insert(at, owner.ty.clone());
            f.nparams += 1;
            args.push(owner);
        }
        *name = f.name.clone();
        *op = Callee::User(k);
        self.calls.todo.push_back((f, Bindings { aliases, dynamic, tables, path }));
    }

    /// A var may select a different owner at every assignment. Keep its checks as
    /// function values in the same scope. Each one closes over the original
    /// receiver, just like a local let. An empty list means no enclosing struct.
    fn binding(&mut self, id: usize, e: &mut Expr, before: &mut Vec<Stmt>, init: bool) {
        if init {
            if !self.candidates.contains(&id) || !self.shared(id) { return; }
        } else if !self.dynamic.contains_key(&id) {
            return;
        }
        let previous = self.dynamic.get(&id).cloned();
        let slot = self.check_list(e, before, previous);
        self.dynamic.insert(id, slot);
    }

    fn list() -> Ty {
        Ty::Arr(Box::new(Ty::Fn(vec![], Box::new(Ty::Void))))
    }

    fn check_list(&mut self, e: &mut Expr, before: &mut Vec<Stmt>, previous: Option<Expr>) -> Expr {
        let sp = e.sp;
        let mut checks = vec![];
        self.owners(e, before, &mut checks, true);
        let ty = Ty::Fn(vec![], Box::new(Ty::Void));
        let list = Ty::Arr(Box::new(ty.clone()));
        let mut direct = vec![];
        let mut inherited = None;
        for check in checks.into_iter().rev() {
            match check.k {
                SK::Expr(call) => {
                    let end = self.locals.len() as i128;
                    let mark = Expr { ty: Ty::Int, ..ex(EK::Int(end), sp) };
                    let fun = Expr { ty: ty.clone(), ..ex(EK::Fun(vec![], Box::new(call)), sp) };
                    direct.push(Expr { ty: ty.clone(), ..ex(EK::Closure(LAMBDA, vec![fun, mark.clone(), mark]), sp) });
                }
                SK::Each(.., source, _, _) => inherited = Some(source),
                _ => unreachable!(),
            }
        }
        let init = previous.is_none();
        let slot = previous.unwrap_or_else(|| {
            let at = self.locals.len();
            self.locals.push(list.clone());
            let name = format!("owners'{at}");
            Expr { ty: list.clone(), ..ex(EK::Var(name, at), sp) }
        });
        // A direct rebind of another alias can share its list, which is immutable.
        let value = if direct.is_empty() && inherited.is_some() {
            inherited.take().unwrap()
        } else {
            Expr { ty: list, ..ex(EK::Array(direct), sp) }
        };
        if init {
            let EK::Var(n, i) = &slot.k else { unreachable!() };
            before.push(st(SK::Let(n.clone(), sp, sp, true, None, value, *i), sp));
        } else {
            before.push(st(SK::Assign(slot.clone(), None, value), sp));
        }
        if let Some(source) = inherited {
            self.each(source, before, Some(slot.clone()));
        }
        slot
    }

    fn table(&mut self, id: usize, e: &mut Expr, before: &mut Vec<Stmt>) {
        if !self.indexed.contains(&id) { return; }
        // Capture without moving a computed element or key before an earlier
        // access. Subscripts into the original table still run exactly once.
        let simple = |x: &Expr| matches!(&x.k, EK::Var(..)) ||
            matches!(&x.k, EK::Field(v, ..) if matches!(v.k, EK::Var(..)));
        let relevant = |x: &Expr| {
            let v = if let EK::Field(v, ..) = &x.k {
                if matches!(v.ty, Ty::Struct(t) if self.checks.contains_key(&t)) { return true; }
                &**v
            } else { x };
            crate::fast::var(v).is_some_and(|i| self.aliases.contains_key(&i) || self.dynamic.contains_key(&i))
        };
        let (k, ty) = match (&mut e.k, &e.ty) {
            (EK::Array(xs), Ty::Arr(t)) if xs.iter().all(simple) && (self.written.contains(&id) || xs.iter().any(relevant)) && self.reference(t) => {
                let v = xs.iter_mut().map(|x| self.check_list(x, before, None)).collect();
                (EK::Array(v), Ty::Arr(Box::new(Self::list())))
            }
            (EK::Map(xs), Ty::Map(k, t)) if xs.iter().all(|(k,x)| matches!(k.k, EK::Int(_) | EK::Str(_) | EK::Var(..)) && simple(x))
                    && (self.written.contains(&id) || xs.iter().any(|(_,x)| relevant(x))) && self.reference(t) => {
                let v = xs.iter_mut().map(|(key,x)| (key.clone(), self.check_list(x, before, None))).collect();
                (EK::Map(v), Ty::Map(k.clone(), Box::new(Self::list())))
            }
            _ => return,
        };
        let sp = e.sp;
        let at = self.locals.len();
        self.locals.push(ty.clone());
        let name = format!("table'{at}");
        before.push(st(SK::Let(name.clone(), sp, sp, false, None, Expr { ty: ty.clone(), ..ex(k, sp) }, at), sp));
        self.tables.insert(id, Expr { ty, ..ex(EK::Var(name, at), sp) });
    }

    /// Replacing an item changes the selected owner. Do not fetch the old
    /// entry (a new map key does not have one). Evaluate the key once before
    /// the right side, and publish its new checks only after a successful store.
    fn replace(&mut self, l: &mut Expr, r: &mut Expr, before: &mut Vec<Stmt>, after: &mut Vec<Stmt>) {
        if let EK::Index(x, i) = &mut l.k {
            if let Some(table) = crate::fast::var(x).and_then(|k| self.tables.get(&k)).cloned() {
                self.save(i, before, true);
                let slot = Expr { ty: Self::list(), ..ex(EK::Index(Box::new(table), i.clone()), l.sp) };
                let owners = self.check_list(r, before, None);
                after.push(st(SK::Assign(slot, None, owners), l.sp));
                return;
            }
        }
        // The right side can replace the selected item or remove it.
        self.owners(l, before, after, true);
    }

    /// Sort the indices once. Apply that same stable permutation to
    /// both arrays, including ties, without replaying the callback.
    fn sort(&mut self, a: &[Expr], out: &mut Vec<Stmt>, sp: Span) -> bool {
        if !inline_sort(a) { return false; }
        let Some(table) = crate::fast::var(&a[0]).and_then(|i| self.tables.get(&i)).cloned() else { return false };
        let xs = a[0].clone();
        let int = |k| Expr { ty: Ty::Int, ..ex(k, sp) };
        let builtin = |name: &str, op, args, ty| Expr { ty, ..ex(EK::Call(name.into(), sp, args, Callee::Builtin(op)), sp) };
        let index = |v: &Expr, i: Expr| {
            let Ty::Arr(t) = &v.ty else { unreachable!() };
            Expr { ty: (**t).clone(), ..ex(EK::Index(Box::new(v.clone()), Box::new(i)), sp) }
        };
        let EK::Fun(params, body) = &a[1].k else { unreachable!() };
        // Compute keys in input order. For a comparator, use the same pair
        // requests as the original inline sort, reading from a snapshot.
        let mut keys = if params.len() == 1 {
            builtin("map", B::Map, a.to_vec(), Ty::Arr(Box::new(body.ty.clone())))
        } else {
            builtin("copy", B::Copy, vec![xs.clone()], xs.ty.clone())
        };
        self.save(&mut keys, out, true);
        let zero = int(EK::Int(0));
        let end = builtin("len", B::Len, vec![xs.clone()], Ty::Int);
        let mut order = builtin("range", B::Range, vec![zero.clone(), end.clone()], Ty::Arr(Box::new(Ty::Int)));
        self.save(&mut order, out, true);
        let mut indices = vec![];
        let mut items = vec![];
        for (_, _, id) in params {
            let k = self.locals.len();
            self.locals.push(Ty::Int);
            let name = format!("position'{k}");
            items.push((*id, index(&keys, int(EK::Var(name.clone(), k)))));
            indices.push((name, sp, k));
        }
        let compare = if params.len() == 1 {
            items.remove(0).1
        } else {
            let mut expr = (**body).clone();
            walk_expr(&mut expr, &mut |x| {
                if let EK::Var(_, id) = x.k {
                    if let Some((_, item)) = items.iter().find(|(old, _)| *old == id) {
                        *x = item.clone();
                    }
                }
            }, &mut |_| {});
            expr
        };
        let key = ex(EK::Fun(indices, Box::new(compare)), sp);
        let sort = builtin("sort_by", B::SortBy, vec![order.clone(), key], Ty::Void);
        out.push(st(SK::Expr(sort), sp));
        let at = self.locals.len();
        self.locals.push(Ty::Int);
        let name = format!("sorted'{at}");
        let i = int(EK::Var(name.clone(), at));
        let mut body = vec![];
        for (n, v) in [xs, table].into_iter().enumerate() {
            let mut copy = if n == 0 && params.len() == 2 {
                keys.clone()
            } else {
                builtin("copy", B::Copy, vec![v.clone()], v.ty.clone())
            };
            self.save(&mut copy, out, false);
            let from = index(&copy, index(&order, i.clone()));
            body.push(st(SK::Assign(index(&v, i.clone()), None, from), sp));
        }
        out.push(st(SK::For(name, sp, zero, end, body, at), sp));
        true
    }

    /// The table and the container take exactly the same steps. Capture the
    /// position before the value, and keep the extracted checks with the item
    /// in `let x = remove(...)`, even if the caller changes that position later.
    fn mirror(&mut self, op: Callee, name: &str, a: &mut [Expr], result: Option<usize>, sp: Span,
              before: &mut Vec<Stmt>, after: &mut Vec<Stmt>) {
        if !mirrored(op) { return; }
        let Some(table) = crate::fast::var(&a[0]).and_then(|id| self.tables.get(&id)).cloned() else { return };
        let mut args = vec![table];
        if matches!(op, Callee::Builtin(B::Insert | B::Remove)) {
            self.save(&mut a[1], before, true);
            args.push(a[1].clone());
        }
        if matches!(op, Callee::Builtin(B::Push | B::Insert)) {
            args.push(self.check_list(a.last_mut().unwrap(), before, None));
        }
        let takes = matches!(op, Callee::Builtin(B::Pop | B::Remove)) && matches!(a[0].ty, Ty::Arr(_));
        let ty = if takes { Self::list() } else { Ty::Void };
        let call = Expr { ty: ty.clone(), ..ex(EK::Call(name.into(), sp, args, op), sp) };
        if let Some(id) = result.filter(|_| takes) {
            let at = self.locals.len();
            self.locals.push(ty.clone());
            let name = format!("owners'{at}");
            self.dynamic.insert(id, Expr { ty, ..ex(EK::Var(name.clone(), at), sp) });
            after.push(st(SK::Let(name, sp, sp, true, None, call, at), sp));
        } else {
            after.push(st(SK::Expr(call), sp));
        }
    }

    fn each(&mut self, source: Expr, out: &mut Vec<Stmt>, to: Option<Expr>) {
        let sp = source.sp;
        let id = self.locals.len();
        let name = format!("owner'{id}");
        let ty = Ty::Fn(vec![], Box::new(Ty::Void));
        self.locals.push(ty.clone());
        let item = Expr { ty, ..ex(EK::Var(name.clone(), id), sp) };
        let action = match to {
            Some(dest) => EK::Call("push".into(), sp, vec![dest, item], Callee::Builtin(B::Push)),
            None => EK::CallFn(Box::new(item), vec![]),
        };
        let body = vec![st(SK::Expr(Expr { ty: Ty::Void, ..ex(action, sp) }), sp)];
        out.push(st(SK::Each(name, sp, source, body, id), sp));
    }

    fn shared(&self, id: usize) -> bool {
        self.reference(&self.locals[id])
    }

    fn reference(&self, t: &Ty) -> bool {
        matches!(t, Ty::Arr(_) | Ty::Map(..))
            || matches!(t, Ty::Struct(i) if !self.structs[*i].by_value)
    }

    /// `let xs = boxes[next()].items` selects the box now. Reuse that same object when xs
    /// is changed, even if the variable holding the box was reassigned. Copies have no owner.
    fn alias(&mut self, id: usize, e: &mut Expr, before: &mut Vec<Stmt>) {
        if !self.shared(id) {
            return;
        }
        let mut checks = vec![];
        self.owners(e, before, &mut checks, true);
        if !checks.is_empty() {
            self.aliases.insert(id, checks);
        }
    }

    fn named_target(&self, e: &Expr) -> Option<usize> {
        if let EK::Var(_, id) = &e.k { return self.named.get(id).copied(); }
        let EK::Closure(LAMBDA, body) = &e.k else { return None };
        let EK::Fun(params, call) = &body.first()?.k else { return None };
        let EK::Call(_, _, args, Callee::User(id)) = &call.k else { return None };
        let Ty::Fn(_, ret) = &e.ty else { return None };
        (call.ty == **ret && params.len() == args.len() &&
            params.iter().zip(args).all(|(p, a)| crate::fast::var(a) == Some(p.2))).then_some(*id)
    }

    /// A loop may call a function before the assignment which selected it on
    /// the previous iteration. Collect the possible named targets and propagate
    /// them through local copies before rewriting any calls. The tag at run time
    /// (not this set) decides which function runs.
    fn targets(&mut self, body: &[Stmt]) {
        fn collect(s: &Stores, b: &[Stmt], edges: &mut HashMap<usize, Vec<usize>>, work: &mut Vec<(usize, usize)>) {
            for stmt in b {
                if let SK::Let(.., e, id) | SK::Assign(Expr { k: EK::Var(_, id), .. }, None, e) = &stmt.k {
                    if matches!(&e.ty, Ty::Fn(args, _) if args.iter().any(|a| s.reference(a))) {
                        let mut add = |v: &Expr| {
                            if let Some(from) = crate::fast::var(v) {
                                edges.entry(from).or_default().push(*id);
                            } else if let Some(i) = s.named_target(v).filter(|i| s.calls.templates.contains_key(i)) {
                                work.push((*id, i));
                            }
                        };
                        if let EK::Match(m) = &e.k {
                            for v in m.arms.iter().filter_map(|a| a.value.as_ref()) { add(v); }
                        } else {
                            add(e);
                        }
                    }
                }
                for part in crate::fast::blocks(stmt) { collect(s, part, edges, work); }
            }
        }
        if !self.locals.iter().any(|t| matches!(t, Ty::Fn(..))) { return; }
        let mut edges = HashMap::new();
        let mut work = vec![];
        collect(self, body, &mut edges, &mut work);
        while let Some((id, i)) = work.pop() {
            let ids = self.targets.entry(id).or_default();
            if ids.contains(&i) { continue; }
            ids.push(i);
            if let Some(copies) = edges.get(&id) { work.extend(copies.iter().map(|to| (*to, i))); }
        }
    }

    /// Keep a local tag alongside a function value. Only a forwarding
    /// closure whose entire call is known gets a tag. All other values use
    /// the original indirect call, including after a reassignment.
    fn select(&mut self, id: usize, e: &mut Expr, init: bool, before: &mut Vec<Stmt>, after: &mut Vec<Stmt>) {
        if !self.targets.contains_key(&id) { return; }
        let sp = e.sp;
        let number = |n| Expr { ty: Ty::Int, ..ex(EK::Int(n), sp) };
        let slot = if init {
            let at = self.locals.len();
            self.locals.push(Ty::Int);
            let name = format!("target'{at}");
            before.push(st(SK::Let(name.clone(), sp, sp, true, None, number(-1), at), sp));
            Expr { ty: Ty::Int, ..ex(EK::Var(name, at), sp) }
        } else {
            let Some(v) = self.choices.get(&id) else { return };
            v.clone()
        };
        let tag = |value: &Expr| {
            let chosen = if let Some(i) = self.named_target(value).filter(|i| self.calls.templates.contains_key(i)) {
                number(i as i128)
            } else if let Some(saved) = crate::fast::var(value).and_then(|k| self.choices.get(&k)) {
                saved.clone()
            } else {
                number(-1)
            };
            st(SK::Assign(slot.clone(), None, chosen), sp)
        };
        if let EK::Match(m) = &mut e.k {
            // Use the arm already taken. Never evaluate the scrutinee again.
            for a in &mut m.arms {
                if let Some(v) = &a.value { a.body.push(tag(v)); }
            }
        } else {
            after.push(tag(e));
        }
        self.choices.insert(id, slot);
    }

    /// Select the direct copy that carries the enclosing checks. Evaluate
    /// the arguments only in the selected arm, in their original order.
    fn dispatch(&mut self, e: &Expr, value: bool) -> Option<Match> {
        let EK::CallFn(f, args) = &e.k else { return None };
        let id = crate::fast::var(f)?;
        let on = self.choices.get(&id)?.clone();
        let targets = self.targets[&id].clone();
        let sp = e.sp;
        let arm = |keys: Vec<Key>, mut body: Vec<Stmt>, call| {
            let result = if value { Some(call) } else { body.push(st(SK::Expr(call), sp)); None };
            Arm { pats: vec![], rest: keys.is_empty(), keys, body, value: result, sp, binds: vec![] }
        };
        let mut arms = vec![];
        for i in targets {
            let name = self.calls.templates[&i].name.clone();
            let mut direct = Expr { ty: e.ty.clone(), ..ex(EK::Call(name, f.sp, args.clone(), Callee::User(i)), sp) };
            let mut body = vec![];
            self.first_item(&mut direct, &mut body);
            self.delegate(&mut direct);
            if matches!(direct.k, EK::Call(_, _, _, Callee::User(k)) if k != i) {
                arms.push(arm(vec![Key::Int(i as i64)], body, direct));
            }
        }
        if arms.is_empty() { return None; }
        arms.push(arm(vec![], vec![], e.clone()));
        Some(Match { on, arms })
    }

    fn arms(&mut self, m: &mut Match) {
        for a in &mut m.arms {
            self.block(&mut a.body);
        }
    }

    fn block(&mut self, b: &mut Vec<Stmt>) {
        let mut after = vec![];
        for mut s in std::mem::take(b) {
            if let SK::Let(_, _, _, false, _, e, id) = &s.k {
                if let Some(target) = self.named_target(e) { self.named.insert(*id, target); }
            }
            match &mut s.k {
                SK::If(_, x, y) => {
                    self.block(x);
                    self.block(y);
                }
                SK::While(_, x) | SK::For(.., x, _) => self.block(x),
                SK::Each(_, _, e, x, id) => {
                    self.alias(*id, e, b);
                    self.block(x);
                }
                SK::Match(m) => self.arms(m),
                SK::Conc(c) => match &mut **c {
                    Conc::For { body, .. } | Conc::Lock { body, .. } => self.block(body),
                    Conc::Block { .. } => {}
                },
                SK::Assign(_, _, e) | SK::Let(.., e, _) | SK::Expr(e) | SK::Return(Some(e)) => {
                    if let EK::Match(m) = &mut e.k {
                        self.arms(m);
                    }
                }
                _ => {}
            }
            match &mut s.k {
                SK::Let(.., e, _) | SK::Expr(e) => {
                    self.first_item(e, b);
                    self.operand(e, true);
                }
                SK::Return(Some(e)) | SK::If(e, ..) | SK::While(e, ..) | SK::Assert(e) | SK::Each(_, _, e, ..) => self.operand(e, false),
                SK::Assign(l, _, r) | SK::For(_, _, l, r, ..) => { self.operand(l, false); self.operand(r, false); }
                SK::Match(m) => self.operand(&mut m.on, false),
                _ => {}
            }
            if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::SortBy)), .. }) = &mut s.k {
                if self.sort(a, b, s.sp) {
                    self.owners(&mut a[0], b, &mut after, true);
                    b.extend(after.drain(..).rev());
                    continue;
                }
            }
            let result = if let SK::Let(.., id) = &s.k { Some(*id) } else { None };
            match &mut s.k {
                SK::Assign(Expr { k: EK::Var(_, id), .. }, None, e) => self.binding(*id, e, b, false),
                SK::Assign(l, None, r) => self.replace(l, r, b, &mut after),
                SK::Assign(l, ..) => self.owners(l, b, &mut after, true),
                SK::Let(_, _, _, false, _, e @ Expr { k: EK::Array(_) | EK::Map(_), .. }, id) => self.table(*id, e, b),
                SK::Let(_, _, _, false, _, e @ Expr { k: EK::Field(..) | EK::Index(..) | EK::Var(..), .. }, id) => self.alias(*id, e, b),
                SK::Let(.., Expr { k: EK::Call(n, _, args, op), .. }, _)
                | SK::Expr(Expr { k: EK::Call(n, _, args, op), .. }) if
                    matches!(op, Callee::Builtin(B::Push | B::Pop | B::Insert | B::Remove | B::Reverse | B::Sort | B::SortBy))
                    || ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|p| n.starts_with(p)) => {
                    self.mirror(*op, n, args, result, s.sp, b, &mut after);
                    if let Some(x) = args.first_mut() {
                        self.owners(x, b, &mut after, true);
                    }
                }
                _ => {}
            }
            if let SK::Let(_, _, _, true, _, e, id) = &mut s.k {
                if !self.dynamic.contains_key(id) { self.binding(*id, e, b, true); }
            }
            match &mut s.k {
                SK::Let(.., e, id) if !self.named.contains_key(id) => self.select(*id, e, true, b, &mut after),
                SK::Assign(Expr { k: EK::Var(_, id), .. }, None, e) => self.select(*id, e, false, b, &mut after),
                _ => {}
            }
            match &mut s.k {
                SK::Expr(e) => {
                    if let Some(m) = self.dispatch(e, false) { s.k = SK::Match(m); }
                }
                SK::Let(.., e, _) | SK::Return(Some(e)) | SK::Assign(Expr { k: EK::Var(..), .. }, None, e) => {
                    if let Some(m) = self.dispatch(e, true) { e.k = EK::Match(Box::new(m)); }
                }
                _ => {}
            }
            b.push(s);
            b.extend(after.drain(..).rev());
        }
    }
}
