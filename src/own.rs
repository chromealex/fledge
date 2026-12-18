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
use crate::fast::{blocks, chain, declares, exprs, own_data, parts, plain, scalar, var, Facts, Vals};
use std::collections::{HashMap, HashSet};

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
    /// `return`s inside keep loops after which the loops can leave their side arenas: the value is no array,
    /// struct or enum made in a round (a text is copied below them)
    pub exits: HashSet<*const Stmt>,
    /// such `return`s of an empty array or map: made in the arena below the outermost of those loops (their number)
    pub below: HashMap<*const Stmt, usize>,
    /// str variables that such a store sets: they keep one buffer, which a new value overwrites while nothing
    /// else has seen the old one (the `own` flag of growing texts, see `tn_set_in`)
    pub texts: HashSet<usize>,
}
impl Walk<'_> {
    /// Can the keep loops around a `return` of `value` leave their side arenas (a text is copied below them)?
    fn leaves(&self, value: Option<&Expr>, around: &[*const Stmt], keep: &[*const Stmt], values: &Vals) -> bool {
        match value {
            None => true,
            Some(e) if e.ty == Ty::Str || plain(&e.ty, values) => true,
            // made below the keep loops (Keep::below)
            Some(e) if empty(e) => true,
            // data of a variable from outside the keep loops is not in their side arenas: stores into it go below
            Some(Expr { k: EK::Var(_, v), .. }) => !self.decl.get(v).is_some_and(|d| d.iter().any(|l| keep.contains(l) && around.contains(l))),
            _ => false,
        }
    }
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
    pub fn of_call(&self, e: &Expr) -> Option<Target> {
        self.calls.get(&(e as *const Expr)).copied()
    }
}

/// A store that may reach data older than a loop round
struct Site<'a> {
    stmt: *const Stmt,
    push: Option<*const Expr>,
    /// a call of a function of `Facts::pkeep`; `value` is the call, `args` the data it may store into
    call: Option<*const Expr>,
    args: Vec<&'a Expr>,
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
    /// the returns, with the loops around them and their values
    returns: Vec<(*const Stmt, Vec<*const Stmt>, Option<&'a Expr>)>,
    /// loops around the declaration of each variable, outermost first
    decl: HashMap<usize, Vec<*const Stmt>>,
    sites: Vec<Site<'a>>,
    /// loops that could keep, with their bodies and conditions
    loops: Vec<(*const Stmt, Option<&'a Expr>, &'a [Stmt])>,
}

pub fn plan(facts: &Facts, f: &Func, me: usize) -> Keep {
    let mut w = Walk { facts, returns: vec![], decl: HashMap::new(), sites: vec![], loops: vec![] };
    w.block(&f.body, &mut vec![]);
    // variables made by this run of the function: their data is as old as their declaration
    let (mut own, mut bad) = (HashSet::new(), HashSet::new());
    own_data(&f.body, &mut own, &mut bad);
    own.retain(|v| !bad.contains(v));
    let takes = facts.pkeep[me];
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
            let Some(Target::Loop(t) | Target::OuterOr(t)) = w.target(site, &keep, &own, takes) else { continue };
            if site.call.is_some() {
                continue;
            }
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
    let mut k = Keep { takes, ..Keep::default() };
    for (i, s) in keep.iter().enumerate() {
        k.loops.insert(*s, i);
    }
    for (s, around, value) in &w.returns {
        if w.leaves(*value, around, &keep, &facts.values) {
            k.exits.insert(*s);
            if let (Some(e), Some(l)) = (value, keep.iter().position(|l| around.contains(l))) {
                if empty(e) && !(e.ty == Ty::Str || plain(&e.ty, &facts.values)) {
                    k.below.insert(*s, l);
                }
            }
        }
    }
    for site in &w.sites {
        if let Some(t) = w.target(site, &keep, &own, takes) {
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
    k
}

/// Can every store of `f` into data that may be older than the function take its value to any older arena?
/// Then `f` may be one of `Facts::pkeep` (the stores whose root is no data of `f`'s own go to the caller's arena).
pub fn dyn_ok(f: &Func, values: &Vals) -> bool {
    let mut sites = vec![];
    collect(&f.body, &mut sites);
    let (mut own, mut bad) = (HashSet::new(), HashSet::new());
    own_data(&f.body, &mut own, &mut bad);
    own.retain(|v| !bad.contains(v));
    sites.iter().all(|(root, whole, value, key, boxed)| {
        let mine = *whole || root.is_some_and(|v| own.contains(&v));
        mine || !*boxed && strict(value, values) && key.is_none_or(|k| strict(k, values))
    })
}
/// The stores of a body: (root variable, the place is that variable, value, map key, boxed)
fn collect<'a>(b: &'a [Stmt], out: &mut Vec<(Option<usize>, bool, &'a Expr, Option<&'a Expr>, bool)>) {
    for s in b {
        match &s.k {
            SK::Assign(l, _, r) => {
                let (root, whole, key, boxed) = match &l.k {
                    EK::Var(_, id) => (Some(*id), true, None, false),
                    EK::Index(x, k) if matches!(x.ty, Ty::Map(..)) => (var(x), false, Some(&**k), l.ty.is_128()),
                    EK::Field(x, ..) | EK::Index(x, _) => (var(x), false, None, false),
                    _ => (None, false, None, false),
                };
                if !scalar(&l.ty) || key.is_some() {
                    out.push((root, whole, r, key, boxed));
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    out.push((var(&a[0]), false, &a[1], None, false));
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
        _ => false,
    }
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
        // `for x in split(..)` makes each x in its round (tn_split_next): x is young there, like a `let` in the body
        if let SK::Each(_, _, a, _, id) = &s.k {
            if lazy_split(a) {
                self.decl.insert(*id, [around.as_slice(), &[s as *const Stmt]].concat());
            }
        }
        if let SK::Return(v) = &s.k {
            self.returns.push((s, around.clone(), v.as_ref()));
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
                    self.sites.push(Site { stmt: s, push: None, call: None, args: vec![], around: around.clone(), root, whole, value: r, key, boxed, text });
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    let v = &a[1];
                    self.sites.push(Site { stmt: s, push: Some(e), call: None, args: vec![], around: around.clone(), root: var(&a[0]), whole: false, value: v, key: None, boxed: false, text: false });
                }
            }
            _ => {}
        }
        // calls that may store into older data; a while condition runs in each round
        let inside_cond = matches!(s.k, SK::While(..));
        for (e, _) in exprs(s) {
            if inside_cond {
                around.push(s);
            }
            self.calls(s, e, around);
            if inside_cond {
                around.pop();
            }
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
    fn calls(&mut self, s: &'a Stmt, e: &'a Expr, around: &[*const Stmt]) {
        if let EK::Call(_, _, a, Callee::User(f)) = &e.k {
            if self.facts.pkeep[*f] {
                let args = a.iter().filter(|x| !plain(&x.ty, &self.facts.values) && x.ty != Ty::Str).collect();
                self.sites.push(Site { stmt: s, push: None, call: Some(e), args, around: around.to_vec(), root: None, whole: false, value: e, key: None, boxed: false, text: false });
            }
        }
        parts(e, &mut |x| self.calls(s, x, around));
    }
    /// The arena that takes the stores of a site: the saved arena of a keep loop (an index into `keep`), or the
    /// caller's in a function that `takes` one
    fn target(&self, site: &Site, keep: &[*const Stmt], own: &HashSet<usize>, takes: bool) -> Option<Target> {
        let ks: Vec<usize> = site.around.iter().filter_map(|l| keep.iter().position(|k| k == l)).collect();
        let level_of = |v: usize| self.decl.get(&v).map_or(0, |d| d.iter().filter(|l| keep.contains(l)).count());
        // how many keep loops are around the data the site stores into, and whether that data may be older than
        // the function
        let (level, outer) = if site.call.is_some() {
            if site.args.is_empty() {
                return None;
            }
            site.args.iter().fold((usize::MAX, false), |(l, o), a| match var(a) {
                Some(v) if own.contains(&v) => (l.min(level_of(v)), o),
                _ => (0, true),
            })
        } else {
            match site.root {
                Some(v) if site.whole || own.contains(&v) => (level_of(v), false),
                _ => (0, true),
            }
        };
        match ks.get(level) {
            Some(k) if level == 0 && outer && takes => Some(Target::OuterOr(*k)),
            Some(k) => Some(Target::Loop(*k)),
            None if outer && takes => Some(Target::Outer),
            None => None,
        }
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
        let sites: HashMap<*const Stmt, &Site> = self.sites.iter().filter(|s| s.call.is_none() && s.around.contains(&l)).map(|s| (s.stmt, s)).collect();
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

/// `for x in split(s, sep)`: the backends take the pieces one by one (tn_split_next), each made in its round
pub fn lazy_split(a: &Expr) -> bool {
    matches!(a.k, EK::Call(_, _, _, Callee::Builtin(B::Split)))
}
/// `[]` or `{}`
fn empty(e: &Expr) -> bool {
    matches!(&e.k, EK::Array(a) if a.is_empty()) || matches!(&e.k, EK::Map(m) if m.is_empty())
}
