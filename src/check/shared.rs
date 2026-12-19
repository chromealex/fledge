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
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
/// Off for now: what the jobs of graphs change is used, and function values for other threads are checked. On, the
/// same analysis refuses changes of shared data in all parallel code; that comes with the standard modules made ready for it.
const ALL: bool = false;

type TyId = usize;
type Obj = (Org, TyId);
type Objs = BTreeSet<Obj>;

/// What a function does, in terms of its parameters.
#[derive(Clone, Default, PartialEq)]
struct Sum {
    /// what it changes: where, and through which function
    writes: BTreeMap<Obj, (Span, Option<String>)>,
    /// the globals it uses, and in which function it calls, if not in itself
    globals: BTreeMap<usize, Option<String>>,
    ret: Objs,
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
    /// data that a function value on another thread reads from now on, and that function, for the message
    gave: BTreeMap<Obj, String>,
}

/// A function, or an inline function that is a value; its parameters are first the values it captures.
struct Unit<'a> {
    func: usize,
    name: String,
    stmts: &'a [Stmt],
    expr: Option<&'a Expr>,
    params: Vec<usize>,
    caps: Vec<(usize, String)>,
    ret: Ty,
}

const ELSE: &str = "globals belong to the main thread, except a `let` whose data nothing changes: pass the value as an argument, or keep it in a `mutex` or `atomic`";

/// A `job(g, f)`: the function it is in, its place, and the captured locals whose data f changes (-1: any).
type Job = (usize, Span, BTreeSet<i64>);

struct Types<'a> {
    p: &'a Prog,
    all: Vec<Ty>,
    ids: HashMap<String, TyId>,
    parts: Vec<Option<Vec<TyId>>>,
    /// see `Walk::shared_globals`; known in the last round
    shared: BTreeSet<usize>,
}
impl Types<'_> {
    /// The number of a type whose data can have two names, else None.
    fn id(&mut self, t: &Ty) -> Option<TyId> {
        if !matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Enum(_, 0) | Ty::Struct(_)) || self.by_value(t) {
            return None;
        }
        let key = format!("{t:?}");
        if let Some(i) = self.ids.get(&key) {
            return Some(*i);
        }
        self.all.push(t.clone());
        self.parts.push(None);
        self.ids.insert(key, self.all.len() - 1);
        Some(self.all.len() - 1)
    }
    /// The types of the data that a value of type t holds directly.
    fn parts(&mut self, t: TyId) -> Vec<TyId> {
        if let Some(v) = &self.parts[t] {
            return v.clone();
        }
        let tys: Vec<Ty> = match &self.all[t] {
            Ty::Arr(x) | Ty::Map(_, x) => vec![(**x).clone()],
            Ty::Struct(s) => self.p.structs[*s].tys.clone(),
            Ty::Enum(e, _) => self.p.enums[*e].variants.iter().flat_map(|v| v.tys.iter().cloned()).collect(),
            _ => vec![],
        };
        let mut v: Vec<TyId> = tys.iter().filter_map(|t| self.id(t)).collect();
        v.sort();
        v.dedup();
        self.parts[t] = Some(v.clone());
        v
    }
    fn by_value(&self, t: &Ty) -> bool {
        matches!(t, Ty::Struct(s) if self.p.structs[*s].by_value || crate::values::is_vector(&self.p.structs[*s].name))
    }
    /// A struct that could be a `value struct`: its fields are numbers, bool, plain enums and value structs.
    fn could_be_value(&self, t: TyId) -> Option<&str> {
        let Ty::Struct(s) = &self.all[t] else { return None };
        let s = &self.p.structs[*s];
        s.tys.iter().all(|t| self.by_value(t) || !matches!(t, Ty::Str | Ty::Ptr | Ty::Arr(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Enum(_, 0) | Ty::Struct(_) | Ty::Handle(..))).then_some(s.name.as_str())
    }
}

/// One body of parallel code around the current place: the local ids made in it.
struct Body {
    at: usize,
    from: usize,
    to: usize,
}

/// A change of data, or data given to another thread: its place and the loops around it, the function that does it.
struct Event {
    x: Obj,
    sp: Span,
    loops: Vec<usize>,
    by: Option<String>,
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
    tys: &'b mut Types<'a>,
    units: &'b [Unit<'a>],
    lambdas: &'b HashMap<usize, usize>,
    sums: &'b [Sum],
    by_type: &'b HashMap<TyId, Vec<usize>>,
    unit: usize,
    env: BTreeMap<usize, Objs>,
    out: Sum,
    bodies: Vec<Body>,
    follow: Follow,
    /// the loops around the current place
    loops: Vec<usize>,
    changes: Vec<Event>,
    gives: Vec<Event>,
    /// per body of parallel code and per loop, what is made in it
    made: BTreeMap<usize, BTreeSet<Org>>,
    /// where data got another name through a container or a call, for the messages
    via: BTreeMap<Obj, (Span, String)>,
    /// what the jobs of graphs change, see `Job`; filled in with the errors
    jobs: &'b RefCell<Vec<Job>>,
    /// the errors; only in the last round, when all is known
    errs: Option<&'b mut Vec<Diag>>,
}

fn addr<T>(x: &T) -> usize {
    x as *const T as usize
}
fn quoted(n: &str) -> String {
    if n.ends_with(" lambda") { "this function".into() } else { format!("`{n}`") }
}

impl<'a> Walk<'a, '_> {
    fn note(&mut self, o: Org) {
        for b in self.bodies.iter().map(|b| b.at).chain(self.loops.iter().copied()) {
            self.made.entry(b).or_default().insert(o);
        }
    }
    fn obj(&mut self, o: Org, t: &Ty) -> Objs {
        self.note(o);
        self.tys.id(t).map(|t| (o, t)).into_iter().collect()
    }
    fn local(&self, id: usize) -> Ty {
        self.p.funcs[self.units[self.unit].func].locals[id].clone()
    }
    /// What the objects of `s` hold directly.
    fn inside(&mut self, s: &Objs) -> Objs {
        let mut r = Objs::new();
        for x in s {
            if !matches!(x.0, Org::Site(_)) {
                r.extend(self.tys.parts(x.1).into_iter().map(|t| (x.0, t)));
            }
            r.extend(self.out.held.get(x).into_iter().flatten());
        }
        r
    }
    fn part(&mut self, s: &Objs, t: &Ty) -> Objs {
        let Some(t) = self.tys.id(t) else { return Objs::new() };
        self.inside(s).into_iter().filter(|x| x.1 == t).collect()
    }
    fn reach(&mut self, s: &Objs) -> Objs {
        let mut all = s.clone();
        let mut new = s.clone();
        while !new.is_empty() {
            new = self.inside(&new).difference(&all).copied().collect();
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
            let can = self.tys.parts(x.1);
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
    fn error(&mut self, d: Diag) {
        if ALL {
            self.add(d);
        }
    }
    fn add(&mut self, d: Diag) {
        if let Some(e) = &mut self.errs {
            if !e.iter().any(|x| x.span == d.span && x.code == d.code) {
                e.push(d);
            }
        }
    }
    /// The name of a variable from outside the parallel code that can reach x.
    fn named(&mut self, x: Obj) -> Option<String> {
        let ids: Vec<usize> = self.env.keys().copied().collect();
        for id in ids {
            if self.bodies.iter().any(|b| id >= b.from && id < b.to) {
                continue;
            }
            let s = self.env[&id].clone();
            if self.reach(&s).contains(&x) {
                if let Some(n) = self.name_of(id) {
                    return Some(n);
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
    /// src/check/conc.rs has checked.
    fn write(&mut self, s: &Objs, sp: Span, by: Option<String>, slot: bool) {
        for x in s {
            if matches!(x.0, Org::Param(_) | Org::Global(_) | Org::Given(_) | Org::Unknown) {
                self.out.writes.entry(*x).or_insert((sp, by.clone()));
            }
            if self.errs.is_some() {
                self.changes.push(Event { x: *x, sp, loops: self.loops.clone(), by: by.clone() });
            }
            if slot || self.errs.is_none() || !self.from_outside(*x) {
                continue;
            }
            let what = self.named(*x).map_or("data from outside".into(), |n| format!("data of `{n}`"));
            let via = self.via.get(x).map_or(String::new(), |(at, how)| format!(" ({how} at line {})", at.line));
            let who = by.as_ref().map_or("this".to_string(), |b| quoted(b));
            let slots = match self.tys.could_be_value(x.1) {
                Some(n) => format!("write whole values into slots (out[i] = {n} {{ ... }}), make it a `value struct {n}`, whose items can be changed in place (items[i].x = ...)"),
                None => "write whole values into slots (out[i] = ...)".into(),
            };
            self.error(Diag::new("FDG0011", sp, format!("{who} changes {what}{via}, which is from outside of parallel code: parts may change the same data at the same time; change a copy (let c = copy(x)), {slots}, or keep it in a `mutex` or `atomic`")));
        }
    }
    /// Was x made outside of the parallel code around this place?
    fn from_outside(&self, x: Obj) -> bool {
        self.bodies.iter().any(|b| !self.made.get(&b.at).is_some_and(|m| m.contains(&x.0)))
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
        let Some(t) = self.tys.id(&t) else { return true };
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
            let Some(t) = self.tys.id(&locals[*id]) else { continue };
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
        }
        for x in s.writes.keys() {
            let to = self.map(*x, &mut m);
            self.write(&to, sp, Some(name.clone()), false);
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
                r.extend(self.tys.id(&ret).map(|t| (Org::Given(k), t)));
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
                        self.error(Diag::new("FDG0012", sp, format!("{m} and is called in parallel code; {ELSE}")));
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
            let t = self.tys.id(&self.p.funcs[units[u].func].locals[*id]);
            all.push(held.iter().filter(|x| Some(x.1) == t).copied().collect());
        }
        all
    }
    fn unknown_caps(&mut self, u: usize) -> Vec<Objs> {
        let units = self.units;
        units[u].caps.iter().map(|(id, _)| self.tys.id(&self.p.funcs[units[u].func].locals[*id]).map(|t| (Org::Unknown, t)).into_iter().collect()).collect()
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
            if self.errs.is_none() {
                continue;
            }
            self.no_ptr(*f, sp);
            for u in self.codes_of(*f) {
                let (sums, units) = (self.sums, self.units);
                if let Some(m) = self.used_global(u) {
                    self.error(Diag::new("FDG0012", sp, format!("{m} and is called in parallel code; {ELSE}")));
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
                    self.error(Diag::new("FDG0011", sp, m));
                }
            }
        }
    }
    /// The units that the function value f may run.
    fn codes_of(&self, f: Obj) -> Vec<usize> {
        match self.out.codes.get(&f) {
            Some(c) => c.iter().copied().collect(),
            None => self.by_type.get(&f.1).cloned().unwrap_or_default(),
        }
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
            all.retain(|x| !matches!(self.tys.all[x.1], Ty::Fn(..)));
            let who = self.codes_of(*f).first().map_or("this function".into(), |u| quoted(&self.units[*u].name));
            if stays {
                self.give(&all, sp, &who);
            }
            if self.errs.is_none() {
                continue;
            }
            for u in self.codes_of(*f) {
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
            todo.extend(self.tys.parts(t).into_iter().filter(|t| all.insert(*t)));
        }
        all
    }
    fn is_database(&self, t: TyId) -> bool {
        matches!(&self.tys.all[t], Ty::Struct(s) if self.p.is_database(&self.p.structs[*s]))
    }
    /// Is data of type t in the variable id part of a database, which stays one for all threads?
    fn in_database(&mut self, func: usize, id: usize, t: TyId) -> bool {
        let Some(v) = self.tys.id(&self.p.funcs[func].locals[id]) else { return false };
        let all = self.types_in(v);
        all.into_iter().any(|d| self.is_database(d) && self.types_in(d).contains(&t))
    }
    fn give(&mut self, s: &Objs, sp: Span, by: &str) {
        for x in s.iter().filter(|x| !matches!(x.0, Org::Lock(_))) {
            self.out.gave.entry(*x).or_insert_with(|| by.to_string());
            if self.errs.is_some() {
                self.gives.push(Event { x: *x, sp, loops: self.loops.clone(), by: Some(by.to_string()) });
            }
        }
    }
    /// Data that another thread reads may not change any more: a change below, or in a loop around both.
    fn changed_later(&mut self) {
        let (gives, changes) = (std::mem::take(&mut self.gives), std::mem::take(&mut self.changes));
        for g in &gives {
            let again = |c: &Event| g.loops.iter().any(|l| c.loops.contains(l) && !self.made.get(l).is_some_and(|m| m.contains(&g.x.0)));
            let Some(c) = changes.iter().find(|c| c.x == g.x && (c.sp.s > g.sp.s || again(c))) else { continue };
            let what = self.named(g.x).map_or("data".into(), |n| format!("data of `{n}`"));
            let who = c.by.as_ref().map_or("this".to_string(), |b| quoted(b));
            let m = format!("{who} changes {what}, but {} got a copy of it at line {} and runs on another thread: it does not see the change; change the data before that line, or keep it in a `mutex` or `atomic`", g.by.as_deref().unwrap_or("a function"), g.sp.line);
            self.add(Diag::new("FDG0012", c.sp, m));
        }
    }
    fn looped(&mut self, at: usize, b: &'a [Stmt]) {
        self.loops.push(at);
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
                Conc::For { a, b, each, body, id, end, .. } => {
                    self.expr(a);
                    let v = if *each { self.items(b) } else { self.expr(b) };
                    self.bind(*id, v);
                    self.bodies.push(Body { at: addr(s), from: *id, to: *end });
                    self.block(body);
                    self.bodies.pop();
                }
                Conc::Block { lines, .. } => {
                    for l in lines {
                        self.bodies.push(Body { at: addr(l), from: l.start, to: l.end });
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
            if let Some(t) = self.tys.id(&l.ty) {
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
        let (mut at, mut item) = (l, false);
        while let EK::Index(x, _) | EK::Field(x, ..) = &at.k {
            item = matches!(at.k, EK::Index(..));
            at = x;
            if !self.tys.by_value(&x.ty) {
                break;
            }
        }
        if self.tys.by_value(&at.ty) {
            return; // a variable of its own
        }
        let to = self.expr(at);
        self.store(&to, &v);
        self.named_at(&v, sp, "stored in other data");
        let outer = matches!(at.k, EK::Var(_, v) if self.bodies.iter().any(|b| v < b.from || v >= b.to));
        if !self.bodies.is_empty() && to.iter().any(|x| self.from_outside(*x)) {
            self.no_ptr_out(&v, sp);
        }
        self.write(&to, sp, None, item && outer);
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
            for t in self.tys.parts(x.1) {
                if self.out.held.entry(x).or_default().insert((o, t)) {
                    todo.push((o, t));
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
                    return self.tys.id(&e.ty).map(|t| (Org::Global(g), t)).into_iter().collect();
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
                    self.tys.id(&e.ty).map(|t| (Org::Unknown, t)).into_iter().collect()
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
                    self.write(&x, e.sp, name, false);
                    Objs::new()
                }
                _ => Objs::new(),
            };
        }
        let rest = self.exprs(&a[1..]);
        if matches!(b, B::Push | B::Pop | B::Sort | B::Reverse | B::Remove | B::Insert) {
            self.store(&x, &rest);
            self.named_at(&rest, e.sp, "put into other data");
            self.write(&x, e.sp, name, false);
        }
        match b {
            B::Array => self.new(e, &rest),
            B::Slice | B::Copy | B::Unique => {
                let items = self.inside(&x);
                self.new(e, &items)
            }
            _ => {
                // pop, get, remove: an item, also as `T?`; for the others new data of plain values
                let items: Objs = self.inside(&x).union(&rest).copied().collect();
                let t = self.tys.id(&e.ty);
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
            if self.errs.is_some() {
                let mut us: Vec<usize> = f.iter().flat_map(|f| self.codes_of(*f)).collect();
                if let EK::Func(i) = a[2].k {
                    us.push(i);
                }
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
                self.jobs.borrow_mut().push((self.units[self.unit].func, e.sp, ids));
            }
        }
        if o == op::RING_READ {
            let out = self.expr(&a[2]);
            self.write(&out, e.sp, Some("ring_read".into()), false);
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
fn needed(p: &Prog) -> bool {
    let mut found = p.funcs.iter().any(|f| f.ext.as_ref().is_some_and(|e| HANDS.contains(&e.sym.as_str())));
    // a function value may carry a ptr into parallel code
    let mut ptrs = false;
    for f in p.funcs.iter().filter(|f| f.ext.is_none() && f.locals.iter().any(|t| ptr_in(p, t, &mut vec![]).is_some())) {
        visit(&f.body, &mut |n| ptrs |= matches!(n, Node::E(Expr { k: EK::Closure(LAMBDA, _), .. })));
    }
    for f in p.funcs.iter().filter(|f| f.ext.is_none()) {
        visit(&f.body, &mut |n| match n {
            Node::S(Stmt { k: SK::Conc(c), .. }) if (ALL || ptrs) && !matches!(**c, Conc::Lock { .. }) => found = true,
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
        .map(|(i, f)| Unit { func: i, name: f.name.clone(), stmts: &f.body, expr: None, params: (0..f.nparams).collect(), caps: vec![], ret: f.ret_ty.clone() })
        .collect();
    let mut lambdas = HashMap::new();
    let mut values: Vec<(Ty, usize)> = vec![];
    for (i, f) in p.funcs.iter().enumerate().filter(|f| f.1.ext.is_none()) {
        visit(&f.body, &mut |n| {
            let Node::E(Expr { k: EK::Closure(g, v), ty, .. }) = n else { return };
            if *g != LAMBDA {
                values.push((ty.clone(), *g));
                return;
            }
            let (EK::Fun(ps, body), EK::Int(start)) = (&v[0].k, &v[1].k) else { return };
            let mut caps: Vec<(usize, String)> = vec![];
            visit_expr(body, &mut |n| {
                if let Node::E(Expr { k: EK::Var(name, id), .. }) = n {
                    if (*id as i128) < *start && !caps.iter().any(|c| c.0 == *id) {
                        caps.push((*id, name.clone()));
                    }
                }
            });
            let params = caps.iter().map(|c| c.0).chain(ps.iter().map(|x| x.2)).collect();
            let ret = if let Ty::Fn(_, r) = ty { (**r).clone() } else { Ty::Void };
            lambdas.insert(addr(&v[0]), units.len());
            values.push((ty.clone(), units.len()));
            units.push(Unit { func: i, name: format!("{} lambda", f.name), stmts: &[], expr: Some(body), params, caps, ret });
        });
    }
    let mut tys = Types { p, all: vec![], ids: HashMap::new(), parts: vec![], shared: BTreeSet::new() };
    let mut by_type: HashMap<TyId, Vec<usize>> = HashMap::new();
    for (t, u) in values {
        let Some(t) = tys.id(&t) else { continue };
        let v = by_type.entry(t).or_default();
        if !v.contains(&u) {
            v.push(u);
        }
    }
    let mut sums: Vec<Sum> = vec![Sum::default(); units.len()];
    let jobs = RefCell::new(vec![]);
    loop {
        let mut more = false;
        for u in (0..units.len()).rev() {
            let s = walk(p, &mut tys, &units, &lambdas, &sums, &by_type, &jobs, u, None);
            if s != sums[u] {
                sums[u] = s;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    if !p.globals.is_empty() && !units.is_empty() {
        let mut w = Walk { p, tys: &mut tys, units: &units, lambdas: &lambdas, sums: &sums, by_type: &by_type, unit: 0, env: BTreeMap::new(), out: Sum::default(), bodies: vec![], follow: Follow::default(), made: BTreeMap::new(), via: BTreeMap::new(), jobs: &jobs, loops: vec![], changes: vec![], gives: vec![], errs: None };
        let shared = w.shared_globals();
        tys.shared = shared;
    }
    let mut errs = vec![];
    for u in 0..units.len() {
        walk(p, &mut tys, &units, &lambdas, &sums, &by_type, &jobs, u, Some(&mut errs));
    }
    errs.sort_by_key(|d| d.span.s);
    (errs, jobs.into_inner())
}

/// One unit, until what its names can be does not change; then once more for the errors.
#[allow(clippy::too_many_arguments)]
fn walk<'a>(p: &'a Prog, tys: &mut Types<'a>, units: &[Unit<'a>], lambdas: &HashMap<usize, usize>, sums: &[Sum], by_type: &HashMap<TyId, Vec<usize>>, jobs: &RefCell<Vec<Job>>, unit: usize, errs: Option<&mut Vec<Diag>>) -> Sum {
    let u = &units[unit];
    if p.funcs[u.func].ext.is_some() {
        return Sum::default();
    }
    let mut w = Walk { p, tys, units, lambdas, sums, by_type, unit, env: BTreeMap::new(), out: sums[unit].clone(), bodies: vec![], follow: Follow::default(), made: BTreeMap::new(), via: BTreeMap::new(), jobs, loops: vec![], changes: vec![], gives: vec![], errs: None };
    for (k, id) in u.params.iter().enumerate() {
        let v = w.obj(Org::Param(k), &p.funcs[u.func].locals[*id]);
        w.bind(*id, v);
    }
    loop {
        let before = (w.env.clone(), w.out.clone(), w.made.clone());
        w.round(u);
        if before.0 == w.env && before.1 == w.out && before.2 == w.made {
            break;
        }
    }
    if errs.is_some() {
        w.errs = errs;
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
    let seen = w.reach(&seen);
    w.out.gave.retain(|x, _| !matches!(x.0, Org::Site(_)) || seen.contains(x));
    w.out
}
impl<'a> Walk<'a, '_> {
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
