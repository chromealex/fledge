//! Contracts (spec/contracts.md): `requires`, `ensures` and struct `invariant` clauses become ordinary code
//! before checking, so the JIT, the C build and both interpreters run the same checks.
//!
//! - Only `requires`: `if !(cond) { ?contract(...) }` at the start of the body.
//! - `ensures`, or a parameter whose struct has an invariant and whose fields the function assigns: the function
//!   becomes `NAME'body`, and a new NAME checks `requires`, calls it, then checks the rest.
//! - `invariant` of struct S: a function `S'inv(it') -> S` checks it and gives the value back; every literal of
//!   S is wrapped in a call of it.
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
    check: String,
    fields: Vec<String>,
    clauses: Vec<Clause>,
}

struct Lower<'a> {
    src: &'a str,
    errs: Vec<Diag>,
}

impl Lower<'_> {
    /// `if !(cond) { ?contract(...) }` for clause `c` of `owner`. `cond` is the clause as it runs here; `names`
    /// are the names worth showing: as `cond` or the clause writes them, the label, and the value here.
    fn check(&self, c: &Clause, cond: Expr, owner: &str, names: &[(String, String, Expr)]) -> Stmt {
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
        let fail = st(SK::Expr(call("?contract", sp, args)), sp);
        st(SK::If(ex(EK::Not(Box::new(cond)), sp), vec![fail], vec![]), sp)
    }

    /// Contracts of function `f` (generic with `tps`). Gives the new function that checks them, if one is needed.
    fn func(&mut self, f: &mut Func, tps: Option<&[TParam]>, cs: &[&Clause], invs: &HashMap<(usize, String), Inv>, file: usize, shader: bool) -> Option<Func> {
        let req: Vec<&Clause> = cs.iter().copied().filter(|c| c.kind == REQUIRES).collect();
        let ens: Vec<&Clause> = cs.iter().copied().filter(|c| c.kind == ENSURES).collect();
        if shader && !cs.is_empty() {
            self.errs.push(Diag::new("FDG0002", cs[0].sp, "contracts do not work on shader functions; use `assert` in a test"));
            return None;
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
            return None;
        }
        // parameters of a struct with an invariant whose fields the function assigns
        let mut keep: Vec<(String, &Inv)> = vec![];
        for (n, _, t) in &f.params {
            if let TyEx::Name(t, _) = t {
                if let Some(inv) = invs.get(&(file, t.clone())) {
                    if assigns(&f.body, n) {
                        keep.push((n.clone(), inv));
                    }
                }
            }
        }
        let names: Vec<(String, String, Expr)> = f.params.iter().map(|p| (p.0.clone(), p.0.clone(), var(&p.0, p.1))).collect();
        let owner = f.name.clone();
        if ens.is_empty() && keep.is_empty() {
            let checks: Vec<Stmt> = req.iter().map(|c| self.check(c, c.e.clone(), &owner, &names)).collect();
            f.body.splice(0..0, checks);
            return None;
        }
        let sp = f.sp;
        let mut body: Vec<Stmt> = req.iter().map(|c| self.check(c, c.e.clone(), &owner, &names)).collect();
        // old(x): its value before the call
        let mut names = names;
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
                body.push(st(SK::Let(k.clone(), osp, osp, false, None, v, 0), osp));
                names.push((k.clone(), label, var(&k, osp)));
            }
            ens_conds.push(cond);
        }
        if value {
            names.push(("result".into(), "result".into(), var("result", sp)));
        }
        let args = f.params.iter().map(|p| var(&p.0, sp)).collect();
        let inner = format!("{}'body", f.name);
        let mut run = call(&inner, sp, args);
        if let Some(tps) = tps {
            let tys = tps.iter().map(|t| TyEx::Name(t.name.clone(), sp)).collect();
            run = ex(EK::Generic(tys, Box::new(run)), sp);
        }
        if matches!(f.ret, Some(TyEx::Opt(..) | TyEx::Res(..))) {
            // ensures hold when it gives a value; its none or error goes on as it is
            run = call("?", sp, vec![run]);
        }
        body.push(st(if value { SK::Let("result".into(), sp, sp, false, None, run, 0) } else { SK::Expr(run) }, sp));
        for (c, cond) in ens.iter().zip(ens_conds) {
            body.push(self.check(c, cond, &owner, &names));
        }
        // the invariant again, named after this function, which changed the fields
        for (n, inv) in keep {
            let to = |x: &str, sp: Span| inv.fields.iter().any(|f| f == x).then(|| ex(EK::Field(Box::new(var(&n, sp)), x.into(), sp, 0), sp));
            let names: Vec<(String, String, Expr)> = inv.fields.iter().map(|f| (f.clone(), format!("{n}.{f}"), to(f, sp).unwrap())).collect();
            for c in &inv.clauses {
                let mut cond = c.e.clone();
                rename(&mut cond, &to);
                body.push(self.check(c, cond, &format!("{}\t after {owner} changed {n}", inv.name), &names));
            }
        }
        if value {
            body.push(st(SK::Return(Some(var("result", sp))), sp));
        }
        let w = Func { name: owner, sp, params: f.params.clone(), ret: f.ret.clone(), body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default() };
        f.name = inner;
        Some(w)
    }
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

/// Whether `b` assigns to a field of the variable `n`, as in `n.x = 1` or `n.a.b += 2`.
fn assigns(b: &[Stmt], n: &str) -> bool {
    fn root(e: &Expr) -> Option<&str> {
        match &e.k {
            EK::Var(n, _) => Some(n),
            EK::Field(x, ..) => root(x),
            _ => None,
        }
    }
    b.iter().any(|s| match &s.k {
        SK::Assign(l, ..) => matches!(l.k, EK::Field(..)) && root(l) == Some(n),
        SK::If(_, x, y) => assigns(x, n) || assigns(y, n),
        SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => assigns(x, n),
        SK::Match(m) => m.arms.iter().any(|a| assigns(&a.body, n)),
        SK::Conc(c) => match &**c {
            Conc::For { body, .. } | Conc::Lock { body, .. } => assigns(body, n),
            Conc::Block { .. } => false,
        },
        _ => false,
    })
}

/// Turns the contracts of `p` into code; with `on` false (`build --release --no-contracts`) drops them.
/// `at` gives the file of a place in the source.
pub fn lower(p: &mut Prog, src: &str, on: bool, at: &dyn Fn(usize) -> usize) -> Vec<Diag> {
    let mut all = std::mem::take(&mut p.contracts);
    if !on {
        return vec![];
    }
    let mut l = Lower { src, errs: vec![] };
    l.preconditions(p, &mut all);
    if all.is_empty() {
        return l.errs;
    }
    // invariants: file and name of the struct -> its check
    let mut invs: HashMap<(usize, String), Inv> = HashMap::new();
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
        made.push(Func { name: name.clone(), sp, params: vec![(IT.into(), sp, ty.clone())], ret: Some(ty), body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default() });
        let clauses = cs.into_iter().cloned().collect();
        invs.insert((at(sp.s), s.name.clone()), Inv { name: s.name.clone(), check: name, fields, clauses });
    }
    for (_, s) in &p.gstructs {
        if let Some(c) = all.iter().find(|c| c.kind == INVARIANT && c.on == s.sp) {
            l.errs.push(Diag::new("FDG0002", c.sp, "an `invariant` in a generic struct is not supported yet"));
        }
    }
    let shader = |sp: Span| p.attrs.iter().any(|a| a.on == sp);
    let mut shaders = vec![];
    for f in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)) {
        shaders.push(shader(f.sp));
    }
    let mut k = 0;
    for f in &mut p.funcs {
        let cs: Vec<&Clause> = all.iter().filter(|c| c.kind != INVARIANT && c.on == f.sp).collect();
        k += 1;
        if f.is_test || f.ext.is_some() || (cs.is_empty() && invs.is_empty()) {
            continue;
        }
        let file = at(f.sp.s);
        made.extend(l.func(f, None, &cs, &invs, file, shaders[k - 1]));
    }
    let mut gmade = vec![];
    for (tps, f) in &mut p.gfuncs {
        let cs: Vec<&Clause> = all.iter().filter(|c| c.kind != INVARIANT && c.on == f.sp).collect();
        k += 1;
        if cs.is_empty() && invs.is_empty() {
            continue;
        }
        let file = at(f.sp.s);
        if let Some(w) = l.func(f, Some(tps), &cs, &invs, file, shaders[k - 1]) {
            gmade.push((tps.clone(), w));
        }
    }
    p.funcs.extend(made);
    p.gfuncs.extend(gmade);
    // every literal of a struct with an invariant goes through its check
    if !invs.is_empty() {
        let wrap = |b: &mut Vec<Stmt>| {
            walk(b, &mut |e| {
                let EK::Struct(n, _) = &e.k else { return };
                let check = match n.split_once('.') {
                    None => invs.get(&(at(e.sp.s), n.clone())).map(|i| i.check.clone()),
                    // a struct of another file: `shapes.Range` is checked by `shapes.Range'inv`
                    Some((m, x)) => {
                        let mut it = invs.iter().filter(|(k, _)| k.1 == x && k.0 != at(e.sp.s));
                        match (it.next(), it.next()) {
                            (Some(_), None) => Some(format!("{m}.{x}'inv")),
                            _ => None,
                        }
                    }
                };
                if let Some(c) = check {
                    let sp = e.sp;
                    let lit = std::mem::replace(e, ex(EK::Bool(false), sp));
                    *e = call(&c, sp, vec![lit]);
                }
            }, &mut |_| {});
        };
        for f in &mut p.funcs {
            wrap(&mut f.body);
        }
        for (_, f) in &mut p.gfuncs {
            wrap(&mut f.body);
        }
    }
    l.errs
}
