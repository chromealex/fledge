//! Proof of contracts (spec/verify.md, EXPERIMENTAL). A function marked `@verify` gets its `requires`, `ensures`,
//! loop `invariant` and `decreases`, `assert`, the `requires` of what it calls, and the absence of int overflow
//! and division by zero proved for every input by an SMT solver (z3, found in PATH or in FLEDGE_Z3).
//!
//! How: the checked body is executed symbolically. Every value is an SMT term; every assignment makes a fresh
//! constant, so terms stay small. Each branch keeps its path condition, and the two sides of an `if` are joined
//! with `ite`. A loop is cut at its head: what the body assigns is forgotten, and only the invariants are known
//! there. A call is seen through its contract only (modular). Each place that must hold becomes an obligation:
//! the path condition and the negation of the goal must be unsatisfiable; a model of it is a counterexample.
//!
//! - Clauses come from Prog::specs as written (by name, untyped); bodies are the checked code, in which the
//!   checks made by src/contracts.rs (`if !(c) { ?contract(..) }`) are left out.
//! - Arithmetic of clauses is mathematical; of the body it is int or long, and leaving the range is an error,
//!   also for a long, which would wrap.
//! - First version: int, long and bool values, if, while, `for i in a..b`, break, continue, return, assert, calls
//!   of functions. Anything else in a `@verify` function is FDG0034.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

const INT: (i128, i128) = (i32::MIN as i128, i32::MAX as i128);
const LONG: (i128, i128) = (i64::MIN as i128, i64::MAX as i128);
/// Milliseconds the solver may take for one obligation.
const TIMEOUT: u32 = 10_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum S {
    Int,
    Bool,
    /// a str: only passed on, never looked into
    Str,
}
#[derive(Clone, Debug)]
struct Term {
    s: String,
    k: S,
}
fn t(s: impl Into<String>, k: S) -> Term {
    Term { s: s.into(), k }
}
fn num(v: i128) -> String {
    if v < 0 { format!("(- {})", -v) } else { v.to_string() }
}
fn and(xs: &[String]) -> String {
    match xs.len() {
        0 => "true".into(),
        1 => xs[0].clone(),
        _ => format!("(and {})", xs.join(" ")),
    }
}

#[derive(Clone)]
struct St {
    env: HashMap<usize, Term>,
    pc: Vec<String>,
    live: bool,
}
impl St {
    fn with(&self, c: String) -> St {
        let mut s = self.clone();
        s.pc.push(c);
        s
    }
}

struct Obl {
    pc: String,
    goal: String,
    sp: Span,
    msg: String,
}

struct Loop {
    breaks: Vec<St>,
    conts: Vec<St>,
}

struct Gen<'a> {
    p: &'a Prog,
    src: &'a str,
    f: &'a Func,
    decls: Vec<String>,
    defs: Vec<String>,
    n: usize,
    obls: Vec<Obl>,
    bad: Option<Diag>,
    /// name in the program and constant, for counterexamples
    params: Vec<(String, String)>,
    /// parameters by name, at the call
    entry: HashMap<String, Term>,
    /// names in scope and their local ids, innermost last
    names: Vec<(String, usize)>,
    loops: Vec<Loop>,
}

fn text(src: &str, sp: Span) -> String {
    src.get(sp.s..sp.e).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sort(ty: &Ty) -> Option<S> {
    match ty {
        Ty::Int | Ty::Long => Some(S::Int),
        Ty::Bool => Some(S::Bool),
        Ty::Str => Some(S::Str),
        _ => None,
    }
}
fn range(ty: &Ty) -> Option<(i128, i128)> {
    match ty {
        Ty::Int => Some(INT),
        Ty::Long => Some(LONG),
        _ => None,
    }
}

impl<'a> Gen<'a> {
    fn unsupported(&mut self, sp: Span, what: &str) -> Option<Term> {
        if self.bad.is_none() {
            self.bad = Some(Diag::new("FDG0034", sp, format!("{what} is not supported in a @verify function yet (spec/verify.md); move it to a function without @verify")));
        }
        None
    }
    /// A new constant of sort k, in the range of `ty` if it has one.
    fn fresh(&mut self, k: S, ty: Option<&Ty>) -> Term {
        let n = format!("v{}", self.n);
        self.n += 1;
        let sort = if k == S::Bool { "Bool" } else { "Int" };
        self.decls.push(format!("(declare-const {n} {sort})"));
        if let Some((lo, hi)) = ty.and_then(range) {
            self.defs.push(format!("(and (<= {} {n}) (<= {n} {}))", num(lo), num(hi)));
        }
        t(n, k)
    }
    /// A constant that names `x`, so that terms stay small.
    fn name(&mut self, x: Term) -> Term {
        if x.k == S::Str || !x.s.starts_with('(') {
            return x;
        }
        let v = self.fresh(x.k, None);
        self.defs.push(format!("(= {} {})", v.s, x.s));
        v
    }
    fn obl(&mut self, st: &St, extra: &[String], goal: String, sp: Span, msg: String) {
        let mut pc = st.pc.clone();
        pc.extend(extra.iter().cloned());
        self.obls.push(Obl { pc: and(&pc), goal, sp, msg });
    }

    /// A clause as written: names by `get`, `old(x)` by the values at the call.
    fn clause(&mut self, e: &Expr, get: &dyn Fn(&Gen, &str) -> Option<Term>, old: &HashMap<String, Term>) -> Option<Term> {
        Some(match &e.k {
            EK::Int(v) => t(num(*v), S::Int),
            EK::Bool(b) => t(b.to_string(), S::Bool),
            EK::Var(n, _) => match get(self, n) {
                Some(x) if x.k != S::Str => x,
                _ => return self.unsupported(e.sp, &format!("the name `{n}` in a clause")),
            },
            EK::Neg(a) => {
                let a = self.clause(a, get, old)?;
                t(format!("(- {})", a.s), S::Int)
            }
            EK::Not(a) => {
                let a = self.clause(a, get, old)?;
                t(format!("(not {})", a.s), S::Bool)
            }
            EK::Bin(op, a, b) => {
                let (a, b) = (self.clause(a, get, old)?, self.clause(b, get, old)?);
                bin(*op, &a, &b).or_else(|| self.unsupported(e.sp, "this operator"))?
            }
            EK::Call(n, _, args, _) => match (n.as_str(), args.len()) {
                ("old", 1) => {
                    let g = |_: &Gen, n: &str| old.get(n).cloned();
                    return self.clause(&args[0], &g, old);
                }
                ("abs", 1) => {
                    let a = self.clause(&args[0], get, old)?;
                    t(format!("(ite (< {0} 0) (- {0}) {0})", a.s), S::Int)
                }
                ("min" | "max", 2) => {
                    let (a, b) = (self.clause(&args[0], get, old)?, self.clause(&args[1], get, old)?);
                    let c = if n == "min" { "<=" } else { ">=" };
                    t(format!("(ite ({c} {0} {1}) {0} {1})", a.s, b.s), S::Int)
                }
                _ => return self.unsupported(e.sp, &format!("`{n}` in a clause")),
            },
            _ => return self.unsupported(e.sp, "this expression in a clause"),
        })
    }

    fn specs(&self, kind: u8, on: Span) -> Vec<&'a Clause> {
        self.p.specs.iter().filter(|c| c.kind == kind && c.on.s == on.s && c.on.e == on.e).collect()
    }
    fn loop_specs(&self, kind: u8, at: usize) -> Vec<&'a Clause> {
        self.p.specs.iter().filter(|c| c.kind == kind && c.on.s == at).collect()
    }

    /// An expression of the body. Obligations hold under the path condition of `st` and `extra`.
    fn ex(&mut self, st: &mut St, extra: &[String], e: &Expr) -> Option<Term> {
        let r = match &e.k {
            EK::Int(v) => t(num(*v), S::Int),
            EK::Bool(b) => t(b.to_string(), S::Bool),
            EK::Str(_) => t("", S::Str),
            EK::Widen(a) => return self.ex(st, extra, a),
            EK::Var(_, id) => match st.env.get(id) {
                Some(x) => x.clone(),
                None => return self.unsupported(e.sp, "this name"),
            },
            EK::Not(a) => {
                let a = self.ex(st, extra, a)?;
                t(format!("(not {})", a.s), S::Bool)
            }
            EK::Neg(a) => {
                let a = self.ex(st, extra, a)?;
                let r = t(format!("(- {})", a.s), S::Int);
                self.fits(st, extra, &r, &e.ty, e.sp);
                r
            }
            EK::Bin(op @ (Op::And | Op::Or), a, b) => {
                let a = self.ex(st, extra, a)?;
                let mut more = extra.to_vec();
                more.push(if *op == Op::And { a.s.clone() } else { format!("(not {})", a.s) });
                let b = self.ex(st, &more, b)?;
                bin(*op, &a, &b).unwrap()
            }
            EK::Bin(op, a, b) => {
                let (x, y) = (self.ex(st, extra, a)?, self.ex(st, extra, b)?);
                if x.k == S::Str || y.k == S::Str {
                    if *op == Op::Add && e.ty == Ty::Str {
                        return Some(t("", S::Str));
                    }
                    return self.unsupported(e.sp, "comparing str");
                }
                if matches!(op, Op::Div | Op::Rem) {
                    let m = format!("`{}` may divide by zero", text(self.src, e.sp));
                    self.obl(st, extra, format!("(not (= {} 0))", y.s), e.sp, m);
                }
                let r = bin(*op, &x, &y).or_else(|| self.unsupported(e.sp, "this operator"))?;
                if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                    self.fits(st, extra, &r, &e.ty, e.sp);
                }
                r
            }
            EK::Call(n, _, args, callee) => match callee {
                Callee::Builtin(B::Line) => return self.ex(st, extra, &args[1]),
                Callee::Builtin(B::CallLine) => self.fresh(S::Int, Some(&Ty::Long)),
                Callee::Builtin(B::Abs) => {
                    let a = self.ex(st, extra, &args[0])?;
                    let r = t(format!("(ite (< {0} 0) (- {0}) {0})", a.s), S::Int);
                    self.fits(st, extra, &r, &e.ty, e.sp);
                    r
                }
                Callee::Builtin(b @ (B::Min | B::Max)) => {
                    let (a, c) = (self.ex(st, extra, &args[0])?, self.ex(st, extra, &args[1])?);
                    let o = if *b == B::Min { "<=" } else { ">=" };
                    t(format!("(ite ({o} {0} {1}) {0} {1})", a.s, c.s), S::Int)
                }
                Callee::Builtin(B::Str) => {
                    self.ex(st, extra, &args[0])?;
                    t("", S::Str)
                }
                Callee::Builtin(B::Print) => {
                    self.ex(st, extra, &args[0])?;
                    t("", S::Str)
                }
                Callee::User(i) => return self.call(st, extra, *i, args, e),
                _ => return self.unsupported(e.sp, &format!("`{n}`")),
            },
            _ => return self.unsupported(e.sp, "this expression"),
        };
        Some(r)
    }

    /// `r` stays in the range of its type.
    fn fits(&mut self, st: &St, extra: &[String], r: &Term, ty: &Ty, sp: Span) {
        let Some((lo, hi)) = range(ty) else { return };
        let name = if *ty == Ty::Int { "int" } else { "long" };
        let m = format!("`{}` may leave the {name} range", text(self.src, sp));
        self.obl(st, extra, format!("(and (<= {0} {1}) (<= {1} {2}))", num(lo), r.s, num(hi)), sp, m);
    }

    fn call(&mut self, st: &mut St, extra: &[String], i: usize, args: &[Expr], e: &Expr) -> Option<Term> {
        let g = &self.p.funcs[i];
        let mut vals = HashMap::new();
        for (k, a) in args.iter().enumerate() {
            let v = self.ex(st, extra, a)?;
            if let Some(pn) = g.params.get(k) {
                vals.insert(pn.0.clone(), self.name(v));
            }
        }
        let get = |_: &Gen, n: &str| vals.get(n).cloned();
        for c in self.specs(REQUIRES, g.sp) {
            let goal = self.clause(&c.e, &get, &vals)?;
            let m = format!("requires {} of {} may fail here", text(self.src, c.e.sp), g.name);
            self.obl(st, extra, goal.s, e.sp, m);
        }
        let k = sort(&g.ret_ty);
        let r = match k {
            Some(k) => self.fresh(k, Some(&g.ret_ty)),
            None if g.ret_ty == Ty::Void => t("", S::Str),
            None => return self.unsupported(e.sp, &format!("a result of type {:?}", g.ret_ty)),
        };
        let mut with_r = vals.clone();
        with_r.insert("result".into(), r.clone());
        let get = |_: &Gen, n: &str| with_r.get(n).cloned();
        for c in self.specs(ENSURES, g.sp) {
            let fact = self.clause(&c.e, &get, &vals)?;
            st.pc.push(fact.s);
        }
        Some(r)
    }

    fn block(&mut self, st: &mut St, b: &[Stmt]) {
        let depth = self.names.len();
        for s in b {
            if !st.live || self.bad.is_some() {
                break;
            }
            self.stmt(st, s);
        }
        self.names.truncate(depth);
    }

    fn stmt(&mut self, st: &mut St, s: &Stmt) {
        match &s.k {
            SK::Let(n, _, _, _, _, v, id) => {
                let ty = &self.f.locals[*id];
                if sort(ty).is_none() {
                    self.unsupported(s.sp, &format!("a value of type {ty:?}"));
                    return;
                }
                let Some(x) = self.ex(st, &[], v) else { return };
                let x = self.name(x);
                st.env.insert(*id, x);
                self.names.push((n.clone(), *id));
            }
            SK::Assign(lhs, op, v) => {
                let EK::Var(_, id) = &lhs.k else {
                    self.unsupported(lhs.sp, "a store to a field or an item");
                    return;
                };
                let Some(mut x) = self.ex(st, &[], v) else { return };
                if let Some(op) = op {
                    let Some(old) = st.env.get(id).cloned() else { return };
                    if matches!(op, Op::Div | Op::Rem) {
                        let m = format!("`{}` may divide by zero", text(self.src, s.sp));
                        self.obl(st, &[], format!("(not (= {} 0))", x.s), s.sp, m);
                    }
                    let Some(r) = bin(*op, &old, &x) else {
                        self.unsupported(s.sp, "this operator");
                        return;
                    };
                    if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                        self.fits(st, &[], &r, &lhs.ty, s.sp);
                    }
                    x = r;
                }
                let x = self.name(x);
                st.env.insert(*id, x);
            }
            SK::Expr(e) => {
                self.ex(st, &[], e);
            }
            SK::Assert(e) => {
                let Some(c) = self.ex(st, &[], e) else { return };
                let m = format!("assert {} may fail", text(self.src, e.sp));
                self.obl(st, &[], c.s.clone(), e.sp, m);
                st.pc.push(c.s);
            }
            SK::If(c, a, b) => {
                // a check made by src/contracts.rs: the proof is about the clause itself
                if matches!(a.first(), Some(Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, _, Callee::Builtin(B::Contract)), .. }), .. })) {
                    return;
                }
                let Some(c) = self.ex(st, &[], c) else { return };
                let mut x = st.with(c.s.clone());
                self.block(&mut x, a);
                let mut y = st.with(format!("(not {})", c.s));
                self.block(&mut y, b);
                *st = self.join(vec![x, y]);
            }
            SK::While(c, body) => self.while_loop(st, s.sp, c, body),
            SK::For(n, _, a, b, body, id) => self.for_loop(st, s.sp, n, a, b, body, *id),
            SK::Return(v) => {
                let r = match v {
                    Some(v) => match self.ex(st, &[], v) {
                        Some(r) => Some(r),
                        None => return,
                    },
                    None => None,
                };
                self.ensures(st, r, s.sp);
                st.live = false;
            }
            SK::Break | SK::Continue => {
                let Some(l) = self.loops.last_mut() else { return };
                if matches!(s.k, SK::Break) { l.breaks.push(st.clone()) } else { l.conts.push(st.clone()) }
                st.live = false;
            }
            SK::Each(..) => {
                self.unsupported(s.sp, "`for x in items`");
            }
            SK::Match(_) => {
                self.unsupported(s.sp, "`match`");
            }
            SK::Conc(_) => {
                self.unsupported(s.sp, "parallel code");
            }
        }
    }

    fn ensures(&mut self, st: &St, r: Option<Term>, sp: Span) {
        let mut names = self.entry.clone();
        if let Some(r) = r {
            names.insert("result".into(), r);
        }
        let get = |_: &Gen, n: &str| names.get(n).cloned();
        let entry = self.entry.clone();
        for c in self.specs(ENSURES, self.f.sp) {
            let Some(goal) = self.clause(&c.e, &get, &entry) else { return };
            let line = if sp.line > 0 { format!(" at the return on line {}", sp.line) } else { String::new() };
            let m = format!("ensures {} of {} may fail{line}", text(self.src, c.e.sp), self.f.name);
            self.obl(st, &[], goal.s, c.e.sp, m);
        }
    }

    /// The states that reach the same place, as one.
    fn join(&mut self, sts: Vec<St>) -> St {
        let mut live: Vec<St> = sts.into_iter().filter(|s| s.live).collect();
        if live.len() <= 1 {
            return live.pop().unwrap_or(St { env: HashMap::new(), pc: vec!["false".into()], live: false });
        }
        let gs: Vec<String> = live.iter().map(|s| and(&s.pc)).collect();
        let g: Vec<String> = gs.into_iter().map(|x| self.name(t(x, S::Bool)).s).collect();
        let mut env = HashMap::new();
        let ids: Vec<usize> = live[0].env.keys().copied().filter(|k| live.iter().all(|s| s.env.contains_key(k))).collect();
        for id in ids {
            let first = live[0].env[&id].clone();
            if live.iter().all(|s| s.env[&id].s == first.s) || first.k == S::Str {
                env.insert(id, first);
                continue;
            }
            let mut x = live.last().unwrap().env[&id].s.clone();
            for k in (0..live.len() - 1).rev() {
                x = format!("(ite {} {} {x})", g[k], live[k].env[&id].s);
            }
            let v = self.name(t(x, first.k));
            env.insert(id, v);
        }
        let pc = if g.len() == 1 { g[0].clone() } else { format!("(or {})", g.join(" ")) };
        St { env, pc: vec![pc], live: true }
    }

    /// Local ids that `b` assigns.
    fn assigned(b: &[Stmt], out: &mut Vec<usize>) {
        for s in b {
            match &s.k {
                SK::Assign(l, ..) => {
                    if let EK::Var(_, id) = &l.k {
                        out.push(*id)
                    }
                }
                SK::If(_, a, b) => {
                    Self::assigned(a, out);
                    Self::assigned(b, out);
                }
                SK::While(_, b) | SK::For(.., b, _) | SK::Each(_, _, _, b, _) => Self::assigned(b, out),
                _ => {}
            }
        }
    }

    /// The state at the head of a loop: what the body assigns is forgotten.
    fn havoc(&mut self, st: &St, body: &[Stmt]) -> St {
        let mut ids = vec![];
        Self::assigned(body, &mut ids);
        let mut h = st.clone();
        for id in ids {
            if let Some(old) = h.env.get(&id) {
                let k = old.k;
                let v = self.fresh(k, Some(&self.f.locals[id].clone()));
                h.env.insert(id, v);
            }
        }
        h
    }

    fn invariants(&mut self, st: &St, at: usize, bind: Option<(&str, &Term)>, assume: bool, msg: &str) -> Option<Vec<String>> {
        let mut facts = vec![];
        let env = st.env.clone();
        let names = self.names.clone();
        let get = |_: &Gen, n: &str| {
            if let Some((b, v)) = bind {
                if b == n {
                    return Some(v.clone());
                }
            }
            names.iter().rev().find(|x| x.0 == n).and_then(|x| env.get(&x.1).cloned())
        };
        let entry = self.entry.clone();
        for c in self.loop_specs(LOOP_INV, at) {
            let x = self.clause(&c.e, &get, &entry)?;
            if !assume {
                let m = format!("invariant {} {msg}", text(self.src, c.e.sp));
                self.obl(st, &[], x.s.clone(), c.e.sp, m);
            }
            facts.push(x.s);
        }
        Some(facts)
    }

    fn measure(&mut self, st: &St, at: usize) -> Option<Vec<(Term, Span, String)>> {
        let env = st.env.clone();
        let names = self.names.clone();
        let get = |_: &Gen, n: &str| names.iter().rev().find(|x| x.0 == n).and_then(|x| env.get(&x.1).cloned());
        let entry = self.entry.clone();
        let mut out = vec![];
        for c in self.loop_specs(DECREASES, at) {
            let x = self.clause(&c.e, &get, &entry)?;
            out.push((self.name(x), c.e.sp, text(self.src, c.e.sp)));
        }
        Some(out)
    }

    fn while_loop(&mut self, st: &mut St, sp: Span, c: &Expr, body: &[Stmt]) {
        if self.invariants(st, sp.s, None, false, "may be false when the loop starts").is_none() {
            return;
        }
        let mut h = self.havoc(st, body);
        let Some(inv) = self.invariants(&h, sp.s, None, true, "") else { return };
        h.pc.extend(inv);
        let Some(c) = self.ex(&mut h, &[], c) else { return };
        let mut b = h.with(c.s.clone());
        let Some(before) = self.measure(&b, sp.s) else { return };
        for (d, dsp, txt) in &before {
            self.obl(&b, &[], format!("(<= 0 {})", d.s), *dsp, format!("decreases {txt} may be below 0 in a round"));
        }
        self.loops.push(Loop { breaks: vec![], conts: vec![] });
        self.block(&mut b, body);
        let l = self.loops.pop().unwrap();
        let mut ends = l.conts;
        ends.push(b);
        for e in ends.iter().filter(|e| e.live) {
            self.invariants(e, sp.s, None, false, "may not hold after a round of the loop");
            if let Some(after) = self.measure(e, sp.s) {
                for ((d0, dsp, txt), (d1, ..)) in before.iter().zip(after) {
                    self.obl(e, &[], format!("(< {} {})", d1.s, d0.s), *dsp, format!("decreases {txt} may not go down in a round"));
                }
            }
        }
        let mut out = l.breaks;
        out.push(h.with(format!("(not {})", c.s)));
        *st = self.join(out);
    }

    #[allow(clippy::too_many_arguments)]
    fn for_loop(&mut self, st: &mut St, sp: Span, n: &str, a: &Expr, b: &Expr, body: &[Stmt], id: usize) {
        let Some(lo) = self.ex(st, &[], a) else { return };
        let Some(hi) = self.ex(st, &[], b) else { return };
        let (lo, hi) = (self.name(lo), self.name(hi));
        if self.invariants(st, sp.s, Some((n, &lo)), false, "may be false when the loop starts").is_none() {
            return;
        }
        let mut h = self.havoc(st, body);
        let k = self.fresh(S::Int, None);
        h.pc.push(format!("(or (and (<= {0} {1}) (<= {1} {2})) (= {1} {0}))", lo.s, k.s, hi.s));
        let Some(inv) = self.invariants(&h, sp.s, Some((n, &k)), true, "") else { return };
        h.pc.extend(inv);
        let c = format!("(< {} {})", k.s, hi.s);
        let mut bs = h.with(c.clone());
        bs.env.insert(id, k.clone());
        self.names.push((n.to_string(), id));
        self.loops.push(Loop { breaks: vec![], conts: vec![] });
        self.block(&mut bs, body);
        let l = self.loops.pop().unwrap();
        self.names.pop();
        let next = t(format!("(+ {} 1)", k.s), S::Int);
        let mut ends = l.conts;
        ends.push(bs);
        for e in ends.iter().filter(|e| e.live) {
            self.invariants(e, sp.s, Some((n, &next)), false, "may not hold after a round of the loop");
        }
        let mut out = l.breaks;
        out.push(h.with(format!("(not {c})")));
        *st = self.join(out);
    }

    fn run(&mut self) -> St {
        let f = self.f;
        let mut st = St { env: HashMap::new(), pc: vec![], live: true };
        for (i, (n, _, _)) in f.params.iter().enumerate() {
            let ty = f.locals[i].clone();
            let Some(k) = sort(&ty) else {
                self.unsupported(f.params[i].1, &format!("a parameter of type {ty:?}"));
                return st;
            };
            let v = if k == S::Str { t("", S::Str) } else { self.fresh(k, Some(&ty)) };
            if k != S::Str {
                self.params.push((n.clone(), v.s.clone()));
            }
            st.env.insert(i, v.clone());
            self.entry.insert(n.clone(), v);
            self.names.push((n.clone(), i));
        }
        if f.ret_ty != Ty::Void && sort(&f.ret_ty).is_none() {
            self.unsupported(f.sp, &format!("a result of type {:?}", f.ret_ty));
            return st;
        }
        let entry = self.entry.clone();
        let get = |_: &Gen, n: &str| entry.get(n).cloned();
        for c in self.specs(REQUIRES, f.sp) {
            let Some(x) = self.clause(&c.e, &get, &entry) else { return st };
            st.pc.push(x.s);
        }
        self.block(&mut st, &f.body);
        if st.live && f.ret_ty == Ty::Void {
            self.ensures(&st.clone(), None, f.sp);
        }
        st
    }

    fn script(&self) -> String {
        let mut o = String::from("(set-option :produce-models true)\n");
        o += &format!("(set-option :timeout {TIMEOUT})\n");
        o += "(define-fun tdiv ((a Int) (b Int)) Int (ite (>= a 0) (ite (> b 0) (div a b) (- (div a (- b)))) (ite (> b 0) (- (div (- a) b)) (div (- a) (- b)))))\n";
        for d in &self.decls {
            o += d;
            o.push('\n');
        }
        for d in &self.defs {
            o += &format!("(assert {d})\n");
        }
        let values: Vec<&str> = self.params.iter().map(|p| p.1.as_str()).collect();
        for (i, ob) in self.obls.iter().enumerate() {
            o += &format!("(echo \"@{i}\")\n(push)\n(assert {})\n(assert (not {}))\n(check-sat)\n", ob.pc, ob.goal);
            if !values.is_empty() {
                o += &format!("(get-value ({}))\n", values.join(" "));
            }
            o += "(pop)\n";
        }
        o
    }
}

fn bin(op: Op, a: &Term, b: &Term) -> Option<Term> {
    let o = match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => return Some(t(format!("(tdiv {} {})", a.s, b.s), S::Int)),
        Op::Rem => return Some(t(format!("(- {0} (* {1} (tdiv {0} {1})))", a.s, b.s), S::Int)),
        Op::Eq => return Some(t(format!("(= {} {})", a.s, b.s), S::Bool)),
        Op::Ne => return Some(t(format!("(not (= {} {}))", a.s, b.s), S::Bool)),
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::And => "and",
        Op::Or => "or",
        _ => return None,
    };
    let k = if op.is_cmp() || matches!(op, Op::And | Op::Or) { S::Bool } else { S::Int };
    Some(t(format!("({o} {} {})", a.s, b.s), k))
}

/// The solver: FLEDGE_Z3, else `z3` in PATH.
fn solver() -> String {
    std::env::var("FLEDGE_Z3").unwrap_or_else(|_| "z3".into())
}

/// Results of the script: per obligation, "sat", "unsat" or "unknown", and the values of a model.
fn solve(script: &str) -> Result<Vec<(String, String)>, String> {
    let mut c = Command::new(solver()).args(["-in", "-smt2"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    c.stdin.take().unwrap().write_all(script.as_bytes()).map_err(|e| e.to_string())?;
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&out.stdout);
    let mut res: Vec<(String, String)> = vec![];
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with('@') {
            res.push((String::new(), String::new()));
        } else if let Some(r) = res.last_mut() {
            if matches!(l, "sat" | "unsat" | "unknown") {
                r.0 = l.into();
            } else if l.starts_with("((") || !r.1.is_empty() && !l.starts_with("(error") {
                // a model may take several lines
                r.1.push_str(l);
                r.1.push(' ');
            }
        }
    }
    Ok(res)
}

/// `((v0 5) (v1 (- 3)))` with the names of the parameters: `n = 5, m = -3`.
fn example(model: &str, params: &[(String, String)]) -> String {
    let mut out = vec![];
    for (name, c) in params {
        let Some(at) = model.find(&format!("({c} ")) else { continue };
        let rest = &model[at + c.len() + 2..];
        let v = if let Some(r) = rest.strip_prefix("(- ") {
            format!("-{}", &r[..r.find(')').unwrap_or(r.len())])
        } else {
            rest[..rest.find(')').unwrap_or(rest.len())].to_string()
        };
        out.push(format!("{name} = {v}"));
    }
    out.join(", ")
}

/// Proves the `@verify` functions of a checked program `p`.
pub fn run(p: &Prog, src: &str) -> Vec<Diag> {
    let marked: Vec<&Attr> = p.attrs.iter().filter(|a| a.name == "verify").collect();
    if marked.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for a in &marked {
        if !a.args.is_empty() || !p.funcs.iter().any(|f| f.sp == a.on) {
            out.push(Diag::new("FDG0015", a.sp, "@verify stands before a function, without arguments: @verify fn name(...)"));
        }
    }
    let funcs: Vec<&Func> = p.funcs.iter().filter(|f| f.ext.is_none() && marked.iter().any(|a| a.on == f.sp)).collect();
    let mut gens = vec![];
    for f in funcs {
        let mut g = Gen { p, src, f, decls: vec![], defs: vec![], n: 0, obls: vec![], bad: None, params: vec![], entry: HashMap::new(), names: vec![], loops: vec![] };
        g.run();
        if let Some(d) = g.bad.take() {
            out.push(d);
            continue;
        }
        gens.push(g);
    }
    if gens.is_empty() {
        return out;
    }
    let scripts: Vec<String> = gens.iter().map(|g| g.script()).collect();
    if std::env::var("FLEDGE_VERIFY_DUMP").is_ok() {
        for s in &scripts {
            eprintln!("{s}");
        }
    }
    let results: Vec<Result<Vec<(String, String)>, String>> = std::thread::scope(|s| {
        let hs: Vec<_> = scripts.iter().map(|sc| s.spawn(move || solve(sc))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("the solver failed".into()))).collect()
    });
    let mut seen = std::collections::HashSet::new();
    // without a solver: one warning for all
    if let Some(Err(e)) = results.iter().find(|r| r.is_err()) {
        let names: Vec<&str> = gens.iter().map(|g| g.f.name.as_str()).collect();
        let a = marked.iter().find(|a| a.on == gens[0].f.sp).unwrap();
        out.push(Diag::new("FDG2112", a.sp, format!("not proved: {} (no SMT solver, {}: {e}); install z3 or set FLEDGE_Z3. Their contracts are checked when they run", names.join(", "), solver())));
        return out;
    }
    for (g, r) in gens.iter().zip(results) {
        let Ok(r) = r else { continue };
        for (i, ob) in g.obls.iter().enumerate() {
            let (res, model) = r.get(i).cloned().unwrap_or_default();
            if res == "unsat" {
                continue;
            }
            let msg = match res.as_str() {
                "sat" => {
                    let ex = example(&model, &g.params);
                    if ex.is_empty() { format!("{}: not proved", ob.msg) } else { format!("{}: not proved, for example with {ex}", ob.msg) }
                }
                "unknown" => format!("{}: not proved in time", ob.msg),
                _ => format!("{}: the solver gave no answer", ob.msg),
            };
            if seen.insert((ob.sp.s, ob.sp.e, msg.clone())) {
                out.push(Diag::new("FDG0033", ob.sp, msg));
            }
        }
    }
    out
}
