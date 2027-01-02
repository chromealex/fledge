//! Contracts that certainly fail (FDG0024, spec/contracts.md "Checked when the program is compiled"). This is a
//! check for simple cases, not a prover: `main` is run over what is known without running the program, and the
//! walk ends at the first place that the program may not reach. So whatever it reports happens in every run that
//! does not stop with another error before.
//!
//! - A value is a range of an int or long, a constant f64 or str, an enum value, or an array or struct made on the
//!   way, of which the length or the fields are known. All else is unknown.
//! - A branch that may not be taken is not walked. What it may change is forgotten; if it may leave the function,
//!   end the program or run forever, the walk ends (`calm`).
//! - Arrays and structs are followed by identity, so other names of them see the same changes. A change through an
//!   unknown reference makes all of them unknown.
//! - Function values, threads and C functions of the program end the walk: they may do anything.
//! - `STEPS` bounds the work, whatever the size of the program.
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::fast::{blocks, chain, exprs, parts, stops};
use std::rc::Rc;

const STEPS: usize = 20_000;
/// Rounds of a loop that are walked one by one
const ROUNDS: i64 = 64;
const DEPTH: usize = 40;
const LEN: Rg = (0, i32::MAX as i64);
const BOOL: Rg = (0, 1);

#[derive(Clone, Debug)]
enum V {
    Unknown,
    /// an int, long or bool
    Int(Rg),
    F64(f64),
    Str(Rc<str>),
    Tag(usize, Rc<Vec<V>>),
    /// an array or struct, in `heap`
    Obj(usize),
}
#[derive(Clone)]
enum Obj {
    Arr(Rg),
    Struct(Vec<V>),
}
enum Flow {
    Next,
    Break,
    Continue,
    Return(V),
}
/// Why the walk ends: the function may have returned here, or the program may have ended.
enum End {
    Func,
    All,
}
type Res<T> = Result<T, End>;

struct Walk<'a> {
    p: &'a Prog,
    user: &'a dyn Fn(Span) -> bool,
    steps: usize,
    vars: Vec<V>,
    heap: Vec<Obj>,
    /// objects before this one are unknown
    base: usize,
    /// counts changes of objects
    changes: usize,
    /// the calls that we are in
    calls: Vec<Span>,
    /// per function whether it always returns (or stops with an error): 0 not known yet, 1 being looked at, 2 yes, 3 no
    calm: Vec<u8>,
    found: Option<Diag>,
}

/// The first contract clause that certainly fails when the program runs. `user`: is this place in a file of the
/// program, not in a standard module?
pub fn refute(p: &Prog, user: &dyn Fn(Span) -> bool) -> Option<Diag> {
    let main = p.funcs.iter().position(|f| f.name == "main" && !f.is_test && f.ext.is_none())?;
    let mut w = Walk { p, user, steps: STEPS, vars: vec![], heap: vec![], base: 0, changes: 0, calls: vec![], calm: vec![0; p.funcs.len()], found: None };
    let _ = w.enter(main, vec![]);
    w.found
}

fn num(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Long)
}
fn bool_of(b: bool) -> V {
    V::Int((b as i64, b as i64))
}
fn constant(v: &V) -> Option<i64> {
    match v {
        V::Int(r) if r.0 == r.1 => Some(r.0),
        _ => None,
    }
}
fn truth(v: &V) -> Option<bool> {
    constant(v).map(|x| x != 0)
}
/// Any value of a type
fn any(t: &Ty) -> V {
    match t {
        Ty::Bool => V::Int(BOOL),
        t if num(&t.val()) => V::Int(t.rg()),
        _ => V::Unknown,
    }
}
fn is_fn(t: &Ty) -> bool {
    matches!(t, Ty::Fn(..))
}

impl Walk<'_> {
    fn tick(&mut self) -> Res<()> {
        self.steps = self.steps.saturating_sub(1);
        if self.steps == 0 { Err(End::All) } else { Ok(()) }
    }
    fn forget(&mut self) {
        self.base = self.heap.len();
        self.changes += 1;
    }
    fn make(&mut self, o: Obj) -> V {
        self.heap.push(o);
        V::Obj(self.heap.len() - 1)
    }
    fn obj(&self, v: &V) -> Option<usize> {
        match v {
            V::Obj(i) if *i >= self.base => Some(*i),
            _ => None,
        }
    }

    // code that is not walked

    /// Does `b` always come to its end (or stop the program with an error)? `ret`: a `return` is fine too;
    /// `lp`: it is in a loop that is all looked at, so `break` and `continue` are.
    fn calm(&mut self, b: &[Stmt], ret: bool, lp: bool, depth: usize) -> Res<bool> {
        for s in b {
            self.tick()?;
            let inner = match &s.k {
                SK::While(..) | SK::Conc(_) => return Ok(false), // it may never end
                SK::Return(_) if !ret => return Ok(false),
                SK::Break | SK::Continue if !lp => return Ok(false),
                SK::For(..) | SK::Each(..) => true,
                _ => lp,
            };
            for (e, _) in exprs(s) {
                if !self.calm_expr(e, depth)? {
                    return Ok(false);
                }
            }
            for b in blocks(s) {
                if !self.calm(b, ret, inner, depth)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    fn calm_expr(&mut self, e: &Expr, depth: usize) -> Res<bool> {
        self.tick()?;
        let ok = match &e.k {
            EK::CallFn(..) | EK::Call(_, _, _, Callee::Builtin(B::Exit | B::Conc) | Callee::Unresolved | Callee::Plain | Callee::Method) => false,
            EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) => self.calm_fn(*f, depth + 1)?,
            EK::Match(m) => {
                let mut ok = true;
                for a in &m.arms {
                    ok = ok && self.calm(&a.body, false, false, depth)?;
                }
                ok
            }
            _ => true,
        };
        if !ok {
            return Ok(false);
        }
        let mut v = vec![];
        parts(e, &mut |x| v.push(x));
        for x in v {
            if !self.calm_expr(x, depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn calm_fn(&mut self, f: usize, depth: usize) -> Res<bool> {
        match self.calm[f] {
            0 if depth < DEPTH => {}
            x => return Ok(x == 2), // recursion may have no end
        }
        self.calm[f] = 1;
        let func = &self.p.funcs[f];
        let yes = match &func.ext {
            Some(_) => !(self.user)(func.sp) && !func.locals[..func.nparams].iter().any(is_fn),
            None => self.calm(&func.body, true, false, depth)?,
        };
        self.calm[f] = if yes { 2 } else { 3 };
        Ok(yes)
    }
    /// Goes past `b`, which may run any number of times.
    fn skip(&mut self, b: &[Stmt], lp: bool) -> Res<()> {
        if !self.calm(b, false, lp, 0)? {
            return Err(End::Func);
        }
        self.forget();
        self.lose(b);
        Ok(())
    }
    /// The variables that `b` sets are unknown now.
    fn lose(&mut self, b: &[Stmt]) {
        for s in b {
            if let SK::Assign(Expr { k: EK::Var(_, id), .. }, ..) = &s.k {
                self.vars[*id] = V::Unknown;
            }
            blocks(s).into_iter().for_each(|b| self.lose(b));
        }
    }
    fn skip_expr(&mut self, e: &Expr) -> Res<V> {
        if !self.calm_expr(e, 0)? {
            return Err(End::Func);
        }
        if !e.is_simple() {
            self.forget();
        }
        Ok(any(&e.ty))
    }

    // functions

    fn enter(&mut self, f: usize, args: Vec<V>) -> Res<V> {
        let func = &self.p.funcs[f];
        if func.ext.is_some() || self.calls.len() >= DEPTH {
            return self.unseen(f);
        }
        self.steps = self.steps.saturating_sub(func.locals.len() / 16);
        let mut vars = vec![V::Unknown; func.locals.len()];
        vars[..args.len()].clone_from_slice(&args);
        let old = std::mem::replace(&mut self.vars, vars);
        let r = self.block(&func.body);
        self.vars = old;
        match r {
            Ok(Flow::Return(v)) => Ok(v),
            Ok(_) => Ok(V::Unknown),
            // it returns, but we do not know where
            Err(End::Func) => self.unseen(f),
            Err(End::All) => Err(End::All),
        }
    }
    fn unseen(&mut self, f: usize) -> Res<V> {
        if !self.calm_fn(f, 0)? {
            return Err(End::All);
        }
        self.forget();
        Ok(any(&self.p.funcs[f].ret_ty))
    }

    // statements

    fn block(&mut self, b: &[Stmt]) -> Res<Flow> {
        for s in b {
            match self.stmt(s)? {
                Flow::Next => {}
                f => return Ok(f),
            }
        }
        Ok(Flow::Next)
    }
    fn stmt(&mut self, s: &Stmt) -> Res<Flow> {
        self.tick()?;
        match &s.k {
            SK::Let(.., e, id) => match self.full(e)? {
                Ok(v) => self.vars[*id] = v,
                Err(f) => return Ok(f),
            },
            SK::Expr(e) => {
                self.eval(e)?;
            }
            SK::Assert(e) => {
                if truth(&self.eval(e)?) == Some(false) {
                    return Err(End::All);
                }
            }
            SK::Return(None) => return Ok(Flow::Return(V::Unknown)),
            SK::Return(Some(e)) => {
                return Ok(match self.full(e)? {
                    Ok(v) => Flow::Return(v),
                    Err(f) => f,
                })
            }
            SK::Break => return Ok(Flow::Break),
            SK::Continue => return Ok(Flow::Continue),
            SK::Assign(l, op, r) => return self.assign(l, *op, r),
            SK::If(c, x, y) => {
                let t = truth(&self.eval(c)?);
                if stops(x) {
                    return match t {
                        Some(true) => {
                            self.report(x, s.sp);
                            Err(End::All)
                        }
                        // it holds, or the program stops here
                        _ => Ok(Flow::Next),
                    };
                }
                match t {
                    Some(true) => return self.block(x),
                    Some(false) => return self.block(y),
                    None => {
                        self.skip(x, false)?;
                        self.skip(y, false)?;
                    }
                }
            }
            SK::While(c, body) => {
                for _ in 0..ROUNDS {
                    match truth(&self.eval(c)?) {
                        Some(true) => match self.block(body)? {
                            Flow::Break => return Ok(Flow::Next),
                            Flow::Return(v) => return Ok(Flow::Return(v)),
                            _ => {}
                        },
                        Some(false) => return Ok(Flow::Next),
                        None => break,
                    }
                }
                return Err(End::All); // no one knows whether it ends
            }
            SK::For(_, _, a, b, body, id) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                let (V::Int(a), V::Int(b)) = (a, b) else {
                    self.skip(body, true)?;
                    return Ok(Flow::Next);
                };
                if b.1 <= a.0 {
                    return Ok(Flow::Next);
                }
                if b.0 <= a.1 {
                    self.skip(body, true)?; // it may not run at all
                    return Ok(Flow::Next);
                }
                let all = a.0 == a.1 && b.0 == b.1 && b.0.checked_sub(a.0).is_some_and(|n| n <= ROUNDS);
                let rounds = if all { b.0 - a.0 } else { 1 };
                for k in 0..rounds {
                    self.vars[*id] = V::Int((a.0 + k, a.1 + k));
                    match self.block(body)? {
                        Flow::Break => return Ok(Flow::Next),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                if !all {
                    self.skip(body, true)?;
                }
            }
            SK::Each(_, _, a, body, id) => {
                let v = self.eval(a)?;
                let n = self.len(&v);
                if n.1 == 0 {
                    return Ok(Flow::Next);
                }
                if n.0 > 0 {
                    self.vars[*id] = match &a.ty {
                        Ty::Arr(t) => any(t),
                        _ => V::Unknown,
                    };
                    match self.block(body)? {
                        Flow::Break => return Ok(Flow::Next),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                self.skip(body, true)?;
            }
            SK::Match(m) => {
                return Ok(match self.matching(m)? {
                    Ok(_) => Flow::Next,
                    Err(f) => f,
                })
            }
            SK::Conc(_) => return Err(End::All),
        }
        Ok(Flow::Next)
    }
    /// The whole value of a statement: only there a match may leave the block.
    fn full(&mut self, e: &Expr) -> Res<Result<V, Flow>> {
        match &e.k {
            EK::Match(m) => self.matching(m),
            _ => self.eval(e).map(Ok),
        }
    }
    fn matching(&mut self, m: &Match) -> Res<Result<V, Flow>> {
        let on = self.eval(&m.on)?;
        let key = match &on {
            V::Int(r) if r.0 == r.1 => Some(Key::Int(r.0)),
            V::Tag(t, _) => Some(Key::Int(*t as i64)),
            V::Str(s) => Some(Key::Str(s.to_string())),
            _ => None,
        };
        let Some(key) = key else {
            let gives = m.arms.iter().any(|a| a.value.is_some());
            for a in &m.arms {
                if gives && a.value.is_none() || !self.calm(&a.body, false, false, 0)? {
                    return Err(End::Func);
                }
                if let Some(v) = &a.value {
                    self.skip_expr(v)?;
                }
            }
            self.forget();
            m.arms.iter().for_each(|a| self.lose(&a.body));
            return Ok(Ok(V::Unknown));
        };
        let Some(a) = m.arms.iter().find(|a| a.rest || a.keys.contains(&key)) else { return Err(End::All) };
        for (n, id) in &a.binds {
            self.vars[*id] = match &on {
                V::Tag(_, v) if !a.rest => v.get(*n).cloned().unwrap_or(V::Unknown),
                _ => V::Unknown,
            };
        }
        match self.block(&a.body)? {
            Flow::Next => {}
            f => return Ok(Err(f)),
        }
        match &a.value {
            Some(e) => self.full(e),
            None => Ok(Ok(V::Unknown)),
        }
    }
    fn assign(&mut self, l: &Expr, op: Option<Op>, r: &Expr) -> Res<Flow> {
        // where it goes; a change made by the right side may come before or after this is read
        let (to, old) = match &l.k {
            EK::Var(..) => (None, if op.is_some() { self.eval(l)? } else { V::Unknown }),
            EK::Field(x, ..) => {
                let to = self.eval(x)?;
                (Some(to), if op.is_some() { self.eval(l)? } else { V::Unknown })
            }
            // a new key of a map is no error
            _ => (None, if op.is_some() { self.eval(l)? } else { V::Unknown }),
        };
        let before = self.changes;
        let v = match self.full(r)? {
            Ok(v) => v,
            Err(f) => return Ok(f),
        };
        let old = if self.changes != before && !matches!(l.k, EK::Var(..)) { any(&l.ty) } else { old };
        let mut v = match op {
            Some(op) if num(&l.ty) && num(&r.ty) && (l.ty == r.ty || matches!(op, Op::Shl | Op::Shr)) => self.arith(op, &l.ty, &old, &v)?,
            Some(_) => any(&l.ty),
            None => v,
        };
        match &l.k {
            EK::Var(_, id) => self.vars[*id] = v,
            EK::Field(_, _, _, i) => {
                let t = self.p.place(l);
                if matches!(&v, V::Int(r) if t.small() && !within(*r, t.rg())) {
                    v = any(t);
                }
                match self.obj(&to.unwrap()) {
                    Some(o) => {
                        if let Obj::Struct(f) = &mut self.heap[o] {
                            f[*i] = v;
                        }
                        self.changes += 1;
                    }
                    None => self.forget(),
                }
            }
            // items are not followed, but the parts may change something
            EK::Index(a, i) => {
                self.all([&**a, &**i].into_iter())?;
                self.changes += 1;
            }
            _ => self.forget(),
        }
        Ok(Flow::Next)
    }

    // expressions

    /// The parts of an expression. A backend may read a part after a later one has changed it.
    fn all<'e>(&mut self, v: impl Iterator<Item = &'e Expr>) -> Res<Vec<V>> {
        let mut out: Vec<V> = vec![];
        let mut tys = vec![];
        for e in v {
            let before = self.changes;
            let x = self.eval(e)?;
            if self.changes != before {
                for (o, t) in out.iter_mut().zip(&tys) {
                    if !matches!(o, V::Obj(_)) {
                        *o = any(t);
                    }
                }
            }
            out.push(x);
            tys.push(e.ty.clone());
        }
        Ok(out)
    }
    fn eval(&mut self, e: &Expr) -> Res<V> {
        self.tick()?;
        let v = self.value(e)?;
        Ok(match v {
            V::Unknown => any(&e.ty),
            v => v,
        })
    }
    fn value(&mut self, e: &Expr) -> Res<V> {
        Ok(match &e.k {
            EK::Int(v) if num(&e.ty) => V::Int((*v as i64, *v as i64)),
            EK::Bool(b) => bool_of(*b),
            EK::Float(x) if e.ty == Ty::Float => V::F64(*x),
            EK::Str(s) => V::Str(s.as_str().into()),
            EK::Var(_, id) => self.vars[*id].clone(),
            EK::Widen(x) => {
                let v = self.eval(x)?;
                if e.ty == Ty::Long { v } else { V::Unknown }
            }
            EK::Neg(x) => match self.eval(x)? {
                V::F64(x) if e.ty == Ty::Float => V::F64(-x),
                v if num(&e.ty) => self.arith(Op::Sub, &e.ty, &V::Int((0, 0)), &v)?,
                _ => V::Unknown,
            },
            EK::Not(x) => match truth(&self.eval(x)?) {
                Some(b) => bool_of(!b),
                None => V::Unknown,
            },
            EK::Inv(x) => match self.eval(x)? {
                V::Int(r) if num(&e.ty) => V::Int((!r.1, !r.0)),
                _ => V::Unknown,
            },
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                // the value of the left side that decides
                let key = *op == Op::Or;
                match truth(&self.eval(l)?) {
                    Some(b) if b == key => bool_of(key),
                    Some(_) => self.eval(r)?,
                    None => {
                        self.skip_expr(r)?;
                        // without effects: if it decides, the left side does not matter
                        match if r.is_simple() { self.eval(r).ok() } else { None } {
                            Some(v) if truth(&v) == Some(key) => v,
                            _ => V::Unknown,
                        }
                    }
                }
            }
            EK::Bin(op, l, r) => {
                let v = self.all([&**l, &**r].into_iter())?;
                if op.is_cmp() {
                    return Ok(compare(*op, &v[0], &v[1]).map_or(V::Unknown, bool_of));
                }
                match (&v[0], &v[1]) {
                    (V::F64(a), V::F64(b)) if e.ty == Ty::Float => match op {
                        Op::Add => V::F64(a + b),
                        Op::Sub => V::F64(a - b),
                        Op::Mul => V::F64(a * b),
                        Op::Div => V::F64(a / b),
                        _ => V::Unknown,
                    },
                    (V::Str(a), V::Str(b)) if *op == Op::Add && a.len() + b.len() < 1000 => V::Str(format!("{a}{b}").into()),
                    (a, b) if num(&e.ty) => self.arith(*op, &e.ty, a, b)?,
                    _ => V::Unknown,
                }
            }
            EK::Index(a, i) => {
                let v = self.all([&**a, &**i].into_iter())?;
                if let (V::Int(i), Ty::Arr(_) | Ty::Str) = (&v[1], &a.ty) {
                    if i.1 < 0 || i.0 >= self.len(&v[0]).1 {
                        return Err(End::All); // it stops with FDG1001
                    }
                }
                any(self.p.place(e))
            }
            EK::Field(x, _, _, i) => {
                let v = self.eval(x)?;
                match self.obj(&v).map(|o| &self.heap[o]) {
                    Some(Obj::Struct(f)) => match &f[*i] {
                        V::Unknown => any(self.p.place(e)),
                        v => v.clone(),
                    },
                    _ => any(self.p.place(e)),
                }
            }
            EK::Array(v) => {
                let n = self.all(v.iter())?.len() as i64;
                self.make(Obj::Arr((n, n)))
            }
            EK::Struct(_, v) => {
                let vals = self.all(v.iter().map(|i| &i.val))?;
                let Ty::Struct(s) = e.ty else { return Ok(V::Unknown) };
                if self.p.structs[s].by_value {
                    return Ok(V::Unknown); // copied where it is stored, and objects here are shared
                }
                let tys = &self.p.structs[s].tys;
                let mut f = vec![V::Unknown; tys.len()];
                for (i, x) in v.iter().zip(vals) {
                    // what does not fit in a small field stops the program
                    let fits = !matches!(&x, V::Int(r) if tys[i.idx].small() && !within(*r, tys[i.idx].rg()));
                    f[i.idx] = if fits { x } else { V::Unknown };
                }
                self.make(Obj::Struct(f))
            }
            EK::Variant(_, v, a) => V::Tag(*v, Rc::new(self.all(a.iter())?)),
            EK::Map(v) => {
                self.all(v.iter().flat_map(|(k, x)| [k, x]))?;
                V::Unknown
            }
            EK::Closure(_, a) => {
                self.all(a.iter())?;
                V::Unknown
            }
            EK::Match(m) => match self.matching(m)? {
                Ok(v) => v,
                Err(_) => return Err(End::Func),
            },
            EK::Call(_, _, a, Callee::User(f)) => {
                let v = self.all(a.iter())?;
                self.calls.push(e.sp);
                let r = self.enter(*f, v);
                self.calls.pop();
                r?
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => return self.builtin(*b, a, e),
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Func(_) => V::Unknown,
            // function values may do anything; the rest is not there after checking
            _ => return Err(End::All),
        })
    }
    /// How long an array or str may be
    fn len(&self, v: &V) -> Rg {
        match (v, self.obj(v).map(|o| &self.heap[o])) {
            (V::Str(s), _) => (s.len() as i64, s.len() as i64),
            (_, Some(Obj::Arr(r))) => *r,
            _ => LEN,
        }
    }
    fn arith(&mut self, op: Op, t: &Ty, a: &V, b: &V) -> Res<V> {
        let (V::Int(a), V::Int(b)) = (a, b) else { return Ok(any(t)) };
        let full = t.rg();
        if matches!(op, Op::Add | Op::Sub | Op::Mul) && *t == Ty::Int {
            let (a0, a1, b0, b1) = (a.0 as i128, a.1 as i128, b.0 as i128, b.1 as i128);
            let p = match op {
                Op::Add => [a0 + b0, a1 + b1, a0 + b0, a1 + b1],
                Op::Sub => [a0 - b1, a1 - b0, a0 - b1, a1 - b0],
                _ => [a0 * b0, a0 * b1, a1 * b0, a1 * b1],
            };
            if p.iter().all(|x| *x > full.1 as i128) || p.iter().all(|x| *x < full.0 as i128) {
                return Err(End::All); // it stops with FDG1017
            }
        }
        if matches!(op, Op::Div | Op::Rem) {
            if *b == (0, 0) {
                return Err(End::All);
            }
            if a.0 == a.1 && b.0 == b.1 {
                let r = if op == Op::Div { a.0.checked_div(b.0) } else { a.0.checked_rem(b.0) };
                return match r.filter(|r| within((*r, *r), full)) {
                    Some(r) => Ok(V::Int((r, r))),
                    None => Err(End::All),
                };
            }
        }
        Ok(V::Int(op_range(op, t, *a, *b)))
    }
    fn builtin(&mut self, b: B, args: &[Expr], e: &Expr) -> Res<V> {
        match b {
            B::Exit | B::Contract | B::Unhandled | B::Conc => return Err(End::All),
            _ => {}
        }
        // calls a function for the items, so anything may change
        if args.iter().any(|a| is_fn(&a.ty) || matches!(a.k, EK::Fun(..) | EK::Func(_) | EK::Closure(..))) {
            for a in args {
                self.skip_expr(a)?;
            }
            self.forget();
            return Ok(any(&e.ty));
        }
        let v = self.all(args.iter())?;
        let arr = args.first().is_some_and(|a| matches!(a.ty, Ty::Arr(_)));
        Ok(match (b, &v[..]) {
            (B::Line, [_, x]) => x.clone(),
            (B::Len, [x]) => V::Int(self.len(x)),
            (B::Delete, [x]) if arr => {
                match self.obj(x) {
                    Some(o) => {
                        self.heap[o] = Obj::Arr((0, 0));
                        self.changes += 1;
                    }
                    None => self.forget(),
                }
                V::Unknown
            }
            (B::Push | B::Insert | B::Pop | B::Remove, [x, ..]) if arr => {
                let more = matches!(b, B::Push | B::Insert);
                let n = self.len(x);
                if !more && n.1 == 0 {
                    return Err(End::All);
                }
                match self.obj(x) {
                    Some(o) => {
                        self.heap[o] = Obj::Arr(if more { ((n.0 + 1).min(LEN.1), (n.1 + 1).min(LEN.1)) } else { ((n.0 - 1).max(0), n.1 - 1) });
                        self.changes += 1;
                    }
                    None => self.forget(),
                }
                match &args[0].ty {
                    Ty::Arr(t) if !more => any(t),
                    _ => V::Unknown,
                }
            }
            (B::Array, [V::Int(n), _]) => {
                if n.1 < 0 {
                    return Err(End::All);
                }
                self.make(Obj::Arr((n.0.clamp(0, LEN.1), n.1.min(LEN.1))))
            }
            (B::Copy, [x]) => match self.obj(x).map(|o| self.heap[o].clone()) {
                Some(Obj::Arr(n)) => self.make(Obj::Arr(n)),
                Some(Obj::Struct(mut f)) => {
                    // the copy has copies of what it holds
                    f.iter_mut().for_each(|x| {
                        if matches!(x, V::Obj(_) | V::Tag(..)) {
                            *x = V::Unknown;
                        }
                    });
                    self.make(Obj::Struct(f))
                }
                None => V::Unknown,
            },
            (B::Int | B::Long, [V::Int(r)]) if num(&args[0].ty) => {
                let t = e.ty.rg();
                if r.0 > t.1 || r.1 < t.0 {
                    return Err(End::All);
                }
                V::Int((r.0.max(t.0), r.1.min(t.1)))
            }
            (B::Float, [x]) if e.ty == Ty::Float => match x {
                V::F64(_) => x.clone(),
                x if num(&args[0].ty) => constant(x).filter(|x| x.unsigned_abs() < 1 << 53).map_or(V::Unknown, |x| V::F64(x as f64)),
                _ => V::Unknown,
            },
            (B::Str, [x]) => match (x, &args[0].ty) {
                (V::Str(_), _) => x.clone(),
                (x, Ty::Int | Ty::Long) => constant(x).map_or(V::Unknown, |x| V::Str(x.to_string().into())),
                _ => V::Unknown,
            },
            (B::Min, [V::Int(x), V::Int(y)]) if num(&e.ty) => V::Int((x.0.min(y.0), x.1.min(y.1))),
            (B::Max, [V::Int(x), V::Int(y)]) if num(&e.ty) => V::Int((x.0.max(y.0), x.1.max(y.1))),
            (B::Abs, [V::Int(x)]) if num(&e.ty) && x.0 > e.ty.rg().0 => {
                let (a, b) = (x.0.abs(), x.1.abs());
                V::Int((if x.0 <= 0 && x.1 >= 0 { 0 } else { a.min(b) }, a.max(b)))
            }
            (B::StartsWith, [V::Str(a), V::Str(b)]) if !b.is_empty() => bool_of(a.as_bytes().starts_with(b.as_bytes())),
            (B::EndsWith, [V::Str(a), V::Str(b)]) if !b.is_empty() => bool_of(a.as_bytes().ends_with(b.as_bytes())),
            _ => V::Unknown,
        })
    }

    /// The block of a clause that is false: what FDG1028 would say, as far as the values are known.
    fn report(&mut self, b: &[Stmt], clause: Span) {
        let Some(Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, args, _), .. }), .. }) = b.last() else { return };
        // the innermost call written in the program
        let at = self.calls.iter().rev().chain([&clause]).copied().find(|s| (self.user)(*s));
        let Some(at) = at else { return };
        let mut v = vec![];
        chain(&args[0], &mut v);
        let mut out = String::new();
        for x in v {
            out += &match &x.k {
                EK::Str(t) if out.is_empty() => match t.rfind(" failed") {
                    Some(i) => format!("{} always fails here{}", &t[..i], &t[i + 7..]),
                    None => t.clone(),
                },
                EK::Str(t) => t.clone(),
                _ => self.show(x),
            };
        }
        self.found = Some(Diag::new("FDG0024", at, out));
    }
    fn show(&mut self, x: &Expr) -> String {
        let x = match &x.k {
            EK::Call(_, _, a, Callee::Builtin(B::Str)) => &a[0],
            _ => x,
        };
        self.steps = self.steps.max(200);
        match (self.eval(x), &x.ty) {
            (Ok(V::Int(r)), Ty::Bool) if r.0 == r.1 => (r.0 != 0).to_string(),
            (Ok(V::Int(r)), t) if num(t) => {
                let all = t.rg();
                match (r.0 == r.1, r.0 > all.0, r.1 < all.1) {
                    (true, ..) => r.0.to_string(),
                    (_, true, true) => format!("({} to {})", r.0, r.1),
                    (_, true, _) => format!("(at least {})", r.0),
                    (_, _, true) => format!("(at most {})", r.1),
                    _ => "(any)".into(),
                }
            }
            (Ok(V::F64(v)), _) => format!("{v:?}"),
            (Ok(V::Str(s)), _) => s.to_string(),
            _ => "(any)".into(),
        }
    }
}

/// The result of a comparison, if it is the same for all values.
fn compare(op: Op, a: &V, b: &V) -> Option<bool> {
    use std::cmp::Ordering::*;
    let pick = |yes: bool, no: bool| if yes { Some(true) } else if no { Some(false) } else { None };
    let order = match (a, b) {
        (V::Int(a), V::Int(b)) => {
            let (same, apart) = (a.0 == a.1 && a == b, a.1 < b.0 || a.0 > b.1);
            return match op {
                Op::Lt => pick(a.1 < b.0, a.0 >= b.1),
                Op::Le => pick(a.1 <= b.0, a.0 > b.1),
                Op::Gt => pick(a.0 > b.1, a.1 <= b.0),
                Op::Ge => pick(a.0 >= b.1, a.1 < b.0),
                Op::Eq => pick(same, apart),
                _ => pick(apart, same),
            };
        }
        (V::F64(a), V::F64(b)) => a.partial_cmp(b),
        (V::Str(a), V::Str(b)) if matches!(op, Op::Eq | Op::Ne) => Some(a.cmp(b)),
        (V::Tag(a, x), V::Tag(b, y)) if matches!(op, Op::Eq | Op::Ne) && x.is_empty() && y.is_empty() => Some(a.cmp(b)),
        _ => return None,
    };
    Some(match op {
        Op::Lt => order == Some(Less),
        Op::Le => matches!(order, Some(Less | Equal)),
        Op::Gt => order == Some(Greater),
        Op::Ge => matches!(order, Some(Greater | Equal)),
        Op::Eq => order == Some(Equal),
        _ => order != Some(Equal),
    })
}
