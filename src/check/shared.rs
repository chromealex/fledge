//! Data that two threads could change at the same time (spec/concurrency.md, "The rule"): which arrays, maps and
//! structs the code of a `parallel` body, of a function value given to another thread, and of what they call can
//! reach, through names, fields, items, calls, results and captured values.
//!
//! An object is a place where data was made (`Org`) and a type. What an object holds is what the code stored into
//! it; data that came from elsewhere (parameters, globals) holds every type its type can hold. The order of
//! statements does not count. Every function gets a `Sum` in terms of its parameters, and a call uses that of the
//! function it calls; all are computed again until nothing changes (objects only get added, and there are finitely
//! many). Where the analysis cannot tell two things apart it takes them for one: it may refuse a program that has
//! no race. Value structs are not shared: each name, item and field has one of its own (spec/values.md).
use super::conc::{ptr_in, ptr_uses, visit, visit_expr, Node, WAY};
use super::global::global_of;
use crate::ast::*;
use crate::conc::HANDS;
use crate::diag::{Diag, Span};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

/// Where data was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Org {
    /// what parameter k can reach; for an inline function its captured values come first
    Param(usize),
    Global(usize),
    /// holds all that was ever assigned to the global itself; only for `shared_globals`
    Root(usize),
    /// made by the expression at this address of the syntax tree
    Site(usize),
    /// the value of a `lock`: values that go in and out are copied
    Lock(usize),
    /// what a function value from parameter k gives
    Given(usize),
    /// from C code of the program, or captured by function values that cannot be followed
    Unknown,
}

type TyId = usize;
type Obj = (Org, TyId);

/// A set of objects, in order. Most hold one or two, and large programs need millions of them.
#[derive(Clone)]
enum Objs {
    Few(usize, [Obj; FEW]),
    Many(BTreeSet<Obj>),
}
const FEW: usize = 2;

impl Objs {
    fn new() -> Objs {
        Objs::Few(0, [(Org::Unknown, 0); FEW])
    }
    fn len(&self) -> usize {
        match self {
            Objs::Few(n, _) => *n,
            Objs::Many(s) => s.len(),
        }
    }
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn contains(&self, x: &Obj) -> bool {
        match self {
            Objs::Few(n, v) => v[..*n].contains(x),
            Objs::Many(s) => s.contains(x),
        }
    }
    /// Is x new?
    fn insert(&mut self, x: Obj) -> bool {
        match self {
            Objs::Few(n, v) => {
                let at = v[..*n].iter().position(|y| *y >= x).unwrap_or(*n);
                if at < *n && v[at] == x {
                    return false;
                }
                if *n == FEW {
                    *self = Objs::Many(v.iter().copied().chain([x]).collect());
                    return true;
                }
                v.copy_within(at..*n, at + 1);
                v[at] = x;
                *n += 1;
                true
            }
            Objs::Many(s) => s.insert(x),
        }
    }
    fn iter(&self) -> Iter<'_> {
        let (few, many) = match self {
            Objs::Few(n, v) => (&v[..*n], None),
            Objs::Many(s) => (&[][..], Some(s)),
        };
        few.iter().chain(many.into_iter().flatten())
    }
    fn retain(&mut self, keep: impl Fn(&Obj) -> bool) {
        *self = self.iter().filter(|x| keep(x)).copied().collect();
    }
}
type Iter<'a> = std::iter::Chain<std::slice::Iter<'a, Obj>, std::iter::Flatten<std::option::IntoIter<&'a BTreeSet<Obj>>>>;
impl<'a> IntoIterator for &'a Objs {
    type Item = &'a Obj;
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
impl IntoIterator for Objs {
    type Item = Obj;
    type IntoIter = std::iter::Chain<std::iter::Take<std::array::IntoIter<Obj, FEW>>, std::iter::Flatten<std::option::IntoIter<BTreeSet<Obj>>>>;
    fn into_iter(self) -> Self::IntoIter {
        let (n, few, many) = match self {
            Objs::Few(n, v) => (n, v, None),
            Objs::Many(s) => (0, [(Org::Unknown, 0); FEW], Some(s)),
        };
        few.into_iter().take(n).chain(many.into_iter().flatten())
    }
}
impl From<[Obj; 1]> for Objs {
    fn from(x: [Obj; 1]) -> Objs {
        x.into_iter().collect()
    }
}
impl<'a> Extend<&'a Obj> for Objs {
    fn extend<I: IntoIterator<Item = &'a Obj>>(&mut self, v: I) {
        v.into_iter().for_each(|x| _ = self.insert(*x));
    }
}
impl Default for Objs {
    fn default() -> Objs {
        Objs::new()
    }
}
impl Extend<Obj> for Objs {
    fn extend<I: IntoIterator<Item = Obj>>(&mut self, v: I) {
        v.into_iter().for_each(|x| _ = self.insert(x));
    }
}
impl FromIterator<Obj> for Objs {
    fn from_iter<I: IntoIterator<Item = Obj>>(v: I) -> Objs {
        let mut s = Objs::new();
        s.extend(v);
        s
    }
}


/// What a function does, in terms of its parameters.
#[derive(Clone, Default)]
struct Sum {
    /// what it changes: where, and through which function
    writes: BTreeMap<Obj, (Span, Option<Arc<str>>)>,
    /// the globals it uses, and in which function it calls, if not in itself
    globals: BTreeMap<usize, Option<Arc<str>>>,
    ret: Objs,
    /// of `writes`, those that store memory: bit 0 in compiled code for sure, bit 1 in the interpreter
    mem: BTreeMap<Obj, u8>,
    /// what was stored into an object, or captured by a function value
    held: BTreeMap<Obj, Objs>,
    /// the functions (units) that a function value made here may be
    codes: BTreeMap<Obj, BTreeSet<usize>>,
    /// function values of the caller that are called, with what each argument may be
    calls: BTreeMap<Obj, Vec<Objs>>,
    /// function values of the caller that are called in parallel code, and which arguments may be data from outside
    par: BTreeMap<Obj, Vec<bool>>,
    /// function values of the caller that go to another thread; true: for longer than a task
    hands: BTreeSet<(Obj, bool)>,
    /// of `writes`, those of what a field of a parameter points to: how to store a new one instead
    places: BTreeMap<Obj, String>,
    /// data that a function value on another thread reads from now on, and that function, for the message
    gave: BTreeMap<Obj, String>,
}

impl Sum {
    /// Grows with everything that is added.
    fn size(&self) -> usize {
        let sets = |m: &BTreeMap<Obj, Objs>| m.values().map(|v| v.len() + 1).sum::<usize>();
        self.writes.len() + self.globals.len() + self.ret.len() + sets(&self.held) + self.codes.values().map(|v| v.len() + 1).sum::<usize>()
            + self.calls.values().flatten().map(|v| v.len() + 1).sum::<usize>()
            + self.par.values().map(|v| 1 + v.iter().filter(|b| **b).count()).sum::<usize>()
            + self.hands.len() + self.gave.len() + self.mem.values().map(|m| *m as usize).sum::<usize>()
    }
    /// Does it matter to a caller that has no parallel code of its own?
    fn threads(&self) -> bool {
        !self.par.is_empty() || !self.hands.is_empty() || !self.gave.is_empty()
    }
}

/// A function, or an inline function that is a value; its parameters are first the values it captures.
struct Unit<'a> {
    func: usize,
    name: Arc<str>,
    stmts: &'a [Stmt],
    expr: Option<&'a Expr>,
    params: Vec<usize>,
    caps: Vec<(usize, String)>,
    ret: Ty,
}

const ELSE: &str = "globals belong to the main thread, except a `let` whose data nothing changes: pass the value as an argument, or keep it in a `mutex` or `atomic`";

/// A `job(g, f)`: the function it is in, its place, and the captured locals whose data f changes (-1: any).
type Job = (usize, Span, BTreeSet<i64>);

/// Types whose data can have two names, by number. Read by all threads while they walk units; a type that is missing
/// then is added afterwards, and the unit walked again.
struct Types<'a> {
    p: &'a Prog,
    all: Vec<Ty>,
    ids: HashMap<Ty, TyId>,
    /// the types of the data that a value of a type holds directly
    parts: Vec<Vec<TyId>>,
    /// see `Walk::shared_globals`; known in the last round
    shared: BTreeSet<usize>,
    /// Is every unit known?
    whole: bool,
}
impl Types<'_> {
    fn counts(&self, t: &Ty) -> bool {
        matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Enum(_, 0) | Ty::Struct(_)) && !self.by_value(t)
    }
    /// The number of t, with the types in it; None when its data has one name only.
    fn add(&mut self, t: &Ty) -> Option<TyId> {
        if !self.counts(t) {
            return None;
        }
        if let Some(i) = self.ids.get(t) {
            return Some(*i);
        }
        let i = self.all.len();
        self.all.push(t.clone());
        self.parts.push(vec![]);
        self.ids.insert(t.clone(), i);
        let tys: Vec<Ty> = match t {
            Ty::Arr(x) | Ty::Map(_, x) => vec![(**x).clone()],
            Ty::Struct(s) => self.p.structs[*s].tys.clone(),
            Ty::Enum(e, _) => self.p.enums[*e].variants.iter().flat_map(|v| v.tys.iter().cloned()).collect(),
            _ => vec![],
        };
        let mut v: Vec<TyId> = tys.iter().filter_map(|t| self.add(t)).collect();
        v.sort();
        v.dedup();
        self.parts[i] = v;
        Some(i)
    }
    fn by_value(&self, t: &Ty) -> bool {
        matches!(t, Ty::Struct(s) if self.p.structs[*s].by_value || crate::values::is_vector(&self.p.structs[*s].name))
    }
}

/// One body of parallel code around the current place: the local ids made in it.
struct Body<'a> {
    at: usize,
    from: usize,
    to: usize,
    /// the type of the items whose fields each part changes in its own item (src/check/items.rs)
    own: Option<TyId>,
    /// the variable of `parallel for`
    var: Option<usize>,
    /// where the program says what the parts store (`Walk::needs`)
    keeps: &'a OnceLock<u8>,
}

/// A change of data, or data given to another thread: its place and the loops around it, the function that does it.
struct Event {
    x: Obj,
    sp: Span,
    loops: Vec<usize>,
    by: Option<Arc<str>>,
}

/// The units that one call leads to, through the function values that it calls. These may call each other or
/// themselves, also in long chains and along very many ways. So each unit is looked at with all that its arguments were
/// so far, again only when they grow, and the whole call again while a result grew that was already used.
#[derive(Default)]
struct Follow {
    seen: BTreeMap<usize, Seen>,
    depth: usize,
    round: usize,
    again: bool,
    /// too deep: these are looked at when the call itself is done
    late: BTreeSet<usize>,
}
struct Seen {
    args: Vec<Objs>,
    ret: Objs,
    used: bool,
    /// the round in which it was last looked at with all these arguments
    round: usize,
}
const DEEP: usize = 50;

struct Walk<'a, 'b> {
    p: &'a Prog,
    tys: &'b Types<'a>,
    /// types that `tys` does not have yet
    missing: Vec<Ty>,
    /// an answer needs every unit
    asked: bool,
    units: &'b [Unit<'a>],
    lambdas: &'b HashMap<usize, usize>,
    sums: &'b [Sum],
    /// the units whose `sums` were used
    reads: BTreeSet<usize>,
    by_type: &'b HashMap<TyId, Vec<usize>>,
    unit: usize,
    env: BTreeMap<usize, Objs>,
    out: Sum,
    /// for the next `write`: how to store a new value in the item instead
    place: Option<String>,
    bodies: Vec<Body<'a>>,
    /// per body of parallel code, what its parts store in memory from outside, with the bits of conc::part_stores; only
    /// in the last round
    needs: BTreeMap<usize, (&'a OnceLock<u8>, u8)>,
    follow: Follow,
    /// the loops around the current place
    loops: Vec<usize>,
    looped: bool,
    changes: Vec<Event>,
    gives: Vec<Event>,
    /// per body of parallel code and per loop, what is made in it
    made: BTreeMap<usize, BTreeSet<Org>>,
    /// where data got another name through a container or a call, for the messages
    via: BTreeMap<Obj, (Span, String)>,
    /// what the jobs of graphs change, see `Job`; filled in with the errors
    jobs: Vec<Job>,
    /// the errors; only in the last round, when all is known
    errs: Option<Vec<Diag>>,
}

fn addr<T>(x: &T) -> usize {
    x as *const T as usize
}
fn quoted(n: &str) -> String {
    if n.ends_with(" lambda") { "this function".into() } else { format!("`{n}`") }
}

impl<'a> Walk<'a, '_> {
    fn id(&mut self, t: &Ty) -> Option<TyId> {
        if !self.tys.counts(t) {
            return None;
        }
        let i = self.tys.ids.get(t).copied();
        if i.is_none() {
            self.missing.push(t.clone());
        }
        i
    }
    fn note(&mut self, o: Org) {
        for b in self.bodies.iter().map(|b| b.at).chain(self.loops.iter().copied()) {
            self.made.entry(b).or_default().insert(o);
        }
    }
    fn obj(&mut self, o: Org, t: &Ty) -> Objs {
        self.note(o);
        self.id(t).map(|t| (o, t)).into_iter().collect()
    }
    fn local(&self, id: usize) -> Ty {
        self.p.funcs[self.units[self.unit].func].locals[id].clone()
    }
    /// What the objects of `s` hold directly.
    fn inside(&mut self, s: &Objs) -> Objs {
        let mut r = Objs::new();
        for x in s {
            if !matches!(x.0, Org::Site(_)) {
                r.extend(self.tys.parts[x.1].iter().map(|t| (x.0, *t)));
            }
            r.extend(self.out.held.get(x).into_iter().flatten());
        }
        r
    }
    fn part(&mut self, s: &Objs, t: &Ty) -> Objs {
        let Some(t) = self.id(t) else { return Objs::new() };
        self.inside(s).into_iter().filter(|x| x.1 == t).collect()
    }
    fn reach(&mut self, s: &Objs) -> Objs {
        let mut all = s.clone();
        let mut new = s.clone();
        while !new.is_empty() {
            new = self.inside(&new);
            new.retain(|x| !all.contains(x));
            all.extend(&new);
        }
        all
    }
    fn store(&mut self, to: &Objs, v: &Objs) {
        if v.is_empty() {
            return;
        }
        for x in to {
            // only what its type can hold
            let can = &self.tys.parts[x.1];
            let fun = matches!(self.tys.all[x.1], Ty::Fn(..));
            let v: Vec<Obj> = v.iter().filter(|y| fun || can.contains(&y.1)).copied().collect();
            if !v.is_empty() {
                self.out.held.entry(*x).or_default().extend(v);
            }
        }
    }
    /// Remembers that the data `v` got another name at `sp`.
    fn named_at(&mut self, v: &Objs, sp: Span, how: &str) {
        if !self.bodies.is_empty() {
            for x in v {
                self.via.entry(*x).or_insert_with(|| (sp, how.to_string()));
            }
        }
    }
    fn bind(&mut self, id: usize, s: Objs) {
        if !s.is_empty() {
            self.env.entry(id).or_default().extend(s);
        }
    }
    fn add(&mut self, d: Diag) {
        if let Some(e) = &mut self.errs {
            if !e.iter().any(|x| x.span == d.span && x.code == d.code) {
                e.push(d);
            }
        }
    }
    /// The name of a variable from outside the parallel code that can reach x, and whether it is x itself.
    fn named(&mut self, x: Obj) -> Option<(String, bool)> {
        let ids: Vec<usize> = self.env.keys().copied().collect();
        for id in ids {
            if self.bodies.iter().any(|b| id >= b.from && id < b.to) {
                continue;
            }
            let s = self.env[&id].clone();
            if self.reach(&s).contains(&x) {
                if let Some(n) = self.name_of(id) {
                    return Some((n, s.contains(&x)));
                }
            }
        }
        None
    }
    fn name_of(&self, id: usize) -> Option<String> {
        let f = &self.p.funcs[self.units[self.unit].func];
        if let Some(p) = f.params.get(id) {
            return Some(p.0.clone());
        }
        let mut name = None;
        visit(&f.body, &mut |n| {
            let k = match n {
                Node::E(Expr { k: EK::Var(n, v), .. }) => Some((n, *v)),
                Node::S(Stmt { k: SK::Let(n, .., v), .. }) => Some((n, *v)),
                _ => None,
            };
            if let Some((n, _)) = k.filter(|k| k.1 == id && name.is_none()) {
                name = Some(n.clone());
            }
        });
        name
    }
    /// A change of the objects `s`. `slot`: the item `out[i]` of a variable from outside the parallel code, which
    /// src/check/conc.rs has checked. `mem`: see `Sum::mem`.
    fn write(&mut self, s: &Objs, sp: Span, by: Option<Arc<str>>, slot: bool, mem: u8) {
        let place = self.place.take();
        for x in s {
            if mem != 0 && self.errs.is_some() {
                for b in self.bodies.iter().filter(|b| !self.made.get(&b.at).is_some_and(|m| m.contains(&x.0))) {
                    self.needs.entry(b.at).or_insert((b.keeps, 0)).1 |= mem;
                }
            }
            if matches!(x.0, Org::Param(_) | Org::Global(_) | Org::Given(_) | Org::Unknown) {
                if mem != 0 {
                    *self.out.mem.entry(*x).or_default() |= mem;
                }
                if !self.out.writes.contains_key(x) {
                    self.out.writes.insert(*x, (sp, by.clone()));
                    if let Some(p) = &place {
                        self.out.places.insert(*x, p.clone());
                    }
                }
            }
            if self.errs.is_some() {
                self.changes.push(Event { x: *x, sp, loops: self.loops.clone(), by: by.clone() });
            }
            if slot || self.errs.is_none() || !self.from_outside(*x) {
                continue;
            }
            let name = self.named(*x);
            let what = name.as_ref().map_or("data from outside".into(), |n| format!("data of `{}`", n.0));
            let via = self.via.get(x).map_or(String::new(), |(at, how)| format!(" ({how} at line {})", at.line));
            // `copy` is for arrays and maps, and the copy holds the same items
            let copy = match (&self.tys.all[x.1], &name) {
                (Ty::Arr(_) | Ty::Map(..), Some((n, true))) => format!(" (copy({n}))"),
                (Ty::Arr(_) | Ty::Map(..), Some((n, _))) => format!(" of this {} (a copy of `{n}` would hold the same one)", self.kind(*x)),
                (Ty::Struct(s), _) => format!(" (a new {} with the same values)", self.p.structs[*s].name),
                _ => String::new(),
            };
            // data of one struct with the same type counts as one, so a copy must go in where they meet
            let first = match self.via.get(x) {
                Some((at, how)) if how.starts_with("put into") => format!("put a copy in at line {}{copy}", at.line),
                _ => format!("change a copy{copy}"),
            };
            let who = by.as_ref().map_or("this".to_string(), |b| quoted(b));
            // what was put into other data in this part is not what the item holds
            if let Some(p) = place.as_ref().filter(|_| via.is_empty()) {
                self.add(Diag::new("FDG0011", sp, format!("{who} changes {what}{via} in parallel code, and another item may hold the same {}; {p}", self.kind(*x))));
                continue;
            }
            let slots = match self.tys.all[x.1] {
                Ty::Arr(_) | Ty::Map(..) => "give each part a slot for its new value (out[i] = ..., made from a copy) and store it where it belongs after the loop",
                _ => "write whole values into slots (out[i] = ...)",
            };
            self.add(Diag::new("FDG0011", sp, format!("{who} changes {what}{via}, which is from outside of parallel code: parts may change the same data at the same time; {first}, {slots}, or keep it in a `mutex` or `atomic`")));
        }
    }
    fn kind(&self, x: Obj) -> String {
        match &self.tys.all[x.1] {
            Ty::Arr(_) => "array".into(),
            Ty::Map(..) => "map".into(),
            Ty::Struct(s) => self.p.structs[*s].name.clone(),
            _ => "data".into(),
        }
    }
    /// A change of what `at` holds. When that is a field of the item of `parallel for`, or of a parameter, a part can
    /// store a new value there instead.
    fn place_of(&self, at: &Expr) -> Option<String> {
        let EK::Field(x, field, ..) = &at.k else { return None };
        let what = match &at.ty {
            Ty::Arr(_) => "array".into(),
            Ty::Map(..) => "map".into(),
            Ty::Struct(s) => self.p.structs[*s].name.clone(),
            _ => return None,
        };
        let var = |v: usize| self.bodies.iter().any(|b| b.var == Some(v));
        let name = match &x.k {
            EK::Var(n, v) if var(*v) => n.clone(),
            EK::Index(a, i) => match (&a.k, &i.k) {
                (EK::Var(a, _), EK::Var(i, v)) if var(*v) => format!("{a}[{i}]"),
                _ => return None,
            },
            EK::Var(n, v) if self.bodies.is_empty() && *v < self.p.funcs[self.units[self.unit].func].nparams => {
                return Some(format!("when `{n}` is the item, make a new {what} in {} and store it there: `{n}.{field} = ...`", quoted(&self.units[self.unit].name)));
            }
            _ => return None,
        };
        Some(format!("make a new {what} and store it in the item: `{name}.{field} = ...`"))
    }
    /// Was x made outside of the parallel code around this place, also when it is the item of a part?
    fn outer(&self, x: Obj) -> bool {
        self.bodies.iter().any(|b| !self.made.get(&b.at).is_some_and(|m| m.contains(&x.0)))
    }
    /// Was x made outside of the parallel code around this place?
    fn from_outside(&self, x: Obj) -> bool {
        self.bodies.iter().any(|b| b.own != Some(x.1) && !self.made.get(&b.at).is_some_and(|m| m.contains(&x.0)))
    }
    /// The globals whose data has another name too: it is stored in other data, captured or returned, or what was
    /// assigned to them is also kept elsewhere. The others change only through their own name.
    fn shared_globals(&mut self) -> BTreeSet<usize> {
        let mut shared = BTreeSet::new();
        let sums = self.sums;
        for s in sums {
            for y in s.held.values().flatten().chain(&s.ret) {
                if let Org::Global(h) = y.0 {
                    shared.insert(h);
                }
            }
            // what each global, and each place that callers know, keeps of the data made here
            self.out = s.clone();
            let mut keeps: BTreeMap<Org, Objs> = BTreeMap::new();
            for (x, v) in &s.held {
                let by = match x.0 {
                    Org::Site(_) => continue,
                    Org::Global(g) | Org::Root(g) => Org::Root(g),
                    o => o,
                };
                let v = self.reach(v);
                keeps.entry(by).or_default().extend(v);
            }
            let mut first: BTreeMap<Obj, Org> = BTreeMap::new();
            for (by, v) in &keeps {
                for x in v {
                    let other = *first.entry(*x).or_insert(*by);
                    for o in [*by, other] {
                        if let (Org::Root(g), true) = (o, other != *by || !matches!(x.0, Org::Site(_))) {
                            shared.insert(g);
                        }
                    }
                }
            }
        }
        shared
    }
    /// A `let` outside functions whose data nothing in the program changes: every thread may read it. Shared globals may
    /// hold the same data, so a change of any of them in one of its types counts.
    fn constant(&mut self, g: usize) -> bool {
        if self.p.globals[g].mutable {
            return false;
        }
        let Some(t) = self.p.structs.iter().find(|s| s.name == GLOBALS).map(|s| s.tys[g].clone()) else { return false };
        if ptr_in(self.p, &t, &mut vec![]).is_some() {
            return false;
        }
        let Some(t) = self.id(&t) else { return true };
        if !self.tys.whole {
            self.asked = true;
            return true;
        }
        let all = self.types_in(t);
        let shared = &self.tys.shared;
        let mine = |o: Org| match o {
            Org::Global(h) => h == g || shared.contains(&g) && shared.contains(&h),
            Org::Param(_) => false, // known by its name where the function is called
            _ => shared.contains(&g),
        };
        !self.sums.iter().flat_map(|s| s.writes.keys()).any(|x| mine(x.0) && all.contains(&x.1))
    }
    /// The global that unit u uses and another thread may not, with the function that does it, for a message.
    fn used_global(&mut self, u: usize) -> Option<String> {
        let sums = self.sums;
        let (g, by) = sums[u].globals.iter().find(|(g, _)| !self.constant(**g))?;
        let by = by.as_ref().filter(|b| !b.ends_with(" lambda")).map_or(String::new(), |b| format!(" in `{b}`"));
        Some(format!("{} uses the global `{}`{by}", quoted(&self.units[u].name), self.p.globals[*g].name))
    }

    /// A captured variable of unit u, or of a function value that it captured, through which it uses a ptr: its name and
    /// what it holds.
    fn captured_ptr(&mut self, u: usize, seen: &mut Vec<usize>) -> Option<(String, String)> {
        if seen.contains(&u) {
            return None;
        }
        seen.push(u);
        let (units, p) = (self.units, self.p);
        let body = units[u].expr?;
        let locals = &p.funcs[units[u].func].locals;
        let caps = &units[u].caps;
        let one = [Stmt { k: SK::Expr(body.clone()), sp: body.sp }];
        if let Some((name, _, what)) = ptr_uses(p, locals, &one, &|v| caps.iter().any(|c| c.0 == v)).into_iter().next() {
            return Some((name, what));
        }
        for (id, _) in caps {
            let Some(t) = self.id(&locals[*id]) else { continue };
            for t in self.types_in(t) {
                for w in self.by_type.get(&t).cloned().unwrap_or_default() {
                    if let Some(x) = self.captured_ptr(w, seen) {
                        return Some(x);
                    }
                }
            }
        }
        None
    }
    /// The function value f, which is from outside of the parallel code around, runs in it.
    fn no_ptr(&mut self, f: Obj, sp: Span) {
        if self.errs.is_none() || !self.from_outside(f) {
            return;
        }
        for u in self.codes_of(f) {
            if let Some((name, what)) = self.captured_ptr(u, &mut vec![]) {
                let who = quoted(&self.units[u].name);
                self.add(Diag::new("FDG0012", sp, format!("{who} captured `{name}`, which holds {what} and cannot go to another thread, but it is called in parallel code here{WAY}")));
            }
        }
    }

    /// The value v, made in parallel code, stays after it: in a slot, or as the result of a line. A function value in it
    /// may not bring a ptr of that thread along.
    fn no_ptr_out(&mut self, v: &Objs, sp: Span) {
        if self.errs.is_none() {
            return;
        }
        for f in self.reach(v) {
            if !matches!(self.tys.all[f.1], Ty::Fn(..)) {
                continue;
            }
            for u in self.codes_of(f) {
                if let Some((name, what)) = self.captured_ptr(u, &mut vec![]) {
                    let who = quoted(&self.units[u].name);
                    self.add(Diag::new("FDG0012", sp, format!("{who} captured `{name}`, which holds {what} and cannot go to another thread, but it comes from parallel code here and is used after it{WAY}")));
                }
            }
        }
    }

    /// The call at `sp` of unit u with these arguments (captured values first).
    fn call(&mut self, u: usize, args: &[Objs], site: usize, sp: Span) -> Objs {
        self.reads.insert(u);
        if self.follow.depth > 0 {
            return self.follow(u, args, site, sp);
        }
        // most functions call no function value
        if self.sums[u].calls.is_empty() {
            return self.call_once(u, args, site, sp);
        }
        loop {
            self.follow.again = false;
            self.follow.round += 1;
            self.follow(u, args, site, sp);
            while let Some(v) = self.follow.late.pop_first() {
                self.follow(v, &[], site, sp);
            }
            if !self.follow.again {
                let r = self.follow.seen.remove(&u).unwrap().ret;
                self.follow = Follow::default();
                return r;
            }
        }
    }
    fn follow(&mut self, u: usize, args: &[Objs], site: usize, sp: Span) -> Objs {
        let f = &mut self.follow;
        let n = self.units[u].params.len().max(args.len());
        let s = f.seen.entry(u).or_insert_with(|| Seen { args: vec![Objs::new(); n], ret: Objs::new(), used: false, round: 0 });
        let mut more = s.round != f.round;
        for (had, a) in s.args.iter_mut().zip(args) {
            let before = had.len();
            had.extend(a);
            more |= had.len() > before;
        }
        if !more || f.depth >= DEEP {
            if more {
                s.round = 0;
                f.late.insert(u);
            }
            s.used = true;
            return s.ret.clone();
        }
        s.round = f.round;
        f.depth += 1;
        let args = s.args.clone();
        let r = self.call_once(u, &args, site, sp);
        let f = &mut self.follow;
        f.depth -= 1;
        let s = f.seen.get_mut(&u).unwrap();
        let before = s.ret.len();
        s.ret.extend(r);
        f.again |= s.used && s.ret.len() > before;
        s.ret.clone()
    }
    fn call_once(&mut self, u: usize, args: &[Objs], site: usize, sp: Span) -> Objs {
        let sums = self.sums;
        let s = &sums[u];
        let units = self.units;
        let name = &units[u].name;
        let made = Org::Site(site);
        self.note(made);
        let mut m = Map { args, deep: vec![None; args.len()], given: BTreeMap::new(), made };
        for (x, c) in &s.codes {
            self.out.codes.entry((made, x.1)).or_default().extend(c);
        }
        // function values of the caller that u calls; what they give is needed by the rest
        for (f, a) in &s.calls {
            let fs = self.map(*f, &mut m);
            let a: Vec<Objs> = a.iter().map(|v| self.map_all(v, &mut m)).collect();
            let r = self.call_value(&fs, &a, site, sp);
            if let Org::Param(k) = f.0 {
                m.given.entry(k).or_default().extend(r);
            }
        }
        let init = name.starts_with("0init");
        for (x, v) in &s.held {
            // all data made by the called function is one object here; that of the globals it sets is not
            if init && matches!(x.0, Org::Root(_) | Org::Global(_)) {
                continue;
            }
            let to = self.map(*x, &mut m);
            let v = self.map_all(v, &mut m);
            if matches!(x.0, Org::Root(_)) {
                self.out.held.entry(*x).or_default().extend(v);
                continue;
            }
            self.store(&to, &v);
            if !self.bodies.is_empty() && to.iter().any(|x| self.outer(*x)) {
                self.no_ptr_out(&v, sp);
            }
        }
        for x in s.writes.keys() {
            let to = self.map(*x, &mut m);
            self.place = s.places.get(x).cloned();
            self.write(&to, sp, Some(name.clone()), false, s.mem.get(x).copied().unwrap_or(0));
        }
        for (g, by) in &s.globals {
            self.out.globals.entry(*g).or_insert_with(|| by.clone().or_else(|| Some(name.clone())));
        }
        for (f, outside) in &s.par {
            let fs = self.map(*f, &mut m);
            self.in_parallel(&fs, outside, sp);
        }
        for (x, stays) in &s.hands {
            let fs = self.map(*x, &mut m);
            self.hand(&fs, sp, *stays);
        }
        for (x, by) in &s.gave {
            let to = self.map(*x, &mut m);
            self.give(&to, sp, by);
        }
        let r = self.map_all(&s.ret, &mut m);
        let old: Objs = r.iter().filter(|x| x.0 != made).copied().collect();
        self.named_at(&old, sp, &format!("{} gives it back", quoted(name)));
        r
    }
    fn map_all(&mut self, s: &Objs, m: &mut Map) -> Objs {
        let mut r = Objs::new();
        for x in s {
            r.extend(self.map(*x, m));
        }
        r
    }
    /// An object of a called function as objects of this one.
    fn map(&mut self, x: Obj, m: &mut Map) -> Objs {
        match x.0 {
            Org::Param(k) => {
                let Some(a) = m.args.get(k) else { return Objs::new() };
                if m.deep[k].is_none() {
                    m.deep[k] = Some(self.reach(a));
                }
                m.deep[k].as_ref().unwrap().iter().filter(|o| o.1 == x.1).copied().collect()
            }
            Org::Given(k) => {
                let s = m.given.get(&k).cloned().unwrap_or_default();
                self.reach(&s).into_iter().filter(|o| o.1 == x.1).collect()
            }
            Org::Site(_) => [(m.made, x.1)].into(),
            Org::Lock(_) => {
                self.note(x.0);
                [x].into()
            }
            Org::Global(_) | Org::Root(_) | Org::Unknown => [x].into(),
        }
    }
    /// A call of one of the function values `fs`.
    fn call_value(&mut self, fs: &Objs, args: &[Objs], site: usize, sp: Span) -> Objs {
        let mut r = Objs::new();
        for f in fs {
            let Ty::Fn(_, ret) = self.tys.all[f.1].clone() else { continue };
            if let Org::Param(k) = f.0 {
                let had = self.out.calls.entry(*f).or_insert_with(|| vec![Objs::new(); args.len()]);
                for (h, a) in had.iter_mut().zip(args) {
                    h.extend(a);
                }
                if !self.bodies.is_empty() {
                    let mut outside = vec![];
                    for a in args {
                        outside.push(self.reach(a).iter().any(|x| self.from_outside(*x)));
                    }
                    self.parallel_param(*f, &outside);
                }
                r.extend(self.id(&ret).map(|t| (Org::Given(k), t)));
                continue;
            }
            if !self.bodies.is_empty() {
                self.no_ptr(*f, sp);
            }
            let known = self.out.codes.get(f).cloned();
            let units: Vec<usize> = match &known {
                Some(c) => c.iter().copied().collect(),
                None => self.by_type.get(&f.1).cloned().unwrap_or_default(), // any function value of this type
            };
            for u in units {
                let mut all = if known.is_some() { self.caps(u, *f) } else { self.unknown_caps(u) };
                all.extend(args.iter().cloned());
                r.extend(self.call(u, &all, site, sp));
                if self.errs.is_some() && !self.bodies.is_empty() {
                    if let Some(m) = self.used_global(u) {
                        self.add(Diag::new("FDG0012", sp, format!("{m} and is called in parallel code; {ELSE}")));
                    }
                }
            }
        }
        r
    }
    fn caps(&mut self, u: usize, f: Obj) -> Vec<Objs> {
        let held = self.out.held.get(&f).cloned().unwrap_or_default();
        let units = self.units;
        let mut all = vec![];
        for (id, _) in &units[u].caps {
            let t = self.id(&self.p.funcs[units[u].func].locals[*id]);
            all.push(held.iter().filter(|x| Some(x.1) == t).copied().collect());
        }
        all
    }
    fn unknown_caps(&mut self, u: usize) -> Vec<Objs> {
        let units = self.units;
        let p = self.p;
        units[u].caps.iter().map(|(id, _)| self.id(&p.funcs[units[u].func].locals[*id]).map(|t| (Org::Unknown, t)).into_iter().collect()).collect()
    }
    fn parallel_param(&mut self, f: Obj, outside: &[bool]) {
        let had = self.out.par.entry(f).or_insert_with(|| vec![false; outside.len()]);
        had.iter_mut().zip(outside).for_each(|(h, o)| *h |= o);
    }
    /// A called function calls the function values `fs` in parallel code; `outside` as in `Sum::par`.
    fn in_parallel(&mut self, fs: &Objs, outside: &[bool], sp: Span) {
        for f in fs {
            if matches!(f.0, Org::Param(_)) {
                self.parallel_param(*f, outside);
                continue;
            }
            let codes = self.codes_of(*f);
            if self.errs.is_none() {
                continue;
            }
            self.no_ptr(*f, sp);
            for u in codes {
                let (sums, units) = (self.sums, self.units);
                if let Some(m) = self.used_global(u) {
                    self.add(Diag::new("FDG0012", sp, format!("{m} and is called in parallel code; {ELSE}")));
                }
                let n = units[u].caps.len();
                for x in sums[u].writes.keys() {
                    let what = match x.0 {
                        Org::Param(k) if k < n => format!("`{}`, which it captured,", units[u].caps[k].1),
                        Org::Param(k) if outside.get(k - n) == Some(&true) => "an argument that other parts get too,".into(),
                        Org::Unknown => "data that a function value captured,".into(),
                        _ => continue,
                    };
                    let m = format!("{} changes {what} and it is called in parallel code here: parts may change the same data at the same time; return a new value, or use a `mutex` or `atomic`", quoted(&units[u].name));
                    self.add(Diag::new("FDG0011", sp, m));
                }
            }
        }
    }
    /// The units that the function value f may run.
    fn codes_of(&mut self, f: Obj) -> Vec<usize> {
        let v: Vec<usize> = match self.out.codes.get(&f) {
            Some(c) => c.iter().copied().collect(),
            None => self.by_type.get(&f.1).cloned().unwrap_or_default(),
        };
        self.reads.extend(&v);
        v
    }
    /// The function values `fs` go to another thread: none may change what it captured, or use a global.
    /// It gets a copy (src/conc.rs), so a change would be lost. `stays`: it is called later, maybe again and again;
    /// then changes of that data here are refused too.
    fn hand(&mut self, fs: &Objs, sp: Span, stays: bool) {
        for f in fs {
            if matches!(f.0, Org::Param(_)) {
                self.out.hands.insert((*f, stays));
                continue;
            }
            // what it captured, it reads there
            let held = self.out.held.get(f).cloned().unwrap_or_default();
            let mut all = Objs::new();
            let mut todo: Vec<Obj> = held.into_iter().collect();
            while let Some(x) = todo.pop() {
                // a database stays one for all threads
                if !self.is_database(x.1) && all.insert(x) {
                    todo.extend(self.inside(&[x].into()));
                }
            }
            // it may call the function values that it captured
            let mut codes = self.codes_of(*f);
            for x in all.iter().filter(|x| matches!(self.tys.all[x.1], Ty::Fn(..))) {
                if matches!(x.0, Org::Param(_)) {
                    self.out.hands.insert((*x, stays));
                } else {
                    codes.extend(self.codes_of(*x));
                }
            }
            codes.sort();
            codes.dedup();
            all.retain(|x| !matches!(self.tys.all[x.1], Ty::Fn(..)));
            let who = self.codes_of(*f).first().map_or("this function".into(), |u| quoted(&self.units[*u].name));
            if stays {
                self.give(&all, sp, &who);
            }
            if self.errs.is_none() {
                continue;
            }
            for u in codes {
                let (sums, units) = (self.sums, self.units);
                let who = quoted(&units[u].name);
                if let Some((name, what)) = self.captured_ptr(u, &mut vec![]) {
                    self.add(Diag::new("FDG0012", sp, format!("{who} captured `{name}`, which holds {what} and cannot go to another thread, but it runs on one here{WAY}")));
                }
                if let Some(m) = self.used_global(u) {
                    self.add(Diag::new("FDG0012", sp, format!("{m} and runs on another thread here; {ELSE}")));
                }
                let caps = &units[u].caps;
                let func = units[u].func;
                let hit = sums[u].writes.iter().find(|(x, _)| matches!(x.0, Org::Unknown) || matches!(x.0, Org::Param(k) if k < caps.len() && !self.in_database(func, caps[k].0, x.1)));
                if let Some((x, (at, by))) = hit {
                    let what = match x.0 {
                        Org::Param(k) => format!("`{}`, which it captured,", caps[k].1),
                        _ => "data that a function value captured".into(),
                    };
                    let by = by.as_ref().map_or(String::new(), |b| format!(" through {}", quoted(b)));
                    let line = at.line;
                    self.add(Diag::new("FDG0012", sp, format!("{who} changes {what}{by} (line {line}), but it runs on another thread here, with a copy of its own: no other code would see the change; keep the data in a `mutex` or `atomic`, or send it through a channel")));
                }
            }
        }
    }

    /// All types of the data that a value of type t reaches.
    fn types_in(&mut self, t: TyId) -> BTreeSet<TyId> {
        let (mut all, mut todo) = (BTreeSet::from([t]), vec![t]);
        while let Some(t) = todo.pop() {
            todo.extend(self.tys.parts[t].iter().copied().filter(|t| all.insert(*t)));
        }
        all
    }
    fn is_database(&self, t: TyId) -> bool {
        matches!(&self.tys.all[t], Ty::Struct(s) if self.p.is_database(&self.p.structs[*s]))
    }
    /// Is data of type t in the variable id part of a database, which stays one for all threads?
    fn in_database(&mut self, func: usize, id: usize, t: TyId) -> bool {
        let Some(v) = self.id(&self.p.funcs[func].locals[id]) else { return false };
        let all = self.types_in(v);
        all.into_iter().any(|d| self.is_database(d) && self.types_in(d).contains(&t))
    }
    fn give(&mut self, s: &Objs, sp: Span, by: &str) {
        for x in s.iter().filter(|x| !matches!(x.0, Org::Lock(_))) {
            self.out.gave.entry(*x).or_insert_with(|| by.to_string());
            if self.errs.is_some() {
                self.gives.push(Event { x: *x, sp, loops: self.loops.clone(), by: Some(by.into()) });
            }
        }
    }
    /// Data that another thread reads may not change any more: a change below, or in a loop around both.
    fn changed_later(&mut self) {
        let (gives, changes) = (std::mem::take(&mut self.gives), std::mem::take(&mut self.changes));
        for g in &gives {
            let again = |c: &Event| g.loops.iter().any(|l| c.loops.contains(l) && !self.made.get(l).is_some_and(|m| m.contains(&g.x.0)));
            let Some(c) = changes.iter().find(|c| c.x == g.x && (c.sp.s > g.sp.s || again(c))) else { continue };
            let what = self.named(g.x).map_or("data".into(), |n| format!("data of `{}`", n.0));
            let who = c.by.as_ref().map_or("this".to_string(), |b| quoted(b));
            let m = format!("{who} changes {what}, but {} got a copy of it at line {} and runs on another thread: it does not see the change; change the data before that line, or keep it in a `mutex` or `atomic`", g.by.as_deref().unwrap_or("a function"), g.sp.line);
            self.add(Diag::new("FDG0012", c.sp, m));
        }
    }
    fn looped(&mut self, at: usize, b: &'a [Stmt]) {
        self.loops.push(at);
        self.looped = true;
        self.block(b);
        self.loops.pop();
    }
    fn block(&mut self, b: &'a [Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn stmt(&mut self, s: &'a Stmt) {
        match &s.k {
            SK::Let(.., e, id) => {
                let v = self.expr(e);
                self.bind(*id, v);
            }
            SK::Expr(e) | SK::Assert(e) => {
                self.expr(e);
            }
            SK::Return(Some(e)) => {
                let v = self.expr(e);
                self.out.ret.extend(v);
            }
            SK::Return(None) | SK::Break | SK::Continue => {}
            SK::Assign(l, _, r) => {
                let v = self.expr(r);
                self.assign(l, v, s.sp);
            }
            SK::If(c, a, b) => {
                self.expr(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => {
                self.loops.push(addr(s));
                self.looped = true;
                self.expr(c);
                self.loops.pop();
                self.looped(addr(s), b);
            }
            SK::For(_, _, a, b, body, _) => {
                self.expr(a);
                self.expr(b);
                self.looped(addr(s), body);
            }
            SK::Each(_, _, e, b, id) => {
                let v = self.items(e);
                self.bind(*id, v);
                self.looped(addr(s), b);
            }
            SK::Match(m) => {
                self.matching(m);
            }
            SK::Conc(c) => match &**c {
                Conc::For { a, b, each, body, id, end, own, keeps, .. } => {
                    self.expr(a);
                    let v = if *each { self.items(b) } else { self.expr(b) };
                    self.bind(*id, v);
                    let own = own.get().and_then(|o| {
                        let t = match (o.0, &b.ty) {
                            (Some((v, _)), _) => self.local(v),
                            (None, t) => t.clone(),
                        };
                        if let Ty::Arr(t) = t { self.id(&t) } else { None }
                    });
                    self.bodies.push(Body { at: addr(s), from: *id, to: *end, own, var: Some(*id), keeps });
                    self.block(body);
                    self.bodies.pop();
                }
                Conc::Block { lines, keeps } => {
                    for l in lines {
                        self.bodies.push(Body { at: addr(l), from: l.start, to: l.end, own: None, var: None, keeps });
                        let v = self.expr(&l.e);
                        self.bodies.pop();
                        if l.name.is_some() {
                            self.no_ptr_out(&v, l.sp);
                        }
                        self.bind(l.id, v);
                    }
                }
                Conc::Lock { m, body, id, .. } => {
                    self.expr(m);
                    let t = self.local(*id);
                    let v = self.obj(Org::Lock(addr(s)), &t);
                    self.bind(*id, v);
                    self.block(body);
                }
            },
        }
    }
    /// The items that `for x in e` gives x.
    fn items(&mut self, e: &'a Expr) -> Objs {
        let v = self.expr(e);
        match &e.ty {
            Ty::Arr(t) => self.part(&v, t),
            Ty::Handle(_, t) => self.whole(Org::Site(addr(e)), t),
            _ => Objs::new(),
        }
    }
    fn assign(&mut self, l: &'a Expr, v: Objs, sp: Span) {
        if let EK::Var(_, id) = &l.k {
            self.bind(*id, v);
            return;
        }
        if let Some(g) = global_of(l) {
            self.out.globals.entry(g).or_insert(None);
            if let Some(t) = self.id(&l.ty) {
                // the global may now be this data: its parts are known by its name only
                let to = [(Org::Global(g), t)].into();
                let deep = self.inside(&v);
                self.store(&to, &deep);
                if !v.is_empty() {
                    self.out.held.entry((Org::Root(g), t)).or_default().extend(v);
                }
            }
            return;
        }
        self.expr(l);
        // the data that the place is in: a value struct is part of what holds it
        let (mut at, mut item, mut inner) = (l, false, false);
        while let EK::Index(x, _) | EK::Field(x, ..) = &at.k {
            item = matches!(at.k, EK::Index(..));
            at = x;
            if !self.tys.by_value(&x.ty) {
                break;
            }
            inner = true;
        }
        if self.tys.by_value(&at.ty) {
            return; // a variable of its own
        }
        let to = self.expr(at);
        self.store(&to, &v);
        self.named_at(&v, sp, "stored in other data");
        let outer = matches!(at.k, EK::Var(_, v) if self.bodies.iter().any(|b| v < b.from || v >= b.to));
        if !self.bodies.is_empty() && to.iter().any(|x| self.outer(*x)) {
            self.no_ptr_out(&v, sp);
        }
        self.place = self.place_of(at);
        let slot = item && outer;
        // the same as in conc::part_stores. Compiled code may have a struct or an enum in place: values::decide says it later
        let vector = matches!(&l.ty, Ty::Struct(s) if crate::values::is_vector(&self.p.structs[*s].name));
        let mem = match &l.ty {
            _ if matches!(at.ty, Ty::Map(..)) => 3,
            t if crate::conc::bits(t) => if inner && !slot { 2 } else { 0 },
            _ if vector && slot => 0, // its numbers are in the array in every mode
            Ty::Struct(_) | Ty::Enum(..) => 2,
            _ => 3,
        };
        self.write(&to, sp, None, slot, mem);
    }
    fn matching(&mut self, m: &'a Match) -> Objs {
        let on = self.expr(&m.on);
        let mut r = Objs::new();
        for a in &m.arms {
            for (_, id) in &a.binds {
                let t = self.local(*id);
                let v = self.part(&on, &t);
                self.bind(*id, v);
            }
            self.block(&a.body);
            if let Some(v) = &a.value {
                r.extend(self.expr(v));
            }
        }
        r
    }
    /// New data made by e, which holds `v`.
    fn new(&mut self, e: &Expr, v: &Objs) -> Objs {
        let o = self.obj(Org::Site(addr(e)), &e.ty);
        self.store(&o, v);
        self.named_at(v, e.sp, "put into other data");
        o
    }
    /// New data of type t with all that it holds, such as a deep copy.
    fn whole(&mut self, o: Org, t: &Ty) -> Objs {
        let r = self.obj(o, t);
        let mut todo: Vec<Obj> = r.iter().copied().collect();
        while let Some(x) = todo.pop() {
            for t in &self.tys.parts[x.1] {
                if self.out.held.entry(x).or_default().insert((o, *t)) {
                    todo.push((o, *t));
                }
            }
        }
        r
    }
    fn exprs(&mut self, v: &'a [Expr]) -> Objs {
        let mut r = Objs::new();
        for x in v {
            r.extend(self.expr(x));
        }
        r
    }
    fn expr(&mut self, e: &'a Expr) -> Objs {
        match &e.k {
            EK::Var(_, id) => self.env.get(id).cloned().unwrap_or_default(),
            EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Generic(_, x) => self.expr(x),
            EK::Bin(_, a, b) => {
                self.expr(a);
                self.expr(b);
                Objs::new()
            }
            EK::Field(x, ..) => {
                if let Some(g) = global_of(e) {
                    self.out.globals.entry(g).or_insert(None);
                    return self.id(&e.ty).map(|t| (Org::Global(g), t)).into_iter().collect();
                }
                let v = self.expr(x);
                self.part(&v, &e.ty)
            }
            EK::Index(x, i) => {
                let v = self.expr(x);
                self.expr(i);
                self.part(&v, &e.ty)
            }
            EK::Array(v) | EK::Variant(_, _, v) => {
                let v = self.exprs(v);
                self.new(e, &v)
            }
            EK::Struct(_, v) => {
                let mut r = Objs::new();
                for x in v {
                    r.extend(self.expr(&x.val));
                }
                self.new(e, &r)
            }
            EK::Map(v) => {
                let mut r = Objs::new();
                for (k, x) in v {
                    self.expr(k);
                    r.extend(self.expr(x));
                }
                self.new(e, &r)
            }
            EK::Fmt(v) => {
                self.exprs(v);
                Objs::new()
            }
            EK::Match(m) => self.matching(m),
            EK::Closure(f, v) => {
                let u = if *f == LAMBDA { self.lambdas[&addr(&v[0])] } else { *f };
                let units = self.units;
                let caps: Objs = units[u].caps.iter().filter_map(|(id, _)| self.env.get(id)).flatten().copied().collect();
                let o = self.obj(Org::Site(addr(e)), &e.ty);
                self.store(&o, &caps);
                for x in &o {
                    self.out.codes.entry(*x).or_default().insert(u);
                }
                o
            }
            EK::CallFn(f, a) => {
                let f = self.expr(f);
                let a: Vec<Objs> = a.iter().map(|x| self.expr(x)).collect();
                self.call_value(&f, &a, addr(e), e.sp)
            }
            EK::Call(name, _, a, Callee::User(f)) => {
                // an assignment of a vector or matrix, see src/shader/lower.rs
                if name.starts_with("shader_assign_") && a.len() == 2 {
                    let v = self.expr(&a[1]);
                    self.assign(&a[0], v, e.sp);
                    return Objs::new();
                }
                let Some(ext) = &self.p.funcs[*f].ext else {
                    let a: Vec<Objs> = a.iter().map(|x| self.expr(x)).collect();
                    return self.call(*f, &a, addr(e), e.sp);
                };
                for x in a {
                    let v = self.expr(x);
                    if HANDS.contains(&ext.sym.as_str()) && matches!(x.ty, Ty::Fn(..)) {
                        self.hand(&v, x.sp, true);
                    }
                }
                if ext.sym.starts_with("fdg_") {
                    self.whole(Org::Site(addr(e)), &e.ty) // the runtime gives new data
                } else {
                    self.id(&e.ty).map(|t| (Org::Unknown, t)).into_iter().collect()
                }
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => self.builtin(e, *b, a),
            _ => Objs::new(),
        }
    }
    /// The value of the function `f` of a built-in for items `v`.
    fn each(&mut self, f: &'a Expr, v: &Objs, site: usize) -> Objs {
        match &f.k {
            EK::Fun(ps, body) => {
                for (_, _, id) in ps {
                    self.bind(*id, v.clone());
                }
                self.expr(body)
            }
            EK::Func(i) => {
                let n = self.p.funcs[*i].nparams;
                self.call(*i, &vec![v.clone(); n], site, f.sp)
            }
            _ => {
                let Ty::Fn(ps, _) = &f.ty else { return Objs::new() };
                let g = self.expr(f);
                self.call_value(&g, &vec![v.clone(); ps.len()], site, f.sp)
            }
        }
    }
    fn builtin(&mut self, e: &'a Expr, b: B, a: &'a [Expr]) -> Objs {
        if b == B::Conc {
            return self.conc(e, a);
        }
        let Some(first) = a.first() else { return Objs::new() };
        let x = self.expr(first);
        let name = if let EK::Call(n, ..) = &e.k { Some(n.clone()) } else { None };
        if a.len() > 1 && matches!(b, B::Map | B::Filter | B::Any | B::All | B::Count | B::SortBy) {
            let items = self.inside(&x);
            let r = self.each(&a[1], &items, addr(e));
            return match b {
                B::Map => self.new(e, &r),
                B::Filter => self.new(e, &items),
                B::SortBy => {
                    self.place = self.place_of(first);
                    self.write(&x, e.sp, name.map(Arc::from), false, 0);
                    Objs::new()
                }
                _ => Objs::new(),
            };
        }
        let rest = self.exprs(&a[1..]);
        if matches!(b, B::Push | B::Pop | B::Sort | B::Reverse | B::Remove | B::Insert | B::Delete) {
            self.store(&x, &rest);
            self.named_at(&rest, e.sp, "put into other data");
            self.place = self.place_of(first);
            self.write(&x, e.sp, name.map(Arc::from), false, if matches!(b, B::Push | B::Insert) { 3 } else { 0 });
        }
        match b {
            B::Array => self.new(e, &rest),
            B::Slice | B::Copy | B::Unique => {
                let items = self.inside(&x);
                self.new(e, &items)
            }
            _ => {
                // pop, get, remove: an item, also as `T?`; for the others new data of plain values
                let mut items = self.inside(&x);
                items.extend(&rest);
                let t = self.id(&e.ty);
                let mut r: Objs = items.iter().filter(|x| Some(x.1) == t).copied().collect();
                r.extend(self.new(e, &items));
                r
            }
        }
    }
    fn conc(&mut self, e: &'a Expr, a: &'a [Expr]) -> Objs {
        let EK::Int(o) = a[0].k else { return Objs::new() };
        if o == op::SPAWN {
            match &a[1].k {
                EK::CallFn(f, v) => {
                    let f = self.expr(f);
                    self.exprs(v); // copied
                    self.hand(&f, e.sp, false);
                }
                EK::Call(_, _, v, _) => {
                    self.exprs(v); // copied
                }
                _ => {}
            }
            return Objs::new();
        }
        if o == op::JOB {
            let f = self.expr(&a[2]);
            let mut us: Vec<usize> = f.iter().flat_map(|f| self.codes_of(*f)).collect();
            if let EK::Func(i) = a[2].k {
                self.reads.insert(i);
                us.push(i);
            }
            if self.errs.is_some() {
                let mut ids = BTreeSet::new();
                for u in us {
                    if let Some(m) = self.used_global(u) {
                        self.add(Diag::new("FDG0012", e.sp, format!("{m} and is a job, which runs on another thread; globals belong to the main thread: give the job its data in an array or a struct that it captures")));
                    }
                    let caps = &self.units[u].caps;
                    for x in self.sums[u].writes.keys() {
                        match x.0 {
                            Org::Param(k) if k < caps.len() => ids.insert(caps[k].0 as i64),
                            Org::Unknown => ids.insert(-1),
                            _ => false,
                        };
                    }
                }
                self.jobs.push((self.units[self.unit].func, e.sp, ids));
            }
        }
        if o == op::RING_READ {
            let out = self.expr(&a[2]);
            self.write(&out, e.sp, Some("ring_read".into()), false, 0);
        }
        self.exprs(&a[1..]);
        self.whole(Org::Site(addr(e)), &e.ty) // a copy for this thread
    }
}
/// How the objects of a called function are objects of the caller.
struct Map<'c> {
    args: &'c [Objs],
    /// all that an argument reaches, when first needed
    deep: Vec<Option<Objs>>,
    given: BTreeMap<usize, Objs>,
    made: Org,
}

/// Is there anything to look at: parallel code, or a function value that goes to another thread?
/// Has the program parallel code, a job or a spawn of a function value, or a C function that takes them? Else
/// `conc::races`, `conc::jobs` and `races` find nothing.
pub(super) fn needed(p: &Prog) -> bool {
    let mut found = p.funcs.iter().any(|f| f.ext.as_ref().is_some_and(|e| HANDS.contains(&e.sym.as_str())));
    for f in p.funcs.iter().filter(|f| f.ext.is_none()) {
        if found {
            break;
        }
        visit(&f.body, &mut |n| match n {
            Node::S(Stmt { k: SK::Conc(c), .. }) if !matches!(**c, Conc::Lock { .. }) => found = true,
            Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), .. }) if matches!(a[0].k, EK::Int(op::JOB)) || matches!(a[0].k, EK::Int(op::SPAWN)) && matches!(a[1].k, EK::CallFn(..)) => found = true,
            _ => {}
        });
    }
    found
}

/// FDG0011 and FDG0012 for data that src/check/conc.rs, which goes by names, does not see. Also completes what
/// `conc::jobs` wrote into each `job(g, f)`: the captured data that f changes under another name.
pub(super) fn races(p: &mut Prog) -> Vec<Diag> {
    if !needed(p) {
        return vec![];
    }
    let (errs, jobs) = find(p);
    for (f, sp, ids) in jobs.into_iter().filter(|j| !j.2.is_empty()) {
        let mut body = std::mem::take(&mut p.funcs[f].body);
        crate::conc::each_expr_mut(&mut body, &mut |e: &mut Expr| {
            if e.sp != sp {
                return;
            }
            let EK::Call(_, _, a, Callee::Builtin(B::Conc)) = &mut e.k else { return };
            if !matches!(a[0].k, EK::Int(op::JOB)) {
                return;
            }
            if let Some(Expr { k: EK::Str(t), .. }) = a.get_mut(4) {
                let had: Vec<i64> = t.split(' ').filter_map(|w| w.split_once(':')?.0.parse().ok()).collect();
                for id in ids.iter().filter(|i| !had.contains(i) && !had.contains(&-1)) {
                    // it may also store memory there: the job keeps what it made
                    *t = format!("{t} {id}:1").trim_start().to_string();
                }
            }
        });
        p.funcs[f].body = body;
    }
    errs
}
fn find(p: &Prog) -> (Vec<Diag>, Vec<Job>) {
    let mut units: Vec<Unit> = p
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| Unit { func: i, name: f.name.as_str().into(), stmts: &f.body, expr: None, params: (0..f.nparams).collect(), caps: vec![], ret: f.ret_ty.clone() })
        .collect();
    // what is in each function, on all cores for a large program
    let found = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= super::MIN_PARALLEL, |f| {
        let mut own = Found::default();
        let mut inner = vec![];
        if f.ext.is_none() {
            visit(&f.body, &mut |n| {
                own.look(p, n);
                let Node::E(Expr { k: EK::Closure(LAMBDA, v), ty, .. }) = n else { return };
                let (EK::Fun(_, body), EK::Int(start)) = (&v[0].k, &v[1].k) else { return };
                let (mut x, mut caps) = (Found::default(), Vec::<(usize, String)>::new());
                visit_expr(body, &mut |n| {
                    x.look(p, n);
                    if let Node::E(Expr { k: EK::Var(name, id), .. }) = n {
                        if (*id as i128) < *start && !caps.iter().any(|c| c.0 == *id) {
                            caps.push((*id, name.clone()));
                        }
                    }
                });
                inner.push((&v[0], ty, caps, x));
            });
        }
        (own, inner)
    });
    let mut lambdas = HashMap::new();
    let mut values: Vec<(&Ty, usize)> = vec![];
    let mut inside: Vec<Found> = vec![];
    let mut late = vec![];
    for (i, (own, inner)) in found.into_iter().enumerate() {
        values.extend(&own.values);
        inside.push(own);
        for (e, ty, caps, x) in inner {
            let EK::Fun(ps, body) = &e.k else { continue };
            let params = caps.iter().map(|c| c.0).chain(ps.iter().map(|x| x.2)).collect();
            let ret = if let Ty::Fn(_, r) = ty { (**r).clone() } else { Ty::Void };
            lambdas.insert(addr(e), units.len());
            values.push((ty, units.len()));
            units.push(Unit { func: i, name: format!("{} lambda", p.funcs[i].name).into(), stmts: &[], expr: Some(body), params, caps, ret });
            late.push(x);
        }
    }
    inside.extend(late);
    let mut tys = Types { p, all: vec![], ids: HashMap::new(), parts: vec![], shared: BTreeSet::new(), whole: false };
    for f in &p.funcs {
        for t in &f.locals {
            tys.add(t);
        }
    }
    let (mut by_type, mut named): (HashMap<TyId, Vec<usize>>, HashSet<(TyId, usize)>) = Default::default();
    for (t, u) in values {
        let Some(t) = tys.add(t) else { continue };
        // a named function may be a value in many places, an inline one only in its own
        if u >= p.funcs.len() || named.insert((t, u)) {
            by_type.entry(t).or_default().push(u);
        }
    }
    let mut sums: Vec<Sum> = vec![Sum::default(); units.len()];
    let own: Vec<bool> = inside.iter().map(|x| x.conc).collect();
    let (order, calls) = order(inside, &lambdas);
    let n = units.len();
    // rank: first the level, so that units of one level can be walked at the same time
    let mut rank = vec![(0, 0); n];
    for (i, u) in order.iter().enumerate() {
        rank[*u] = (calls[*u].iter().map(|v| rank[*v].0 + 1).max().unwrap_or(0), i);
    }
    let mut callers: Vec<Vec<usize>> = vec![vec![]; n];
    calls.iter().enumerate().for_each(|(u, v)| v.iter().for_each(|c| callers[*c].push(u)));
    let values: BTreeSet<usize> = by_type.values().flatten().copied().collect();
    // Only code for other threads, what it calls, and the callers of what hands their data over is looked at; each unit
    // again when what it used of another one has changed.
    let mut readers: Vec<Vec<usize>> = vec![vec![]; n];
    let mut walked = vec![false; n];
    let mut active = vec![false; n];
    let mut raised = vec![false; n];
    let mut new: Vec<usize> = (0..n).filter(|u| own[*u]).collect();
    let mut todo: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut errs: Vec<Diag>;
    let mut jobs;
    let mut needs: Vec<(&OnceLock<u8>, u8)>;
    loop {
        loop {
            while let Some(u) = new.pop() {
                if !std::mem::replace(&mut active[u], true) {
                    todo.insert(rank[u]);
                    new.extend(&calls[u]);
                }
            }
            let Some((level, _)) = todo.first().copied() else { break };
            let later = todo.split_off(&(level + 1, 0));
            let now: Vec<usize> = std::mem::replace(&mut todo, later).into_iter().map(|x| order[x.1]).collect();
            for (u, d) in walk_all(&now, &|u| walk(p, &tys, &units, &lambdas, &sums, &by_type, u, false)) {
                if !d.missing.is_empty() {
                    d.missing.iter().for_each(|t| _ = tys.add(t));
                    todo.insert(rank[u]);
                    continue;
                }
                let first = !std::mem::replace(&mut walked[u], true);
                for v in d.reads {
                    if first || !readers[v].contains(&u) {
                        readers[v].push(u);
                        new.push(v);
                    }
                }
                if d.sum.size() != sums[u].size() {
                    sums[u] = d.sum;
                    todo.extend(readers[u].iter().map(|r| rank[*r]));
                }
                if sums[u].threads() && !std::mem::replace(&mut raised[u], true) {
                    if values.contains(&u) { new.extend(0..n) } else { new.extend(&callers[u]) }
                }
            }
        }
        tys.whole = active.iter().all(|a| *a);
        if tys.whole && !p.globals.is_empty() && n > 0 {
            let mut w = Walk { p, tys: &tys, missing: vec![], asked: false, units: &units, lambdas: &lambdas, sums: &sums, reads: BTreeSet::new(), by_type: &by_type, unit: 0, env: BTreeMap::new(), out: Sum::default(), place: None, bodies: vec![], needs: BTreeMap::new(), follow: Follow::default(), made: BTreeMap::new(), via: BTreeMap::new(), jobs: vec![], loops: vec![], looped: false, changes: vec![], gives: vec![], errs: None };
            let shared = w.shared_globals();
            tys.shared = shared;
        }
        let mut look = own.clone();
        for (u, r) in readers.iter().enumerate().filter(|(u, _)| sums[*u].threads()) {
            debug_assert!(active[u]);
            r.iter().for_each(|u| look[*u] = true);
        }
        (errs, jobs, needs) = (vec![], vec![], vec![]);
        let mut asked = false;
        let now: Vec<usize> = (0..n).filter(|u| look[*u]).collect();
        for (_, d) in walk_all(&now, &|u| walk(p, &tys, &units, &lambdas, &sums, &by_type, u, true)) {
            asked |= d.asked || !d.missing.is_empty();
            d.missing.iter().for_each(|t| _ = tys.add(t));
            jobs.extend(d.jobs);
            needs.extend(d.needs);
            for e in d.errs {
                if !errs.iter().any(|x: &Diag| x.span == e.span && x.code == e.code) {
                    errs.push(e);
                }
            }
        }
        if !asked {
            break;
        }
        new.extend(0..n); // whether the data of a global stays the same is a matter of the whole program
    }
    // the lines of a `parallel { }` have one place for all
    let mut all: HashMap<*const OnceLock<u8>, (&OnceLock<u8>, u8)> = HashMap::new();
    needs.into_iter().for_each(|(k, m)| all.entry(k).or_insert((k, 0)).1 |= m);
    all.into_values().for_each(|(k, m)| _ = k.set(m));
    errs.sort_by_key(|d| d.span.s);
    (errs, jobs)
}

/// What the walk of one unit gives.
#[derive(Default)]
struct Done<'a> {
    sum: Sum,
    reads: BTreeSet<usize>,
    missing: Vec<Ty>,
    asked: bool,
    jobs: Vec<Job>,
    errs: Vec<Diag>,
    needs: Vec<(&'a OnceLock<u8>, u8)>,
}
/// Walks these units, on all cores when there are many; the results in their order.
fn walk_all<'a>(now: &[usize], one: &(dyn Fn(usize) -> Done<'a> + Sync)) -> Vec<(usize, Done<'a>)> {
    const MANY: usize = 64;
    let threads = if now.len() < MANY { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) };
    let next = AtomicUsize::new(0);
    let work = || {
        let mut v = vec![];
        loop {
            let from = next.fetch_add(MANY / 4, Relaxed);
            if from >= now.len() {
                return v;
            }
            v.extend((from..now.len().min(from + MANY / 4)).map(|i| (i, one(now[i]))));
        }
    };
    let mut all = std::thread::scope(|s| {
        let spawn = |_| std::thread::Builder::new().stack_size(8 << 20).spawn_scoped(s, work).ok();
        let others: Vec<_> = (1..threads).filter_map(spawn).collect();
        let mut v = work();
        for t in others {
            v.extend(t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        v
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|(i, d)| (now[i], d)).collect()
}

/// One unit, until what its names can be does not change; then once more for the errors.
#[allow(clippy::too_many_arguments)]
fn walk<'a>(p: &'a Prog, tys: &Types<'a>, units: &[Unit<'a>], lambdas: &HashMap<usize, usize>, sums: &[Sum], by_type: &HashMap<TyId, Vec<usize>>, unit: usize, errs: bool) -> Done<'a> {
    let u = &units[unit];
    if p.funcs[u.func].ext.is_some() {
        return Default::default();
    }
    let mut w = Walk { p, tys, missing: vec![], asked: false, units, lambdas, sums, reads: BTreeSet::new(), by_type, unit, env: BTreeMap::new(), out: sums[unit].clone(), place: None, bodies: vec![], needs: BTreeMap::new(), follow: Follow::default(), made: BTreeMap::new(), via: BTreeMap::new(), jobs: vec![], loops: vec![], looped: false, changes: vec![], gives: vec![], errs: None };
    for (k, id) in u.params.iter().enumerate() {
        let v = w.obj(Org::Param(k), &p.funcs[u.func].locals[*id]);
        w.bind(*id, v);
    }
    loop {
        let before = w.size();
        w.round(u);
        // without loops and stores, all that a statement uses was known when it was looked at
        if before == w.size() || !w.looped && w.out.held.is_empty() {
            break;
        }
    }
    if errs {
        w.errs = Some(vec![]);
        w.round(u);
        w.changed_later();
    }
    // what was made here and stays here is no matter of the callers
    let mut seen = w.out.ret.clone();
    for (x, v) in &w.out.held {
        if !matches!(x.0, Org::Site(_)) {
            seen.extend(v);
        }
    }
    seen.extend(w.out.calls.values().flatten().flatten());
    let seen = w.reach(&seen);
    let out = |x: &Obj| !matches!(x.0, Org::Site(_)) || seen.contains(x);
    w.out.gave.retain(|x, _| out(x));
    w.out.held.retain(|x, _| out(x));
    w.out.codes.retain(|x, _| out(x));
    Done { sum: w.out, reads: w.reads, missing: w.missing, asked: w.asked, jobs: w.jobs, errs: w.errs.unwrap_or_default(), needs: w.needs.into_values().collect() }
}
/// What is in a function or inline function: code for other threads, whom it calls (a function, or the place of an
/// inline one), and the named functions that are values there.
#[derive(Default)]
struct Found<'a> {
    conc: bool,
    calls: Vec<Result<usize, usize>>,
    values: Vec<(&'a Ty, usize)>,
}
impl<'a> Found<'a> {
    fn look(&mut self, p: &Prog, n: Node<'a>) {
        match n {
            Node::S(Stmt { k: SK::Conc(c), .. }) => self.conc |= !matches!(**c, Conc::Lock { .. }),
            Node::E(Expr { k: EK::Call(_, _, _, Callee::Builtin(B::Conc)), .. }) => self.conc = true,
            Node::E(Expr { k: EK::Call(_, _, _, Callee::User(i)), .. }) => {
                self.conc |= p.funcs[*i].ext.as_ref().is_some_and(|e| HANDS.contains(&e.sym.as_str()));
                self.calls.push(Ok(*i));
            }
            Node::E(Expr { k: EK::Closure(LAMBDA, a), .. }) => self.calls.extend(a.first().map(|x| Err(addr(x)))),
            Node::E(Expr { k: EK::Closure(g, _), ty, .. }) => {
                self.calls.push(Ok(*g));
                self.values.push((ty, *g));
            }
            _ => {}
        }
    }
}
/// The units with the called ones first, where that is possible, and whom each calls.
fn order(inside: Vec<Found>, lambdas: &HashMap<usize, usize>) -> (Vec<usize>, Vec<Vec<usize>>) {
    let calls: Vec<Vec<usize>> = inside.into_iter().map(|x| x.calls.into_iter().filter_map(|c| c.map_or_else(|a| lambdas.get(&a).copied(), Some)).collect()).collect();
    let (mut out, mut seen) = (vec![], vec![false; calls.len()]);
    for u in 0..calls.len() {
        let mut todo = vec![(u, 0)];
        while let Some((u, k)) = todo.pop() {
            if k == 0 && std::mem::replace(&mut seen[u], true) {
                continue;
            }
            match calls[u].get(k) {
                Some(v) => todo.extend([(u, k + 1), (*v, 0)]),
                None => out.push(u),
            }
        }
    }
    (out, calls)
}
impl<'a> Walk<'a, '_> {
    /// Sets only grow, so the same size means the same.
    fn size(&self) -> usize {
        self.env.values().map(|v| v.len()).sum::<usize>() + self.made.values().map(|v| v.len()).sum::<usize>() + self.out.size()
    }
    fn round(&mut self, u: &Unit<'a>) {
        self.block(u.stmts);
        if let Some(e) = u.expr {
            let v = self.expr(e);
            if u.ret != Ty::Void {
                self.out.ret.extend(v);
            }
        }
    }
}
