//! Finds the places where a node of a linked structure loses its last owner (spec/memory.md, "Linked structures").
//!
//! A struct that can lead to another one of its type (a list, a tree) is never freed by the arenas of a loop alone, as
//! its nodes move between older structures. For such a type T this module tries to prove, for the whole program, that at
//! most one place (a field, an array item, a map or enum value) holds each T, and that nothing is below itself. Where a
//! place gives up a T that no other place got, and no variable is used later that may lead to it, the backends free it
//! (`Drop`). If one operation of the program cannot be proven, T stays as it was: nothing of that type is freed here.
//!
//! How: every function is run once on symbolic values. A state (`St`) has the T that variables stand for (`Obj`), what
//! holds each (`Hold`), what is known about places (`facts`), and the pairs (a, b) where a is surely not b and not below
//! b (`out`). Below means through fields of the types that are looked at, not through arrays, maps and enums: a drop
//! goes that way only.
//! - A store gives a value that nobody holds (`Hold::free`) to a place. A value that is still held somewhere else must lose
//!   that place before the next call, branch or round.
//! - What a store pushes out, and what variables no longer name when nobody holds it, is dropped there. All values that
//!   may be below it are then dead (`killed`). The use of a dead one takes that drop away (`Again::Off`): the object is
//!   left alone, which is always right.
//! - A statement can be looked at several times, with other states: a drop stands there only if it is right each time
//!   (`kept`).
//! - A call does to the state what `Sum` of its function says; the sums are computed to a fixed point.
//!
//! All that is not known here counts against T (`Again::Bad`).
use crate::ast::*;
use crate::diag::Span;
use crate::fast::{blocks, exprs, parts, var};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// Where a drop stands
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum At {
    /// what the assignment (its address) replaces: a place or a variable
    Old(usize),
    /// the end of a block (address of its first statement) for a variable
    End(usize, usize),
    /// after a statement (its address), the last one that reads a variable
    After(usize, usize),
    /// before a `return`, `break` or `continue`, for a variable
    Exit(usize, usize),
    /// the value of an expression statement
    Value(usize),
}
/// What the backends insert. For `End` and `Exit` with the fields (a bit mask) that no longer own what they lead to.
pub type Drops = BTreeMap<At, u64>;

pub struct Plan {
    /// the structs, by number, that may be freed
    pub types: BTreeSet<usize>,
    /// per function
    pub drops: Vec<Drops>,
    /// why the others are not, for `FLEDGE_LINEAR=2`
    pub why: Vec<String>,
}

type Obj = u32;
/// function and place of a drop
type Site = (usize, At);
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Base {
    Obj(Obj),
    Var(usize),
    /// a place that has no name
    Anon(u32),
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Step {
    Field(usize, usize),
    Int(i128),
    Var(usize),
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Place {
    base: Base,
    path: Vec<Step>,
}
impl Place {
    /// A field of one of the types looked at: its struct is `base`
    fn direct(&self) -> Option<(Obj, usize)> {
        match (&self.base, &self.path[..]) {
            (Base::Obj(o), [Step::Field(_, f)]) => Some((*o, *f)),
            _ => None,
        }
    }
    fn indexed(&self) -> bool {
        self.path.iter().any(|s| !matches!(s, Step::Field(..)))
    }
}
#[derive(Clone, PartialEq, Default, Debug)]
struct Hold {
    at: Vec<Place>,
    /// places that are not known
    some: usize,
}
impl Hold {
    fn n(&self) -> usize {
        self.at.len() + self.some
    }
    fn free(&self) -> bool {
        self.n() == 0
    }
}
#[derive(Clone, PartialEq, Debug)]
struct Val {
    ty: usize,
    hold: Hold,
    /// fields whose value has another owner now; what they lead to is not dropped with this one
    stale: u64,
    /// the drops after which this value, or what a stale field leads to, may be gone
    killed: BTreeSet<Site>,
    gone: BTreeSet<Site>,
    /// made in this run of the function, with all below it
    new: bool,
    /// in how many loops of the function, one more; for a value from an earlier round one less
    level: usize,
}
#[derive(Clone, PartialEq, Default, Debug)]
struct St {
    /// variables of a type looked at (or `T?`); None: surely `none`
    vars: BTreeMap<usize, Option<Obj>>,
    vals: BTreeMap<Obj, Val>,
    out: BTreeSet<(Obj, Obj)>,
    facts: BTreeMap<Place, Option<Obj>>,
    /// the value of each parameter that the caller still has
    params: BTreeMap<usize, Obj>,
}
/// What a call does
#[derive(Clone, PartialEq, Default, Debug)]
struct Sum {
    /// stores into places of the types looked at that are older than the call
    writes: bool,
    /// removes items of arrays or maps, or assigns containers
    shifts: bool,
    drops: BTreeSet<Site>,
    /// the drops may free the value of this parameter
    mayfree: Vec<bool>,
    /// the result: None: always `none` so far; nobody holds it; and it is new
    gives: Option<bool>,
    fresh: bool,
    /// no field of the result leads to a value of a type looked at
    bare: bool,
}
enum Again {
    /// the type is out
    Bad(usize, String),
    /// these drops are out
    Off(BTreeSet<Site>),
    /// this parameter gets a value that nobody holds
    Take(usize, usize),
}
type Res<T> = Result<T, Again>;

/// What an expression gives
#[derive(Clone, Copy, PartialEq, Debug)]
enum Got {
    /// a value of a type looked at, or `none`
    Val(Option<Obj>),
    Other,
}

struct Scan<'a> {
    p: &'a Prog,
    types: BTreeSet<usize>,
    /// the types from which one can get to each type of `types`
    reach: HashMap<Ty, BTreeSet<usize>>,
    sums: Vec<Sum>,
    takes: Vec<BTreeSet<usize>>,
    off: HashSet<Site>,
    /// types with a drop that frees more than the end of the block or function would: a value that is older
    worth: BTreeSet<usize>,
    /// parameters by function that may get a value whose fields lead to others: from a call, or from code not looked at
    laden: Vec<BTreeSet<usize>>,
}

/// Can one get from a value of `t` to a struct of `of`? Function values and handles can hide everything.
fn reaches(p: &Prog, t: &Ty, seen: &mut HashSet<Ty>, out: &mut BTreeSet<usize>) {
    if !seen.insert(t.clone()) {
        return;
    }
    match t {
        Ty::Arr(x) | Ty::Handle(_, x) => reaches(p, x, seen, out),
        Ty::Map(k, x) => {
            reaches(p, k, seen, out);
            reaches(p, x, seen, out)
        }
        Ty::Struct(s) => {
            out.insert(*s);
            p.structs[*s].tys.iter().for_each(|x| reaches(p, x, seen, out))
        }
        Ty::Enum(e, _) => p.enums[*e].variants.iter().flat_map(|v| &v.tys).for_each(|x| reaches(p, x, seen, out)),
        Ty::Fn(a, r) => {
            a.iter().for_each(|x| reaches(p, x, seen, out));
            reaches(p, r, seen, out)
        }
        _ => {}
    }
}

/// The struct in a `T?`
fn option(p: &Prog, t: &Ty) -> Option<usize> {
    let Ty::Enum(e, 0) = t else { return None };
    let e = &p.enums[*e];
    match e.variants.first().map(|v| &v.tys[..]) {
        Some([Ty::Struct(s)]) if e.names == "some none" => Some(*s),
        _ => None,
    }
}

/// Do fields of type T or T? alone lead from this struct back to it? A drop goes that way only, so where the links are in
/// arrays or maps it would free one struct and leave the rest.
fn linked(p: &Prog, s: usize) -> bool {
    let (mut todo, mut seen) = (vec![s], HashSet::new());
    while let Some(i) = todo.pop() {
        for t in &p.structs[i].tys {
            let k = if let Ty::Struct(k) = t { Some(*k) } else { option(p, t) };
            match k {
                Some(k) if k == s => return true,
                Some(k) if seen.insert(k) => todo.push(k),
                _ => {}
            }
        }
    }
    false
}

pub fn plan(p: &Prog) -> Plan {
    let mut plan = Plan { types: BTreeSet::new(), drops: vec![Drops::new(); p.funcs.len()], why: vec![] };
    // structs that the program deletes by hand are its own business
    let mine = |i: usize| !p.structs[i].del;
    // structs that lead to their own type
    let mut types = BTreeSet::new();
    for (i, s) in p.structs.iter().enumerate() {
        let mut out = BTreeSet::new();
        let mut seen = HashSet::new();
        s.tys.iter().for_each(|t| reaches(p, t, &mut seen, &mut out));
        if mine(i) && !p.is_shared(s) && out.contains(&i) && linked(p, i) && !s.value && !s.by_value && !s.c && s.tys.len() <= 64 {
            types.insert(i);
        }
    }
    if types.is_empty() || p.attrs.iter().any(|a| a.name == "export") {
        return plan;
    }
    // module-level variables are everybody's
    for g in p.structs.iter().filter(|s| s.name == GLOBALS) {
        let mut out = BTreeSet::new();
        g.tys.iter().for_each(|t| reaches(p, t, &mut HashSet::new(), &mut out));
        for t in out {
            if types.remove(&t) {
                plan.why.push(format!("{}: a module-level variable", p.structs[t].name));
            }
        }
    }
    let mut off = HashSet::new();
    let mut takes = vec![BTreeSet::new(); p.funcs.len()];
    for _ in 0..400 {
        if types.is_empty() {
            return plan;
        }
        let mut s = Scan { p, types: types.clone(), reach: HashMap::new(), sums: vec![], takes: takes.clone(), off: off.clone(), worth: BTreeSet::new(), laden: vec![] };
        match s.all() {
            Ok(_) if s.worth.len() < types.len() => {
                for t in types.difference(&s.worth) {
                    plan.why.push(format!("{}: all that could be freed goes with its block", p.structs[*t].name));
                }
                types = s.worth;
                off.clear();
                takes.iter_mut().for_each(BTreeSet::clear);
            }
            Ok(drops) => {
                plan.types = types;
                plan.drops = drops;
                return plan;
            }
            Err(Again::Bad(t, why)) => {
                plan.why.push(format!("{}: {why}", p.structs[t].name));
                types.remove(&t);
                // what was decided for this type does not matter to the others
                off.clear();
                takes.iter_mut().for_each(BTreeSet::clear);
            }
            Err(Again::Off(s)) => off.extend(s),
            Err(Again::Take(f, i)) => {
                takes[f].insert(i);
            }
        }
    }
    plan.why.push("too many steps".into());
    plan
}

impl<'a> Scan<'a> {
    fn reach(&mut self, t: &Ty) -> BTreeSet<usize> {
        if let Some(r) = self.reach.get(t) {
            return r.clone();
        }
        let mut out = BTreeSet::new();
        reaches(self.p, t, &mut HashSet::new(), &mut out);
        out.retain(|t| self.types.contains(t));
        self.reach.insert(t.clone(), out.clone());
        out
    }
    /// The struct looked at of which `t` is a value, or a `T?`
    fn node(&self, t: &Ty) -> Option<usize> {
        let s = match t {
            Ty::Struct(s) => Some(*s),
            _ => option(self.p, t),
        };
        s.filter(|s| self.types.contains(s))
    }
    fn all(&mut self) -> Res<Vec<Drops>> {
        let p = self.p;
        self.sums = p.funcs.iter().map(|f| Sum { mayfree: vec![false; f.nparams], fresh: true, bare: true, ..Sum::default() }).collect();
        // functions that have nothing to do with these types only matter for what they call
        let mut drops = vec![Drops::new(); p.funcs.len()];
        self.laden = vec![BTreeSet::new(); p.funcs.len()];
        for f in &p.funcs {
            unseen(&f.body, false, &mut |g| self.laden[g].extend(0..p.funcs[g].nparams));
        }
        for _ in 0..100 {
            let mut same = true;
            self.worth.clear();
            let laden: usize = self.laden.iter().map(|l| l.len()).sum();
            for (i, f) in p.funcs.iter().enumerate() {
                if f.ext.is_some() {
                    continue;
                }
                let (sum, d) = Run::new(self, i, f).func()?;
                if sum != self.sums[i] {
                    self.sums[i] = sum;
                    same = false;
                }
                drops[i] = d;
            }
            if same && laden == self.laden.iter().map(|l| l.len()).sum::<usize>() {
                return Ok(drops);
            }
        }
        let t = *self.types.iter().next().unwrap();
        Err(Again::Bad(t, "no fixed point".into()))
    }
}

/// How control leaves a block besides its end: the states at each `break` and `continue`
#[derive(Default)]
struct Loop {
    breaks: Vec<St>,
    nexts: Vec<St>,
    /// variables that live outside of the loop
    depth: usize,
}
struct Run<'s, 'a> {
    s: &'s mut Scan<'a>,
    me: usize,
    f: &'a Func,
    sum: Sum,
    drops: Drops,
    /// places for drops where on some visit there is a value that must stay. The drop would run on each visit, so there
    /// is none
    kept: BTreeSet<At>,
    /// see `last_reads`, by the address of the block
    last: HashMap<usize, Rc<Vec<Vec<usize>>>>,
    next: Obj,
    anon: u32,
    /// variables that never change after their declaration
    fixed: HashSet<usize>,
    loops: Vec<Loop>,
    /// variables declared so far, by block, innermost last
    scope: Vec<usize>,
    /// a `return` is looked at
    leaves: bool,
    /// in how many loops each variable is declared
    depth: HashMap<usize, usize>,
}

impl<'s, 'a> Run<'s, 'a> {
    fn new(s: &'s mut Scan<'a>, me: usize, f: &'a Func) -> Self {
        fn changed(b: &[Stmt], out: &mut HashSet<usize>) {
            for s in b {
                if let SK::Assign(l, ..) = &s.k {
                    out.extend(var(l));
                }
                blocks(s).into_iter().for_each(|b| changed(b, out));
            }
        }
        let mut ch = HashSet::new();
        changed(&f.body, &mut ch);
        let fixed = (0..f.locals.len()).filter(|v| !ch.contains(v)).collect();
        let sum = Sum { mayfree: vec![false; f.nparams], fresh: true, bare: true, ..Sum::default() };
        Run { s, me, f, sum, drops: Drops::new(), kept: BTreeSet::new(), last: HashMap::new(), next: 0, anon: 0, fixed, loops: vec![], scope: vec![], leaves: false, depth: HashMap::new() }
    }
    fn func(mut self) -> Res<(Sum, Drops)> {
        let mut st = St::default();
        for v in 0..self.f.nparams {
            let Some(t) = self.s.node(&self.f.locals[v]) else { continue };
            let take = self.s.takes[self.me].contains(&v);
            let o = self.make(&mut st, t, if take { Hold::default() } else { Hold { at: vec![], some: 1 } });
            st.vars.insert(v, Some(o));
            if !self.s.laden[self.me].contains(&v) {
                self.lone(&mut st, o);
            }
            if !take {
                st.params.insert(v, o);
            }
        }
        // two values that nobody holds are two
        let free: Vec<Obj> = st.vals.iter().filter(|(_, v)| v.hold.free()).map(|(o, _)| *o).collect();
        for a in &free {
            for b in st.vals.keys().copied().collect::<Vec<_>>() {
                if b != *a {
                    st.out.insert((*a, b));
                    if free.contains(&b) {
                        st.out.insert((b, *a));
                    }
                }
            }
        }
        self.scope = (0..self.f.nparams).collect();
        let f = self.f;
        if let Some(mut st) = self.block(&f.body, st)? {
            self.leave(&mut st, 0, At::End(at(&f.body), 0))?;
        }
        let not: BTreeSet<Site> = self.drops.keys().filter(|a| self.kept.contains(a)).map(|a| (self.me, *a)).collect();
        if !not.is_empty() {
            return Err(Again::Off(not));
        }
        Ok((self.sum, self.drops))
    }
    fn bad<T>(&self, t: usize, why: &str, sp: Span) -> Res<T> {
        Err(Again::Bad(t, format!("{why} (function {}, line {})", self.f.name, sp.line)))
    }
    fn make(&mut self, st: &mut St, ty: usize, hold: Hold) -> Obj {
        self.next += 1;
        st.vals.insert(self.next, Val { ty, hold, stale: 0, killed: BTreeSet::new(), gone: BTreeSet::new(), new: false, level: self.loops.len() + 1 });
        self.next
    }

    /// The fields of a struct that hold values of the types looked at, as places
    fn links(&self, st: &St, o: Obj) -> Vec<Place> {
        let t = st.vals[&o].ty;
        self.s.p.structs[t].tys.iter().enumerate().filter(|(_, x)| self.s.node(x).is_some()).map(|(f, _)| Place { base: Base::Obj(o), path: vec![Step::Field(t, f)] }).collect()
    }
    /// Do these fields surely hold nothing?
    fn is_lone(&self, st: &St, o: Obj) -> bool {
        self.links(st, o).iter().all(|p| st.facts.get(p) == Some(&None))
    }
    fn lone(&self, st: &mut St, o: Obj) {
        self.links(st, o).into_iter().for_each(|p| {
            st.facts.insert(p, None);
        });
    }

    // ---- places ----

    /// Are these surely two places?
    fn apart(st: &St, a: &Place, b: &Place) -> bool {
        match (a.path.last(), b.path.last()) {
            (Some(Step::Field(s, f)), Some(Step::Field(t, g))) if (s, f) != (t, g) => return true,
            // a field and an item
            (Some(Step::Field(..)), Some(Step::Int(_) | Step::Var(_))) | (Some(Step::Int(_) | Step::Var(_)), Some(Step::Field(..))) => return true,
            _ => {}
        }
        match (a.direct(), b.direct()) {
            (Some((x, _)), Some((y, _))) => x != y && Self::two(st, x, y),
            _ => match (&a.path[..], &b.path[..]) {
                // items of the same array
                ([p @ .., Step::Int(i)], [q @ .., Step::Int(j)]) => a.base == b.base && p == q && i != j,
                _ => false,
            },
        }
    }
    /// Are these surely two values?
    fn two(st: &St, x: Obj, y: Obj) -> bool {
        if x == y {
            return false;
        }
        if st.out.contains(&(x, y)) || st.out.contains(&(y, x)) {
            return true;
        }
        // held by different places
        match (&st.vals[&x].hold, &st.vals[&y].hold) {
            (Hold { at: a, some: 0 }, Hold { at: b, some: 0 }) if a.len() == 1 && b.len() == 1 => a[0] != b[0] && match (a[0].direct(), b[0].direct()) {
                // fields of values: only one step, else this could go in circles
                (Some((i, f)), Some((j, g))) => f != g || i != j && (st.out.contains(&(i, j)) || st.out.contains(&(j, i))),
                _ => Self::apart_shallow(&a[0], &b[0]),
            },
            _ => false,
        }
    }
    fn apart_shallow(a: &Place, b: &Place) -> bool {
        match (a.path.last(), b.path.last()) {
            (Some(Step::Field(s, f)), Some(Step::Field(t, g))) => (s, f) != (t, g),
            (Some(Step::Int(i)), Some(Step::Int(j))) => a.base == b.base && a.path[..a.path.len() - 1] == b.path[..b.path.len() - 1] && i != j,
            (Some(Step::Field(..)), Some(_)) | (Some(_), Some(Step::Field(..))) => true,
            _ => false,
        }
    }
    /// The name of a place, if it has one that means the same as long as nothing is stored. Evaluates what stands before it.
    fn place(&mut self, st: &mut St, e: &'a Expr) -> Res<Option<Place>> {
        match &e.k {
            EK::Field(x, _, _, f) => {
                let Ty::Struct(s) = x.ty else {
                    self.eval(st, x)?;
                    return Ok(None);
                };
                if let Some(t) = self.s.node(&x.ty) {
                    let Got::Val(Some(o)) = self.eval(st, x)? else { return self.bad(t, "a field of nothing", e.sp) };
                    self.used(st, o)?;
                    return Ok(Some(Place { base: Base::Obj(o), path: vec![Step::Field(s, *f)] }));
                }
                Ok(self.inner(st, x)?.map(|mut p| {
                    p.path.push(Step::Field(s, *f));
                    p
                }))
            }
            EK::Index(x, i) => {
                let p = self.inner(st, x)?;
                self.eval(st, i)?;
                let step = match &i.k {
                    EK::Int(n) => Step::Int(*n),
                    EK::Var(_, v) if self.fixed.contains(v) => Step::Var(*v),
                    _ => return Ok(None),
                };
                Ok(p.map(|mut p| {
                    p.path.push(step);
                    p
                }))
            }
            _ => {
                self.eval(st, e)?;
                Ok(None)
            }
        }
    }
    /// The same for what stands before a field or index: also a variable
    fn inner(&mut self, st: &mut St, e: &'a Expr) -> Res<Option<Place>> {
        match &e.k {
            EK::Var(_, v) if self.s.node(&e.ty).is_none() => Ok(self.fixed.contains(v).then(|| Place { base: Base::Var(*v), path: vec![] })),
            EK::Field(..) | EK::Index(..) => self.place(st, e),
            _ => {
                self.eval(st, e)?;
                Ok(None)
            }
        }
    }

    // ---- values ----

    /// A value is used: were there drops that may have freed it?
    fn used(&self, st: &St, o: Obj) -> Res<()> {
        let v = &st.vals[&o];
        if v.killed.is_empty() { Ok(()) } else { Err(Again::Off(v.killed.clone())) }
    }
    /// Reads a place of a type looked at
    fn load(&mut self, st: &mut St, t: usize, p: Option<Place>) -> Res<Option<Obj>> {
        let Some(p) = p else {
            return Ok(Some(self.make(st, t, Hold { at: vec![], some: 1 })));
        };
        let from = p.direct();
        if let Some((x, f)) = from {
            let v = &st.vals[&x];
            if v.stale >> f & 1 == 1 && !v.gone.is_empty() {
                return Err(Again::Off(v.gone.clone()));
            }
        }
        if let Some(o) = st.facts.get(&p) {
            return Ok(*o);
        }
        if from.is_some_and(|(x, f)| st.vals[&x].stale >> f & 1 == 1) {
            return Ok(Some(self.make(st, t, Hold { at: vec![], some: 1 })));
        }
        let before: Vec<Obj> = st.vals.keys().copied().collect();
        let o = self.make(st, t, Hold { at: vec![p.clone()], some: 0 });
        // no other place holds it, so every value with a holder of its own that is another place is another value
        for &y in &before {
            let hold = &st.vals[&y].hold;
            let other = hold.free() || hold.some == 0 && hold.at.len() == 1 && Self::apart(st, &hold.at[0], &p);
            let free = hold.free();
            let parent = hold.at.first().filter(|_| hold.n() == 1).map(|q| q.direct());
            match from {
                Some((x, _)) => {
                    // y not at or below x: not at or below o
                    if x == y || st.out.contains(&(y, x)) {
                        st.out.insert((y, o));
                    }
                    // o below y: y is o, or x is at or below y
                    if other && x != y && st.out.contains(&(x, y)) {
                        st.out.insert((o, y));
                    }
                }
                None => {
                    if other {
                        st.out.insert((o, y));
                    }
                }
            }
            // y below o: y is o, or what holds y is at or below o
            let up = match parent {
                _ if free => true,
                Some(None) => true,
                Some(Some((z, _))) => z != y && st.out.contains(&(z, o)),
                None => false,
            };
            if other && up {
                st.out.insert((y, o));
            }
        }
        // once more for those whose holder was decided above
        for &y in &before {
            let hold = &st.vals[&y].hold;
            if hold.n() == 1 && hold.some == 0 && Self::apart(st, &hold.at[0], &p) {
                if let Some((z, _)) = hold.at[0].direct() {
                    if st.out.contains(&(z, o)) {
                        st.out.insert((y, o));
                    }
                }
            }
        }
        st.facts.insert(p, Some(o));
        Ok(Some(o))
    }
    /// A place takes this value (None: a place without a name)
    fn give(&mut self, st: &mut St, got: Got, p: Option<Place>, sp: Span) -> Res<()> {
        let Got::Val(Some(v)) = got else {
            if let (Some(p), Got::Val(None)) = (p, got) {
                st.facts.insert(p, None);
            }
            return Ok(());
        };
        self.used(st, v)?;
        let ty = st.vals[&v].ty;
        if st.vals[&v].stale != 0 {
            return self.bad(ty, "a value is stored while one of its fields leads to a value of another owner", sp);
        }
        if st.vals[&v].hold.some > 0 {
            if let Some((&i, _)) = st.params.iter().find(|(_, o)| **o == v) {
                return Err(Again::Take(self.me, i));
            }
            return self.bad(ty, "a value that has an owner is stored in a second place", sp);
        }
        let to = p.as_ref().and_then(Place::direct);
        if let Some((x, _)) = to {
            if !st.out.contains(&(x, v)) {
                // a parameter that the caller gives away is in nothing, so not below v either
                if let Some((&i, _)) = st.params.iter().find(|(_, o)| **o == x) {
                    return Err(Again::Take(self.me, i));
                }
                return self.bad(ty, "a value may be stored below itself", sp);
            }
            // what x is at or below now has v below it
            let above: Vec<Obj> = st.vals.keys().copied().filter(|o| !st.out.contains(&(x, *o))).collect();
            let old = st.out.clone();
            st.out.retain(|(b, o)| !above.contains(o) || old.contains(&(*b, v)));
            if !st.vals[&v].new {
                for o in above {
                    st.vals.get_mut(&o).unwrap().new = false;
                }
            }
        }
        let level = to.map_or(0, |(x, _)| st.vals[&x].level);
        let w = st.vals.get_mut(&v).unwrap();
        w.level = w.level.min(level);
        // a place in a value that nobody holds gives its part up: it is cut before that value is dropped
        let hold = &mut st.vals.get_mut(&v).unwrap().hold;
        match &p {
            Some(p) => hold.at.push(p.clone()),
            None => hold.some += 1,
        }
        self.cut(st, v);
        if let Some(p) = p {
            st.facts.insert(p, Some(v));
        }
        Ok(())
    }
    /// If v has two places and one is a field of a value x that nobody holds: that field does not count any more
    fn cut(&mut self, st: &mut St, v: Obj) {
        while st.vals[&v].hold.n() > 1 {
            let last = st.vals[&v].hold.at.len();
            let new = if st.vals[&v].hold.some > 0 { last } else { last - 1 };
            let found = st.vals[&v].hold.at[..new].iter().position(|p| p.direct().is_some_and(|(x, _)| st.vals.get(&x).is_some_and(|x| x.hold.free())));
            let Some(i) = found else { return };
            self.part(st, v, i);
        }
    }
    /// v loses its place number i, a field of a value that nobody holds: that field is not dropped with it any more
    fn part(&mut self, st: &mut St, v: Obj, i: usize) {
        let p = st.vals.get_mut(&v).unwrap().hold.at.remove(i);
        let (x, f) = p.direct().unwrap();
        st.vals.get_mut(&x).unwrap().stale |= 1 << f;
        // v left x: it is not below x any more, nor is what is below v, as far as it is known to be another value
        st.out.insert((v, x));
        let below: Vec<Obj> = st.vals.iter().filter(|(_, w)| w.hold.some == 0 && w.hold.at.len() == 1 && w.hold.at[0].direct().is_some_and(|(y, _)| y == v)).map(|(o, _)| *o).collect();
        below.into_iter().filter(|b| *b != x).for_each(|b| {
            st.out.insert((b, x));
        });
    }
    /// Forgets what is known about places that a store into `p` may change
    fn forget(st: &mut St, p: Option<&Place>, of: &dyn Fn(&Place) -> bool) {
        let gone: Vec<Place> = st.facts.keys().filter(|q| of(q) && !p.is_some_and(|p| *q == p || Self::apart(st, q, p))).cloned().collect();
        for q in gone {
            Self::lose(st, &q);
        }
    }
    fn lose(st: &mut St, q: &Place) {
        if let Some(Some(o)) = st.facts.remove(q) {
            if let Some(v) = st.vals.get_mut(&o) {
                if let Some(i) = v.hold.at.iter().position(|x| x == q) {
                    v.hold.at.remove(i);
                    v.hold.some += 1;
                }
            }
        }
    }
    /// `p` gets another value: what it held loses it. Gives a value that nobody holds any more.
    fn vacate(&mut self, st: &mut St, t: usize, p: Option<&Place>) -> Res<Option<Obj>> {
        let o = match p {
            Some(p) => {
                if let Some((x, f)) = p.direct() {
                    let v = st.vals.get_mut(&x).unwrap();
                    if v.stale >> f & 1 == 1 {
                        v.stale &= !(1 << f);
                        st.facts.remove(p);
                        return Ok(None);
                    }
                }
                self.load(st, t, Some(p.clone()))?
            }
            None => {
                self.anon += 1;
                let p = Place { base: Base::Anon(self.anon), path: vec![] };
                self.load(st, t, Some(p))?
            }
        };
        let Some(o) = o else { return Ok(None) };
        let v = st.vals.get_mut(&o).unwrap();
        match p {
            Some(p) => {
                st.facts.remove(p);
                match v.hold.at.iter().position(|x| x == p) {
                    Some(i) => {
                        v.hold.at.remove(i);
                    }
                    None => return Ok(None), // an old name of the place: the value stays with an unknown owner
                }
            }
            None => {
                st.facts.retain(|_, x| *x != Some(o));
                v.hold = Hold::default();
            }
        }
        if !v.hold.free() {
            return Ok(None);
        }
        // now that nobody holds o, fields of it that lead to a value with a second place give that up
        let kids: Vec<Obj> = st.vals.iter().filter(|(_, w)| w.hold.n() > 1).map(|(k, _)| *k).collect();
        for k in kids {
            self.cut(st, k);
        }
        Ok(Some(o))
    }
    /// Drops a value here, unless that drop is off: then it stays, with an owner nobody knows
    fn drop(&mut self, st: &mut St, o: Obj, at: At) {
        let site = (self.me, at);
        if self.s.off.contains(&site) || matches!(at, At::End(0, _)) {
            st.vals.get_mut(&o).unwrap().hold.some = 1;
            return;
        }
        // what a variable still names is taken out of it, and is then held by nobody
        let named: BTreeSet<Obj> = st.vars.values().flatten().copied().filter(|v| *v != o).collect();
        for v in named {
            let w = &st.vals[&v];
            if w.killed.is_empty() && w.hold.some == 0 && w.hold.at.len() == 1 && w.hold.at[0].direct().is_some_and(|(x, _)| x == o) {
                self.part(st, v, 0);
            }
        }
        let stale = st.vals[&o].stale;
        // what was made in this round goes with it, and what this function made when it returns
        let round = if self.leaves { 0 } else { self.loops.len() };
        if !st.vals[&o].new || st.vals[&o].level <= round {
            self.s.worth.insert(st.vals[&o].ty);
        }
        *self.drops.entry(at).or_default() |= stale;
        self.kill(st, &BTreeSet::from([site]), &|st, b| b != o && st.out.contains(&(b, o)));
    }
    /// These drops may free all values but the ones that are `safe`
    fn kill(&mut self, st: &mut St, sites: &BTreeSet<Site>, safe: &dyn Fn(&St, Obj) -> bool) {
        let all: Vec<(Obj, bool)> = st.vals.keys().map(|b| (*b, safe(st, *b))).collect();
        for (b, ok) in all {
            let v = st.vals.get_mut(&b).unwrap();
            if v.stale != 0 {
                v.gone.extend(sites);
            }
            if !ok {
                v.killed.extend(sites);
                for (i, o) in &st.params {
                    if *o == b {
                        self.sum.mayfree[*i] = true;
                    }
                }
            }
        }
        self.sum.drops.extend(sites);
    }
    /// Every value has at most one place, before the state is looked at by others
    fn commit(&mut self, st: &mut St, sp: Span) -> Res<()> {
        for (_, v) in &st.vals {
            if v.hold.n() > 1 {
                return self.bad(v.ty, "a value has two owners here", sp);
            }
        }
        Ok(())
    }
    /// Values that nothing in the state names are not needed
    fn sweep(&self, st: &mut St) {
        let named = |p: &Place, live: &BTreeSet<Obj>| {
            p.path.iter().all(|s| !matches!(s, Step::Var(v) if !self.scope.contains(v)))
                && match &p.base {
                    Base::Obj(x) => live.contains(x),
                    Base::Var(v) => self.scope.contains(v),
                    Base::Anon(_) => false,
                }
        };
        loop {
            let mut live: BTreeSet<Obj> = st.vars.values().flatten().copied().chain(st.params.values().copied()).collect();
            // what a place of a live value holds
            loop {
                let n = live.len();
                for (p, o) in &st.facts {
                    if named(p, &live) {
                        live.extend(o);
                    }
                }
                if live.len() == n {
                    break;
                }
            }
            let dead: Vec<Place> = st.facts.keys().filter(|p| !named(p, &live)).cloned().collect();
            dead.iter().for_each(|p| Self::lose(st, p));
            for v in st.vals.values_mut() {
                let n = v.hold.at.len();
                v.hold.at.retain(|p| !matches!(p.base, Base::Obj(x) if !live.contains(&x)));
                v.hold.some += n - v.hold.at.len();
            }
            st.vals.retain(|o, _| live.contains(o));
            st.out.retain(|(a, b)| live.contains(a) && live.contains(b));
            if dead.is_empty() {
                return;
            }
        }
    }

    // ---- expressions ----

    fn eval(&mut self, st: &mut St, e: &'a Expr) -> Res<Got> {
        if let Some(t) = self.s.node(&e.ty) {
            return self.node(st, e, t).map(Got::Val);
        }
        match &e.k {
            EK::Var(..) | EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Func(_) | EK::Known => {}
            EK::Field(..) => {
                self.place(st, e)?;
            }
            EK::Index(..) => {
                self.place(st, e)?;
            }
            EK::Bin(Op::And | Op::Or, l, r) => {
                self.eval(st, l)?;
                let mut other = st.clone();
                self.eval(&mut other, r)?;
                if calls(r) {
                    self.commit(st, e.sp)?;
                    self.commit(&mut other, e.sp)?;
                    *st = self.join(st.clone(), other);
                } else {
                    // it only read: what it learned holds, and nothing else changed
                    *st = other;
                }
            }
            EK::Struct(_, v) => {
                for i in v {
                    let g = self.eval(st, &i.val)?;
                    self.give(st, g, None, i.val.sp)?;
                }
            }
            EK::Array(v) | EK::Variant(_, _, v) => {
                for x in v {
                    let g = self.eval(st, x)?;
                    self.give(st, g, None, x.sp)?;
                }
            }
            EK::Map(v) => {
                for (k, x) in v {
                    self.eval(st, k)?;
                    let g = self.eval(st, x)?;
                    self.give(st, g, None, x.sp)?;
                }
            }
            EK::Call(_, _, a, Callee::User(g)) => {
                self.call(st, e, a, *g)?;
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                self.builtin(st, e, a, *b)?;
            }
            EK::Neg(_) | EK::Not(_) | EK::Inv(_) | EK::Widen(_) | EK::Bin(..) | EK::Fmt(_) => {
                let mut v = vec![];
                parts(e, &mut |x| v.push(x));
                for x in v {
                    self.eval(st, x)?;
                }
            }
            EK::Match(m) => {
                self.choice(st, m, e.sp)?;
            }
            // unknown code, or code for a thread
            _ => self.hidden(e)?,
        }
        Ok(Got::Other)
    }
    /// No value of a type looked at may come into this expression
    fn hidden(&mut self, e: &Expr) -> Res<()> {
        if let Some(t) = self.s.reach(&e.ty).into_iter().next() {
            return self.bad(t, &format!("a value goes to code that is not known here: {}", format!("{:?}", e.k).chars().take(30).collect::<String>()), e.sp);
        }
        let mut v = vec![];
        parts(e, &mut |x| v.push(x));
        if let EK::Fun(names, _) = &e.k {
            for n in names {
                let r = self.f.locals.get(n.2).map(|t| self.s.reach(t)).unwrap_or_default();
                if let Some(t) = r.into_iter().next() {
                    return self.bad(t, "a value goes to a function value", e.sp);
                }
            }
        }
        // a call inside of it may do what its function does
        if let EK::Call(_, _, _, Callee::User(g)) = &e.k {
            self.nothing(*g, e)?;
        }
        for x in v {
            self.hidden(x)?;
        }
        Ok(())
    }
    fn hidden_block(&mut self, b: &'a [Stmt]) -> Res<()> {
        for s in b {
            for (e, _) in exprs(s) {
                self.hidden(e)?;
            }
            for b in blocks(s) {
                self.hidden_block(b)?;
            }
        }
        Ok(())
    }
    fn nothing(&mut self, _g: usize, _e: &Expr) -> Res<()> {
        // without arguments, captures and globals of these types it cannot reach a value of the state
        Ok(())
    }
    /// An expression of type T or T?
    fn node(&mut self, st: &mut St, e: &'a Expr, t: usize) -> Res<Option<Obj>> {
        match &e.k {
            EK::Var(_, v) => match st.vars.get(v) {
                Some(o) => Ok(*o),
                None => Ok(Some(self.make(st, t, Hold { at: vec![], some: 1 }))), // the parameter of an inline function
            },
            EK::Variant(_, 0, v) if v.len() == 1 => match self.eval(st, &v[0])? {
                Got::Val(o) => Ok(o),
                Got::Other => self.bad(t, "an unknown value", e.sp),
            },
            EK::Variant(..) => Ok(None),
            EK::Struct(_, v) => {
                let mut got = vec![];
                for i in v {
                    got.push((i, self.eval(st, &i.val)?));
                }
                let all: Vec<Obj> = st.vals.keys().copied().collect();
                let o = self.make(st, t, Hold::default());
                st.vals.get_mut(&o).unwrap().new = true;
                for y in all {
                    st.out.insert((o, y));
                    st.out.insert((y, o));
                }
                for (i, g) in got {
                    let p = Place { base: Base::Obj(o), path: vec![Step::Field(t, i.idx)] };
                    self.give(st, g, (g != Got::Other).then_some(p), i.val.sp)?;
                }
                Ok(Some(o))
            }
            EK::Field(..) | EK::Index(..) => {
                let p = self.place(st, e)?;
                self.load(st, t, p)
            }
            EK::Call(_, _, a, Callee::User(g)) => self.call(st, e, a, *g),
            EK::Call(_, _, a, Callee::Builtin(b)) => self.builtin(st, e, a, *b),
            EK::Match(m) => self.choice(st, m, e.sp),
            _ => self.bad(t, "a value comes from code that is not known here", e.sp),
        }
    }
    fn builtin(&mut self, st: &mut St, e: &'a Expr, a: &'a [Expr], b: B) -> Res<Option<Obj>> {
        let near: Vec<usize> = a.iter().chain([e]).flat_map(|x| self.s.reach(&x.ty)).collect();
        if near.is_empty() {
            for x in a {
                if matches!(x.k, EK::Fun(..)) { self.hidden(x)? } else { self.eval(st, x)?; }
            }
            return Ok(None);
        }
        let of = self.s.node(&e.ty);
        match b {
            B::Len | B::Has | B::Keys | B::Reverse => {
                for x in a {
                    self.eval(st, x)?;
                }
                if b == B::Reverse {
                    self.shift(st);
                }
                Ok(None)
            }
            // `delete x` of a struct that is not looked at frees only its place, not what its fields lead to: that stays,
            // with an owner nobody knows. The place may become another struct of that type, so names of places are over
            B::Delete if a.len() == 1 && self.s.node(&a[0].ty).is_none() => {
                self.eval(st, &a[0])?;
                self.sum.writes = true;
                self.shift(st);
                Self::forget(st, None, &|_| true);
                Ok(None)
            }
            // n times the same value: only `none` or an empty array or map has no owner to lose
            B::Array => {
                let g = self.eval(st, &a[0]).and(self.eval(st, &a[1]))?;
                let empty = matches!(&a[1].k, EK::Array(v) if v.is_empty()) || matches!(&a[1].k, EK::Map(v) if v.is_empty());
                if g == Got::Val(None) || empty { Ok(None) } else { self.bad(near[0], "one value in many places", e.sp) }
            }
            B::Push => {
                self.eval(st, &a[0])?;
                let g = self.eval(st, &a[1])?;
                self.give(st, g, None, a[1].sp)?;
                if g == Got::Other && !self.s.reach(&a[1].ty).is_empty() {
                    self.sum.shifts = true;
                }
                Ok(None)
            }
            B::Insert => {
                for x in &a[..2] {
                    self.eval(st, x)?;
                }
                let g = self.eval(st, &a[2])?;
                self.give(st, g, None, a[2].sp)?;
                self.shift(st);
                Ok(None)
            }
            B::Get if of.is_some() => {
                for x in &a[..2] {
                    self.eval(st, x)?;
                }
                for x in &a[2..] {
                    let g = self.eval(st, x)?;
                    if let Got::Val(Some(o)) = g {
                        self.used(st, o)?;
                        // it may be the result: nobody drops it
                        st.vals.get_mut(&o).unwrap().hold.some += 1;
                    }
                }
                self.commit(st, e.sp)?;
                Ok(Some(self.make(st, of.unwrap(), Hold { at: vec![], some: 1 })))
            }
            B::Pop | B::Remove => {
                for x in a {
                    self.eval(st, x)?;
                }
                if let Some(t) = of {
                    // an item without a name leaves its array
                    self.shift(st);
                    let o = self.vacate(st, t, None)?;
                    return Ok(o);
                }
                // remove(m, k): the value stays with an unknown owner, unless its place has a name
                let mut known = None;
                if let (B::Remove, Ty::Map(_, v)) = (b, &a[0].ty) {
                    if self.s.node(v).is_some() {
                        let mut p = self.inner(st, &a[0])?;
                        let step = match &a[1].k {
                            EK::Int(n) => Some(Step::Int(*n)),
                            EK::Var(_, v) if self.fixed.contains(v) => Some(Step::Var(*v)),
                            _ => None,
                        };
                        if let (Some(p), Some(step)) = (&mut p, step) {
                            p.path.push(step);
                            if matches!(st.facts.get(p), Some(Some(_))) {
                                known = Some(p.clone());
                            }
                        }
                    }
                }
                if let Some(p) = known {
                    let t = self.s.node(if let Ty::Map(_, v) = &a[0].ty { v } else { unreachable!() }).unwrap();
                    self.vacate(st, t, Some(&p))?;
                }
                self.shift(st);
                Ok(None)
            }
            // inline functions that only look at the items
            B::Any | B::All | B::Count | B::Filter | B::Map | B::SortBy | B::Find | B::Sum if of.is_none() && self.s.reach(&e.ty).is_empty() => {
                for x in a {
                    match &x.k {
                        EK::Fun(names, body) => {
                            let was = self.sum.clone();
                            self.sum = Sum { mayfree: was.mayfree.clone(), ..Sum::default() };
                            let mut inside = st.clone();
                            for n in names {
                                if let Some(t) = self.f.locals.get(n.2).and_then(|t| self.s.node(t)) {
                                    let o = self.make(&mut inside, t, Hold { at: vec![], some: 1 });
                                    inside.vars.insert(n.2, Some(o));
                                }
                            }
                            self.eval(&mut inside, body)?;
                            let quiet = !self.sum.writes && !self.sum.shifts && self.sum.drops.is_empty();
                            self.sum = was;
                            if !quiet {
                                return self.bad(near[0], "an inline function changes values", x.sp);
                            }
                        }
                        EK::Func(_) => return self.bad(near[0], "a function given by name", x.sp),
                        _ => {
                            self.eval(st, x)?;
                        }
                    }
                }
                if b == B::SortBy {
                    self.shift(st);
                }
                Ok(None)
            }
            _ => self.bad(near[0], &format!("the built-in {b:?}"), e.sp),
        }
    }
    /// Items of arrays and maps are at other places now
    fn shift(&mut self, st: &mut St) {
        self.sum.shifts = true;
        Self::forget(st, None, &|q| q.indexed());
    }
    fn call(&mut self, st: &mut St, e: &'a Expr, a: &'a [Expr], g: usize) -> Res<Option<Obj>> {
        let p = self.s.p;
        let mut args = vec![];
        for x in a {
            args.push(self.eval(st, x)?);
        }
        let mut near = BTreeSet::new();
        a.iter().chain([e]).for_each(|x| near.extend(self.s.reach(&x.ty)));
        if near.is_empty() {
            return Ok(None);
        }
        if p.funcs[g].ext.is_some() {
            return self.bad(*near.first().unwrap(), "a value goes to a C function", e.sp);
        }
        for got in &args {
            if let Got::Val(Some(o)) = got {
                self.used(st, *o)?;
                if st.vals[o].stale != 0 {
                    return self.bad(st.vals[o].ty, "a value goes to a function while one of its fields leads to a value of another owner", e.sp);
                }
            }
        }
        for (i, got) in args.iter().enumerate() {
            if let Got::Val(Some(o)) = got {
                if !self.is_lone(st, *o) {
                    self.s.laden[g].insert(i);
                }
            }
        }
        // values that nobody holds and the function does not get are out of its reach
        let passed: Vec<Obj> = args.iter().filter_map(|g| if let Got::Val(Some(o)) = g { Some(*o) } else { None }).collect();
        for (i, got) in args.iter().enumerate() {
            if self.s.takes[g].contains(&i) {
                if passed.iter().filter(|o| *got == Got::Val(Some(**o))).count() > 1 {
                    return self.bad(*near.first().unwrap(), "a value goes to a function twice", e.sp);
                }
                self.give(st, *got, None, a[i].sp)?;
            }
        }
        self.commit(st, e.sp)?;
        let sum = self.s.sums[g].clone();
        // what hangs below a value nobody holds is out of reach too, but its place is known only by a chain of names
        let mine: BTreeSet<Obj> = {
            let mut m: BTreeSet<Obj> = st.vals.iter().filter(|(o, v)| v.hold.free() && !passed.contains(o)).map(|(o, _)| *o).collect();
            loop {
                let more: Vec<Obj> = st.vals.iter().filter(|(o, v)| !m.contains(o) && !passed.contains(o) && v.hold.some == 0 && v.hold.at.len() == 1 && v.hold.at[0].direct().is_some_and(|(x, _)| m.contains(&x))).map(|(o, _)| *o).collect();
                if more.is_empty() {
                    break m;
                }
                m.extend(more);
            }
        };
        if !sum.drops.is_empty() {
            // only below its arguments, when these are all values of the types looked at
            let closed = a.iter().zip(&args).all(|(x, g)| *g != Got::Other || self.s.reach(&x.ty).is_empty());
            let takes = self.s.takes[g].clone();
            let one = |o: Obj| args.iter().enumerate().any(|(i, x)| *x == Got::Val(Some(o)) && (sum.mayfree[i] || takes.contains(&i)));
            let free = st.clone();
            let ok = |_: &St, b: Obj| {
                if mine.contains(&b) {
                    return true;
                }
                let v = &free.vals[&b];
                if v.hold.free() {
                    return !one(b); // nobody but the arguments leads to it
                }
                closed && !one(b) && passed.iter().all(|x| *x == b || free.out.contains(&(b, *x)))
            };
            self.kill(st, &sum.drops, &ok);
        }
        if sum.writes || sum.shifts {
            Self::forget(st, None, &|q| (sum.writes || q.indexed()) && !matches!(q.base, Base::Obj(o) if mine.contains(&o)));
        }
        if sum.writes {
            self.sum.writes = true;
            st.out.retain(|(b, o)| mine.contains(b) || mine.contains(o));
            for (o, v) in st.vals.iter_mut() {
                if !mine.contains(o) {
                    v.new = false;
                }
            }
        }
        self.sum.shifts |= sum.shifts;
        let Some(t) = self.s.node(&e.ty) else { return Ok(None) };
        match sum.gives {
            None if matches!(e.ty, Ty::Enum(..)) => Ok(None), // always none, or it never returns
            gives => {
                let free = gives.unwrap_or(true);
                let all: Vec<Obj> = st.vals.keys().copied().collect();
                let o = self.make(st, t, if free { Hold::default() } else { Hold { at: vec![], some: 1 } });
                if free {
                    for y in all {
                        // nothing leads to a new value, and a value of this function alone is no part of an old one
                        if sum.fresh || mine.contains(&y) {
                            st.out.insert((o, y));
                            st.out.insert((y, o));
                        }
                    }
                    st.vals.get_mut(&o).unwrap().new = sum.fresh;
                }
                if sum.bare {
                    self.lone(st, o);
                }
                Ok(Some(o))
            }
        }
    }

    // ---- statements ----

    /// What the arms of a match do; gives the value of a match in an expression
    fn choice(&mut self, st: &mut St, m: &'a Match, sp: Span) -> Res<Option<Obj>> {
        let ends = self.arms(st, m)?;
        let mut out: Option<St> = None;
        let mut any = false;
        for (mut s, v, _) in ends {
            if let Some(Got::Val(Some(o))) = v {
                self.used(&s, o)?;
                any = true;
                // the value of one arm may be new and that of another not: nobody drops it
                if s.vals[&o].hold.free() {
                    s.vals.get_mut(&o).unwrap().hold.some = 1;
                }
            }
            self.commit(&mut s, sp)?;
            out = Some(match out {
                None => s,
                Some(o) => self.join(o, s),
            });
        }
        match out {
            Some(s) => *st = s,
            None => st.vars.clear(),
        }
        let first = m.arms.iter().find_map(|a| a.value.as_ref());
        let t = first.and_then(|e| self.s.node(&e.ty));
        Ok(match t {
            Some(t) if any => Some(self.make(st, t, Hold { at: vec![], some: 1 })),
            _ => None,
        })
    }
    /// The state at the end of each arm that has one, with the value of the arm and the place for drops there
    fn arms(&mut self, st: &mut St, m: &'a Match) -> Res<Vec<(St, Option<Got>, At)>> {
        let got = self.eval(st, &m.on)?;
        if let Got::Val(Some(o)) = got {
            self.used(st, o)?;
        }
        let mut out = vec![];
        for (i, a) in m.arms.iter().enumerate() {
            let mut s = st.clone();
            let n = self.scope.len();
            let some = matches!(&a.keys[..], [Key::Int(0)]);
            match got {
                Got::Val(o) if option(self.s.p, &m.on.ty).is_some() => {
                    // `rest` stands for the variant that no arm before names
                    let named: Vec<i64> = m.arms[..i].iter().flat_map(|a| &a.keys).filter_map(|k| if let Key::Int(n) = k { Some(*n) } else { None }).collect();
                    let some = some || a.rest && named.contains(&1) || !a.binds.is_empty();
                    let none = matches!(&a.keys[..], [Key::Int(1)]) || a.rest && named.contains(&0);
                    if some && o.is_none() {
                        continue; // never runs
                    }
                    if none {
                        if let Some(o) = o {
                            Self::nothing_there(&mut s, o);
                        }
                    }
                    for (_, v) in &a.binds {
                        s.vars.insert(*v, o);
                        self.scope.push(*v);
                    }
                }
                _ => {
                    for (_, v) in &a.binds {
                        if let Some(t) = self.f.locals.get(*v).and_then(|t| self.s.node(t)) {
                            let o = self.make(&mut s, t, Hold { at: vec![], some: 1 });
                            s.vars.insert(*v, Some(o));
                        }
                        self.scope.push(*v);
                    }
                }
            }
            if let Some(mut e) = self.block_with(&a.body, s, a.value.as_ref())? {
                let v = match &a.value {
                    Some(x) => Some(self.eval(&mut e, x)?),
                    None => None,
                };
                // the value keeps its object from being dropped
                if let Some(Got::Val(Some(o))) = v {
                    if e.vals[&o].hold.free() {
                        e.vals.get_mut(&o).unwrap().hold.some = 1;
                    }
                }
                // a drop at the end of the body would come before the value
                let site = At::End(if a.value.is_some() { 0 } else { at(&a.body) }, 0);
                self.leave(&mut e, n, site)?;
                out.push((e, v, site));
            }
            self.scope.truncate(n);
        }
        Ok(out)
    }
    /// On this path the value turned out to be `none`
    fn nothing_there(s: &mut St, o: Obj) {
        s.vars.values_mut().chain(s.facts.values_mut()).filter(|x| **x == Some(o)).for_each(|x| *x = None);
        if !s.params.values().any(|x| *x == o) {
            s.vals.remove(&o);
            s.out.retain(|(a, b)| *a != o && *b != o);
            let gone: Vec<Place> = s.facts.keys().filter(|p| p.base == Base::Obj(o)).cloned().collect();
            gone.iter().for_each(|p| Self::lose(s, p));
            for v in s.vals.values_mut() {
                let n = v.hold.at.len();
                v.hold.at.retain(|p| p.base != Base::Obj(o));
                v.hold.some += n - v.hold.at.len();
            }
        }
    }
    /// Leaves the variables from number n of `scope` on. A value that nobody holds and no other variable names is dropped
    /// at `site`, whose variable is filled in here.
    fn leave(&mut self, st: &mut St, n: usize, site: At) -> Res<()> {
        let mine: Vec<usize> = self.scope[n..].to_vec();
        self.leave_vars(st, &mine, site)
    }
    fn leave_vars(&mut self, st: &mut St, mine: &[usize], site: At) -> Res<()> {
        // several variables can name one value: it is dropped through one of them
        for v in mine.iter().rev() {
            let at = match site {
                At::End(b, _) => At::End(b, *v),
                At::After(s, _) => At::After(s, *v),
                At::Exit(s, _) => At::Exit(s, *v),
                x => x,
            };
            let o = match st.vars.remove(v) {
                Some(Some(o)) => o,
                Some(None) => continue, // `none`: a drop does nothing
                None => {
                    self.kept.insert(at);
                    continue;
                }
            };
            let named = st.vars.values().any(|x| *x == Some(o));
            if named || !st.vals[&o].hold.free() || !st.vals[&o].killed.is_empty() {
                self.kept.insert(at);
                continue;
            }
            self.drop(st, o, at);
        }
        Ok(())
    }
    fn block(&mut self, b: &'a [Stmt], st: St) -> Res<Option<St>> {
        self.block_with(b, st, None)
    }
    /// `tail`: the value of the arm that has this block
    fn block_with(&mut self, b: &'a [Stmt], mut st: St, tail: Option<&'a Expr>) -> Res<Option<St>> {
        let n = self.scope.len();
        let last = self.last_reads(b, tail);
        for (i, s) in b.iter().enumerate() {
            match self.stmt(s, st)? {
                Some(x) => st = x,
                None => {
                    self.scope.truncate(n);
                    return Ok(None);
                }
            }
            // the others leave at the end of the block
            if i + 1 < b.len() && !last[i].is_empty() {
                self.leave_vars(&mut st, &last[i], At::After(s as *const Stmt as usize, 0))?;
            }
            self.sweep(&mut st);
        }
        if self.scope.len() > n {
            self.leave(&mut st, n, At::End(at(b), 0))?;
            self.scope.truncate(n);
        }
        Ok(Some(st))
    }
    /// Per statement of a block the variables of the block that nothing after it reads or assigns
    fn last_reads(&mut self, b: &'a [Stmt], tail: Option<&'a Expr>) -> Rc<Vec<Vec<usize>>> {
        if let Some(l) = self.last.get(&at(b)) {
            return l.clone();
        }
        let mut later = HashSet::new();
        tail.iter().for_each(|e| mentions(e, &mut later));
        let mine: HashSet<usize> = b.iter().filter_map(|s| if let SK::Let(.., id) = &s.k { Some(*id) } else { None }).filter(|v| self.f.locals.get(*v).is_some_and(|t| self.s.node(t).is_some())).collect();
        let mut out = vec![vec![]; b.len()];
        for (i, s) in b.iter().enumerate().rev() {
            let mut here = HashSet::new();
            mentioned(s, &mut here);
            if let SK::Let(.., id) = &s.k {
                here.insert(*id);
            }
            let mut v: Vec<usize> = here.iter().filter(|v| mine.contains(v) && !later.contains(*v)).copied().collect();
            v.sort();
            out[i] = v;
            later.extend(here);
        }
        let out = Rc::new(out);
        self.last.insert(at(b), out.clone());
        out
    }
    /// Values that nobody holds at the end of one branch, but have a holder in another one, are dropped there
    fn agree(&mut self, a: &mut St, others: &[&St], site: At) {
        let mut done = BTreeSet::new();
        for b in others {
            self.agree_one(a, b, site, &mut done);
        }
        // the variables that no drop stands for on this visit
        for (v, o) in &a.vars {
            let at = match site {
                At::End(s, _) => At::End(s, *v),
                At::Exit(s, _) => At::Exit(s, *v),
                x => x,
            };
            if o.is_some() && !done.contains(&at) {
                self.kept.insert(at);
            }
        }
    }
    fn agree_one(&mut self, a: &mut St, b: &St, site: At, done: &mut BTreeSet<At>) {
        let vars: Vec<(usize, Obj)> = a.vars.iter().filter_map(|(v, o)| o.map(|o| (*v, o))).collect();
        for (v, o) in vars {
            let x = &a.vals[&o];
            if !x.hold.free() || !x.killed.is_empty() {
                continue;
            }
            let Some(Some(p)) = b.vars.get(&v) else { continue };
            let y = &b.vals[p];
            if y.hold.free() && y.stale == x.stale && y.killed.is_empty() {
                continue;
            }
            let at = match site {
                At::End(s, _) => At::End(s, v),
                At::Exit(s, _) => At::Exit(s, v),
                x => x,
            };
            self.drop(a, o, at);
            done.insert(at);
        }
    }
    fn stmt(&mut self, s: &'a Stmt, mut st: St) -> Res<Option<St>> {
        match &s.k {
            SK::Let(.., e, id) => {
                let g = self.eval(&mut st, e)?;
                self.scope.push(*id);
                self.depth.insert(*id, self.loops.len());
                if let Got::Val(o) = g {
                    if let Some(o) = o {
                        self.used(&st, o)?;
                    }
                    st.vars.insert(*id, o);
                }
            }
            SK::Assign(l, op, r) => return self.assign(s, l, op.is_some(), r, st),
            SK::Expr(e) => {
                let g = self.eval(&mut st, e)?;
                if let Got::Val(Some(o)) = g {
                    if st.vals[&o].hold.free() && !st.vars.values().any(|x| *x == Some(o)) {
                        self.drop(&mut st, o, At::Value(s as *const Stmt as usize));
                    } else {
                        self.kept.insert(At::Value(s as *const Stmt as usize));
                    }
                }
            }
            SK::Assert(e) => {
                self.eval(&mut st, e)?;
            }
            SK::If(c, a, b) => {
                self.eval(&mut st, c)?;
                self.commit(&mut st, s.sp)?;
                let x = self.block(a, st.clone())?;
                let y = self.block(b, st)?;
                return self.meet(vec![(x, At::End(at(a), 0)), (y, At::End(at(b), 0))], s.sp);
            }
            SK::Match(m) => {
                let ends = self.arms(&mut st, m)?;
                return self.meet(ends.into_iter().map(|(s, _, a)| (Some(s), a)).collect(), s.sp);
            }
            SK::While(c, b) => return self.looped(s, st, Some(c), b, &[]),
            SK::For(_, _, x, y, b, id) => {
                self.eval(&mut st, x)?;
                self.eval(&mut st, y)?;
                return self.looped(s, st, None, b, &[*id]);
            }
            SK::Each(_, _, a, b, id) => {
                self.eval(&mut st, a)?;
                return self.looped(s, st, None, b, &[*id]);
            }
            SK::Return(e) => {
                if let Some(e) = e {
                    let g = self.eval(&mut st, e)?;
                    if let Got::Val(Some(o)) = g {
                        self.used(&st, o)?;
                        let v = &st.vals[&o];
                        if v.stale != 0 {
                            return self.bad(v.ty, "a function gives back a value while one of its fields leads to a value of another owner", s.sp);
                        }
                        let free = v.hold.free();
                        self.sum.gives = Some(self.sum.gives.unwrap_or(true) && free);
                        self.sum.fresh &= free && v.new;
                        self.sum.bare &= self.is_lone(&st, o);
                        // it goes to the caller
                        st.vals.get_mut(&o).unwrap().hold.some = 1;
                    }
                }
                self.commit(&mut st, s.sp)?;
                self.leaves = true;
                self.leave(&mut st, 0, At::Exit(s as *const Stmt as usize, 0))?;
                self.leaves = false;
                return Ok(None);
            }
            SK::Break | SK::Continue => {
                self.commit(&mut st, s.sp)?;
                let Some(l) = self.loops.last() else { return Ok(None) };
                let depth = l.depth;
                self.leave(&mut st, depth, At::Exit(s as *const Stmt as usize, 0))?;
                let l = self.loops.last_mut().unwrap();
                if matches!(s.k, SK::Break) { l.breaks.push(st) } else { l.nexts.push(st) }
                return Ok(None);
            }
            SK::Conc(_) => {
                for (e, _) in exprs(s) {
                    self.hidden(e)?;
                }
                for b in blocks(s) {
                    self.hidden_block(b)?;
                }
            }
        }
        Ok(Some(st))
    }
    fn assign(&mut self, s: &'a Stmt, l: &'a Expr, op: bool, r: &'a Expr, mut st: St) -> Res<Option<St>> {
        let old = At::Old(s as *const Stmt as usize);
        let Some(t) = self.s.node(&l.ty) else {
            let g = self.eval(&mut st, r)?;
            debug_assert!(g == Got::Other);
            if !matches!(l.k, EK::Var(..)) {
                self.place(&mut st, l)?;
            }
            if !self.s.reach(&l.ty).is_empty() {
                // another container is at this place: names that go through it mean other places now
                self.sum.shifts = true;
                self.sum.writes |= !matches!(l.k, EK::Var(..));
                Self::forget(&mut st, None, &|q| q.path.len() > 1);
            }
            return Ok(Some(st));
        };
        if op {
            return self.bad(t, "an operator", s.sp);
        }
        if let EK::Var(_, v) = &l.k {
            let g = self.eval(&mut st, r)?;
            let Got::Val(new) = g else { return self.bad(t, "an unknown value", s.sp) };
            if let Some(n) = new {
                self.used(&st, n)?;
            }
            if let Some(n) = new {
                // in a variable from outside of the loop it does not go with the round
                let n = st.vals.get_mut(&n).unwrap();
                n.level = n.level.min(self.depth.get(v).copied().unwrap_or(0) + 1);
            }
            let was = st.vars.insert(*v, new).flatten();
            if let Some(o) = was.filter(|o| Some(*o) != new) {
                let named = st.vars.values().any(|x| *x == Some(o));
                if st.vals[&o].hold.free() && !named && st.vals[&o].killed.is_empty() {
                    self.drop(&mut st, o, old);
                } else {
                    self.kept.insert(old);
                }
            } else if was.is_some() {
                self.kept.insert(old);
            }
            return Ok(Some(st));
        }
        // the value first, then the place, as the backends do it: both only read
        let g = self.eval(&mut st, r)?;
        let Got::Val(new) = g else { return self.bad(t, "an unknown value", s.sp) };
        let p = self.place(&mut st, l)?;
        if let Some(q) = &p {
            if new.is_some() && st.facts.get(q) == Some(&new) {
                self.kept.insert(old);
                return Ok(Some(st)); // the same value again
            }
        }
        if let Some(n) = new {
            self.used(&st, n)?;
        }
        self.sum.writes = true;
        let map = matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
        // can the old value be read for a drop? A map may have no such key yet.
        let known = p.as_ref().is_some_and(|q| st.facts.contains_key(q));
        let read = simple(l) && (known || !map);
        let none = p.as_ref().is_some_and(|q| st.facts.get(q) == Some(&None));
        let gone = self.vacate(&mut st, t, p.as_ref())?;
        if let Some(o) = gone.filter(|o| !read && !st.vars.values().any(|x| *x == Some(*o))) {
            st.vals.get_mut(&o).unwrap().hold.some = 1; // it stays
        }
        let g = Got::Val(new);
        self.give(&mut st, g, p.clone(), s.sp)?;
        if p.is_some() {
            Self::forget(&mut st, p.as_ref(), &|_| true);
        } else {
            // some place of this type
            let last = match &l.k {
                EK::Field(x, _, _, f) => if let Ty::Struct(i) = x.ty { Some(Step::Field(i, *f)) } else { None },
                _ => None,
            };
            Self::forget(&mut st, None, &|q| match (&last, q.path.last()) {
                (Some(a), Some(b @ Step::Field(..))) => a == b,
                (None, Some(Step::Field(..))) => false,
                (Some(_), _) => false,
                _ => true,
            });
        }
        match gone {
            Some(o) if st.vals.get(&o).is_some_and(|v| v.hold.free()) && !st.vars.values().any(|x| *x == Some(o)) => self.drop(&mut st, o, old),
            _ => {
                if !none {
                    self.kept.insert(old);
                }
            }
        }
        Ok(Some(st))
    }
    /// The states at the ends of branches, with the places for drops there
    fn meet(&mut self, v: Vec<(Option<St>, At)>, sp: Span) -> Res<Option<St>> {
        let mut v: Vec<(St, At)> = v.into_iter().filter_map(|(s, a)| s.map(|s| (s, a))).collect();
        for (s, _) in &mut v {
            self.commit(s, sp)?;
        }
        for i in 0..v.len() {
            let others: Vec<St> = v.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, (s, _))| s.clone()).collect();
            let (s, a) = &mut v[i];
            self.agree(s, &others.iter().collect::<Vec<_>>(), *a);
        }
        let mut out: Option<St> = None;
        for (s, _) in v {
            out = Some(match out {
                None => s,
                Some(o) => self.join(o, s),
            });
        }
        Ok(out)
    }
    fn looped(&mut self, s: &'a Stmt, st: St, cond: Option<&'a Expr>, body: &'a [Stmt], ids: &[usize]) -> Res<Option<St>> {
        let mut head = st;
        self.commit(&mut head, s.sp)?;
        self.sweep(&mut head);
        let depth = self.scope.len();
        for round in 0..30 {
            let level = self.loops.len() + 1; // inside, a value of this round has one more
            head.vals.values_mut().for_each(|v| v.level = v.level.min(level));
            let mut st = head.clone();
            if let Some(c) = cond {
                self.eval(&mut st, c)?;
                self.commit(&mut st, s.sp)?;
            }
            let out = st.clone();
            self.loops.push(Loop { depth, ..Loop::default() });
            for id in ids {
                self.scope.push(*id);
                if let Some(t) = self.f.locals.get(*id).and_then(|t| self.s.node(t)) {
                    let o = self.make(&mut st, t, Hold { at: vec![], some: 1 });
                    st.vars.insert(*id, Some(o));
                }
            }
            let end = self.block(body, st)?;
            let l = self.loops.pop().unwrap();
            let mut ends = vec![];
            if let Some(mut e) = end {
                ids.iter().for_each(|i| {
                    e.vars.remove(i);
                });
                self.commit(&mut e, s.sp)?;
                ends.push((e, At::End(at(body), 0)));
            }
            self.scope.truncate(depth);
            ends.extend(l.nexts.into_iter().map(|n| (n, At::End(0, 0))));
            let mut next = head.clone();
            for (mut e, a) in ends {
                self.sweep(&mut e);
                self.agree(&mut e, &[&head], a);
                next = self.join(next, e);
            }
            if round >= 3 {
                // a loop that builds a list would know one more node each round: only what variables lead to at once stays
                let near: BTreeSet<Obj> = next.vars.values().flatten().chain(next.params.values()).copied().collect();
                let far: Vec<Place> = next.facts.keys().filter(|p| round >= 8 || matches!(&p.base, Base::Obj(o) if !near.contains(o))).cloned().collect();
                far.iter().for_each(|p| Self::lose(&mut next, p));
            }
            self.sweep(&mut next);
            // names of values do not matter
            let (next, was) = (self.rename(next), self.rename(head));
            if next == was {
                let mut v = vec![];
                // `while true` ends only by `break`
                if !cond.is_some_and(|c| matches!(c.k, EK::Bool(true))) {
                    v.push(out);
                }
                v.extend(l.breaks);
                return self.meet(v.into_iter().map(|s| (Some(s), At::End(0, 0))).collect(), s.sp);
            }
            head = next;
        }
        let t = *self.s.types.first().unwrap();
        self.bad(t, "a loop without a fixed point", s.sp)
    }

    // ---- joins ----

    /// What holds on both ways
    fn join(&mut self, a: St, b: St) -> St {
        // pairs of values that the same variable or place has
        let mut pairs: BTreeMap<(Option<Obj>, Option<Obj>), Obj> = BTreeMap::new();
        let mut new = St::default();
        let mut next = self.next;
        fn name(pairs: &mut BTreeMap<(Option<Obj>, Option<Obj>), Obj>, next: &mut Obj, x: Option<Obj>, y: Option<Obj>) -> Option<Obj> {
            if x.is_none() && y.is_none() {
                return None;
            }
            Some(*pairs.entry((x, y)).or_insert_with(|| {
                *next += 1;
                *next
            }))
        }
        for (v, x) in &a.vars {
            if let Some(y) = b.vars.get(v) {
                let o = name(&mut pairs, &mut next, *x, *y);
                new.vars.insert(*v, o);
            }
        }
        for (v, x) in &a.params {
            let o = name(&mut pairs, &mut next, Some(*x), b.params.get(v).copied());
            new.params.insert(*v, o.unwrap());
        }
        let mut done: BTreeSet<Place> = BTreeSet::new();
        loop {
            let mut more = vec![];
            for (p, x) in &a.facts {
                match &p.base {
                    Base::Var(_) => {
                        if let Some(y) = b.facts.get(p) {
                            if done.insert(p.clone()) {
                                more.push((p.clone(), *x, *y));
                            }
                        }
                    }
                    Base::Obj(o) => {
                        let with: Vec<(Option<Obj>, Obj)> = pairs.iter().filter(|((l, _), _)| *l == Some(*o)).map(|((_, r), n)| (*r, *n)).collect();
                        for (r, n) in with {
                            let q = Place { base: Base::Obj(n), path: p.path.clone() };
                            if done.contains(&q) {
                                continue;
                            }
                            match r {
                                // on the other way there is no such value
                                None => {
                                    done.insert(q.clone());
                                    more.push((q, *x, None));
                                }
                                Some(r) => {
                                    if let Some(y) = b.facts.get(&Place { base: Base::Obj(r), path: p.path.clone() }) {
                                        done.insert(q.clone());
                                        more.push((q, *x, *y));
                                    }
                                }
                            }
                        }
                    }
                    Base::Anon(_) => {}
                }
            }
            for (p, y) in &b.facts {
                if let Base::Obj(o) = &p.base {
                    let with: Vec<Obj> = pairs.iter().filter(|((l, r), _)| l.is_none() && *r == Some(*o)).map(|(_, n)| *n).collect();
                    for n in with {
                        let q = Place { base: Base::Obj(n), path: p.path.clone() };
                        if done.insert(q.clone()) {
                            more.push((q, None, *y));
                        }
                    }
                }
            }
            if more.is_empty() {
                break;
            }
            for (p, x, y) in more {
                let o = name(&mut pairs, &mut next, x, y);
                new.facts.insert(p, o);
            }
        }
        self.next = next;
        let names: BTreeMap<Obj, (Option<Obj>, Option<Obj>)> = pairs.iter().map(|(k, n)| (*n, *k)).collect();
        // one value of one way can get several names: then nobody may drop it through either of them
        let twice = |o: Option<Obj>, left: bool| o.is_some() && names.values().filter(|(l, r)| o == if left { *l } else { *r }).count() > 1;
        for (n, (x, y)) in &names {
            let one = |st: &St, o: Option<Obj>, left: bool| {
                o.map(|o| {
                    let mut v = st.vals[&o].clone();
                    // the places by their new names, where the result knows them
                    let at: Vec<Place> = v.hold.at.iter().filter_map(|p| {
                        let known = |q: &Place| new.facts.get(q) == Some(&Some(*n));
                        match &p.base {
                            Base::Obj(b) => names.iter().filter(|(_, (l, r))| *(if left { l } else { r }) == Some(*b)).map(|(m, _)| Place { base: Base::Obj(*m), path: p.path.clone() }).find(known),
                            Base::Var(_) => Some(p.clone()).filter(known),
                            Base::Anon(_) => None,
                        }
                    }).collect();
                    v.hold.some += v.hold.at.len() - at.len();
                    v.hold.at = at;
                    if v.hold.free() && twice(Some(o), left) {
                        v.hold.some = 1;
                    }
                    v
                })
            };
            let v = match (one(&a, *x, true), one(&b, *y, false)) {
                (Some(l), Some(r)) => {
                    let hold = if l.hold == r.hold && l.stale == r.stale { l.hold.clone() } else { Hold { at: vec![], some: l.hold.n().max(r.hold.n()).max(1) } };
                    Val { ty: l.ty, hold, stale: l.stale | r.stale, killed: &l.killed | &r.killed, gone: &l.gone | &r.gone, new: l.new && r.new, level: l.level.min(r.level) }
                }
                (Some(v), None) | (None, Some(v)) => v,
                (None, None) => unreachable!(),
            };
            new.vals.insert(*n, v);
        }
        // a fact is a holder only on the ways where the place has the value: with two places it is no name
        let facts: Vec<Place> = new.facts.iter().filter(|(p, o)| o.is_some_and(|o| {
            let h = &new.vals[&o].hold;
            !h.at.contains(p) && !matches!(p.base, Base::Obj(x) if matches!(p.path[..], [Step::Field(_, f)] if new.vals[&x].stale >> f & 1 == 1))
        })).map(|(p, _)| p.clone()).collect();
        for p in facts {
            new.facts.remove(&p);
        }
        let sure = |st: &St, a: Option<Obj>, b: Option<Obj>| match (a, b) {
            (Some(a), Some(b)) => st.out.contains(&(a, b)),
            _ => true, // no such value on that way
        };
        for (n, (x, y)) in &names {
            for (m, (z, w)) in &names {
                if n != m && sure(&a, *x, *z) && sure(&b, *y, *w) {
                    new.out.insert((*n, *m));
                }
            }
        }
        new
    }
    /// The same state with its values numbered in the order in which variables and places name them
    fn rename(&mut self, st: St) -> St {
        let mut names: BTreeMap<Obj, Obj> = BTreeMap::new();
        let mut order = vec![];
        for o in st.params.values().copied().chain(st.vars.values().flatten().copied()) {
            if !order.contains(&o) {
                order.push(o);
            }
        }
        for (p, o) in &st.facts {
            if let (Base::Var(_), Some(o)) = (&p.base, o) {
                if !order.contains(o) {
                    order.push(*o);
                }
            }
        }
        let mut i = 0;
        while i < order.len() {
            let x = order[i];
            for (p, o) in &st.facts {
                if let (true, Some(o)) = (p.base == Base::Obj(x), o) {
                    if !order.contains(o) {
                        order.push(*o);
                    }
                }
            }
            i += 1;
        }
        for o in st.vals.keys() {
            if !order.contains(o) {
                order.push(*o);
            }
        }
        // above all numbers in use, so that two renamed states can be compared and new values are still new
        for (i, o) in order.iter().enumerate() {
            names.insert(*o, i as Obj + 1);
        }
        self.next = self.next.max(order.len() as Obj + 1);
        let place = |p: &Place| Place { base: if let Base::Obj(o) = p.base { Base::Obj(names[&o]) } else { p.base.clone() }, path: p.path.clone() };
        St {
            vars: st.vars.iter().map(|(v, o)| (*v, o.map(|o| names[&o]))).collect(),
            vals: st.vals.iter().map(|(o, v)| {
                let mut v = v.clone();
                v.hold.at = v.hold.at.iter().map(place).collect();
                v.hold.at.sort();
                (names[o], v)
            }).collect(),
            out: st.out.iter().map(|(a, b)| (names[a], names[b])).collect(),
            facts: st.facts.iter().map(|(p, o)| (place(p), o.map(|o| names[&o]))).collect(),
            params: st.params.iter().map(|(v, o)| (*v, names[o])).collect(),
        }
    }
}

/// The address of the first statement of a block; 0: an empty one, where no drop can stand
fn at(b: &[Stmt]) -> usize {
    b.first().map_or(0, |s| s as *const Stmt as usize)
}
/// Can the place be read once more without any other effect?
fn simple(e: &Expr) -> bool {
    match &e.k {
        EK::Var(..) | EK::Int(_) => true,
        EK::Field(x, ..) => simple(x),
        EK::Index(x, i) => simple(x) && simple(i),
        _ => false,
    }
}
/// The functions that code calls which is not looked at: functions as values, and calls in parallel code
fn unseen(b: &[Stmt], conc: bool, f: &mut dyn FnMut(usize)) {
    fn expr(e: &Expr, conc: bool, f: &mut dyn FnMut(usize)) {
        // what a function value does is not looked at; the body of a lambda stands in the expression
        let conc = conc || matches!(e.k, EK::Closure(..) | EK::Fun(..));
        match &e.k {
            EK::Closure(LAMBDA, _) => {}
            EK::Func(g) | EK::Closure(g, _) => f(*g),
            EK::Call(_, _, _, Callee::User(g)) if conc => f(*g),
            EK::Match(m) => m.arms.iter().for_each(|a| unseen(&a.body, conc, f)),
            _ => {}
        }
        parts(e, &mut |x| expr(x, conc, f));
    }
    for s in b {
        let conc = conc || matches!(s.k, SK::Conc(_));
        exprs(s).into_iter().for_each(|(e, _)| expr(e, conc, f));
        blocks(s).into_iter().for_each(|b| unseen(b, conc, f));
    }
}
/// All variables that an expression names, also in the blocks in it
fn mentions(e: &Expr, out: &mut HashSet<usize>) {
    out.extend(var(e));
    if let EK::Match(m) = &e.k {
        m.arms.iter().flat_map(|a| &a.body).for_each(|s| mentioned(s, out));
    }
    parts(e, &mut |x| mentions(x, out));
}
fn mentioned(s: &Stmt, out: &mut HashSet<usize>) {
    exprs(s).into_iter().for_each(|(e, _)| mentions(e, out));
    blocks(s).into_iter().flatten().for_each(|s| mentioned(s, out));
}
/// Is there anything in it that may store: a call or a block?
fn acts(e: &Expr) -> bool {
    let mut a = calls(e) || matches!(e.k, EK::Match(_));
    parts(e, &mut |x| a |= acts(x));
    a
}
fn calls(e: &Expr) -> bool {
    let mut c = matches!(e.k, EK::Call(_, _, _, Callee::User(_) | Callee::Builtin(B::Pop | B::Remove | B::Push | B::Insert)) | EK::CallFn(..));
    parts(e, &mut |x| c |= calls(x));
    c
}

/// Puts the drops into the program (`fledge build` and `run`, not the interpreter): calls of `B::Delete` with the name
/// `DROP` and the fields that are not dropped with it.
pub fn insert(p: &mut Prog) -> Vec<usize> {
    let log = std::env::var_os("FLEDGE_LINEAR").is_some_and(|v| v == "2");
    let plan = plan(p);
    if log {
        plan.why.iter().for_each(|w| eprintln!("linear: not {w}"));
        plan.types.iter().for_each(|t| eprintln!("linear: {}", p.structs[*t].name));
        for (f, d) in p.funcs.iter().zip(&plan.drops) {
            d.iter().for_each(|(a, m)| eprintln!("linear: drop in {}: {a:?} {m}", f.name));
        }
    }
    for (f, d) in p.funcs.iter_mut().zip(&plan.drops) {
        if !d.is_empty() {
            let mut n = 0;
            put(&mut f.body, &mut f.locals, d, &mut n);
            assert_eq!(n, d.len(), "src/linear.rs: a drop of `{}` has no place", f.name);
        }
    }
    // a type of which nothing is ever dropped stays as it was
    if plan.drops.iter().all(|d| d.is_empty()) { vec![] } else { plan.types.into_iter().collect() }
}
/// The name of the calls that `insert` makes
pub const DROP: &str = "drop";

fn ex(k: EK, sp: Span, ty: Ty) -> Expr {
    Expr { k, sp, ty, paren: false, height: 1, rg: Default::default() }
}
fn name(v: usize, locals: &[Ty], sp: Span) -> Expr {
    ex(EK::Var(format!("drop{v}"), v), sp, locals[v].clone())
}
fn drop_of(x: Expr, mask: u64) -> Stmt {
    let sp = x.sp;
    let m = ex(EK::Int(mask as i128), sp, Ty::Long);
    Stmt { k: SK::Expr(ex(EK::Call(DROP.into(), sp, vec![x, m], Callee::Builtin(B::Delete)), sp, Ty::Void)), sp }
}
/// `let new = e`
fn keep(e: Expr, locals: &mut Vec<Ty>) -> (Stmt, usize) {
    let (sp, v) = (e.sp, locals.len());
    locals.push(e.ty.clone());
    (Stmt { k: SK::Let(format!("drop{v}"), sp, sp, false, None, e, v), sp }, v)
}
fn put_expr(e: &mut Expr, locals: &mut Vec<Ty>, d: &Drops, n: &mut usize) {
    match &mut e.k {
        EK::Match(m) => put_match(m, locals, d, n),
        _ => crate::conc::kids(e).into_iter().for_each(|x| put_expr(x, locals, d, n)),
    }
}
fn put_match(m: &mut Match, locals: &mut Vec<Ty>, d: &Drops, n: &mut usize) {
    put_expr(&mut m.on, locals, d, n);
    for a in &mut m.arms {
        put(&mut a.body, locals, d, n);
        if let Some(v) = &mut a.value {
            put_expr(v, locals, d, n);
        }
    }
}
fn put(b: &mut Vec<Stmt>, locals: &mut Vec<Ty>, d: &Drops, n: &mut usize) {
    let first = at(b);
    let addrs: Vec<usize> = b.iter().map(|s| s as *const Stmt as usize).collect();
    for s in b.iter_mut() {
        // the blocks in a statement, also those in its expressions: a `?` has a `return`
        match &mut s.k {
            SK::If(c, x, y) => {
                put_expr(c, locals, d, n);
                put(x, locals, d, n);
                put(y, locals, d, n);
            }
            SK::While(e, x) | SK::Each(_, _, e, x, _) => {
                put_expr(e, locals, d, n);
                put(x, locals, d, n);
            }
            SK::For(_, _, e, f, x, _) => {
                put_expr(e, locals, d, n);
                put_expr(f, locals, d, n);
                put(x, locals, d, n);
            }
            SK::Match(m) => put_match(m, locals, d, n),
            SK::Let(.., e, _) | SK::Return(Some(e)) | SK::Expr(e) | SK::Assert(e) => put_expr(e, locals, d, n),
            SK::Assign(l, _, e) => {
                put_expr(l, locals, d, n);
                put_expr(e, locals, d, n);
            }
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(b.len());
    for (mut s, a) in std::mem::take(b).into_iter().zip(addrs) {
        let sp = s.sp;
        let exits: Vec<(usize, u64)> = d.range(At::Exit(a, 0)..=At::Exit(a, usize::MAX)).map(|(k, m)| (if let At::Exit(_, v) = k { *v } else { 0 }, *m)).collect();
        if !exits.is_empty() {
            *n += exits.len();
            // the value first: it may read what is dropped
            if let SK::Return(Some(e)) = &mut s.k {
                let (sp, ty) = (e.sp, e.ty.clone());
                let was = std::mem::replace(e, ex(EK::Known, sp, ty));
                let (l, v) = keep(was, locals);
                *e = name(v, locals, sp);
                out.push(l);
            }
            out.extend(exits.into_iter().map(|(v, m)| drop_of(name(v, locals, sp), m)));
            out.push(s);
            continue;
        }
        let old = d.get(&At::Old(a)).map(|m| {
            *n += 1;
            let SK::Assign(l, _, r) = &mut s.k else { unreachable!() };
            if !matches!(l.k, EK::Var(..)) && acts(r) {
                // the new value first: it may store into this place
                let (sp, ty) = (r.sp, r.ty.clone());
                let (new, v) = keep(std::mem::replace(r, ex(EK::Known, sp, ty)), locals);
                *r = name(v, locals, sp);
                out.push(new);
            }
            let (l, v) = keep(l.clone(), locals);
            out.push(l);
            (v, *m)
        });
        if let Some(m) = d.get(&At::Value(a)) {
            *n += 1;
            let SK::Expr(e) = s.k else { unreachable!() };
            let (l, v) = keep(e, locals);
            out.push(l);
            out.push(drop_of(name(v, locals, sp), *m));
        } else {
            out.push(s);
            out.extend(old.map(|(v, m)| drop_of(name(v, locals, sp), m)));
        }
        for (k, m) in d.range(At::After(a, 0)..=At::After(a, usize::MAX)) {
            let At::After(_, v) = k else { unreachable!() };
            *n += 1;
            out.push(drop_of(name(*v, locals, sp), *m));
        }
    }
    if first != 0 {
        let sp = out.last().unwrap().sp;
        for (k, m) in d.range(At::End(first, 0)..=At::End(first, usize::MAX)) {
            let At::End(_, v) = k else { unreachable!() };
            *n += 1;
            out.push(drop_of(name(*v, locals, sp), *m));
        }
    }
    *b = out;
}

/// What `tn_del_all` frees with a struct s: a table per struct that it can come to. The number of the struct, where its
/// `tn_hd` is, the number of its fields that are values of such types; then per field its place, its number in the struct,
/// 1 for a `T?`, and the index of its table.
pub fn shape(p: &Prog, s: usize) -> Vec<i32> {
    fn table(p: &Prog, s: usize, seen: &mut BTreeMap<usize, i32>, out: &mut Vec<i32>) -> i32 {
        if let Some(i) = seen.get(&s) {
            return *i;
        }
        let i = out.len();
        seen.insert(s, i as i32);
        let st = &p.structs[s];
        let kids: Vec<(usize, usize, bool)> = st.tys.iter().enumerate().filter_map(|(f, t)| {
            let (k, opt) = match t {
                Ty::Struct(k) => (*k, false),
                _ => (option(p, t)?, true),
            };
            p.structs[k].own.then_some((f, k, opt))
        }).collect();
        out.extend([s as i32, p.mark_at(s, true).unwrap() as i32, kids.len() as i32]);
        let at = out.len();
        for (f, _, opt) in &kids {
            out.extend([st.vat.off[*f], *f as i32, *opt as i32, 0]);
        }
        for (j, (_, k, _)) in kids.iter().enumerate() {
            let t = table(p, *k, seen, out);
            out[at + 4 * j + 3] = t;
        }
        i as i32
    }
    let mut out = vec![];
    table(p, s, &mut BTreeMap::new(), &mut out);
    out
}
