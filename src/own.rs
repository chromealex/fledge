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
use crate::fast::{blocks, chain, declares, exprs, own_data, parts, scalar, var, Facts};
use std::collections::{HashMap, HashSet};

/// Where a kept value goes: the arena below the side arena of keep loop number `0`.
pub type Target = usize;

#[derive(Default)]
pub struct Keep {
    /// keep loops and their numbers
    pub loops: HashMap<*const Stmt, usize>,
    /// assignments into older data
    pub stores: HashMap<*const Stmt, Target>,
    /// pushes into older arrays (the call expression)
    pub pushes: HashMap<*const Expr, Target>,
    /// str variables that such a store sets: they keep one buffer, which a new value overwrites while nothing
    /// else has seen the old one (the `own` flag of growing texts, see `tn_set_in`)
    pub texts: HashSet<usize>,
}
impl Keep {
    pub fn of_loop(&self, s: &Stmt) -> Option<usize> {
        self.loops.get(&(s as *const Stmt)).copied()
    }
    pub fn of_store(&self, s: &Stmt) -> Option<Target> {
        self.stores.get(&(s as *const Stmt)).copied()
    }
    pub fn of_push(&self, e: &Expr) -> Option<Target> {
        self.pushes.get(&(e as *const Expr)).copied()
    }
}

/// A store that may reach data older than a loop round
struct Site<'a> {
    stmt: *const Stmt,
    push: Option<*const Expr>,
    /// the loops around it, outermost first
    around: Vec<*const Stmt>,
    /// the variable at the root of the place, and whether the place is the variable itself
    root: Option<usize>,
    whole: bool,
    value: &'a Expr,
    key: Option<&'a Expr>,
    /// a map that stores 128-bit numbers in boxes
    boxed: bool,
    /// `v = text`, without an operator
    text: bool,
}

struct Walk<'a> {
    facts: &'a Facts,
    /// loops around the declaration of each variable, outermost first
    decl: HashMap<usize, Vec<*const Stmt>>,
    sites: Vec<Site<'a>>,
    /// loops that could keep, with their bodies and conditions
    loops: Vec<(*const Stmt, Option<&'a Expr>, &'a [Stmt])>,
}

pub fn plan(facts: &Facts, f: &Func) -> Keep {
    let mut w = Walk { facts, decl: HashMap::new(), sites: vec![], loops: vec![] };
    w.block(&f.body, &mut vec![]);
    // variables made by this run of the function: their data is as old as their declaration
    let (mut own, mut bad) = (HashSet::new(), HashSet::new());
    own_data(&f.body, &mut own, &mut bad);
    own.retain(|v| !bad.contains(v));
    // candidates: loops that only keep through stores, and make something else that can be freed
    let mut keep: Vec<*const Stmt> = vec![];
    for (s, cond, body) in &w.loops {
        if facts.cleans(*cond, body) {
            continue;
        }
        let (_, keeps) = facts.cleans_but_stores(*cond, body);
        if !keeps && w.waste(*s, *cond, body) {
            keep.push(*s);
        }
    }
    // a store that cannot be kept for its target takes the keep away from that loop; then targets change
    loop {
        let mut drop = None;
        for site in &w.sites {
            let Some(t) = w.target(site, &keep, &own) else { continue };
            if site.boxed || !w.keepable(site.value, keep[t]) || site.key.is_some_and(|k| !w.keepable(k, keep[t])) {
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
    let mut k = Keep::default();
    for (i, s) in keep.iter().enumerate() {
        k.loops.insert(*s, i);
    }
    for site in &w.sites {
        if let Some(t) = w.target(site, &keep, &own) {
            match site.push {
                Some(p) => k.pushes.insert(p, t),
                None => k.stores.insert(site.stmt, t),
            };
            if let (true, Some(v)) = (site.text, site.root) {
                k.texts.insert(v);
            }
        }
    }
    k
}

impl<'a> Walk<'a> {
    fn block(&mut self, b: &'a [Stmt], around: &mut Vec<*const Stmt>) {
        for s in b {
            self.stmt(s, around);
        }
    }
    fn stmt(&mut self, s: &'a Stmt, around: &mut Vec<*const Stmt>) {
        for v in declares(s) {
            self.decl.insert(v, around.clone());
        }
        match &s.k {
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
                    self.sites.push(Site { stmt: s, push: None, around: around.clone(), root, whole, value: r, key, boxed, text });
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    let v = &a[1];
                    self.sites.push(Site { stmt: s, push: Some(e), around: around.clone(), root: var(&a[0]), whole: false, value: v, key: None, boxed: false, text: false });
                }
            }
            _ => {}
        }
        let (cond, body): (Option<&'a Expr>, Option<&'a [Stmt]>) = match &s.k {
            SK::While(c, b) => (Some(c), Some(b)),
            SK::For(.., b, _) | SK::Each(.., b, _) => (None, Some(b)),
            _ => (None, None),
        };
        if let Some(body) = body {
            self.loops.push((s, cond, body));
            around.push(s);
            self.block(body, around);
            around.pop();
            return;
        }
        for b in blocks(s) {
            self.block(b, around);
        }
    }
    /// The keep loop whose saved arena takes the stores of a site, as an index into `keep`
    fn target(&self, site: &Site, keep: &[*const Stmt], own: &HashSet<usize>) -> Option<Target> {
        let ks: Vec<usize> = site.around.iter().filter_map(|l| keep.iter().position(|k| k == l)).collect();
        if ks.is_empty() {
            return None;
        }
        // how many keep loops are around the data the site stores into
        let level = match site.root {
            Some(v) if site.whole || own.contains(&v) => {
                self.decl.get(&v).map_or(0, |d| d.iter().filter(|l| keep.contains(l)).count())
            }
            _ => 0,
        };
        ks.get(level).copied()
    }
    /// Is a value stored from keep loop `l` safe in the arena below it?
    fn keepable(&self, e: &Expr, l: *const Stmt) -> bool {
        if scalar(&e.ty) || e.ty == Ty::Str {
            return true;
        }
        match &e.k {
            EK::Struct(_, v) => v.iter().all(|i| self.keepable(&i.val, l)),
            EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(|x| self.keepable(x, l)),
            EK::Map(v) => v.is_empty(),
            _ => self.old(e, l),
        }
    }
    /// A value that was there before loop `l` began
    fn old(&self, e: &Expr, l: *const Stmt) -> bool {
        match &e.k {
            EK::Var(_, id) => !self.decl.get(id).is_some_and(|d| d.contains(&l)),
            EK::Field(x, ..) | EK::Index(x, _) => self.old(x, l),
            _ => false,
        }
    }
    /// Does a round make something that it does not keep? Else a keep loop would only cost time.
    fn waste(&self, l: *const Stmt, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        if cond.is_some_and(|c| self.facts.expr(c).makes) {
            return true;
        }
        let sites: HashMap<*const Stmt, &Site> = self.sites.iter().filter(|s| s.around.contains(&l)).map(|s| (s.stmt, s)).collect();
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
                    place || self.junk(site.value)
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

/// `str(x)` of a number
fn number_text(e: &Expr) -> bool {
    matches!(&e.k, EK::Call(_, _, a, Callee::Builtin(B::Str)) if a.len() == 1 && scalar(&a[0].ty))
}
