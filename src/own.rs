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
    /// stores that free the value they replace (spec/memory.md, "Replaced values"): the shape of the place, for
    /// `tn_drop_in` (see `shape`)
    pub drops: HashMap<*const Stmt, Vec<i32>>,
    /// keep loops that reuse freed memory: `tn_side_enter_f` instead of `tn_side_enter`, and `tn_side_round` each
    /// round. Every str kept into the arena below such a loop is a copy of its own (`tn_keep_new`), unless it is a
    /// literal, and so is every new str key of a map (`tn_map_put_drop`). A text kept by another loop is copied
    /// when it is younger than that loop (`tn_keep_str`), so it never shares a text this loop may free.
    pub reuse: HashSet<usize>,
    /// loops inside keep loops of `reuse` whose rounds also begin with `tn_side_round` of those (see `inner`)
    pub inner: HashMap<*const Stmt, Vec<usize>>,
}
impl Keep {
    /// The keep loops around loop `s` that free replaced values at the start of its rounds too
    pub fn of_round(&self, s: &Stmt) -> &[usize] {
        self.inner.get(&(s as *const Stmt)).map_or(&[], |v| v.as_slice())
    }
    pub fn of_loop(&self, s: &Stmt) -> Option<usize> {
        self.loops.get(&(s as *const Stmt)).copied()
    }
    pub fn of_store(&self, s: &Stmt) -> Option<Target> {
        self.stores.get(&(s as *const Stmt)).copied()
    }
    pub fn of_push(&self, e: &Expr) -> Option<Target> {
        self.pushes.get(&(e as *const Expr)).copied()
    }
    /// The shape of what a store replaces, when it frees that
    pub fn of_drop(&self, s: &Stmt) -> Option<&[i32]> {
        self.drops.get(&(s as *const Stmt)).map(|v| v.as_slice())
    }
    /// Does keep loop `t` free replaced values? Then texts kept into its arena are copies of their own.
    pub fn frees(&self, t: Target) -> bool {
        self.reuse.contains(&t)
    }
}

/// A store that may reach data older than a loop round
struct Site<'a> {
    stmt: *const Stmt,
    /// the block of the store leaves the function (`return`), or with `break` the innermost loop around it: the
    /// store runs once per run of that loop
    once: Option<bool>,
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
    /// the place of an assignment, and its operator
    place: Option<(&'a Expr, Option<Op>)>,
}

struct Walk<'a> {
    p: &'a Prog,
    facts: &'a Facts,
    /// loops around the declaration of each variable, outermost first
    decl: HashMap<usize, Vec<*const Stmt>>,
    sites: Vec<Site<'a>>,
    /// loops that could keep, with their bodies and conditions
    loops: Vec<(*const Stmt, Option<&'a Expr>, &'a [Stmt])>,
}

pub fn plan(p: &Prog, facts: &Facts, f: &Func) -> Keep {
    let mut w = Walk { p, facts, decl: HashMap::new(), sites: vec![], loops: vec![] };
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
        if !keeps && (w.waste(*s, *cond, body) || w.replaces(*s)) {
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
    let shared = frees(p, &w, &mut k);
    inner(p, f, &w, &shared, &mut k);
    k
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
        let t = k.stores[&site.stmt];
        let Some((l, _)) = site.place else { continue };
        let mut s = Shape { p, shared, v: vec![0], at: HashMap::new() };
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
fn frees(p: &Prog, w: &Walk, k: &mut Keep) -> HashSet<String> {
    let mut shared = HashSet::new();
    for site in w.sites.iter().filter(|s| k.stores.contains_key(&s.stmt) || s.push.is_some_and(|e| k.pushes.contains_key(&e))) {
        aliases(site.value, &mut shared);
        if let Some(key) = site.key {
            aliases(key, &mut shared);
        }
    }
    for site in &w.sites {
        if !k.stores.contains_key(&site.stmt) {
            continue;
        }
        if site.push.is_some() || site.text || site.once_in(&k.loops, k.stores[&site.stmt]) {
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
            k.reuse.insert(k.stores[&site.stmt]);
            k.drops.insert(site.stmt, sh);
        }
    }
    shared
}

/// Can a store into `p` free the value it replaces?
fn replaced(prog: &Prog, p: &Expr, op: Option<Op>, text: bool) -> bool {
    let boxed = matches!(&p.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..))) && (prog.is_value(&p.ty) || p.ty.is_128());
    let heap = boxed || matches!(p.ty, Ty::Str | Ty::Obj | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) && !prog.is_value(&p.ty);
    heap && !text && match p.k {
        EK::Var(..) => op.is_none() && p.ty != Ty::Str,
        _ => op.is_none() || p.ty == Ty::Str,
    }
}

/// Adds the types of values read from older data that a stored value holds: such a value then has two places.
/// Texts are copied (`Keep::reuse`) and objects get a reference of their own, so they never count.
fn aliases(e: &Expr, shared: &mut HashSet<String>) {
    match &e.k {
        EK::Struct(_, v) => v.iter().for_each(|i| aliases(&i.val, shared)),
        EK::Array(v) | EK::Variant(_, _, v) => v.iter().for_each(|x| aliases(x, shared)),
        EK::Map(v) => v.iter().for_each(|(a, b)| {
            aliases(a, shared);
            aliases(b, shared)
        }),
        // texts are copied and objects get a reference of their own (tn_keep_obj): neither is shared
        _ if e.ty != Ty::Str && e.ty != Ty::Obj && !scalar(&e.ty) => {
            shared.insert(format!("{:?}", e.ty));
        }
        _ => {}
    }
}

/// Kinds of shapes, as in tn_drop_v of src/runtime.c
const STR: i32 = 1;
const ARR: i32 = 2;
const STRUCT: i32 = 3;
const MAP: i32 = 4;
const ENUM: i32 = 5;
const BOX: i32 = 6;
const OBJ: i32 = 7;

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
/// Types in `shared` are never freed, nor what they hold.
pub fn shape(p: &Prog, t: &Ty, shared: &HashSet<String>) -> Vec<i32> {
    let mut s = Shape { p, shared, v: vec![0], at: HashMap::new() };
    if s.node(t) == 0 {
        return vec![];
    }
    s.v
}
/// The shape of a box of a map value (a value struct or a 128-bit number)
fn boxed(p: &Prog, t: &Ty) -> Vec<i32> {
    vec![0, BOX, box_size(p, t) as i32]
}
fn box_size(p: &Prog, t: &Ty) -> i64 {
    match (p.value(t), p.venum(t)) {
        (Some(s), _) => p.structs[s].vat.size.max(8),
        (_, Some(e)) => p.enums[e].vat.size.max(8),
        _ => 16,
    }
}
struct Shape<'a> {
    p: &'a Prog,
    shared: &'a HashSet<String>,
    v: Vec<i32>,
    at: HashMap<String, i32>,
}
impl Shape<'_> {
    /// Is a `t` a pointer to memory that a keep loop may have made?
    fn heap(&self, t: &Ty) -> bool {
        match t {
            Ty::Str | Ty::Obj | Ty::Arr(_) | Ty::Map(..) => true,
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
        if !self.heap(t) {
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
    fn once_in(&self, loops: &HashMap<*const Stmt, usize>, t: Target) -> bool {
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
                    self.sites.push(Site { stmt: s, once: None, push: None, around: around.clone(), root, whole, value: r, key, boxed, text, place: Some((l, *op)) });
                }
            }
            SK::Expr(e) => {
                if let EK::Call(_, _, a, Callee::Builtin(B::Push)) = &e.k {
                    let v = &a[1];
                    self.sites.push(Site { stmt: s, once: None, push: Some(e), around: around.clone(), root: var(&a[0]), whole: false, value: v, key: None, boxed: false, text: false, place: None });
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
        // a str is copied, an objc.id gets a reference of the older arena (tn_keep_obj)
        if scalar(&e.ty) || e.ty == Ty::Str || e.ty == Ty::Obj {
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
    /// Does a round replace a value in older data that it may free (see `frees`)? Then it needs the side arena
    /// even when it makes nothing else.
    fn replaces(&self, l: *const Stmt) -> bool {
        // only when the new value takes memory: a loop that moves values around (`a[i] = a[j]`) frees nothing
        self.sites.iter().any(|s| s.around.contains(&l) && s.once.is_none() && self.facts.expr(s.value).makes && s.place.is_some_and(|(p, op)| replaced(self.p, p, op, s.text)))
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
