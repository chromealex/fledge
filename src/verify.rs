//! Proof of contracts (spec/verify.md, EXPERIMENTAL). A function marked `@verify` gets its `requires`, `ensures`,
//! loop `invariant` and `decreases`, `assert`, the `requires` of what it calls, the absence of int overflow,
//! division by zero and indexes out of range proved for every input by an SMT solver (z3, in PATH or FLEDGE_Z3).
//!
//! How: the checked body is executed symbolically. Every value is an SMT term; every assignment makes a fresh
//! constant, so terms stay small. Each branch keeps its path condition, and the two sides of an `if` are joined
//! with `ite`. A loop is cut at its head: what the body changes is forgotten, and only the invariants are known
//! there. A call is seen through its contract only (modular). Each place that must hold becomes an obligation:
//! the path condition and the negation of the goal must be unsatisfiable; a model of it is a counterexample.
//!
//! - Clauses come from Prog::specs as written (by name, untyped); bodies are the checked code, in which the
//!   checks made by src/contracts.rs (`if !(c) { ?contract(..) }`) are left out.
//! - Arithmetic of clauses is mathematical; of the body it is int or long, and leaving the range is an error,
//!   also for a long, which would wrap.
//! - Arrays of int, long and bool are shared, so an array is an identity (an Int), its items (an SMT array) and
//!   its length. Two arrays with the same identity have the same items; a change through one name changes every
//!   array whose identity may be the same (`mutate`). New arrays have an identity of their own.
//! - Anything else in a `@verify` function is FDG0034.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

const INT: (i128, i128) = (i32::MIN as i128, i32::MAX as i128);
const LONG: (i128, i128) = (i64::MIN as i128, i64::MAX as i128);
/// Milliseconds the solver may take for one obligation.
const TIMEOUT: u32 = 10_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum S {
    Int,
    Bool,
    /// a str: only passed on, never looked into
    Str,
    /// an array of int or long, or of bool
    ArrI,
    ArrB,
    /// a struct: its identity; its fields are in the heaps of St
    Obj(usize),
    /// an enum with values, also `T?` and `T!E`: the term is the tag, `parts` the values of all variants in order
    /// (those of the variants it is not are left free)
    Sum(usize),
    /// a value struct: no term of its own, `parts` are its fields
    Val(usize),
    /// a map with int or enum keys, shared as an array is: `seq` are its values (MAP_INT: ints, enums or the
    /// identities of structs, MAP_BOOL: bools, MAP_STR: strs, not looked into), `has` its keys, `len` how many
    Map(u8),
}
const MAP_INT: u8 = 0;
const MAP_BOOL: u8 = 1;
const MAP_STR: u8 = 2;
impl S {
    /// shared data with an identity: an array or a map
    fn arr(self) -> bool {
        matches!(self, S::ArrI | S::ArrB | S::Map(_))
    }
    fn smt(self) -> &'static str {
        match self {
            S::Bool => "Bool",
            S::ArrI | S::Map(MAP_INT | MAP_STR) => "(Array Int Int)",
            S::ArrB | S::Map(_) => "(Array Int Bool)",
            _ => "Int",
        }
    }
    /// what an item of an array or a value of a map is
    fn item(self) -> S {
        match self {
            S::ArrB | S::Map(MAP_BOOL) => S::Bool,
            S::Map(MAP_STR) => S::Str,
            _ => S::Int,
        }
    }
}
/// A value: `s` is the term, for an array its identity; `seq` and `len` are the items and length of an array;
/// `parts` the values of an enum with values.
#[derive(Clone, Debug, PartialEq)]
struct Term {
    s: String,
    k: S,
    seq: String,
    len: String,
    parts: Vec<Term>,
    /// the keys of a map: an SMT array from keys to Bool
    has: String,
}
fn t(s: impl Into<String>, k: S) -> Term {
    Term { s: s.into(), k, seq: String::new(), len: String::new(), parts: vec![], has: String::new() }
}
/// `x` and the values in it, all the way down.
fn flat(x: &Term) -> Vec<Term> {
    let mut out = vec![x.clone()];
    for p in &x.parts {
        out.extend(flat(p));
    }
    out
}
fn num(v: i128) -> String {
    if v < 0 { format!("(- {})", -v) } else { v.to_string() }
}
fn and(xs: &[String]) -> String {
    match xs.len() {
        0 => "true".into(),
        1 => xs[0].clone(),
        _ => format!("(and {})", xs.join(" ")),
    }
}

#[derive(Clone)]
struct St {
    env: HashMap<usize, Term>,
    /// per field of a struct (struct, field): an SMT array from identities to values
    heap: HashMap<(usize, usize), String>,
    pc: Vec<String>,
    live: bool,
}
impl St {
    fn with(&self, c: String) -> St {
        let mut s = self.clone();
        s.pc.push(c);
        s
    }
}

struct Obl {
    pc: String,
    goal: String,
    sp: Span,
    msg: String,
}

struct Loop {
    breaks: Vec<St>,
    conts: Vec<St>,
}

type Get<'x> = &'x dyn Fn(&str) -> Option<Term>;

struct Gen<'a> {
    p: &'a Prog,
    src: &'a str,
    f: &'a Func,
    fi: usize,
    decls: Vec<String>,
    defs: Vec<String>,
    n: usize,
    obls: Vec<Obl>,
    bad: Option<Diag>,
    /// name in the program and constant, for counterexamples
    params: Vec<(String, String)>,
    /// parameters by name, at the call
    entry: HashMap<String, Term>,
    /// names in scope and their local ids, innermost last
    names: Vec<(String, usize)>,
    loops: Vec<Loop>,
    /// heaps at the call, and the heaps that clauses read now and in `old(x)`
    heap0: HashMap<(usize, usize), String>,
    cur: HashMap<(usize, usize), String>,
    was: HashMap<(usize, usize), String>,
    /// what each function of the program does to globals
    fx: &'a [Fx],
    /// globals by name: at the call, and those that clauses read now and in `old(x)`
    gentry: HashMap<String, Term>,
    gnow: HashMap<String, Term>,
    gwas: HashMap<String, Term>,
    /// types of what the program deletes somewhere (`delete x`, spec/delete.md)
    gone: &'a [Ty],
}
/// The local id under which `match_value` keeps the value of an arm.
const ARM: usize = usize::MAX - 1;
/// Global i is kept in St::env as local GLOBAL + i.
const GLOBAL: usize = usize::MAX / 2;

/// What a function does to globals (spec/globals.md), with what the functions it calls do.
#[derive(Clone, Default, PartialEq)]
struct Fx {
    /// calls a function value: may do anything
    all: bool,
    /// globals it reads or changes, or that its clauses name
    used: Vec<usize>,
    /// globals it gives a new value, or whose array or map it may change
    changed: Vec<usize>,
}

/// Global number i, if e is one.
fn global(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Field(x, _, _, fi) if matches!(x.k, EK::Call(_, _, _, Callee::Builtin(B::Globals))) => Some(*fi),
        _ => None,
    }
}
/// The local id of a variable, or of a global (GLOBAL + i).
fn place(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Var(_, id) => Some(*id),
        _ => global(e).map(|g| GLOBAL + g),
    }
}

/// What each function does to globals.
fn effects(p: &Prog) -> Vec<Fx> {
    let names: HashMap<&str, usize> = p.globals.iter().enumerate().map(|(i, g)| (g.name.as_str(), i)).collect();
    let shared = |i: usize| p.structs.iter().find(|s| s.name == GLOBALS).and_then(|s| s.tys.get(i)).is_some_and(|t| matches!(t, Ty::Arr(_) | Ty::Map(..)));
    let mut fx: Vec<Fx> = vec![];
    for f in &p.funcs {
        let mut x = Fx::default();
        // a global array or map that is only read stays as it is
        let mut reads: Vec<*const Expr> = vec![];
        each_expr(&f.body, &mut |e| match &e.k {
            EK::Index(a, _) => reads.push(&**a as *const Expr),
            EK::Call(_, _, a, Callee::Builtin(B::Len | B::Has | B::Get | B::Keys | B::Copy | B::Contains | B::Str | B::Print)) if !a.is_empty() => reads.push(&a[0] as *const Expr),
            _ => {}
        });
        each_stmt(&f.body, &mut |s| match &s.k {
            SK::Each(_, _, xs, ..) => reads.push(xs as *const Expr),
            // a store into an item is a change, not a read
            SK::Assign(Expr { k: EK::Index(a, _), .. }, ..) => reads.retain(|r| !std::ptr::eq(*r, &**a)),
            _ => {}
        });
        each_expr(&f.body, &mut |e| {
            if let Some(g) = global(e) {
                x.used.push(g);
                if shared(g) && !reads.contains(&(e as *const Expr)) {
                    x.changed.push(g);
                }
            }
            x.all |= matches!(e.k, EK::CallFn(..));
        });
        each_stmt(&f.body, &mut |s| {
            if let SK::Assign(l, ..) = &s.k {
                let mut at = l;
                while let EK::Field(o, ..) | EK::Index(o, _) = &at.k {
                    if global(at).is_some() {
                        break;
                    }
                    at = o;
                }
                if let Some(g) = global(at) {
                    x.changed.push(g);
                }
            }
        });
        // globals that its clauses name, by their names
        let mut loops = vec![];
        each_stmt(&f.body, &mut |s| {
            if matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..)) {
                loops.push(s.sp.s);
            }
        });
        for c in p.specs.iter().filter(|c| c.on == f.sp || loops.contains(&c.on.s)) {
            walk(&c.e, &mut |e| {
                if let EK::Var(n, _) = &e.k {
                    if let Some(&g) = names.get(n.as_str()) {
                        if !f.params.iter().any(|q| q.0 == *n) {
                            x.used.push(g);
                        }
                    }
                }
            });
        }
        fx.push(x);
    }
    // with what the functions it calls do
    let calls: Vec<Vec<usize>> = p.funcs.iter().map(|f| {
        let mut c = vec![];
        each_expr(&f.body, &mut |e| {
            if let EK::Call(_, _, _, Callee::User(i)) = e.k {
                c.push(i);
            }
        });
        c
    }).collect();
    loop {
        let mut more = false;
        for f in 0..fx.len() {
            let mut x = fx[f].clone();
            for &g in &calls[f] {
                let y = &fx[g];
                x.all |= y.all;
                x.used.extend(y.used.iter().copied());
                x.changed.extend(y.changed.iter().copied());
            }
            x.used.sort();
            x.used.dedup();
            x.changed.sort();
            x.changed.dedup();
            if x != fx[f] {
                fx[f] = x;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    fx
}

fn text(src: &str, sp: Span) -> String {
    src.get(sp.s..sp.e).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sort(ty: &Ty) -> Option<S> {
    match ty {
        Ty::Int | Ty::Long => Some(S::Int),
        Ty::Bool => Some(S::Bool),
        Ty::Str => Some(S::Str),
        Ty::Arr(e) => match **e {
            Ty::Int | Ty::Long => Some(S::ArrI),
            Ty::Bool => Some(S::ArrB),
            _ => None,
        },
        _ => None,
    }
}
fn range(ty: &Ty) -> Option<(i128, i128)> {
    match ty {
        Ty::Int => Some(INT),
        Ty::Long => Some(LONG),
        _ => None,
    }
}
fn item_ty(ty: &Ty) -> Ty {
    match ty {
        Ty::Arr(e) => (**e).clone(),
        _ => Ty::Void,
    }
}

impl<'a> Gen<'a> {
    fn unsupported(&mut self, sp: Span, what: &str) -> Option<Term> {
        if self.bad.is_none() {
            self.bad = Some(Diag::new("FDG0034", sp, format!("{what} is not supported in a @verify function yet (spec/verify.md); move it to a function without @verify")));
        }
        None
    }
    /// The sort of a type, with structs (not value structs) and enums; an enum with values (also `T?` and `T!E`)
    /// only when its values are not arrays, nor the enum itself.
    fn sort(&self, ty: &Ty) -> Option<S> {
        self.sort_in(ty, &mut vec![])
    }
    fn sort_in(&self, ty: &Ty, seen: &mut Vec<usize>) -> Option<S> {
        // what `delete` frees may be gone (FDG1035), which this version does not follow
        if self.gone.contains(ty) {
            return None;
        }
        match ty {
            // a plain struct that compiled code keeps as a value (`value`) means the same as any other
            Ty::Struct(si) if !self.p.structs[*si].by_value => Some(S::Obj(*si)),
            // a value struct holds numbers, bools, enums without values and value structs, never itself
            Ty::Struct(si) => self.p.structs[*si].tys.iter().all(|t| matches!(self.sort_in(t, seen), Some(S::Int | S::Bool | S::Val(_)))).then_some(S::Val(*si)),
            Ty::Enum(ei, k) if *k != 0 && self.p.enums[*ei].variants.iter().all(|v| v.args.is_empty()) => Some(S::Int),
            Ty::Arr(x) if matches!(**x, Ty::Enum(..)) && self.sort_in(x, seen) == Some(S::Int) => Some(S::ArrI),
            Ty::Map(key, v) if self.sort_in(key, seen) == Some(S::Int) => match self.sort_in(v, seen)? {
                S::Int | S::Obj(_) => Some(S::Map(MAP_INT)),
                S::Bool => Some(S::Map(MAP_BOOL)),
                S::Str => Some(S::Map(MAP_STR)),
                _ => None,
            },
            Ty::Enum(ei, 0) if !seen.contains(ei) => {
                seen.push(*ei);
                let ok = self.p.enums[*ei].variants.iter().flat_map(|v| &v.tys).all(|t| self.sort_in(t, seen).is_some_and(|k| !k.arr()));
                seen.pop();
                ok.then_some(S::Sum(*ei))
            }
            _ => sort(ty),
        }
    }
    /// The type of local id, or of a global.
    fn ty_of(&self, id: usize) -> Ty {
        if (GLOBAL..ARM).contains(&id) {
            return self.p.structs.iter().find(|s| s.name == GLOBALS).map_or(Ty::Void, |s| s.tys[id - GLOBAL].clone());
        }
        self.f.locals[id].clone()
    }
    /// The globals known in st, by name.
    fn gnames(&self, st: &St) -> HashMap<String, Term> {
        self.p.globals.iter().enumerate().filter_map(|(i, g)| st.env.get(&(GLOBAL + i)).map(|v| (g.name.clone(), v.clone()))).collect()
    }
    /// Clauses read globals as they are in st now, and in `old(x)` as at the call.
    fn clock(&mut self, st: &St) {
        self.cur = st.heap.clone();
        self.was = self.heap0.clone();
        self.gnow = self.gnames(st);
        self.gwas = self.gentry.clone();
    }
    /// Types of the values of all variants of enum ei, in order: what `parts` of its terms are.
    fn part_tys(&self, ei: usize) -> Vec<Ty> {
        self.p.enums[ei].variants.iter().flat_map(|v| v.tys.iter().cloned()).collect()
    }
    /// Where value `pos` of variant v of enum ei is in `parts`.
    fn part(&self, ei: usize, v: usize, pos: usize) -> usize {
        self.p.enums[ei].variants[..v].iter().map(|x| x.tys.len()).sum::<usize>() + pos
    }
    /// A value of type ty that nothing depends on: for the values of the variants an enum is not.
    fn dummy(&mut self, ty: &Ty) -> Term {
        match self.sort(ty) {
            Some(S::Int) => t("0", S::Int),
            Some(S::Bool) => t("false", S::Bool),
            Some(S::Sum(ei)) => {
                let parts = self.part_tys(ei).iter().map(|x| self.dummy(x)).collect();
                Term { parts, ..t("0", S::Sum(ei)) }
            }
            Some(S::Val(si)) => {
                let parts = self.p.structs[si].tys.clone().iter().map(|x| self.dummy(x)).collect();
                Term { parts, ..t("", S::Val(si)) }
            }
            Some(k) => self.fresh(k, Some(ty)),
            None => t("", S::Str),
        }
    }
    /// Is the function's result a `T?` or `T!`, whose ensures speak of the value only when there is one?
    fn optional(g: &Func) -> bool {
        matches!(g.ret, Some(TyEx::Opt(..) | TyEx::Res(..)))
    }
    /// SMT sort of the values of field fi of struct si, if this version knows it.
    fn field_sort(&self, si: usize, fi: usize) -> Option<&'static str> {
        match self.p.structs[si].tys.get(fi)? {
            Ty::Int | Ty::Long => Some("Int"),
            Ty::Bool => Some("Bool"),
            Ty::Enum(..) if self.sort(&self.p.structs[si].tys[fi]) == Some(S::Int) => Some("Int"),
            _ => None,
        }
    }
    /// A value read from the heap: in the range of its type.
    fn read(&mut self, st: &mut St, si: usize, fi: usize, id: &str) -> Option<Term> {
        let h = st.heap.get(&(si, fi)).cloned()?;
        let ty = self.p.structs[si].tys[fi].clone();
        let k = if ty == Ty::Bool { S::Bool } else { S::Int };
        let v = self.name(t(format!("(select {h} {id})"), k));
        self.ranged(&mut st.pc, &v, &ty);
        Some(v)
    }
    /// Facts of the range of a value of type ty.
    fn ranged(&self, pc: &mut Vec<String>, v: &Term, ty: &Ty) {
        if let Some((lo, hi)) = range(ty) {
            pc.push(format!("(and (<= {0} {1}) (<= {1} {2}))", num(lo), v.s, num(hi)));
        }
        if let Ty::Enum(ei, _) = ty {
            pc.push(format!("(and (<= 0 {0}) (< {0} {1}))", v.s, self.p.enums[*ei].variants.len()));
        }
    }
    /// The invariant of struct si for the object `id`, read from the heaps `heap`.
    fn struct_inv(&mut self, si: usize, id: &str, heap: &HashMap<(usize, usize), String>) -> Option<Vec<(String, Span, String)>> {
        let st = &self.p.structs[si];
        let mut m = HashMap::new();
        for (fi, f) in st.fields.iter().enumerate() {
            if let (Some(_), Some(h)) = (self.field_sort(si, fi), heap.get(&(si, fi))) {
                let k = if st.tys[fi] == Ty::Bool { S::Bool } else { S::Int };
                m.insert(f.0.clone(), t(format!("(select {h} {id})"), k));
            }
        }
        self.inv_with(si, m)
    }
    /// The invariant of a value struct x, of its fields as they are in x.
    fn val_inv(&mut self, x: &Term) -> Option<Vec<(String, Span, String)>> {
        let S::Val(si) = x.k else { return Some(vec![]) };
        let m = self.p.structs[si].fields.iter().map(|f| f.0.clone()).zip(x.parts.iter().cloned()).collect();
        self.inv_with(si, m)
    }
    /// The invariant of struct si, with its fields named by `m`.
    fn inv_with(&mut self, si: usize, m: HashMap<String, Term>) -> Option<Vec<(String, Span, String)>> {
        let st = &self.p.structs[si];
        let cs: Vec<&Clause> = self.p.specs.iter().filter(|c| c.kind == INVARIANT && c.on.s == st.sp.s && c.on.e == st.sp.e).collect();
        let get = |n: &str| m.get(n).cloned();
        let mut out = vec![];
        for c in cs {
            let x = self.clause(&c.e, &get, &get)?;
            out.push((x.s, c.e.sp, text(self.src, c.e.sp)));
        }
        Some(out)
    }
    /// What the invariants of the structs known in `st` say: they hold between statements when the program runs.
    fn assume_invs(&mut self, st: &mut St) {
        let objs: Vec<Term> = st.env.values().flat_map(flat).filter(|x| matches!(x.k, S::Obj(_))).collect();
        let heap = st.heap.clone();
        for o in objs {
            let S::Obj(si) = o.k else { continue };
            if let Some(fs) = self.struct_inv(si, &o.s, &heap) {
                st.pc.extend(fs.into_iter().map(|f| f.0));
            }
        }
    }
    /// The invariants of the structs in a value that comes from elsewhere.
    fn assume_objs(&mut self, st: &mut St, x: &Term) {
        let heap = st.heap.clone();
        for o in flat(x) {
            let fs = match o.k {
                S::Obj(si) => self.struct_inv(si, &o.s, &heap),
                S::Val(_) => self.val_inv(&o),
                _ => None,
            };
            st.pc.extend(fs.into_iter().flatten().map(|f| f.0));
        }
    }
    /// Structs whose fields a value of type ty may lead to, through enums with values.
    fn structs_in(&self, ty: &Ty, out: &mut Vec<usize>) {
        match ty {
            Ty::Struct(si) if !self.p.structs[*si].by_value && self.p.structs[*si].name != GLOBALS => out.push(*si),
            Ty::Enum(ei, 0) if matches!(self.sort(ty), Some(S::Sum(_))) => {
                for x in self.part_tys(*ei) {
                    if !matches!(x, Ty::Enum(e, _) if e == *ei) {
                        self.structs_in(&x, out);
                    }
                }
            }
            _ => {}
        }
    }
    /// The invariant of `o` holds now (after a literal or a store).
    fn prove_inv(&mut self, st: &St, extra: &[String], o: &Term, sp: Span) {
        let fs = match o.k {
            S::Obj(si) => {
                let heap = st.heap.clone();
                self.struct_inv(si, &o.s, &heap)
            }
            S::Val(_) => self.val_inv(o),
            _ => return,
        };
        let (S::Obj(si) | S::Val(si)) = o.k else { return };
        let Some(fs) = fs else { return };
        let name = self.p.structs[si].name.clone();
        for (goal, _, txt) in fs {
            self.obl(st, extra, goal, sp, format!("invariant {txt} of {name} may fail here"));
        }
    }
    /// Every heap is new: something may have stored to any field.
    fn havoc_heaps(&mut self, st: &mut St) {
        let keys: Vec<(usize, usize)> = st.heap.keys().copied().collect();
        for k in keys {
            let sort = self.field_sort(k.0, k.1).unwrap();
            let h = self.konst(&format!("(Array Int {sort})"));
            st.heap.insert(k, h);
        }
        self.assume_invs(st);
    }

    fn konst(&mut self, sort: &str) -> String {
        let n = format!("v{}", self.n);
        self.n += 1;
        self.decls.push(format!("(declare-const {n} {sort})"));
        n
    }
    /// A new value of sort k, in the range of `ty` if it has one. A new array is not yet tied to others (`link`).
    fn fresh(&mut self, k: S, ty: Option<&Ty>) -> Term {
        if k == S::Str {
            return t("", S::Str);
        }
        if let S::Sum(ei) = k {
            let tag = self.konst("Int");
            self.defs.push(format!("(and (<= 0 {tag}) (< {tag} {}))", self.p.enums[ei].variants.len()));
            let parts = self.part_tys(ei).iter().map(|x| {
                let k = self.sort(x).unwrap();
                self.fresh(k, Some(x))
            }).collect();
            return Term { parts, ..t(tag, k) };
        }
        if let S::Val(si) = k {
            let parts = self.p.structs[si].tys.clone().iter().map(|x| {
                let k = self.sort(x).unwrap();
                self.fresh(k, Some(x))
            }).collect();
            return Term { parts, ..t("", k) };
        }
        if k.arr() {
            let (id, seq, len) = (self.konst("Int"), self.konst(k.smt()), self.konst("Int"));
            self.defs.push(format!("(and (<= 0 {len}) (<= {len} {}))", i32::MAX));
            let has = if let S::Map(_) = k { self.konst("(Array Int Bool)") } else { String::new() };
            return Term { s: id, k, seq, len, has, parts: vec![] };
        }
        let n = self.konst(k.smt());
        if let Some((lo, hi)) = ty.and_then(range) {
            self.defs.push(format!("(and (<= {} {n}) (<= {n} {}))", num(lo), num(hi)));
        }
        if let Some(Ty::Enum(ei, _)) = ty {
            self.defs.push(format!("(and (<= 0 {n}) (< {n} {}))", self.p.enums[*ei].variants.len()));
        }
        t(n, k)
    }
    /// A constant that names `x`, so that terms stay small.
    fn name_of(&mut self, x: &str, sort: &str) -> String {
        if !x.starts_with('(') {
            return x.to_string();
        }
        let v = self.konst(sort);
        self.defs.push(format!("(= {v} {x})"));
        v
    }
    fn name(&mut self, x: Term) -> Term {
        match x.k {
            S::Str => x,
            S::ArrI | S::ArrB | S::Map(_) => {
                let s = self.name_of(&x.s, "Int");
                let seq = self.name_of(&x.seq, x.k.smt());
                let len = self.name_of(&x.len, "Int");
                let has = self.name_of(&x.has, "(Array Int Bool)");
                Term { s, k: x.k, seq, len, has, parts: vec![] }
            }
            S::Sum(_) => {
                let s = self.name_of(&x.s, "Int");
                let parts = x.parts.into_iter().map(|p| self.name(p)).collect();
                Term { parts, ..t(s, x.k) }
            }
            S::Val(_) => {
                let parts = x.parts.into_iter().map(|p| self.name(p)).collect();
                Term { parts, ..t("", x.k) }
            }
            _ => {
                let s = self.name_of(&x.s, x.k.smt());
                t(s, x.k)
            }
        }
    }
    fn obl(&mut self, st: &St, extra: &[String], goal: String, sp: Span, msg: String) {
        let mut pc = st.pc.clone();
        pc.extend(extra.iter().cloned());
        self.obls.push(Obl { pc: and(&pc), goal, sp, msg });
    }

    /// Arrays known in `st` and at the call.
    fn arrays(&self, st: &St) -> Vec<Term> {
        st.env.values().chain(self.entry.values()).filter(|x| x.k.arr()).cloned().collect()
    }
    /// `a` may be any array that exists: if it is one of them, it has the same items.
    fn link(&mut self, st: &mut St, a: &Term) {
        for b in self.arrays(st) {
            if b.k == a.k && b.s != a.s {
                let has = if let S::Map(_) = a.k { format!(" (= {} {})", a.has, b.has) } else { String::new() };
                st.pc.push(format!("(=> (= {} {}) (and (= {} {}) (= {} {}){has}))", a.s, b.s, a.seq, b.seq, a.len, b.len));
            }
        }
    }
    /// `a` is a new array, none of those that exist.
    fn apart(&mut self, st: &mut St, a: &Term) {
        for b in self.arrays(st) {
            if b.s != a.s {
                st.pc.push(format!("(not (= {} {}))", a.s, b.s));
            }
        }
    }
    /// The array or map with identity `id` now has these items, length and keys (`has`, of a map), under every
    /// name that may be it.
    fn mutate(&mut self, st: &mut St, id: &str, k: S, seq: String, len: String, has: String) {
        let (seq, len, has) = (self.name_of(&seq, k.smt()), self.name_of(&len, "Int"), self.name_of(&has, "(Array Int Bool)"));
        let ids: Vec<usize> = st.env.iter().filter(|(_, x)| x.k == k).map(|(i, _)| *i).collect();
        for i in ids {
            let x = st.env[&i].clone();
            let y = if x.s == id {
                Term { seq: seq.clone(), len: len.clone(), has: has.clone(), ..x }
            } else {
                let c = format!("(= {} {id})", x.s);
                let s2 = self.name_of(&format!("(ite {c} {seq} {})", x.seq), k.smt());
                let l2 = self.name_of(&format!("(ite {c} {len} {})", x.len), "Int");
                let h2 = if has.is_empty() { has.clone() } else { self.name_of(&format!("(ite {c} {has} {})", x.has), "(Array Int Bool)") };
                Term { seq: s2, len: l2, has: h2, ..x }
            };
            st.env.insert(i, y);
        }
    }

    /// A clause as written: names by `get`, names in `old(x)` by `old`.
    fn clause(&mut self, e: &Expr, get: Get, old: Get) -> Option<Term> {
        Some(match &e.k {
            EK::Int(v) => t(num(*v), S::Int),
            EK::Bool(b) => t(b.to_string(), S::Bool),
            EK::Var(n, _) => match get(n).or_else(|| self.gnow.get(n).cloned()) {
                Some(x) if x.k != S::Str => x,
                _ => return self.unsupported(e.sp, &format!("the name `{n}` in a clause")),
            },
            EK::Neg(a) => {
                let a = self.clause(a, get, old)?;
                t(format!("(- {})", a.s), S::Int)
            }
            EK::Not(a) => {
                let a = self.clause(a, get, old)?;
                t(format!("(not {})", a.s), S::Bool)
            }
            EK::Field(x, f, ..) => {
                // an enum value: Color.Red
                if let EK::Var(n, _) = &x.k {
                    if get(n).is_none() {
                        if let Some(en) = self.p.enums.iter().find(|en| en.name == *n) {
                            match en.variants.iter().position(|v| v.name == *f) {
                                Some(i) => return Some(t(i.to_string(), S::Int)),
                                None => return self.unsupported(e.sp, "this value"),
                            }
                        }
                    }
                }
                let o = self.clause(x, get, old)?;
                if let S::Val(si) = o.k {
                    let Some(fi) = self.p.structs[si].fields.iter().position(|x| x.0 == *f) else { return self.unsupported(e.sp, "this field") };
                    return Some(o.parts[fi].clone());
                }
                let S::Obj(si) = o.k else { return self.unsupported(e.sp, "this field") };
                let Some(fi) = self.p.structs[si].fields.iter().position(|x| x.0 == *f) else { return self.unsupported(e.sp, "this field") };
                let (Some(_), Some(h)) = (self.field_sort(si, fi), self.cur.get(&(si, fi)).cloned()) else { return self.unsupported(e.sp, "this field") };
                t(format!("(select {h} {})", o.s), if self.p.structs[si].tys[fi] == Ty::Bool { S::Bool } else { S::Int })
            }
            EK::Index(a, i) => {
                let (a, i) = (self.clause(a, get, old)?, self.clause(i, get, old)?);
                if !a.k.arr() || a.k.item() == S::Str {
                    return self.unsupported(e.sp, "this index");
                }
                t(format!("(select {} {})", a.seq, i.s), a.k.item())
            }
            EK::Bin(op, a, b) => {
                let (a, b) = (self.clause(a, get, old)?, self.clause(b, get, old)?);
                bin(*op, &a, &b).or_else(|| self.unsupported(e.sp, "this operator"))?
            }
            EK::Call(n, _, args, _) => match (n.as_str(), args.len()) {
                ("old", 1) => {
                    let now = std::mem::replace(&mut self.cur, self.was.clone());
                    let gnow = std::mem::replace(&mut self.gnow, self.gwas.clone());
                    let r = self.clause(&args[0], old, old);
                    self.cur = now;
                    self.gnow = gnow;
                    return r;
                }
                ("len", 1) => {
                    let a = self.clause(&args[0], get, old)?;
                    if !a.k.arr() {
                        return self.unsupported(e.sp, "`len` of this value");
                    }
                    t(a.len, S::Int)
                }
                ("has", 2) => {
                    let (m, k) = (self.clause(&args[0], get, old)?, self.clause(&args[1], get, old)?);
                    if !matches!(m.k, S::Map(_)) {
                        return self.unsupported(e.sp, "`has` of this value");
                    }
                    t(format!("(select {} {})", m.has, k.s), S::Bool)
                }
                ("abs", 1) => {
                    let a = self.clause(&args[0], get, old)?;
                    t(format!("(ite (< {0} 0) (- {0}) {0})", a.s), S::Int)
                }
                ("min" | "max", 2) => {
                    let (a, b) = (self.clause(&args[0], get, old)?, self.clause(&args[1], get, old)?);
                    let c = if n == "min" { "<=" } else { ">=" };
                    t(format!("(ite ({c} {0} {1}) {0} {1})", a.s, b.s), S::Int)
                }
                // forall i in a..b: c, exists i in a..b: c
                ("all" | "any", 2) => {
                    let EK::Call(r, _, ab, _) = &args[0].k else { return self.unsupported(e.sp, "this `all`") };
                    let EK::Fun(ps, body) = &args[1].k else { return self.unsupported(e.sp, "this `all`") };
                    if r != "range" || ab.len() != 2 || ps.len() != 1 {
                        return self.unsupported(e.sp, "`all` or `any` other than of `range(a, b)`");
                    }
                    let (lo, hi) = (self.clause(&ab[0], get, old)?, self.clause(&ab[1], get, old)?);
                    let q = format!("q{}", self.n);
                    self.n += 1;
                    let i = ps[0].0.clone();
                    let qt = t(q.clone(), S::Int);
                    let g2 = |m: &str| if m == i { Some(qt.clone()) } else { get(m) };
                    let o2 = |m: &str| if m == i { Some(qt.clone()) } else { old(m) };
                    let c = self.clause(body, &g2, &o2)?;
                    let within = format!("(and (<= {} {q}) (< {q} {}))", lo.s, hi.s);
                    if n == "all" {
                        t(format!("(forall (({q} Int)) (=> {within} {}))", c.s), S::Bool)
                    } else {
                        t(format!("(exists (({q} Int)) (and {within} {}))", c.s), S::Bool)
                    }
                }
                _ => return self.unsupported(e.sp, &format!("`{n}` in a clause")),
            },
            _ => return self.unsupported(e.sp, "this expression in a clause"),
        })
    }

    fn specs(&self, kind: u8, on: Span) -> Vec<&'a Clause> {
        self.p.specs.iter().filter(|c| c.kind == kind && c.on.s == on.s && c.on.e == on.e).collect()
    }
    fn loop_specs(&self, kind: u8, at: usize) -> Vec<&'a Clause> {
        self.p.specs.iter().filter(|c| c.kind == kind && c.on.s == at).collect()
    }

    /// An index that must be in range.
    fn inside(&mut self, st: &St, extra: &[String], a: &Term, i: &Term, sp: Span) {
        let m = format!("`{}` may be out of range", text(self.src, sp));
        self.obl(st, extra, format!("(and (<= 0 {1}) (< {1} {0}))", a.len, i.s), sp, m);
    }
    /// Reading item i of a, of type ty.
    fn item(&mut self, st: &mut St, a: &Term, i: &str, ty: &Ty) -> Term {
        let v = self.name(t(format!("(select {} {i})", a.seq), a.k.item()));
        self.ranged(&mut st.pc, &v, ty);
        v
    }
    /// A new array, apart from all others.
    fn new_array(&mut self, st: &mut St, k: S, seq: String, len: String) -> Term {
        self.new_ref(st, Term { seq, len, ..t("", k) })
    }
    /// A new array or map with the contents of x, apart from all others.
    fn new_ref(&mut self, st: &mut St, x: Term) -> Term {
        let id = self.konst("Int");
        let a = self.name(Term { s: id, ..x });
        self.apart(st, &a);
        a
    }
    /// The value of key `key` of map m, of type ty.
    fn map_read(&mut self, st: &mut St, m: &Term, key: &str, ty: &Ty, or: Option<&Term>) -> Option<Term> {
        if m.k.item() == S::Str {
            return Some(t("", S::Str));
        }
        let k = self.sort(ty)?;
        let x = format!("(select {} {key})", m.seq);
        let x = match or {
            Some(d) => format!("(ite (select {} {key}) {x} {})", m.has, d.s),
            None => x,
        };
        let v = self.name(t(x, k));
        self.ranged(&mut st.pc, &v, ty);
        self.assume_objs(st, &v);
        Some(v)
    }

    /// An expression of the body. Obligations hold under the path condition of `st` and `extra`.
    fn ex(&mut self, st: &mut St, extra: &[String], e: &Expr) -> Option<Term> {
        let r = match &e.k {
            EK::Int(v) => t(num(*v), S::Int),
            EK::Bool(b) => t(b.to_string(), S::Bool),
            EK::Str(_) => t("", S::Str),
            EK::Widen(a) => return self.ex(st, extra, a),
            EK::Var(_, id) => match st.env.get(id) {
                Some(x) => x.clone(),
                None => return self.unsupported(e.sp, "this name"),
            },
            EK::Not(a) => {
                let a = self.ex(st, extra, a)?;
                t(format!("(not {})", a.s), S::Bool)
            }
            EK::Neg(a) => {
                let a = self.ex(st, extra, a)?;
                let r = t(format!("(- {})", a.s), S::Int);
                self.fits(st, extra, &r, &e.ty, e.sp);
                r
            }
            EK::Bin(op @ (Op::And | Op::Or), a, b) => {
                let a = self.ex(st, extra, a)?;
                let mut more = extra.to_vec();
                more.push(if *op == Op::And { a.s.clone() } else { format!("(not {})", a.s) });
                let b = self.ex(st, &more, b)?;
                bin(*op, &a, &b).unwrap()
            }
            EK::Bin(op, a, b) => {
                let (x, y) = (self.ex(st, extra, a)?, self.ex(st, extra, b)?);
                if x.k == S::Str || y.k == S::Str {
                    if *op == Op::Add && e.ty == Ty::Str {
                        return Some(t("", S::Str));
                    }
                    return self.unsupported(e.sp, "comparing str");
                }
                if x.k.arr() || y.k.arr() {
                    return self.unsupported(e.sp, "comparing arrays");
                }
                if matches!(op, Op::Div | Op::Rem) {
                    let m = format!("`{}` may divide by zero", text(self.src, e.sp));
                    self.obl(st, extra, format!("(not (= {} 0))", y.s), e.sp, m);
                }
                let r = bin(*op, &x, &y).or_else(|| self.unsupported(e.sp, "this operator"))?;
                if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                    self.fits(st, extra, &r, &e.ty, e.sp);
                }
                r
            }
            EK::Field(..) if global(e).is_some() => match st.env.get(&(GLOBAL + global(e).unwrap())) {
                Some(x) => x.clone(),
                None => return self.unsupported(e.sp, "this global"),
            },
            EK::Field(x, _, _, fi) => {
                let o = self.ex(st, extra, x)?;
                if let S::Val(_) = o.k {
                    return Some(o.parts[*fi].clone());
                }
                let S::Obj(si) = o.k else { return self.unsupported(e.sp, "this field") };
                if self.field_sort(si, *fi).is_none() {
                    return self.unsupported(e.sp, "a field of this type");
                }
                return self.read(st, si, *fi, &o.s).or_else(|| self.unsupported(e.sp, "this field"));
            }
            EK::Struct(_, inits) if matches!(self.sort(&e.ty), Some(S::Val(_))) => {
                let Some(S::Val(si)) = self.sort(&e.ty) else { unreachable!() };
                let mut parts: Vec<Option<Term>> = vec![None; self.p.structs[si].tys.len()];
                for it in inits {
                    parts[it.idx] = Some(self.ex(st, extra, &it.val)?);
                }
                let tys = self.p.structs[si].tys.clone();
                let parts = parts.into_iter().zip(&tys).map(|(x, ty)| x.unwrap_or_else(|| {
                    let k = self.sort(ty).unwrap();
                    self.fresh(k, Some(ty))
                })).collect();
                let v = self.name(Term { parts, ..t("", S::Val(si)) });
                self.prove_inv(st, extra, &v, e.sp);
                v
            }
            EK::Struct(_, inits) => {
                let Some(S::Obj(si)) = self.sort(&e.ty) else { return self.unsupported(e.sp, "this struct") };
                let mut vals = vec![];
                for it in inits {
                    if self.field_sort(si, it.idx).is_none() {
                        return self.unsupported(it.sp, "a field of this type");
                    }
                    vals.push((it.idx, self.ex(st, extra, &it.val)?));
                }
                let id = self.konst("Int");
                let o = t(id.clone(), S::Obj(si));
                for x in st.env.values().chain(self.entry.values()).flat_map(flat) {
                    if x.k == o.k {
                        st.pc.push(format!("(not (= {id} {}))", x.s));
                    }
                }
                for (fi, v) in vals {
                    let h = st.heap[&(si, fi)].clone();
                    let h2 = self.name_of(&format!("(store {h} {id} {})", v.s), &format!("(Array Int {})", self.field_sort(si, fi).unwrap()));
                    st.heap.insert((si, fi), h2);
                }
                self.prove_inv(st, extra, &o, e.sp);
                o
            }
            EK::Variant(_, vi, vals) if vals.is_empty() && self.sort(&e.ty) == Some(S::Int) => t(vi.to_string(), S::Int),
            EK::Variant(en, vi, vals) if self.sort(&e.ty) == Some(S::Sum(*en)) => {
                let mut got = vec![];
                for v in vals {
                    got.push(self.ex(st, extra, v)?);
                }
                let at = self.part(*en, *vi, 0);
                let mut parts = vec![];
                for (i, ty) in self.part_tys(*en).iter().enumerate() {
                    parts.push(if i >= at && i < at + got.len() { got[i - at].clone() } else { self.dummy(ty) });
                }
                Term { parts, ..t(vi.to_string(), S::Sum(*en)) }
            }
            EK::Match(m) => {
                let before = (st.env.clone(), st.heap.clone());
                let mut x = st.clone();
                x.pc.extend(extra.iter().cloned());
                self.arms(&mut x, m, true);
                let v = x.env.remove(&ARM);
                if self.bad.is_some() {
                    return None;
                }
                let live = x.live;
                if extra.is_empty() {
                    *st = x;
                } else {
                    // under `&&` or `||` the arms may only give a value or leave the function
                    if x.live && (x.heap != before.1 || before.0.iter().any(|(id, v)| x.env.get(id) != Some(v))) {
                        return self.unsupported(e.sp, "a `match`, `?` or `??` that changes values after `&&` or `||`");
                    }
                    let fact = format!("(=> {} {})", and(extra), and(&x.pc));
                    st.pc.push(fact);
                }
                match v {
                    Some(v) if live => v,
                    _ if live => return self.unsupported(e.sp, "this `match`"),
                    // no arm goes on: the value is never used
                    _ if !extra.is_empty() => {
                        let Some(k) = self.sort(&e.ty) else { return self.unsupported(e.sp, "this `match`") };
                        self.fresh(k, Some(&e.ty))
                    }
                    _ => return None,
                }
            }
            EK::Index(a, i) => {
                let (x, y) = (self.ex(st, extra, a)?, self.ex(st, extra, i)?);
                if let S::Map(_) = x.k {
                    let m = format!("`{}` may read a key that is not in the map", text(self.src, e.sp));
                    self.obl(st, extra, format!("(select {} {})", x.has, y.s), e.sp, m);
                    return self.map_read(st, &x, &y.s, &e.ty, None).or_else(|| self.unsupported(e.sp, "a value of this map"));
                }
                if !x.k.arr() {
                    return self.unsupported(e.sp, "this index");
                }
                self.inside(st, extra, &x, &y, e.sp);
                self.item(st, &x, &y.s, &e.ty)
            }
            EK::Map(kvs) => {
                let Some(k @ S::Map(_)) = self.sort(&e.ty) else { return self.unsupported(e.sp, "a map of these keys or values") };
                let mut has = "((as const (Array Int Bool)) false)".to_string();
                let mut seq = self.konst(k.smt());
                let mut len = "0".to_string();
                for (a, b) in kvs {
                    let (key, v) = (self.ex(st, extra, a)?, self.ex(st, extra, b)?);
                    len = self.name_of(&format!("(ite (select {has} {0}) {len} (+ {len} 1))", key.s), "Int");
                    if k.item() != S::Str {
                        seq = self.name_of(&format!("(store {seq} {} {})", key.s, v.s), k.smt());
                    }
                    has = self.name_of(&format!("(store {has} {} true)", key.s), "(Array Int Bool)");
                }
                self.new_ref(st, Term { seq, len, has, ..t("", k) })
            }
            EK::Array(items) => {
                let Some(k) = self.sort(&e.ty) else { return self.unsupported(e.sp, "an array of these items") };
                let seq = self.konst(k.smt());
                for (i, it) in items.iter().enumerate() {
                    let v = self.ex(st, extra, it)?;
                    st.pc.push(format!("(= (select {seq} {i}) {})", v.s));
                }
                self.new_array(st, k, seq, items.len().to_string())
            }
            EK::Call(n, _, args, callee) => match callee {
                Callee::Builtin(B::Line) => return self.ex(st, extra, &args[1]),
                Callee::Builtin(B::CallLine) => self.fresh(S::Int, Some(&Ty::Long)),
                Callee::Builtin(B::Abs) => {
                    let a = self.ex(st, extra, &args[0])?;
                    let r = t(format!("(ite (< {0} 0) (- {0}) {0})", a.s), S::Int);
                    self.fits(st, extra, &r, &e.ty, e.sp);
                    r
                }
                Callee::Builtin(b @ (B::Min | B::Max)) => {
                    let (a, c) = (self.ex(st, extra, &args[0])?, self.ex(st, extra, &args[1])?);
                    let o = if *b == B::Min { "<=" } else { ">=" };
                    t(format!("(ite ({o} {0} {1}) {0} {1})", a.s, c.s), S::Int)
                }
                Callee::Builtin(B::Str | B::Print) => {
                    let a = self.ex(st, extra, &args[0])?;
                    if a.k.arr() && matches!(callee, Callee::Builtin(B::Str)) {
                        return self.unsupported(e.sp, "`str` of an array");
                    }
                    t("", S::Str)
                }
                Callee::Builtin(B::Len) => {
                    let a = self.ex(st, extra, &args[0])?;
                    if !a.k.arr() {
                        return self.unsupported(e.sp, "`len` of this value");
                    }
                    t(a.len, S::Int)
                }
                Callee::Builtin(B::Push) => {
                    let (a, v) = (self.ex(st, extra, &args[0])?, self.ex(st, extra, &args[1])?);
                    let m = format!("`{}` may make the array longer than the int range", text(self.src, e.sp));
                    self.obl(st, extra, format!("(< {} {})", a.len, i32::MAX), e.sp, m);
                    let (seq, len) = (format!("(store {} {} {})", a.seq, a.len, v.s), format!("(+ {} 1)", a.len));
                    self.mutate(st, &a.s, a.k, seq, len, String::new());
                    t("", S::Str)
                }
                Callee::Builtin(B::Pop) => {
                    let a = self.ex(st, extra, &args[0])?;
                    let m = format!("`{}` may take from an empty array", text(self.src, e.sp));
                    self.obl(st, extra, format!("(< 0 {})", a.len), e.sp, m);
                    let last = format!("(- {} 1)", a.len);
                    let v = self.item(st, &a, &last, &e.ty);
                    self.mutate(st, &a.s, a.k, a.seq.clone(), last, String::new());
                    v
                }
                Callee::Builtin(B::Array) => {
                    let (n, v) = (self.ex(st, extra, &args[0])?, self.ex(st, extra, &args[1])?);
                    let Some(k) = self.sort(&e.ty).filter(|k| k.arr()) else { return self.unsupported(e.sp, "an array of these items") };
                    let m = format!("`{}` may have a length below 0", text(self.src, e.sp));
                    self.obl(st, extra, format!("(<= 0 {})", n.s), e.sp, m);
                    let seq = format!("((as const {}) {})", k.smt(), v.s);
                    self.new_array(st, k, seq, n.s)
                }
                Callee::Builtin(B::Copy) => {
                    let a = self.ex(st, extra, &args[0])?;
                    if !a.k.arr() {
                        return self.unsupported(e.sp, "`copy` of this value");
                    }
                    self.new_ref(st, a)
                }
                Callee::Builtin(b @ (B::Has | B::Get | B::Remove | B::Keys)) if matches!(self.sort(&args[0].ty), Some(S::Map(_))) => {
                    let m = self.ex(st, extra, &args[0])?;
                    if *b == B::Keys {
                        let ks = self.fresh(S::ArrI, None);
                        let q = format!("q{}", self.n);
                        self.n += 1;
                        st.pc.push(format!("(= {} {})", ks.len, m.len));
                        st.pc.push(format!("(forall (({q} Int)) (=> (and (<= 0 {q}) (< {q} {})) (select {} (select {} {q}))))", m.len, m.has, ks.seq));
                        return Some(self.new_ref(st, ks));
                    }
                    let key = self.ex(st, extra, &args[1])?;
                    match b {
                        B::Has => t(format!("(select {} {})", m.has, key.s), S::Bool),
                        B::Get => {
                            let d = self.ex(st, extra, &args[2])?;
                            return self.map_read(st, &m, &key.s, &e.ty, Some(&d)).or_else(|| self.unsupported(e.sp, "a value of this map"));
                        }
                        _ => {
                            let has = format!("(store {} {} false)", m.has, key.s);
                            let len = format!("(ite (select {0} {1}) (- {2} 1) {2})", m.has, key.s, m.len);
                            self.mutate(st, &m.s, m.k, m.seq.clone(), len, has);
                            t("", S::Str)
                        }
                    }
                }
                Callee::Builtin(B::Range) => {
                    let (a, b) = (self.ex(st, extra, &args[0])?, self.ex(st, extra, &args[1])?);
                    let seq = format!("(lambda ((x Int)) (+ {} x))", a.s);
                    let len = format!("(ite (< {0} {1}) (- {1} {0}) 0)", a.s, b.s);
                    self.new_array(st, S::ArrI, seq, len)
                }
                // the check of an invariant made by src/contracts.rs: proved where the value is made or stored
                Callee::User(i) if self.p.funcs[*i].name.ends_with("'inv") && args.len() == 1 => return self.ex(st, extra, &args[0]),
                Callee::User(i) => return self.call(st, extra, *i, args, e),
                _ => return self.unsupported(e.sp, &format!("`{n}`")),
            },
            _ => return self.unsupported(e.sp, "this expression"),
        };
        Some(r)
    }

    /// `r` stays in the range of its type.
    fn fits(&mut self, st: &St, extra: &[String], r: &Term, ty: &Ty, sp: Span) {
        let Some((lo, hi)) = range(ty) else { return };
        let name = if *ty == Ty::Int { "int" } else { "long" };
        let m = format!("`{}` may leave the {name} range", text(self.src, sp));
        self.obl(st, extra, format!("(and (<= {0} {1}) (<= {1} {2}))", num(lo), r.s, num(hi)), sp, m);
    }

    fn call(&mut self, st: &mut St, extra: &[String], i: usize, args: &[Expr], e: &Expr) -> Option<Term> {
        let g = &self.p.funcs[i];
        let mut vals = HashMap::new();
        let mut terms = vec![];
        for (k, a) in args.iter().enumerate() {
            let v = self.ex(st, extra, a)?;
            let v = self.name(v);
            if let Some(pn) = g.params.get(k) {
                vals.insert(pn.0.clone(), v.clone());
            }
            terms.push(v);
        }
        let get = |n: &str| vals.get(n).cloned();
        let pre = st.heap.clone();
        self.cur = pre.clone();
        self.was = pre.clone();
        let gpre = self.gnames(st);
        self.gnow = gpre.clone();
        self.gwas = gpre.clone();
        for c in self.specs(REQUIRES, g.sp) {
            let goal = self.clause(&c.e, &get, &get)?;
            let m = format!("requires {} of {} may fail here", text(self.src, c.e.sp), g.name);
            self.obl(st, extra, goal.s, e.sp, m);
        }
        // recursion goes down
        if i == self.fi {
            let entry = self.entry.clone();
            let at = |n: &str| entry.get(n).cloned();
            for c in self.specs(DECREASES, g.sp) {
                let before = self.clause(&c.e, &at, &at)?;
                let now = self.clause(&c.e, &get, &get)?;
                let m = format!("decreases {} of {} may not go down in this call", text(self.src, c.e.sp), g.name);
                self.obl(st, extra, format!("(and (<= 0 {}) (< {} {}))", before.s, now.s, before.s), e.sp, m);
            }
        }
        // fields that the function may store to are new after the call
        if touches(&g.body) {
            self.havoc_heaps(st);
        }
        // and globals that it may change
        let fx = &self.fx[i];
        let gs: Vec<usize> = st.env.keys().copied().filter(|id| *id >= GLOBAL && *id < ARM && (fx.all || fx.changed.contains(&(id - GLOBAL)))).collect();
        for id in gs {
            let old = st.env[&id].clone();
            let ty = self.ty_of(id);
            if old.k.arr() {
                // its array may have changed, and it may be another one now
                let x = self.fresh(old.k, None);
                self.mutate(st, &old.s, old.k, x.seq, x.len, x.has);
                let y = self.fresh(old.k, None);
                self.link(st, &y);
                st.env.insert(id, y);
            } else {
                let y = self.fresh(old.k, Some(&ty));
                self.assume_objs(st, &y);
                st.env.insert(id, y);
            }
        }
        // arrays that the function may change are new after the call
        let mut after = vals.clone();
        for (k, (a, v)) in args.iter().zip(&terms).enumerate() {
            if !v.k.arr() || !changes(&g.body, k) {
                continue;
            }
            let x = self.fresh(v.k, None);
            self.mutate(st, &v.s, v.k, x.seq, x.len, x.has);
            if let (EK::Var(_, id), Some(pn)) = (&a.k, g.params.get(k)) {
                if let Some(now) = st.env.get(id) {
                    after.insert(pn.0.clone(), now.clone());
                }
            }
        }
        let k = self.sort(&g.ret_ty);
        let r = match k {
            Some(k) if k.arr() => {
                let r = self.fresh(k, None);
                self.link(st, &r);
                r
            }
            Some(k) => {
                let r = self.fresh(k, Some(&g.ret_ty));
                self.assume_objs(st, &r);
                r
            }
            None if g.ret_ty == Ty::Void => t("", S::Str),
            None => return self.unsupported(e.sp, &format!("a result of type {:?}", g.ret_ty)),
        };
        let when = self.when(Some(&r), Self::optional(g), &mut after);
        let get = |n: &str| after.get(n).cloned();
        let old = |n: &str| vals.get(n).cloned();
        self.cur = st.heap.clone();
        self.was = pre;
        self.gnow = self.gnames(st);
        self.gwas = gpre;
        for c in self.specs(ENSURES, g.sp) {
            let fact = self.clause(&c.e, &get, &old)?;
            st.pc.push(match &when {
                Some(w) => format!("(=> {w} {})", fact.s),
                None => fact.s,
            });
        }
        Some(r)
    }

    fn block(&mut self, st: &mut St, b: &[Stmt]) {
        let depth = self.names.len();
        for s in b {
            if !st.live || self.bad.is_some() {
                break;
            }
            self.stmt(st, s);
        }
        self.names.truncate(depth);
    }

    fn stmt(&mut self, st: &mut St, s: &Stmt) {
        match &s.k {
            SK::Let(n, _, _, _, _, v, id) => {
                let ty = &self.f.locals[*id];
                if self.sort(ty).is_none() {
                    self.unsupported(s.sp, &format!("a value of type {ty:?}"));
                    return;
                }
                let Some(x) = self.value(st, v) else { return };
                let x = self.name(x);
                st.env.insert(*id, x);
                self.names.push((n.clone(), *id));
            }
            SK::Assign(lhs, op, v) => match &lhs.k {
                _ if global(lhs).is_some() => {
                    let id = GLOBAL + global(lhs).unwrap();
                    let Some(mut x) = self.value(st, v) else { return };
                    if let Some(op) = op {
                        let Some(old) = st.env.get(&id).cloned() else {
                            self.unsupported(lhs.sp, "this global");
                            return;
                        };
                        let Some(r) = self.compound(st, *op, &old, &x, &lhs.ty, s.sp) else { return };
                        x = r;
                    }
                    if !st.env.contains_key(&id) {
                        self.unsupported(lhs.sp, "this global");
                        return;
                    }
                    let x = self.name(x);
                    st.env.insert(id, x);
                }
                EK::Var(_, id) => {
                    let Some(mut x) = self.value(st, v) else { return };
                    if let Some(op) = op {
                        let Some(old) = st.env.get(id).cloned() else { return };
                        let Some(r) = self.compound(st, *op, &old, &x, &lhs.ty, s.sp) else { return };
                        x = r;
                    }
                    let x = self.name(x);
                    st.env.insert(*id, x);
                }
                EK::Index(a, i) => {
                    let (Some(arr), Some(i)) = (self.ex(st, &[], a), self.ex(st, &[], i)) else { return };
                    if let S::Map(_) = arr.k {
                        // `m[k] op= v` reads m[k] first; `m[k] = v` looks for the key after v
                        let old = match op {
                            Some(_) => {
                                let m = format!("`{}` may read a key that is not in the map", text(self.src, lhs.sp));
                                self.obl(st, &[], format!("(select {} {})", arr.has, i.s), lhs.sp, m);
                                match self.map_read(st, &arr, &i.s, &lhs.ty, None) {
                                    Some(x) => Some(x),
                                    None => return,
                                }
                            }
                            None => None,
                        };
                        let Some(mut x) = self.ex(st, &[], v) else { return };
                        if let (Some(op), Some(old)) = (op, old) {
                            let Some(r) = self.compound(st, *op, &old, &x, &lhs.ty, s.sp) else { return };
                            x = r;
                        }
                        // the map as it is now, which v may have changed
                        let m = match &a.k {
                            EK::Var(_, id) => st.env.get(id).filter(|m| m.s == arr.s).cloned().unwrap_or(arr),
                            _ => arr,
                        };
                        let seq = if m.k.item() == S::Str { m.seq.clone() } else { format!("(store {} {} {})", m.seq, i.s, x.s) };
                        let len = format!("(ite (select {0} {1}) {2} (+ {2} 1))", m.has, i.s, m.len);
                        let has = format!("(store {} {} true)", m.has, i.s);
                        self.mutate(st, &m.s, m.k, seq, len, has);
                        return;
                    }
                    if !arr.k.arr() {
                        self.unsupported(lhs.sp, "a store to this item");
                        return;
                    }
                    self.inside(st, &[], &arr, &i, lhs.sp);
                    let Some(mut x) = self.ex(st, &[], v) else { return };
                    if let Some(op) = op {
                        let old = self.item(st, &arr, &i.s, &lhs.ty);
                        let Some(r) = self.compound(st, *op, &old, &x, &lhs.ty, s.sp) else { return };
                        x = r;
                    }
                    let seq = format!("(store {} {} {})", arr.seq, i.s, x.s);
                    self.mutate(st, &arr.s, arr.k, seq, arr.len.clone(), String::new());
                }
                EK::Field(o, ..) if matches!(self.sort(&o.ty), Some(S::Val(_))) => self.store_val(st, lhs, *op, v, s.sp),
                EK::Field(o, _, _, fi) => {
                    let Some(obj) = self.ex(st, &[], o) else { return };
                    let S::Obj(si) = obj.k else {
                        self.unsupported(lhs.sp, "a store to a field of a value struct");
                        return;
                    };
                    let Some(fs) = self.field_sort(si, *fi) else {
                        self.unsupported(lhs.sp, "a store to a field of this type");
                        return;
                    };
                    let Some(mut x) = self.ex(st, &[], v) else { return };
                    if let Some(op) = op {
                        let Some(old) = self.read(st, si, *fi, &obj.s) else { return };
                        let Some(r) = self.compound(st, *op, &old, &x, &lhs.ty, s.sp) else { return };
                        x = r;
                    }
                    let h = st.heap[&(si, *fi)].clone();
                    let h2 = self.name_of(&format!("(store {h} {} {})", obj.s, x.s), &format!("(Array Int {fs})"));
                    st.heap.insert((si, *fi), h2);
                    self.prove_inv(st, &[], &obj, s.sp);
                }
                _ => {
                    self.unsupported(lhs.sp, "this store");
                }
            },
            SK::Expr(e) => {
                self.ex(st, &[], e);
            }
            SK::Assert(e) => {
                let Some(c) = self.ex(st, &[], e) else { return };
                let m = format!("assert {} may fail", text(self.src, e.sp));
                self.obl(st, &[], c.s.clone(), e.sp, m);
                st.pc.push(c.s);
            }
            SK::If(c, a, b) => {
                // a check made by src/contracts.rs: the proof is about the clause itself
                if matches!(a.first(), Some(Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, _, Callee::Builtin(B::Contract)), .. }), .. })) {
                    return;
                }
                let Some(c) = self.ex(st, &[], c) else { return };
                let mut x = st.with(c.s.clone());
                self.block(&mut x, a);
                let mut y = st.with(format!("(not {})", c.s));
                self.block(&mut y, b);
                *st = self.join(vec![x, y]);
            }
            SK::While(c, body) => self.while_loop(st, s.sp, c, body),
            SK::For(n, _, a, b, body, id) => {
                let (Some(lo), Some(hi)) = (self.ex(st, &[], a), self.ex(st, &[], b)) else { return };
                self.counted(st, s.sp, Some(n), lo, hi, body, *id, None);
            }
            SK::Each(n, _, xs, body, id) => {
                let Some(a) = self.ex(st, &[], xs) else { return };
                if !matches!(a.k, S::ArrI | S::ArrB) {
                    self.unsupported(s.sp, "`for x in` a str or a map");
                    return;
                }
                // arrays of the same kind may be the one the loop reads
                let mut ch = vec![];
                mutated(body, &mut ch);
                let same = ch.iter().any(|c| st.env.get(&c.0).is_none_or(|x| x.k == a.k));
                let mut passes = false;
                each_expr(body, &mut |e| {
                    if let EK::Call(_, _, args, Callee::User(_)) = &e.k {
                        passes |= args.iter().any(|x| x.ty == xs.ty);
                    }
                });
                if same || passes {
                    self.unsupported(s.sp, "`for x in items` whose body changes or passes on arrays");
                    return;
                }
                self.names.push((n.clone(), *id));
                let item = item_ty(&xs.ty);
                self.counted(st, s.sp, None, t("0", S::Int), t(a.len.clone(), S::Int), body, *id, Some((a, item)));
                self.names.pop();
            }
            SK::Return(v) => {
                let r = match v {
                    Some(v) => match self.value(st, v) {
                        Some(r) => Some(r),
                        None => return,
                    },
                    None => None,
                };
                self.ensures(st, r, s.sp);
                st.live = false;
            }
            SK::Break | SK::Continue => {
                let Some(l) = self.loops.last_mut() else { return };
                if matches!(s.k, SK::Break) { l.breaks.push(st.clone()) } else { l.conts.push(st.clone()) }
                st.live = false;
            }
            SK::Match(m) => {
                self.arms(st, m, false);
            }
            SK::Conc(_) => {
                self.unsupported(s.sp, "parallel code");
            }
        }
    }

    /// `x.f = v` or `x.f.g op= v` for a variable x that holds a value struct: x gets a new value.
    fn store_val(&mut self, st: &mut St, lhs: &Expr, op: Option<Op>, v: &Expr, sp: Span) {
        let mut path = vec![];
        let mut at = lhs;
        while let EK::Field(o, _, _, fi) = &at.k {
            if global(at).is_some() || !matches!(self.sort(&o.ty), Some(S::Val(_))) {
                break;
            }
            path.push(*fi);
            at = o;
        }
        path.reverse();
        let Some(id) = place(at) else {
            self.unsupported(lhs.sp, "a store to a value struct that is not a variable");
            return;
        };
        let Some(root) = st.env.get(&id).cloned() else { return };
        let Some(mut x) = self.ex(st, &[], v) else { return };
        let get = |mut r: &Term, p: &[usize]| {
            for &i in p {
                r = &r.parts[i];
            }
            r.clone()
        };
        if let Some(op) = op {
            let old = get(&root, &path);
            let Some(r) = self.compound(st, op, &old, &x, &lhs.ty, sp) else { return };
            x = r;
        }
        fn set(r: &Term, p: &[usize], x: Term) -> Term {
            let Some((&i, rest)) = p.split_first() else { return x };
            let mut r = r.clone();
            r.parts[i] = set(&r.parts[i], rest, x);
            r
        }
        let new = self.name(set(&root, &path, x));
        st.env.insert(id, new.clone());
        for k in (0..path.len()).rev() {
            self.prove_inv(st, &[], &get(&new, &path[..k]), sp);
        }
    }

    /// The value of a `let`, an assignment or a `return`, which may be a `match`.
    fn value(&mut self, st: &mut St, e: &Expr) -> Option<Term> {
        self.ex(st, &[], e)
    }
    /// The arms of a match on an int or an enum, also `T?` and `T!`; with `value`, each arm leaves its value at ARM.
    fn arms(&mut self, st: &mut St, m: &Match, value: bool) {
        let Some(on) = self.ex(st, &[], &m.on) else { return };
        if on.k != S::Int && !matches!(on.k, S::Sum(_)) {
            self.unsupported(m.on.sp, "a `match` on this value");
            return;
        }
        let on = self.name(on);
        let mut taken: Vec<String> = vec![];
        let mut outs = vec![];
        for a in &m.arms {
            if a.keys.iter().any(|k| matches!(k, Key::Str(_))) || !a.binds.is_empty() && (a.keys.len() != 1 || a.rest) {
                self.unsupported(a.sp, "this arm");
                return;
            }
            // the values of the variant, by the names of the pattern
            let mut bound = vec![];
            if let (S::Sum(ei), [Key::Int(v)]) = (on.k, a.keys.as_slice()) {
                let names = match a.pats.as_slice() {
                    [Pat { k: PK::Name(_, _, _, Some(ns)), .. }] if ns.iter().all(|n| n.0 != "..") => ns.clone(),
                    _ => vec![],
                };
                for &(pos, id) in &a.binds {
                    let x = on.parts[self.part(ei, *v as usize, pos)].clone();
                    let n = names.get(pos).map(|n| n.0.clone()).filter(|n| n != "_" && n != "..");
                    bound.push((id, x, n));
                }
            }
            let c = if a.rest {
                "true".to_string()
            } else {
                let ks: Vec<String> = a.keys.iter().map(|k| match k { Key::Int(v) => format!("(= {} {})", on.s, num(*v as i128)), Key::Str(_) => unreachable!() }).collect();
                if ks.len() == 1 { ks[0].clone() } else { format!("(or {})", ks.join(" ")) }
            };
            let mut x = st.clone();
            for t in &taken {
                x.pc.push(format!("(not {t})"));
            }
            x.pc.push(c.clone());
            let depth = self.names.len();
            for (id, v, n) in bound {
                x.env.insert(id, v);
                if let Some(n) = n {
                    self.names.push((n, id));
                }
            }
            self.block(&mut x, &a.body);
            if value && x.live {
                match &a.value {
                    Some(v) => {
                        if let Some(r) = self.ex(&mut x, &[], v) {
                            x.env.insert(ARM, r);
                        }
                    }
                    None => x.live = false,
                }
            }
            self.names.truncate(depth);
            outs.push(x);
            taken.push(c);
            if a.rest {
                break;
            }
        }
        *st = self.join(outs);
    }

    /// `old op= x`
    fn compound(&mut self, st: &St, op: Op, old: &Term, x: &Term, ty: &Ty, sp: Span) -> Option<Term> {
        if matches!(op, Op::Div | Op::Rem) {
            let m = format!("`{}` may divide by zero", text(self.src, sp));
            self.obl(st, &[], format!("(not (= {} 0))", x.s), sp, m);
        }
        let Some(r) = bin(op, old, x) else { return self.unsupported(sp, "this operator") };
        if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
            self.fits(st, &[], &r, ty, sp);
        }
        Some(r)
    }

    /// `result` among `names`; for a `T?` or `T!` result (`optional`) it is the value, and what is given back is
    /// the condition that there is one.
    fn when(&self, r: Option<&Term>, optional: bool, names: &mut HashMap<String, Term>) -> Option<String> {
        let r = r?;
        match r.k {
            S::Sum(ei) if optional => {
                if !self.p.enums[ei].variants[0].tys.is_empty() {
                    names.insert("result".into(), r.parts[0].clone());
                }
                Some(format!("(= {} 0)", r.s))
            }
            _ => {
                names.insert("result".into(), r.clone());
                None
            }
        }
    }
    fn ensures(&mut self, st: &St, r: Option<Term>, sp: Span) {
        self.clock(st);
        // parameters as they are now (arrays may have changed), as the check at run time reads them
        let mut names = self.entry.clone();
        for (i, (n, ..)) in self.f.params.iter().enumerate() {
            if let Some(x) = st.env.get(&i) {
                names.insert(n.clone(), x.clone());
            }
        }
        // of a `T?` or `T!`: only when there is a value, which is `result`
        let when = self.when(r.as_ref(), Self::optional(self.f), &mut names);
        let get = |n: &str| names.get(n).cloned();
        let entry = self.entry.clone();
        let old = |n: &str| entry.get(n).cloned();
        for c in self.specs(ENSURES, self.f.sp) {
            let Some(goal) = self.clause(&c.e, &get, &old) else { return };
            let goal = match &when {
                Some(w) => Term { s: format!("(=> {w} {})", goal.s), ..goal },
                None => goal,
            };
            let line = if sp.line > 0 { format!(" at the return on line {}", sp.line) } else { String::new() };
            let m = format!("ensures {} of {} may fail{line}", text(self.src, c.e.sp), self.f.name);
            self.obl(st, &[], goal.s, c.e.sp, m);
        }
    }

    /// The states that reach the same place, as one.
    fn join(&mut self, sts: Vec<St>) -> St {
        let mut live: Vec<St> = sts.into_iter().filter(|s| s.live).collect();
        if live.len() <= 1 {
            return live.pop().unwrap_or(St { env: HashMap::new(), heap: HashMap::new(), pc: vec!["false".into()], live: false });
        }
        let gs: Vec<String> = live.iter().map(|s| and(&s.pc)).collect();
        let g: Vec<String> = gs.into_iter().map(|x| self.name_of(&x, "Bool")).collect();
        let mut env = HashMap::new();
        let ids: Vec<usize> = live[0].env.keys().copied().filter(|k| live.iter().all(|s| s.env.contains_key(k))).collect();
        for id in ids {
            let xs: Vec<&Term> = live.iter().map(|s| &s.env[&id]).collect();
            let v = merge(&g, &xs);
            let v = self.name(v);
            env.insert(id, v);
        }
        let mut heap = HashMap::new();
        let keys: Vec<(usize, usize)> = live[0].heap.keys().copied().collect();
        for key in keys {
            let first = live[0].heap[&key].clone();
            if live.iter().all(|s| s.heap.get(&key) == Some(&first)) {
                heap.insert(key, first);
                continue;
            }
            let mut x = live.last().unwrap().heap[&key].clone();
            for k in (0..live.len() - 1).rev() {
                x = format!("(ite {} {} {x})", g[k], live[k].heap[&key]);
            }
            let sort = format!("(Array Int {})", self.field_sort(key.0, key.1).unwrap());
            heap.insert(key, self.name_of(&x, &sort));
        }
        let pc = if g.len() == 1 { g[0].clone() } else { format!("(or {})", g.join(" ")) };
        St { env, heap, pc: vec![pc], live: true }
    }

    /// The state at the head of a loop: what the body assigns or changes is forgotten.
    fn havoc(&mut self, st: &St, body: &[Stmt]) -> St {
        let mut ids = vec![];
        assigned(body, &mut ids);
        // a variable that holds a value struct is new when a field of it is stored
        let mut fs = vec![];
        stored_vals(body, &mut fs);
        ids.extend(fs.into_iter().filter(|(_, ty)| matches!(self.sort(ty), Some(S::Val(_)))).map(|x| x.0));
        let mut h = st.clone();
        for id in ids {
            if let Some(old) = h.env.get(&id).cloned() {
                let v = self.fresh(old.k, Some(&self.ty_of(id)));
                if v.k.arr() {
                    self.link(&mut h, &v);
                }
                h.env.insert(id, v);
            }
        }
        let mut ch = vec![];
        mutated(body, &mut ch);
        if calls_with_arrays(body) {
            ch.extend(h.env.iter().filter(|x| x.1.k.arr()).map(|x| (*x.0, true)));
        }
        // each array once: its length is kept when only items are stored
        let mut done: Vec<usize> = vec![];
        for &(id, _) in &ch {
            if done.contains(&id) {
                continue;
            }
            done.push(id);
            let grows = ch.iter().any(|c| c.0 == id && c.1);
            if let Some(a) = h.env.get(&id).cloned() {
                let x = self.fresh(a.k, None);
                let len = if grows { x.len } else { a.len.clone() };
                self.mutate(&mut h, &a.s, a.k, x.seq, len, x.has);
            }
        }
        if touches(body) {
            self.havoc_heaps(&mut h);
        }
        h
    }

    fn scope(&self, st: &St, bind: Option<(&str, &Term)>) -> HashMap<String, Term> {
        let mut m = HashMap::new();
        for (n, id) in &self.names {
            if let Some(x) = st.env.get(id) {
                m.insert(n.clone(), x.clone());
            }
        }
        if let Some((b, v)) = bind {
            m.insert(b.to_string(), v.clone());
        }
        m
    }

    fn invariants(&mut self, st: &St, at: usize, bind: Option<(&str, &Term)>, assume: bool, msg: &str) -> Option<Vec<String>> {
        self.clock(st);
        let mut facts = vec![];
        let m = self.scope(st, bind);
        let get = |n: &str| m.get(n).cloned();
        let entry = self.entry.clone();
        let old = |n: &str| entry.get(n).cloned();
        for c in self.loop_specs(LOOP_INV, at) {
            let x = self.clause(&c.e, &get, &old)?;
            if !assume {
                let m = format!("invariant {} {msg}", text(self.src, c.e.sp));
                self.obl(st, &[], x.s.clone(), c.e.sp, m);
            }
            facts.push(x.s);
        }
        Some(facts)
    }

    fn measure(&mut self, st: &St, at: usize) -> Option<Vec<(Term, Span, String)>> {
        self.clock(st);
        let m = self.scope(st, None);
        let get = |n: &str| m.get(n).cloned();
        let entry = self.entry.clone();
        let old = |n: &str| entry.get(n).cloned();
        let mut out = vec![];
        for c in self.loop_specs(DECREASES, at) {
            let x = self.clause(&c.e, &get, &old)?;
            out.push((self.name(x), c.e.sp, text(self.src, c.e.sp)));
        }
        Some(out)
    }

    fn while_loop(&mut self, st: &mut St, sp: Span, c: &Expr, body: &[Stmt]) {
        if self.invariants(st, sp.s, None, false, "may be false when the loop starts").is_none() {
            return;
        }
        let mut h = self.havoc(st, body);
        let Some(inv) = self.invariants(&h, sp.s, None, true, "") else { return };
        h.pc.extend(inv);
        let Some(c) = self.ex(&mut h, &[], c) else { return };
        let mut b = h.with(c.s.clone());
        let Some(before) = self.measure(&b, sp.s) else { return };
        for (d, dsp, txt) in &before {
            self.obl(&b, &[], format!("(<= 0 {})", d.s), *dsp, format!("decreases {txt} may be below 0 in a round"));
        }
        self.loops.push(Loop { breaks: vec![], conts: vec![] });
        self.block(&mut b, body);
        let l = self.loops.pop().unwrap();
        let mut ends = l.conts;
        ends.push(b);
        for e in ends.iter().filter(|e| e.live) {
            self.invariants(e, sp.s, None, false, "may not hold after a round of the loop");
            if let Some(after) = self.measure(e, sp.s) {
                for ((d0, dsp, txt), (d1, ..)) in before.iter().zip(after) {
                    self.obl(e, &[], format!("(< {} {})", d1.s, d0.s), *dsp, format!("decreases {txt} may not go down in a round"));
                }
            }
        }
        let mut out = l.breaks;
        out.push(h.with(format!("(not {})", c.s)));
        *st = self.join(out);
    }

    /// `for i in lo..hi` (n is the name of i), or `for x in items` (`each`: the array and the type of its items).
    #[allow(clippy::too_many_arguments)]
    fn counted(&mut self, st: &mut St, sp: Span, n: Option<&str>, lo: Term, hi: Term, body: &[Stmt], id: usize, each: Option<(Term, Ty)>) {
        let (lo, hi) = (self.name(lo), self.name(hi));
        if self.invariants(st, sp.s, n.map(|n| (n, &lo)), false, "may be false when the loop starts").is_none() {
            return;
        }
        let mut h = self.havoc(st, body);
        let k = self.fresh(S::Int, None);
        h.pc.push(format!("(or (and (<= {0} {1}) (<= {1} {2})) (= {1} {0}))", lo.s, k.s, hi.s));
        let Some(inv) = self.invariants(&h, sp.s, n.map(|n| (n, &k)), true, "") else { return };
        h.pc.extend(inv);
        let c = format!("(< {} {})", k.s, hi.s);
        let mut bs = h.with(c.clone());
        let v = match &each {
            Some((a, ty)) => self.item(&mut bs, a, &k.s, ty),
            None => k.clone(),
        };
        bs.env.insert(id, v);
        if let Some(n) = n {
            self.names.push((n.to_string(), id));
        }
        self.loops.push(Loop { breaks: vec![], conts: vec![] });
        self.block(&mut bs, body);
        let l = self.loops.pop().unwrap();
        if n.is_some() {
            self.names.pop();
        }
        let next = t(format!("(+ {} 1)", k.s), S::Int);
        let mut ends = l.conts;
        ends.push(bs);
        for e in ends.iter().filter(|e| e.live) {
            self.invariants(e, sp.s, n.map(|n| (n, &next)), false, "may not hold after a round of the loop");
        }
        let mut out = l.breaks;
        out.push(h.with(format!("(not {c})")));
        *st = self.join(out);
    }

    fn run(&mut self) -> St {
        let f = self.f;
        let mut st = St { env: HashMap::new(), heap: HashMap::new(), pc: vec![], live: true };
        let mut gone = None;
        each_expr(&f.body, &mut |e| {
            if gone.is_none() && self.gone.contains(&e.ty) {
                gone = Some(e.sp);
            }
        });
        if let Some(sp) = gone.or_else(|| f.locals.iter().any(|t| self.gone.contains(t)).then_some(f.sp)) {
            self.unsupported(sp, "a value of a type that the program deletes somewhere (spec/delete.md)");
            return st;
        }
        // a heap for each field of each struct that the function may see
        let mut structs: Vec<usize> = vec![];
        for x in &f.locals {
            self.structs_in(x, &mut structs);
        }
        let mut tys = vec![];
        each_expr(&f.body, &mut |e| tys.push(e.ty.clone()));
        for x in &tys {
            self.structs_in(x, &mut structs);
        }
        structs.sort();
        structs.dedup();
        for si in structs {
            for fi in 0..self.p.structs[si].fields.len() {
                if let Some(sort) = self.field_sort(si, fi) {
                    let h = self.konst(&format!("(Array Int {sort})"));
                    st.heap.insert((si, fi), h);
                }
            }
        }
        self.heap0 = st.heap.clone();
        self.cur = st.heap.clone();
        self.was = st.heap.clone();
        for (i, (n, _, _)) in f.params.iter().enumerate() {
            let ty = f.locals[i].clone();
            let Some(k) = self.sort(&ty) else {
                self.unsupported(f.params[i].1, &format!("a parameter of type {ty:?}"));
                return st;
            };
            let v = match k {
                S::Str => t("", S::Str),
                S::ArrI | S::ArrB | S::Map(_) => {
                    let v = self.fresh(k, None);
                    self.link(&mut st, &v);
                    self.params.push((format!("len({n})"), v.len.clone()));
                    v
                }
                S::Obj(si) => {
                    let v = self.fresh(k, None);
                    for (fi, fl) in self.p.structs[si].fields.iter().enumerate() {
                        if let Some(h) = st.heap.get(&(si, fi)) {
                            self.params.push((format!("{n}.{}", fl.0), format!("(select {h} {})", v.s)));
                            self.ranged(&mut st.pc, &t(format!("(select {h} {})", v.s), S::Int), &self.p.structs[si].tys[fi].clone());
                        }
                    }
                    let heap = st.heap.clone();
                    if let Some(fs) = self.struct_inv(si, &v.s, &heap) {
                        st.pc.extend(fs.into_iter().map(|f| f.0));
                    }
                    v
                }
                S::Sum(_) | S::Val(_) => {
                    let v = self.fresh(k, Some(&ty));
                    self.assume_objs(&mut st, &v);
                    // the numbers of a value struct, for counterexamples
                    let mut todo = vec![(n.clone(), v.clone())];
                    while let Some((name, x)) = todo.pop() {
                        if let S::Val(si) = x.k {
                            for (f, p) in self.p.structs[si].fields.iter().zip(&x.parts).rev() {
                                todo.push((format!("{name}.{}", f.0), p.clone()));
                            }
                        } else if x.k == S::Int && name != *n {
                            self.params.push((name, x.s));
                        }
                    }
                    v
                }
                _ => {
                    let v = self.fresh(k, Some(&ty));
                    self.params.push((n.clone(), v.s.clone()));
                    v
                }
            };
            st.env.insert(i, v.clone());
            self.entry.insert(n.clone(), v);
            self.names.push((n.clone(), i));
        }
        if f.ret_ty != Ty::Void && self.sort(&f.ret_ty).is_none() {
            self.unsupported(f.sp, &format!("a result of type {:?}", f.ret_ty));
            return st;
        }
        // globals that it or what it calls may use: any value of their type
        let mut direct = vec![];
        each_expr(&f.body, &mut |e| {
            if let Some(g) = global(e) {
                direct.push((g, e.sp));
            }
        });
        let fx = self.fx[self.fi].clone();
        let all: Vec<usize> = if fx.all { (0..self.p.globals.len()).collect() } else { fx.used.clone() };
        for g in all {
            let id = GLOBAL + g;
            let ty = self.ty_of(id);
            let name = self.p.globals[g].name.clone();
            let Some(k) = self.sort(&ty) else {
                // one of a type this version does not know is left out, unless the function itself uses it
                if let Some((_, sp)) = direct.iter().find(|d| d.0 == g) {
                    self.unsupported(*sp, &format!("the global `{name}` of type {ty:?}"));
                    return st;
                }
                continue;
            };
            let v = self.fresh(k, Some(&ty));
            if k.arr() {
                self.link(&mut st, &v);
            }
            self.assume_objs(&mut st, &v);
            if k == S::Int {
                self.params.push((name.clone(), v.s.clone()));
            }
            st.env.insert(id, v.clone());
            self.gentry.insert(name, v);
        }
        self.gnow = self.gentry.clone();
        self.gwas = self.gentry.clone();
        let entry = self.entry.clone();
        let get = |n: &str| entry.get(n).cloned();
        for c in self.specs(REQUIRES, f.sp) {
            let Some(x) = self.clause(&c.e, &get, &get) else { return st };
            st.pc.push(x.s);
        }
        self.block(&mut st, &f.body);
        if st.live && f.ret_ty == Ty::Void {
            self.ensures(&st.clone(), None, f.sp);
        }
        st
    }

    fn script(&self) -> String {
        let mut o = String::from("(set-option :produce-models true)\n");
        o += &format!("(set-option :timeout {TIMEOUT})\n");
        o += "(define-fun tdiv ((a Int) (b Int)) Int (ite (>= a 0) (ite (> b 0) (div a b) (- (div a (- b)))) (ite (> b 0) (- (div (- a) b)) (div (- a) (- b)))))\n";
        for d in &self.decls {
            o += d;
            o.push('\n');
        }
        for d in &self.defs {
            o += &format!("(assert {d})\n");
        }
        let values: Vec<&str> = self.params.iter().map(|p| p.1.as_str()).collect();
        for (i, ob) in self.obls.iter().enumerate() {
            o += &format!("(echo \"@{i}\")\n(push)\n(assert {})\n(assert (not {}))\n(check-sat)\n", ob.pc, ob.goal);
            if !values.is_empty() {
                o += &format!("(get-value ({}))\n", values.join(" "));
            }
            o += "(pop)\n";
        }
        o
    }
}

/// Local ids that `b` assigns.
fn assigned(b: &[Stmt], out: &mut Vec<usize>) {
    each_stmt(b, &mut |s| {
        if let Some(id) = match &s.k { SK::Assign(l, ..) => place(l), _ => None } {
            out.push(id)
        }
    });
}

/// Variables whose fields `b` stores to, with their types: `x.f = v`, `x.f.g += v`.
fn stored_vals(b: &[Stmt], out: &mut Vec<(usize, Ty)>) {
    each_stmt(b, &mut |s| {
        if let SK::Assign(l @ Expr { k: EK::Field(..), .. }, ..) = &s.k {
            let mut at = l;
            while let (EK::Field(o, ..), None) = (&at.k, global(at)) {
                at = o;
            }
            if let Some(id) = place(at).filter(|_| !std::ptr::eq(at, l)) {
                out.push((id, at.ty.clone()));
            }
        }
    });
}

/// Every statement of `b`, in blocks, loops and arms, also of a `match` in an expression.
fn each_stmt(b: &[Stmt], f: &mut dyn FnMut(&Stmt)) {
    for s in b {
        f(s);
        match &s.k {
            SK::If(_, x, y) => {
                each_stmt(x, f);
                each_stmt(y, f);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(_, _, _, x, _) => each_stmt(x, f),
            SK::Match(m) => m.arms.iter().for_each(|a| each_stmt(&a.body, f)),
            SK::Let(.., v, _) | SK::Expr(v) | SK::Return(Some(v)) | SK::Assign(_, _, v) | SK::Assert(v) => {
                let mut arms: Vec<&Vec<Stmt>> = vec![];
                walk(v, &mut |e| {
                    if let EK::Match(m) = &e.k {
                        arms.extend(m.arms.iter().map(|a| &a.body));
                    }
                });
                // a match in an arm of one is found twice, which does no harm
                for a in arms {
                    each_stmt(a, f);
                }
            }
            _ => {}
        }
    }
}

/// `e` and every expression in it, also in the arms of a `match`.
fn walk<'e>(e: &'e Expr, f: &mut dyn FnMut(&'e Expr)) {
    f(e);
    match &e.k {
        EK::Widen(a) | EK::Neg(a) | EK::Not(a) | EK::Inv(a) | EK::Field(a, ..) | EK::Fun(_, a) | EK::Cap(a, _) | EK::Generic(_, a) => walk(a, f),
        EK::Bin(_, a, b) | EK::Index(a, b) => {
            walk(a, f);
            walk(b, f);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Fmt(a) | EK::Variant(_, _, a) | EK::Closure(_, a) => a.iter().for_each(|x| walk(x, f)),
        EK::CallFn(c, a) => {
            walk(c, f);
            a.iter().for_each(|x| walk(x, f));
        }
        EK::Struct(_, fs) => fs.iter().for_each(|x| walk(&x.val, f)),
        EK::Map(kv) => kv.iter().for_each(|(k, v)| {
            walk(k, f);
            walk(v, f)
        }),
        EK::Match(m) => {
            walk(&m.on, f);
            for a in &m.arms {
                each_expr(&a.body, f);
                if let Some(v) = &a.value {
                    walk(v, f);
                }
            }
        }
        _ => {}
    }
}

/// Every expression of `b`, the left sides of assignments too.
fn each_expr<'e>(b: &'e [Stmt], f: &mut dyn FnMut(&'e Expr)) {
    let ex = walk;
    for s in b {
        match &s.k {
            SK::Let(.., v, _) | SK::Expr(v) | SK::Assert(v) | SK::Return(Some(v)) => ex(v, f),
            SK::Assign(l, _, v) => {
                ex(l, f);
                ex(v, f);
            }
            SK::If(c, a, b) => {
                ex(c, f);
                each_expr(a, f);
                each_expr(b, f);
            }
            SK::While(c, b) => {
                ex(c, f);
                each_expr(b, f);
            }
            SK::For(_, _, a, c, b, _) => {
                ex(a, f);
                ex(c, f);
                each_expr(b, f);
            }
            SK::Each(_, _, a, b, _) => {
                ex(a, f);
                each_expr(b, f);
            }
            SK::Match(m) => {
                ex(&m.on, f);
                for a in &m.arms {
                    each_expr(&a.body, f);
                    if let Some(v) = &a.value {
                        ex(v, f);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Local ids of arrays that `b` changes in place: stores to items, push, pop and the like; with true when the
/// length may change too.
fn mutated(b: &[Stmt], out: &mut Vec<(usize, bool)>) {
    each_stmt(b, &mut |s| {
        if let SK::Assign(Expr { k: EK::Index(a, _), .. }, ..) = &s.k {
            if let Some(id) = place(a) {
                // a store to a map may add a key
                out.push((id, matches!(a.ty, Ty::Map(..))));
            }
        }
    });
    each_expr(b, &mut |e| {
        if let EK::Call(_, _, a, Callee::Builtin(op @ (B::Push | B::Pop | B::Insert | B::Remove | B::Sort | B::SortBy | B::Reverse))) = &e.k {
            if let Some(id) = a.first().and_then(place) {
                out.push((id, matches!(op, B::Push | B::Pop | B::Insert | B::Remove)));
            }
        }
    });
}

/// Does `b` call a function of the program with an array?
fn calls_with_arrays(b: &[Stmt]) -> bool {
    let mut yes = false;
    each_expr(b, &mut |e| {
        if let EK::Call(_, _, a, Callee::User(_)) = &e.k {
            yes |= a.iter().any(|x| matches!(x.ty, Ty::Arr(_) | Ty::Map(..)));
        }
    });
    yes
}

/// May a function with body `b` change its parameter number k (an array)?
fn changes(b: &[Stmt], k: usize) -> bool {
    let mut ids = vec![];
    mutated(b, &mut ids);
    if ids.iter().any(|x| x.0 == k) {
        return true;
    }
    // passed on, or given another name: as if it changed
    let mut yes = false;
    each_expr(b, &mut |e| match &e.k {
        EK::Call(_, _, a, Callee::User(_)) | EK::CallFn(_, a) => yes |= a.iter().any(|x| matches!(x.k, EK::Var(_, id) if id == k)),
        _ => {}
    });
    for s in b {
        if let SK::Let(.., v, _) | SK::Assign(_, _, v) = &s.k {
            yes |= matches!(v.k, EK::Var(_, id) if id == k);
        }
    }
    yes
}

/// May a function with body `b` store to a field of a struct, or call one that may?
fn touches(b: &[Stmt]) -> bool {
    let mut yes = false;
    each_stmt(b, &mut |s| yes |= matches!(&s.k, SK::Assign(Expr { k: EK::Field(..), .. }, ..) | SK::Conc(_)));
    each_expr(b, &mut |e| yes |= matches!(&e.k, EK::Call(n, _, _, Callee::User(_)) if !n.ends_with("'inv")) || matches!(e.k, EK::CallFn(..)));
    yes
}

/// One value of those of several states: of xs[k] when g[k] holds and none before it does.
fn merge(g: &[String], xs: &[&Term]) -> Term {
    let first = xs[0];
    if first.k == S::Str || xs.iter().all(|x| *x == first) {
        return first.clone();
    }
    let pick = |get: &dyn Fn(&Term) -> String| {
        let mut x = get(xs[xs.len() - 1]);
        for k in (0..xs.len() - 1).rev() {
            x = format!("(ite {} {} {x})", g[k], get(xs[k]));
        }
        x
    };
    let mut v = t(if matches!(first.k, S::Val(_)) { String::new() } else { pick(&|x| x.s.clone()) }, first.k);
    if first.k.arr() {
        v.seq = pick(&|x| x.seq.clone());
        v.len = pick(&|x| x.len.clone());
    }
    if let S::Map(_) = first.k {
        v.has = pick(&|x| x.has.clone());
    }
    if let S::Sum(_) | S::Val(_) = first.k {
        v.parts = (0..first.parts.len()).map(|i| merge(g, &xs.iter().map(|x| &x.parts[i]).collect::<Vec<_>>())).collect();
    }
    v
}

fn bin(op: Op, a: &Term, b: &Term) -> Option<Term> {
    if matches!(a.k, S::Sum(_) | S::Val(_)) || matches!(b.k, S::Sum(_) | S::Val(_)) {
        return None;
    }
    let o = match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => return Some(t(format!("(tdiv {} {})", a.s, b.s), S::Int)),
        Op::Rem => return Some(t(format!("(- {0} (* {1} (tdiv {0} {1})))", a.s, b.s), S::Int)),
        Op::Eq => return Some(t(format!("(= {} {})", a.s, b.s), S::Bool)),
        Op::Ne => return Some(t(format!("(not (= {} {}))", a.s, b.s), S::Bool)),
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::And => "and",
        Op::Or => "or",
        _ => return None,
    };
    if a.k.arr() || b.k.arr() {
        return None;
    }
    let k = if op.is_cmp() || matches!(op, Op::And | Op::Or) { S::Bool } else { S::Int };
    Some(t(format!("({o} {} {})", a.s, b.s), k))
}

/// The solver: FLEDGE_Z3, else `z3` in PATH.
fn solver() -> String {
    std::env::var("FLEDGE_Z3").unwrap_or_else(|_| "z3".into())
}

/// Results of the script: per obligation, "sat", "unsat" or "unknown", and the values of a model.
fn solve(script: &str) -> Result<Vec<(String, String)>, String> {
    let mut c = Command::new(solver()).args(["-in", "-smt2"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    c.stdin.take().unwrap().write_all(script.as_bytes()).map_err(|e| e.to_string())?;
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&out.stdout);
    let mut res: Vec<(String, String)> = vec![];
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with('@') {
            res.push((String::new(), String::new()));
        } else if let Some(r) = res.last_mut() {
            if matches!(l, "sat" | "unsat" | "unknown") {
                r.0 = l.into();
            } else if l.starts_with("((") || !r.1.is_empty() && !l.starts_with("(error") {
                // a model may take several lines
                r.1.push_str(l);
                r.1.push(' ');
            }
        }
    }
    Ok(res)
}

/// `((v0 5) (v1 (- 3)))` with the names of the parameters: `n = 5, m = -3`.
fn example(model: &str, params: &[(String, String)]) -> String {
    let mut out = vec![];
    for (name, c) in params {
        let Some(at) = model.find(&format!("({c} ")) else { continue };
        let rest = &model[at + c.len() + 2..];
        let v = if let Some(r) = rest.strip_prefix("(- ") {
            format!("-{}", &r[..r.find(')').unwrap_or(r.len())])
        } else {
            rest[..rest.find(')').unwrap_or(rest.len())].to_string()
        };
        out.push(format!("{name} = {v}"));
    }
    out.join(", ")
}

/// Proves the `@verify` functions of a checked program `p`.
pub fn run(p: &Prog, src: &str) -> Vec<Diag> {
    let marked: Vec<&Attr> = p.attrs.iter().filter(|a| a.name == "verify").collect();
    if marked.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for a in &marked {
        if !a.args.is_empty() || !p.funcs.iter().any(|f| f.sp == a.on) {
            out.push(Diag::new("FDG0015", a.sp, "@verify stands before a function, without arguments: @verify fn name(...)"));
        }
    }
    let fx = effects(p);
    // as delete::mark finds them, which runs later
    let mut gone = vec![];
    for f in p.funcs.iter().filter(|f| f.ext.is_none()) {
        each_expr(&f.body, &mut |e| {
            if let EK::Call(_, _, a, Callee::Builtin(B::Delete)) = &e.k {
                if let Some(x) = a.first() {
                    gone.push(match &x.ty {
                        Ty::Enum(i, 0) => p.enums[*i].variants[0].tys.first().cloned().unwrap_or(Ty::Void),
                        t => t.clone(),
                    });
                }
            }
        });
    }
    let mut gens = vec![];
    for (fi, f) in p.funcs.iter().enumerate() {
        if f.ext.is_some() || !marked.iter().any(|a| a.on == f.sp) {
            continue;
        }
        let mut g = Gen { p, src, f, fi, decls: vec![], defs: vec![], n: 0, obls: vec![], bad: None, params: vec![], entry: HashMap::new(), names: vec![], loops: vec![], heap0: HashMap::new(), cur: HashMap::new(), was: HashMap::new(), fx: &fx, gentry: HashMap::new(), gnow: HashMap::new(), gwas: HashMap::new(), gone: &gone };
        g.run();
        if let Some(d) = g.bad.take() {
            out.push(d);
            continue;
        }
        gens.push(g);
    }
    if gens.is_empty() {
        return out;
    }
    let scripts: Vec<String> = gens.iter().map(|g| g.script()).collect();
    if std::env::var("FLEDGE_VERIFY_DUMP").is_ok() {
        for s in &scripts {
            eprintln!("{s}");
        }
    }
    // one solver per function, at most one per core at a time
    let par = std::thread::available_parallelism().map_or(4, |n| n.get()).min(scripts.len());
    let mut results: Vec<Result<Vec<(String, String)>, String>> = vec![Err("the solver failed".into()); scripts.len()];
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..par).map(|w| {
            let scripts = &scripts;
            s.spawn(move || (w..scripts.len()).step_by(par).map(|i| (i, solve(&scripts[i]))).collect::<Vec<_>>())
        }).collect();
        for h in hs {
            for (i, r) in h.join().unwrap_or_default() {
                results[i] = r;
            }
        }
    });
    let mut seen = std::collections::HashSet::new();
    // without a solver: one warning for all
    if let Some(Err(e)) = results.iter().find(|r| r.is_err()) {
        let names: Vec<&str> = gens.iter().map(|g| g.f.name.as_str()).collect();
        let a = marked.iter().find(|a| a.on == gens[0].f.sp).unwrap();
        out.push(Diag::new("FDG2112", a.sp, format!("not proved: {} (no SMT solver, {}: {e}); install z3 or set FLEDGE_Z3. Their contracts are checked when they run", names.join(", "), solver())));
        return out;
    }
    for (g, r) in gens.iter().zip(results) {
        let Ok(r) = r else { continue };
        for (i, ob) in g.obls.iter().enumerate() {
            let (res, model) = r.get(i).cloned().unwrap_or_default();
            if res == "unsat" {
                continue;
            }
            let msg = match res.as_str() {
                "sat" => {
                    let ex = example(&model, &g.params);
                    if ex.is_empty() { format!("{}: not proved", ob.msg) } else { format!("{}: not proved, for example with {ex}", ob.msg) }
                }
                "unknown" => format!("{}: not proved in time", ob.msg),
                _ => format!("{}: the solver gave no answer", ob.msg),
            };
            if seen.insert((ob.sp.s, ob.sp.e, msg.clone())) {
                out.push(Diag::new("FDG0033", ob.sp, msg));
            }
        }
    }
    out
}
