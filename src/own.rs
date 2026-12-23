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
use crate::fast::{Ids, blocks, chain, declares, exprs, own_vars, parts, plain, scalar, var, Facts, Vals};
use std::collections::{HashMap, HashSet};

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

/// Expose a trivial setter on a local object to the loop planner. Both arguments
/// occur exactly once, in order. A check inserted by contracts or any other
/// statement in the setter keeps the call intact. The usual alias and escape
/// checks for direct field stores still decide whether the old value can go.
/// A setter of a map (`fn put(m: {K: T}, k: K, v: T) { m[k] = v }`, 22 Dec) becomes `m[k] = v` the same way, when its
/// key is a variable, a literal or `+` and `str` of those, so that nothing between the arguments and the store can run.
pub fn direct_setters(p: &mut Prog) {
    let setters: HashMap<usize, Expr> = p.funcs.iter().enumerate().filter_map(|(id, f)| {
        if !(f.nparams == 2 || f.nparams == 3) || f.ret_ty != Ty::Void { return None; }
        let [Stmt { k: SK::Assign(l, None, r), .. }] = f.body.as_slice() else { return None };
        let (x, map) = match &l.k {
            EK::Field(x, ..) if f.nparams == 2 => (x, false),
            EK::Index(x, k) if f.nparams == 3 && matches!(x.ty, Ty::Map(..)) && var(k) == Some(1) && !l.ty.is_128() => (x, true),
            _ => return None,
        };
        if var(x) != Some(0) || var(r) != Some(if map { 2 } else { 1 }) || p.is_value(&x.ty) || p.is_value(&l.ty) ||
            l.ty != r.ty || !matches!(l.ty, Ty::Str | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) {
            return None;
        }
        Some((id, l.clone()))
    }).collect();
    fn simple(e: &Expr) -> bool {
        match &e.k {
            EK::Var(..) | EK::Int(_) | EK::Str(_) | EK::Bool(_) => true,
            EK::Bin(_, a, b) => simple(a) && simple(b),
            EK::Call(_, _, a, Callee::Builtin(B::Str)) => a.iter().all(simple),
            _ => false,
        }
    }
    if setters.is_empty() { return; }
    fn block(b: &mut [Stmt], setters: &HashMap<usize, Expr>, local: &Ids, looping: bool, has: &mut u8) {
        for s in b {
            match &mut s.k {
                SK::For(.., body, _) | SK::Each(.., body, _) | SK::While(_, body) => block(body, setters, local, true, has),
                SK::If(_, a, b) => {
                    block(a, setters, local, looping, has);
                    block(b, setters, local, looping, has);
                }
                SK::Match(m) => for arm in &mut m.arms { block(&mut arm.body, setters, local, looping, has); },
                SK::Expr(Expr { k: EK::Call(_, _, a, Callee::User(id)), .. }) if looping && a.len() == 3 => {
                    let Some(l) = setters.get(id) else { continue };
                    if !var(&a[0]).is_some_and(|v| local.contains(&v)) || a[2].ty != l.ty || !simple(&a[1]) { continue; }
                    let mut l = l.clone();
                    let EK::Index(x, k) = &mut l.k else { unreachable!() };
                    let r = a.pop().unwrap();
                    **k = a.pop().unwrap();
                    **x = a.pop().unwrap();
                    l.sp = s.sp;
                    s.k = SK::Assign(l, None, r);
                    *has |= has::STORE;
                }
                SK::Expr(Expr { k: EK::Call(_, _, a, Callee::User(id)), .. }) if looping && a.len() == 2 => {
                    let Some(l) = setters.get(id) else { continue };
                    if !var(&a[0]).is_some_and(|v| local.contains(&v)) || a[1].ty != l.ty || !matches!(l.k, EK::Field(..)) { continue; }
                    let mut l = l.clone();
                    let EK::Field(x, _, field, _) = &mut l.k else { unreachable!() };
                    let r = a.pop().unwrap();
                    **x = a.pop().unwrap();
                    *field = s.sp;
                    l.sp = s.sp;
                    s.k = SK::Assign(l, None, r);
                    *has |= has::STORE;
                }
                _ => {}
            }
        }
    }
    for f in &mut p.funcs {
        let local = own_vars(&f.body);
        if !local.is_empty() { block(&mut f.body, &setters, &local, false, &mut f.has); }
    }
}

/// Added to the address of an expression in `Keep::asked`, where it is asked for as a value that moves (`Keep::made`) or
/// as one that is taken out (`Keep::outs`): the same call may also be one of `Keep::calls`
const MADE: usize = 1;
const OUT: usize = 2;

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
    /// pushes into older arrays (the call expression)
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
    fn ask<T>(&self, at: &T, to: Option<Target>) -> Option<Target> {
        if to.is_some() {
            self.asked.borrow_mut().insert(at as *const T as usize);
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
        let all = self.stores.keys().map(|s| *s as usize).chain(self.pushes.keys().chain(self.calls.keys()).map(|e| *e as usize));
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
        self.ask(s, t)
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
        self.ask(e, t)
    }
    pub fn of_call(&self, e: &Expr) -> Option<Target> {
        let t = self.calls.get(&(e as *const Expr)).copied();
        self.ask(e, t)
    }
    /// The shape of what a store replaces, when it frees that
    pub fn of_drop(&self, s: &Stmt) -> Option<&[i32]> {
        self.drops.get(&(s as *const Stmt)).or_else(|| self.discard.get(&(s as *const Stmt)).map(|d| &d.2)).map(|v| v.as_slice())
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
    /// every `let` with its value and the loops around it
    lets: Vec<(&'a Stmt, usize, &'a Expr, Vec<*const Stmt>)>,
    /// the variable of each `for x in a` with a (not one that makes its items, see `lazy_split`), and each `let` that never
    /// changes with its value
    items: HashMap<usize, &'a Expr>,
    names: Vec<(usize, &'a Expr)>,
    /// variables with more than one `let`: each line of `parallel { }` has one in its task and one for a single thread
    twice: HashSet<usize>,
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
    let takes = facts.pkeep[me];
    let mut loops = vec![];
    could(facts, &f.body, &mut loops);
    if loops.is_empty() && !takes {
        return Keep::default();
    }
    let mut w = Walk { p, facts, me, body: HashMap::default(), returns: vec![], decl: HashMap::default(), sites: vec![], lets: vec![], items: HashMap::new(), names: vec![], twice: HashSet::new(), born: HashSet::new(), outer: HashSet::new(), conditional: HashMap::new(), takes: vec![], regions: region_loops(&f.body) };
    w.block(&f.body, &mut vec![]);
    // variables made by this run of the function: their data is as old as their declaration
    let own = own_vars(&f.body);
    if !takes {
        w.born(f, &own, &loops);
    } else {
        w.born_outer(f, &own);
    }
    // candidates: loops that only keep through stores, and make something else that can be freed
    let mut keep: Vec<*const Stmt> = vec![];
    let known: HashSet<usize, Quickly> = w.sites.iter().map(Site::at).collect();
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
    for (s, cond, body, stores) in loops {
        // a store that is in no site would stay in the arena of the round: then the loop frees nothing
        if !stores.iter().all(|a| known.contains(a)) {
            continue;
        }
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
            // a call that moves a value into older data (`moved_params`) must get a new one
            if site.call.is_some() {
                if !w.hands_new(site.value) {
                    drop = Some(t);
                    break;
                }
                continue;
            }
            // only the arena below a loop of this function takes what a call made (`Keep::made`)
            let ok = |e: &Expr| if matches!(to, Target::Loop(_)) { w.keepable(e, keep[t]) } else { w.keeps_as_is(e, keep[t]) };
            if site.boxed || !ok(site.value) || site.key.is_some_and(|k| !ok(k)) {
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
        if let Some(t) = w.target(site, &keep, &own, takes) {
            // a call that stores by itself gives no value to this site; and what goes to the caller's arena is copied
            // or made there (`strict`)
            // in a function that takes the caller's arena, a value that is not made there by its literal was made by a call
            if let (None, Target::Outer) = (site.call, t) {
                if !strict(site.value, &facts.values) && (w.made(site.value) || w.handed(site.value)) {
                    k.made.insert(site.value, moved(p, &site.value.ty, &HashSet::new()));
                }
            }
            if let (None, Target::Loop(n)) = (site.call, t) {
                if !w.keeps_as_is(site.value, keep[n]) {
                    // A shallow copy owns its outer array only. Its rows
                    // already live in the enclosing arena or an older one.
                    let borrowed = shallow_copy(site.value).map(|(_, row)| format!("{row:?}")).into_iter().collect();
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
    let shared = frees(p, &w, &mut k, &keep, &own);
    if takes && keep.is_empty() {
        kdrops(p, &w, &shared, &own, &mut k);
    }
    if callees {
        dcalls(p, facts, &w, &shared, &mut k);
    }
    inner(p, f, &w, &shared, &mut k);
    k
}

/// Can every store of `f` into data that may be older than the function take its value to any older arena?
/// Then `f` may be one of `Facts::pkeep` (the stores whose root is no data of `f`'s own go to the caller's arena).
pub fn dyn_ok(p: &Prog, f: &Func, own: &Ids, values: &Vals, moved: &[bool], young: &dyn Fn(&Expr) -> bool) -> bool {
    let mut sites = vec![];
    collect(&f.body, false, &mut sites);
    // `let b = [..]` for the one store that takes it: made in the caller's arena (`Walk::born_outer`)
    let tops: HashSet<usize> = (0..f.body.len()).filter_map(|i| born_top(p, values, f, i).map(|(v, _)| v)).collect();
    fn root(e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, x) => Some(*x),
            EK::Field(x, ..) | EK::Index(x, _) => root(x),
            _ => None,
        }
    }
    sites.iter().all(|(place, whole, value, key, boxed, looped)| {
        // the data of such a b is the caller's: what goes into it must be fit for the caller's arena
        let born = root(place).is_some_and(|v| tops.contains(&v));
        let mine = !born && (*whole || var(place).is_some_and(|v| own.contains(&v)) || young(place));
        // a value that a call made new (`made`) moves to the caller's arena (tn_keep_made); not in a loop, which would
        // then no longer free its own rounds (only the arena below a loop of the function takes such a value)
        // and so does a parameter that the function only hands on (`moved_params`), whose callers pass new values
        let ok = |e: &Expr| strict(e, values) || !*looped && (new_value(p, values, e, 0) && movable(p, &e.ty) || var(e).is_some_and(|v| tops.contains(&v) || moved.get(v) == Some(&true)));
        let r = mine || !*boxed && ok(value) && key.is_none_or(|k| strict(k, values));
        if !r && std::env::var("FLEDGE_MC").is_ok() {
            eprintln!("mc-site {}: {:?} <- {:?} tops={:?}", f.name, place.k, value.k, tops);
        }
        r
    })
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
                SK::Expr(e) if matches!(&e.k, EK::Call(_, _, _, Callee::Builtin(B::Push))) => at.push(e as *const Expr as usize),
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
/// The stores of a body: (what it stores into, the place is a variable, value, map key, boxed, in a loop)
type Store<'a> = (&'a Expr, bool, &'a Expr, Option<&'a Expr>, bool, bool);
fn collect<'a>(b: &'a [Stmt], looped: bool, out: &mut Vec<Store<'a>>) {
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
                    out.push((root, whole, r, key, boxed, looped));
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    out.push((&a[0], false, &a[1], None, false, looped));
                }
            }
            _ => {}
        }
        let looped = looped || matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..));
        for b in blocks(s) {
            collect(b, looped, out);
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
        _ => false,
    }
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
    for site in w.sites.iter().filter(|s| k.drops.contains_key(&s.stmt)) {
        let (Target::Loop(t) | Target::OuterOr(t)) = k.stores[&site.stmt] else { continue };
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
                Holder::Of(ty) => !holds(p, ty, &frees[t], &mut HashSet::new()),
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
fn holds(p: &Prog, t: &Ty, of: &HashSet<String>, seen: &mut HashSet<String>) -> bool {
    match t {
        Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::Bool | Ty::Void => return false,
        Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32 => return false,
        // what is behind a handle is not data of a region
        _ if t.counted() => {}
        // what is behind these is not known
        Ty::Ptr | Ty::Fn(..) | Ty::Param(..) | Ty::Handle(..) | Ty::Err => return true,
        Ty::Str | Ty::Obj | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(..) => {}
    }
    let name = format!("{t:?}");
    if of.contains(&name) {
        return true;
    }
    if !seen.insert(name) {
        return false;
    }
    match t {
        Ty::Arr(x) => holds(p, x, of, seen),
        Ty::Map(k, x) => holds(p, k, of, seen) || holds(p, x, of, seen),
        Ty::Struct(s) => p.structs[*s].tys.iter().any(|x| holds(p, x, of, seen)),
        Ty::Enum(e, _) => p.enums[*e].variants.iter().any(|v| v.tys.iter().any(|x| holds(p, x, of, seen))),
        _ => false,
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
/// A function that takes the arena of its caller and has no keep loop of its own: what a store there replaces (`all.cur =
/// parse(line)`) can be freed like in a keep loop of the caller (spec/memory.md, "Replaced values"), when the caller lets
/// it (`Keep::dcalls`). Only plain stores of fields, array items and map values (`m[k] = t`: the key stays): not with an
/// operator, not of boxed numbers, and not in a function that calls another one that keeps (what that one stores may
/// share a value here).
fn kdrops(p: &Prog, w: &Walk, shared: &HashSet<String>, own: &Ids, k: &mut Keep) {
    // a call of a function that stores only numbers and texts (copied) shares no value here
    let flat = |c: &*const Expr| matches!(&unsafe { &**c }.k, EK::Call(_, _, _, Callee::User(g)) if flat_stores(p, w.facts, *g, &mut HashSet::new()));
    if std::env::var("FLEDGE_MC").is_ok() {
        let names: Vec<String> = k.calls.keys().map(|c| match &unsafe { &**c }.k { EK::Call(_, _, _, Callee::User(g)) => format!("{}:{}", p.funcs[*g].name, flat_stores(p, w.facts, *g, &mut HashSet::new())), _ => "?".into() }).collect();
        eprintln!("mc-kdrops {}: calls {:?} pushes {:?}", p.funcs[w.me].name, names, k.pushes.values().collect::<Vec<_>>());
    }
    if !k.calls.keys().all(flat) || !k.pushes.is_empty() && k.pushes.values().any(|t| *t != Target::Outer) {
        return;
    }
    let outer = |s: &Site| k.stores.get(&s.stmt) == Some(&Target::Outer);
    if w.sites.iter().any(|s| outer(s) && (s.key.is_some() && s.place.is_some_and(|(_, op)| op.is_some()) || s.boxed || s.text)) {
        return;
    }
    let mut drops = vec![];
    for site in w.sites.iter().filter(|s| outer(s) && s.push.is_none()) {
        let Some((l, None)) = site.place else { continue };
        if !matches!(&l.k, EK::Field(..) | EK::Index(..)) {
            continue;
        }
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        if s.node(p.place(l)) == 0 {
            continue;
        }
        k.kdrops.extend(s.at.into_keys());
        drops.push((site.stmt, s.v));
    }
    k.drops.extend(drops);
    // what `pop` and `remove` take out of an array there (it cannot be stored again here: see `dyn_ok`), and what a
    // `remove(m, k)` of its own statement takes out of a map, with its text key
    for site in &w.takes {
        let (Some(Target::Outer), Some((ty, key))) = (w.target(site, &[], own, true), taken(site.value)) else { continue };
        let EK::Call(_, _, a, _) = &site.value.k else { continue };
        let map = matches!(a[0].ty, Ty::Map(..)) && matches!(&unsafe { &*site.stmt }.k, SK::Expr(e) if std::ptr::eq(e, site.value));
        if !(map || matches!(a[0].ty, Ty::Arr(_)) && !key) || ty.is_128() || p.is_value(ty) && !key {
            continue;
        }
        let mut s = Shape { p, shared, moves: false, v: vec![0], at: HashMap::new() };
        let v = if p.is_value(ty) { vec![] } else if s.node(ty) == 0 { if !key { continue } vec![] } else { s.v };
        k.kdrops.extend(s.at.into_keys());
        if key {
            k.kdrops.insert(format!("{:?}", Ty::Str));
        }
        k.outs.insert(site.value, (Target::Outer, v));
    }
}
/// The calls of a keep loop to functions that may free what they replace in its arena (`kdrops`): the loop lets them when
/// none of those types can be held elsewhere by what the loop keeps (`shared`). Then the loop frees (`reuse`).
fn dcalls(p: &Prog, facts: &Facts, w: &Walk, shared: &HashSet<String>, k: &mut Keep) {
    let mut asked: HashMap<usize, HashSet<String>> = HashMap::new();
    for site in &w.sites {
        let (Some(c), EK::Call(_, _, _, Callee::User(g))) = (site.call, &site.value.k) else { continue };
        let Some(&Target::Loop(t)) = k.calls.get(&c) else { continue };
        let types = asked.entry(*g).or_insert_with(|| plan_in(p, facts, &p.funcs[*g], *g, false).kdrops);
        if std::env::var("FLEDGE_MC").is_ok() {
            eprintln!("mc-dcalls {} -> {}: frees {:?} shared {:?}", p.funcs[w.me].name, p.funcs[*g].name, types, shared);
        }
        if !types.is_empty() && types.is_disjoint(shared) {
            k.dcalls.insert(c);
            k.reuse.insert(t);
        }
    }
}
fn frees(p: &Prog, w: &Walk, k: &mut Keep, keep: &[*const Stmt], own: &Ids) -> HashSet<String> {
    let mut shared = HashSet::new();
    for site in w.sites.iter().filter(|s| k.stores.contains_key(&s.stmt) || s.push.is_some_and(|e| k.pushes.contains_key(&e))) {
        // what a call made for this store, and a variable born for it, has no other place
        if !k.made.contains_key(&(site.value as *const Expr)) {
            aliases(site.value, &w.born, &mut shared);
        } else if let Some((_, row)) = shallow_copy(site.value) {
            // A row can now be reached from two grids. Neither an outer
            // replacement nor a direct row assignment can release it.
            shared.insert(format!("{row:?}"));
        }
        if let Some(key) = site.key {
            aliases(key, &w.born, &mut shared);
        }
    }
    // a loop that calls a function storing into older data (`Keep::calls`) frees nothing: what the function
    // stores may share a value of the loop
    let calls: HashSet<usize> = w.sites.iter().filter(|s| s.call.is_some_and(|c| k.calls.contains_key(&c))).flat_map(|s| s.around.iter().filter_map(|l| k.loops.get(l).copied())).collect();
    for site in &w.sites {
        // only in a loop of this function
        let Some(&(Target::Loop(t) | Target::OuterOr(t))) = k.stores.get(&site.stmt) else { continue };
        if calls.contains(&t) || site.push.is_some() || site.text || site.once_in(&k.loops, t) {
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
        let map = matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
        let sh = if map && (ty.is_128() || p.is_value(ty)) { boxed(p, ty) } else { shape(p, ty, &shared) };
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
        if calls.contains(&t) {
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
        Target::OuterOr(n) if k.reuse.contains(n) => Some(*n),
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
        EK::Array(v) | EK::Variant(_, _, v) => v.iter().for_each(|x| aliases(x, born, shared)),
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

/// A copy of a grid of numbers shares only the row pointers. Restrict
/// the rows to scalars so there are no other reachable heap types.
fn shallow_copy(e: &Expr) -> Option<(&Expr, &Ty)> {
    let EK::Call(_, _, a, Callee::Builtin(B::Copy)) = &e.k else { return None };
    let Ty::Arr(row) = &e.ty else { return None };
    if !matches!(&**row, Ty::Arr(t) if scalar(t)) { return None; }
    Some((&a[0], row))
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
/// - array: ARR, item size, shape of an item (items that are pointers)
/// - struct: STRUCT, size, number of pointer fields, then offset and shape of each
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
                self.v.extend([ARR, self.size(x) as i32, 0]);
                let c = self.node(x);
                self.v[i as usize + 2] = c;
            }
            Ty::Map(k, x) => {
                let boxed = x.is_128() || self.p.is_value(x);
                self.v.extend([MAP, (**k == Ty::Str) as i32, 0, if boxed { box_size(self.p, x) as i32 } else { 0 }]);
                if !boxed {
                    let c = self.node(x);
                    self.v[i as usize + 2] = c;
                }
            }
            Ty::Struct(s) => {
                let st = &self.p.structs[*s];
                let f: Vec<(i32, Ty)> = (0..st.tys.len()).filter(|j| self.heap(&st.tys[*j])).map(|j| (st.vat.off[j], st.tys[j].clone())).collect();
                self.v.extend([STRUCT, st.vat.size.max(8) as i32, f.len() as i32]);
                self.fields(&f);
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
                    self.fields(&f);
                }
            }
            _ => unreachable!(),
        }
        i
    }
    /// Offsets and shapes of pointer fields: room first, as a part may refer back to this shape
    fn fields(&mut self, f: &[(i32, Ty)]) {
        let at = self.v.len();
        for (o, _) in f {
            self.v.extend([*o, 0]);
        }
        for (j, (_, t)) in f.iter().enumerate() {
            let c = self.node(t);
            self.v[at + 2 * j + 1] = c;
        }
    }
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
        if let SK::Return(v) = &s.k {
            self.returns.push((s, around.clone(), v.as_ref()));
        }
        for (e, _) in exprs(s) {
            self.take(e, s, around);
        }
        match &s.k {
            SK::Let(_, _, _, false, _, e, id) => {
                self.lets.push((s, *id, e, around.clone()));
                self.names.push((*id, e));
            }
            SK::Assign(l, op, r) => {
                let text = op.is_none() && l.ty == Ty::Str && matches!(l.k, EK::Var(..));
                let (root, whole, key, boxed) = match &l.k {
                    EK::Var(_, id) => (Some(*id), true, None, false),
                    EK::Index(x, k) if matches!(x.ty, Ty::Map(..)) => (var(x), false, Some(&**k), l.ty.is_128()),
                    EK::Field(x, ..) | EK::Index(x, _) => (var(x), false, None, false),
                    _ => (None, false, None, false),
                };
                let map = key.is_some();
                if !scalar(&l.ty) || map {
                    self.sites.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], around: around.clone(), root, whole, into: Some(l), value: r, key, boxed, text, place: Some((l, *op)) });
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    let v = &a[1];
                    self.sites.push(Site { stmt: s, once: None, push: Some(e), call: None, args: vec![], around: around.clone(), root: var(&a[0]), whole: false, into: Some(&a[0]), value: v, key: None, boxed: false, text: false, place: None });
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
    fn calls(&mut self, s: &'a Stmt, e: &'a Expr, around: &[*const Stmt]) {
        if let EK::Call(_, _, a, Callee::User(f)) = &e.k {
            if self.facts.pkeep[*f] {
                let sum = &self.facts.links.sums[*f];
                // the arguments it stores into; none when it also stores somewhere else
                let args = a.iter().zip(&sum.writes).filter(|(_, w)| **w && !sum.wild).map(|(x, _)| x).collect();
                self.sites.push(Site { stmt: s, once: None, push: None, call: Some(e), args, around: around.to_vec(), root: None, whole: false, into: None, value: e, key: None, boxed: false, text: false, place: None });
            }
        }
        parts(e, &mut |x| self.calls(s, x, around));
    }
    /// The arena that takes the stores of a site: the saved arena of a keep loop (an index into `keep`), or the
    /// caller's in a function that `takes` one
    fn target(&self, site: &Site, keep: &[*const Stmt], own: &Ids, takes: bool) -> Option<Target> {
        // b of `born_outer`, and every store into its data: they go where b is
        if site.root.is_some_and(|v| self.outer.contains(&v)) {
            return takes.then_some(Target::Outer);
        }
        let ks: Vec<usize> = site.around.iter().filter_map(|l| keep.iter().position(|k| k == l)).collect();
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
    /// `let b = array(n, 0)`, then `slots[k] = b`: the value of b is made where that store keeps its data, so that the
    /// round may end. From there on b counts as older data: as old as what the store goes into. Only where all of this
    /// shows at the place itself:
    /// - the `let`, the only one of b, and after it the store stand directly in the body of the same loop, and not in a part
    ///   of parallel code
    /// - the value is a literal, made by a call (`made`) or taken out of older data (`let b = pop(a)`)
    /// - apart from the store b is only used in the ways of `only_used`
    /// A new way to use a variable is not in that list, so it makes the loop free nothing.
    /// `born` for the body of a function that stores into the data of its parameters, outside its loops (`born_top`):
    /// b is made in the caller's arena (`tn_ks`) when the store goes there, and is then as old as that data, so that
    /// the function may free what the store replaces (`kdrops`).
    fn born_outer(&mut self, f: &'a Func, own: &Ids) {
        for i in 0..f.body.len() {
            let Some((v, at)) = born_top(self.p, self.facts.values(), f, i) else { continue };
            let Some(site) = self.sites.iter().find(|s| std::ptr::eq(s.stmt, at)) else { continue };
            if site.call.is_some() || site.boxed || site.key.is_some() || !site.around.is_empty() || self.target(site, &[], own, true) != Some(Target::Outer) {
                continue;
            }
            let SK::Let(.., e, _) = &f.body[i].k else { continue };
            self.decl.insert(v, vec![]);
            self.born.insert(v);
            self.outer.insert(v);
            self.sites.push(Site { stmt: &f.body[i], once: None, push: None, call: None, args: vec![], around: vec![], root: Some(v), whole: true, into: None, value: e, key: None, boxed: false, text: false, place: None });
        }
    }
    fn born(&mut self, f: &Func, own: &Ids, loops: &[Could<'a>]) {
        fn count(e: &Expr, n: &mut HashMap<usize, usize>) {
            match &e.k {
                EK::Var(_, v) => *n.entry(*v).or_default() += 1,
                _ => parts(e, &mut |x| count(x, n)),
            }
        }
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
                if around.is_empty() || self.twice.contains(v) || !heap || !(literal || takes(e) || self.made(e)) || f.locals.get(*v) != Some(&e.ty) {
                    return false;
                }
                let mut at = self.sites.iter().filter(|s| stores(s.value, *v));
                let Some(site) = at.next() else { return false };
                let mut n = HashMap::new();
                count(site.value, &mut n);
                let Some(body) = loops.iter().find(|l| Some(&l.0) == around.last()).map(|l| l.2) else { return false };
                let place = |x: &Stmt| body.iter().position(|y| std::ptr::eq(x, y));
                let order = place(s).zip(body.iter().position(|y| std::ptr::eq(site.stmt, y)));
                if at.next().is_some() || n.get(v) != Some(&1) || !only_used(&f.body, *v, site.stmt, self.facts.values()) {
                    return false;
                }
                if order.is_some_and(|(a, b)| a < b) { return true; }
                // let x = pop(a); if cond { push(b, x) }. Keep the evaluation order. Only
                // this push can see x. When skipped, its false arm drops x instead.
                if !takes(e) || site.push.is_none() || var(site.value) != Some(*v) { return false; }
                let Some(next) = place(s).and_then(|i| body.get(i + 1)) else { return false };
                let SK::If(_, yes, no) = &next.k else { return false };
                if !no.is_empty() || yes.len() != 1 || !std::ptr::eq(site.stmt, &yes[0]) { return false; }
                fn reads(b: &[Stmt], n: &mut HashMap<usize, usize>) {
                    for s in b {
                        for (e, _) in exprs(s) { count(e, n); }
                        for part in blocks(s) { reads(part, n); }
                    }
                }
                n.clear();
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
            self.decl.insert(v, level);
            self.born.insert(v);
            self.sites.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], around, root: Some(v), whole: true, into: None, value: e, key: None, boxed: false, text: false, place: None });
        }
    }
    /// Did this expression make all of its value, so that nothing else refers to it or to a part of it, and no two
    /// parts of it are the same data? (Texts may be shared: a kept text is copied.) Such a value can be moved
    /// (`tn_keep_made`). Literals only when a call in them makes a part; others are made in place.
    fn made(&self, e: &Expr) -> bool {
        self.new_value(e, 0) && movable(self.p, &e.ty)
    }
    /// A parameter of this function that it only hands on (`moved_params`): its callers made it new
    fn handed(&self, e: &Expr) -> bool {
        var(e).is_some_and(|v| self.facts.moved[self.me].get(v) == Some(&true))
    }
    /// Does a call give each parameter that the function moves into older data a new value? (`hands_new`)
    fn hands_new(&self, call: &Expr) -> bool {
        hands_new(self.p, self.facts.values(), &self.facts.moved, self.me, call)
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
        self.keeps_as_is(e, l) || self.made(e) || self.region_made(e, l) || shallow_copy(e).is_some_and(|(source, _)| self.old(source, l))
    }
    /// In a region of a call (`regions.rs`): what the call gives back when its function makes all of it
    fn region_made(&self, e: &Expr, l: *const Stmt) -> bool {
        self.regions.contains(&l) && self.new_result(e) && movable(self.p, &e.ty)
    }
    fn keeps_as_is(&self, e: &Expr, l: *const Stmt) -> bool {
        // a str is copied, an objc.id and a handle get a reference of the older arena (tn_keep_obj, tn_keep_handle)
        if scalar(&e.ty) || e.ty == Ty::Str || e.ty == Ty::Obj || e.ty.counted() {
            return true;
        }
        match &e.k {
            EK::Struct(_, v) => v.iter().all(|i| self.keeps_as_is(&i.val, l)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| self.keeps_as_is(x, l)),
            EK::Map(v) => v.is_empty(),
            _ => self.old(e, l),
        }
    }
    /// A value that was there before loop `l` began
    fn old(&self, e: &Expr, l: *const Stmt) -> bool {
        match &e.k {
            EK::Var(_, id) => !self.decl.get(id).is_some_and(|d| d.contains(&l)),
            EK::Field(x, ..) | EK::Index(x, _) => self.old(x, l),
            // taken out of older data: in its arena, or older
            EK::Call(_, _, a, Callee::Builtin(B::Pop | B::Remove)) => self.old(&a[0], l),
            _ => false,
        }
    }
    /// Does the store go into data that was made in the same round of loop `l`, and is gone with it?
    fn round(&self, s: &Site, l: *const Stmt) -> bool {
        self.body.get(&l).is_some_and(|b| s.into.is_some_and(|x| self.facts.links.young_in(*b, x)))
    }
    /// Does a round replace a value in older data that it may free (see `frees`)? Then it needs the side arena
    /// even when it makes nothing else.
    /// Notes each `pop` and `remove` of the expression, but not those of an inline function, whose variables are its own
    fn take(&mut self, e: &'a Expr, s: &'a Stmt, around: &[*const Stmt]) {
        if let (Some(_), EK::Call(_, _, a, _)) = (taken(e), &e.k) {
            self.takes.push(Site { stmt: s, once: None, push: None, call: None, args: vec![], around: around.to_vec(), root: var(&a[0]), whole: false, into: Some(&a[0]), value: e, key: None, boxed: false, text: false, place: None });
        }
        if !matches!(e.k, EK::Fun(..)) {
            let mut v = vec![];
            parts(e, &mut |x| v.push(x));
            v.into_iter().for_each(|x| self.take(x, s, around));
        }
    }
    fn replaces(&self, l: *const Stmt) -> bool {
        // only when the new value takes memory: a loop that moves values around (`a[i] = a[j]`) frees nothing
        let makes = |s: &Site| s.around.contains(&l) && s.call.is_none() && !self.round(s, l) && (self.facts.expr(s.value).makes || self.born.iter().any(|v| stores(s.value, *v)));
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
                    // `v = upper(t)`: v keeps one buffer and copies the text into it (`Keep::texts`)
                    place || self.junk(site.value) || site.text && self.facts.expr(site.value).makes
                }
                None => exprs(s).iter().any(|(e, _)| self.facts.expr(e).makes),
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
            if f.ext.is_some() || !one_place(p, &e.ty, true, &mut of) {
                return false;
            }
            let reach = |t: &Ty| holds(p, t, &of, &mut HashSet::new());
            !f.locals[..f.nparams].iter().any(reach) && !calls(p, *g).iter().any(|t| reach(t))
        }
        // as a call of a function: of each function that the program makes a value of this type of (`fresh_fn`)
        EK::CallFn(g, _) => fresh_fn(p, values, &g.ty) && one_place(p, &e.ty, true, &mut HashSet::new()),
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
    if fs.is_empty() || scalar(r) || !one_place(p, r, true, &mut of) {
        return false;
    }
    let reach = |t: &Ty| holds(p, t, &of, &mut HashSet::new());
    fs.iter().all(|(h, caps)| {
        let f = &p.funcs[*h];
        // the first parameter of a function made from an inline function is the function value itself: what it gives is
        // made anew by this same rule
        let params = &f.locals[..f.nparams];
        let params = if params.first() == Some(t) { &params[1..] } else { params };
        f.ext.is_none() && !caps.iter().any(reach) && !params.iter().any(reach) && !calls(p, *h).iter().any(|t| reach(t))
    })
}
/// `let b = [..]` directly in the body of a function, then one store of b into other data after it, also directly in the
/// body (`all.cur = b`): b and the store's address, when b is used only so. Then a function that stores into the data of
/// its parameters (`Facts::pkeep`) makes b in the arena of that data (`Walk::born_outer`), as `born` does in a loop.
fn born_top<'a>(p: &Prog, values: &Vals, f: &'a Func, i: usize) -> Option<(usize, &'a Stmt)> {
    fn count(e: &Expr, v: usize, n: &mut usize) {
        match &e.k {
            EK::Var(_, x) => *n += usize::from(*x == v),
            _ => parts(e, &mut |x| count(x, v, n)),
        }
    }
    fn lets(b: &[Stmt], v: usize, n: &mut usize) {
        for s in b {
            *n += usize::from(matches!(s.k, SK::Let(.., x) if x == v));
            blocks(s).into_iter().for_each(|b| lets(b, v, n));
        }
    }
    if f.name.contains(" parallel ") {
        return None;
    }
    let SK::Let(.., e, v) = &f.body.get(i)?.k else { return None };
    let heap = matches!(e.ty, Ty::Arr(_) | Ty::Struct(_)) && !plain(&e.ty, values);
    let literal = matches!(e.k, EK::Struct(..) | EK::Array(_));
    if !heap || !(literal || new_value(p, values, e, 0) && movable(p, &e.ty)) || f.locals.get(*v) != Some(&e.ty) {
        return None;
    }
    let mut n = 0;
    lets(&f.body, *v, &mut n);
    if n != 1 {
        return None;
    }
    let at = f.body[i + 1..].iter().find(|s| match &s.k {
        SK::Assign(_, _, r) => stores(r, *v),
        SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push)), .. }) => stores(&a[1], *v),
        _ => false,
    })?;
    let (place, value) = match &at.k {
        SK::Assign(l, None, r) => (l, r),
        SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push)), .. }) => (&a[0], &a[1]),
        _ => return None,
    };
    let mut n = 0;
    count(value, *v, &mut n);
    let keyed = matches!(&place.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
    (n == 1 && !keyed && !matches!(place.k, EK::Var(..)) && only_used(&f.body, *v, at, values)).then_some((*v, at))
}
/// Is variable `v` used only in these ways, apart from the store `at` of its value: a number, text or other plain value is
/// read out of its data, something is stored or pushed into its data (a site of its own), or one of a few built-ins that
/// only read or reorder its items? So no other name, function, closure, parallel part or second place gets its data.
fn only_used(b: &[Stmt], v: usize, at: *const Stmt, values: &Vals) -> bool {
    fn root(e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, x) => Some(*x),
            EK::Field(x, ..) | EK::Index(x, _) => root(x),
            _ => None,
        }
    }
    /// the indices of a place
    fn inside(e: &Expr, v: usize, values: &Vals) -> bool {
        match &e.k {
            EK::Field(x, ..) => inside(x, v, values),
            EK::Index(x, i) => inside(x, v, values) && uses(i, v, values),
            _ => true,
        }
    }
    fn none(e: &Expr, v: usize) -> bool {
        let mut ok = !matches!(e.k, EK::Var(_, x) if x == v);
        parts(e, &mut |x| ok &= none(x, v));
        ok
    }
    fn uses(e: &Expr, v: usize, values: &Vals) -> bool {
        let mine = |e: &Expr| root(e) == Some(v);
        match &e.k {
            EK::Var(_, x) => *x != v,
            EK::Field(..) | EK::Index(..) if mine(e) => (e.ty == Ty::Str || plain(&e.ty, values)) && inside(e, v, values),
            EK::Fun(..) => none(e, v),
            EK::Call(_, _, a, Callee::Builtin(B::Len | B::Push | B::Join | B::Contains | B::Has | B::Sum | B::Sort | B::Reverse)) => {
                a.iter().enumerate().all(|(i, x)| if i == 0 && mine(x) { inside(x, v, values) } else { uses(x, v, values) })
            }
            _ => {
                let mut ok = true;
                parts(e, &mut |x| ok &= uses(x, v, values));
                ok
            }
        }
    }
    b.iter().all(|s| {
        let here = match &s.k {
            // the store itself, whose value holds v once: its place must not
            SK::Assign(l, ..) if std::ptr::eq(s, at) => none(l, v),
            SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push)), .. }) if std::ptr::eq(s, at) => none(&a[0], v),
            _ if std::ptr::eq(s, at) => false,
            SK::Assign(l, _, r) if root(l) == Some(v) => !matches!(l.k, EK::Var(..)) && inside(l, v, values) && uses(r, v, values),
            _ => exprs(s).into_iter().all(|(e, _)| uses(e, v, values)),
        };
        here && blocks(s).into_iter().all(|b| only_used(b, v, at, values))
    })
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
fn movable(p: &Prog, t: &Ty) -> bool {
    fn go(p: &Prog, t: &Ty, seen: &mut HashSet<String>) -> bool {
        if p.is_value(t) || scalar(t) && *t != Ty::Ptr || t.is_128() || *t == Ty::Str {
            return true;
        }
        if !seen.insert(format!("{t:?}")) {
            return true;
        }
        match t {
            Ty::Arr(x) => go(p, x, seen),
            // boxes of map values and unsigned keys are not in the shape
            Ty::Map(k, x) => **k != Ty::U64 && !x.is_128() && !p.is_value(x) && go(p, k, seen) && go(p, x, seen),
            Ty::Struct(s) => p.structs[*s].tys.iter().all(|x| go(p, x, seen)),
            Ty::Enum(e, 0) => p.enums[*e].variants.iter().all(|v| v.tys.iter().all(|x| go(p, x, seen))),
            _ => false,
        }
    }
    !p.is_value(t) && matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && go(p, t, &mut HashSet::new())
}
/// Does each part of a `t` that is not a text have a type of its own? Then no two parts are the same data. Arrays and
/// maps hold many parts of one type, so only texts and plain values in them will do. Collects the types in `of`.
fn one_place(p: &Prog, t: &Ty, top: bool, of: &mut HashSet<String>) -> bool {
    if p.is_value(t) || scalar(t) && *t != Ty::Ptr || t.is_128() || *t == Ty::Str {
        return !top;
    }
    let flat = |x: &Ty| *x == Ty::Str || p.is_value(x) || scalar(x) && *x != Ty::Ptr || x.is_128();
    if !of.insert(format!("{t:?}")) {
        return false;
    }
    match t {
        Ty::Arr(x) => flat(x),
        Ty::Map(k, x) => flat(k) && flat(x),
        Ty::Struct(s) => p.structs[*s].tys.iter().all(|x| one_place(p, x, false, of)),
        Ty::Enum(e, 0) => p.enums[*e].variants.iter().all(|v| v.tys.iter().all(|x| one_place(p, x, false, of))),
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

/// Parameters that a function only hands on to older data (`Facts::moved`): every use of one is the value of a store into
/// the data of another parameter (`c.m[k] = v`, `c.f = v`, `push(c.items, v)`) or an argument for such a parameter of
/// another function, and at most one of those uses runs in a call (none in a loop). A caller that gives it a new value
/// (`hands_new`) lets the store move that value to the arena of the data (`tn_keep_made`), as one that a call made; then
/// what the store replaces there can be freed (`kdrops`). A cache in a struct field: `fn put(c: C, k: int, v: [int])`.
pub fn moved_params(p: &Prog) -> Vec<Vec<bool>> {
    let mut m: Vec<Vec<bool>> = p.funcs.iter().map(|f| (0..f.nparams).map(|j| f.ext.is_none() && !f.is_test && movable(p, &f.locals[j])).collect()).collect();
    loop {
        let mut changed = false;
        for i in 0..p.funcs.len() {
            for j in 0..p.funcs[i].nparams {
                if m[i][j] && !hands_on(p, &m, i, j) {
                    m[i][j] = false;
                    changed = true;
                }
            }
        }
        if !changed {
            return m;
        }
    }
}
fn hands_on(p: &Prog, m: &[Vec<bool>], i: usize, j: usize) -> bool {
    let f = &p.funcs[i];
    fn root(e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, x) => Some(*x),
            EK::Field(x, ..) | EK::Index(x, _) => root(x),
            _ => None,
        }
    }
    // the data of another parameter
    let other = |place: &Expr| root(place).is_some_and(|r| r < f.nparams && r != j);
    fn args(e: &Expr, j: usize, m: &[Vec<bool>], ok: &mut HashSet<*const Expr>) {
        if let EK::Call(_, _, a, Callee::User(g)) = &e.k {
            for (q, x) in a.iter().enumerate() {
                if var(x) == Some(j) && m[*g].get(q) == Some(&true) {
                    ok.insert(x);
                }
            }
        }
        parts(e, &mut |x| args(x, j, m, ok));
    }
    fn uses(e: &Expr, j: usize, all: &mut Vec<*const Expr>) {
        if var(e) == Some(j) {
            all.push(e);
        }
        parts(e, &mut |x| uses(x, j, all));
    }
    fn walk(b: &[Stmt], j: usize, m: &[Vec<bool>], other: &dyn Fn(&Expr) -> bool, ok: &mut HashSet<*const Expr>, all: &mut Vec<*const Expr>) {
        for s in b {
            match &s.k {
                SK::Assign(l, None, r) if var(r) == Some(j) && matches!(l.k, EK::Field(..) | EK::Index(..)) && other(l) => {
                    ok.insert(r as *const Expr);
                }
                SK::Expr(e) => {
                    if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                        if a.len() == 2 && var(&a[1]) == Some(j) && other(&a[0]) {
                            ok.insert(&a[1]);
                        }
                    }
                }
                _ => {}
            }
            for (e, _) in exprs(s) {
                args(e, j, m, ok);
                uses(e, j, all);
            }
            blocks(s).into_iter().for_each(|b| walk(b, j, m, other, ok, all));
        }
    }
    let (mut ok, mut all) = (HashSet::new(), vec![]);
    walk(&f.body, j, m, &other, &mut ok, &mut all);
    if all.is_empty() || !all.iter().all(|e| ok.contains(e)) {
        return false;
    }
    let (out, on) = path(&f.body, j);
    out.max(on) <= 1
}
/// The most uses of variable `j` on a way through a block: on the ways that leave it (`return`), and on those that go on
/// after it (-1: none). A use in a loop counts as many.
fn path(b: &[Stmt], j: usize) -> (i32, i32) {
    fn count(e: &Expr, j: usize) -> i32 {
        let mut n = (var(e) == Some(j)) as i32;
        parts(e, &mut |x| n += count(x, j));
        n
    }
    fn deep(b: &[Stmt], j: usize) -> i32 {
        b.iter().map(|s| exprs(s).iter().map(|(e, _)| count(e, j)).sum::<i32>() + blocks(s).into_iter().map(|b| deep(b, j)).sum::<i32>()).sum()
    }
    let (mut out, mut on) = (0, 0);
    for s in b {
        if on < 0 {
            break;
        }
        let here: i32 = exprs(s).iter().map(|(e, _)| count(e, j)).sum();
        match &s.k {
            SK::Return(_) => {
                out = out.max(on + here);
                on = -1;
            }
            SK::Break | SK::Continue => {
                out = out.max(on + here);
                on = -1;
            }
            SK::While(..) | SK::For(..) | SK::Each(..) | SK::Conc(_) => {
                if here + blocks(s).into_iter().map(|b| deep(b, j)).sum::<i32>() > 0 {
                    return (2, 2);
                }
            }
            _ => {
                let bs = blocks(s);
                if bs.is_empty() {
                    on += here;
                    continue;
                }
                let base = on + here;
                let mut next = -1;
                for b in bs {
                    let (o, c) = path(b, j);
                    out = out.max(base + o);
                    if c >= 0 {
                        next = next.max(base + c);
                    }
                }
                on = next;
            }
        }
    }
    (out, on)
}
/// Does call `e` give each parameter that its function moves into older data (`moved_params`) a value that it made new,
/// or one that function `me` only hands on itself? Else the moved value would still be named where it came from.
pub fn hands_new(p: &Prog, values: &Vals, moved: &[Vec<bool>], me: usize, e: &Expr) -> bool {
    let EK::Call(_, _, a, Callee::User(g)) = &e.k else { return true };
    a.iter().enumerate().all(|(q, x)| {
        moved[*g].get(q) != Some(&true) || new_value(p, values, x, 0) && movable(p, &x.ty) || var(x).is_some_and(|v| moved[me].get(v) == Some(&true))
    })
}
/// Does every call in a body hand new values on (`hands_new`)?
pub fn hands_all_new(p: &Prog, values: &Vals, moved: &[Vec<bool>], me: usize, b: &[Stmt]) -> bool {
    fn go(p: &Prog, values: &Vals, moved: &[Vec<bool>], me: usize, e: &Expr) -> bool {
        let mut ok = hands_new(p, values, moved, me, e);
        parts(e, &mut |x| ok = ok && go(p, values, moved, me, x));
        ok
    }
    b.iter().all(|s| exprs(s).iter().all(|(e, _)| go(p, values, moved, me, e)) && blocks(s).into_iter().all(|b| hands_all_new(p, values, moved, me, b)))
}
/// Does function `g`, with the functions it calls that store into older data, store only numbers, plain values and texts
/// (which a store copies), so that nothing it stores can be a value that another store shares?
fn flat_stores(p: &Prog, facts: &Facts, g: usize, seen: &mut HashSet<usize>) -> bool {
    if !seen.insert(g) {
        return true;
    }
    let f = &p.funcs[g];
    if f.ext.is_some() || !facts.pkeep[g] {
        return false;
    }
    let one = |e: &Expr| e.ty == Ty::Str || plain(&e.ty, &facts.values);
    // or a value that the function makes new for the store: nothing else names it
    let tops: HashSet<usize> = (0..f.body.len()).filter_map(|i| born_top(p, &facts.values, f, i).map(|(v, _)| v)).collect();
    let new = |e: &Expr| one(e) || new_value(p, &facts.values, e, 0) && movable(p, &e.ty) || var(e).is_some_and(|v| tops.contains(&v));
    let mut sites = vec![];
    collect(&f.body, false, &mut sites);
    if !sites.iter().all(|(_, _, value, key, boxed, _)| !*boxed && new(value) && key.is_none_or(|k| one(k))) {
        return false;
    }
    fn calls(e: &Expr, out: &mut Vec<usize>) {
        if let EK::Call(_, _, _, Callee::User(g)) = &e.k {
            out.push(*g);
        }
        parts(e, &mut |x| calls(x, out));
    }
    fn all(b: &[Stmt], out: &mut Vec<usize>) {
        for s in b {
            exprs(s).iter().for_each(|(e, _)| calls(e, out));
            blocks(s).into_iter().for_each(|b| all(b, out));
        }
    }
    let mut called = vec![];
    all(&f.body, &mut called);
    // the others keep nothing (else `g` would be no `pkeep`)
    called.into_iter().filter(|c| facts.pkeep[*c]).all(|c| flat_stores(p, facts, c, seen))
}
