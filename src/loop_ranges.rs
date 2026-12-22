//! Ranges of the int and long variables of a function, also of those that change (`var`), so that backends leave out
//! overflow checks that can never fail: `i += 1` in `while i < n`, `lo = mid + 1` of a binary search. The checker
//! gives a `var` the whole range of its type, as it looks at each expression once.
//!
//! One walk of a function follows the values that its variables can hold at each place: a `let` or an assignment
//! sets them, the condition of an `if`, a `while` or an `assert` narrows them, and where two ways meet they are
//! joined. At the start of a loop a variable that the loop changes can hold any value that the function ever gives
//! it (`all`): the walk is repeated until `all` stays the same, and a variable that still grows after a few rounds
//! gets the range of its type. The ranges found are those of the last walk, intersected with the checker's.
//!
//! Rules that keep this right:
//! - Only `+ - *` of ints stop the program on overflow; their result is exact (ast::op_range). A long wraps, and
//!   op_range gives its whole range when it may. Code where ints wrap (spec/numbers.md, modes) is left as it is.
//! - A variable that is assigned where this walk does not go (in an inline function, a `parallel` block or the arms of
//!   a `match` that gives a value) keeps the range of its type.
//! - Nothing else changes a local variable: calls cannot, and expressions assign nothing.
use crate::ast::*;
use crate::wrap::Modes;
use std::collections::{HashMap, HashSet};

/// A range per tracked variable (`Walk::slot`), None where nothing is known; None for the whole: code that never runs.
type Env = Option<Vec<Option<Rg>>>;
const NO: u32 = u32::MAX;

pub fn ranges(p: &mut Prog) {
    let modes = Modes::new(&p.modes);
    let mut found = vec![];
    for (i, f) in p.funcs.iter().enumerate() {
        if f.body.is_empty() || f.ext.is_some() || !has_int_var(&f.body) {
            continue;
        }
        let reads = Walk::run(f, &modes);
        if !reads.is_empty() {
            found.push((i, reads));
        }
    }
    for (i, reads) in found {
        let f = &mut p.funcs[i];
        for s in &mut f.body {
            fix_stmt(s, &reads, &modes);
        }
    }
}

/// A `var` of an int or long, and a loop: else the checker's ranges are all there is to know.
fn has_int_var(b: &[Stmt]) -> bool {
    let (mut var, mut lp) = (false, false);
    crate::lint::walk(b, &mut |n| match n {
        crate::lint::Node::Stmt(Stmt { k: SK::Let(.., true, _, e, _), .. }) => var |= int(&e.ty),
        crate::lint::Node::Stmt(Stmt { k: SK::While(..) | SK::For(..) | SK::Each(..), .. }) => lp = true,
        _ => {}
    });
    var && lp
}

fn int(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Long)
}
fn meet(a: Rg, b: Rg) -> Option<Rg> {
    let r = (a.0.max(b.0), a.1.min(b.1));
    (r.0 <= r.1).then_some(r)
}
fn join(a: Rg, b: Rg) -> Rg {
    (a.0.min(b.0), a.1.max(b.1))
}
fn join_env(a: Env, b: Env) -> Env {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(mut a), Some(b)) => {
            for (x, y) in a.iter_mut().zip(b) {
                *x = match (*x, y) {
                    (Some(x), Some(y)) => Some(join(x, y)),
                    _ => None,
                };
            }
            Some(a)
        }
    }
}

struct Walk<'a> {
    modes: &'a Modes,
    /// by local id, the place in an Env of the ints and longs made by a `let` that this walk sees all assignments of
    slot: Vec<u32>,
    /// every value given to each tracked variable so far, by its place
    all: Vec<Option<Rg>>,
    /// the range of each read of a tracked variable, by the address of the expression
    reads: HashMap<*const Expr, Rg>,
    /// the assignments the walk saw
    seen: HashSet<*const Stmt>,
    /// the variables that each loop body assigns, by the address of its first statement
    assigned: HashMap<*const Stmt, Vec<usize>>,
    /// what `break` leaves each enclosing loop with
    breaks: Vec<Env>,
}

impl<'a> Walk<'a> {
    fn run(f: &Func, modes: &'a Modes) -> HashMap<*const Expr, Rg> {
        let n = f.locals.len();
        let mut tracked = vec![false; n];
        crate::lint::walk(&f.body, &mut |x| {
            if let crate::lint::Node::Stmt(Stmt { k: SK::Let(.., e, id), .. }) = x {
                if *id < n && int(&f.locals[*id]) && int(&e.ty) {
                    tracked[*id] = true;
                }
            }
        });
        let mut w = Walk { modes, slot: vec![NO; n], all: vec![], reads: HashMap::new(), seen: HashSet::new(), assigned: HashMap::new(), breaks: vec![] };
        // the assignments that the walk does not follow: a walk of code that never runs finds them
        w.block(&f.body, None);
        let seen = std::mem::take(&mut w.seen);
        crate::lint::walk(&f.body, &mut |x| {
            if let crate::lint::Node::Stmt(s) = x {
                match &s.k {
                    SK::Assign(Expr { k: EK::Var(_, id), .. }, ..) | SK::Let(.., id) if !seen.contains(&(s as *const Stmt)) => {
                        if let Some(t) = tracked.get_mut(*id) {
                            *t = false;
                        }
                    }
                    _ => {}
                }
            }
        });
        let ids: Vec<usize> = (0..n).filter(|i| tracked[*i]).collect();
        if ids.is_empty() {
            return HashMap::new();
        }
        for (k, id) in ids.iter().enumerate() {
            w.slot[*id] = k as u32;
        }
        let m = ids.len();
        w.all = vec![None; m];
        let mut round = 0;
        loop {
            let before = w.all.clone();
            w.reads.clear();
            w.block(&f.body, Some(vec![None; m]));
            if w.all == before {
                break;
            }
            round += 1;
            if round >= 6 {
                // still growing: the whole type, then once more for the reads
                for (k, (a, b)) in w.all.iter_mut().zip(&before).enumerate() {
                    if a != b {
                        *a = Some(f.locals[ids[k]].rg());
                    }
                }
            }
            if round > 8 {
                return HashMap::new();
            }
        }
        w.reads
    }

    /// The place of a tracked variable in an Env.
    fn at(&self, id: usize) -> Option<usize> {
        self.slot.get(id).filter(|k| **k != NO).map(|k| *k as usize)
    }
    fn set(&mut self, env: &mut Env, k: usize, r: Rg) {
        if let Some(e) = env {
            e[k] = Some(r);
        }
        self.all[k] = Some(self.all[k].map_or(r, |a| join(a, r)));
    }

    /// The range of an int or long `e` where the variables have the ranges of `env`; the checker's otherwise.
    fn range(&self, e: &Expr, env: &[Option<Rg>]) -> Rg {
        if !int(&e.ty) || e.ty == Ty::Int && self.modes.at(e.sp) == Some(false) {
            return e.rg;
        }
        let r = match &e.k {
            EK::Var(_, id) if self.at(*id).is_some() => env[self.at(*id).unwrap()].unwrap_or(e.rg),
            EK::Bin(op, l, r) if !op.is_cmp() && !matches!(op, Op::And | Op::Or) => op_range(*op, &e.ty, self.range(l, env), self.range(r, env)),
            EK::Neg(x) => op_range(Op::Sub, &e.ty, (0, 0), self.range(x, env)),
            EK::Widen(x) if int(&x.ty) => self.range(x, env),
            EK::Call(_, _, a, Callee::Builtin(b)) => match (b, a.as_slice()) {
                (B::Min, [x, y]) => {
                    let (x, y) = (self.range(x, env), self.range(y, env));
                    (x.0.min(y.0), x.1.min(y.1))
                }
                (B::Max, [x, y]) => {
                    let (x, y) = (self.range(x, env), self.range(y, env));
                    (x.0.max(y.0), x.1.max(y.1))
                }
                (B::Int | B::Long, [x]) if int(&x.ty) => self.range(x, env),
                _ => e.rg,
            },
            _ => e.rg,
        };
        meet(r, e.rg).unwrap_or(e.rg)
    }

    /// Notes the ranges of the reads of tracked variables in `e`; not inside inline functions and matches.
    fn expr(&mut self, e: &Expr, env: &Env) {
        let Some(v) = env else { return };
        let mut todo = vec![e];
        while let Some(e) = todo.pop() {
            match &e.k {
                EK::Var(_, id) if self.at(*id).is_some() => {
                    if let Some(r) = v[self.at(*id).unwrap()] {
                        if let Some(r) = meet(r, e.rg) {
                            self.reads.insert(e as *const Expr, r);
                        }
                    }
                }
                EK::Fun(..) | EK::Match(_) => {}
                EK::Closure(LAMBDA, _) => {}
                _ => crate::fast::parts(e, &mut |x| todo.push(x)),
            }
        }
    }

    /// `env` where `c` is `truth`.
    fn assume(&self, env: Env, c: &Expr, truth: bool) -> Env {
        let mut v = env?;
        match &c.k {
            EK::Not(x) => return self.assume(Some(v), x, !truth),
            EK::Bool(b) if *b != truth => return None,
            EK::Bin(Op::And, a, b) if truth => return self.assume(self.assume(Some(v), a, true), b, true),
            EK::Bin(Op::Or, a, b) if !truth => return self.assume(self.assume(Some(v), a, false), b, false),
            EK::Bin(op, l, r) if op.is_cmp() && int(&l.ty) && int(&r.ty) => {
                let flip = |o: Op| match o {
                    Op::Lt => Op::Gt,
                    Op::Le => Op::Ge,
                    Op::Gt => Op::Lt,
                    Op::Ge => Op::Le,
                    o => o,
                };
                let not = |o: Op| match o {
                    Op::Lt => Op::Ge,
                    Op::Le => Op::Gt,
                    Op::Gt => Op::Le,
                    Op::Ge => Op::Lt,
                    Op::Eq => Op::Ne,
                    _ => Op::Eq,
                };
                for (x, y, op) in [(l, r, *op), (r, l, flip(*op))] {
                    let EK::Var(_, id) = x.k else { continue };
                    let Some(k) = self.at(id) else { continue };
                    let (lo, hi) = self.range(y, &v);
                    let (min, max) = (i64::MIN, i64::MAX);
                    let fact = match if truth { op } else { not(op) } {
                        Op::Lt => (min, hi.saturating_sub(1)),
                        Op::Le => (min, hi),
                        Op::Gt => (lo.saturating_add(1), max),
                        Op::Ge => (lo, max),
                        Op::Eq => (lo, hi),
                        _ => continue,
                    };
                    let now = v[k].unwrap_or(x.rg);
                    match meet(now, fact) {
                        Some(r) => v[k] = Some(r),
                        None => return None,
                    }
                }
            }
            _ => {}
        }
        Some(v)
    }

    /// `env` at the start of a loop whose body is `b`: a variable it changes can hold anything it is ever given.
    fn head(&mut self, env: Env, b: &[Stmt]) -> Env {
        let mut v = env?;
        let Some(first) = b.first() else { return Some(v) };
        let ids = self.assigned.entry(first).or_insert_with(|| {
            let mut ids = vec![];
            crate::lint::walk(b, &mut |x| {
                if let crate::lint::Node::Stmt(Stmt { k: SK::Assign(Expr { k: EK::Var(_, id), .. }, ..), .. }) = x {
                    ids.push(*id);
                }
            });
            ids.sort_unstable();
            ids.dedup();
            ids
        });
        for id in ids.iter() {
            if let Some(k) = self.slot.get(*id).filter(|k| **k != NO) {
                v[*k as usize] = self.all[*k as usize];
            }
        }
        Some(v)
    }

    fn block(&mut self, b: &[Stmt], mut env: Env) -> Env {
        for s in b {
            env = self.stmt(s, env);
        }
        env
    }

    fn stmt(&mut self, s: &Stmt, env: Env) -> Env {
        let mut env = env;
        match &s.k {
            SK::Let(.., e, id) => {
                self.expr(e, &env);
                self.seen.insert(s);
                if let Some(k) = self.at(*id) {
                    let r = match &env {
                        Some(v) => self.range(e, v),
                        None => e.rg,
                    };
                    self.set(&mut env, k, r);
                }
            }
            SK::Assign(l, op, r) => {
                self.expr(r, &env);
                match &l.k {
                    EK::Var(_, id) => {
                        self.seen.insert(s);
                        if op.is_some() {
                            self.expr(l, &env);
                        }
                        if let Some(k) = self.at(*id) {
                            let x = match (&env, op) {
                                (None, _) => l.ty.rg(),
                                (Some(v), None) => self.range(r, v),
                                (Some(_), Some(_)) if l.ty == Ty::Int && self.modes.at(s.sp) == Some(false) => l.ty.rg(),
                                (Some(v), Some(op)) => op_range(*op, &l.ty, v[k].unwrap_or(l.ty.rg()), self.range(r, v)),
                            };
                            self.set(&mut env, k, x);
                        }
                    }
                    _ => self.expr(l, &env),
                }
            }
            SK::Expr(e) | SK::Return(Some(e)) => {
                self.expr(e, &env);
                if matches!(s.k, SK::Return(_)) {
                    return None;
                }
            }
            SK::Return(None) | SK::Continue => return None,
            SK::Break => {
                if let Some(b) = self.breaks.last_mut() {
                    *b = join_env(b.take(), env);
                }
                return None;
            }
            SK::Assert(c) => {
                self.expr(c, &env);
                env = self.assume(env, c, true);
            }
            SK::If(c, a, b) => {
                self.expr(c, &env);
                let x = self.block(a, self.assume(env.clone(), c, true));
                let y = self.block(b, self.assume(env, c, false));
                env = join_env(x, y);
            }
            SK::While(c, body) => {
                let h = self.head(env, body);
                self.expr(c, &h);
                self.breaks.push(None);
                self.block(body, self.assume(h.clone(), c, true));
                let out = self.breaks.pop().flatten();
                env = join_env(self.assume(h, c, false), out);
            }
            SK::For(_, _, a, b, body, _) => {
                self.expr(a, &env);
                self.expr(b, &env);
                env = self.lp(env, body);
            }
            SK::Each(_, _, e, body, _) => {
                self.expr(e, &env);
                env = self.lp(env, body);
            }
            SK::Match(m) => {
                self.expr(&m.on, &env);
                let mut out = env.clone();
                for a in &m.arms {
                    let x = self.block(&a.body, env.clone());
                    if let Some(v) = &a.value {
                        self.expr(v, &x);
                    }
                    out = join_env(out, x);
                }
                env = out;
            }
            // src/conc.rs: what a `parallel` or `lock` changes is not followed
            SK::Conc(_) => {}
        }
        env
    }

    /// A `for` loop: it may run no round, and leaves by its end or a `break`.
    fn lp(&mut self, env: Env, body: &[Stmt]) -> Env {
        let h = self.head(env, body);
        self.breaks.push(None);
        self.block(body, h.clone());
        let out = self.breaks.pop().flatten();
        join_env(h, out)
    }
}

/// Sets the ranges found, and those of the expressions around them.
fn fix_stmt(s: &mut Stmt, reads: &HashMap<*const Expr, Rg>, m: &Modes) {
    match &mut s.k {
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => fix(e, reads, m),
        SK::Assign(l, _, r) => {
            fix(l, reads, m);
            fix(r, reads, m);
        }
        SK::If(c, a, b) => {
            fix(c, reads, m);
            a.iter_mut().chain(b.iter_mut()).for_each(|s| fix_stmt(s, reads, m));
        }
        SK::While(c, b) => {
            fix(c, reads, m);
            b.iter_mut().for_each(|s| fix_stmt(s, reads, m));
        }
        SK::For(_, _, a, b, body, _) => {
            fix(a, reads, m);
            fix(b, reads, m);
            body.iter_mut().for_each(|s| fix_stmt(s, reads, m));
        }
        SK::Each(_, _, e, body, _) => {
            fix(e, reads, m);
            body.iter_mut().for_each(|s| fix_stmt(s, reads, m));
        }
        SK::Match(x) => {
            fix(&mut x.on, reads, m);
            for a in &mut x.arms {
                a.body.iter_mut().for_each(|s| fix_stmt(s, reads, m));
                if let Some(v) = &mut a.value {
                    fix(v, reads, m);
                }
            }
        }
        SK::Return(None) | SK::Break | SK::Continue | SK::Conc(_) => {}
    }
}

fn fix(e: &mut Expr, reads: &HashMap<*const Expr, Rg>, m: &Modes) {
    if let Some(r) = reads.get(&(e as *const Expr)) {
        if let Some(r) = meet(*r, e.rg) {
            e.rg = r;
        }
        return;
    }
    match &mut e.k {
        EK::Fun(..) | EK::Match(_) | EK::Closure(LAMBDA, _) => return,
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => fix(x, reads, m),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            fix(l, reads, m);
            fix(r, reads, m);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Closure(_, a) | EK::Fmt(a) => a.iter_mut().for_each(|x| fix(x, reads, m)),
        EK::Struct(_, v) => v.iter_mut().for_each(|i| fix(&mut i.val, reads, m)),
        EK::CallFn(g, a) => {
            fix(g, reads, m);
            a.iter_mut().for_each(|x| fix(x, reads, m));
        }
        EK::Map(v) => v.iter_mut().for_each(|(k, x)| {
            fix(k, reads, m);
            fix(x, reads, m)
        }),
        _ => {}
    }
    // as the checker computes it (check::range), from the parts
    if !int(&e.ty) || e.ty == Ty::Int && m.at(e.sp) == Some(false) {
        return;
    }
    let r = match &e.k {
        EK::Bin(op, l, r) if !op.is_cmp() && !matches!(op, Op::And | Op::Or) => op_range(*op, &e.ty, l.rg, r.rg),
        EK::Neg(x) => op_range(Op::Sub, &e.ty, (0, 0), x.rg),
        EK::Widen(x) if int(&x.ty) => x.rg,
        EK::Call(_, _, a, Callee::Builtin(b)) => match (b, a.as_slice()) {
            (B::Min, [x, y]) => (x.rg.0.min(y.rg.0), x.rg.1.min(y.rg.1)),
            (B::Max, [x, y]) => (x.rg.0.max(y.rg.0), x.rg.1.max(y.rg.1)),
            (B::Int | B::Long, [x]) if int(&x.ty) => x.rg,
            _ => return,
        },
        _ => return,
    };
    if let Some(r) = meet(r, e.rg) {
        e.rg = r;
    }
}
