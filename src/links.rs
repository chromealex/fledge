//! Which changeable values may be connected (spec/memory.md, "Made in this round"). src/fast.rs and src/own.rs ask
//! it whether a store, a push or a call can put something into data that is older than a loop round or a function.
//!
//! In each function the variables and the values that expressions make form classes (union-find, the order of the
//! statements does not matter): two of them are in one class when a value that can hold others flows between them.
//! The class of a place therefore covers everything that can be reached from it. Class OLD stands for all that a
//! function does not get through its parameters: module-level variables, captured values, data of threads, what a
//! function value gives back. A function has a summary (`Sum`): which parameters and the result are in one class,
//! also with OLD, and which of them it stores into. Summaries start empty and grow until nothing changes, so they
//! hold for recursion too.
//!
//! The code lists every operation of the language: a new one does not compile until its flows are written here.
use crate::ast::*;
use crate::fast::{Ids, declares, parts, var};
use crate::names::Quickly;
use std::collections::HashSet;

type HashMap<K, V> = std::collections::HashMap<K, V, Quickly>;

/// A loop, named by the address of its body (bodies without statements have no loop here). Only compared, never
/// followed, so a number: the facts are shared by the threads of the compiler.
pub type Loop = usize;
/// The name of a loop with this body
pub fn name(body: &[Stmt]) -> Loop {
    body.as_ptr() as usize
}

/// What callers need to know about a function
#[derive(Clone, PartialEq, Debug)]
pub struct Sum {
    /// for OLD, each parameter and the result: the first of them in the same class
    same: Vec<u32>,
    /// the parameters whose class the function stores memory into
    pub writes: Vec<bool>,
    /// it may keep memory in places that no parameter leads to
    pub wild: bool,
    /// of a function of parallel code, for each captured value (`Func::env`): the first in its class, counted on
    /// after `same` (OLD, the parameters, the result, then the captured values); and whether memory is stored into it
    caps: Vec<u32>,
    cap_writes: Vec<bool>,
    /// it stores into what a captured value holds (not only into the captured value)
    pub(crate) cap_deep: bool,
    /// the parameters in whose class it may give an array other memory for its items: a push, an insert, or C code
    grows: Vec<bool>,
}

impl Sum {
    /// Is what the function gives back made by the call: in a class of its own, with no older data or parameter in it?
    pub(crate) fn new_result(&self) -> bool {
        let r = self.same.len() - 1;
        !self.wild && self.same[r] == r as u32
    }
    /// No reference stored through this argument or shared with another argument,
    /// the result, global state or unknown data.
    pub(crate) fn reads_alone(&self, k: usize) -> bool {
        !self.wild && self.writes.get(k) == Some(&false)
            && self.same.iter().filter(|&&id| id == (k + 1) as u32).count() == 1
            && self.same.get(k + 1) == Some(&((k + 1) as u32))
    }
}

/// The classes of one function, after the summaries are known
struct Classes {
    /// of each local variable that can hold others
    of: Vec<Option<u32>>,
    /// of values that are places or arguments without being variables, by address
    at: HashMap<usize, u32>,
    /// of each class: may it be older than the function, and the innermost loop (in `tree`) around all that is made
    /// or declared in it
    old: Vec<bool>,
    around: Vec<u32>,
    tree: Vec<Nest>,
    /// arrays that can lie on the stack: the variable of their `let`, and how many items (`Links::fixed`)
    fixed: HashMap<usize, usize>,
}
/// A loop of a function; number 0 stands for the function itself
struct Nest {
    name: Loop,
    up: u32,
    depth: u32,
}

pub struct Links {
    pub sums: Vec<Sum>,
    /// the functions of the program that each function calls, all of them
    pub calls: Vec<Vec<usize>>,
    funcs: Vec<Classes>,
    /// the function of each loop
    loops: HashMap<Loop, usize>,
    /// false in tests that compare with the rules without this analysis
    on: bool,
    deep: Vec<bool>,
}

const OLD: u32 = 0;
const NONE: u32 = u32::MAX;

/// Which types can hold memory that is stored into them later: arrays, maps, function values, structs with a field
/// that is not a number, and enums with such values.
struct Holds {
    structs: Vec<bool>,
    enums: Vec<bool>,
    /// types of function values whose calls keep nothing and give back nothing that holds memory (`Facts::quiet`)
    quiet: HashSet<Ty>,
}
impl Holds {
    fn new(p: &Prog, quiet: &HashSet<Ty>) -> Holds {
        let mut h = Holds { structs: vec![false; p.structs.len()], enums: vec![false; p.enums.len()], quiet: quiet.clone() };
        // a field that refers to a struct, or to an enum with values, holds memory even when that type holds no
        // other memory itself: `next: Node?` of a linked list (the types refer to each other)
        let data = |t: &Ty| !p.is_value(t) && match t {
            Ty::Struct(_) => true,
            Ty::Enum(e, _) => p.enums[*e].variants.iter().any(|v| !v.tys.is_empty()),
            _ => false,
        };
        loop {
            let mut changed = false;
            for (i, s) in p.structs.iter().enumerate() {
                if !h.structs[i] && s.tys.iter().any(|t| *t == Ty::Str || h.ty(t) || data(t)) {
                    h.structs[i] = true;
                    changed = true;
                }
            }
            for (i, e) in p.enums.iter().enumerate() {
                if !h.enums[i] && e.variants.iter().any(|v| v.tys.iter().any(|t| h.ty(t))) {
                    h.enums[i] = true;
                    changed = true;
                }
            }
            if !changed {
                return h;
            }
        }
    }
    fn ty(&self, t: &Ty) -> bool {
        match t {
            Ty::Arr(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Handle(..) | Ty::Param(..) | Ty::Err => true,
            // an object of Objective-C belongs to the region that took it
            Ty::Obj => true,
            Ty::Struct(i) => self.structs[*i],
            Ty::Enum(i, _) => self.enums[*i],
            Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::Bool | Ty::Str | Ty::Ptr | Ty::Void => false,
            Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32 => false,
        }
    }
    /// Do two containers of type `t` with the same items share something that can hold others?
    fn items(&self, t: &Ty) -> bool {
        match t {
            Ty::Arr(x) | Ty::Map(_, x) => self.ty(x),
            t => self.ty(t),
        }
    }
}

struct Node {
    up: u32,
    /// the innermost loop around all that is made or declared in it; NONE: nothing yet
    around: u32,
}

struct Walk<'a> {
    h: &'a Holds,
    sums: &'a [Sum],
    nodes: Vec<Node>,
    /// nodes of the local variables
    vars: Vec<Option<u32>>,
    at: HashMap<usize, u32>,
    /// the loop that is looked at, and all so far
    around: u32,
    tree: Vec<Nest>,
    /// nodes that memory is stored into
    written: Vec<u32>,
    /// variables whose own memory was made by this run of the function
    own: &'a Ids,
    /// functions whose summaries were used
    used: Vec<usize>,
    wild: bool,
    ret: u32,
    /// a function of parallel code: its stores into captured values are counted by its caller (Facts)
    caps_mine: bool,
    /// of a function of parallel code: the node of each captured value, by offset (`Func::env`)
    caps: HashMap<i32, u32>,
    cap_written: Vec<u32>,
    /// nodes whose arrays may get other memory for their items
    grown: Vec<u32>,
    /// each `let a = array(8, 0)` or `let a = [1, 2]` with items that hold no memory: the variable, the loop around it, the number of items
    lets: Vec<(usize, u32, usize)>,
}

impl<'a> Walk<'a> {
    fn sum(&mut self, g: usize) -> &'a Sum {
        self.used.push(g);
        &self.sums[g]
    }
    fn node(&mut self, around: u32) -> u32 {
        let n = self.nodes.len() as u32;
        self.nodes.push(Node { up: n, around });
        n
    }
    /// Something made here
    fn made(&mut self) -> u32 {
        self.node(self.around)
    }
    fn root(&mut self, mut n: u32) -> u32 {
        while self.nodes[n as usize].up != n {
            let up = self.nodes[n as usize].up;
            self.nodes[n as usize].up = self.nodes[up as usize].up;
            n = up;
        }
        n
    }
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        // OLD is node 0, so it stays a root
        let (a, b) = (a.min(b), a.max(b));
        self.nodes[b as usize].up = a;
        let (mut x, mut y) = (self.nodes[a as usize].around, self.nodes[b as usize].around);
        if x == NONE || y == NONE {
            x = x.min(y);
        } else {
            while x != y {
                if self.tree[x as usize].depth < self.tree[y as usize].depth {
                    std::mem::swap(&mut x, &mut y);
                }
                x = self.tree[x as usize].up;
            }
        }
        self.nodes[a as usize].around = x;
    }
    fn joined(&mut self, v: impl IntoIterator<Item = Option<u32>>, to: u32) {
        for n in v.into_iter().flatten() {
            self.join(n, to);
        }
    }
    fn var(&self, id: usize) -> Option<u32> {
        self.vars[id]
    }
    fn declare(&mut self, id: usize, f: &Func) {
        if self.vars[id].is_none() && self.h.ty(&f.locals[id]) {
            self.vars[id] = Some(self.made());
        }
    }
    fn block(&mut self, f: &Func, b: &[Stmt]) {
        b.iter().for_each(|s| self.stmt(f, s));
    }
    /// Goes into the loop with this body (none when it is empty); gives the loop around it
    fn enter(&mut self, b: &[Stmt]) -> u32 {
        let up = self.around;
        if !b.is_empty() {
            self.around = self.tree.len() as u32;
            self.tree.push(Nest { name: name(b), up, depth: self.tree[up as usize].depth + 1 });
        }
        up
    }
    fn inside(&mut self, f: &Func, b: &[Stmt]) {
        let up = self.enter(b);
        self.block(f, b);
        self.around = up;
    }
    fn stmt(&mut self, f: &Func, s: &Stmt) {
        for v in declares(s) {
            self.declare(v, f);
        }
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(.., e, id) => {
                let v = self.expr(f, e);
                if let (Some(v), Some(x)) = (v, self.var(*id)) {
                    self.join(v, x);
                }
                let n = match &e.k {
                    EK::Call(_, _, a, Callee::Builtin(B::Array)) => if let EK::Int(n) = a[0].k { usize::try_from(n).unwrap_or(0) } else { 0 },
                    EK::Array(v) => v.len(),
                    _ => 0,
                };
                if n > 0 && matches!(&e.ty, Ty::Arr(t) if !self.h.ty(t) && **t != Ty::Str) {
                    self.lets.push((*id, self.around, n));
                }
            }
            SK::Assign(l, op, r) => {
                let v = self.expr(f, r);
                if op.is_some() && matches!(l.ty, Ty::Arr(_)) {
                    let n = self.expr(f, l).unwrap_or(OLD);
                    self.grown.push(n);
                }
                let map = matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
                if let EK::Var(_, id) = &l.k {
                    if let (Some(v), Some(x)) = (v, self.var(*id)) {
                        self.join(v, x);
                    }
                    return;
                }
                let (EK::Field(x, ..) | EK::Index(x, _)) = &l.k else {
                    // a captured value or something else that is no variable
                    let n = self.expr(f, l).unwrap_or(OLD);
                    self.joined([v], n);
                    self.store(l, Some(n));
                    return;
                };
                self.expr(f, l);
                let n = self.expr(f, x).unwrap_or(OLD);
                self.joined([v], n);
                if map || !crate::fast::scalar(&l.ty) {
                    self.store(x, Some(n));
                }
            }
            SK::Expr(e) | SK::Assert(e) => {
                self.expr(f, e);
            }
            SK::If(c, x, y) => {
                self.expr(f, c);
                self.block(f, x);
                self.block(f, y);
            }
            SK::While(c, b) => {
                // the condition runs in each round
                let up = self.enter(b);
                self.expr(f, c);
                self.block(f, b);
                self.around = up;
            }
            SK::For(_, _, a, b, body, _) => {
                self.expr(f, a);
                self.expr(f, b);
                self.inside(f, body);
            }
            SK::Each(_, _, a, body, id) => {
                let v = self.expr(f, a);
                if let (Some(v), Some(x)) = (v, self.var(*id)) {
                    self.join(v, x);
                }
                self.inside(f, body);
            }
            SK::Return(e) => {
                if let Some(v) = e.as_ref().and_then(|e| self.expr(f, e)) {
                    self.join(v, self.ret);
                }
            }
            SK::Break | SK::Continue => {}
            SK::Match(m) => {
                self.matching(f, m, false);
            }
        }
    }
    fn matching(&mut self, f: &Func, m: &Match, value: bool) -> Option<u32> {
        let on = self.expr(f, &m.on);
        let mut out = None;
        for a in &m.arms {
            for b in &a.binds {
                self.declare(b.1, f);
                if let Some(x) = self.var(b.1) {
                    self.join(x, on.unwrap_or(OLD));
                }
            }
            self.block(f, &a.body);
            if let Some(v) = a.value.as_ref().and_then(|e| self.expr(f, e)) {
                if value {
                    let o = *out.get_or_insert(v);
                    self.join(o, v);
                }
            }
        }
        out
    }
    /// Memory goes into what `place` gives, a value of node `n` (none: it holds nothing, so it is unknown here).
    fn store(&mut self, place: &Expr, n: Option<u32>) {
        let mine = var(place).is_some_and(|v| self.own.contains(&v)) || self.caps_mine && matches!(place.k, EK::Cap(..));
        self.note(place, n);
        // a store into a captured value of parallel code: in the summary (`Sum::cap_writes`), which its caller uses
        if self.caps_mine && matches!(place.k, EK::Cap(..)) {
            self.cap_written.push(n.unwrap_or(OLD));
        }
        if !mine {
            self.written.push(n.unwrap_or(OLD));
        }
    }
    /// Keeps the node of a place or an argument whose root is no variable
    fn note(&mut self, e: &Expr, n: Option<u32>) {
        let e = base(e);
        if !matches!(e.k, EK::Var(..)) {
            self.at.insert(e as *const Expr as usize, n.unwrap_or(OLD));
        }
    }
    /// The node of a value; None for a value that holds nothing.
    fn expr(&mut self, f: &Func, e: &Expr) -> Option<u32> {
        let holds = self.h.ty(&e.ty);
        let n = match &e.k {
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Known => None,
            EK::Var(_, id) => self.var(*id).or_else(|| holds.then_some(OLD)),
            EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) => self.expr(f, x),
            EK::Field(x, ..) => self.expr(f, x),
            EK::Index(x, i) => {
                self.expr(f, i);
                self.expr(f, x)
            }
            EK::Bin(_, l, r) => {
                let (l, r) = (self.expr(f, l), self.expr(f, r));
                holds.then(|| {
                    let n = self.made();
                    self.joined([l, r], n);
                    n
                })
            }
            EK::Array(_) | EK::Struct(..) | EK::Map(_) | EK::Variant(..) => {
                let mut v = vec![];
                parts(e, &mut |x| v.push(x));
                let v: Vec<_> = v.into_iter().map(|x| self.expr(f, x)).collect();
                let n = self.made();
                self.joined(v, n);
                Some(n)
            }
            EK::Match(m) => self.matching(f, m, true),
            // the function runs when the value is called: its body is a function of its own
            EK::Closure(_, a) => {
                let v: Vec<_> = a.iter().map(|x| self.expr(f, x)).collect();
                let n = self.made();
                self.joined(v, n);
                self.grown.push(n);
                Some(n)
            }
            EK::Func(_) => Some(self.made()),
            EK::Cap(x, off) => {
                self.expr(f, x);
                Some(self.caps.get(off).copied().unwrap_or(OLD))
            }
            // a function value of a quiet type stores nothing anywhere and gives back a number, or data that it made
            // (fast.rs, `Facts::with`)
            EK::CallFn(g, a) if self.h.quiet.contains(&g.ty) => {
                std::iter::once(&**g).chain(a).for_each(|x| {
                    self.expr(f, x);
                });
                holds.then(|| self.made())
            }
            // what any other function value does is not known
            EK::CallFn(g, a) => {
                let v: Vec<_> = std::iter::once(&**g).chain(a).map(|x| self.expr(f, x)).collect();
                self.joined(v, OLD);
                self.wild = true;
                Some(OLD)
            }
            EK::Call(_, _, a, Callee::User(g)) => {
                let s = self.sum(*g);
                self.wild |= s.wild;
                let v: Vec<Option<u32>> = a.iter().map(|x| self.expr(f, x)).collect();
                let ret = holds.then(|| self.made());
                // the classes of the summary
                let at = |i: usize| if i == 0 { Some(OLD) } else if i <= v.len() { v[i - 1] } else { ret };
                for (i, first) in s.same.iter().enumerate() {
                    // a member without a node holds nothing; the others of its class still belong together
                    if let (true, Some(x)) = (*first as usize != i, at(i)) {
                        let y = (*first as usize..i).find(|j| s.same[*j] == *first && at(*j).is_some()).and_then(at);
                        self.joined([y], x);
                    }
                }
                self.grown.extend(v.iter().enumerate().filter(|(i, _)| s.grows.get(*i).copied().unwrap_or(true)).filter_map(|(_, n)| *n));
                for (i, x) in a.iter().enumerate() {
                    if s.writes.get(i).copied().unwrap_or(true) && self.h.ty(&x.ty) {
                        self.note(x, v[i]);
                        self.written.push(v[i].unwrap_or(OLD));
                    }
                }
                ret
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => self.builtin(f, e, *b, a),
            // all of these are gone after checking; nothing is known of them
            EK::Fun(_, x) => {
                self.expr(f, x);
                Some(OLD)
            }
            EK::Call(_, _, a, Callee::Unresolved | Callee::Method) | EK::Fmt(a) => {
                let v: Vec<_> = a.iter().map(|x| self.expr(f, x)).collect();
                self.joined(v, OLD);
                Some(OLD)
            }
            EK::Generic(_, x) => {
                let v = self.expr(f, x);
                self.joined([v], OLD);
                Some(OLD)
            }
        };
        if holds { Some(n.unwrap_or(OLD)) } else { None }
    }
    fn builtin(&mut self, f: &Func, e: &Expr, b: B, a: &[Expr]) -> Option<u32> {
        if b == B::Conc && matches!(a[0].k, EK::Int(op::PAR_FOR | op::PAR_LINES)) {
            return self.par(f, e, a);
        }
        // an inline function: its parameters are items of the array, its result is the value of its body
        let first = a.first().and_then(|x| self.expr(f, x));
        let mut body = None;
        let mut v: Vec<Option<u32>> = first.into_iter().map(Some).collect();
        for x in a.iter().skip(1) {
            if let EK::Fun(ps, x) = &x.k {
                for (_, _, id) in ps {
                    self.declare(*id, f);
                    if let Some(p) = self.var(*id) {
                        self.join(p, first.unwrap_or(OLD));
                    }
                }
                body = self.expr(f, x);
            } else {
                let n = self.expr(f, x);
                v.extend(n.map(Some));
                // src/check.rs makes an inline function (`Fun`) of every function value here, except for `sort_by`
                let runs = matches!(b, B::Map | B::Filter | B::Any | B::All | B::Count | B::SortBy) && matches!(x.ty, Ty::Fn(..));
                if runs && !(b == B::SortBy && matches!(x.k, EK::Func(_))) {
                    self.wild = true;
                    self.joined([first], OLD);
                    body = Some(OLD);
                }
            }
        }
        // numbers and texts need no node
        let new = |w: &mut Self| w.h.ty(&e.ty).then(|| w.made());
        let items = a.first().is_some_and(|x| self.h.items(&x.ty));
        match b {
            // results that hold nothing of the arguments
            B::Print | B::Str | B::Len | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::F32 | B::Sqrt | B::Wrap | B::Checked | B::Floor | B::Chr => new(self),
            B::ReadInput | B::ReadFile | B::WriteFile | B::FileExists | B::IsInt | B::IsLong | B::IsFloat | B::Exit | B::Snap | B::Abs => new(self),
            B::Split | B::Join | B::Find | B::Has | B::Any | B::All | B::Count | B::Sum | B::Range | B::Contains | B::Replace | B::Trim => new(self),
            B::Upper | B::Lower | B::StartsWith | B::EndsWith | B::Hash | B::Unhandled | B::Contract | B::CallLine => new(self),
            // changes the order only; sort_by calls a function that may be one of the program
            B::Sort | B::Reverse => None,
            B::Delete => {
                self.grown.extend(first);
                None
            }
            B::SortBy => {
                if let Some(EK::Func(g)) = a.get(1).map(|x| &x.k) {
                    let s = self.sum(*g);
                    if s.wild || s.writes.contains(&true) || s.same.iter().enumerate().any(|(i, k)| i > 0 && *k == OLD) {
                        self.wild = true;
                        self.joined([first], OLD);
                    }
                }
                None
            }
            // a new container with the same items
            B::Slice | B::Copy | B::Filter | B::Unique | B::Keys => {
                let n = self.made();
                if items {
                    self.joined([first, body], n);
                }
                Some(n)
            }
            B::Map => {
                let n = self.made();
                self.joined([body], n);
                Some(n)
            }
            B::Array => {
                let n = self.made();
                self.joined(v, n);
                Some(n)
            }
            // gives an item, or one of the arguments
            B::Pop | B::Remove | B::Min | B::Max | B::Get | B::Line => {
                let n = self.made();
                if self.h.ty(&e.ty) {
                    self.joined(v, n);
                }
                Some(n)
            }
            B::Push | B::Insert => {
                let n = first.unwrap_or(OLD);
                self.joined(v, n);
                self.grown.push(n);
                self.store(&a[0], Some(n));
                None
            }
            B::Args | B::Globals => Some(OLD),
            // threads: nothing is known of what goes in or comes out. Which operations keep memory, Facts knows.
            B::Conc => {
                self.joined(v, OLD);
                for x in a {
                    self.parallel(x);
                }
                Some(OLD)
            }
        }
    }
    /// `parallel for`: the functions of the parts run in the call with the values they capture, as if those were
    /// arguments. What they make goes to the memory of this thread (tn_conc).
    fn par(&mut self, f: &Func, e: &Expr, a: &[Expr]) -> Option<u32> {
        let mut cls = vec![];
        for x in a {
            match &x.k {
                EK::Closure(g, caps) => cls.push((*g, caps)),
                EK::Array(v) => v.iter().for_each(|c| {
                    if let EK::Closure(g, caps) = &c.k {
                        cls.push((*g, caps))
                    }
                }),
                _ => {
                    self.expr(f, x);
                }
            }
        }
        for (g, caps) in cls {
            let v: Vec<Option<u32>> = caps.iter().map(|x| self.expr(f, x)).collect();
            self.grown.extend(v.iter().flatten());
            let s = self.sum(g);
            self.wild |= s.wild || s.writes.contains(&true);
            if s.caps.len() != v.len() {
                // no summary of the captured values: nothing is known
                self.joined(v, OLD);
                self.wild |= s.cap_deep;
                continue;
            }
            let base = s.same.len() as u32;
            // parameters and the result of the part: a class of memory made in the call
            let mut made: HashMap<u32, u32> = HashMap::default();
            for (k, first) in s.caps.iter().enumerate() {
                let Some(x) = v[k] else { continue };
                if *first == OLD {
                    self.join(x, OLD);
                } else if *first >= base {
                    if let Some(y) = v[(*first - base) as usize] {
                        self.join(x, y);
                    }
                } else {
                    let n = *made.entry(*first).or_insert_with(|| self.node(self.around));
                    self.join(x, n);
                }
            }
            for (k, w) in s.cap_writes.iter().enumerate() {
                if *w && v[k].is_some() {
                    self.store(&caps[k], v[k]);
                }
            }
        }
        if self.h.ty(&e.ty) { Some(OLD) } else { None }
    }
    /// The functions of parallel code run in the call
    fn parallel(&mut self, x: &Expr) {
        match &x.k {
            EK::Closure(g, _) => {
                let s = self.sum(*g);
                self.wild |= s.wild || s.writes.contains(&true) || s.cap_deep;
            }
            EK::Array(v) => v.iter().for_each(|x| self.parallel(x)),
            _ => {}
        }
    }
}

/// The variable or the value that a place is part of
fn base(e: &Expr) -> &Expr {
    match &e.k {
        EK::Field(x, ..) | EK::Index(x, _) => base(x),
        _ => e,
    }
}

impl Links {
    /// `wild[i]`: function i keeps memory in other ways than stores and calls (`Facts`)
    pub fn new(p: &Prog, wild: &[bool], caps_mine: &[bool], owns: &[Ids], calls: &[Vec<usize>], quiet: &HashSet<Ty>) -> Links {
        let on = std::env::var_os("FLEDGE_TEST_NO_LINKS").is_none();
        let h = Holds::new(p, quiet);
        let n = p.funcs.len();
        let ours = |i: usize| p.homes.get(i).is_some_and(|h| h.starts_with("std:")) && p.funcs[i].ext.as_ref().is_some_and(|x| READ.contains(&x.sym.as_str()));
        let mut sums: Vec<Sum> = p.funcs.iter().zip(wild).enumerate().map(|(i, (f, w))| ext(&h, f, *w, ours(i))).collect();
        // called functions come first, so that most functions are looked at once
        let mut order = vec![];
        let mut seen = vec![false; n];
        for i in 0..n {
            let mut todo = vec![(i, 0)];
            while let Some((f, k)) = todo.pop() {
                if k == 0 && std::mem::replace(&mut seen[f], true) {
                    continue;
                }
                match calls[f].get(k) {
                    Some(g) => {
                        todo.push((f, k + 1));
                        todo.push((*g, 0));
                    }
                    None => order.push(f),
                }
            }
        }
        let mut at = vec![0; n];
        order.iter().enumerate().for_each(|(k, f)| at[*f] = k);
        let mut todo: std::collections::BTreeSet<usize> = (0..n).collect();
        let mut funcs: Vec<Option<Classes>> = (0..n).map(|_| None).collect();
        let mut loops = HashMap::default();
        // the functions that used the summary of each one, found while they are looked at: those that have not been
        // looked at are still in `todo`
        let mut users: Vec<Vec<usize>> = vec![vec![]; n];
        let mut all = users.clone();
        while let Some(k) = todo.pop_first() {
            let i = order[k];
            let f = &p.funcs[i];
            if f.ext.is_some() {
                continue;
            }
            let (s, c, mut used) = function(&h, &sums, f, &owns[i], wild[i], caps_mine[i], on);
            c.tree.iter().skip(1).for_each(|l| {
                loops.insert(l.name, i);
            });
            funcs[i] = Some(c);
            used.sort();
            used.dedup();
            used.iter().for_each(|g| users[*g].push(i));
            all[i] = used;
            if s != sums[i] {
                sums[i] = s;
                todo.extend(users[i].iter().map(|c| at[*c]));
            }
        }
        let none = || Classes { of: vec![], at: HashMap::default(), old: vec![], around: vec![], tree: vec![], fixed: HashMap::default() };
        let mut deep = vec![false; n];
        if funcs.iter().flatten().any(|c| !c.fixed.is_empty()) {
            let (made, called) = by_value(p);
            // a call of a function value may reach every function that the program makes a value of its type: such a type
            // stands between the two
            let types: Vec<&Ty> = made.keys().copied().collect();
            let place: HashMap<&Ty, usize> = types.iter().enumerate().map(|(k, t)| (*t, n + k)).collect();
            let mut next: Vec<Vec<usize>> = (0..n).map(|g| all[g].iter().chain(&calls[g]).copied().chain(called[g].iter().filter_map(|t| place.get(t).copied())).collect()).collect();
            next.extend(types.iter().map(|t| made[*t].clone()));
            // a function that calls itself, also through others, may be deep: its arrays stay out of the stack
            let again = cycles(&next);
            for (c, _) in funcs.iter_mut().zip(&again).filter(|x| *x.1) {
                c.iter_mut().for_each(|c| c.fixed.clear());
            }
            let mut todo: Vec<usize> = (0..next.len()).filter(|g| again[*g]).collect();
            deep = again;
            while let Some(g) = todo.pop() {
                for x in &next[g] {
                    if !std::mem::replace(&mut deep[*x], true) {
                        todo.push(*x);
                    }
                }
            }
        }
        Links { sums, calls: all, funcs: funcs.into_iter().map(|c| c.unwrap_or_else(none)).collect(), loops, on, deep }
    }
    /// The class of a place or an argument in function `i`; None: unknown, or it may be older than the function
    fn class(&self, i: usize, e: &Expr) -> Option<u32> {
        let c = &self.funcs[i];
        let e = base(e);
        let k = match &e.k {
            EK::Var(_, id) => c.of.get(*id).copied().flatten(),
            _ => c.at.get(&(e as *const Expr as usize)).copied(),
        }?;
        (self.on && !c.old[k as usize]).then_some(k)
    }
    /// Was everything that `e` leads to made by this run of function `i`?
    pub fn young(&self, i: usize, e: &Expr) -> bool {
        self.class(i, e).is_some()
    }
    /// The loops around all that `e` leads to; None when some of it may be older than the function.
    pub fn around(&self, i: usize, e: &Expr) -> Option<impl Iterator<Item = Loop> + '_> {
        let f = &self.funcs[i];
        let up = |k: u32| (k != 0).then_some(k);
        self.class(i, e).map(|k| std::iter::successors(up(f.around[k as usize]), move |k| up(f.tree[*k as usize].up)).map(|k| f.tree[k as usize].name))
    }
    /// Does a function that calls itself, also through others, reach function `i`? Known when the program has such arrays (`fixed`).
    pub fn deep(&self, i: usize) -> bool {
        self.deep[i]
    }
    /// The arrays of function `i` that nothing leads to after it returns, nor in the next round of the loop around them,
    /// and that keep the memory of their items: by the variable of their `let`, the number of items. They can lie on the
    /// stack.
    pub fn fixed(&self, i: usize) -> &HashMap<usize, usize> {
        &self.funcs[i].fixed
    }
    /// Was everything that `e` leads to made in this round of the loop with this body?
    pub fn young_in(&self, body: Loop, e: &Expr) -> bool {
        self.loops.get(&body).is_some_and(|i| self.around(*i, e).is_some_and(|mut a| a.any(|l| l == body)))
    }
}

/// The nodes of a graph that lead back to themselves: one pass (Tarjan), so that a program of many functions costs little
fn cycles(next: &[Vec<usize>]) -> Vec<bool> {
    let n = next.len();
    let mut back = vec![false; n];
    // the turn in which a node came, from 1 on, and the first turn that it leads back to; n+1 when its group is done
    let (mut turn, mut low, mut count) = (vec![0; n], vec![0; n], 0);
    let mut open = vec![];
    let mut path: Vec<(usize, usize)> = vec![];
    for start in 0..n {
        if turn[start] == 0 {
            path.push((start, 0));
        }
        while let Some((g, k)) = path.last_mut() {
            let g = *g;
            if *k == 0 {
                count += 1;
                (turn[g], low[g]) = (count, count);
                open.push(g);
            }
            if let Some(x) = next[g].get(*k) {
                *k += 1;
                back[g] |= *x == g;
                if turn[*x] == 0 {
                    path.push((*x, 0));
                } else {
                    low[g] = low[g].min(low[*x]);
                }
                continue;
            }
            path.pop();
            if let Some((up, _)) = path.last() {
                low[*up] = low[*up].min(low[g]);
            }
            if low[g] == turn[g] {
                let at = open.iter().rposition(|x| *x == g).unwrap();
                let many = open.len() - at > 1;
                for x in open.drain(at..) {
                    back[x] |= many;
                    low[x] = n + 1;
                }
            }
        }
    }
    back
}

/// The functions that the program makes function values, by type; and for each function the types of the function values
/// that it calls, or that it gives to a built-in or a C function, which may call them.
fn by_value(p: &Prog) -> (HashMap<&Ty, Vec<usize>>, Vec<Vec<&Ty>>) {
    fn go<'a>(p: &Prog, e: &'a Expr, made: &mut HashMap<&'a Ty, Vec<usize>>, called: &mut Vec<&'a Ty>) {
        match &e.k {
            EK::Func(f) | EK::Closure(f, _) => made.entry(&e.ty).or_default().push(*f),
            EK::CallFn(g, _) => called.push(&g.ty),
            EK::Call(_, _, a, to) if matches!(to, Callee::Builtin(_)) || matches!(to, Callee::User(g) if p.funcs[*g].ext.is_some()) => {
                called.extend(a.iter().map(|x| &x.ty).filter(|t| matches!(t, Ty::Fn(..))));
            }
            _ => {}
        }
        parts(e, &mut |x| go(p, x, made, called));
    }
    fn block<'a>(p: &Prog, b: &'a [Stmt], made: &mut HashMap<&'a Ty, Vec<usize>>, called: &mut Vec<&'a Ty>) {
        for s in b {
            crate::fast::exprs(s).iter().for_each(|e| go(p, e.0, made, called));
            crate::fast::blocks(s).into_iter().for_each(|b| block(p, b, made, called));
        }
    }
    let mut made = HashMap::default();
    let called = p.funcs.iter().map(|f| {
        let mut v = vec![];
        block(p, &f.body, &mut made, &mut v);
        v
    }).collect();
    p.globals.iter().for_each(|g| go(p, &g.val, &mut made, &mut vec![]));
    (made, called)
}

/// C functions of the standard library that get or give structs, whose code was read: they copy what they get, store none
/// of it anywhere, and give back new values. One that is missing here only costs memory; add it after reading it.
const READ: [&str; 2] = ["fdg_http_send", "fdg_http_open"];

/// The summary of a C function. C does not keep what it gets, except through a function value (`wild`), but what it
/// may connect is not known. Those in `READ` connect their arguments and their result with each other at most, and not
/// with older data.
fn ext(h: &Holds, f: &Func, wild: bool, ours: bool) -> Sum {
    let n = f.nparams;
    let mut same: Vec<u32> = (0..n as u32 + 2).collect();
    if f.ext.is_some() {
        let plain_items = |t: &Ty| matches!(t, Ty::Arr(x) if !h.ty(x) && **x != Ty::Str);
        let tys: Vec<&Ty> = f.locals[..n].iter().chain([&f.ret_ty]).collect();
        let ours = ours && !wild && !tys.iter().any(|t| matches!(t, Ty::Obj | Ty::Fn(..) | Ty::Handle(..)));
        // the result may be one of the arrays
        let all = ours && h.ty(&f.ret_ty);
        let v: Vec<usize> = (0..=n).filter(|i| h.ty(tys[*i]) && (all || *i == n || !plain_items(tys[*i]))).collect();
        let to = if ours { v.first().map_or(OLD, |i| *i as u32 + 1) } else { OLD };
        v.iter().for_each(|i| same[i + 1] = to);
    }
    Sum { same, writes: vec![wild; n], wild, caps: vec![], cap_writes: vec![], cap_deep: false, grows: vec![f.ext.is_some(); n] }
}

fn function(h: &Holds, sums: &[Sum], f: &Func, own: &Ids, wild: bool, caps_mine: bool, on: bool) -> (Sum, Classes, Vec<usize>) {
    let mut w = Walk { h, sums, nodes: vec![], vars: vec![None; f.locals.len()], at: HashMap::default(), around: 0, tree: vec![Nest { name: 0, up: 0, depth: 0 }], written: vec![], own, wild, ret: 0, caps_mine, used: vec![], caps: HashMap::default(), cap_written: vec![], grown: vec![], lets: vec![] };
    w.node(0); // OLD
    for i in 0..f.nparams {
        let n = w.node(0);
        if h.ty(&f.locals[i]) {
            w.vars[i] = Some(n);
        }
    }
    w.ret = w.node(NONE);
    if caps_mine && on {
        for off in &f.env.off {
            let n = w.node(0);
            w.caps.insert(*off, n);
        }
    }
    w.block(f, &f.body);
    let n = f.nparams as u32;
    let roots: Vec<u32> = (0..n + 2).map(|i| w.root(i)).collect();
    let same = roots.iter().map(|r| roots.iter().position(|x| x == r).unwrap() as u32).collect();
    let written = std::mem::take(&mut w.written);
    let written: Vec<u32> = written.into_iter().map(|n| w.root(n)).collect();
    let writes: Vec<bool> = (1..=n).map(|i| written.contains(&roots[i as usize])).collect();
    let cap_nodes: Vec<u32> = f.env.off.iter().filter_map(|o| w.caps.get(o).copied()).collect();
    let cap_roots: Vec<u32> = cap_nodes.into_iter().map(|c| w.root(c)).collect();
    let all: Vec<u32> = roots.iter().chain(&cap_roots).copied().collect();
    let caps: Vec<u32> = cap_roots.iter().map(|r| all.iter().position(|x| x == r).unwrap() as u32).collect();
    let cap_written: Vec<u32> = std::mem::take(&mut w.cap_written).into_iter().map(|n| w.root(n)).collect();
    let cap_writes: Vec<bool> = cap_roots.iter().map(|r| cap_written.contains(r) || written.contains(r)).collect();
    // stores into what a captured value holds: a caller that has no use for `cap_writes` takes them as stores into older data
    let cap_deep = cap_roots.iter().any(|r| written.contains(r));
    let older = &roots[..=n as usize];
    let grown: HashSet<u32> = std::mem::take(&mut w.grown).into_iter().map(|n| w.root(n)).collect();
    let grows: Vec<bool> = (1..=n).map(|i| grown.contains(&roots[i as usize])).collect();
    // `all` has what the function gets, gives back and captures
    let mut fixed = HashMap::default();
    let mut twice = HashSet::new();
    let mut met = HashSet::new();
    for (id, l, n) in std::mem::take(&mut w.lets) {
        if !met.insert(id) {
            twice.insert(id);
        }
        let Some(r) = w.vars[id].map(|v| w.root(v)) else { continue };
        if on && !all.contains(&r) && !grown.contains(&r) && w.nodes[r as usize].around == l {
            fixed.insert(id, n);
        }
    }
    fixed.retain(|id, _| !twice.contains(id));
    let wild = w.wild || written.contains(&OLD) || !on && !written.iter().all(|r| older.contains(r));
    // number the classes
    let mut number = HashMap::default();
    let mut c = Classes { of: vec![], at: HashMap::default(), old: vec![], around: vec![], tree: vec![], fixed };
    let mut class = |w: &mut Walk, c: &mut Classes, n: u32| {
        let r = w.root(n);
        *number.entry(r).or_insert_with(|| {
            c.old.push(older.contains(&r));
            let a = w.nodes[r as usize].around;
            c.around.push(if a == NONE { 0 } else { a });
            c.old.len() as u32 - 1
        })
    };
    for v in std::mem::take(&mut w.vars) {
        let k = v.map(|n| class(&mut w, &mut c, n));
        c.of.push(k);
    }
    for (e, n) in std::mem::take(&mut w.at) {
        let k = class(&mut w, &mut c, n);
        c.at.insert(e, k);
    }
    c.tree = w.tree;
    (Sum { same, writes, wild, caps, cap_writes, cap_deep, grows }, c, w.used)
}
