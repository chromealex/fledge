//! Which loops free the memory of each round although they store values in older data ("keep loops"), and how
//! (spec/memory.md). Today a loop frees its rounds only when nothing a round made can be reached afterwards (see
//! `Facts::cleans`). A keep loop runs each round in a side arena of its own; every store into data that is older
//! than the round puts the stored value into the arena of that data:
//! - a str is copied there when it is younger (texts never change, so a copy cannot be told apart),
//! - a struct, array or enum literal is made there, and its parts are kept the same way,
//! - a value read from older data is already old enough,
//! - a push, a map store or a growing text gets its new memory from that arena.
//! Anything else (a young array in a variable, a call that keeps what it gets) leaves the loop as it was.
//! The backends ask `Keep` at three places: the loop (enter, reset per round, exit), each store, each push.
use crate::ast::*;
use crate::names::Quickly;
use crate::fast::{match_of, Ids, blocks, chain, declared, declares, exprs, own_vars, parts, plain, scalar, var, Facts, Vals};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Expose a leading text update to the usual loop analysis. The helper
/// selects one reference from a local collection and updates its field.
/// Its remaining work stays a call. Both actual arguments and the repeated
/// selection must be simple reads, and the update must have no other effect.
pub fn text_updates(p: &mut Prog) {
    fn value(x: &Expr, item: usize) -> bool {
        match &x.k {
            EK::Int(_) | EK::Str(_) | EK::Var(_, 1) => true,
            EK::Field(o, ..) => var(o) == Some(item) && matches!(x.ty, Ty::Str | Ty::Int),
            EK::Bin(_, a, b) => value(a, item) && value(b, item),
            EK::Call(_, _, a, Callee::Builtin(B::Len | B::Slice | B::Str)) => a.iter().all(|v| value(v, item)),
            _ => false,
        }
    }
    fn update(p: &Prog, f: &Func) -> Option<(usize, Expr, Stmt)> {
        if f.nparams != 2 || f.locals.get(1) != Some(&Ty::Int) || p.is_value(&f.locals[0]) { return None; }
        let [first, store, ..] = &f.body[..] else { return None };
        let SK::Let(_, _, _, false, _, selected, item) = &first.k else { return None };
        let EK::Index(a, index) = &selected.k else { return None };
        let direct = var(index) == Some(1) || matches!(&index.k, EK::Bin(Op::Rem, i, k)
            if var(i) == Some(1) && matches!(k.k, EK::Int(n) if n > 0));
        if !direct || !matches!(&a.k, EK::Field(o, ..) if var(o) == Some(0)) || !matches!(a.ty, Ty::Arr(_))
            || p.is_value(&selected.ty) { return None; }
        let SK::Assign(l, None, r) = &store.k else { return None };
        if l.ty != Ty::Str || !matches!(&l.k, EK::Field(o, ..) if var(o) == Some(*item)) || !value(r, *item) { return None; }
        Some((*item, selected.clone(), store.clone()))
    }
    let updates: HashMap<_, _> = p.funcs.iter().enumerate().filter_map(|(id, f)| update(p, f).map(|u| (id, u))).collect();
    if updates.is_empty() { return; }
    let mut copies = HashMap::new();
    for caller in 0..p.funcs.len() {
        let local = own_vars(&p.funcs[caller].body);
        if local.is_empty() { continue; }
        let mut body = std::mem::take(&mut p.funcs[caller].body);
        for s in &mut body {
            let SK::For(.., b, i) = &mut s.k else { continue };
            let [acc] = &mut b[..] else { continue };
            let SK::Assign(total, _, e) = &mut acc.k else { continue };
            if var(total).is_none() || !matches!(total.ty, Ty::Int | Ty::Long) { continue; }
            let e = if let EK::Widen(x) = &mut e.k { x } else { e };
            let EK::Call(name, _, args, Callee::User(id)) = &mut e.k else { continue };
            let Some((item, selected, store)) = updates.get(id) else { continue };
            if *id == caller || args.len() != 2 || !var(&args[0]).is_some_and(|v| local.contains(&v)) || var(&args[1]) != Some(*i) { continue; }
            let mut selected = selected.clone();
            crate::lift::expr(&mut selected, &mut |x| {
                if let Some(v) = var(x) { *x = args[v].clone(); }
            }, &mut |_| {});
            let mut store = store.clone();
            crate::lift::each_expr(std::slice::from_mut(&mut store), &mut |x| {
                if let Some(v) = var(x) { *x = if v == *item { selected.clone() } else { args[v].clone() }; }
            });
            let rest = *copies.entry(*id).or_insert_with(|| {
                let mut f = p.funcs[*id].clone();
                f.body.remove(1);
                let at = p.funcs.len();
                f.name = format!("{} after_update'{at}", f.name);
                p.homes.push(p.homes[*id].clone());
                p.funcs.push(f);
                at
            });
            *name = p.funcs[rest].name.clone();
            *id = rest;
            b.insert(0, store);
            p.funcs[caller].has |= has::STORE | has::INDEX;
        }
        p.funcs[caller].body = body;
    }
}

/// A call of a function whose whole body stores one of its parameters into another one becomes that store, so that the
/// loop planner sees it: `w.item = v`, `w.items[i] = v`, `m[k] = v`, also deeper (`w.map.tiles[y*w.wide+x] = v`). A check
/// inserted by contracts or any other statement in the function keeps the call. The usual alias and escape checks for a
/// store still decide whether the old value can go. Each argument that is no variable or literal gets a `let` before the
/// store, so the arguments run once, in their order, and before the place is found, as in the call. A last argument that
/// is the value needs none where it cannot change the place, which is then the parameter itself: `w.item = v`, `m[k] = v`.
pub fn direct_setters(p: &mut Prog) {
    // the place, the parameter that goes there, and whether it can stay in the store
    let setters: HashMap<usize, (Expr, usize, bool)> = p.funcs.iter().enumerate().filter_map(|(id, f)| {
        if f.nparams < 2 || f.ret_ty != Ty::Void { return None; }
        let [Stmt { k: SK::Assign(l, None, r), .. }] = f.body.as_slice() else { return None };
        let param = |e: &Expr| var(e).filter(|v| *v < f.nparams);
        // an index made of numbers that are parameters, literals or fields of parameters
        fn number(e: &Expr, params: usize) -> bool {
            matches!(e.ty, Ty::Int | Ty::Long) && match &e.k {
                EK::Int(_) => true,
                EK::Var(_, v) => *v < params,
                EK::Field(x, ..) => var(x).is_some_and(|v| v < params),
                EK::Widen(x) => number(x, params),
                EK::Bin(Op::Add | Op::Sub | Op::Mul, a, b) => number(a, params) && number(b, params),
                _ => false,
            }
        }
        let mut of = match &l.k {
            EK::Field(x, ..) => &**x,
            EK::Index(x, i) if matches!(x.ty, Ty::Arr(_)) && number(i, f.nparams) => &**x,
            EK::Index(x, k) if matches!(x.ty, Ty::Map(..)) && param(k).is_some_and(|k| k > 0) => &**x,
            _ => return None,
        };
        let first = var(of).is_some();
        while let EK::Field(x, ..) = &of.k {
            if p.is_value(&of.ty) { return None; }
            of = x;
        }
        let v = param(r)?;
        if param(of) != Some(0) || v == 0 || p.is_value(&of.ty) || p.is_value(&l.ty) || l.ty != r.ty ||
            !matches!(l.ty, Ty::Str | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) {
            return None;
        }
        let stays = first && v == f.nparams - 1 && match &l.k {
            EK::Index(x, k) => matches!(x.ty, Ty::Map(..)) && var(k) != Some(v),
            _ => true,
        };
        Some((id, (l.clone(), v, stays)))
    }).collect();
    if setters.is_empty() { return; }
    fn block(b: &mut Vec<Stmt>, setters: &HashMap<usize, (Expr, usize, bool)>, tys: &[Vec<Ty>], locals: &mut Vec<Ty>, has: &mut u8) {
        let mut at = 0;
        while at < b.len() {
            let s = &mut b[at];
            at += 1;
            match &mut s.k {
                SK::For(.., body, _) | SK::Each(.., body, _) | SK::While(_, body) => block(body, setters, tys, locals, has),
                SK::If(_, a, b) => {
                    block(a, setters, tys, locals, has);
                    block(b, setters, tys, locals, has);
                }
                SK::Match(m) => for arm in &mut m.arms { block(&mut arm.body, setters, tys, locals, has); },
                SK::Expr(Expr { k: EK::Call(_, _, a, Callee::User(id)), .. }) => {
                    let Some((l, v, stays)) = setters.get(id) else { continue };
                    if a.iter().zip(&tys[*id]).any(|(a, t)| a.ty != *t) { continue; }
                    let (sp, mut l, mut lets) = (s.sp, l.clone(), vec![]);
                    for (i, x) in a.iter_mut().enumerate() {
                        if !(*stays && i == *v) && !matches!(x.k, EK::Var(..) | EK::Int(_) | EK::Str(_)) {
                            let (v, name) = (locals.len(), format!("arg{}", locals.len()));
                            locals.push(x.ty.clone());
                            let new = Expr { k: EK::Var(name.clone(), v), sp: x.sp, ty: x.ty.clone(), paren: false, height: 0, rg: x.rg };
                            lets.push(Stmt { k: SK::Let(name, sp, sp, false, None, std::mem::replace(x, new), v), sp });
                        }
                    }
                    // the place keeps its spans: an error in it is reported at the line of the function
                    crate::lift::expr(&mut l, &mut |x| if let Some(v) = var(x) { *x = Expr { sp: x.sp, ..a[v].clone() } }, &mut |_| {});
                    s.k = SK::Assign(l, None, a.swap_remove(*v));
                    *has |= has::STORE | has::INDEX;
                    let n = lets.len();
                    b.splice(at - 1..at - 1, lets);
                    at += n;
                }
                _ => {}
            }
        }
    }
    let tys: Vec<Vec<Ty>> = p.funcs.iter().map(|f| f.locals[..f.nparams].to_vec()).collect();
    for f in &mut p.funcs { block(&mut f.body, &setters, &tys, &mut f.locals, &mut f.has); }
}

/// `map(q, f)`, `filter`, `sum`, ... of a stream is a block that gives its value (`fold` in check/stream.rs). Where it is
/// the first thing that a statement computes, the block goes in front of the statement, so that the loop planner sees the
/// loop that a program would write: `w.items = map(q, f)` becomes `let a = []`, `for x in q { push(a, f(x)) }`,
/// `w.items = a`, and `let a = map(q, f)` fills `a` itself. A place is found before its value, so what it is made of
/// gets a `let` before the block.
pub fn stream_values(p: &mut Prog) {
    fn fold(e: &Expr) -> bool {
        matches!(&e.k, EK::Match(m) if matches!(m.on.k, EK::Int(0))
            && matches!(&m.arms[..], [Arm { rest: true, pats, body, value: Some(v), .. }]
                if pats.is_empty() && matches!(body.first(), Some(Stmt { k: SK::Let(.., a), .. }) if var(v) == Some(*a))))
    }
    // the block in e before which e only reads variables; a function in a block cannot set those
    fn first(e: &mut Expr) -> Option<&mut Expr> {
        if fold(e) { return Some(e); }
        let parts: Vec<&mut Expr> = match &mut e.k {
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Bin(Op::And | Op::Or, x, _) => vec![x],
            EK::Bin(_, a, b) | EK::Index(a, b) => vec![a, b],
            EK::Call(_, _, a, Callee::User(_) | Callee::Builtin(_)) | EK::Array(a) | EK::Variant(_, _, a) => a.iter_mut().collect(),
            EK::Struct(_, v) => v.iter_mut().map(|i| &mut i.val).collect(),
            EK::Match(m) => vec![&mut m.on],
            _ => return None,
        };
        parts.into_iter().find(|x| !simple(x)).and_then(first)
    }
    fn simple(e: &Expr) -> bool { matches!(e.k, EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_)) }
    // the statements of the block, which leaves its variable in e
    fn open(e: &mut Expr) -> Vec<Stmt> {
        let EK::Match(m) = std::mem::replace(&mut e.k, EK::Known) else { unreachable!() };
        let arm = m.arms.into_iter().next().unwrap();
        *e = arm.value.unwrap();
        arm.body
    }
    fn name(e: &mut Expr, sp: crate::diag::Span, locals: &mut Vec<Ty>, to: &mut Vec<Stmt>) {
        if simple(e) { return; }
        let (v, n) = (locals.len(), format!("at{}", locals.len()));
        locals.push(e.ty.clone());
        let new = Expr { k: EK::Var(n.clone(), v), sp: e.sp, ty: e.ty.clone(), paren: false, height: 0, rg: e.rg };
        to.push(Stmt { k: SK::Let(n, sp, sp, false, None, std::mem::replace(e, new), v), sp });
    }
    fn block(b: &mut Vec<Stmt>, values: &[bool], locals: &mut Vec<Ty>) {
        let mut at = 0;
        while at < b.len() {
            let sp = b[at].sp;
            let before = match &mut b[at].k {
                SK::Let(n, _, _, _, _, e, x) if fold(e) && e.ty == locals[*x] => {
                    let (n, x) = (n.clone(), *x);
                    let mut lines = open(e);
                    let a = var(e).unwrap();
                    crate::lift::each_expr(&mut lines, &mut |e| if var(e) == Some(a) { e.k = EK::Var(n.clone(), x); });
                    if let SK::Let(m, .., id) = &mut lines[0].k { (*m, *id) = (n, x); }
                    b.splice(at..=at, lines);
                    continue;
                }
                SK::Let(.., e, _) | SK::Expr(e) | SK::Return(Some(e)) => first(e).map(open),
                SK::Assign(l, op, r) => match first(r) {
                    Some(f) => {
                        let mut to = vec![];
                        let fits = match &mut l.k {
                            EK::Var(..) => true,
                            EK::Field(x, ..) if op.is_none() && !value(&x.ty, values) => { name(x, sp, locals, &mut to); true }
                            EK::Index(x, i) if op.is_none() && !value(&x.ty, values) => {
                                name(x, sp, locals, &mut to);
                                name(i, sp, locals, &mut to);
                                true
                            }
                            _ => false,
                        };
                        fits.then(|| { to.extend(open(f)); to })
                    }
                    None => None,
                },
                SK::For(.., body, _) | SK::Each(.., body, _) | SK::While(_, body) => { block(body, values, locals); None }
                SK::If(_, x, y) => { block(x, values, locals); block(y, values, locals); None }
                SK::Match(m) => { for arm in &mut m.arms { block(&mut arm.body, values, locals); } None }
                _ => None,
            };
            match before {
                Some(lines) => { b.splice(at..at, lines); } // these are looked at next, then the statement again
                None => at += 1,
            }
        }
    }
    // structs that are copied: a `let` of one is no place
    fn value(t: &Ty, values: &[bool]) -> bool { !matches!(t, Ty::Arr(_) | Ty::Map(..)) && !matches!(t, Ty::Struct(s) if !values[*s]) }
    let values: Vec<bool> = (0..p.structs.len()).map(|s| p.is_value(&Ty::Struct(s))).collect();
    for f in &mut p.funcs { block(&mut f.body, &values, &mut f.locals); }
}

/// Added to the address of an expression in `Keep::asked`, where it is asked for as a value that moves (`Keep::made`) or
/// as one that is taken out (`Keep::outs`): the same call may also be one of `Keep::calls`. A statement may stand at the
/// address of its first expression
const MADE: usize = 1;
const OUT: usize = 2;
const STORE: usize = 3;

/// Where a kept value goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    /// the arena below the side arena of keep loop number `0`
    Loop(usize),
    /// the arena that the caller gave through `tn_ks` (a function of `Facts::pkeep`); none: the current one
    Outer,
    /// that arena, else the one of `Loop`
    OuterOr(usize),
}
impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.side())
    }
}
impl Target {
    /// The C expression of the `tn_side *` (which may be null: the current arena, see runtime.c)
    pub fn side(self) -> String {
        match self {
            Target::Loop(k) => format!("&sv{k}"),
            Target::Outer => "ks".into(),
            Target::OuterOr(k) => format!("(ks ? ks : &sv{k})"),
        }
    }
}

#[derive(Default)]
pub struct Keep {
    /// keep loops and their numbers
    pub loops: HashMap<*const Stmt, usize>,
    /// assignments into older data
    pub stores: HashMap<*const Stmt, Target>,
    /// pushes and inserts into older arrays (the call expression)
    pub pushes: HashMap<*const Expr, Target>,
    /// calls of functions of `Facts::pkeep` that may store into older data: the arena they get
    pub calls: HashMap<*const Expr, Target>,
    /// the function is one of `Facts::pkeep`: it takes the arena of its caller first (`ks`)
    pub takes: bool,
    /// `return`s inside keep loops after which the loops can leave their side arenas: the value holds
    /// nothing made in a round (a text is copied below them)
    pub exits: HashSet<*const Stmt>,
    /// such `return`s of an array, struct, enum or empty map written there, with numbers and texts in it: made in the arena below the outermost of those loops (their number)
    pub below: HashMap<*const Stmt, usize>,
    /// str variables that such a store sets: they keep one buffer, which a new value overwrites while nothing
    /// else has seen the old one (the `own` flag of growing texts, see `tn_set_in`)
    pub texts: HashSet<usize>,
    /// stores that free the value they replace (spec/memory.md, "Replaced values"): the shape of the place, for
    /// `tn_drop_in` (see `shape`)
    pub drops: HashMap<*const Stmt, Vec<i32>>,
    /// stores of `drops` that put a filtered array back in its place (`Seconds::once`): the shape of an item. Those that
    /// are not in the new array are freed too
    pub rest: HashMap<*const Stmt, Vec<i32>>,
    /// On the false arm of a conditional move, the variable and arena of the discarded item.
    pub discard: HashMap<*const Stmt, (usize, Target, Vec<i32>)>,
    /// keep loops that reuse freed memory: `tn_side_enter_f` instead of `tn_side_enter`, and `tn_side_round` each
    /// round. Every str kept into the arena below such a loop is a copy of its own (`tn_keep_new`), unless it is a
    /// literal, and so is every new str key of a map (`tn_map_put_drop`). A text kept by another loop is copied
    /// when it is younger than that loop (`tn_keep_str`), so it never shares a text this loop may free.
    pub reuse: HashSet<usize>,
    /// those of `reuse` that also store into the arena of the caller (`Target::OuterOr`) and free what they replace there:
    /// `tn_side_enter_ks`
    pub over: HashSet<usize>,
    /// loops inside keep loops of `reuse` whose rounds also begin with `tn_side_round` of those (see `inner`)
    pub inner: HashMap<*const Stmt, Vec<usize>>,
    /// stored values that the round made by a call: `tn_keep_made` moves them to the arena of the store. With the
    /// shape of the value
    pub made: HashMap<*const Expr, Vec<i32>>,
    /// variables whose value is made in older memory (see `born`)
    pub born: HashSet<usize>,
    /// `pop(a)`, `remove(a, i)` and `remove(m, k)` of older data, which free what they take out like a store that
    /// replaces it: the keep loop, and the shape of the value (empty: only the str key of the entry)
    pub outs: HashMap<*const Expr, (Target, Vec<i32>)>,
    /// calls of `calls` whose function may free what it replaces in the arena it gets (`kdrops`): the caller lets it
    /// (`tn_ksd`), as nothing in the loop can still hold such a value
    pub dcalls: HashSet<*const Expr>,
    /// in a function that takes the caller's arena: the types of what its stores there free when the caller lets it
    /// (`tn_drop_ks`); empty when it frees nothing
    pub kdrops: HashSet<String>,
    /// and the types of the structs, arrays and maps that those values are in
    kinto: Vec<Ty>,
    /// the stores, pushes and calls that the backend asked for (`Keep::check`)
    asked: std::cell::RefCell<HashSet<usize, Quickly>>,
}
impl Walk<'_> {
    /// Can the keep loops around a `return` of `value` leave their side arenas (a text is copied below them)?
    fn leaves(&self, value: Option<&Expr>, around: &[*const Stmt], keep: &[*const Stmt], values: &Vals) -> bool {
        match value {
            None => true,
            Some(e) if e.ty == Ty::Str || plain(&e.ty, values) => true,
            // made below the keep loops (Keep::below), as what `?` and `fail` give back
            Some(e) if strict(e, values) => true,
            Some(e) => self.below(e, &|l| keep.contains(l) && around.contains(l), 0),
        }
    }
    /// Is `e` data from below the loops `inside`? A variable from outside of them and every part of it: stores into it go
    /// below. So are the items of such data in a `for`, and a `let` of a part of it.
    fn below(&self, e: &Expr, inside: &dyn Fn(&*const Stmt) -> bool, depth: usize) -> bool {
        match &e.k {
            EK::Field(x, ..) | EK::Index(x, _) => self.below(x, inside, depth),
            EK::Var(_, v) if !self.decl.get(v).is_some_and(|d| d.iter().any(inside)) => true,
            EK::Var(_, v) if depth < 8 && !self.twice.contains(v) => {
                let from = |e: &Expr| self.below(e, inside, depth + 1);
                self.items.get(v).is_some_and(|a| from(a)) || self.names.iter().any(|(x, e)| x == v && from(e))
            }
            _ => false,
        }
    }
}
impl Keep {
    fn ask(&self, at: usize, to: Option<Target>) -> Option<Target> {
        if to.is_some() {
            self.asked.borrow_mut().insert(at);
        }
        to
    }
    /// After the code of a function was made: did the backend ask for the arena of every store, push and call that has
    /// one, and for every value that moves or is taken out? A special way to compile one of them that forgets to would lose data, so this stops the compiler.
    pub fn check(&self, name: &str) {
        let asked = self.asked.borrow();
        if asked.len() == self.stores.len() + self.pushes.len() + self.calls.len() + self.made.len() + self.outs.len() {
            return;
        }
        let all = self.stores.keys().map(|s| *s as usize + STORE).chain(self.pushes.keys().chain(self.calls.keys()).map(|e| *e as usize));
        let all = all.chain(self.made.keys().map(|e| *e as usize + MADE)).chain(self.outs.keys().map(|e| *e as usize + OUT));
        let n = all.filter(|a| !asked.contains(a)).count();
        panic!("{n} stores of `{name}` were compiled without the arena that src/own.rs planned for them");
    }
    /// The shape of a stored value that the round made by a call, which moves to the arena of the store
    pub fn of_made(&self, e: &Expr) -> Option<&[i32]> {
        let d = self.made.get(&(e as *const Expr));
        if d.is_some() {
            self.asked.borrow_mut().insert(e as *const Expr as usize + MADE);
        }
        d.map(|v| v.as_slice())
    }
    /// The keep loop and the shape with which a `pop` or `remove` frees what it takes out
    pub fn of_take(&self, e: &Expr) -> Option<(Target, &[i32])> {
        let d = self.outs.get(&(e as *const Expr));
        if d.is_some() {
            self.asked.borrow_mut().insert(e as *const Expr as usize + OUT);
        }
        d.map(|(t, d)| (*t, d.as_slice()))
    }
    /// The keep loops around loop `s` that free replaced values at the start of its rounds too
    pub fn of_round(&self, s: &Stmt) -> &[usize] {
        self.inner.get(&(s as *const Stmt)).map_or(&[], |v| v.as_slice())
    }
    pub fn of_loop(&self, s: &Stmt) -> Option<usize> {
        self.loops.get(&(s as *const Stmt)).copied()
    }
    pub fn of_store(&self, s: &Stmt) -> Option<Target> {
        let t = self.stores.get(&(s as *const Stmt)).copied();
        self.ask(s as *const Stmt as usize + STORE, t)
    }
    /// The arena for the value of `let v = ..`. Every `let` of a variable of `born` has one: code for another one would give
    /// the variable data of the round, so this stops the compiler.
    pub fn of_let(&self, s: &Stmt, v: usize) -> Option<Target> {
        let t = self.of_store(s);
        assert!(t.is_some() || !self.born.contains(&v), "src/own.rs: a second `let` of v{v}, whose value is made in older memory");
        t
    }
    pub fn of_push(&self, e: &Expr) -> Option<Target> {
        let t = self.pushes.get(&(e as *const Expr)).copied();
        self.ask(e as *const Expr as usize, t)
    }
    pub fn of_call(&self, e: &Expr) -> Option<Target> {
        let t = self.calls.get(&(e as *const Expr)).copied();
        self.ask(e as *const Expr as usize, t)
    }
    /// The shape of what a store replaces, when it frees that
    pub fn of_drop(&self, s: &Stmt) -> Option<&[i32]> {
        self.drops.get(&(s as *const Stmt)).or_else(|| self.discard.get(&(s as *const Stmt)).map(|d| &d.2)).map(|v| v.as_slice())
    }
    /// The shape of the items that such a store leaves out (`Keep::rest`)
    pub fn of_rest(&self, s: &Stmt) -> Option<&[i32]> {
        self.rest.get(&(s as *const Stmt)).map(|v| v.as_slice())
    }
    /// Does keep loop `t` free replaced values? Then texts kept into its arena are copies of their own.
    pub fn frees(&self, t: Target) -> bool {
        match t {
            Target::Loop(n) | Target::OuterOr(n) => self.reuse.contains(&n),
            // what this function keeps in the caller's arena may be freed there: texts are copies of their own
            Target::Outer => !self.kdrops.is_empty(),
        }
    }
    /// The runtime function that keeps a text in the arena `t`. In the arena of the caller it asks whether the loop there
    /// frees what is replaced: another function that the loop calls may free the text that is stored here.
    pub fn text(&self, t: Target) -> &'static str {
        match t {
            Target::Loop(_) if self.frees(t) => "tn_keep_new",
            Target::Loop(_) => "tn_keep_str",
            Target::Outer | Target::OuterOr(_) => "tn_keep_ks",
        }
    }
    /// With `--hot` a function may be replaced by one that frees other types (`kdrops`): no call lets it free
    pub fn hot(mut self, hot: bool) -> Keep {
        if hot {
            self.dcalls.clear();
        }
        self
    }
    /// Does a store into arena `t` free what it replaces only with the leave of the caller (`tn_ksd`), when that gave one?
    pub fn asks_leave(&self, t: Target) -> bool {
        match t {
            Target::Loop(_) => false,
            Target::Outer => true,
            Target::OuterOr(n) => !self.over.contains(&n),
        }
    }
    /// Does the call let its function free what it replaces in the arena it gets?
    pub fn lets_drop(&self, e: &Expr) -> bool {
        self.dcalls.contains(&(e as *const Expr))
    }
}

/// A store that may reach data older than a loop round
struct Site<'a> {
    stmt: *const Stmt,
    /// the block of the store leaves the function (`return`), or with `break` the innermost loop around it: the
    /// store runs once per run of that loop
    once: Option<bool>,
    push: Option<*const Expr>,
    /// a call of a function of `Facts::pkeep`; `value` is the call, `args` the data it may store into
    call: Option<*const Expr>,
    args: Vec<&'a Expr>,
    /// of a call: the arguments with the values that it stores as they are (`Lent`)
    lent: Vec<&'a Expr>,
    /// the loops around it, outermost first
    around: Vec<*const Stmt>,
    /// the variable at the root of the place, and whether the place is the variable itself
    root: Option<usize>,
    whole: bool,
    /// what it stores into (not for calls)
    into: Option<&'a Expr>,
    value: &'a Expr,
    key: Option<&'a Expr>,
    /// a map that stores 128-bit numbers in boxes
    boxed: bool,
    /// `v = text`, without an operator
    text: bool,
    /// the place of an assignment, and its operator
    place: Option<(&'a Expr, Option<Op>)>,
}

impl Site<'_> {
    /// its address in `Look::trust`
    fn at(&self) -> usize {
        match (self.push, self.call) {
            (Some(e), _) | (_, Some(e)) => e as usize,
            _ => self.stmt as usize,
        }
    }
}

struct Walk<'a> {
    p: &'a Prog,
    facts: &'a Facts,
    /// the function, by number
    me: usize,
    /// the address of the body of each loop, its name in links.rs
    body: HashMap<*const Stmt, crate::links::Loop, Quickly>,
    /// the returns, with the loops around them and their values
    returns: Vec<(*const Stmt, Vec<*const Stmt>, Option<&'a Expr>)>,
    /// loops around the declaration of each variable, outermost first
    decl: HashMap<usize, Vec<*const Stmt>, Quickly>,
    sites: Vec<Site<'a>>,
    /// every `let` with its value and the loops around it, also a `var` that is never set
    lets: Vec<(&'a Stmt, usize, &'a Expr, Vec<*const Stmt>)>,
    /// the variable of each `for x in a` with a (not one that makes its items, see `lazy_split`), and each `let` that never
    /// changes with its value
    items: HashMap<usize, &'a Expr>,
    names: Vec<(usize, &'a Expr)>,
    /// each variable of a pattern with the value that the `match` looks at
    binds: Vec<(usize, &'a Expr)>,
    /// variables with more than one `let`: each line of `parallel { }` has one in its task and one for a single thread
    twice: HashSet<usize>,
    /// stores of items into the array that they are in (`within`)
    within: HashMap<*const Stmt, String>,
    /// stored variables that end with the store (`ends`): their value moves like one that a call made
    moved: HashSet<*const Expr>,
    /// the values of a variable that is set again: `var best = w.units[0]`, `best = u`
    sets: HashMap<usize, Vec<&'a Expr>>,
    /// the variables whose value a store takes, with nothing after it that uses them, and no other name of the value before
    last: HashMap<*const Expr, usize>,
    /// in a function that `takes` the arena of its caller: the values with older parts (`found_for`), and their types
    given: HashMap<*const Expr, HashSet<String>>,
    fixed: HashSet<usize>,
    /// variables whose value is made where the one store that takes it keeps its data (see `born`)
    born: HashSet<usize>,
    /// those of them made in the arena of the caller (`born_outer`)
    outer: HashSet<usize>,
    /// An item that moves only when a condition holds, by address of the pop.
    conditional: HashMap<*const Expr, (*const Stmt, usize)>,
    /// every `pop` and `remove`, as a site whose value is the call
    takes: Vec<Site<'a>>,
    /// the loops of regions of calls (regions.rs)
    regions: HashSet<*const Stmt>,
    /// variables that an assignment sets; a `var` that is not among them is a `let`
    set: HashSet<usize>,
    /// the answers of `old_at` and `copied` for a variable, a loop and a depth
    known: std::cell::RefCell<HashMap<(usize, *const Stmt, usize), bool>>,
    copies: std::cell::RefCell<HashMap<(usize, *const Stmt, usize), (bool, HashSet<String>)>>,
}

/// The variables that a body sets after their `let` or `var`
fn set_later(b: &[Stmt], out: &mut HashSet<usize>) {
    for s in b {
        if let SK::Assign(l, ..) = &s.k { out.extend(var(l)); }
        blocks(s).into_iter().for_each(|b| set_later(b, out));
    }
}

/// The loops of regions of calls in a body (regions.rs)
fn region_loops(b: &[Stmt]) -> HashSet<*const Stmt> {
    fn go(b: &[Stmt], out: &mut HashSet<*const Stmt>) {
        for s in b {
            if crate::regions::is_region(s) {
                out.insert(s);
            }
            blocks(s).into_iter().for_each(|b| go(b, out));
        }
    }
    let mut out = HashSet::new();
    go(b, &mut out);
    out
}
/// The loops of a body that only keep through stores: (loop, condition, body, those stores and calls)
type Could<'a> = (*const Stmt, Option<&'a Expr>, &'a [Stmt], Vec<usize>);
fn could<'a>(facts: &Facts, b: &'a [Stmt], out: &mut Vec<Could<'a>>) {
    for s in b {
        let of = match &s.k {
            SK::While(c, b) => Some((Some(c), b)),
            SK::For(.., b, _) | SK::Each(.., b, _) => Some((None, b)),
            _ => None,
        };
        if let Some((cond, body)) = of {
            if !facts.cleans(cond, body) {
                if let Some(stores) = facts.cleans_but_stores(cond, body, None) {
                    out.push((s, cond, body, stores));
                }
            }
        }
        blocks(s).into_iter().for_each(|b| could(facts, b, out));
    }
}

pub fn plan(p: &Prog, facts: &Facts, f: &Func, me: usize) -> Keep {
    plan_in(p, facts, f, me, true)
}
/// `callees`: also ask the functions that loops call which values they free (`Keep::dcalls`); not when the plan is made
/// for such a question
fn plan_in(p: &Prog, facts: &Facts, f: &Func, me: usize, callees: bool) -> Keep {
    let takes = facts.pkeep[me] && !facts.idle[me];
    let mut loops = vec![];
    could(facts, &f.body, &mut loops);
    if loops.is_empty() && !takes {
        return Keep::default();
    }
    let mut w = Walk { p, facts, me, body: HashMap::default(), returns: vec![], decl: HashMap::default(), sites: vec![], lets: vec![], items: HashMap::new(), names: vec![], binds: vec![], twice: HashSet::new(), born: HashSet::new(), moved: HashSet::new(), sets: HashMap::new(), last: HashMap::new(), given: HashMap::new(), fixed: fixed(p, f, facts.values()), within: within(p, f), outer: HashSet::new(), conditional: HashMap::new(), takes: vec![], regions: region_loops(&f.body), set: HashSet::new(), known: Default::default(), copies: Default::default() };
    set_later(&f.body, &mut w.set);
    w.block(&f.body, &mut vec![]);
    // variables made by this run of the function: their data is as old as their declaration
    let own = own_vars(&f.body);
    // a store that is in no site would stay in the arena of the round: then the loop frees nothing
    let known: HashSet<usize, Quickly> = w.sites.iter().map(Site::at).collect();
    loops.retain(|(.., stores)| stores.iter().all(|a| known.contains(a)));
    if !takes {
        w.born(f, &own, &loops);
    } else {
        w.born_outer(f, &own);
    }
    w.last = w.sites.iter().filter(|s| s.call.is_none()).filter_map(|s| Some((s.value as *const Expr, var(s.value)?, s.stmt))).filter(|&(_, v, s)| {
        let from = |x: &&(usize, &Expr)| x.0 == v && (finding(&facts.finds, x.1).is_some_and(|x| x.new) || gathered(x.1).is_some());
        !w.twice.contains(&v) && w.names.iter().any(|x| from(&x)) && after(&f.body, v, unsafe { &*s }, false) == Some(true) && only_used(&f.body, v, &[s], &facts.values, false)
    }).map(|(e, v, _)| (e, v)).collect();
    w.moved = w.sites.iter().filter(|s| s.call.is_none() && !w.born.iter().any(|v| stores(s.value, *v)) && ends(p, &facts.values, f, s.value)).map(|s| s.value as *const Expr).collect();
    if takes {
        let older = Older::new(p, f, facts.values(), &facts.finds);
        let sites = w.sites.iter().filter(|s| s.call.is_none() && !w.within.contains_key(&s.stmt) && var(s.value).is_none_or(|v| !w.born.contains(&v)));
        w.given = sites.filter_map(|s| Some((s.value as *const Expr, found_for(p, facts.values(), f, &older, unsafe { &*s.stmt }, s.value)?.older))).collect();
    }
    // candidates: loops that only keep through stores, and make something else that can be freed
    let mut keep: Vec<*const Stmt> = vec![];
    fn split_loops(b: &[Stmt], out: &mut HashSet<*const Stmt>) {
        for s in b {
            if matches!(&s.k, SK::Each(_, _, a, ..) if lazy_split(a)) {
                out.insert(s);
            }
            blocks(s).into_iter().for_each(|b| split_loops(b, out));
        }
    }
    let mut splits = HashSet::new();
    split_loops(&f.body, &mut splits);
    for (s, cond, body, _) in loops {
        // `for w in split(..)` makes a piece in each round outside its body (tn_split_next)
        if splits.contains(&s) || w.waste(s, cond, body) || w.replaces(s) {
            keep.push(s);
        }
    }
    if keep.is_empty() && !takes {
        return Keep::default();
    }
    // a store that cannot be kept for its target takes the keep away from that loop; then targets change.
    // So does a `return` of data that may be in the side arenas: they could not be left, and each call would keep
    // a chunk of its own.
    loop {
        let mut drop = None;
        for (_, around, value) in &w.returns {
            if !w.leaves(*value, around, &keep, &facts.values) {
                drop = keep.iter().position(|l| around.contains(l));
                if drop.is_some() {
                    break;
                }
            }
        }
        for site in &w.sites {
            if drop.is_some() {
                break;
            }
            let Some(to @ (Target::Loop(t) | Target::OuterOr(t))) = w.target(site, &keep, &own, takes) else { continue };
            if site.call.is_some() {
                // what the function stores as it is must be there before the loop, as for a store that stands here
                let old = |e: &Expr| w.old(e, keep[t]) || matches!(e.k, EK::Match(_)) && w.keeps_as_is(e, keep[t]);
                if !site.lent.iter().all(|e| old(e)) {
                    drop = Some(t);
                    break;
                }
                continue;
            }
            // the arena of the caller takes only what is new (see `dyn_ok`)
            let ok = |e: &Expr| if matches!(to, Target::Loop(_)) { w.keepable(e, keep[t]) } else { w.keeps_as_is(e, keep[t]) || w.made(e) || w.given.contains_key(&(e as *const Expr)) };
            if site.boxed || !(w.within.contains_key(&site.stmt) || ok(site.value)) || site.key.is_some_and(|k| !ok(k)) {
                drop = Some(t);
                break;
            }
        }
        match drop {
            Some(t) => {
                keep.remove(t);
            }
            None => break,
        }
    }
    let mut k = Keep { takes, ..Keep::default() };
    for (i, s) in keep.iter().enumerate() {
        k.loops.insert(*s, i);
    }
    for (s, around, value) in &w.returns {
        if w.leaves(*value, around, &keep, &facts.values) {
            k.exits.insert(*s);
            if let (Some(e), Some(l)) = (value, keep.iter().position(|l| around.contains(l))) {
                if strict(e, &facts.values) && !(e.ty == Ty::Str || plain(&e.ty, &facts.values)) {
                    k.below.insert(*s, l);
                }
            }
        }
    }
    for site in &w.sites {
        // a value struct or enum holds no pointers, so its store needs no arena
        if site.key.is_none() && site.place.is_some_and(|(x, _)| plain(&x.ty, &facts.values)) {
            continue;
        }
        if site.call.is_some() && matches!(&site.value.k, EK::Call(_, _, _, Callee::User(g)) if facts.idle[*g]) {
            continue; // it takes no arena
        }
        if let Some(t) = w.target(site, &keep, &own, takes) {
            // a call that stores by itself gives no value to this site; and what goes to the caller's arena is copied
            // or made there (`strict`)
            // in a function that takes the caller's arena, a value that is not made there by its literal was made by a call
            if let (None, Target::Outer | Target::OuterOr(_)) = (site.call, t) {
                let row = site.place.and_then(|(l, op)| refilled(l, op, site.value));
                if let Some(older) = w.given.get(&(site.value as *const Expr)) {
                    k.made.insert(site.value, moved(p, &site.value.ty, older));
                } else if !strict(site.value, &facts.values) && (row.is_some() || w.made(site.value)) {
                    k.made.insert(site.value, moved(p, &site.value.ty, &row.into_iter().collect()));
                }
            }
            if let (None, Target::Loop(n)) = (site.call, t) {
                // an item that goes back into its own array (`within`) stays the same value, however old that array is
                let back = site.push.is_none() && w.within.contains_key(&site.stmt) && shallow_copy(site.value).is_none();
                if !back && !w.keeps_as_is(site.value, keep[n]) {
                    // A shallow copy owns its outer array only. Its rows
                    // already live in the enclosing arena or an older one.
                    // So do the older parts of a literal (`mixed`).
                    let borrowed = match shallow_copy(site.value) {
                        Some((_, row)) => HashSet::from([format!("{row:?}")]),
                        None => w.mixed(site.value, keep[n]).unwrap_or_default(),
                    };
                    k.made.insert(site.value, moved(p, &site.value.ty, &borrowed));
                }
            }
            match (site.push, site.call) {
                (Some(p), _) => k.pushes.insert(p, t),
                (_, Some(c)) => k.calls.insert(c, t),
                _ => k.stores.insert(site.stmt, t),
            };
            if let (true, Some(v), Target::Loop(_)) = (site.text, site.root, t) {
                k.texts.insert(v);
            }
        }
    }
    k.born = w.born.iter().copied().filter(|v| w.sites.iter().any(|s| s.whole && s.root == Some(*v) && k.stores.contains_key(&s.stmt))).collect();
    let from = Origins::new(p, facts, me);
    let shared = frees(p, &w, &from, &mut k, &keep, &own);
    if takes {
        if kdrops(p, &w, &from, &shared, &own, &mut k) {
            passes(p, facts, me, &w, &from, &shared, &mut k);
        }
    }
    if callees {
        dcalls(p, facts, &w, &from, &shared, &mut k);
    }
    inner(p, f, &w, &shared, &mut k);
    k
}

/// Can every store of `f` into data that may be older than the function take its value to any older arena?
/// Then `f` may be one of `Facts::pkeep` (the stores whose root is no data of `f`'s own go to the caller's arena).
/// Gives what it stores there as it is (`Lent`), or None when it may not be one of them.
pub fn dyn_ok(p: &Prog, f: &Func, own: &Ids, values: &Vals, finds: &[Option<Find>], young: &dyn Fn(&Expr) -> bool) -> Option<Lent> {
    let mut sites = vec![];
    collect(&f.body, &mut sites);
    let older = Older::new(p, f, values, finds);
    let mut lent = Lent::default();
    // `let b = [..]` for the one store that takes it: made in the caller's arena (`Walk::born_outer`)
    let within = within(p, f);
    let tops: HashSet<usize> = born_lets(p, values, f).into_iter().map(|(v, ..)| v).collect();
    let good = sites.iter().all(|(s, place, whole, value, key, boxed)| {
        // the data of such a b is the caller's: what goes into it must be fit for the caller's arena
        let born = root(place).is_some_and(|v| tops.contains(&v));
        let mine = !born && (*whole || var(place).is_some_and(|v| own.contains(&v)) || young(place));
        // a value that a call made new (`made`), or a variable that ends here, moves to the caller's arena (tn_keep_made)
        let ok = |e: &Expr| strict(e, values) || within.contains_key(&(*s as *const Stmt)) || ends(p, values, f, e) || new_value(p, values, e, 0) && movable(p, values, &e.ty) || var(e).is_some_and(|v| tops.contains(&v));
        if mine {
            return true;
        }
        if *boxed || !key.is_none_or(|k| strict(k, values)) {
            return false;
        }
        // what a call made around such values moves there without them (`Find::older`)
        let other = within.contains_key(&(*s as *const Stmt)) || var(value).is_some_and(|v| tops.contains(&v));
        if let Some(found) = (!other).then(|| found_for(p, values, f, &older, s, value)).flatten() {
            lent.types.extend(found.older);
            lent.params.extend(found.params);
            return true;
        }
        ok(value) || older.fits(value, values, &mut lent.params) && {
            aliases(value, &tops, &mut lent.types);
            true
        }
    });
    good.then_some(lent)
}
/// The new value with older parts that `value`, stored by `s`, is: from a call, or in a variable that holds an enum, as in
/// `var best: Unit? = none`, `best = x`, `u.target = best`
fn found_for<'a>(p: &Prog, values: &'a Vals, f: &'a Func, older: &'a Older<'a>, s: &'a Stmt, value: &'a Expr) -> Option<Find> {
    let may = match (&value.k, &value.ty) {
        (EK::Call(_, _, _, Callee::User(_)), _) | (EK::Var(..), Ty::Enum(_, 0)) => true,
        // the store copies an array, so nothing may use the variable after it: `w.near = c`, `push(c, u)`
        (EK::Var(_, v), Ty::Arr(_)) => after(&f.body, *v, s, false) == Some(true),
        _ => gathered(value).is_some(),
    };
    given(p, values, f, older, may.then_some((s, value)).into_iter().collect()).filter(|x| x.new)
}
/// What a function of `Facts::pkeep` stores into the data of its parameters as it is (`u.target = t`, `push(g.near, g.units[i])`):
/// it was there before the call. So the caller has to give arguments that are as old as the arena for these stores, and these
/// values may have two places from then on.
#[derive(Clone, Default, PartialEq)]
pub struct Lent {
    /// the parameters that lead to such values
    pub params: BTreeSet<usize>,
    /// the types of the values, as `aliases` names them
    pub types: HashSet<String>,
}
/// Does a function of `Facts::pkeep` only link values that were there before the call, as `disk.next = top` and `u.target =
/// none`? Then it takes no memory of the caller's arena and frees none there, so it needs none (`Facts::idle`).
pub fn idle(p: &Prog, f: &Func, lent: &Lent, values: &Vals, finds: &[Option<Find>]) -> bool {
    // the place itself makes nothing
    fn plain_place(e: &Expr) -> bool {
        match &e.k {
            EK::Var(..) => true,
            EK::Field(x, ..) => plain_place(x),
            EK::Index(x, i) => matches!(x.ty, Ty::Arr(_)) && plain_place(x) && plain_place(i),
            _ => scalar(&e.ty) && !matches!(e.k, EK::Match(_) | EK::Call(..)),
        }
    }
    fn takes_none(e: &Expr) -> bool {
        let mut ok = !matches!(e.k, EK::Match(_) | EK::Call(_, _, _, Callee::Builtin(B::Push | B::Insert | B::Pop | B::Remove)));
        parts(e, &mut |x| ok &= takes_none(x));
        ok
    }
    fn block(p: &Prog, older: &Older, lent: &Lent, b: &[Stmt]) -> bool {
        // `let t = Shot { .. }`, `g.last = t`: a variable may hold a new value, so it is followed to the parameters
        let there = |e: &Expr| matches!(&e.k, EK::Variant(_, _, v) if v.is_empty()) || older.lent(e, &mut BTreeSet::new());
        b.iter().all(|s| {
            (match &s.k {
                SK::Assign(l, ..) if var(l).is_some() => true,
                SK::Assign(l, op, r) => {
                    !matches!(&l.k, EK::Index(m, _) if matches!(m.ty, Ty::Map(..)))
                        && (scalar(&l.ty) && !l.ty.counted() || op.is_none() && l.ty != Ty::Str && l.ty != Ty::Obj && !p.is_value(&l.ty) && plain_place(l) && there(r) && lent.types.contains(&format!("{:?}", l.ty)))
                }
                SK::Conc(_) => false,
                _ => true,
            }) && exprs(s).into_iter().all(|(e, _)| takes_none(e))
                && blocks(s).into_iter().all(|b| block(p, older, lent, b))
        })
    }
    block(p, &Older::new(p, f, values, finds), lent, &f.body)
}
/// The variables that a question about older data has met, and true if it asked only for what is in them: an option that was made
/// just now may have older data in it, and is not older itself.
type Seen = HashSet<(usize, bool)>;
/// The variables of a function that name data of its parameters
struct Older<'a> {
    nparams: usize,
    /// the values that each variable gets by `let`, `=`, `for x in` (true) and a pattern
    of: HashMap<usize, Vec<(&'a Expr, bool)>>,
    /// those that a pattern names: a part of the value
    binds: HashSet<usize>,
    fixed: HashSet<usize>,
    /// what the functions of the program give back (`Find`)
    finds: &'a [Option<Find>],
}
impl<'a> Older<'a> {
    fn new(p: &Prog, f: &'a Func, values: &Vals, finds: &'a [Option<Find>]) -> Self {
        fn arms<'a>(m: &'a Match, of: &mut HashMap<usize, Vec<(&'a Expr, bool)>>) {
            m.arms.iter().flat_map(|a| &a.binds).for_each(|b| of.entry(b.1).or_default().push((&m.on, false)));
        }
        fn expr<'a>(e: &'a Expr, of: &mut HashMap<usize, Vec<(&'a Expr, bool)>>) {
            if let EK::Match(m) = &e.k {
                arms(m, of);
                m.arms.iter().for_each(|a| block(&a.body, of));
            }
            parts(e, &mut |x| expr(x, of));
        }
        fn block<'a>(b: &'a [Stmt], of: &mut HashMap<usize, Vec<(&'a Expr, bool)>>) {
            for s in b {
                exprs(s).into_iter().for_each(|(e, _)| expr(e, of));
                match &s.k {
                    SK::Let(.., e, id) => of.entry(*id).or_default().push((e, false)),
                    SK::Each(_, _, e, _, id) => of.entry(*id).or_default().push((e, true)),
                    SK::Assign(Expr { k: EK::Var(_, id), .. }, _, e) => of.entry(*id).or_default().push((e, false)),
                    _ => {}
                }
                match_of(s).into_iter().for_each(|m| arms(m, of));
                blocks(s).into_iter().for_each(|b| block(b, of));
            }
        }
        let mut of = HashMap::new();
        block(&f.body, &mut of);
        fn names(e: &Expr, out: &mut HashSet<usize>) {
            if let EK::Match(m) = &e.k {
                out.extend(m.arms.iter().flat_map(|a| &a.binds).map(|b| b.1));
                m.arms.iter().for_each(|a| named(&a.body, out));
            }
            parts(e, &mut |x| names(x, out));
        }
        fn named(b: &[Stmt], out: &mut HashSet<usize>) {
            for s in b {
                exprs(s).into_iter().for_each(|(e, _)| names(e, out));
                out.extend(match_of(s).into_iter().flat_map(|m| m.arms.iter().flat_map(|a| &a.binds)).map(|b| b.1));
                blocks(s).into_iter().for_each(|b| named(b, out));
            }
        }
        let mut binds = HashSet::new();
        named(&f.body, &mut binds);
        Older { nparams: f.nparams, of, binds, fixed: fixed(p, f, values), finds }
    }
    /// Do the arguments of the call `e`, from which the function takes what it gives (`Find::params`), lead to older data?
    fn leads(&self, e: &Expr, found: &Find, seen: &mut Seen, params: &mut BTreeSet<usize>) -> bool {
        let EK::Call(_, _, a, _) = &e.k else { return false };
        found.params.iter().all(|k| self.from(&a[*k], seen, params))
    }
    /// The same as `from` for what a pattern or a `for x in` takes out of `e`
    fn inside(&self, e: &Expr, seen: &mut Seen, params: &mut BTreeSet<usize>) -> bool {
        match (finding(self.finds, e), gathered(e)) {
            (Some(found), _) if found.new => found.flat && self.leads(e, found, seen, params),
            (_, Some((source, each, _))) if each && (var(source).is_some_and(|v| self.fixed.contains(&v)) || gathered(source).is_some()) => self.inside(source, seen, params),
            (_, Some((source, ..))) => self.from(source, seen, params),
            _ => match &e.k {
                EK::Var(_, v) if self.fixed.contains(v) && !seen.contains(&(*v, false)) => {
                    !seen.insert((*v, true)) || self.of.get(v).is_some_and(|of| of.iter().all(|(e, _)| self.inside(e, seen, params)))
                }
                // an enum never changes, so its parts are those that it was made with
                EK::Var(_, v) if matches!(e.ty, Ty::Enum(..)) && *v >= self.nparams && !self.binds.contains(v) && !seen.contains(&(*v, false)) => {
                    !seen.insert((*v, true)) || self.of.get(v).is_some_and(|of| of.iter().all(|(e, each)| if *each { self.from(e, seen, params) } else { self.inside(e, seen, params) }))
                }
                EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| x.ty == Ty::Str || self.from(x, seen, params)),
                _ => self.from(e, seen, params),
            },
        }
    }
    /// Is `e` a value that is in the data of parameters, whatever way the function runs? Adds these to `params`.
    /// `n = n.next` says nothing new about n: see `Seen`.
    fn from(&self, e: &Expr, seen: &mut Seen, params: &mut BTreeSet<usize>) -> bool {
        match &e.k {
            EK::Var(_, v) => {
                if !seen.insert((*v, false)) {
                    return true;
                }
                if *v < self.nparams {
                    params.insert(*v);
                } else if !self.of.contains_key(v) {
                    return false; // a parameter of an inline function
                }
                self.of.get(v).into_iter().flatten().all(|(e, each)| match shallow_copy(e) {
                    Some((source, _)) if *each => self.from(source, seen, params),
                    _ if *each || self.binds.contains(v) => self.inside(e, seen, params),
                    _ => self.from(e, seen, params),
                })
            }
            EK::Field(x, ..) | EK::Index(x, _) if matches!(&x.k, EK::Call(..)) || var(x).is_some_and(|v| self.fixed.contains(&v)) => self.inside(x, seen, params),
            EK::Field(x, ..) | EK::Index(x, _) => self.from(x, seen, params),
            EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) => self.from(&a[0], seen, params),
            EK::Match(m) => m.arms.iter().all(|a| a.body.is_empty() && a.value.as_ref().is_none_or(|x| self.from(x, seen, params))),
            EK::Call(..) => finding(self.finds, e).is_some_and(|x| !x.new && self.leads(e, x, seen, params)),
            // `none` takes no memory
            EK::Variant(_, _, v) => v.is_empty(),
            _ => false,
        }
    }
    /// May a store put `e` into any arena that is as old as the data of `params`: made there, with parts of that data?
    fn fits(&self, e: &Expr, values: &Vals, params: &mut BTreeSet<usize>) -> bool {
        strict(e, values)
            || match &e.k {
                EK::Struct(_, v) => v.iter().all(|i| self.fits(&i.val, values, params)),
                EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| self.fits(x, values, params)),
                EK::Closure(_, v) => captures(v, values, &mut |x| self.fits(x, values, params)),
                _ => self.lent(e, params),
            }
    }
    fn lent(&self, e: &Expr, params: &mut BTreeSet<usize>) -> bool {
        matches!(e.ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && self.from(e, &mut HashSet::new(), params)
    }
}
/// A function that gives back what is in the data of its parameters already: `fn nearest(w: World, u: Unit) -> Unit`. Only the
/// caller knows how old that is. The value may stand in a new one: `Unit?`, `Hit { unit: u, at: p }`, an array of units.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Find {
    /// the parameters that lead to these values
    params: BTreeSet<usize>,
    /// the call makes a value around them, or may give an enum that was there, of which the caller takes a copy
    new: bool,
    /// it has nothing else in it that can change, so what a pattern takes out of it was there before
    flat: bool,
    /// the types of the values that were there, when `new`
    older: HashSet<String>,
    /// the types of the new values: all of these move, so none of them may be in `older`
    own: HashSet<String>,
}
/// What the function that `e` calls gives back
fn finding<'a>(finds: &'a [Option<Find>], e: &Expr) -> Option<&'a Find> {
    match &e.k {
        EK::Call(_, _, _, Callee::User(g)) => finds.get(*g)?.as_ref(),
        _ => None,
    }
}
/// `Find` of each function of the program. Functions that call each other in a circle for what they give have none.
pub fn finds(p: &Prog, values: &Vals, calls: &[Vec<usize>]) -> Vec<Option<Find>> {
    let heap = |t: &Ty| matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && !p.is_value(t);
    let may: Vec<bool> = p.funcs.iter().map(|f| f.ext.is_none() && !f.is_test && heap(&f.ret_ty)).collect();
    let mut callers = vec![vec![]; p.funcs.len()];
    calls.iter().enumerate().filter(|(i, _)| may[*i]).for_each(|(i, c)| c.iter().filter(|g| may[**g]).for_each(|g| callers[*g].push(i)));
    let mut finds = vec![None; p.funcs.len()];
    let mut todo: Vec<usize> = (0..p.funcs.len()).rev().filter(|i| may[*i]).collect();
    // a function may only then have an answer when one that it calls has
    while let Some(i) = todo.pop() {
        if finds[i].is_none() {
            finds[i] = find(p, values, &p.funcs[i], &finds);
            // `for c in n.kids { if let x = search(c, id) { return x } }`: what it gives there is right when the rest is
            for new in [false, true] {
                if finds[i].is_none() && calls[i].contains(&i) {
                    let params = (0..p.funcs[i].nparams).filter(|k| heap(&p.funcs[i].locals[*k])).collect();
                    finds[i] = Some(Find { params, new, flat: true, older: HashSet::new(), own: HashSet::from([format!("{:?}", p.funcs[i].ret_ty)]) });
                    finds[i] = find(p, values, &p.funcs[i], &finds).filter(|x| x.new == new && x.flat);
                }
            }
            if finds[i].is_some() {
                todo.extend(callers[i].iter().filter(|g| finds[**g].is_none()));
            }
        }
    }
    finds
}
fn find(p: &Prog, values: &Vals, f: &Func, finds: &[Option<Find>]) -> Option<Find> {
    fn hidden<'a>(e: &'a Expr, out: &mut Vec<(&'a Stmt, &'a Expr)>) {
        if let EK::Match(m) = &e.k {
            m.arms.iter().for_each(|a| all(&a.body, out));
        }
        parts(e, &mut |x| hidden(x, out));
    }
    fn all<'a>(b: &'a [Stmt], out: &mut Vec<(&'a Stmt, &'a Expr)>) {
        for s in b {
            if let SK::Return(Some(e)) = &s.k {
                out.push((s, e));
            }
            exprs(s).into_iter().for_each(|(e, _)| hidden(e, out));
            blocks(s).into_iter().for_each(|b| all(b, out));
        }
    }
    let mut returns = vec![];
    all(&f.body, &mut returns);
    given(p, values, f, &Older::new(p, f, values, finds), returns)
}
/// What the statements of `f` give that return (or store) these values
fn given<'a>(p: &Prog, values: &'a Vals, f: &'a Func, older: &'a Older<'a>, at: Vec<(&'a Stmt, &'a Expr)>) -> Option<Find> {
    let ty = &at.first()?.1.ty;
    let mut g = Giving { values, f, older, at: at.clone(), there: false, deep: false, found: Find::default(), seen: HashSet::new() };
    if !at.iter().all(|(_, e)| g.gives(e)) || g.found.params.is_empty() {
        return None;
    }
    g.found.flat = !g.deep;
    if g.found.new && g.there {
        // nothing tells the caller which of the two it got. It takes a copy of an enum that was there, which nobody can tell
        // from it. Both have the same parts then
        if !matches!(ty, Ty::Enum(_, 0)) || !g.found.flat {
            return None;
        }
        g.found.older.extend(inner_types(p, values, ty));
    }
    (!g.found.new || g.found.own.is_disjoint(&g.found.older) && movable(p, values, ty)).then_some(g.found)
}
/// The types of what an enum holds, but texts and plain values
fn inner_types<'a>(p: &'a Prog, values: &'a Vals, t: &Ty) -> impl Iterator<Item = String> + 'a {
    let e = if let Ty::Enum(e, _) = t { &p.enums[*e].variants[..] } else { &[] };
    e.iter().flat_map(|v| &v.tys).filter(|t| **t != Ty::Str && !scalar(t) && !plain(t, values)).map(|t| format!("{t:?}"))
}
/// The variables of `f` with an array or a struct in which nothing is replaced and which has no other name: the function only goes
/// through it, reads parts of it and changes these parts. So a part is what it was when the `let` made the value.
fn fixed(p: &Prog, f: &Func, values: &Vals) -> HashSet<usize> {
    /// how often a variable stands in one of these ways, and its `let`s
    type Count = HashMap<usize, (usize, usize)>;
    fn known(e: &Expr, n: &mut Count) {
        if let EK::Var(_, v) = &e.k {
            n.entry(*v).or_default().0 += 1;
        }
    }
    fn expr(e: &Expr, values: &Vals, n: &mut Count) {
        match &e.k {
            EK::Field(x, ..) | EK::Index(x, _) => known(x, n),
            EK::Call(_, _, a, Callee::Builtin(b)) if only_reads(b, a, values) || matches!(b, B::Sort | B::SortBy | B::Reverse | B::Slice | B::Copy | B::Filter | B::Map | B::Any | B::All | B::Count) => known(&a[0], n),
            EK::Match(m) => m.arms.iter().for_each(|a| block(&a.body, values, n)),
            _ => {}
        }
        parts(e, &mut |x| expr(x, values, n));
    }
    fn block(b: &[Stmt], values: &Vals, n: &mut Count) {
        for s in b {
            match &s.k {
                SK::Let(.., v) => n.entry(*v).or_default().1 += 1,
                SK::Each(_, _, a, ..) => known(a, n),
                _ => {}
            }
            exprs(s).into_iter().for_each(|(e, _)| expr(e, values, n));
            blocks(s).into_iter().for_each(|b| block(b, values, n));
        }
    }
    fn stores(b: &[Stmt], p: &Prog, n: &mut Count) {
        for s in b {
            if let SK::Assign(Expr { k: EK::Field(x, ..) | EK::Index(x, _), .. }, ..) = &s.k {
                let mut x = &**x;
                // a value struct lies in the data around it
                while let (EK::Field(y, ..) | EK::Index(y, _), true) = (&x.k, p.is_value(&x.ty)) {
                    x = y;
                }
                if let EK::Var(_, v) = &x.k {
                    n.remove(v);
                }
            }
            exprs(s).into_iter().for_each(|(e, _)| hidden(e, p, n));
            blocks(s).into_iter().for_each(|b| stores(b, p, n));
        }
    }
    fn hidden(e: &Expr, p: &Prog, n: &mut Count) {
        if let EK::Match(m) = &e.k {
            m.arms.iter().for_each(|a| stores(&a.body, p, n));
        }
        parts(e, &mut |x| hidden(x, p, n));
    }
    let (mut n, mut all) = (Count::new(), HashMap::new());
    block(&f.body, values, &mut n);
    stores(&f.body, p, &mut n);
    reads(&f.body, &mut all);
    n.into_iter().filter(|(v, (uses, lets))| *lets == 1 && *uses == all.get(v).copied().unwrap_or(0) && !p.is_value(&f.locals[*v]) && matches!(f.locals[*v], Ty::Arr(_) | Ty::Struct(_))).map(|(v, _)| v).collect()
}
/// What the `return`s of a function give
struct Giving<'a> {
    values: &'a Vals,
    f: &'a Func,
    older: &'a Older<'a>,
    at: Vec<(&'a Stmt, &'a Expr)>,
    /// one gives a value that was there
    there: bool,
    /// there is a new value in a new one
    deep: bool,
    found: Find,
    seen: HashSet<usize>,
}
impl Giving<'_> {
    fn from(&mut self, e: &Expr) -> bool {
        self.older.from(e, &mut HashSet::new(), &mut self.found.params)
    }
    fn new(&mut self, t: &Ty) -> bool {
        self.found.new = true;
        self.found.own.insert(format!("{t:?}"));
        true
    }
    /// A part of a new value
    fn part(&mut self, e: &Expr) -> bool {
        if scalar(&e.ty) && e.ty != Ty::Ptr && !e.ty.counted() || e.ty == Ty::Str || plain(&e.ty, self.values) {
            return true;
        }
        match &e.k {
            EK::Variant(_, _, v) if v.is_empty() => true,
            EK::Struct(..) | EK::Array(_) | EK::Variant(..) => {
                self.deep = true;
                self.literal(e)
            }
            _ => {
                self.found.older.insert(format!("{:?}", e.ty));
                matches!(e.ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && self.from(e)
            }
        }
    }
    fn literal(&mut self, e: &Expr) -> bool {
        self.new(&e.ty) && match &e.k {
            EK::Struct(_, v) => v.iter().all(|i| self.part(&i.val)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| self.part(x)),
            _ => false,
        }
    }
    fn gives(&mut self, e: &Expr) -> bool {
        if let Some((source, each, row)) = gathered(e) {
            self.found.older.insert(format!("{row:?}"));
            if !each {
                return self.new(&e.ty) && self.from(source);
            }
            // `let near = around(w, u)`, `return near[..3]`
            let local = var(source).filter(|v| shallow_copy(e).is_some() && *v >= self.f.nparams && !self.older.binds.contains(v) && !self.older.fixed.contains(v));
            return self.new(&e.ty) && match local {
                Some(v) => self.variable(source, v),
                None => self.older.inside(source, &mut HashSet::new(), &mut self.found.params),
            };
        }
        if let Some(found) = finding(self.older.finds, e).filter(|x| x.new) {
            self.found.older.extend(found.older.iter().cloned());
            self.found.own.extend(found.own.iter().cloned());
            self.deep |= !found.flat;
            return self.new(&e.ty) && self.older.leads(e, found, &mut HashSet::new(), &mut self.found.params);
        }
        match &e.k {
            EK::Variant(_, _, v) if v.is_empty() => true,
            EK::Struct(..) | EK::Array(_) | EK::Variant(..) => self.literal(e),
            EK::Match(m) => m.arms.iter().all(|a| a.body.is_empty() && a.value.as_ref().is_none_or(|x| self.gives(x))),
            EK::Var(_, v) if *v >= self.f.nparams && !self.older.binds.contains(v) => self.variable(e, *v),
            _ => {
                self.there = true;
                self.from(e)
            }
        }
    }
    /// `var best: Unit? = none`, `best = u`; `var near: [Unit] = []`, `push(near, u)`
    fn variable(&mut self, e: &Expr, v: usize) -> bool {
        if !self.seen.insert(v) {
            return true;
        }
        let older = self.older;
        let Some(of) = older.of.get(&v) else { return false };
        if of.iter().any(|(_, each)| *each) || self.older.from(e, &mut HashSet::new(), &mut BTreeSet::new()) {
            self.there = true;
            return self.from(e);
        }
        let gone: Vec<*const Stmt> = self.at.iter().filter(|r| var(r.1) == Some(v) || shallow_copy(r.1).is_some_and(|x| var(x.0) == Some(v))).map(|r| r.0 as *const Stmt).collect();
        if matches!(e.ty, Ty::Enum(..)) {
            // an enum never changes, but a new part of it does: `var e = Hit(Blow { .. })`, `w.last = e`, then a write to that Blow
            let was = std::mem::take(&mut self.deep);
            let good = of.iter().all(|(e, _)| self.gives(e)) && (!self.deep || only_used(&self.f.body, v, &gone, self.values, false));
            self.deep |= was;
            return good;
        } else {
            // no other name has it, and what goes into it later was there before too
            let mut sites = vec![];
            collect(&self.f.body, &mut sites);
            let into = |s: &&Store| root(s.1) == Some(v) && !s.2;
            if !matches!(e.ty, Ty::Arr(_) | Ty::Struct(_)) || !only_used(&self.f.body, v, &gone, self.values, false) || !sites.iter().filter(into).all(|s| var(s.1) == Some(v) && self.part(s.3)) {
                return false;
            }
        }
        of.iter().all(|(e, _)| self.gives(e))
    }
}
/// The calls in `f` of functions that store what they get as it is (`lent`, by function), as far as they are in `trust`: what f
/// gives them is lent by f too. None: it gives one of them a value of its own, whose arena may be gone before the place is.
pub fn lends(p: &Prog, f: &Func, values: &Vals, trust: &[usize], lent: &[Lent], finds: &[Option<Find>]) -> Option<BTreeSet<usize>> {
    fn expr<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
        if matches!(e.k, EK::Call(_, _, _, Callee::User(_))) {
            out.push(e);
        }
        parts(e, &mut |x| expr(x, out));
    }
    fn block<'a>(b: &'a [Stmt], out: &mut Vec<&'a Expr>) {
        for s in b {
            exprs(s).into_iter().for_each(|(e, _)| expr(e, out));
            blocks(s).into_iter().for_each(|b| block(b, out));
        }
    }
    let (mut calls, mut params) = (vec![], BTreeSet::new());
    block(&f.body, &mut calls);
    calls.retain(|e| matches!(&e.k, EK::Call(_, _, _, Callee::User(g)) if !lent[*g].params.is_empty()) && trust.contains(&(*e as *const Expr as usize)));
    if calls.is_empty() {
        return Some(params);
    }
    let older = Older::new(p, f, values, finds);
    for e in calls {
        let EK::Call(_, _, a, Callee::User(g)) = &e.k else { continue };
        if !lent[*g].params.iter().all(|k| older.lent(&a[*k], &mut params)) {
            return None;
        }
    }
    Some(params)
}
/// Are all these stores and calls (their addresses, see `Look::trust`) among those that the walk of `plan` finds?
pub fn seen(b: &[Stmt], trust: &[usize]) -> bool {
    fn calls(e: &Expr, at: &mut Vec<usize>) {
        if matches!(&e.k, EK::Call(_, _, _, Callee::User(_))) {
            at.push(e as *const Expr as usize);
        }
        parts(e, &mut |x| calls(x, at));
    }
    fn walk(b: &[Stmt], at: &mut Vec<usize>) {
        for s in b {
            match &s.k {
                SK::Assign(..) => at.push(s as *const Stmt as usize),
                SK::Expr(e) if pushed(e).is_some() => at.push(e as *const Expr as usize),
                _ => {}
            }
            exprs(s).into_iter().for_each(|(e, _)| calls(e, at));
            blocks(s).into_iter().for_each(|b| walk(b, at));
        }
    }
    if trust.is_empty() {
        return true;
    }
    let mut at = vec![];
    walk(b, &mut at);
    at.sort_unstable();
    trust.iter().all(|a| at.binary_search(a).is_ok())
}
/// The variable at the start of a place, `v` in `v.items[i].name`
fn root(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Var(_, x) => Some(*x),
        EK::Field(x, ..) | EK::Index(x, _) => root(x),
        _ => None,
    }
}
/// Does a call of built-in b with arguments a only read numbers and texts out of a[0]? `sum(rows, row => stash(w, row))` gives
/// the items to a function, which may keep them.
fn only_reads(b: &B, a: &[Expr], values: &Vals) -> bool {
    match b {
        B::Len | B::Join | B::Contains | B::Has => true,
        B::Sum => a.len() == 1 || matches!(&a[0].ty, Ty::Arr(t) if **t == Ty::Str || plain(t, values)),
        _ => false,
    }
}
/// `push(a, x)` and `insert(a, i, x)`: a and x
fn pushed(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.k {
        EK::Call(_, _, a, Callee::Builtin(B::Push)) => Some((&a[0], &a[1])),
        EK::Call(_, _, a, Callee::Builtin(B::Insert)) => Some((&a[0], &a[2])),
        _ => None,
    }
}
/// The stores of a body: (the statement, what it stores into, the place is a variable, value, map key, boxed, in a loop)
type Store<'a> = (&'a Stmt, &'a Expr, bool, &'a Expr, Option<&'a Expr>, bool);
fn collect<'a>(b: &'a [Stmt], out: &mut Vec<Store<'a>>) {
    for s in b {
        match &s.k {
            SK::Assign(l, _, r) => {
                let (root, whole, key, boxed) = match &l.k {
                    EK::Var(..) => (l, true, None, false),
                    EK::Index(x, k) if matches!(x.ty, Ty::Map(..)) => (&**x, false, Some(&**k), l.ty.is_128()),
                    EK::Field(x, ..) | EK::Index(x, _) => (&**x, false, None, false),
                    _ => (l, false, None, false),
                };
                if !scalar(&l.ty) || key.is_some() {
                    out.push((s, root, whole, r, key, boxed));
                }
            }
            SK::Expr(e) => {
                if let Some((a, v)) = pushed(e) {
                    out.push((s, a, false, v, None, false));
                }
            }
            _ => {}
        }
        for b in blocks(s) {
            collect(b, out);
        }
    }
}
/// A value that can go into any older arena: copied there or made there, with nothing in it from elsewhere
fn strict(e: &Expr, values: &Vals) -> bool {
    if plain(&e.ty, values) || e.ty == Ty::Str {
        return true;
    }
    match &e.k {
        EK::Struct(_, v) => v.iter().all(|i| strict(&i.val, values)),
        EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| strict(x, values)),
        EK::Map(v) => v.is_empty(),
        EK::Func(_) => true,
        EK::Closure(_, v) => captures(v, values, &mut |x| strict(x, values)),
        _ => false,
    }
}
/// Can a function value that captures `v` be made in an older arena, where `fits` says so of each? A value struct has a box of
/// its own there, which stays in the arena of the round.
fn captures(v: &[Expr], values: &Vals, fits: &mut dyn FnMut(&Expr) -> bool) -> bool {
    v.iter().all(|x| scalar(&x.ty) || !plain(&x.ty, values) && fits(x))
}

/// What may hold data at a place inside a keep loop and is not older than its round
enum Holder<'a> {
    /// a loop: what comes before it in the list is outside
    Loop(*const Stmt),
    /// a variable, or a value that a statement around the place still uses
    Of(&'a Ty),
    /// a statement that is not looked into
    Any,
}

/// A keep loop K frees what its rounds replaced at the start of its next round. A loop L inside K that replaces
/// values in each round would collect them until then (`for level { for frame { w.grid = [] .. } }`). So the rounds of
/// L free them too, when nothing can hold such a value there: what L's rounds made or read is gone, data older than
/// K is as at a round of K, and no variable of K's round around L, and no value that a statement between K and L still
/// uses (the array of a `for x in`), has a type in which one of the types that K frees can be. Anything that this
/// does not know counts as holding.
fn inner(p: &Prog, f: &Func, w: &Walk, shared: &HashSet<String>, k: &mut Keep) {
    // per keep loop: the types it frees; and the loops inside it that replace something
    let mut frees: HashMap<usize, HashSet<String>> = HashMap::new();
    let mut want: HashMap<*const Stmt, Vec<usize>> = HashMap::new();
    // what a called function frees in such a loop waits in the same lists, and is of other types
    let calls: HashSet<usize> = w.sites.iter().filter(|s| s.call.is_some_and(|c| k.calls.contains_key(&c))).flat_map(|s| s.around.iter().filter_map(|l| k.loops.get(l).copied())).collect();
    for site in w.sites.iter().filter(|s| k.drops.contains_key(&s.stmt)) {
        let (Target::Loop(t) | Target::OuterOr(t)) = k.stores[&site.stmt] else { continue };
        if calls.contains(&t) { continue; }
        let Some((l, _)) = site.place else { continue };
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        s.node(p.place(l));
        frees.entry(t).or_default().extend(s.at.into_keys());
        let after = site.around.iter().skip_while(|l| k.loops.get(*l) != Some(&t)).skip(1);
        for l in after {
            let v = want.entry(*l).or_default();
            if !v.contains(&t) {
                v.push(t);
            }
        }
    }
    for site in &w.takes {
        let e = site.value as *const Expr;
        let to = k.outs.get(&e).map(|d| &d.0).or_else(|| w.conditional.get(&e).and_then(|(b, _)| k.discard.get(b)).map(|d| &d.1));
        let (Some(Target::Loop(t) | Target::OuterOr(t)), Some((ty, key))) = (to, taken(site.value)) else { continue };
        if calls.contains(t) { continue; }
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        s.node(ty);
        if key {
            s.node(&Ty::Str);
        }
        frees.entry(*t).or_default().extend(s.at.into_keys());
        for l in site.around.iter().skip_while(|l| k.loops.get(*l) != Some(t)).skip(1) {
            let v = want.entry(*l).or_default();
            if !v.contains(t) {
                v.push(*t);
            }
        }
    }
    if want.is_empty() {
        return;
    }
    // a str variable leaves its buffer in the same lists (`tn_untext`), and `let old = v` or a `for x in v` still has it
    for site in &w.sites {
        if let (Some((l, _)), Some(Target::Loop(t) | Target::OuterOr(t))) = (site.place, k.stores.get(&site.stmt)) {
            if matches!(l.k, EK::Var(..)) && *p.place(l) == Ty::Str {
                frees.entry(*t).or_default().insert(format!("{:?}", Ty::Str));
            }
        }
    }
    fn walk<'a>(b: &'a [Stmt], f: &'a Func, at: &mut Vec<Holder<'a>>, see: &mut dyn FnMut(*const Stmt, &[Holder])) {
        let n = at.len();
        for s in b {
            let m = at.len();
            let of = |v: usize| f.locals.get(v).map_or(Holder::Any, Holder::Of);
            match &s.k {
                SK::If(..) => {}
                SK::While(..) | SK::For(..) | SK::Each(..) => {
                    // an array that L itself goes through is held by L's own rounds
                    if let SK::Each(_, _, a, ..) = &s.k {
                        at.push(Holder::Of(&a.ty));
                    }
                    see(s, at);
                    at.push(Holder::Loop(s));
                    at.extend(declares(s).into_iter().map(of));
                }
                SK::Match(m) => {
                    at.push(Holder::Of(&m.on.ty));
                    at.extend(declares(s).into_iter().map(of));
                }
                // a block in the middle of a statement
                SK::Let(..) | SK::Assign(..) | SK::Expr(_) | SK::Assert(_) | SK::Return(_) | SK::Break | SK::Continue | SK::Conc(_) => at.push(Holder::Any),
            }
            blocks(s).into_iter().for_each(|b| walk(b, f, at, see));
            at.truncate(m);
            if let SK::Let(_, _, _, change, _, e, id) = &s.k {
                // a text that was made for this variable is no text of older data
                if *change || !new_text(e) {
                    at.push(of(*id));
                }
            }
        }
        at.truncate(n);
    }
    let loops: HashMap<*const Stmt, usize> = k.loops.clone();
    let mut out = HashMap::new();
    walk(&f.body, f, &mut vec![], &mut |l, at| {
        let Some(ts) = want.get(&l) else { return };
        let ok = |t: &usize| {
            let inside = at.iter().rev().take_while(|h| !matches!(h, Holder::Loop(s) if loops.get(s) == Some(t)));
            inside.into_iter().all(|h| match h {
                Holder::Loop(_) => true,
                Holder::Of(ty) => !holds(p, ty, &frees[t]),
                Holder::Any => false,
            })
        };
        let v: Vec<usize> = ts.iter().copied().filter(ok).collect();
        if !v.is_empty() {
            out.insert(l, v);
        }
    });
    k.inner = out;
}
/// A text that the expression makes, or a literal. `str(x)` of a text is x itself, so only numbers count there.
fn new_text(e: &Expr) -> bool {
    e.ty == Ty::Str
        && match &e.k {
            EK::Str(_) | EK::Bin(Op::Add, ..) => true,
            EK::Call(_, _, a, Callee::Builtin(B::Str)) => matches!(a[0].ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::Bool),
            _ => false,
        }
}
/// Can a value of type `t` hold or be one of the types `of` (as Shape::at names them)?
fn holds(p: &Prog, t: &Ty, of: &HashSet<String>) -> bool {
    if number(t) {
        return false;
    }
    let size = (p.structs.len(), p.enums.len());
    let kept = |r: &(usize, usize, HashMap<Ty, std::sync::Arc<(HashSet<String>, bool)>>)| ((r.0, r.1) == size).then(|| r.2.get(t).cloned()).flatten();
    let found = p.reach.0.read().ok().and_then(|r| kept(&r));
    let found = found.unwrap_or_else(|| {
        let mut all = (HashSet::new(), false);
        reach(p, t, &mut all);
        let all = std::sync::Arc::new(all);
        if let Ok(mut r) = p.reach.0.write() {
            if (r.0, r.1) != size {
                *r = (size.0, size.1, HashMap::new());
            }
            r.2.insert(t.clone(), all.clone());
        }
        all
    });
    found.1 || if of.len() < found.0.len() { of.iter().any(|x| found.0.contains(x)) } else { found.0.iter().any(|x| of.contains(x)) }
}

fn number(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::Bool | Ty::Void => true,
        Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32 => true,
        _ => false,
    }
}

/// Adds the names of all types that a value of type `t` can hold or be; `.1`: what it holds is not known.
fn reach(p: &Prog, t: &Ty, all: &mut (HashSet<String>, bool)) {
    match t {
        _ if number(t) => return,
        // what is behind a handle is not data of a region
        _ if t.counted() => {}
        // what is behind these is not known
        Ty::Ptr | Ty::Fn(..) | Ty::Param(..) | Ty::Handle(..) | Ty::Err => {
            all.1 = true;
            return;
        }
        _ => {}
    }
    if !all.0.insert(format!("{t:?}")) {
        return;
    }
    match t {
        Ty::Arr(x) => reach(p, x, all),
        Ty::Map(k, x) => {
            reach(p, k, all);
            reach(p, x, all);
        }
        Ty::Struct(s) => p.structs[*s].tys.iter().for_each(|x| reach(p, x, all)),
        Ty::Enum(e, _) => p.enums[*e].variants.iter().flat_map(|v| &v.tys).for_each(|x| reach(p, x, all)),
        _ => {}
    }
}

/// Which stores free the value they replace, and which keep loops reuse that memory (spec/memory.md, "Replaced
/// values"). A keep loop makes everything it keeps in the arena below its side arena. What it made there since
/// it began is held only by the places it stored it into, and by values of the round, which are gone when the
/// round ends: a store into older data copies every text that is not a literal, and builds every other value
/// in place, except a value read from older data (`w.focus = w.ents[3]`), which is shared. So a store that
/// replaces a value made since the loop began may free it, with all of its parts, except the types that some
/// store of the function shares; the memory is reused from the next round on. The runtime checks "made since
/// the loop began" by address (tn_young_in), so values made before, also in an earlier run of the same loop,
/// are never freed.
/// A function that takes the arena of its caller: what a store there replaces (`all.cur = parse(line)`) can be freed like
/// in a keep loop of the caller (spec/memory.md, "Replaced values"), when the caller lets it (`Keep::dcalls`). Outside its
/// own keep loops only plain stores of fields, array items and map values (`m[k] = t`: the key stays): not with an operator
/// and not of boxed numbers. In them `frees` planned the stores; with the leave of the caller they also free what its loop
/// made before (tn_side_enter_ks), so the place must be older than the function there too. A function that it calls stores
/// only new values into older data (`dyn_ok`), so none that it stores gets a second place there.
/// Returns false when the function must never get the leave: then no type stands for what its loops would free with it.
fn kdrops(p: &Prog, w: &Walk, from: &Origins, shared: &HashSet<String>, own: &Ids, k: &mut Keep) -> bool {
    let outer = |s: &Site| k.stores.get(&s.stmt) == Some(&Target::Outer);
    // `m[k] += 1` changes a number of an entry that is there: it stores neither a key nor a value
    if w.sites.iter().any(|s| outer(s) && (s.key.is_some() && s.place.is_some_and(|(l, op)| op.is_some() && !scalar(p.place(l))) || s.boxed || s.text)) {
        return false;
    }
    let born = k.born.clone();
    let before = |v: usize| !w.decl.contains_key(&v) || born.contains(&v); // a parameter, or a value made in the older memory
    let (mut types, mut into) = (HashSet::new(), vec![]);
    let looped = |t: Option<&Target>| matches!(t, Some(Target::OuterOr(_)));
    let stores = w.sites.iter().filter(|s| looped(k.stores.get(&s.stmt)) && k.drops.contains_key(&s.stmt)).filter_map(|s| match s.place {
        Some((Expr { k: EK::Field(x, ..) | EK::Index(x, _), .. }, _)) => Some((&**x, p.place(s.place?.0), false)),
        _ => None,
    });
    let conditional = |s: &Site| w.conditional.get(&(s.value as *const Expr)).and_then(|(b, _)| k.discard.get(b)).map(|d| &d.1);
    let takes = w.takes.iter().filter(|s| looped(k.outs.get(&(s.value as *const Expr)).map(|o| &o.0).or_else(|| conditional(s)))).filter_map(|s| {
        let (ty, key) = taken(s.value)?;
        Some((s.into?, ty, key))
    });
    for (x, ty, key) in stores.chain(takes) {
        let mut out = gone(p, ty, shared);
        if key {
            out.insert(format!("{:?}", Ty::Str));
        }
        if !from.only_place(x, &out, &before) {
            return false;
        }
        types.extend(out);
        into.push(x.ty.clone());
    }
    k.kdrops.extend(types);
    k.kinto.extend(into);
    let mut drops = vec![];
    for site in w.sites.iter().filter(|s| outer(s) && s.push.is_none()) {
        let Some((l, None)) = site.place else { continue };
        let (EK::Field(x, ..) | EK::Index(x, _)) = &l.k else { continue };
        if !from.only_place(x, &gone(p, p.place(l), shared), &before) {
            continue;
        }
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        if s.node(p.place(l)) == 0 {
            continue;
        }
        k.kdrops.extend(s.at.into_keys());
        k.kinto.push(x.ty.clone());
        let Some(row) = refill(p, w.facts, site) else {
            drops.push((site.stmt, s.v));
            continue;
        };
        let (sh, rest) = refill_shapes(p, p.place(l), row, shared);
        if !rest.is_empty() {
            k.rest.insert(site.stmt, rest);
        }
        drops.push((site.stmt, sh));
    }
    k.drops.extend(drops);
    // what `pop` and `remove` take out of an array there, when it is not stored again (`moves`), and what a
    // `remove(m, k)` of its own statement takes out of a map, with its text key
    let mut moved = HashSet::new();
    w.sites.iter().filter(|s| s.call.is_none()).for_each(|s| moves(s.value, &mut moved));
    for site in &w.takes {
        if moved.contains(&(site.value as *const Expr)) {
            continue;
        }
        let (Some(Target::Outer), Some((ty, key))) = (w.target(site, &[], own, true), taken(site.value)) else { continue };
        let EK::Call(_, _, a, _) = &site.value.k else { continue };
        let map = matches!(a[0].ty, Ty::Map(..)) && matches!(&unsafe { &*site.stmt }.k, SK::Expr(e) if std::ptr::eq(e, site.value));
        let mut out = gone(p, ty, shared);
        if key {
            out.insert(format!("{:?}", Ty::Str));
        }
        if !from.only_place(&a[0], &out, &before) {
            continue;
        }
        if !(map || matches!(a[0].ty, Ty::Arr(_)) && !key) || ty.is_128() || p.is_value(ty) && !key {
            continue;
        }
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        let v = if p.is_value(ty) { vec![] } else if s.node(ty) == 0 { if !key { continue } vec![] } else { s.v };
        k.kdrops.extend(s.at.into_keys());
        if key {
            k.kdrops.insert(format!("{:?}", Ty::Str));
        }
        k.kinto.push(a[0].ty.clone());
        k.outs.insert(site.value, (Target::Outer, v));
    }
    true
}
/// The calls that a function which takes the arena of its caller makes to others that do: it lets them free what they
/// replace there, when its caller lets it, on the terms of `dcalls`. Not where the calls go round in a circle: what such a
/// function frees is not known before that.
fn passes(p: &Prog, facts: &Facts, me: usize, w: &Walk, from: &Origins, shared: &HashSet<String>, k: &mut Keep) {
    let born = k.born.clone();
    let before = |v: usize| !w.decl.contains_key(&v) || born.contains(&v);
    let all = facts.seconds.get_or_init(|| Seconds::new(p, facts));
    for site in &w.sites {
        let (Some(c), EK::Call(_, _, a, Callee::User(g))) = (site.call, &site.value.k) else { continue };
        let Some(&to @ (Target::Outer | Target::OuterOr(_))) = k.calls.get(&c) else { continue };
        if all.reaches(*g, me) {
            continue;
        }
        let (types, into) = facts.kdrops(p, *g);
        let only = |x: &Expr| from.old(x, &before, 0) || into.iter().all(|t| !holds(p, &x.ty, &HashSet::from([format!("{t:?}")])) || !from.shares(t, types));
        if !types.is_empty() && types.is_disjoint(shared) && a.iter().all(only) {
            k.dcalls.insert(c);
            k.kdrops.extend(types.iter().cloned());
            k.kinto.extend(into.iter().cloned());
            if let Target::OuterOr(t) = to {
                k.reuse.insert(t); // called from elsewhere, the loop frees it itself
            }
        }
    }
}
/// What function `g` may free in the arena of its caller: `Keep::kdrops` and `Keep::kinto`
pub fn kdrops_of(p: &Prog, facts: &Facts, g: usize) -> (HashSet<String>, Vec<Ty>) {
    let k = plan_in(p, facts, &p.funcs[g], g, false);
    (k.kdrops, k.kinto)
}
/// The calls of a keep loop to functions that may free what they replace in its arena (`kdrops`): the loop lets them when
/// none of those types can be held elsewhere by what the loop keeps (`shared`). Then the loop frees (`reuse`).
fn dcalls(p: &Prog, facts: &Facts, w: &Walk, from: &Origins, shared: &HashSet<String>, k: &mut Keep) {
    for site in &w.sites {
        let (Some(c), EK::Call(_, _, _, Callee::User(g))) = (site.call, &site.value.k) else { continue };
        let EK::Call(_, _, a, _) = &site.value.k else { continue };
        let Some(&Target::Loop(t)) = k.calls.get(&c) else { continue };
        let (types, into) = facts.kdrops(p, *g);
        let before = |v: usize| !w.decl.get(&v).is_some_and(|d| site.around.iter().any(|l| k.loops.get(l) == Some(&t) && d.contains(l)));
        let only = |x: &Expr| from.old(x, &before, 0) || into.iter().all(|t| !holds(p, &x.ty, &HashSet::from([format!("{t:?}")])) || !from.shares(t, types));
        if !types.is_empty() && types.is_disjoint(shared) && a.iter().all(only) {
            k.dcalls.insert(c);
            k.reuse.insert(t);
        }
    }
}
/// What a function puts where: the types of the containers (structs, arrays, maps, enums) into which it puts a value that
/// may have another place already, with the type of that value; and what it gets from code that is not known here.
/// Variables are no containers here: what a round replaces is freed when the next one begins, so only places in data count.
#[derive(Default)]
struct Puts {
    into: Vec<(Ty, Ty)>,
    unknown: Vec<Ty>,
    /// what code that is no function of the program may have a name for
    foreign: Vec<Ty>,
    /// the functions that it calls or makes a function value of
    calls: Vec<usize>,
    /// those that a function value which it has may be
    may: Vec<usize>,
    /// it has a function value that may come from C or JavaScript
    any: bool,
}
/// `Puts` of the whole program (`Facts::seconds`)
#[derive(Default)]
pub struct Seconds {
    /// by the container: the functions, and what they put in
    into: HashMap<String, Vec<(usize, Ty)>>,
    unknown: Vec<(usize, Ty)>,
    calls: Vec<Vec<usize>>,
    /// the functions that the function values may be that each function has
    may: Vec<Vec<usize>>,
    any: Vec<bool>,
    /// the types of the values to which each function gives a second place in older data (`within`, `Lent`)
    rows: Vec<Vec<String>>,
    /// the arrays that `x.items = filter(x.items, f)` puts back, of a type of which the program never gives an array a second
    /// place or a name that may be there when that runs
    once: HashSet<String>,
}
impl Seconds {
    /// May a call of function `from` end up in a call of `to`?
    fn reaches(&self, from: usize, to: usize) -> bool {
        self.reached(from)[to]
    }
    fn reached(&self, from: usize) -> Vec<bool> {
        let (mut seen, mut todo) = (vec![false; self.calls.len()], vec![from]);
        while let Some(g) = todo.pop() {
            if !std::mem::replace(&mut seen[g], true) {
                todo.extend(&self.calls[g]);
            }
        }
        seen
    }
    /// The types of the values to which `g` and the functions it calls give a second place
    fn refills(&self, g: usize) -> Vec<String> {
        if self.rows.iter().all(|r| r.is_empty()) {
            return vec![];
        }
        self.reached(g).iter().zip(&self.rows).filter(|(r, _)| **r).flat_map(|(_, r)| r.clone()).collect()
    }
    pub fn new(p: &Prog, facts: &Facts) -> Seconds {
        let values = facts.values();
        let mut all = Seconds::default();
        // the stores that refill an array, by function, with the type of the array and that of the items
        let mut refills: Vec<Vec<(String, String)>> = vec![];
        let mut foreign: Vec<Ty> = vec![];
        for (i, f) in p.funcs.iter().enumerate() {
            let mut puts = Puts::default();
            puts.block(p, values, &f.body);
            if f.ext.is_some() {
                puts.unknown.push(f.ret_ty.clone());
            }
            for (c, t) in puts.into {
                let v = all.into.entry(format!("{c:?}")).or_default();
                if !v.contains(&(i, t.clone())) {
                    v.push((i, t));
                }
            }
            all.unknown.extend(puts.unknown.into_iter().filter(|t| !scalar(t) && *t != Ty::Str).map(|t| (i, t)));
            puts.calls.sort_unstable();
            puts.calls.dedup();
            all.calls.push(puts.calls);
            puts.may.sort_unstable();
            puts.may.dedup();
            all.may.push(puts.may);
            all.any.push(puts.any);
            if f.ext.is_some() {
                foreign.extend(f.locals[..f.nparams].iter().cloned().chain([f.ret_ty.clone()]));
            }
            foreign.extend(puts.foreign);
            let (mut rows, mut again) = (vec![], vec![]);
            for (s, row) in within(p, f) {
                match &unsafe { &*s }.k {
                    SK::Assign(l, op, r) if refilled(l, *op, r).is_some() => again.push((format!("{:?}", l.ty), row)),
                    _ => rows.push(row),
                }
            }
            refills.push(again);
            all.rows.push(rows.into_iter().chain(facts.lent[i].types.iter().cloned()).collect());
        }
        for t in refills.iter().flatten().map(|r| r.0.clone()).collect::<HashSet<_>>() {
            if all.one_name(p, values, &t, &refills, &foreign) {
                all.once.insert(t);
            }
        }
        for (rows, again) in all.rows.iter_mut().zip(refills) {
            rows.extend(again.into_iter().filter(|(t, _)| !all.once.contains(t)).map(|(_, row)| row));
        }
        all
    }
}
impl Seconds {
    /// Does each array of type `t` have one place in the data of the program, and no name (a variable, a captured value, an
    /// argument, the array of a `for x in`) while a function runs that refills one? A refill (`refills`, by function) leaves
    /// the items in the old array, so with another name for that array each of them would have two places.
    fn one_name(&self, p: &Prog, values: &Vals, t: &str, refills: &[Vec<(String, String)>], foreign: &[Ty]) -> bool {
        let is = |x: &Ty| format!("{x:?}") == t;
        let of = HashSet::from([t.to_string()]);
        if self.into.values().flatten().any(|(_, x)| is(x)) || foreign.iter().any(|x| !scalar(x) && holds(p, x, &of)) {
            return false;
        }
        // the functions that may refill one, in one that they call too
        let mut does: Vec<bool> = refills.iter().zip(&self.any).map(|(r, any)| *any || r.iter().any(|r| r.0 == t)).collect();
        let mut callers = vec![vec![]; does.len()];
        self.calls.iter().zip(&self.may).enumerate().for_each(|(i, (c, m))| c.iter().chain(m).for_each(|g| callers[*g].push(i)));
        let mut todo: Vec<usize> = (0..does.len()).filter(|i| does[*i]).collect();
        while let Some(g) = todo.pop() {
            for &c in &callers[g] {
                if !std::mem::replace(&mut does[c], true) {
                    todo.push(c);
                }
            }
        }
        let new = |e: &Expr| match &e.k {
            EK::Array(_) => true,
            EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Filter | B::Slice | B::Copy | B::Map | B::Array | B::Range),
            EK::Call(_, _, _, Callee::User(_)) => new_value(p, values, e, 0),
            _ => false,
        };
        let fns = values.2.iter().filter(|(_, fs)| fs.as_ref().is_none_or(|fs| fs.iter().any(|f| does[f.0]))).map(|x| x.0).collect();
        // the same of function values, by type
        type Does<'a> = (&'a [bool], HashSet<&'a Ty>);
        let known: Does = (&does, fns);
        // does it call something that may refill one?
        fn runs(e: &Expr, does: &Does) -> bool {
            let mut found = match &e.k {
                EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) | EK::Closure(g, _) => does.0[*g],
                _ => does.1.contains(&e.ty),
            };
            parts(e, &mut |x| found |= runs(x, does));
            if let EK::Match(m) = &e.k {
                found |= m.arms.iter().any(|a| run(&a.body, does, ""));
            }
            found
        }
        fn run(b: &[Stmt], does: &Does, t: &str) -> bool {
            b.iter().any(|s| {
                matches!(&s.k, SK::Assign(l, op, r) if refilled(l, *op, r).is_some() && (t.is_empty() || format!("{:?}", l.ty) == t))
                    || exprs(s).into_iter().any(|(e, _)| runs(e, does))
                    || blocks(s).into_iter().any(|b| run(b, does, t))
            })
        }
        // an existing one that an expression has in hand while another part of it runs such a function
        fn held(e: &Expr, does: &Does, t: &str) -> bool {
            let mut v = vec![];
            parts(e, &mut |x| v.push(x));
            v.iter().enumerate().any(|(i, x)| format!("{:?}", x.ty) == t && v.iter().enumerate().any(|(j, y)| i != j && runs(y, does)))
                || matches!(&e.k, EK::Closure(_, v) if v.iter().any(|x| format!("{:?}", x.ty) == t))
                || v.iter().any(|x| held(x, does, t))
                || matches!(&e.k, EK::Match(m) if m.arms.iter().any(|a| holding(&a.body, does, t)))
        }
        fn has(e: &Expr, t: &str) -> bool {
            let mut found = format!("{:?}", e.ty) == t;
            parts(e, &mut |x| found |= has(x, t));
            found
        }
        fn holding(b: &[Stmt], does: &Does, t: &str) -> bool {
            b.iter().any(|s| {
                // `g.shots[0] = make(g)`: the place is found before the call runs
                let all = exprs(s);
                matches!(&s.k, SK::Assign(l, ..) if has(l, t) && blocks(s).into_iter().any(|b| run(b, does, "")))
                    || all.iter().enumerate().any(|(i, x)| has(x.0, t) && all.iter().enumerate().any(|(j, y)| i != j && runs(y.0, does)))
                    || matches!(&s.k, SK::Each(_, _, a, b, _) if format!("{:?}", a.ty) == t && run(b, does, t))
                    || exprs(s).into_iter().any(|(e, _)| held(e, does, t))
                    || blocks(s).into_iter().any(|b| holding(b, does, t))
            })
        }
        p.funcs.iter().enumerate().filter(|(i, _)| does[*i]).all(|(_, f)| {
            let named: Vec<usize> = (0..f.locals.len()).filter(|v| is(&f.locals[*v])).collect();
            let ok = named.is_empty() || {
                let of = Older::new(p, f, values, &[]).of;
                named.iter().all(|v| *v >= f.nparams && of.get(v).is_some_and(|e| e.iter().all(|(e, each)| !each && new(e))))
            };
            ok && !holding(&f.body, &known, t)
        })
    }
}
impl Puts {
    fn block(&mut self, p: &Prog, values: &Vals, b: &[Stmt]) {
        for s in b {
            if let SK::Assign(Expr { k: EK::Field(x, ..) | EK::Index(x, _), .. }, _, r) = &s.k {
                self.put(p, values, &x.ty, r);
                if let (Ty::Map(..), SK::Assign(Expr { k: EK::Index(_, key), .. }, ..)) = (&x.ty, &s.k) {
                    self.put(p, values, &x.ty, key);
                }
            }
            exprs(s).into_iter().for_each(|(e, _)| self.expr(p, values, e));
            blocks(s).into_iter().for_each(|b| self.block(p, values, b));
        }
    }
    /// `e` goes into a `c`
    fn put(&mut self, p: &Prog, values: &Vals, c: &Ty, e: &Expr) {
        let new = match &e.k {
            _ if scalar(&e.ty) => true,
            // the parts of a literal are looked at where it stands
            EK::Struct(..) | EK::Array(_) | EK::Map(_) | EK::Variant(..) | EK::Str(_) => true,
            EK::Match(m) => {
                m.arms.iter().filter_map(|a| a.value.as_ref()).for_each(|x| self.put(p, values, c, x));
                true
            }
            EK::Func(_) => true,
            // what it captures has its second place in it
            EK::Closure(_, v) => {
                v.iter().for_each(|x| self.put(p, values, c, x));
                true
            }
            EK::Bin(..) => true, // `+` of texts always makes a new one
            EK::Call(_, _, a, Callee::Builtin(B::Str)) => a[0].ty != Ty::Str,
            // a new array; its items have their second place in it (`expr`)
            EK::Call(_, _, _, Callee::Builtin(B::Filter | B::Slice | B::Copy | B::Map | B::Array)) if matches!(e.ty, Ty::Arr(_)) => true,
            // texts in it may have another place: what the function puts in is looked at there
            EK::Call(_, _, _, Callee::User(_)) => e.ty != Ty::Str && new_value(p, values, e, 0),
            _ => false,
        };
        if !new {
            self.into.push((c.clone(), e.ty.clone()));
        }
    }
    fn expr(&mut self, p: &Prog, values: &Vals, e: &Expr) {
        match (&e.ty, values.2.get(&e.ty)) {
            (Ty::Fn(..), Some(Some(fs))) => self.may.extend(fs.iter().map(|f| f.0)),
            (Ty::Fn(..), Some(None)) => self.any = true,
            _ => {}
        }
        match &e.k {
            EK::Struct(_, v) => v.iter().for_each(|i| self.put(p, values, &e.ty, &i.val)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().for_each(|x| self.put(p, values, &e.ty, x)),
            EK::Map(v) => v.iter().for_each(|(a, b)| {
                self.put(p, values, &e.ty, a);
                self.put(p, values, &e.ty, b)
            }),
            EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) => self.calls.push(*g),
            EK::Closure(g, _) => self.calls.push(*g),
            EK::CallFn(g, a) => {
                self.unknown.extend(a.iter().chain([e]).map(|x| x.ty.clone()));
                if !matches!(values.2.get(&g.ty), Some(Some(_))) {
                    self.foreign.extend(a.iter().chain([e]).map(|x| x.ty.clone()));
                }
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => match b {
                B::Pop | B::Remove | B::Globals => {}
                B::Push => self.put(p, values, &a[0].ty, &a[1]),
                B::Insert => self.put(p, values, &a[0].ty, &a[2]),
                // gives the value that is in the map: nothing new, except when an option is made around it
                B::Get => {
                    if let (Ty::Enum(..), Ty::Map(_, t)) = (&e.ty, &a[0].ty) {
                        self.into.push((e.ty.clone(), (**t).clone()));
                    }
                }
                // the data of the mutex itself
                B::Conc if matches!(a[0].k, EK::Int(op::LOCK)) => {}
                // `filter`, `copy` and others make a new array or map of values that have a place already
                _ => match &e.ty {
                    Ty::Arr(t) if !scalar(t) => self.into.push((e.ty.clone(), (**t).clone())),
                    Ty::Map(k, t) => self.into.extend([k, t].into_iter().filter(|t| !scalar(t)).map(|t| (e.ty.clone(), (**t).clone()))),
                    Ty::Struct(_) | Ty::Enum(..) => {
                        self.unknown.push(e.ty.clone());
                        self.foreign.push(e.ty.clone());
                    }
                    _ => {}
                },
            },
            _ => {}
        }
        parts(e, &mut |x| self.expr(p, values, x));
    }
}
/// Where the variables of a function get their values from. A store may free what it replaces only when that value has no
/// other place. `let c = Box { item: w.cur }` gives it a second one without a store into older data (`aliases` sees only
/// those), and so does a function that makes such a Box: then `c.item = ..` must not free it.
struct Origins<'a> {
    p: &'a Prog,
    facts: &'a Facts,
    me: usize,
    /// the values that a variable gets by `let`, `=`, `for x in` and a pattern; the last two take a part of the value (true)
    of: HashMap<usize, Vec<(&'a Expr, bool)>>,
    fixed: HashSet<usize>,
    /// parameters of inline functions, whose values are not known, and the names that a `match` inside an expression gives
    /// (`f(g(x)?)`): `Walk::decl` has none of these, so `before` cannot say when they were made
    hidden: HashSet<usize>,
    /// this function and those that it calls
    calls: std::cell::OnceCell<Vec<bool>>,
}
impl<'a> Origins<'a> {
    fn new(p: &'a Prog, facts: &'a Facts, me: usize) -> Self {
        fn expr<'a>(e: &'a Expr, w: &mut Origins<'a>) {
            match &e.k {
                EK::Fun(v, _) => w.hidden.extend(v.iter().map(|v| v.2)),
                EK::Match(m) => {
                    w.hidden.extend(m.arms.iter().flat_map(|a| &a.binds).map(|b| b.1));
                    w.hidden.extend(declared(m));
                }
                _ => {}
            }
            parts(e, &mut |x| expr(x, w));
        }
        fn block<'a>(b: &'a [Stmt], w: &mut Origins<'a>) {
            for s in b {
                exprs(s).into_iter().for_each(|(e, _)| expr(e, w));
                if let SK::Let(.., e, id) | SK::Each(_, _, e, _, id) = &s.k {
                    w.of.entry(*id).or_default().push((e, matches!(s.k, SK::Each(..))));
                }
                if let SK::Assign(Expr { k: EK::Var(_, id), .. }, _, e) = &s.k {
                    w.of.entry(*id).or_default().push((e, false));
                }
                for (id, on) in match_of(s).into_iter().flat_map(|m| m.arms.iter().flat_map(|a| &a.binds).map(|b| (b.1, &m.on))) {
                    w.of.entry(id).or_default().push((on, true));
                }
                blocks(s).into_iter().for_each(|b| block(b, w));
            }
        }
        let mut w = Origins { p, facts, me, of: HashMap::new(), fixed: fixed(p, &p.funcs[me], facts.values()), hidden: HashSet::new(), calls: Default::default() };
        block(&p.funcs[me].body, &mut w);
        w
    }
    /// May a store into `x`, or a `pop` out of it, free values of the types `gone`, that were there? `before`: is this
    /// variable from before the loop (or the function)?
    fn only_place(&self, mut x: &Expr, gone: &HashSet<String>, before: &dyn Fn(usize) -> bool) -> bool {
        // a value struct lies in the data around it
        while let (EK::Field(y, ..) | EK::Index(y, _), true) = (&x.k, self.p.is_value(&x.ty)) {
            x = y;
        }
        self.old(x, before, 0) || !self.shares(&x.ty, gone)
    }
    /// Was `e` surely there before? What went into such data since then went there by a store that `aliases` saw, which made
    /// its type a shared one.
    fn old(&self, e: &Expr, before: &dyn Fn(usize) -> bool, depth: usize) -> bool {
        let old = |e: &Expr| self.old(e, before, depth + 1);
        match &e.k {
            _ if depth > 8 => false,
            // a variable of which nothing is known is not from before
            EK::Var(_, v) if self.hidden.contains(v) => false,
            EK::Var(_, v) => {
                let from = self.of.get(v);
                (from.is_some() || *v < self.p.funcs[self.me].nparams) && before(*v) || from.is_some_and(|v| v.iter().all(|(e, part)| old(e) || *part && self.inside(e, before, depth + 1)))
            }
            EK::Field(x, ..) | EK::Index(x, _) => old(x) || self.inside(x, before, depth + 1),
            EK::Call(..) if finding(&self.facts.finds, e).is_some_and(|x| !x.new) => self.leads(e, before, depth),
            EK::Cap(..) | EK::Call(_, _, _, Callee::Builtin(B::Globals)) => true,
            EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) => old(&a[0]),
            EK::Call(_, _, a, Callee::Builtin(B::Conc)) => matches!(a[0].k, EK::Int(op::LOCK)) && old(&a[1]), // the data of the mutex
            EK::Match(m) => m.arms.iter().filter_map(|a| a.value.as_ref()).all(old),
            _ => false,
        }
    }
    fn leads(&self, e: &Expr, before: &dyn Fn(usize) -> bool, depth: usize) -> bool {
        let (Some(found), EK::Call(_, _, a, _)) = (finding(&self.facts.finds, e), &e.k) else { return false };
        found.params.iter().all(|k| self.old(&a[*k], before, depth + 1))
    }
    /// The same as `old` for a part of `e`, a new value around older ones: an item of `filter(w.units, f)`
    fn inside(&self, e: &Expr, before: &dyn Fn(usize) -> bool, depth: usize) -> bool {
        if let Some((place, each, _)) = gathered(e) {
            return self.old(place, before, depth + 1) || each && depth < 8 && self.inside(place, before, depth + 1);
        }
        match &e.k {
            _ if depth > 8 => false,
            EK::Var(_, v) => self.fixed.contains(v) && !self.hidden.contains(v) && self.of.get(v).is_some_and(|of| of.iter().all(|(e, part)| !part && self.inside(e, before, depth + 1))),
            _ => finding(&self.facts.finds, e).is_some_and(|x| x.new && x.flat) && self.leads(e, before, depth),
        }
    }
    /// Does this function, or one that it calls, put a value that holds one of `gone` into a `t`, or into data of the types
    /// `gone`, when that value may have another place already?
    fn shares(&self, t: &Ty, gone: &HashSet<String>) -> bool {
        let all = self.facts.seconds.get_or_init(|| Seconds::new(self.p, self.facts));
        let holds = |t: &Ty, of: &HashSet<String>| holds(self.p, t, of);
        // first which functions run here: that leaves few of the places of a large program
        let calls = self.calls.get_or_init(|| {
            let (mut seen, mut todo) = (vec![false; all.calls.len()], vec![self.me]);
            while let Some(g) = todo.pop() {
                if !std::mem::replace(&mut seen[g], true) {
                    todo.extend(&all.calls[g]);
                }
            }
            seen
        });
        let t = format!("{t:?}");
        let mut into = gone.iter().chain((!gone.contains(&t)).then_some(&t)).filter_map(|c| all.into.get(c)).flatten();
        if into.any(|(g, x)| calls[*g] && holds(x, gone)) {
            return true;
        }
        let of = HashSet::from([t]);
        all.unknown.iter().any(|(g, x)| calls[*g] && (holds(x, &of) || holds(x, gone)))
    }
}
/// The types of what a store that replaces a `t` frees (as `shape` names them)
fn gone(p: &Prog, t: &Ty, shared: &HashSet<String>) -> HashSet<String> {
    let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
    s.node(t);
    s.at.into_keys().collect()
}
/// Is this store `g.shots = filter(g.shots, f)` of an array that no other place or name has (`Seconds::once`)? The type of
/// the items: each is in one of the two arrays only, and those that the new one leaves out have no place any more.
fn refill<'a>(p: &Prog, facts: &Facts, site: &Site<'a>) -> Option<&'a Ty> {
    let (l, op) = site.place?;
    refilled(l, op, site.value)?;
    let all = facts.seconds.get_or_init(|| Seconds::new(p, facts));
    all.once.contains(&format!("{:?}", l.ty)).then(|| shallow_copy(site.value).unwrap().1)
}
/// The shapes of what a refill frees: the old array alone, and an item that is left out
fn refill_shapes(p: &Prog, t: &Ty, row: &Ty, shared: &HashSet<String>) -> (Vec<i32>, Vec<i32>) {
    let mut alone = shared.clone();
    alone.insert(format!("{row:?}"));
    (shape(p, t, &alone), shape(p, row, shared))
}
fn frees(p: &Prog, w: &Walk, from: &Origins, k: &mut Keep, keep: &[*const Stmt], own: &Ids) -> HashSet<String> {
    let mut shared = HashSet::new();
    // what a function that is called here gives a second place
    if w.sites.iter().any(|s| s.call.is_some()) {
        let all = w.facts.seconds.get_or_init(|| Seconds::new(p, w.facts));
        for site in w.sites.iter().filter(|s| s.call.is_some()) {
            let EK::Call(_, _, _, Callee::User(g)) = &site.value.k else { continue };
            shared.extend(all.refills(*g));
        }
    }
    for site in w.sites.iter().filter(|s| k.stores.contains_key(&s.stmt) || s.push.is_some_and(|e| k.pushes.contains_key(&e))) {
        let to = site.push.map_or_else(|| k.stores.get(&site.stmt), |e| k.pushes.get(&e));
        // what a call made for this store, and a variable born for it, has no other place
        if !k.made.contains_key(&(site.value as *const Expr)) {
            aliases(site.value, &k.born, &mut shared);
        } else if let Some((_, row)) = shallow_copy(site.value) {
            // A row can now be reached from two grids. Neither an outer
            // replacement nor a direct row assignment can release it.
            // (But the old array of a refill is gone with the store.)
            if refill(p, w.facts, site).is_none() {
                shared.insert(format!("{row:?}"));
            }
        } else if let Some(older) = w.given.get(&(site.value as *const Expr)).filter(|_| !matches!(to, Some(Target::Loop(_)))) {
            shared.extend(older.iter().cloned());
        } else if let Some(&Target::Loop(n)) = to {
            shared.extend(w.mixed(site.value, keep[n]).unwrap_or_default());
        }
        if let Some(key) = site.key {
            aliases(key, &k.born, &mut shared);
        }
    }
    // a loop that calls a function storing into older data (`Keep::calls`) cannot borrow the arena of the caller
    // (`Keep::over`). It frees what it replaces all the same: such a function stores only new values there (`dyn_ok`)
    let calls: HashSet<usize> = w.sites.iter().filter(|s| s.call.is_some_and(|c| k.calls.contains_key(&c))).flat_map(|s| s.around.iter().filter_map(|l| k.loops.get(l).copied())).collect();
    let before = |t: usize| move |v: usize| !w.decl.get(&v).is_some_and(|d| d.contains(&keep[t]));
    for site in &w.sites {
        // only in a loop of this function
        let Some(&(Target::Loop(t) | Target::OuterOr(t))) = k.stores.get(&site.stmt) else { continue };
        if site.push.is_some() || site.text || site.once_in(&k.loops, t) {
            continue;
        }
        let Some((l, op)) = site.place else { continue };
        let ty = p.place(l);
        // a str variable keeps one buffer (`texts`), and other variables change only by `=`
        if matches!(l.k, EK::Var(..)) && (k.texts.contains(&site.root.unwrap_or(usize::MAX)) || *ty == Ty::Str || op.is_some()) {
            continue;
        }
        if op.is_some() && *ty != Ty::Str {
            continue;
        }
        if let (EK::Field(x, ..) | EK::Index(x, _), false) = (&l.k, scalar(ty)) {
            if !from.only_place(x, &gone(p, ty, &shared), &before(t)) {
                continue;
            }
        }
        let map = matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
        let sh = if map && (ty.is_128() || p.is_value(ty)) {
            boxed(p, ty)
        } else if let Some(row) = refill(p, w.facts, site) {
            let (sh, rest) = refill_shapes(p, ty, row, &shared);
            if !sh.is_empty() && !rest.is_empty() {
                k.rest.insert(site.stmt, rest);
            }
            sh
        } else {
            shape(p, ty, &shared)
        };
        if !sh.is_empty() {
            k.reuse.insert(t);
            k.drops.insert(site.stmt, sh);
        }
    }
    // What `pop` and `remove` take out has no place any more, so it is like a replaced value; a store of it into
    // other data made its type a shared one above.
    // But what moves to one other place, directly or through a variable (`born`), still has one, and is not freed here.
    let mut moved = HashSet::new();
    for site in &w.sites {
        if site.call.is_none() && w.target(site, keep, own, k.takes).is_some() {
            moves(site.value, &mut moved);
        }
    }
    for site in &w.takes {
        let conditional = w.conditional.get(&(site.value as *const Expr)).filter(|(_, v)| k.born.contains(v));
        if moved.contains(&(site.value as *const Expr)) && conditional.is_none() {
            continue;
        }
        let (Some(to @ (Target::Loop(t) | Target::OuterOr(t))), Some((ty, key))) = (w.target(site, keep, own, k.takes), taken(site.value)) else { continue };
        let mut out = gone(p, ty, &shared);
        if key {
            out.insert(format!("{:?}", Ty::Str));
        }
        if site.into.is_some_and(|x| !from.only_place(x, &out, &before(t))) {
            continue;
        }
        let map = matches!(&site.value.k, EK::Call(_, _, a, _) if matches!(a[0].ty, Ty::Map(..)));
        let sh = match p.is_value(ty) || ty.is_128() {
            true if map => boxed(p, ty),
            true => vec![],
            false => shape(p, ty, &shared),
        };
        if !sh.is_empty() || key {
            k.reuse.insert(t);
            if let Some(&(branch, v)) = conditional {
                k.discard.insert(branch, (v, to, sh));
            } else {
                k.outs.insert(site.value, (to, sh));
            }
        }
    }
    // every store of such a loop into the arena of the caller, also one that frees nothing, must find the lists there
    k.over = k.stores.values().chain(k.pushes.values()).chain(k.outs.values().map(|o| &o.0)).chain(k.discard.values().map(|d| &d.1)).filter_map(|t| match t {
        Target::OuterOr(n) if k.reuse.contains(n) && !calls.contains(n) => Some(*n),
        _ => None,
    }).collect();
    shared
}

/// What a `pop` or `remove` takes out: the type of the value, and whether a str key goes with it
fn taken(e: &Expr) -> Option<(&Ty, bool)> {
    let EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) = &e.k else { return None };
    match &a[0].ty {
        Ty::Arr(t) => Some((t, false)),
        Ty::Map(k, t) => Some((t, **k == Ty::Str)),
        _ => None,
    }
}

/// A value taken out of an array
fn takes(e: &Expr) -> bool {
    matches!(&e.k, EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) if matches!(a[0].ty, Ty::Arr(_)))
}
/// The values taken out of an array that storing `e` puts into another place: those that `aliases` passes over
fn moves(e: &Expr, v: &mut HashSet<*const Expr>) {
    match &e.k {
        EK::Struct(_, a) => a.iter().for_each(|i| moves(&i.val, v)),
        EK::Array(a) | EK::Variant(_, _, a) => a.iter().for_each(|x| moves(x, v)),
        EK::Map(a) => a.iter().for_each(|(x, y)| {
            moves(x, v);
            moves(y, v)
        }),
        _ if takes(e) && e.ty != Ty::Str && e.ty != Ty::Obj && !e.ty.counted() => {
            v.insert(e);
        }
        _ => {}
    }
}

/// Can a store into `p` free the value it replaces?
fn replaced(prog: &Prog, p: &Expr, op: Option<Op>, text: bool) -> bool {
    let boxed = matches!(&p.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..))) && (prog.is_value(&p.ty) || p.ty.is_128());
    let heap = boxed || p.ty.counted() || matches!(p.ty, Ty::Str | Ty::Obj | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && !prog.is_value(&p.ty);
    heap && !text && match p.k {
        EK::Var(..) => op.is_none() && p.ty != Ty::Str,
        _ => op.is_none() || p.ty == Ty::Str,
    }
}

/// Adds the types of values read from older data that a stored value holds: such a value then has two places.
/// Texts are copied (`Keep::reuse`) and objects get a reference of their own, so they never count.
fn aliases(e: &Expr, born: &HashSet<usize>, shared: &mut HashSet<String>) {
    match &e.k {
        EK::Struct(_, v) => v.iter().for_each(|i| aliases(&i.val, born, shared)),
        EK::Array(v) | EK::Variant(_, _, v) | EK::Closure(_, v) => v.iter().for_each(|x| aliases(x, born, shared)),
        EK::Func(_) => {}
        EK::Map(v) => v.iter().for_each(|(a, b)| {
            aliases(a, born, shared);
            aliases(b, born, shared)
        }),
        EK::Var(_, v) if born.contains(v) => {}
        _ if takes(e) => {} // see `moves`
        // texts are copied, objects and handles get a reference of their own (tn_keep_obj): none is shared
        _ if e.ty != Ty::Str && e.ty != Ty::Obj && !e.ty.counted() && !scalar(&e.ty) => {
            shared.insert(format!("{:?}", e.ty));
        }
        _ => {}
    }
}

/// `copy(a)`, `filter(a, f)` or a part of an array of arrays, structs, enums or options: the new array alone is new, its items
/// are those of a. Gives a and the type of the items.
fn shallow_copy(e: &Expr) -> Option<(&Expr, &Ty)> {
    let EK::Call(_, _, a, Callee::Builtin(b)) = &e.k else { return None };
    let Ty::Arr(row) = &e.ty else { return None };
    let good = match b {
        B::Copy | B::Filter | B::Slice => matches!(&**row, Ty::Arr(_) | Ty::Struct(_) | Ty::Enum(_, 0)) && a[0].ty == e.ty,
        _ => false,
    };
    // a copy of a copy has the items of the first one
    good.then(|| (shallow_copy(&a[0]).map_or(&a[0], |x| x.0), &**row))
}
/// An array that is new, but not its items: `copy(a)` and such (`shallow_copy`), `map(ids, i => w.units[i])`, `map(a, x => x.kid)`.
/// Gives the place that they come from, whether they are (in) the items of it, and their type.
fn gathered(e: &Expr) -> Option<(&Expr, bool, &Ty)> {
    fn start(e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, v) => Some(*v),
            EK::Field(x, ..) | EK::Index(x, _) => start(x),
            _ => None,
        }
    }
    if let Some((a, row)) = shallow_copy(e) {
        return Some((a, true, row));
    }
    let (EK::Call(_, _, a, Callee::Builtin(B::Map)), Ty::Arr(row)) = (&e.k, &e.ty) else { return None };
    let (Ty::Arr(_), EK::Fun(params, x)) = (&a[0].ty, &a[1].k) else { return None };
    let v = start(x).filter(|_| x.ty == **row && matches!(**row, Ty::Arr(_) | Ty::Struct(_) | Ty::Enum(_, 0)))?;
    Some(if params.iter().any(|p| p.2 == v) { (&a[0], true, row) } else { (x, false, row) })
}
/// `w.items = filter(w.items, f)`: the type of the items
fn refilled(l: &Expr, op: Option<Op>, r: &Expr) -> Option<String> {
    let (from, row) = shallow_copy(r)?;
    (op.is_none() && !matches!(l.k, EK::Var(..)) && same_place(l, from)).then(|| format!("{row:?}"))
}
/// The same place, when none of its variables is set in between
fn same_place(a: &Expr, b: &Expr) -> bool {
    match (&a.k, &b.k) {
        (EK::Var(_, x), EK::Var(_, y)) => x == y,
        (EK::Field(x, _, _, i), EK::Field(y, _, _, j)) => i == j && x.ty == y.ty && same_place(x, y),
        (EK::Index(x, i), EK::Index(y, j)) => matches!(x.ty, Ty::Arr(_)) && same_place(x, y) && match (&i.k, &j.k) {
            (EK::Int(i), EK::Int(j)) => i == j,
            _ => var(i).is_some() && var(i) == var(j),
        },
        _ => false,
    }
}
/// The stores of a function that put items of an array into the same array: `w.items = filter(w.items, f)`,
/// `w.items[n] = w.items[i]`, also through `let x = w.items[i]` or `for x in w.items`; with the type of the item. The item is as old as the array says, so it may stay there whatever arena the array is in: a function
/// that stores into the data of its parameters may do so. It may have two places then (`Seconds::refills`).
/// Nothing may put another array there in between (`moved_on`): `let x = t.items[0]`, `t.items = w.items`, `t.items[1] = x`.
fn within(p: &Prog, f: &Func) -> HashMap<*const Stmt, String> {
    fn lets<'a>(b: &'a [Stmt], out: &mut HashMap<usize, Option<(&'a Expr, bool)>>) {
        for s in b {
            let of = match &s.k {
                SK::Let(.., e, v) => Some((*v, e, false)),
                SK::Each(_, _, e, _, v) => Some((*v, e, true)),
                _ => None,
            };
            if let Some((v, e, each)) = of {
                out.entry(v).and_modify(|x| *x = None).or_insert(Some((e, each)));
            }
            blocks(s).into_iter().for_each(|b| lets(b, out));
        }
    }
    fn stores<'a>(b: &'a [Stmt], out: &mut Vec<(&'a Stmt, &'a Expr, &'a Expr)>) {
        for s in b {
            if let SK::Assign(l, None, r) = &s.k {
                if !matches!(l.k, EK::Var(..)) { out.push((s, l, r)); }
            }
            blocks(s).into_iter().for_each(|b| stores(b, out));
        }
    }
    let mut out = HashMap::new();
    let mut all = vec![];
    stores(&f.body, &mut all);
    all.retain(|(_, l, r)| match &l.k {
        EK::Index(a, _) if matches!(a.ty, Ty::Arr(_)) => matches!(r.ty, Ty::Arr(_) | Ty::Struct(_)),
        _ => shallow_copy(r).is_some(),
    });
    if all.is_empty() || f.name.contains(" parallel ") {
        return out;
    }
    let (mut set, mut made) = (HashSet::new(), HashMap::new());
    set_later(&f.body, &mut set);
    lets(&f.body, &mut made);
    let fixed = |v: usize| !set.contains(&v) && (v < f.nparams || !matches!(made.get(&v), Some(None)));
    let stays = |e: &Expr| {
        let mut n = HashMap::new();
        count(e, &mut n);
        n.into_keys().all(fixed)
    };
    let from = |e: &'_ Expr| -> Option<*const Expr> {
        match &e.k {
            EK::Index(a, _) if matches!(a.ty, Ty::Arr(_)) => Some(&**a),
            _ => None,
        }
    };
    for (s, l, r) in all {
        if let Some(t) = refilled(l, None, r) {
            if !moved_on(p, l, exprs(s).into_iter().map(|x| x.0), &[]) {
                out.insert(s as *const Stmt, t);
            }
            continue;
        }
        let EK::Index(a, _) = &l.k else { continue };
        let source = match var(r) {
            Some(v) if fixed(v) => match made.get(&v) {
                Some(Some((e, true))) => Some(*e as *const Expr),
                Some(Some((e, false))) => from(e),
                _ => None,
            },
            Some(_) => None,
            None => from(r),
        };
        let on = || {
            let own = exprs(s).into_iter().map(|x| x.0);
            let Some(v) = var(r) else { return moved_on(p, a, own, &[]) };
            // from the `let`, `let x = t.items[pick(t)]`, to the store, which is in one of the statements after it, or the whole loop
            let Some((after, each)) = since(&f.body, v) else { return true };
            let Some(n) = after.iter().position(|x| inside(x, s)) else { return true };
            if !each && std::ptr::eq(&after[n], s) { moved_on(p, a, own, &after[..n]) } else { moved_on(p, a, own, if each { after } else { &after[..=n] }) }
        };
        if source.is_some_and(|x| same_place(a, unsafe { &*x })) && stays(a) && !on() {
            out.insert(s as *const Stmt, format!("{:?}", r.ty));
        }
    }
    out
}

/// The `let` of variable v and the statements after it in its block, or the body of the `for v in`, and whether it is that
fn since(b: &[Stmt], v: usize) -> Option<(&[Stmt], bool)> {
    b.iter().enumerate().find_map(|(i, s)| match &s.k {
        SK::Let(.., x) if *x == v => Some((&b[i..], false)),
        SK::Each(.., b, x) if *x == v => Some((&b[..], true)),
        _ => blocks(s).into_iter().find_map(|b| since(b, v)),
    })
}
fn inside(s: &Stmt, x: &Stmt) -> bool {
    std::ptr::eq(s, x) || blocks(s).into_iter().flatten().any(|s| inside(s, x))
}
/// May these expressions, or the statements `b`, put another array at the place `a`, `w.rows[i].items`? A store, a `pop`, a
/// `sort` of any value whose type is one of those on the way there may, also in a function that they call. The variable at
/// the start stays the same (`within`).
fn moved_on<'a>(p: &'a Prog, a: &'a Expr, e: impl Iterator<Item = &'a Expr>, b: &'a [Stmt]) -> bool {
    struct Way<'a> {
        p: &'a Prog,
        types: Vec<&'a Ty>,
        seen: HashSet<usize>,
    }
    impl<'a> Way<'a> {
        fn block(&mut self, b: &'a [Stmt]) -> bool {
            b.iter().any(|s| {
                matches!(&s.k, SK::Conc(_))
                    || matches!(&s.k, SK::Assign(l, ..) if !matches!(l.k, EK::Var(..)) && self.types.contains(&&l.ty))
                    || exprs(s).into_iter().any(|(e, _)| self.expr(e))
                    || blocks(s).into_iter().any(|b| self.block(b))
            })
        }
        fn expr(&mut self, e: &'a Expr) -> bool {
            let changes = match &e.k {
                EK::Call(_, _, _, Callee::User(g)) | EK::Func(g) | EK::Closure(g, _) => {
                    let p = self.p;
                    self.seen.insert(*g) && p.funcs.get(*g).is_none_or(|g| g.ext.is_some() || self.block(&g.body))
                }
                EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove | B::Insert | B::Sort | B::SortBy | B::Reverse | B::Delete)) => match &a[0].ty {
                    Ty::Arr(t) | Ty::Map(_, t) => self.types.contains(&&**t),
                    _ => true,
                },
                EK::Call(_, _, _, Callee::Builtin(B::Conc)) | EK::CallFn(..) => true,
                EK::Call(_, _, _, c) => !matches!(c, Callee::Builtin(_)),
                _ => false,
            };
            let mut v = vec![];
            parts(e, &mut |x| v.push(x));
            // a match in an expression: `parts` gives the expressions of its statements, but not the stores
            changes || matches!(&e.k, EK::Match(m) if m.arms.iter().any(|a| self.block(&a.body))) || v.into_iter().any(|x| self.expr(x))
        }
    }
    let mut way = Way { p, types: vec![], seen: HashSet::new() };
    let mut at = a;
    while let EK::Field(x, ..) | EK::Index(x, _) = &at.k {
        way.types.push(&at.ty);
        at = x;
    }
    !way.types.is_empty() && (e.into_iter().any(|e| way.expr(e)) || way.block(b))
}

/// Kinds of shapes, as in tn_drop_v of src/runtime.c
const STR: i32 = 1;
const ARR: i32 = 2;
const STRUCT: i32 = 3;
const MAP: i32 = 4;
const ENUM: i32 = 5;
const BOX: i32 = 6;
const OBJ: i32 = 7;
const HANDLE: i32 = 8;

/// What `tn_drop_in` of the runtime frees of a value of type `t`, and where the pointers in it are: a list of
/// numbers that starts with 0, then the shape of `t` at index 1; a part of the value refers to its own shape by
/// index (0 for nothing to do), so a type that holds itself needs no more room. Empty when nothing is freed.
/// - str: STR (4 bytes of length, the text)
/// - array: ARR, item size, shape of an item (items that are pointers), its kind when the program deletes such arrays, else -1
/// - struct: STRUCT, size, number of pointer fields, offset and shape of each, then its kind as for an array
/// - map: MAP, 1 for str keys else 0, shape of a value, size of the box of a value (0: none)
/// - enum with values: ENUM, number of variants, index of each variant: size, number of pointer values, offset
///   and shape of each
/// - box of a map value: BOX, size
/// - objc.id: OBJ (the reference that the loop kept is given back)
/// - task, channel, mutex, atomic, atomics, ring: HANDLE (the same)
/// Types in `shared` are never freed, nor what they hold.
/// Neither are types that a `delete` of the program frees (src/delete.rs): an old reference may be left, and their
/// places are only for the same type.
pub fn shape(p: &Prog, t: &Ty, shared: &HashSet<String>) -> Vec<i32> {
    shaped(p, t, shared, false)
}
/// The shape of a value that moves (`Keep::made`): with all its parts
fn moved(p: &Prog, t: &Ty, shared: &HashSet<String>) -> Vec<i32> {
    shaped(p, t, shared, true)
}
fn shaped(p: &Prog, t: &Ty, shared: &HashSet<String>, moves: bool) -> Vec<i32> {
    let mut s = Shape { p, shared, moves, v: vec![0], at: HashMap::new() };
    if s.node(t) == 0 {
        return vec![];
    }
    s.v
}
/// The shape of a box of a map value (a value struct or a 128-bit number)
fn boxed(p: &Prog, t: &Ty) -> Vec<i32> {
    vec![0, BOX, box_size(p, t) as i32]
}
pub fn box_size(p: &Prog, t: &Ty) -> i64 {
    match (p.value(t), p.venum(t)) {
        (Some(s), _) => p.structs[s].vat.size.max(8),
        (_, Some(e)) => p.enums[e].vat.size.max(8),
        _ => 16,
    }
}
struct Shape<'a> {
    p: &'a Prog,
    shared: &'a HashSet<String>,
    moves: bool,
    v: Vec<i32>,
    at: HashMap<String, i32>,
}
impl Shape<'_> {
    /// Is a `t` a pointer to memory that a keep loop may have made?
    fn heap(&self, t: &Ty) -> bool {
        match t {
            Ty::Str | Ty::Obj | Ty::Arr(_) | Ty::Map(..) => true,
            Ty::Handle(..) => t.counted(),
            Ty::Struct(_) => !self.p.is_value(t),
            Ty::Enum(_, 0) => !self.p.is_value(t),
            _ => false,
        }
    }
    fn size(&self, t: &Ty) -> i64 {
        match (self.p.value(t), self.p.venum(t)) {
            (Some(s), _) => self.p.structs[s].vat.size,
            (_, Some(e)) => self.p.enums[e].vat.size,
            _ => t.size(),
        }
    }
    fn node(&mut self, t: &Ty) -> i32 {
        let deleted = |t: &Ty| self.p.deletes(t) || matches!(t, Ty::Enum(e, 0) if self.p.boxed_in(*e, 0));
        if !self.heap(t) || !self.moves && deleted(t) {
            return 0;
        }
        let key = format!("{t:?}");
        if self.shared.contains(&key) {
            return 0;
        }
        if let Some(i) = self.at.get(&key) {
            return *i;
        }
        let i = self.v.len() as i32;
        self.at.insert(key, i);
        match t {
            Ty::Str => self.v.push(STR),
            Ty::Obj => self.v.push(OBJ),
            Ty::Handle(..) => self.v.push(HANDLE),
            Ty::Arr(x) => {
                self.v.extend([ARR, self.size(x) as i32, 0, self.p.deletes_data(t).map_or(-1, |k| k as i32)]);
                let c = self.node(x);
                self.v[i as usize + 2] = c;
            }
            Ty::Map(k, x) => {
                let boxed = x.is_128() || self.p.is_value(x);
                self.v.extend([MAP, (**k == Ty::Str) as i32, 0, if boxed { box_size(self.p, x) as i32 } else { 0 }]);
                // the text keys go too: `str` is one of the types that are freed, so what holds a text (`keys(m)`) counts
                if **k == Ty::Str && self.node(k) == 0 && !self.moves {
                    self.v[i as usize + 1] = 0;
                }
                if !boxed {
                    let c = self.node(x);
                    self.v[i as usize + 2] = c;
                }
            }
            Ty::Struct(s) => {
                let st = &self.p.structs[*s];
                let f: Vec<(i32, Ty)> = (0..st.tys.len()).filter(|j| self.heap(&st.tys[*j])).map(|j| (st.vat.off[j], st.tys[j].clone())).collect();
                self.v.extend([STRUCT, st.vat.size.max(8) as i32, f.len() as i32]);
                self.fields(&f, Some(if st.del { *s as i32 } else { -1 }));
            }
            Ty::Enum(e, _) => {
                let vs = &self.p.enums[*e].variants;
                self.v.extend([ENUM, vs.len() as i32]);
                let start = self.v.len();
                self.v.extend(vs.iter().map(|_| 0));
                for (k, var) in vs.iter().enumerate() {
                    self.v[start + k] = self.v.len() as i32;
                    let f: Vec<(i32, Ty)> = (0..var.tys.len()).filter(|j| self.heap(&var.tys[*j])).map(|j| (var.vat.off[j], var.tys[j].clone())).collect();
                    self.v.extend([var.vat.size as i32, f.len() as i32]);
                    self.fields(&f, None);
                }
            }
            _ => unreachable!(),
        }
        i
    }
    /// Offsets and shapes of pointer fields: room first, as a part may refer back to this shape
    fn fields(&mut self, f: &[(i32, Ty)], kind: Option<i32>) {
        let at = self.v.len();
        for (o, _) in f {
            self.v.extend([*o, 0]);
        }
        self.v.extend(kind);
        for (j, (_, t)) in f.iter().enumerate() {
            let c = self.node(t);
            self.v[at + 2 * j + 1] = c;
        }
    }
}

/// The block that `s` stands in: b, or a branch of an `if` or `match` in it
fn block_of(b: &[Stmt], s: *const Stmt) -> Option<&[Stmt]> {
    if b.iter().any(|x| std::ptr::eq(x, s)) { return Some(b); }
    b.iter().find_map(|x| match &x.k {
        SK::If(_, yes, no) => block_of(yes, s).or_else(|| block_of(no, s)),
        SK::Match(m) => m.arms.iter().find_map(|a| block_of(&a.body, s)),
        _ => None,
    })
}

impl Site<'_> {
    /// Does the store run at most once per run of keep loop `t`? Then freeing what it replaces gains nothing.
    fn once_in(&self, loops: &HashMap<*const Stmt, usize>, t: usize) -> bool {
        match self.once {
            Some(true) => true,
            Some(false) => self.around.last().is_some_and(|l| loops.get(l) == Some(&t)),
            None => false,
        }
    }
}

impl<'a> Walk<'a> {
    fn block(&mut self, b: &'a [Stmt], around: &mut Vec<*const Stmt>) {
        let n = self.sites.len();
        for s in b {
            self.stmt(s, around);
        }
        // Some(true): leaves the function, Some(false): leaves the innermost loop
        let leaves = b.iter().find_map(|s| match s.k {
            SK::Return(_) => Some(true),
            SK::Break => Some(false),
            _ => None,
        });
        for site in &mut self.sites[n..] {
            if site.once.is_none() && site.around.len() == around.len() && b.iter().any(|s| std::ptr::eq(s, site.stmt)) {
                site.once = leaves;
            }
        }
    }
    fn stmt(&mut self, s: &'a Stmt, around: &mut Vec<*const Stmt>) {
        for v in declares(s) {
            if self.decl.insert(v, around.clone()).is_some() {
                self.twice.insert(v);
            }
        }
        // `for x in split(..)` makes each x in its round (tn_split_next): x is young there, like a `let` in the body
        if let SK::Each(_, _, a, _, id) = &s.k {
            if lazy_split(a) {
                self.decl.insert(*id, [around.as_slice(), &[s as *const Stmt]].concat());
            } else if matches!(a.ty, Ty::Arr(_) | Ty::Map(..)) {
                self.items.insert(*id, a); // any other value could make its items in the round
            }
        }
        if let Some(m) = match_of(s) {
            self.binds.extend(m.arms.iter().flat_map(|a| &a.binds).map(|b| (b.1, &m.on)));
        }
        if let SK::Return(v) = &s.k {
            self.returns.push((s, around.clone(), v.as_ref()));
        }
        let cond = matches!(s.k, SK::While(..)).then_some(s as *const Stmt); // a while condition runs in each round
        let inner: Vec<_> = around.iter().copied().chain(cond).collect();
        for (e, _) in exprs(s) {
            self.take(e, s, around);
            self.hidden(e, &inner);
        }
        match &s.k {
            SK::Let(_, _, _, changes, _, e, id) if !changes || !self.set.contains(id) && !scalar(&e.ty) && !self.p.is_value(&e.ty) => {
                self.lets.push((s, *id, e, around.clone()));
                self.names.push((*id, e));
            }
            SK::Let(.., e, id) => self.sets.entry(*id).or_default().push(e),
            SK::Assign(l, op, r) => {
                if let EK::Var(_, id) = &l.k {
                    self.sets.entry(*id).or_default().push(r);
                }
                let text = op.is_none() && l.ty == Ty::Str && matches!(l.k, EK::Var(..));
                let (root, whole, key, boxed) = match &l.k {
                    EK::Var(_, id) => (Some(*id), true, None, false),
                    EK::Index(x, k) if matches!(x.ty, Ty::Map(..)) => (var(x), false, Some(&**k), l.ty.is_128()),
                    EK::Field(x, ..) | EK::Index(x, _) => (var(x), false, None, false),
                    _ => (None, false, None, false),
                };
                let map = key.is_some();
                if !scalar(&l.ty) || map {
                    self.sites.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], lent: vec![], around: around.clone(), root, whole, into: Some(l), value: r, key, boxed, text, place: Some((l, *op)) });
                }
            }
            SK::Expr(e) => {
                if let Some((a, v)) = pushed(e) {
                    self.sites.push(Site { stmt: s, once: None, push: Some(e), call: None, args: vec![], lent: vec![], around: around.clone(), root: var(a), whole: false, into: Some(a), value: v, key: None, boxed: false, text: false, place: None });
                }
            }
            _ => {}
        }
        // calls that may store into older data; a while condition runs in each round
        let inside_cond = matches!(s.k, SK::While(..));
        let asks = if self.facts.asks[self.me] { exprs(s) } else { vec![] };
        for (e, _) in asks {
            if inside_cond {
                around.push(s);
            }
            self.calls(s, e, around);
            if inside_cond {
                around.pop();
            }
        }
        if let SK::While(_, body) | SK::For(.., body, _) | SK::Each(.., body, _) = &s.k {
            if !body.is_empty() {
                self.body.insert(s, crate::links::name(body));
            }
            around.push(s);
            self.block(body, around);
            around.pop();
            return;
        }
        for b in blocks(s) {
            self.block(b, around);
        }
    }
    /// The names in a match inside an expression are of the round, like a `let` in the body: `any(q, x => stash(w, x))` of a
    /// stream gives new items to stash. A pattern takes its names out of the value that it looks at
    fn hidden(&mut self, e: &'a Expr, around: &[*const Stmt]) {
        if let EK::Match(m) = &e.k {
            let binds: Vec<_> = m.arms.iter().flat_map(|a| &a.binds).map(|b| b.1).collect();
            self.binds.extend(binds.iter().map(|v| (*v, &m.on)));
            for v in binds.into_iter().chain(declared(m)) {
                if self.decl.insert(v, around.to_vec()).is_some() {
                    self.twice.insert(v);
                }
            }
        }
        parts(e, &mut |x| self.hidden(x, around));
    }
    fn calls(&mut self, s: &'a Stmt, e: &'a Expr, around: &[*const Stmt]) {
        if let EK::Call(_, _, a, Callee::User(f)) = &e.k {
            if self.facts.pkeep[*f] {
                let sum = &self.facts.links.sums[*f];
                // the arguments it stores into; none when it also stores somewhere else
                let args = a.iter().zip(&sum.writes).filter(|(_, w)| **w && !sum.wild).map(|(x, _)| x).collect();
                let lent = self.facts.lent[*f].params.iter().map(|k| &a[*k]).collect();
                self.sites.push(Site { stmt: s, once: None, push: None, call: Some(e), args, lent, around: around.to_vec(), root: None, whole: false, into: None, value: e, key: None, boxed: false, text: false, place: None });
            }
        }
        match &e.k {
            // `sum(rows, row => stash(w, row))`: row is as old as rows, and no other parameter of an inline function is old
            EK::Call(_, _, a, Callee::Builtin(_)) => {
                if let ([a, .., Expr { k: EK::Fun(v, _), .. }], Ty::Arr(_)) = (&a[..], a.first().map_or(&Ty::Void, |x| &x.ty)) {
                    if let [x] = &v[..] { self.items.insert(x.2, a); }
                }
            }
            EK::Fun(v, _) => v.iter().for_each(|x| { self.decl.entry(x.2).or_insert_with(|| around.to_vec()); }),
            _ => {}
        }
        parts(e, &mut |x| self.calls(s, x, around));
    }
    /// The arena that takes the stores of a site: the saved arena of a keep loop (an index into `keep`), or the
    /// caller's in a function that `takes` one
    fn target(&self, site: &Site, keep: &[*const Stmt], own: &Ids, takes: bool) -> Option<Target> {
        let ks: Vec<usize> = site.around.iter().filter_map(|l| keep.iter().position(|k| k == l)).collect();
        // b of `born_outer`, and every store into its data: they go where b is. When the caller gave no arena, that is
        // below the keep loops around the store
        if site.root.is_some_and(|v| self.outer.contains(&v)) {
            return takes.then_some(ks.first().map_or(Target::Outer, |k| Target::OuterOr(*k)));
        }
        let level_of = |v: usize| self.decl.get(&v).map_or(0, |d| d.iter().filter(|l| keep.contains(l)).count());
        // how many keep loops are around the data the site stores into, and whether that data may be older than
        // the function
        // The function may store into anything that its arguments reach, and a struct made in this round may hold an
        // array from before the loop: links.rs knows the oldest data there.
        let level_at = |x: &Expr| self.facts.links.around(self.me, x).map(|a| {
            let a: Vec<_> = a.collect();
            keep.iter().filter(|k| self.body.get(k).is_some_and(|b| a.contains(b))).count()
        });
        let (level, outer) = if site.call.is_some() {
            match site.args.iter().map(|x| level_at(x)).collect::<Option<Vec<usize>>>().and_then(|v| v.into_iter().min()) {
                Some(l) => (l, false),
                None => (0, true),
            }
        } else {
            match site.root {
                Some(v) if site.whole || own.contains(&v) => (level_of(v), false),
                _ => site.into.and_then(level_at).map_or((0, true), |l| (l, false)),
            }
        };
        match ks.get(level) {
            Some(k) if level == 0 && outer && takes => Some(Target::OuterOr(*k)),
            Some(k) => Some(Target::Loop(*k)),
            None if outer && takes => Some(Target::Outer),
            None => None,
        }
    }
    /// Variable `v` counts as made outside of all loops but these
    fn moves(&mut self, v: usize, level: Vec<*const Stmt>) {
        self.decl.insert(v, level);
        self.known.borrow_mut().clear();
        self.copies.borrow_mut().clear();
    }
    /// `let b = array(n, 0)`, then `slots[k] = b`: the value of b is made where that store keeps its data, so that the
    /// round may end. From there on b counts as older data: as old as what the store goes into. Only where all of this
    /// shows at the place itself:
    /// - the `let`, the only one of b, and after it the store stand in the same block: the body of the loop or a branch of an
    ///   `if` or `match` in it, and not in a part of parallel code
    /// - the value is a literal, made by a call (`made`) or taken out of older data (`let b = pop(a)`)
    /// - apart from the store b is only used in the ways of `only_used`
    /// A new way to use a variable is not in that list, so it makes the loop free nothing.
    /// `born` for the body of a function that stores into the data of its parameters, (`born_lets`):
    /// b is made in the caller's arena (`tn_ks`) when the store goes there, and is then as old as that data, so that
    /// the function may free what the store replaces (`kdrops`).
    fn born_outer(&mut self, f: &'a Func, own: &Ids) {
        // `b.item = t` goes where b is: t is looked at again once b is known, in whatever order the two stand
        let lets = born_lets(self.p, self.facts.values(), f);
        loop {
            let before = self.outer.len();
            for &(v, s, at) in &lets {
                let Some(site) = self.sites.iter().find(|s| std::ptr::eq(s.stmt, at)) else { continue };
                if self.outer.contains(&v) || site.call.is_some() || site.boxed || site.key.is_some() || self.target(site, &[], own, true) != Some(Target::Outer) {
                    continue;
                }
                let SK::Let(.., e, _) = &s.k else { continue };
                let around = site.around.clone();
                self.moves(v, vec![]);
                self.born.insert(v);
                self.outer.insert(v);
                self.sites.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], lent: vec![], around, root: Some(v), whole: true, into: None, value: e, key: None, boxed: false, text: false, place: None });
            }
            if self.outer.len() == before {
                break;
            }
        }
    }
    fn born(&mut self, f: &Func, own: &Ids, loops: &[Could<'a>]) {
        if f.name.contains(" parallel ") {
            return;
        }
        let mut lets = std::mem::take(&mut self.lets);
        loop {
            let mut branch = None;
            let found = lets.iter().position(|(s, v, e, around)| {
                let heap = matches!(e.ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && !plain(&e.ty, self.facts.values());
                let literal = match &e.k {
                    EK::Struct(..) | EK::Array(_) => true,
                    EK::Variant(_, _, a) => !a.is_empty(),
                    EK::Map(m) => m.is_empty(),
                    _ => false,
                };
                // `let c = filter(w.units, f)`, `push(c, unit(i))`, `w.units = c`: a new array of older items
                let copy = gathered(e).is_some() && around.iter().all(|l| self.around(e, *l, 0).is_some());
                if around.is_empty() || self.twice.contains(v) || !heap || !(literal || takes(e) || copy || self.made(e)) || f.locals.get(*v) != Some(&e.ty) {
                    return false;
                }
                let mut at = self.sites.iter().filter(|s| stores(s.value, *v));
                let Some(site) = at.next() else { return false };
                let Some(body) = loops.iter().find(|l| Some(&l.0) == around.last()).and_then(|l| block_of(l.2, *s)) else { return false };
                let place = |x: &Stmt| body.iter().position(|y| std::ptr::eq(x, y));
                let order = place(s).zip(body.iter().position(|y| std::ptr::eq(site.stmt, y)));
                if at.next().is_some() || !stores_once(site.value, *v, self.facts.values()) || !only_used(&f.body, *v, &[site.stmt], self.facts.values(), copy) {
                    return false;
                }
                if called(site.value, self.facts.values()) && ends(self.p, self.facts.values(), f, site.value) { return false; }
                if order.is_some_and(|(a, b)| a < b) { return true; }
                // let x = pop(a); if cond { push(b, x) }. Keep the evaluation order. Only
                // this push can see x. When skipped, its false arm drops x instead.
                if !takes(e) || site.push.is_none() || var(site.value) != Some(*v) { return false; }
                let Some(next) = place(s).and_then(|i| body.get(i + 1)) else { return false };
                let SK::If(_, yes, no) = &next.k else { return false };
                if !no.is_empty() || yes.len() != 1 || !std::ptr::eq(site.stmt, &yes[0]) { return false; }
                let mut n = HashMap::new();
                reads(body, &mut n);
                if n.get(v) != Some(&1) { return false; }
                branch = Some(next as *const Stmt);
                true
            });
            let Some(i) = found else { break };
            let (s, v, e, around) = lets.remove(i);
            if let Some(b) = branch { self.conditional.insert(e, (b, v)); }
            // what the stores of this function are asked for elsewhere must hold with b as older data: stop, do not guess
            let sure = loops.iter().filter(|l| around.contains(&l.0)).all(|(_, c, b, _)| self.facts.cleans_but_stores(*c, b, Some(v)).is_some_and(|t| t.iter().all(|a| self.sites.iter().any(|s| s.at() == *a))));
            assert!(sure, "src/own.rs: something stores into v{v} of `{}` that only_used does not know", f.name);
            let site = self.sites.iter().find(|s| stores(s.value, v)).unwrap();
            let level = match site.root {
                Some(r) if site.whole || own.contains(&r) || self.born.contains(&r) => self.decl.get(&r).cloned().unwrap_or_default(),
                _ => site.into.and_then(|x| self.facts.links.around(self.me, x)).map_or(vec![], |a| {
                    let a: Vec<_> = a.collect();
                    around.iter().copied().filter(|l| self.body.get(l).is_some_and(|b| a.contains(b))).collect()
                }),
            };
            self.moves(v, level);
            self.born.insert(v);
            self.sites.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], lent: vec![], around, root: Some(v), whole: true, into: None, value: e, key: None, boxed: false, text: false, place: None });
        }
    }
    /// Did this expression make all of its value, so that nothing else refers to it or to a part of it, and no two
    /// parts of it are the same data? (Texts may be shared: a kept text is copied.) Such a value can be moved
    /// (`tn_keep_made`). Literals only when a call in them makes a part; others are made in place.
    fn made(&self, e: &Expr) -> bool {
        self.moved.contains(&(e as *const Expr)) || self.new_value(e, 0) && movable(self.p, self.facts.values(), &e.ty)
    }
    /// What a call gives back when its function makes all of it (`links::Sum::new_result`), or a part of that which
    /// a `match` takes out (`?`)
    fn new_result(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Call(_, _, _, Callee::User(g)) => self.p.funcs[*g].ext.is_none() && self.facts.links.sums[*g].new_result(),
            EK::Match(m) => {
                self.new_result(&m.on)
                    && m.arms.iter().all(|a| {
                        (a.body.is_empty() || a.value.is_none()) && a.value.as_ref().is_none_or(|x| var(x).is_some_and(|v| a.binds.iter().any(|b| b.1 == v)))
                    })
            }
            _ => false,
        }
    }
    fn new_value(&self, e: &Expr, depth: usize) -> bool {
        new_value(self.p, self.facts.values(), e, depth)
    }
    /// Is a value stored from keep loop `l` safe in the arena below it? Also one that the round made (`made`).
    fn keepable(&self, e: &Expr, l: *const Stmt) -> bool {
        self.keeps_as_is(e, l) || self.made(e) || self.region_made(e, l) || shallow_copy(e).is_some_and(|(source, _)| self.old(source, l)) || self.mixed(e, l).is_some()
    }
    /// A literal with parts that a call made next to parts from before loop `l`, `Chase(units[i], path(m))`: the types of
    /// the older parts. The rest moves (`made`), and these parts stay where they are. So no part that moves may hold one
    /// of these types, and nothing frees them (`frees`).
    fn mixed(&self, e: &Expr, l: *const Stmt) -> Option<HashSet<String>> {
        fn go<'e>(w: &Walk, e: &'e Expr, l: *const Stmt, moves: &mut Vec<&'e Ty>, own: &mut Vec<String>, older: &mut HashSet<String>) -> bool {
            // the parts of a literal say more than its type: `Idle(3)` holds no unit
            if !matches!(e.k, EK::Struct(..) | EK::Array(_) | EK::Variant(..)) && w.new_value(e, 0) {
                moves.push(&e.ty);
                return true;
            }
            // `c ? Idle(3) : Chase(t, path(m))`, `x ?? y`: whichever it gives (see `keeps_as_is`)
            if let EK::Match(m) = &e.k {
                let known = |a: &Arm| a.body.is_empty() && (a.binds.is_empty() || w.old(&m.on, l));
                return m.arms.iter().all(|a| known(a) && a.value.as_ref().is_none_or(|x| go(w, x, l, moves, own, older)));
            }
            if let Some(found) = w.around(e, l, 0) {
                own.extend(found.own.iter().cloned());
                older.extend(found.older.iter().cloned());
                return true;
            }
            let mut part = |x| go(w, x, l, moves, own, older);
            let literal = match &e.k {
                EK::Struct(_, v) => v.iter().all(|i| part(&i.val)),
                EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(part),
                EK::Map(_) => false,
                _ => {
                    older.insert(format!("{:?}", e.ty));
                    return w.keeps_as_is(e, l);
                }
            };
            own.push(format!("{:?}", e.ty));
            literal
        }
        if let Some(found) = self.around(e, l, 0) {
            return Some(found.older.clone());
        }
        // `let near = around(w, u)`, `u.near = near`: nothing else has the array
        if let Some(v) = self.last.get(&(e as *const Expr)) {
            let made = self.names.iter().find(|(x, _)| x == v)?.1;
            let found = self.around(made, l, 0)?;
            let mut older = found.older.clone();
            for s in self.sites.iter().filter(|s| s.into.and_then(root) == Some(*v) && !s.whole) {
                if s.into.and_then(var) != Some(*v) || !self.keeps_as_is(s.value, l) {
                    return None;
                }
                // the array of `let c = filter(a, f)` is of the round, so a literal that goes into it is too, and would have to move
                // with it. (What a call gives counts as older: a literal goes into the arena of the loop.)
                if gathered(made).is_some() && !matches!(s.value.k, EK::Variant(_, _, ref v) if v.is_empty()) && !self.old(s.value, l) {
                    return None;
                }
                aliases(s.value, &HashSet::new(), &mut older);
                // `aliases` passes over what `pop` takes out, which was there too
                if takes(s.value) {
                    older.insert(format!("{:?}", s.value.ty));
                }
            }
            return found.own.is_disjoint(&older).then_some(older);
        }
        // `let t = nearest(w, u)`, `u.target = t`: what moves is a copy, which nobody can tell from an enum that never changes
        if let (EK::Var(..), Ty::Enum(_, 0)) = (&e.k, &e.ty) {
            let mut older = HashSet::new();
            let ok = self.copied(e, l, 0, &mut older) && !older.contains(&format!("{:?}", e.ty)) && movable(self.p, self.facts.values(), &e.ty);
            return ok.then_some(older);
        }
        if !matches!(e.k, EK::Struct(..) | EK::Array(_) | EK::Variant(..) | EK::Match(_)) || !movable(self.p, self.facts.values(), &e.ty) {
            return None;
        }
        // the value itself moves, so it cannot be one that was there: `c ? w.one : item(i)`
        let (mut moves, mut own, mut older) = (vec![], vec![format!("{:?}", e.ty)], HashSet::new());
        let ok = go(self, e, l, &mut moves, &mut own, &mut older)
            && !own.iter().any(|t| older.contains(t))
            && !moves.iter().any(|t| holds(self.p, t, &older));
        ok.then_some(older)
    }
    /// In a region of a call (`regions.rs`): what the call gives back when its function makes all of it
    fn region_made(&self, e: &Expr, l: *const Stmt) -> bool {
        self.regions.contains(&l) && self.new_result(e) && movable(self.p, self.facts.values(), &e.ty)
    }
    fn keeps_as_is(&self, e: &Expr, l: *const Stmt) -> bool {
        // a str and a value struct are copied, an objc.id and a handle get a reference of the older arena (tn_keep_obj,
        // tn_keep_handle)
        if scalar(&e.ty) || plain(&e.ty, self.facts.values()) || e.ty == Ty::Str || e.ty == Ty::Obj || e.ty.counted() {
            return true;
        }
        match &e.k {
            EK::Struct(_, v) => v.iter().all(|i| self.keeps_as_is(&i.val, l)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| self.keeps_as_is(x, l)),
            EK::Map(v) => v.is_empty(),
            EK::Func(_) => true,
            EK::Closure(_, v) => captures(v, self.facts.values(), &mut |x| self.keeps_as_is(x, l)),
            // `c ? a : b` of older values, and any other `match` that gives one. `decl` does not know the names of a pattern
            // here (`x ?? y` has one too): they are as old as the value that the `match` is on. An arm with a body makes its
            // value there (`filter` of a stream).
            EK::Match(m) => {
                let given = |x: &Expr| self.old(x, l) || matches!(x.k, EK::Match(_)) && self.keeps_as_is(x, l);
                let old = |a: &Arm, x| given(x) && a.body.is_empty() && (a.binds.is_empty() || self.old(&m.on, l));
                m.arms.iter().all(|a| a.value.as_ref().is_none_or(|x| old(a, x)))
            }
            _ => self.old(e, l),
        }
    }
    /// A value that was there before loop `l` began
    fn old(&self, e: &Expr, l: *const Stmt) -> bool {
        self.old_at(e, l, 0)
    }
    /// So is what a `let`, a pattern or a `for x in` of the round takes out of older data. A store of it makes its type a
    /// shared one (`aliases`), so nothing frees what it replaces while the variable names it.
    fn old_at(&self, e: &Expr, l: *const Stmt, depth: usize) -> bool {
        match &e.k {
            EK::Var(_, id) if !self.decl.get(id).is_some_and(|d| d.contains(&l)) => true,
            EK::Var(_, id) if depth < 8 && !self.twice.contains(id) => {
                let at = (*id, l, depth);
                if let Some(old) = self.known.borrow().get(&at) {
                    return *old;
                }
                let from = |e: &Expr| self.old_at(e, l, depth + 1);
                let inside = |e: &Expr| from(e) || self.inside(e, l, depth + 1);
                let old = self.items.get(id).is_some_and(|a| inside(a)) || self.sets.get(id).is_some_and(|of| of.iter().all(|e| from(e))) || self.names.iter().any(|(x, e)| x == id && from(e)) || self.binds.iter().any(|(x, e)| x == id && inside(e));
                self.known.borrow_mut().insert(at, old);
                old
            }
            EK::Field(x, ..) | EK::Index(x, _) if self.inside(x, l, depth) => true,
            EK::Field(x, ..) | EK::Index(x, _) => self.old_at(x, l, depth),
            // taken out of older data: in its arena, or older
            EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) => self.old_at(&a[0], l, depth),
            EK::Call(..) => finding(&self.facts.finds, e).is_some_and(|x| !x.new && self.leads(e, x, l, depth)),
            _ => false,
        }
    }
    /// Does the call `e` of a function that finds what it gives (`Find`) get data from before loop `l` to look in?
    fn leads(&self, e: &Expr, found: &Find, l: *const Stmt, depth: usize) -> bool {
        let EK::Call(_, _, a, _) = &e.k else { return false };
        found.params.iter().all(|k| self.old_at(&a[*k], l, depth))
    }
    /// Is every value that the enum `e` may be one from before loop `l`, or a new one with nothing but texts, plain values and
    /// values from before in it? Adds the types of the parts to `older`.
    fn copied(&self, e: &Expr, l: *const Stmt, depth: usize, older: &mut HashSet<String>) -> bool {
        let values = self.facts.values();
        if let Some(found) = self.around(e, l, depth) {
            older.extend(found.older.iter().cloned());
            return found.flat;
        }
        match &e.k {
            _ if depth > 8 => false,
            EK::Variant(_, _, v) => v.iter().all(|x| {
                scalar(&x.ty) && x.ty != Ty::Ptr && !x.ty.counted() || x.ty == Ty::Str || plain(&x.ty, values) || {
                    older.insert(format!("{:?}", x.ty));
                    self.old_at(x, l, depth)
                }
            }),
            EK::Var(_, id) if !self.old_at(e, l, depth) => {
                let at = (*id, l, depth);
                if let Some((all, types)) = self.copies.borrow().get(&at) {
                    older.extend(types.iter().cloned());
                    return *all;
                }
                // all that it is ever set to: `sets` has a `var` that changes, `names` the others
                let mut of = self.sets.get(id).into_iter().flatten().copied().chain(self.names.iter().filter(|(x, _)| x == id).map(|(_, e)| *e)).peekable();
                let mut types = HashSet::new();
                let all = !self.twice.contains(id) && of.peek().is_some() && of.all(|e| self.copied(e, l, depth + 1, &mut types));
                older.extend(types.iter().cloned());
                self.copies.borrow_mut().insert(at, (all, types));
                all
            }
            _ => {
                older.extend(inner_types(self.p, values, &e.ty));
                self.old_at(e, l, depth)
            }
        }
    }
    /// The new value that such a call makes around older ones
    fn around(&self, e: &Expr, l: *const Stmt, depth: usize) -> Option<Cow<'a, Find>> {
        if let Some(found) = finding(&self.facts.finds, e) {
            return (found.new && self.leads(e, found, l, depth)).then_some(Cow::Borrowed(found));
        }
        let (place, each, row) = gathered(e)?;
        let there = self.old_at(place, l, depth) || each && self.inside(place, l, depth);
        there.then(|| Cow::Owned(Find { new: true, flat: true, older: HashSet::from([format!("{row:?}")]), own: HashSet::from([format!("{:?}", e.ty)]), ..Find::default() }))
    }
    /// Was what a pattern or a `for x in` takes out of `e` there before loop `l`?
    fn inside(&self, e: &Expr, l: *const Stmt, depth: usize) -> bool {
        self.around(e, l, depth).is_some_and(|x| x.flat)
            // an enum never changes, so its parts are those that it was made with
            || matches!(&e.k, EK::Var(_, id) if depth < 8 && (matches!(e.ty, Ty::Enum(..)) || self.fixed.contains(id)) && !self.twice.contains(id)
                && self.names.iter().any(|(x, e)| x == id && self.inside(e, l, depth + 1)))
    }
    /// Does the store go into data that was made in the same round of loop `l`, and is gone with it?
    fn round(&self, s: &Site, l: *const Stmt) -> bool {
        self.body.get(&l).is_some_and(|b| s.into.is_some_and(|x| self.facts.links.young_in(*b, x)))
    }
    /// Does a round replace a value in older data that it may free (see `frees`)? Then it needs the side arena
    /// even when it makes nothing else.
    /// Notes each `pop` and `remove` of the expression, but not those of an inline function
    /// or of a block in a match, whose variables are their own
    fn take(&mut self, e: &'a Expr, s: &'a Stmt, around: &[*const Stmt]) {
        if let (Some(_), EK::Call(_, _, a, _)) = (taken(e), &e.k) {
            self.takes.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], lent: vec![], around: around.to_vec(), root: var(&a[0]), whole: false, into: Some(&a[0]), value: e, key: None, boxed: false, text: false, place: None });
        }
        if let EK::Match(m) = &e.k {
            self.take(&m.on, s, around);
            m.arms.iter().filter_map(|a| a.value.as_ref()).for_each(|x| self.take(x, s, around));
        } else if !matches!(e.k, EK::Fun(..)) {
            let mut v = vec![];
            parts(e, &mut |x| v.push(x));
            v.into_iter().for_each(|x| self.take(x, s, around));
        }
    }
    fn replaces(&self, l: *const Stmt) -> bool {
        // only when the new value takes memory: a loop that moves values around (`a[i] = a[j]`) frees nothing
        let makes = |s: &Site| s.around.contains(&l) && s.call.is_none() && !self.round(s, l) && (self.facts.expr(s.value).makes || self.moved.contains(&(s.value as *const Expr)) || self.born.iter().any(|v| stores(s.value, *v)));
        self.sites.iter().any(|s| s.once.is_none() && s.place.is_some_and(|(p, op)| replaced(self.p, p, op, s.text)) && makes(s))
            || self.takes.iter().any(|s| s.around.contains(&l) && taken(s.value).is_some_and(|(t, key)| key || !scalar(t))) && self.sites.iter().any(makes)
    }
    /// Does a round make something that it does not keep? Else a keep loop would only cost time.
    fn waste(&self, l: *const Stmt, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        if cond.is_some_and(|c| self.facts.expr(c).makes) {
            return true;
        }
        let sites: HashMap<*const Stmt, &Site> = self.sites.iter().filter(|s| s.call.is_none() && s.around.contains(&l) && !self.round(s, l)).map(|s| (s.stmt, s)).collect();
        self.wastes(body, &sites)
    }
    fn wastes(&self, b: &[Stmt], sites: &HashMap<*const Stmt, &Site>) -> bool {
        fn grows(s: &Stmt) -> bool { matches!(&s.k, SK::Assign(l, Some(_), _) if l.ty == Ty::Str) }
        b.iter().any(|s| {
            let here = match sites.get(&(s as *const Stmt)) {
                Some(site) => {
                    let place = match &s.k {
                        SK::Assign(l, ..) => {
                            let mut m = false;
                            parts(l, &mut |x| m |= x.ty != Ty::Str && self.facts.expr(x).makes);
                            m
                        }
                        _ => false,
                    };
                    // `w.t = ""`, then `w.t += x`: the text of the round before stays behind when it is replaced
                    let again = grows(s) && sites.values().any(|s| s.place.is_some_and(|(p, op)| op.is_none() && p.ty == Ty::Str));
                    // `v = upper(t)`: v keeps one buffer and copies the text into it (`Keep::texts`)
                    place || again || self.junk(site.value) || site.text && self.facts.expr(site.value).makes
                }
                // a text of the round that grows takes memory, also where the piece takes none: `t += str(i)`
                None => grows(s) || exprs(s).iter().any(|(e, _)| self.facts.expr(e).makes),
            };
            here || blocks(s).into_iter().any(|b| self.wastes(b, sites))
        })
    }
    /// Does making a kept value also make something that is not kept?
    fn junk(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Struct(_, v) => v.iter().any(|i| self.junk(&i.val)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().any(|x| self.junk(x)),
            EK::Call(_, _, _, Callee::User(f)) if self.facts.makes(*f) => true,
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                // one text made of pieces; numbers turned into text there need no memory of their own in release builds
                let mut v = vec![];
                chain(e, &mut v);
                v.iter().any(|p| !number_text(p) && (self.facts.expr(p).makes || self.junk(p)))
            }
            _ => {
                let mut m = false;
                parts(e, &mut |x| m |= self.facts.expr(x).makes);
                m
            }
        }
    }
}
/// A value that a call or expression makes new in its round, with no part that other data can reach (see `Walk::made`)
pub(crate) fn new_value(p: &Prog, values: &Vals, e: &Expr, depth: usize) -> bool {
    let one = |t: &Ty| *t == Ty::Str || plain(t, values);
    if depth > 20 {
        return false;
    }
    if one(&e.ty) {
        return true;
    }
    match &e.k {
        EK::Struct(_, v) => v.iter().all(|i| new_value(p, values, &i.val, depth + 1)),
        EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| new_value(p, values, x, depth + 1)),
        EK::Map(v) => v.iter().all(|(a, b)| new_value(p, values, a, depth + 1) && new_value(p, values, b, depth + 1)),
        EK::Call(_, _, a, Callee::Builtin(b)) => match b {
            // the items are those of another array, or one value many times: only texts and plain values
            B::Array => one(&a[1].ty),
            B::Copy | B::Slice | B::Unique | B::Filter | B::Range | B::Split | B::Keys => match &e.ty {
                Ty::Arr(t) => one(t),
                Ty::Map(k, t) => one(k) && one(t), // copy(m)
                _ => false,
            },
            // each item is made by the function, which must not give the same value twice
            B::Map => {
                matches!(&e.ty, Ty::Arr(t) if one(t))
                    || match &a[1].k {
                        EK::Fun(params, x) => {
                            // anew::fill calls the same constructor on every item.
                            // Its result can move only if its body makes every part:
                            // a captured reference is still shared, just as above.
                            if let (EK::Call(_, _, items, Callee::Builtin(B::Array)), EK::Call(_, _, args, Callee::User(g))) = (&a[0].k, &x.k) {
                                if matches!(items[1].k, EK::Closure(i, _) if i == *g)
                                    && params.len() == 1 && args.len() == 1 && var(&args[0]) == Some(params[0].2) {
                                    return matches!(&p.funcs[*g].body[..], [Stmt { k: SK::Return(Some(v)), .. }] if new_value(p, values, v, depth + 1));
                                }
                            }
                            new_value(p, values, x, depth + 1)
                        }
                        EK::Closure(g, _) | EK::Func(g) => {
                            matches!(&p.funcs[*g].body[..], [Stmt { k: SK::Return(Some(x)), .. }] if new_value(p, values, x, depth + 1))
                        }
                        _ => false,
                    }
            }
            _ => false,
        },
        // What a function gives can be an older value only if it can reach one of that type: through a parameter,
        // a module-level variable or C code. And two parts of it can be the same data only if two parts have one type.
        EK::Call(_, _, _, Callee::User(g)) => {
            let mut of = HashSet::new();
            let f = &p.funcs[*g];
            // a constructor such as `fn new_part() -> Part { return Part { n: 0, m: {} } }`
            if f.ext.is_none() && matches!(&f.body[..], [Stmt { k: SK::Return(Some(v)), .. }] if new_value(p, values, v, depth + 1)) {
                return true;
            }
            // its functions are looked into a few calls deep only
            if depth < 15 && gives_new(p, values, *g, depth + 5) {
                return true;
            }
            if f.ext.is_some() || !one_place(p, values, &e.ty, true, &mut of) {
                return false;
            }
            let reach = |t: &Ty| holds(p, t, &of);
            !f.locals[..f.nparams].iter().any(reach) && !calls(p, *g).iter().any(|t| reach(t))
        }
        // as a call of a function: of each function that the program makes a value of this type of (`fresh_fn`)
        EK::CallFn(g, _) => fresh_fn(p, values, &g.ty) && one_place(p, values, &e.ty, true, &mut HashSet::new()),
        // what a `match` takes out of a new value is a part of it. An arm without a value never gets to its end
        // (`?`: `Err(e) => return Err(e)`), so it gives nothing
        EK::Match(m) => {
            new_value(p, values, &m.on, depth + 1)
                && m.arms.iter().all(|a| {
                    (a.body.is_empty() || a.value.is_none())
                        && a.value.as_ref().is_none_or(|x| match var(x) {
                            Some(v) => a.binds.iter().any(|b| b.1 == v),
                            None => new_value(p, values, x, depth + 1),
                        })
                })
        }
        _ => false,
    }
}

/// For each type of function value, the functions that the program makes values of it of, each with the types of what it
/// captures; None when C or JavaScript may give one too (of exported functions' parameters, of what C functions give).
pub type Makers = HashMap<Ty, Option<Vec<(usize, Vec<Ty>)>>>;
pub fn makers(p: &Prog) -> Makers {
    fn go(e: &Expr, out: &mut Makers) {
        let made = match &e.k {
            EK::Func(f) => Some((*f, vec![])),
            EK::Closure(f, caps) => Some((*f, caps.iter().map(|c| c.ty.clone()).collect())),
            _ => None,
        };
        if let Some(m) = made {
            if let Some(v) = out.entry(e.ty.clone()).or_insert_with(|| Some(vec![])) {
                v.push(m);
            }
        }
        parts(e, &mut |x| go(x, out));
    }
    fn block(b: &[Stmt], out: &mut Makers) {
        for s in b {
            exprs(s).iter().for_each(|e| go(e.0, out));
            blocks(s).into_iter().for_each(|b| block(b, out));
        }
    }
    // the types of function values in a type, also in the fields of its structs and the values of its enums
    fn fns(p: &Prog, t: &Ty, out: &mut HashSet<Ty>, seen: &mut HashSet<Ty>) {
        if !seen.insert(t.clone()) {
            return;
        }
        match t {
            Ty::Fn(ps, r) => {
                out.insert(t.clone());
                ps.iter().for_each(|x| fns(p, x, out, seen));
                fns(p, r, out, seen);
            }
            Ty::Arr(x) => fns(p, x, out, seen),
            Ty::Map(k, v) => {
                fns(p, k, out, seen);
                fns(p, v, out, seen);
            }
            Ty::Struct(i) => p.structs[*i].tys.iter().for_each(|x| fns(p, x, out, seen)),
            Ty::Enum(i, _) => p.enums[*i].variants.iter().flat_map(|v| v.tys.iter()).for_each(|x| fns(p, x, out, seen)),
            _ => {}
        }
    }
    let mut out = Makers::new();
    p.funcs.iter().for_each(|f| block(&f.body, &mut out));
    p.globals.iter().for_each(|g| go(&g.val, &mut out));
    let (mut foreign, mut seen) = (HashSet::new(), HashSet::new());
    for (i, _) in crate::export::exports(p) {
        p.funcs[i].locals[..p.funcs[i].nparams].iter().for_each(|t| fns(p, t, &mut foreign, &mut seen));
    }
    p.funcs.iter().filter(|f| f.ext.is_some()).for_each(|f| fns(p, &f.ret_ty, &mut foreign, &mut seen));
    for t in foreign {
        out.insert(t, None);
    }
    out
}
/// Does a call of a function value of type `t` give back data that it made, as `new_value` asks of a call of a function: the
/// program makes values of `t` only of its own functions, and none of them can reach data of the result's type through
/// its parameters, what it captures, module-level variables or C code?
pub fn fresh_fn(p: &Prog, values: &Vals, t: &Ty) -> bool {
    let (Ty::Fn(_, r), Some(Some(fs))) = (t, values.2.get(t)) else { return false };
    let mut of = HashSet::new();
    if fs.is_empty() || scalar(r) || !one_place(p, values, r, true, &mut of) {
        return false;
    }
    let reach = |t: &Ty| holds(p, t, &of);
    fs.iter().all(|(h, caps)| {
        let f = &p.funcs[*h];
        // the first parameter of a function made from an inline function is the function value itself: what it gives is
        // made anew by this same rule
        let params = &f.locals[..f.nparams];
        let params = if params.first() == Some(t) { &params[1..] } else { params };
        f.ext.is_none() && !caps.iter().any(reach) && !params.iter().any(reach) && !calls(p, *h).iter().any(|t| reach(t))
    })
}
/// `let b = [..]` in a block of a function, then one store of b into other data after it in the same block (`all.cur = b`):
/// b, its `let` and the store, when b is used only so. Then a function that stores into the data of its parameters
/// (`Facts::pkeep`) makes b in the arena of that data (`Walk::born_outer`), as `born` does in a loop.
fn born_lets<'a>(p: &Prog, values: &Vals, f: &'a Func) -> Vec<(usize, &'a Stmt, &'a Stmt)> {
    fn walk<'a>(p: &Prog, values: &Vals, f: &'a Func, b: &'a [Stmt], out: &mut Vec<(usize, &'a Stmt, &'a Stmt)>) {
        for (i, s) in b.iter().enumerate() {
            match &s.k {
                SK::Let(..) => out.extend(born_let(p, values, f, s, &b[i + 1..]).map(|(v, at)| (v, s, at))),
                SK::If(_, yes, no) => [yes, no].into_iter().for_each(|b| walk(p, values, f, b, out)),
                SK::Match(m) => m.arms.iter().for_each(|a| walk(p, values, f, &a.body, out)),
                SK::While(_, b) | SK::For(.., b, _) | SK::Each(.., b, _) => walk(p, values, f, b, out),
                _ => {}
            }
        }
    }
    let mut out = vec![];
    if !f.name.contains(" parallel ") {
        walk(p, values, f, &f.body, &mut out);
    }
    out
}
/// `born_lets` for the `let` s, which the statements `rest` follow in its block
fn born_let<'a>(p: &Prog, values: &Vals, f: &Func, s: &Stmt, rest: &'a [Stmt]) -> Option<(usize, &'a Stmt)> {
    fn lets(b: &[Stmt], v: usize, n: &mut usize) {
        for s in b {
            *n += usize::from(matches!(s.k, SK::Let(.., x) if x == v));
            blocks(s).into_iter().for_each(|b| lets(b, v, n));
        }
    }
    let SK::Let(.., e, v) = &s.k else { return None };
    let heap = matches!(e.ty, Ty::Arr(_) | Ty::Struct(_)) && !plain(&e.ty, values);
    // Nothing in it may come from elsewhere: `Box { item: p.cur }` would give the caller's arena a value that may be younger
    // than it, or that another function frees when it replaces p.cur.
    let new = strict(e, values) || new_value(p, values, e, 0) && movable(p, values, &e.ty);
    if !heap || !new || f.locals.get(*v) != Some(&e.ty) {
        return None;
    }
    let at = rest.iter().find(|s| match &s.k {
        SK::Assign(_, _, r) => stores(r, *v),
        SK::Expr(e) => pushed(e).is_some_and(|(_, x)| stores(x, *v)),
        _ => false,
    })?;
    let mut n = 0;
    lets(&f.body, *v, &mut n);
    if n != 1 {
        return None;
    }
    let (place, value) = match &at.k {
        SK::Assign(l, None, r) => (l, r),
        SK::Expr(e) => pushed(e)?,
        _ => return None,
    };
    let keyed = matches!(&place.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
    (stores_once(value, *v, values) && !keyed && !matches!(place.k, EK::Var(..)) && only_used(&f.body, *v, &[at], values, false) && !(called(value, values) && ends(p, values, f, value))).then_some((*v, at))
}
/// How often each variable is named in an expression, also in the blocks in it: `map` or `count` of a stream is a match
/// with a loop.
fn count(e: &Expr, n: &mut HashMap<usize, usize>) {
    match &e.k {
        EK::Var(_, v) => *n.entry(*v).or_default() += 1,
        _ => parts(e, &mut |x| count(x, n)),
    }
    if let EK::Match(m) = &e.k {
        m.arms.iter().for_each(|a| reads(&a.body, n));
    }
}
/// `count` for the statements of a block
fn reads(b: &[Stmt], n: &mut HashMap<usize, usize>) {
    for s in b {
        exprs(s).into_iter().for_each(|(e, _)| count(e, n));
        blocks(s).into_iter().for_each(|b| reads(b, n));
    }
}
/// Is variable `v` used only in these ways, apart from the statements `at`, which store or return its value: a number, text or other plain value is
/// read out of its data, something is stored or pushed into its data (a site of its own), or one of a few built-ins that
/// only read or reorder its items? So no other name, function, closure, parallel part or second place gets its data.
/// `older`: v is a new array of values that were there. These may have other names and places.
fn only_used(b: &[Stmt], v: usize, at: &[*const Stmt], values: &Vals, older: bool) -> bool {
    /// the indices of a place
    fn inside(e: &Expr, v: usize, at: &[*const Stmt], values: &Vals, older: bool) -> bool {
        match &e.k {
            EK::Field(x, ..) => inside(x, v, at, values, older),
            EK::Index(x, i) => inside(x, v, at, values, older) && uses(i, v, at, values, older),
            _ => true,
        }
    }
    fn none(e: &Expr, v: usize) -> bool {
        let mut n = HashMap::new();
        count(e, &mut n);
        !n.contains_key(&v)
    }
    fn uses(e: &Expr, v: usize, at: &[*const Stmt], values: &Vals, older: bool) -> bool {
        let mine = |e: &Expr| root(e) == Some(v);
        match &e.k {
            EK::Var(_, x) => *x != v,
            EK::Field(..) | EK::Index(..) if mine(e) => (older || e.ty == Ty::Str || plain(&e.ty, values)) && inside(e, v, at, values, older),
            EK::Fun(..) => none(e, v),
            EK::Call(_, _, a, Callee::Builtin(b)) if only_reads(b, a, values) || matches!(b, B::Push | B::Insert | B::Sort | B::SortBy | B::Reverse) || older && matches!(b, B::Slice | B::Copy | B::Filter | B::Map | B::Any | B::All | B::Count) => {
                a.iter().enumerate().all(|(i, x)| if i == 0 && mine(x) { inside(x, v, at, values, older) } else { uses(x, v, at, values, older) })
            }
            _ => {
                let mut ok = true;
                parts(e, &mut |x| ok &= uses(x, v, at, values, older));
                if let EK::Match(m) = &e.k {
                    ok &= m.arms.iter().all(|a| only_used(&a.body, v, at, values, older)); // `map(s, x => ..)` of a stream has a loop here
                }
                ok
            }
        }
    }
    let here = |s: &Stmt| at.iter().any(|x| std::ptr::eq(s, *x));
    b.iter().all(|s| {
        let good = match &s.k {
            // the store itself, whose value holds v once: its place must not
            SK::Assign(l, ..) if here(s) => none(l, v),
            SK::Expr(e) if here(s) => match &e.k {
                EK::Call(_, _, a, Callee::Builtin(B::Push)) => none(&a[0], v),
                EK::Call(_, _, a, Callee::Builtin(B::Insert)) => none(&a[0], v) && none(&a[1], v),
                _ => false,
            },
            // it stores v once (`stores_once`), or a part of it: the bounds only read v
            SK::Return(Some(e)) if here(s) => match &e.k {
                EK::Call(_, _, a, Callee::Builtin(_)) if shallow_copy(e).is_some_and(|x| root(x.0) == Some(v)) => a[1..].iter().all(|x| uses(x, v, at, values, older)),
                _ => true,
            },
            SK::Let(..) if here(s) => true, // `moves_out` and `born` ask the same of it
            _ if here(s) => false,
            // plain items and texts are read out of the data
            SK::Each(_, _, a, ..) if root(a) == Some(v) => matches!(&a.ty, Ty::Arr(t) if older || **t == Ty::Str || plain(t, values)) && inside(a, v, at, values, older),
            SK::Assign(l, _, r) if root(l) == Some(v) => !matches!(l.k, EK::Var(..)) && inside(l, v, at, values, older) && uses(r, v, at, values, older),
            _ => exprs(s).into_iter().all(|(e, _)| uses(e, v, at, values, older)),
        };
        good && blocks(s).into_iter().all(|b| only_used(b, v, at, values, older))
    })
}

/// Is variable v not named in a block?
fn unused(b: &[Stmt], v: usize) -> bool {
    let mut n = HashMap::new();
    reads(b, &mut n);
    !n.contains_key(&v)
}
/// Does nothing use variable v after statement `at` of the body b? None: `at` is not in b. After it comes what follows in
/// its blocks, and in a loop around it the next round.
fn after(b: &[Stmt], v: usize, at: &Stmt, mut declared: bool) -> Option<bool> {
    for (i, s) in b.iter().enumerate() {
        if std::ptr::eq(s, at) {
            return Some(declared && unused(&b[i + 1..], v));
        }
        if let Some(ok) = blocks(s).into_iter().find_map(|b| after(b, v, at, declared)) {
            return Some(ok && (!declared || matches!(s.k, SK::If(..) | SK::Match(_)) && unused(&b[i + 1..], v)));
        }
        declared |= matches!(s.k, SK::Let(.., x) if x == v);
    }
    None
}
/// Has the value of variable `v` of `f` no other name and no part that something else has, up to the statements `at`, which
/// store or return it? Its only `let` makes it, only new values go into it, and it is used only as `only_used` says.
fn alone(p: &Prog, values: &Vals, f: &Func, v: usize, at: &[*const Stmt], depth: usize) -> bool {
    fn lets<'a>(b: &'a [Stmt], v: usize, out: &mut Vec<&'a Expr>) {
        for s in b {
            if let SK::Let(.., e, x) = &s.k {
                if *x == v { out.push(e); }
            }
            blocks(s).into_iter().for_each(|b| lets(b, v, out));
        }
    }
    let new = |e: &Expr| strict(e, values) || new_value(p, values, e, depth + 1);
    let mut made = vec![];
    lets(&f.body, v, &mut made);
    let [e] = made[..] else { return false };
    if f.name.contains(" parallel ") || f.locals.get(v) != Some(&e.ty) || !movable(p, values, &e.ty) || !parts_new(p, values, f, e, depth + 1) || !only_used(&f.body, v, at, values, false) {
        return false;
    }
    let mut stores = vec![];
    collect(&f.body, &mut stores);
    stores.iter().filter(|(_, place, whole, ..)| !*whole && root(place) == Some(v)).all(|(.., value, _, _)| new(value))
}
/// Is every statement that stores, returns or names the value of variable `v` of `f` the last one to use it (each in a
/// branch of its own if there are more), and is v `alone` up to there? Then its value moves.
fn moves_out(p: &Prog, values: &Vals, f: &Func, v: usize, depth: usize) -> bool {
    fn find<'a>(b: &'a [Stmt], v: usize, out: &mut Vec<(&'a Stmt, &'a Expr)>) {
        for s in b {
            let value = match &s.k {
                SK::Let(.., e, _) | SK::Assign(_, _, e) | SK::Return(Some(e)) => Some(e),
                SK::Expr(e) => pushed(e).map(|(_, x)| x),
                _ => None,
            };
            out.extend(value.filter(|e| stores(e, v)).map(|e| (s, e)));
            blocks(s).into_iter().for_each(|b| find(b, v, out));
        }
    }
    let mut sites = vec![];
    find(&f.body, v, &mut sites);
    let last = |s: &Stmt| matches!(s.k, SK::Return(_)) || after(&f.body, v, s, false) == Some(true);
    let at: Vec<*const Stmt> = sites.iter().map(|(s, _)| *s as *const Stmt).collect();
    depth <= 20 && !sites.is_empty() && sites.iter().all(|(s, e)| stores_once(e, v, values) && last(s)) && alone(p, values, f, v, &at, depth)
}
/// Is `e` new with all its parts: literals of what a call made (`new_value`) and of variables that end there (`moves_out`)?
fn parts_new(p: &Prog, values: &Vals, f: &Func, e: &Expr, depth: usize) -> bool {
    match &e.k {
        _ if strict(e, values) => true,
        EK::Struct(_, a) => a.iter().all(|i| parts_new(p, values, f, &i.val, depth)),
        EK::Array(a) | EK::Variant(_, _, a) => a.iter().all(|x| parts_new(p, values, f, x, depth)),
        EK::Var(_, v) => moves_out(p, values, f, *v, depth + 1),
        _ => new_value(p, values, e, depth),
    }
}
/// Does `e`, which a statement of `f` stores, have a variable in it, and does all of it move with the store?
fn ends(p: &Prog, values: &Vals, f: &Func, e: &Expr) -> bool {
    named(e) && movable(p, values, &e.ty) && parts_new(p, values, f, e, 0)
}
/// Does storing `e` store the value of a variable?
fn named(e: &Expr) -> bool {
    match &e.k {
        EK::Var(..) => true,
        EK::Struct(_, a) => a.iter().any(|i| named(&i.val)),
        EK::Array(a) | EK::Variant(_, _, a) => a.iter().any(named),
        _ => false,
    }
}
/// Is there a part in the literal `e` that a call made? It must move, so the variables in the literal do too (`ends`), and
/// are not made in the older arena from the start.
fn called(e: &Expr, values: &Vals) -> bool {
    match &e.k {
        EK::Var(..) => false,
        EK::Struct(_, a) => a.iter().any(|i| called(&i.val, values)),
        EK::Array(a) | EK::Variant(_, _, a) => a.iter().any(|x| called(x, values)),
        _ => !strict(e, values),
    }
}
/// `Seconds::once`, for hot reload (hot.rs)
pub fn once(p: &Prog, facts: &Facts) -> HashSet<String> {
    facts.seconds.get_or_init(|| Seconds::new(p, facts)).once.clone()
}
/// What the loops that call function `g` rely on besides `Facts`: the types of the values to which it gives a second place
/// (`within`, `Lent`), and whether it gives back only new values. `--hot` puts no function in its place that differs there (hot.rs).
pub fn relied_on(p: &Prog, facts: &Facts, g: usize) -> (Vec<String>, bool) {
    let mut items = facts.seconds.get_or_init(|| Seconds::new(p, facts)).refills(g);
    items.sort();
    items.dedup();
    (items, gives_new(p, facts.values(), g, 0))
}
/// The answers of `gives_new` so far, by function and depth: one that calls itself in many places is looked into once.
pub type Known = Arc<Mutex<HashMap<(usize, usize), bool>>>;
/// Does every `return` of function `g` give a value that this call made, with no part that something else has?
fn gives_new(p: &Prog, values: &Vals, g: usize, depth: usize) -> bool {
    fn all<'a>(b: &'a [Stmt], out: &mut Vec<&'a Expr>) {
        for s in b {
            if let SK::Return(Some(e)) = &s.k {
                out.push(e);
            }
            blocks(s).into_iter().for_each(|b| all(b, out));
        }
    }
    if let Some(x) = values.4.lock().unwrap().get(&(g, depth)) {
        return *x;
    }
    let f = &p.funcs[g];
    let mut returns = vec![];
    all(&f.body, &mut returns);
    let x = f.ext.is_none() && !returns.is_empty() && returns.iter().all(|e| parts_new(p, values, f, e, depth));
    values.4.lock().unwrap().insert((g, depth), x);
    x
}

/// Does storing `e` store the value of variable `v` in one place, and is v named in it otherwise only to read a number,
/// text or other plain value out of its data (`Room { size: len(tiles), tiles: tiles }`)?
fn stores_once(e: &Expr, v: usize, values: &Vals) -> bool {
    /// the indices of a place
    fn inside(e: &Expr, v: usize, values: &Vals) -> bool {
        match &e.k {
            EK::Field(x, ..) => inside(x, v, values),
            EK::Index(x, i) => inside(x, v, values) && only_read(i, v, values),
            _ => true,
        }
    }
    fn only_read(e: &Expr, v: usize, values: &Vals) -> bool {
        let mut n = HashMap::new();
        count(e, &mut n);
        if !n.contains_key(&v) {
            return true;
        }
        match &e.k {
            EK::Var(..) | EK::Fun(..) | EK::Closure(..) | EK::Match(_) => false,
            EK::Field(..) | EK::Index(..) if root(e) == Some(v) => (e.ty == Ty::Str || plain(&e.ty, values)) && inside(e, v, values),
            EK::Call(_, _, a, Callee::Builtin(b)) if only_reads(b, a, values) && root(&a[0]) == Some(v) => {
                inside(&a[0], v, values) && a[1..].iter().all(|x| only_read(x, v, values))
            }
            _ => {
                let mut ok = true;
                parts(e, &mut |x| ok &= only_read(x, v, values));
                ok
            }
        }
    }
    fn go(e: &Expr, v: usize, values: &Vals, n: &mut usize) -> bool {
        match &e.k {
            EK::Var(_, x) => {
                *n += usize::from(*x == v);
                true
            }
            EK::Struct(_, a) => a.iter().all(|i| go(&i.val, v, values, n)),
            EK::Array(a) | EK::Variant(_, _, a) => a.iter().all(|x| go(x, v, values, n)),
            EK::Map(a) => a.iter().all(|(x, y)| go(x, v, values, n) && go(y, v, values, n)),
            EK::Match(m) => {
                let mut bodies = HashMap::new();
                m.arms.iter().for_each(|a| reads(&a.body, &mut bodies));
                !bodies.contains_key(&v) && go(&m.on, v, values, n) && m.arms.iter().all(|a| a.value.as_ref().is_none_or(|x| go(x, v, values, n)))
            }
            _ => only_read(e, v, values),
        }
    }
    let mut n = 0;
    go(e, v, values, &mut n) && n == 1
}
/// Does storing `e` store the value of variable `v`?
fn stores(e: &Expr, v: usize) -> bool {
    match &e.k {
        EK::Var(_, x) => *x == v,
        EK::Struct(_, a) => a.iter().any(|i| stores(&i.val, v)),
        EK::Array(a) | EK::Variant(_, _, a) => a.iter().any(|x| stores(x, v)),
        EK::Map(a) => a.iter().any(|(x, y)| stores(x, v) || stores(y, v)),
        EK::Match(m) => stores(&m.on, v) || m.arms.iter().any(|a| a.value.as_ref().is_some_and(|x| stores(x, v))),
        _ => false,
    }
}
/// The types of values that function g, or one that it calls, may get from elsewhere than its parameters: the
/// module-level variables, if one of them uses these, and what C functions give (an address alone is no Fledge value).
fn calls(p: &Prog, g: usize) -> Vec<&Ty> {
    fn expr(e: &Expr, todo: &mut Vec<usize>, globals: &mut bool) {
        match &e.k {
            EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) | EK::Closure(f, _) => todo.push(*f),
            EK::Call(_, _, _, Callee::Builtin(B::Globals)) => *globals = true,
            _ => {}
        }
        parts(e, &mut |x| expr(x, todo, globals));
    }
    fn block(b: &[Stmt], todo: &mut Vec<usize>, globals: &mut bool) {
        for s in b {
            exprs(s).into_iter().for_each(|(e, _)| expr(e, todo, globals));
            blocks(s).into_iter().for_each(|b| block(b, todo, globals));
        }
    }
    let (mut todo, mut seen, mut globals, mut out) = (vec![g], HashSet::new(), false, vec![]);
    while let Some(f) = todo.pop() {
        let Some(f) = p.funcs.get(f).filter(|_| seen.insert(f)) else { continue };
        if f.ext.is_some() && f.ret_ty != Ty::Ptr {
            out.push(&f.ret_ty);
        }
        block(&f.body, &mut todo, &mut globals);
    }
    if globals {
        out.extend(p.structs.iter().filter(|s| s.name == GLOBALS).flat_map(|s| &s.tys));
    }
    out
}
/// Can `tn_keep_made` move a `t`? It follows the shape of the type, which must say all of it.
fn movable(p: &Prog, values: &Vals, t: &Ty) -> bool {
    fn go(p: &Prog, values: &Vals, t: &Ty, seen: &mut HashSet<String>) -> bool {
        if p.is_value(t) || scalar(t) && *t != Ty::Ptr || t.is_128() || *t == Ty::Str {
            return true;
        }
        if !seen.insert(format!("{t:?}")) {
            return true;
        }
        match t {
            Ty::Arr(x) => go(p, values, x, seen),
            // unsigned keys are not in the shape
            Ty::Map(k, x) => **k != Ty::U64 && go(p, values, k, seen) && go(p, values, x, seen),
            Ty::Struct(s) => p.structs[*s].tys.iter().all(|x| go(p, values, x, seen)),
            Ty::Enum(e, 0) => p.enums[*e].variants.iter().all(|v| v.tys.iter().all(|x| go(p, values, x, seen))),
            Ty::Fn(..) => fixed_fn(values, t),
            _ => false,
        }
    }
    !p.is_value(t) && matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && go(p, values, t, &mut HashSet::new())
}
/// Is every function value of type `t` a constant: a function that captures nothing? A copy of it is the same address.
pub fn fixed_fn(values: &Vals, t: &Ty) -> bool {
    matches!(values.2.get(t), Some(Some(fs)) if fs.iter().all(|(_, caps)| caps.is_empty()))
}
/// Does each part of a `t` that is not a text have a type of its own? Then no two parts are the same data. Arrays and
/// maps hold many parts of one type, so only texts and plain values in them will do. Collects the types in `of`.
fn one_place(p: &Prog, values: &Vals, t: &Ty, top: bool, of: &mut HashSet<String>) -> bool {
    if p.is_value(t) || scalar(t) && *t != Ty::Ptr || t.is_128() || *t == Ty::Str {
        return !top;
    }
    if fixed_fn(values, t) {
        return !top;
    }
    let flat = |x: &Ty| *x == Ty::Str || p.is_value(x) || scalar(x) && *x != Ty::Ptr || x.is_128();
    if !of.insert(format!("{t:?}")) {
        return false;
    }
    match t {
        Ty::Arr(x) => flat(x),
        Ty::Map(k, x) => flat(k) && flat(x),
        Ty::Struct(s) => p.structs[*s].tys.iter().all(|x| one_place(p, values, x, false, of)),
        Ty::Enum(e, 0) => p.enums[*e].variants.iter().all(|v| v.tys.iter().all(|x| one_place(p, values, x, false, of))),
        _ => false,
    }
}

/// `str(x)` of a number
fn number_text(e: &Expr) -> bool {
    matches!(&e.k, EK::Call(_, _, a, Callee::Builtin(B::Str)) if a.len() == 1 && scalar(&a[0].ty))
}

/// `for x in split(s, sep)`: the backends take the pieces one by one (tn_split_next), each made in its round
pub fn lazy_split(a: &Expr) -> bool {
    matches!(a.k, EK::Call(_, _, _, Callee::Builtin(B::Split)))
}
