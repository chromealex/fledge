//! Indexes that are out of range in every run that gets to them (FDG0030 in spec/codes.md): `f[3]` behind
//! `if len(f) != 3 { continue }`. A light analysis for simple cases, not a prover: it knows ranges of ints and
//! longs, bounds `x <= y + c` between values and lengths, and what conditions say. It reports only what holds for
//! all values that are possible, and says nothing about the rest.
//!
//! One pass over each function. Every value is a symbol: it never changes, variables are bound to other symbols
//! instead. A symbol is `base + constant`; a base has a smallest and a largest value and bounds on other bases.
//! Conditions add bounds while their branch is walked (`trail` takes them back). Where the facts contradict each
//! other, code never runs (`dead`), and nothing in it is reported. A loop is walked once: what it changes is
//! forgotten first, except that a counter which only goes up stays above where it began.
//!
//! Rules that keep this right:
//! - `+ - *` of ints stop the program on overflow, so a result that exists is exact. A long wraps: its result is
//!   known only when the ranges show that it fits.
//! - Lengths, fields and items are read through epochs, one per item type or field (64 groups). Whatever may change
//!   one of them, also in a called function, starts a new epoch, so other names of the same data are covered. What a
//!   statement may change is forgotten before it, as backends differ in the order inside a statement.
//! - Function values and C functions of the program may change everything.
//! - In a program that starts threads nothing is known about arrays and structs: today another thread may change
//!   them in some cases. When that is a compile error (owner, 19 Dec 2026), arrays that never leave a function could
//!   count again.
//! - Nothing is known of the fields of a `value struct`: copies of it change on their own.
//! - FDG2006 is about the last round of `for i in a..b`: what is read in every round at `i + k` is past the end
//!   there when the length is at most b - 1 + k. Not when anything may end a round or the loop before its end.
//! - Copies of a generic function are reported only when all of them are wrong.
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::fast::{match_of, parts, stops};
use std::collections::HashMap;

type S = u32;
/// The base of all constants
const ZERO: S = 0;
const UNSET: S = u32::MAX;
const NONE: u32 = u32::MAX;
const BIG: i128 = 1 << 62;
const LEN_MAX: i64 = i32::MAX as i64;
/// A message leaves out larger limits: they come from the type, not from the program.
const MANY: i64 = 1 << 30;
const INT: Rg = (i32::MIN as i64, i32::MAX as i64);
/// Loops nested deeper than this are not looked into: each level scans its body once more.
const DEEP: usize = 12;

/// What code may change, as sets of hashed types and fields.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Eff {
    grow: u64,
    shrink: u64,
    field: u64,
    item: u64,
    /// may stop the program on purpose: exit, assert, a contract, `?` in main
    stops: bool,
}
const ANYTHING: Eff = Eff { grow: !0, shrink: !0, field: !0, item: !0, stops: true };
impl Eff {
    fn add(&mut self, o: Eff) {
        self.grow |= o.grow;
        self.shrink |= o.shrink;
        self.field |= o.field;
        self.item |= o.item;
        self.stops |= o.stops;
    }
    fn none(&self) -> bool {
        self.grow | self.shrink | self.field | self.item == 0
    }
}
fn bucket(x: u64) -> u64 {
    1 << (x.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58)
}
fn hash(t: &Ty) -> u64 {
    match t {
        Ty::Arr(t) => hash(t).wrapping_mul(31).wrapping_add(7),
        Ty::Map(k, v) => hash(k).wrapping_mul(37).wrapping_add(hash(v)).wrapping_mul(41).wrapping_add(11),
        Ty::Struct(i) => 1000 + 2 * *i as u64,
        Ty::Enum(i, _) => 1001 + 2 * *i as u64,
        // the same for types that are not told apart
        Ty::Fn(..) | Ty::Handle(..) | Ty::Ptr => 900,
        t => 100 + t.kind() as u64,
    }
}
/// The group of arrays with these items
fn of_type(t: &Ty) -> u64 {
    bucket(hash(t))
}
fn of_field(s: usize, f: usize) -> u64 {
    bucket((s as u64) << 20 | f as u64)
}
fn num(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Long)
}

/// How a bool was made
#[derive(Clone, Copy, Debug)]
enum Def {
    No,
    Cmp(Op, S, S),
    And(S, S),
    Or(S, S),
    Not(S),
    /// the value of an enum of two variants is this variant
    Is(S, i32),
    /// a str literal of this length
    Text(i64),
}
struct Sym {
    base: S,
    off: i64,
    // of a base
    lo: i64,
    hi: i64,
    /// a value it does not have
    not: Option<i64>,
    edges: u32,
    tag: i32,
    def: Def,
    /// the line that gave the largest value
    from: u32,
}
/// `x <= to + c`, in the list of x
struct Edge {
    to: S,
    c: i64,
    next: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum At {
    Bin(u8, bool, (S, i64), (S, i64)),
    /// array or str, epochs of shrinking and growing
    Len(S, u32, u32),
    /// the newest length since the array last shrank
    Last(S, u32),
    Field(S, usize, usize, u32),
    Item(S, (S, i64), u32),
    Value(S, usize, usize),
    Cap(i32),
    Globals,
}
/// What to put back when a branch ends
enum Undo {
    Range(S, i64, i64, u32),
    Not(S, Option<i64>),
    Edges(S, u32),
    Tag(S, i32),
    Var(usize, S),
    Memo(At, Option<S>),
    Epoch(usize, usize, u32),
    Whole(usize, u32),
}
#[derive(Default)]
struct Fx(u64);
impl std::hash::Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        b.iter().for_each(|x| self.write_u64(*x as u64));
    }
    fn write_u32(&mut self, x: u32) {
        self.write_u64(x as u64);
    }
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64);
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}
type Map<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Fx>>;

/// What a loop body changes
#[derive(Default)]
struct Scan {
    eff: Eff,
    /// variable: goes only up, only down (both false when it changes in another way)
    vars: Vec<(usize, (bool, bool))>,
    breaks: bool,
    /// a round, or the loop, may end before its end
    leaves: bool,
}
/// The loop that is walked, for FDG2006
#[derive(Clone)]
struct Round {
    /// its variable, and the end of its range
    i: S,
    end: S,
    /// this place is reached in every round
    sure: bool,
    line: usize,
    /// `+ 1` in `0..len(a)+1`: what to take away, and how much it is
    extra: Option<(usize, usize, i128)>,
}

struct Walk<'a> {
    p: &'a Prog,
    home: &'a (dyn Fn(Span) -> Option<usize> + Sync),
    eff: &'a [Eff],
    special: &'a [Special],
    /// the program starts threads
    threads: bool,
    // of the function that is walked
    f: usize,
    vars: Vec<S>,
    s: Vec<Sym>,
    edges: Vec<Edge>,
    memo: Map<At, S>,
    trail: Vec<Undo>,
    /// facts that hold once the statement is over: `x <= y + c`
    pend: Vec<(S, S, i128)>,
    /// epochs: 0 shrink, 1 grow, 2 field, 3 item; by group, and of all groups
    ep: [[u32; 64]; 4],
    whole: [u32; 4],
    tick: u32,
    kills: Eff,
    /// this place is never reached
    dead: bool,
    /// looked at a second time: report nothing
    quiet: bool,
    loops: usize,
    round: Option<Round>,
    line: u32,
    /// reads past the end in a last round
    late: Vec<Diag>,
    /// indexes that are always out of range, and places of all others
    bad: Vec<Diag>,
    good: Vec<usize>,
}

/// The indexes that are always out of range. `home`: for a place in a file of the program, not in a standard
/// module, the line before the first one of that file.
/// Then warnings: loops whose last round goes past the end (FDG2006).
pub fn out_of_range(p: &Prog, home: &(dyn Fn(Span) -> Option<usize> + Sync)) -> (Vec<Diag>, Vec<Diag>) {
    let Some(pre) = prepare(p, home) else { return (vec![], vec![]) };
    let (eff, special, threads) = (&pre.eff[..], &pre.special[..], pre.threads);
    let walk = || Walk {
        p,
        home,
        eff,
        special,
        threads,
        f: 0,
        vars: vec![],
        s: vec![],
        edges: vec![],
        memo: Map::default(),
        trail: vec![],
        pend: vec![],
        ep: [[0; 64]; 4],
        whole: [0; 4],
        tick: 0,
        kills: Eff::default(),
        dead: false,
        quiet: false,
        loops: 0,
        round: None,
        line: 0,
        late: vec![],
        bad: vec![],
        good: vec![],
    };
    // each function on its own, on all cores for a large program
    let many = pre.look.len() >= 1000;
    let all = crate::modules::parallel_with(pre.look, many, walk, |w, i| {
        w.func(i);
        let good = std::mem::take(&mut w.good);
        let mut bad = std::mem::take(&mut w.bad);
        let mut seen = vec![];
        // a clause of a contract stands at every return: all of them must fail
        bad.retain(|d| !good.contains(&d.span.s) && !seen.contains(&d.span.s) && {
            seen.push(d.span.s);
            true
        });
        (i, bad, std::mem::take(&mut w.late))
    });
    // with the place of the function: copies of a generic function have the same
    let (mut found, mut late): (Vec<(usize, Diag)>, Vec<(usize, Diag)>) = (vec![], vec![]);
    for (i, b, l) in all {
        let at = p.funcs[i].sp.s;
        found.extend(b.into_iter().map(|d| (at, d)));
        late.extend(l.into_iter().map(|d| (at, d)));
    }
    (agreed(p, &found), agreed(p, &late))
}
/// Those that all copies of a function have, each once.
fn agreed(p: &Prog, found: &[(usize, Diag)]) -> Vec<Diag> {
    let mut out: Vec<Diag> = vec![];
    for (f, d) in found {
        if out.iter().any(|x| x.span.s == d.span.s) {
            continue;
        }
        let n = found.iter().filter(|x| x.0 == *f && x.1.span.s == d.span.s).count();
        if n == p.funcs.iter().filter(|g| g.sp.s == *f && holds(&g.body, d.span)).count() {
            out.push(d.clone());
        }
    }
    out.sort_by_key(|d| d.span.s);
    out
}
enum Inner<'a> {
    E(&'a Expr),
    B(&'a [Stmt]),
}
/// What is directly inside a statement: expressions and blocks. A match that is the value of one is taken apart.
fn inner<'a>(s: &'a Stmt, f: &mut dyn FnMut(Inner<'a>)) {
    let mut whole = None;
    match &s.k {
        SK::Let(.., e, _) | SK::Return(Some(e)) => whole = Some(e),
        SK::Assign(l, _, r) => {
            f(Inner::E(l));
            whole = Some(r);
        }
        SK::Expr(e) | SK::Assert(e) => f(Inner::E(e)),
        SK::If(c, x, y) => {
            f(Inner::E(c));
            f(Inner::B(x));
            f(Inner::B(y));
        }
        SK::While(e, b) | SK::Each(_, _, e, b, _) => {
            f(Inner::E(e));
            f(Inner::B(b));
        }
        SK::For(_, _, x, y, b, _) => {
            f(Inner::E(x));
            f(Inner::E(y));
            f(Inner::B(b));
        }
        SK::Match(_) | SK::Return(None) | SK::Break | SK::Continue => {}
        // not there after conc.rs
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                f(Inner::E(a));
                f(Inner::E(b));
                f(Inner::B(body));
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| f(Inner::E(&l.e))),
            Conc::Lock { m, body, .. } => {
                f(Inner::E(m));
                f(Inner::B(body));
            }
        },
    }
    match (match_of(s), whole) {
        (Some(m), _) => {
            f(Inner::E(&m.on));
            for a in &m.arms {
                f(Inner::B(&a.body));
                a.value.iter().for_each(|e| f(Inner::E(e)));
            }
        }
        (None, Some(e)) => f(Inner::E(e)),
        _ => {}
    }
}
/// Is there an expression with this place in `b`?
fn holds(b: &[Stmt], sp: Span) -> bool {
    fn expr(e: &Expr, sp: Span) -> bool {
        let mut yes = e.sp.s == sp.s && e.sp.e == sp.e;
        if let EK::Match(m) = &e.k {
            yes |= m.arms.iter().any(|a| holds(&a.body, sp));
        }
        parts(e, &mut |x| yes = yes || expr(x, sp));
        yes
    }
    b.iter().any(|s| {
        let mut yes = false;
        inner(s, &mut |x| {
            yes = yes
                || match x {
                    Inner::E(e) => expr(e, sp),
                    Inner::B(b) => holds(b, sp),
                }
        });
        yes
    })
}

/// What a program that is only checked needs before `Files::certain` (src/modules.rs).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Needs {
    /// an index in a function of the program, or a contract: without one there is nothing to find
    pub any: bool,
    /// inline functions, which src/lift.rs makes functions of their own
    pub lift: bool,
    /// parallel code, which src/conc.rs lowers
    pub conc: bool,
}
pub fn needs(p: &Prog, home: &dyn Fn(Span) -> Option<usize>) -> Needs {
    let has = |b: u32| p.funcs.iter().any(|f| f.may(b));
    Needs {
        any: has(has::CONTRACT) || p.funcs.iter().any(|f| f.may(has::INDEX) && !f.is_test && home(f.sp).is_some()),
        lift: has(has::INLINE),
        // src/conc.rs copies functions that go to other threads, too
        conc: has(has::CONC) || p.funcs.iter().any(|f| f.ext.as_ref().is_some_and(|x| crate::conc::HANDS.contains(&x.sym.as_str()))),
    }
}

struct Pre {
    special: Vec<Special>,
    eff: Vec<Eff>,
    threads: bool,
    /// functions of the program with an index
    look: Vec<usize>,
}
/// What each function may change, with the functions it calls.
fn prepare(p: &Prog, home: &dyn Fn(Span) -> Option<usize>) -> Option<Pre> {
    #[derive(Default)]
    struct One {
        eff: Eff,
        /// in `calls`
        from: usize,
        to: usize,
        index: bool,
        threads: bool,
        /// not lowered (conc::lower): what it changes is not known
        raw: bool,
    }
    fn expr(e: &Expr, o: &mut One, calls: &mut Vec<u32>) {
        match &e.k {
            EK::Int(_) | EK::Var(..) | EK::Str(_) | EK::Float(_) | EK::Bool(_) => return,
            EK::Match(m) => m.arms.iter().for_each(|a| block(&a.body, o, calls)),
            EK::Index(l, r) => {
                o.index = true;
                expr(l, o, calls);
                return expr(r, o, calls);
            }
            // most expressions; without the closure of `parts`
            EK::Bin(_, l, r) => {
                expr(l, o, calls);
                return expr(r, o, calls);
            }
            EK::Field(x, ..) | EK::Widen(x) => return expr(x, o, calls),
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                o.eff.add(eff_builtin(*b, a));
                o.index |= *b == B::Slice;
                o.threads |= *b == B::Conc && matches!(a[0].k, EK::Int(op::SPAWN | op::PAR_FOR | op::PAR_LINES | op::JOB | op::RUN));
            }
            EK::Closure(LAMBDA, _) => o.raw = true,
            EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) | EK::Closure(f, _) => calls.push(*f as u32),
            EK::Call(..) | EK::CallFn(..) => o.eff = ANYTHING,
            _ => {}
        }
        parts(e, &mut |x| expr(x, o, calls));
    }
    fn block(b: &[Stmt], o: &mut One, calls: &mut Vec<u32>) {
        for s in b {
            match &s.k {
                SK::Assign(l, ..) => o.eff.add(eff_store(l)),
                SK::Conc(_) => o.raw = true,
                SK::Assert(_) => o.eff.stops = true,
                _ => {}
            }
            inner(s, &mut |x| match x {
                Inner::E(e) => expr(e, o, calls),
                Inner::B(b) => block(b, o, calls),
            });
        }
    }
    let special: Vec<Special> = p.funcs.iter().map(|f| special(&f.name)).collect();
    let mine = |i: usize| home(p.funcs[i].sp).is_some();
    let look: Vec<usize> = (0..p.funcs.len()).filter(|i| p.funcs[*i].may(has::INDEX) && !p.funcs[*i].is_test && mine(*i)).collect();
    if look.is_empty() {
        return None;
    }
    // C functions of standard modules store items; one that gets a function may call it
    let calls_back = |f: &Func| f.locals[..f.nparams].iter().any(|t| matches!(t, Ty::Fn(..)));
    // often a function of the program itself starts threads
    let sure = (0..p.funcs.len()).any(|i| {
        let mut o = One::default();
        p.funcs[i].may(has::CONC) && mine(i) && {
            block(&p.funcs[i].body, &mut o, &mut vec![]);
            o.threads
        }
    });
    // else that can depend on all that its functions call; the rest only on those with an index
    let conc = p.funcs.iter().any(|f| if f.ext.is_some() { calls_back(f) } else { f.may(has::CONC) });
    let roots = if conc && !sure { (0..p.funcs.len()).filter(|i| mine(*i)).collect() } else { look.clone() };
    let mut all: Vec<One> = p.funcs.iter().map(|_| One::default()).collect();
    let mut calls: Vec<u32> = vec![];
    let one = |i: usize, o: &mut One, calls: &mut Vec<u32>| {
        let f = &p.funcs[i];
        o.from = calls.len();
        if f.ext.is_some() {
            o.threads = calls_back(f);
            o.eff = if o.threads || mine(i) { ANYTHING } else { Eff { item: !0, ..Eff::default() } };
        } else {
            block(&f.body, o, calls);
            // `v[i]` of a vector is a call
            o.index |= calls[o.from..].iter().any(|f| matches!(special.get(*f as usize), Some(Special::Lanes(_))));
        }
        o.to = calls.len();
    };
    // what these functions call, called functions first, so that mostly one round is enough
    let mut order = Vec::with_capacity(roots.len());
    let mut state = vec![false; all.len()];
    let mut stack = vec![];
    for i in roots {
        if state[i] {
            continue;
        }
        state[i] = true;
        one(i, &mut all[i], &mut calls);
        stack.push((i, 0));
        while let Some((f, k)) = stack.pop() {
            match calls[all[f].from..all[f].to].get(k).map(|g| *g as usize) {
                Some(g) => {
                    stack.push((f, k + 1));
                    if state.get(g) == Some(&false) {
                        state[g] = true;
                        one(g, &mut all[g], &mut calls);
                        stack.push((g, 0));
                    }
                }
                None => order.push(f),
            }
        }
    }
    if order.iter().any(|f| all[*f].raw) {
        return None;
    }
    let look: Vec<usize> = look.into_iter().filter(|i| all[*i].index).collect();
    let threads = sure || order.iter().any(|f| all[*f].threads);
    loop {
        let mut changed = false;
        for &f in &order {
            let mut e = all[f].eff;
            for g in &calls[all[f].from..all[f].to] {
                e.add(all.get(*g as usize).map_or(ANYTHING, |o| o.eff));
            }
            changed |= e != all[f].eff;
            all[f].eff = e;
        }
        if !changed {
            break;
        }
    }
    Some(Pre { special, eff: all.iter().map(|o| o.eff).collect(), threads, look })
}
/// A function whose calls are more than that
#[derive(Clone, Copy)]
enum Special {
    No,
    /// reads or sets `v[i]` of a vector or matrix with this many (src/shader/lower.rs)
    Lanes(i64),
    /// checks the invariant of its argument and gives it back (src/contracts.rs)
    Same,
}
fn special(f: &str) -> Special {
    match f.bytes().last() {
        Some(n @ b'2'..=b'4') if f.contains("shader_at_") || f.contains("shader_put_") => Special::Lanes((n - b'0') as i64),
        Some(b'v') if f.ends_with("'inv") => Special::Same,
        _ => Special::No,
    }
}
fn eff_store(l: &Expr) -> Eff {
    match &l.k {
        EK::Field(x, _, _, i) => match x.ty {
            Ty::Struct(s) => Eff { field: of_field(s, *i), ..Eff::default() },
            _ => ANYTHING,
        },
        EK::Index(a, _) => match &a.ty {
            Ty::Arr(t) => Eff { item: of_type(t), ..Eff::default() },
            _ => Eff::default(),
        },
        _ => Eff::default(),
    }
}
fn eff_builtin(b: B, a: &[Expr]) -> Eff {
    let t = match a.first().map(|a| &a.ty) {
        Some(Ty::Arr(t)) => of_type(t),
        _ => 0,
    };
    let no = Eff::default();
    match b {
        B::Push => Eff { grow: t, ..no },
        B::Pop | B::Delete => Eff { shrink: t, ..no },
        B::Insert => Eff { grow: t, item: t, ..no },
        B::Remove => Eff { shrink: t, item: t, ..no },
        B::Sort | B::SortBy | B::Reverse => Eff { item: t, ..no },
        B::Conc => ANYTHING,
        B::Exit | B::Contract | B::Unhandled => Eff { stops: true, ..no },
        _ => no,
    }
}
/// Which way an assignment moves a variable: up, down
fn step(id: usize, l: &Expr, op: Option<Op>, r: &Expr) -> (bool, bool) {
    fn lit(e: &Expr) -> Option<i128> {
        match &e.k {
            EK::Int(k) => Some(*k),
            EK::Neg(x) => lit(x).map(|k| -k),
            _ => None,
        }
    }
    // a long may wrap
    let k = match (op, &r.k) {
        _ if l.ty != Ty::Int || r.ty != Ty::Int => None,
        (Some(Op::Add), _) => lit(r),
        (Some(Op::Sub), _) => lit(r).map(|k| -k),
        (None, EK::Bin(o @ (Op::Add | Op::Sub), a, b)) if matches!(a.k, EK::Var(_, v) if v == id) => lit(b).map(|k| if *o == Op::Add { k } else { -k }),
        _ => None,
    };
    k.map_or((false, false), |k| (k >= 0, k <= 0))
}

impl Walk<'_> {
    // what code changes

    fn eff_expr(&self, e: &Expr) -> Eff {
        let mut x = Eff::default();
        self.eff_in(e, &mut x);
        x
    }
    fn eff_in(&self, e: &Expr, x: &mut Eff) {
        if self.eff[self.f] == Eff::default() {
            return; // the function changes nothing anywhere, also in what it calls
        }
        match &e.k {
            EK::Int(_) | EK::Var(..) | EK::Str(_) | EK::Float(_) | EK::Bool(_) => return,
            EK::Bin(_, l, r) | EK::Index(l, r) => {
                self.eff_in(l, x);
                return self.eff_in(r, x);
            }
            EK::Field(y, ..) | EK::Widen(y) => return self.eff_in(y, x),
            EK::Match(m) => m.arms.iter().for_each(|a| self.eff_block(&a.body, x)),
            EK::Call(_, _, a, Callee::Builtin(b)) => x.add(eff_builtin(*b, a)),
            EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) => x.add(self.eff[*f]),
            EK::Call(..) | EK::CallFn(..) => *x = ANYTHING,
            _ => {}
        }
        parts(e, &mut |y| self.eff_in(y, x));
    }
    fn eff_block(&self, b: &[Stmt], x: &mut Eff) {
        for s in b {
            if let SK::Assign(l, ..) = &s.k {
                x.add(eff_store(l));
            }
            inner(s, &mut |y| match y {
                Inner::E(e) => self.eff_in(e, x),
                Inner::B(b) => self.eff_block(b, x),
            });
        }
    }
    fn scan(&self, b: &[Stmt], inside: bool, out: &mut Scan) {
        for s in b {
            match &s.k {
                SK::Assign(l, op, r) => {
                    out.eff.add(eff_store(l));
                    if let EK::Var(_, id) = l.k {
                        let (up, down) = step(id, l, *op, r);
                        match out.vars.iter_mut().find(|v| v.0 == id) {
                            Some((_, v)) => *v = (v.0 && up, v.1 && down),
                            None => out.vars.push((id, (up, down))),
                        }
                    }
                }
                SK::Break => {
                    out.breaks |= !inside;
                    out.leaves |= !inside;
                }
                SK::Continue => out.leaves |= !inside,
                SK::Return(_) | SK::Assert(_) => out.leaves = true,
                _ => {}
            }
            let inside = inside || matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..));
            inner(s, &mut |x| match x {
                Inner::E(e) => self.eff_in(e, &mut out.eff),
                Inner::B(b) => self.scan(b, inside, out),
            });
        }
    }

    // symbols

    fn sym(&mut self, lo: i64, hi: i64) -> S {
        let i = self.s.len() as S;
        self.s.push(Sym { base: i, off: 0, lo, hi, not: None, edges: NONE, tag: -1, def: Def::No, from: self.line });
        i
    }
    fn typed(&mut self, t: &Ty) -> S {
        let (lo, hi) = if *t == Ty::Bool { (0, 1) } else { t.rg() };
        self.sym(lo, hi)
    }
    fn truth_sym(&mut self, def: Def) -> S {
        let s = self.sym(0, 1);
        self.s[s as usize].def = def;
        s
    }
    fn shift(&mut self, base: S, off: i64) -> S {
        let i = self.sym(0, 0);
        (self.s[i as usize].base, self.s[i as usize].off) = (base, off);
        i
    }
    fn konst(&mut self, v: i64) -> S {
        self.shift(ZERO, v)
    }
    fn at(&self, s: S) -> (S, i64) {
        let x = &self.s[s as usize];
        (x.base, x.off)
    }
    fn def(&self, s: S) -> Def {
        self.s[s as usize].def
    }
    fn rg(&self, s: S) -> Rg {
        let x = &self.s[s as usize];
        if x.base == s {
            return (x.lo, x.hi);
        }
        let b = &self.s[x.base as usize];
        let c = |v: i64| (v as i128 + x.off as i128).clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        (c(b.lo), c(b.hi))
    }
    fn const_of(&self, s: S) -> Option<i64> {
        let r = self.rg(s);
        (r.0 == r.1).then_some(r.0)
    }
    /// The smallest c found with `x <= y + c`. Follows at most 32 bounds.
    fn over(&self, x: S, y: S) -> i128 {
        let ((bx, ox), (by, oy)) = (self.at(x), self.at(y));
        let more = ox as i128 - oy as i128;
        if bx == by {
            return more;
        }
        let low = self.s[by as usize].lo as i128;
        let mut best = self.s[bx as usize].hi as i128 - low;
        if self.s[bx as usize].edges == NONE {
            return best + more;
        }
        let mut todo = [(0 as S, 0i128); 16];
        todo[0] = (bx, 0);
        let (mut n, mut left) = (1, 32);
        while n > 0 {
            n -= 1;
            let (z, w) = todo[n];
            let mut e = self.s[z as usize].edges;
            while e != NONE && left > 0 {
                left -= 1;
                let Edge { to, c, next } = self.edges[e as usize];
                let w = w + c as i128;
                best = best.min(if to == by { w } else { w + self.s[to as usize].hi as i128 - low });
                if to != by && to != bx && n < todo.len() {
                    todo[n] = (to, w);
                    n += 1;
                }
                e = next;
            }
        }
        best + more
    }
    fn le(&self, x: S, y: S, c: i128) -> bool {
        self.over(x, y) <= c
    }
    fn set_range(&mut self, b: S, lo: i64, hi: i64) {
        let line = self.line;
        let x = &mut self.s[b as usize];
        let (mut l, mut h) = (x.lo.max(lo), x.hi.min(hi));
        if x.not == Some(l) && l < h {
            l += 1;
        }
        if x.not == Some(h) && l < h {
            h -= 1;
        }
        if (l, h) != (x.lo, x.hi) {
            if b == ZERO || l > h {
                self.dead = true; // what we know here cannot all be true
                return;
            }
            self.trail.push(Undo::Range(b, x.lo, x.hi, x.from));
            if h != x.hi {
                x.from = line;
            }
            (x.lo, x.hi) = (l, h);
        }
    }
    /// From here on `x <= y + c`.
    fn add_le(&mut self, x: S, y: S, c: i128) {
        let ((bx, ox), (by, oy)) = (self.at(x), self.at(y));
        let k = c + oy as i128 - ox as i128;
        // `y <= x + d` is known already, and both together need c + d >= 0
        if self.over(y, x) + c < 0 {
            self.dead = true;
            return;
        }
        if bx == by {
            return;
        }
        let clip = |v: i128| v.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        let (hi, lo) = (self.s[by as usize].hi as i128 + k, self.s[bx as usize].lo as i128 - k);
        if hi < i64::MIN as i128 || lo > i64::MAX as i128 {
            self.dead = true;
            return;
        }
        if bx != ZERO && by != ZERO && k.abs() < BIG && self.over(bx, by) > k {
            self.trail.push(Undo::Edges(bx, self.s[bx as usize].edges));
            self.edges.push(Edge { to: by, c: k as i64, next: self.s[bx as usize].edges });
            self.s[bx as usize].edges = self.edges.len() as u32 - 1;
        }
        if bx != ZERO {
            self.set_range(bx, i64::MIN, clip(hi));
        }
        if by != ZERO {
            self.set_range(by, clip(lo), i64::MAX);
        }
    }
    fn add_not(&mut self, s: S, v: i64) {
        let (b, off) = self.at(s);
        let Some(v) = v.checked_sub(off) else { return };
        if b == ZERO {
            self.dead |= v == 0;
            return;
        }
        let x = &mut self.s[b as usize];
        self.trail.push(Undo::Not(b, x.not));
        x.not = Some(v);
        if x.lo == v && x.hi == v {
            self.dead = true;
            return;
        }
        self.set_range(b, i64::MIN, i64::MAX);
    }
    fn is_not(&self, s: S, v: i64) -> bool {
        let r = self.rg(s);
        let (b, off) = self.at(s);
        v < r.0 || v > r.1 || v.checked_sub(off).is_some_and(|v| self.s[b as usize].not == Some(v))
    }
    fn truth(&self, s: S) -> Option<bool> {
        let r = self.rg(s);
        if r.0 == r.1 {
            return Some(r.0 != 0);
        }
        match self.def(s) {
            Def::Cmp(op, x, y) => {
                let (a, b) = (self.over(x, y), self.over(y, x));
                let (lt, le, gt, ge) = (a <= -1, a <= 0, b <= -1, b <= 0);
                let pick = |yes: bool, no: bool| if yes { Some(true) } else if no { Some(false) } else { None };
                let apart = || lt || gt || self.const_of(y).is_some_and(|v| self.is_not(x, v)) || self.const_of(x).is_some_and(|v| self.is_not(y, v));
                match op {
                    Op::Lt => pick(lt, ge),
                    Op::Le => pick(le, gt),
                    Op::Gt => pick(gt, le),
                    Op::Ge => pick(ge, lt),
                    Op::Eq => pick(le && ge, apart()),
                    _ => pick(apart(), le && ge),
                }
            }
            Def::And(x, y) => match (self.truth(x), self.truth(y)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            Def::Or(x, y) => match (self.truth(x), self.truth(y)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            Def::Not(x) => self.truth(x).map(|v| !v),
            Def::Is(x, v) => Some(self.s[x as usize].tag).filter(|t| *t >= 0).map(|t| t == v),
            _ => None,
        }
    }
    /// From here on the bool `s` is `v`.
    fn assume(&mut self, s: S, v: bool) {
        if self.dead {
            return;
        }
        if self.at(s).0 == ZERO {
            self.dead |= (self.rg(s).0 != 0) != v;
            return;
        }
        self.set_range(s, v as i64, v as i64);
        match self.def(s) {
            Def::Cmp(op, x, y) => {
                let op = match (v, op) {
                    (true, op) => op,
                    (_, Op::Lt) => Op::Ge,
                    (_, Op::Ge) => Op::Lt,
                    (_, Op::Le) => Op::Gt,
                    (_, Op::Gt) => Op::Le,
                    (_, Op::Eq) => Op::Ne,
                    _ => Op::Eq,
                };
                match op {
                    Op::Lt => self.add_le(x, y, -1),
                    Op::Le => self.add_le(x, y, 0),
                    Op::Gt => self.add_le(y, x, -1),
                    Op::Ge => self.add_le(y, x, 0),
                    Op::Eq => {
                        self.add_le(x, y, 0);
                        self.add_le(y, x, 0);
                    }
                    _ => {
                        match (self.le(x, y, 0), self.le(y, x, 0)) {
                            (true, true) => self.dead = true,
                            (true, _) => self.add_le(x, y, -1),
                            (_, true) => self.add_le(y, x, -1),
                            _ => {}
                        }
                        if let Some(c) = self.const_of(y) {
                            self.add_not(x, c);
                        } else if let Some(c) = self.const_of(x) {
                            self.add_not(y, c);
                        }
                    }
                }
            }
            Def::And(x, y) | Def::Or(x, y) => {
                let and = matches!(self.def(s), Def::And(..));
                if and == v {
                    self.assume(x, v);
                    self.assume(y, v);
                } else if self.truth(x) == Some(and) {
                    self.assume(y, v);
                } else if self.truth(y) == Some(and) {
                    self.assume(x, v);
                }
            }
            Def::Not(x) => self.assume(x, !v),
            Def::Is(x, t) => self.set_tag(x, if v { t } else { 1 - t }),
            _ => {}
        }
    }
    fn set_tag(&mut self, s: S, t: i32) {
        let x = &mut self.s[s as usize];
        if x.tag != t {
            self.dead |= x.tag >= 0;
            self.trail.push(Undo::Tag(s, x.tag));
            x.tag = t;
        }
    }
    fn note(&mut self, k: At, s: S) {
        let old = self.memo.insert(k, s);
        self.trail.push(Undo::Memo(k, old));
    }
    fn bind(&mut self, id: usize, s: S) {
        self.trail.push(Undo::Var(id, self.vars[id]));
        self.vars[id] = s;
    }
    fn undo(&mut self, mark: usize) {
        while self.trail.len() > mark {
            match self.trail.pop().unwrap() {
                Undo::Range(s, lo, hi, from) => {
                    let x = &mut self.s[s as usize];
                    (x.lo, x.hi, x.from) = (lo, hi, from);
                }
                Undo::Not(s, v) => self.s[s as usize].not = v,
                Undo::Edges(s, e) => self.s[s as usize].edges = e,
                Undo::Tag(s, t) => self.s[s as usize].tag = t,
                Undo::Var(v, s) => self.vars[v] = s,
                Undo::Memo(k, Some(s)) => {
                    self.memo.insert(k, s);
                }
                Undo::Memo(k, None) => {
                    self.memo.remove(&k);
                }
                Undo::Epoch(k, b, e) => self.ep[k][b] = e,
                Undo::Whole(k, e) => self.whole[k] = e,
            }
        }
    }
    /// `b` is the set of one group
    fn epoch(&self, kind: usize, b: u64) -> u32 {
        self.ep[kind][b.trailing_zeros() as usize].max(self.whole[kind])
    }
    fn kill(&mut self, x: Eff) {
        if x.none() {
            return;
        }
        self.kills.add(x);
        for (k, mut m) in [x.shrink, x.grow, x.field, x.item].into_iter().enumerate() {
            if m == 0 {
                continue;
            }
            self.tick += 1;
            if m == !0 {
                self.trail.push(Undo::Whole(k, self.whole[k]));
                self.whole[k] = self.tick;
                continue;
            }
            while m != 0 {
                let b = m.trailing_zeros() as usize;
                m &= m - 1;
                self.trail.push(Undo::Epoch(k, b, self.ep[k][b]));
                self.ep[k][b] = self.tick;
            }
        }
    }
    /// The length of the array or str `a` of type `t`.
    fn len(&mut self, a: S, t: &Ty) -> S {
        let Ty::Arr(item) = t else {
            if let Def::Text(n) = self.def(a) {
                return self.konst(n);
            }
            let k = At::Len(a, 0, 0);
            return self.memo.get(&k).copied().unwrap_or_else(|| {
                let l = self.sym(0, LEN_MAX);
                self.note(k, l);
                l
            });
        };
        if self.threads {
            return self.sym(0, LEN_MAX);
        }
        let b = of_type(item);
        let (shrink, grow) = (self.epoch(0, b), self.epoch(1, b));
        if let Some(l) = self.memo.get(&At::Len(a, shrink, grow)) {
            return *l;
        }
        let l = self.sym(0, LEN_MAX);
        if let Some(old) = self.memo.get(&At::Last(a, shrink)).copied() {
            self.add_le(old, l, 0); // it can only have grown
        }
        self.set_len(a, t, l);
        l
    }
    /// The length of the array or str that `e` gives, whose value is `s`
    fn len_of(&mut self, e: &Expr, s: S) -> S {
        match &e.k {
            EK::Array(v) => self.konst(v.len() as i64),
            _ => self.len(s, &e.ty),
        }
    }
    fn set_len(&mut self, a: S, t: &Ty, l: S) {
        if let (Ty::Arr(item), false) = (t, self.threads) {
            let b = of_type(item);
            let (shrink, grow) = (self.epoch(0, b), self.epoch(1, b));
            self.note(At::Len(a, shrink, grow), l);
            self.note(At::Last(a, shrink), l);
        }
    }
    /// A value read from memory, the same until something may change it
    fn load(&mut self, k: Option<At>, t: &Ty) -> S {
        let Some(k) = k.filter(|_| !self.threads) else { return self.typed(t) };
        if let Some(s) = self.memo.get(&k) {
            return *s;
        }
        let s = self.typed(t);
        self.note(k, s);
        s
    }
    /// The statement is over: what its checks have shown holds from here on.
    fn commit(&mut self) {
        for k in 0..self.pend.len() {
            if !self.dead {
                let (x, y, c) = self.pend[k];
                self.add_le(x, y, c);
            }
        }
        self.pend.clear();
    }

    // numbers

    fn arith(&mut self, op: Op, t: &Ty, a: S, b: S) -> S {
        let (ra, rb) = (self.rg(a), self.rg(b));
        let int = *t == Ty::Int;
        if !matches!(op, Op::Add | Op::Sub | Op::Mul) {
            if matches!(op, Op::Div | Op::Rem) && ra.0 == ra.1 && rb.0 == rb.1 {
                let v = if op == Op::Div { ra.0.checked_div(rb.0) } else { ra.0.checked_rem(rb.0) };
                if let Some(v) = v.filter(|v| within((*v, *v), t.rg())) {
                    return self.konst(v);
                }
            }
            let key = At::Bin(op as u8, int, self.at(a), self.at(b));
            if let Some(v) = self.memo.get(&key) {
                return *v;
            }
            let fit = |r: Rg| if within(r, t.rg()) { r } else { t.rg() };
            let mut r = op_range(op, t, fit(ra), fit(rb));
            if op == Op::Div && ra.0 >= 0 && rb.0 >= 1 {
                r = (ra.0 / rb.1, ra.1 / rb.0);
            }
            let s = self.sym(r.0, r.1);
            self.note(key, s);
            if op == Op::Rem && rb.0 >= 1 {
                self.add_le(s, b, -1);
            }
            if matches!(op, Op::Div | Op::Rem | Op::Shr) && ra.0 >= 0 && rb.0 >= 0 {
                self.add_le(s, a, 0);
            }
            return s;
        }
        // exact results as 128 bits: an int stops when it does not fit, a long wraps
        let (a0, a1, b0, b1) = (ra.0 as i128, ra.1 as i128, rb.0 as i128, rb.1 as i128);
        let (mut lo, mut hi) = match op {
            Op::Add => (a0 + b0, a1 + b1),
            Op::Sub => ((a0 - b1).max(-self.over(b, a)), (a1 - b0).min(self.over(a, b))),
            _ => {
                let p = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
                (*p.iter().min().unwrap(), *p.iter().max().unwrap())
            }
        };
        if !int && (lo < i64::MIN as i128 || hi > i64::MAX as i128) {
            return self.sym(i64::MIN, i64::MAX);
        }
        (lo, hi) = (lo.max(i64::MIN as i128), hi.min(i64::MAX as i128));
        if lo > hi {
            return self.typed(t); // only where the program never comes
        }
        let s = 'made: {
            if lo == hi {
                break 'made self.konst(lo as i64);
            }
            let moved = match op {
                Op::Add if rb.0 == rb.1 => Some((a, rb.0)),
                Op::Add if ra.0 == ra.1 => Some((b, ra.0)),
                Op::Sub if rb.0 == rb.1 => rb.0.checked_neg().map(|k| (a, k)),
                Op::Mul if rb == (1, 1) => Some((a, 0)),
                Op::Mul if ra == (1, 1) => Some((b, 0)),
                _ => None,
            };
            if let Some((x, k)) = moved {
                let (base, off) = self.at(x);
                if let Some(off) = off.checked_add(k).filter(|o| (*o as i128).abs() < BIG) {
                    break 'made self.shift(base, off);
                }
            }
            let mut key = (self.at(a), self.at(b));
            if op != Op::Sub && key.1 < key.0 {
                key = (key.1, key.0);
            }
            let key = At::Bin(op as u8, int, key.0, key.1);
            if let Some(v) = self.memo.get(&key).copied() {
                break 'made v;
            }
            let s = self.sym(lo as i64, hi as i64);
            self.note(key, s);
            let small = |v: i64| v.unsigned_abs() < 1 << 40;
            match op {
                Op::Add => {
                    for (x, r) in [(a, rb), (b, ra)] {
                        if small(r.1) {
                            self.add_le(s, x, r.1 as i128);
                        }
                        if small(r.0) {
                            self.add_le(x, s, -(r.0 as i128));
                        }
                    }
                }
                Op::Sub => {
                    if small(rb.0) {
                        self.add_le(s, a, -(rb.0 as i128));
                    }
                    if small(rb.1) {
                        self.add_le(a, s, rb.1 as i128);
                    }
                }
                _ => {
                    if ra.0 >= 0 && rb.0 >= 1 {
                        self.add_le(a, s, 0);
                    }
                    if rb.0 >= 0 && ra.0 >= 1 {
                        self.add_le(b, s, 0);
                    }
                }
            }
            s
        };
        if int && !within(self.rg(s), INT) {
            self.pend.push((s, ZERO, INT.1 as i128));
            self.pend.push((ZERO, s, -(INT.0 as i128)));
        }
        s
    }

    // expressions

    /// A whole expression of a statement: what it may change is forgotten before it.
    fn full(&mut self, e: &Expr) -> S {
        if let EK::Match(m) = &e.k {
            return self.matching(m, true);
        }
        let mut before = Eff::default();
        match &e.k {
            // the call itself comes last
            EK::Call(_, _, a, Callee::User(_) | Callee::Builtin(_)) => a.iter().for_each(|x| self.eff_in(x, &mut before)),
            _ => self.eff_in(e, &mut before),
        }
        self.kill(before);
        let s = self.ev(e);
        self.commit();
        if matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::Exit | B::Contract | B::Unhandled))) {
            self.dead = true;
        }
        s
    }
    fn evs(&mut self, v: &[Expr]) -> Vec<S> {
        if v.is_empty() { vec![] } else { v.iter().map(|x| self.ev(x)).collect() }
    }
    fn fresh(&mut self, e: &Expr) -> S {
        self.typed(&e.ty)
    }
    fn local(&mut self, id: usize) -> S {
        let p = self.p;
        self.typed(&p.funcs[self.f].locals[id])
    }
    fn ev(&mut self, e: &Expr) -> S {
        let int = num(&e.ty);
        match &e.k {
            EK::Int(v) if int => self.konst(*v as i64),
            EK::Bool(b) => self.konst(*b as i64),
            EK::Str(t) => {
                let s = self.sym(0, 0);
                self.s[s as usize].def = Def::Text(t.len() as i64);
                s
            }
            EK::Var(_, id) => {
                if self.vars[*id] == UNSET {
                    let s = self.local(*id);
                    self.bind(*id, s);
                }
                self.vars[*id]
            }
            EK::Widen(x) => {
                let s = self.ev(x);
                if int && num(&x.ty) { s } else { self.fresh(e) }
            }
            EK::Neg(x) => {
                let s = self.ev(x);
                if int {
                    let z = self.konst(0);
                    self.arith(Op::Sub, &e.ty, z, s)
                } else {
                    self.fresh(e)
                }
            }
            EK::Inv(x) => {
                let s = self.ev(x);
                let r = self.rg(s);
                if int { self.sym(!r.1, !r.0) } else { self.fresh(e) }
            }
            EK::Not(x) => {
                let s = self.ev(x);
                self.truth_sym(Def::Not(s))
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let and = *op == Op::And;
                let a = self.ev(l);
                let (mark, pend, was) = (self.trail.len(), self.pend.len(), self.dead);
                let kills = std::mem::take(&mut self.kills);
                let sure = if self.truth(a) == Some(and) { None } else { Some(self.doubt()) };
                self.assume(a, and);
                let b = if self.dead { None } else { Some(self.ev(r)) };
                if let Some(was) = sure {
                    self.clear(was);
                }
                self.undo(mark);
                self.pend.truncate(pend); // the right side may not have run
                self.dead = was;
                let k = std::mem::replace(&mut self.kills, kills);
                self.kill(k);
                let b = b.unwrap_or_else(|| self.sym(0, 1));
                self.truth_sym(if and { Def::And(a, b) } else { Def::Or(a, b) })
            }
            EK::Bin(op, l, r) => {
                let (a, b) = (self.ev(l), self.ev(r));
                if op.is_cmp() {
                    return self.truth_sym(if num(&l.ty) && num(&r.ty) { Def::Cmp(*op, a, b) } else { Def::No });
                }
                if int { self.arith(*op, &e.ty, a, b) } else { self.fresh(e) }
            }
            EK::Index(..) | EK::Field(..) => {
                let (k, p) = (self.place(e), self.p);
                self.load(k, p.place(e))
            }
            EK::Cap(x, off) => {
                self.ev(x);
                self.load(Some(At::Cap(*off)), &e.ty)
            }
            EK::Array(v) => {
                self.evs(v);
                let (s, l) = (self.sym(0, 0), self.konst(v.len() as i64));
                self.set_len(s, &e.ty, l);
                s
            }
            EK::Struct(_, v) => {
                let vs: Vec<(usize, S)> = v.iter().map(|i| (i.idx, self.ev(&i.val))).collect();
                let s = self.sym(0, 0);
                if let Ty::Struct(si) = e.ty {
                    for (i, v) in vs {
                        if self.keeps(&self.p.structs[si].tys[i]) {
                            let k = At::Field(s, si, i, self.epoch(2, of_field(si, i)));
                            self.note(k, v);
                        }
                    }
                }
                s
            }
            EK::Variant(i, v, a) => {
                let vs = self.evs(a);
                let s = self.sym(0, 0);
                self.s[s as usize].tag = *v as i32;
                for (k, x) in vs.into_iter().enumerate() {
                    if self.keeps(&self.p.enums[*i].variants[*v].tys[k]) {
                        self.note(At::Value(s, *v, k), x);
                    }
                }
                s
            }
            EK::Fun(ps, body) => {
                // it runs any number of times, or not at all
                let eff = self.eff_expr(body);
                self.kill(eff);
                let (mark, pend, was) = (self.trail.len(), self.pend.len(), self.dead);
                let sure = self.doubt();
                for p in ps {
                    let s = self.local(p.2);
                    self.bind(p.2, s);
                }
                self.ev(body);
                self.clear(sure);
                self.undo(mark);
                self.pend.truncate(pend);
                self.dead = was;
                self.kill(eff);
                self.sym(0, 0)
            }
            EK::Match(m) => self.matching(m, false),
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                let v = self.evs(a);
                self.builtin(*b, a, &v, e)
            }
            EK::Call(_, _, a, Callee::User(f)) => {
                // the index is `"\0\1\2"[i]`, see in_lanes in src/shader/lower.rs
                let v = if let (Special::Lanes(n), [x, Expr { k: EK::Index(_, i), sp, .. }, set @ ..]) = (self.special[*f], &a[..]) {
                    let mut v = vec![self.ev(x), self.ev(i)];
                    if num(&i.ty) {
                        let l = self.konst(n);
                        self.index(v[1], l, *sp, x, true);
                        self.pend.extend([(ZERO, v[1], 0), (v[1], l, -1)]);
                    }
                    v.extend(self.evs(set));
                    v
                } else {
                    self.evs(a)
                };
                self.kill(self.eff[*f]);
                if matches!(self.special[*f], Special::Same) && v.len() == 1 {
                    return v[0];
                }
                self.fresh(e)
            }
            EK::CallFn(g, a) => {
                self.ev(g);
                self.evs(a);
                self.kill(ANYTHING);
                self.fresh(e)
            }
            EK::Closure(_, a) => {
                self.evs(a);
                self.fresh(e)
            }
            EK::Map(v) => {
                for (k, x) in v {
                    self.ev(k);
                    self.ev(x);
                }
                self.fresh(e)
            }
            _ => self.fresh(e),
        }
    }
    /// Is what is stored as a `t` read back as the same symbol? Not a struct or enum that is copied.
    fn keeps(&self, t: &Ty) -> bool {
        let same = num(t) || matches!(t, Ty::Bool | Ty::Str | Ty::Arr(_)) || matches!(t, Ty::Struct(_) | Ty::Enum(_, 0)) && !self.p.is_value(t);
        same && !self.threads
    }
    /// The parts of an item or field, and how to remember its value. None for an entry of a map.
    fn place(&mut self, e: &Expr) -> Option<At> {
        match &e.k {
            EK::Index(a, i) => {
                let (x, at) = (self.ev(a), self.ev(i));
                if !matches!(a.ty, Ty::Arr(_) | Ty::Str) {
                    return None;
                }
                let l = self.len_of(a, x);
                if num(&i.ty) {
                    self.index(at, l, e.sp, a, false);
                    if self.rg(at).0 < 0 {
                        self.pend.push((ZERO, at, 0));
                    }
                    self.pend.push((at, l, -1));
                }
                match &a.ty {
                    Ty::Arr(t) => Some(At::Item(x, self.at(at), self.epoch(3, of_type(t)))),
                    _ => None,
                }
            }
            EK::Field(x, _, _, i) => {
                let s = self.ev(x);
                let Ty::Struct(si) = x.ty else { return None };
                if self.p.structs[si].by_value {
                    return None; // a copy has the symbol of the first, but changes alone
                }
                Some(At::Field(s, si, *i, self.epoch(2, of_field(si, *i))))
            }
            _ => None,
        }
    }
    /// Index `i` of `a`, of length `l`: is it always outside?
    fn index(&mut self, i: S, l: S, sp: Span, a: &Expr, vector: bool) {
        if self.dead || self.quiet || (self.home)(sp).is_none() {
            return;
        }
        let below = self.rg(i).1 < 0;
        if !below && !self.le(l, i, 0) {
            self.last(i, 0, l, sp, a);
            return self.good.push(sp.s);
        }
        let i = self.say(i);
        let m = if below {
            format!("the index is {i} here, and indexes start at 0")
        } else if vector {
            let n = self.rg(l).0;
            format!("the index is {i} here, but {} has {n} lanes, 0 to {}", name(a, "the vector"), n - 1)
        } else {
            match self.size(l, a, sp) {
                Some(l) => format!("the index is {i} here, but {l}"),
                None => format!("the index is never below the length of {}", name(a, "it")),
            }
        };
        self.report(sp, m);
    }
    fn report(&mut self, sp: Span, m: String) {
        self.bad.push(Diag::new("FDG0030", sp, format!("always out of range: {m}")));
        self.dead = true; // nothing behind it runs
    }
    fn say(&self, s: S) -> String {
        let r = self.rg(s);
        match (r.0 == r.1, r.0 > -MANY, r.1 < MANY) {
            (true, ..) => r.0.to_string(),
            (_, true, true) => format!("{} to {}", r.0, r.1),
            (_, true, _) => format!("{} or more", r.0),
            (_, _, true) => format!("{} or less", r.1),
            _ => "not known".into(),
        }
    }
    /// "`f` has length 3 (line 12)", when that is known
    fn size(&self, l: S, a: &Expr, sp: Span) -> Option<String> {
        let r = self.rg(l);
        if r.1 >= MANY {
            return None;
        }
        let (b, _) = self.at(l);
        let from = self.s[if b == ZERO { l } else { b } as usize].from as usize;
        let line = match (self.home)(sp) {
            Some(first) if from > first && from != sp.line => format!(" (line {})", from - first),
            _ => String::new(),
        };
        let name = name(a, if a.ty == Ty::Str { "the str" } else { "the array" });
        Some(if r.0 == r.1 { format!("{name} has length {}{line}", r.0) } else { format!("{name} has length {} at most{line}", r.1) })
    }
    fn builtin(&mut self, b: B, args: &[Expr], v: &[S], e: &Expr) -> S {
        let ty = &e.ty;
        let int = num(ty);
        let arr = args.first().is_some_and(|a| matches!(a.ty, Ty::Arr(_)));
        let eff = eff_builtin(b, args);
        match b {
            B::Len if arr || args[0].ty == Ty::Str => return self.len_of(&args[0], v[0]),
            B::Len => return self.sym(0, LEN_MAX),
            B::Line => return v[1],
            B::Int | B::Long if num(&args[0].ty) => {
                if b == B::Int && !within(self.rg(v[0]), INT) {
                    self.pend.push((v[0], ZERO, INT.1 as i128));
                    self.pend.push((ZERO, v[0], -(INT.0 as i128)));
                }
                return v[0];
            }
            B::Min | B::Max if v.len() == 2 && int => {
                let (x, y) = (self.rg(v[0]), self.rg(v[1]));
                let min = b == B::Min;
                let s = if min { self.sym(x.0.min(y.0), x.1.min(y.1)) } else { self.sym(x.0.max(y.0), x.1.max(y.1)) };
                for x in v {
                    if min { self.add_le(s, *x, 0) } else { self.add_le(*x, s, 0) }
                }
                return s;
            }
            B::Abs if int && self.rg(v[0]).0 >= 0 => return v[0],
            B::Abs if *ty == Ty::Int => return self.sym(0, INT.1),
            B::Globals => return self.load(Some(At::Globals), ty),
            B::Push | B::Insert | B::Pop | B::Remove if arr => {
                let one = self.konst(1);
                let l = self.len_of(&args[0], v[0]);
                let more = matches!(b, B::Push | B::Insert);
                if !more {
                    self.pend.push((one, l, 0)); // it had an item
                }
                self.kill(eff);
                let new = self.arith(if more { Op::Add } else { Op::Sub }, &Ty::Long, l, one);
                self.set_len(v[0], &args[0].ty, new);
                return match &args[0].ty {
                    Ty::Arr(t) if !more => self.typed(t),
                    _ => self.typed(ty),
                };
            }
            B::Delete if arr => {
                self.kill(eff);
                self.set_len(v[0], &args[0].ty, ZERO);
                return self.typed(ty);
            }
            B::Array if num(&args[0].ty) => {
                let s = self.typed(ty);
                self.pend.push((ZERO, v[0], 0));
                self.set_len(s, ty, v[0]);
                return s;
            }
            B::Copy if arr => {
                let (s, l) = (self.typed(ty), self.len_of(&args[0], v[0]));
                self.set_len(s, ty, l);
                return s;
            }
            B::Slice if args[1..].iter().all(|a| num(&a.ty)) => {
                let all = self.len_of(&args[0], v[0]);
                let (i, j) = (v[1], v.get(2).copied()); // `a[i..]` has no end
                self.slice(i, j, all, &args[0], e.sp);
                let s = self.typed(ty);
                let j = j.unwrap_or(all);
                let l = self.arith(Op::Sub, &Ty::Long, j, i);
                self.pend.extend([(i, j, 0), (ZERO, i, 0), (j, all, 0)]);
                if arr {
                    self.set_len(s, ty, l);
                } else {
                    self.note(At::Len(s, 0, 0), l);
                }
                return s;
            }
            B::Split => {
                let (s, l) = (self.typed(ty), self.sym(1, LEN_MAX));
                self.set_len(s, ty, l);
                return s;
            }
            B::Find if int => {
                let (s, l) = (self.sym(-1, LEN_MAX), self.len_of(&args[0], v[0]));
                self.add_le(s, l, 0);
                return s;
            }
            _ => {}
        }
        self.kill(eff);
        self.typed(ty)
    }
    /// `a[i..j]`: are its bounds always wrong?
    fn slice(&mut self, i: S, end: Option<S>, l: S, a: &Expr, sp: Span) {
        if self.dead || self.quiet || (self.home)(sp).is_none() {
            return;
        }
        let j = end.unwrap_or(l);
        let (x, does) = if end.is_some() { (j, "ends") } else { (i, "starts") };
        let m = if self.rg(i).1 < 0 {
            format!("the slice starts at {} here, and indexes start at 0", self.say(i))
        } else if self.rg(j).1 < 0 {
            format!("the slice ends at {} here, and indexes start at 0", self.say(j))
        } else if self.le(l, x, -1) {
            match self.size(l, a, sp) {
                Some(l) => format!("the slice {does} at {} here, but {l}", self.say(x)),
                None => format!("the slice {does} behind the end of {}", name(a, "it")),
            }
        } else if self.le(j, i, -1) {
            format!("the slice starts at {} here, behind its end at {}", self.say(i), self.say(j))
        } else {
            if end.is_some() {
                self.last(j, 1, l, sp, a);
            }
            return self.good.push(sp.s);
        };
        self.report(sp, m);
    }
    /// Is `x`, the loop variable plus a number, above the length `l` minus 1 plus `past` in the last round?
    fn last(&mut self, x: S, past: i128, l: S, sp: Span, a: &Expr) {
        let Some(r) = self.round.clone().filter(|r| r.sure) else { return };
        let (b, k) = self.at(x);
        // there x is end - 1 + k
        let over = self.over(l, r.end);
        let by = k as i128 - past - over;
        if b != r.i || by < 1 {
            return;
        }
        let a = name(a, if a.ty == Ty::Str { "the str" } else { "the array" });
        let what = if past == 1 { "slice ends" } else { "index is" };
        let m = match (self.over(r.end, l) == -over, by - 1 + past) {
            (false, _) => format!("the last round of the loop goes past the end of {a}"),
            (_, 0) => format!("the last round of the loop goes past the end of {a}: the {what} then at its length"),
            (_, n) => format!("the last round of the loop goes past the end of {a}: the {what} then at its length plus {n}"),
        };
        let mut d = Diag::new("FDG2006", sp, format!("{m}. End the loop (line {}) earlier, or check the index first", self.own_line(r.line, sp)));
        if let (Some((s, e, n)), 0) = (r.extra, k) {
            if n == by {
                d = d.fix(s, e, "");
            }
        }
        self.late.push(d);
        self.round = None; // one for a loop is enough
    }
    /// A line as its file counts it
    fn own_line(&self, line: usize, sp: Span) -> usize {
        line - (self.home)(sp).unwrap_or(0)
    }
    /// What follows runs in some rounds only.
    fn doubt(&mut self) -> bool {
        self.round.as_mut().is_some_and(|r| std::mem::replace(&mut r.sure, false))
    }
    fn clear(&mut self, was: bool) {
        if let Some(r) = &mut self.round {
            r.sure = was;
        }
    }

    // statements

    fn func(&mut self, f: usize) {
        self.f = f;
        let p = self.p;
        self.vars.clear();
        self.vars.resize(p.funcs[f].locals.len(), UNSET);
        self.s.clear();
        self.edges.clear();
        self.memo.clear();
        self.trail.clear();
        self.pend.clear();
        self.dead = false;
        self.round = None;
        self.kills = Eff::default();
        self.line = 0;
        self.sym(0, 0);
        self.block(&p.funcs[f].body);
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            if self.dead {
                break;
            }
            self.stmt(s);
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        self.line = s.sp.line as u32;
        match &s.k {
            SK::Let(.., e, id) => {
                let v = self.full(e);
                self.bind(*id, v);
            }
            SK::Assign(l, op, r) => self.assign(l, *op, r),
            SK::Expr(e) => {
                self.full(e);
            }
            SK::Assert(e) => {
                let c = self.full(e);
                self.assume(c, true);
            }
            SK::Return(e) => {
                if let Some(e) = e {
                    self.full(e);
                }
                self.dead = true;
            }
            SK::Break | SK::Continue => self.dead = true,
            SK::If(c, x, y) => {
                let cond = self.full(c);
                if self.dead {
                    return;
                }
                if stops(x) {
                    return self.assume(cond, false);
                }
                match self.truth(cond) {
                    // only one branch ever runs
                    Some(true) => {
                        self.assume(cond, true);
                        return self.block(x);
                    }
                    Some(false) => {
                        self.assume(cond, false);
                        return self.block(y);
                    }
                    None => {}
                }
                let line = self.line;
                let sure = self.doubt();
                if ends(x) {
                    self.aside(cond, true, x);
                    self.line = line;
                    self.assume(cond, false);
                    self.block(y);
                } else if ends(y) {
                    self.aside(cond, false, y);
                    self.line = line;
                    self.assume(cond, true);
                    self.block(x);
                } else {
                    let mut j = Join::new(self);
                    self.assume(cond, true);
                    self.block(x);
                    j.branch(self, None);
                    self.line = line;
                    self.assume(cond, false);
                    self.block(y);
                    j.branch(self, None);
                    j.finish(self);
                }
                self.clear(sure);
            }
            SK::Match(m) => {
                self.matching(m, true);
            }
            SK::While(c, body) => {
                let mut n = Scan::default();
                self.eff_in(c, &mut n.eff);
                self.scan(body, false, &mut n);
                self.enter(&mut n);
                let mark = self.trail.len();
                let outer = self.round.take();
                if self.loops < DEEP {
                    self.loops += 1;
                    let cond = self.full(c);
                    self.assume(cond, true);
                    self.block(body);
                    self.loops -= 1;
                }
                self.undo(mark);
                self.dead = false;
                if !n.breaks {
                    let quiet = std::mem::replace(&mut self.quiet, true);
                    self.line = s.sp.line as u32;
                    let cond = self.full(c);
                    self.quiet = quiet;
                    self.assume(cond, false); // `while true` never ends
                }
                self.round = outer;
            }
            SK::For(_, _, a, b, body, id) => {
                let (a_, b_) = (self.full(a), self.full(b));
                if self.dead {
                    return;
                }
                let mut n = Scan::default();
                self.scan(body, false, &mut n);
                self.enter(&mut n);
                let mark = self.trail.len();
                let i = self.typed(&a.ty);
                if num(&a.ty) && num(&b.ty) {
                    self.add_le(a_, b_, -1);
                    if !self.dead {
                        self.add_le(a_, i, 0);
                        self.add_le(i, b_, -1);
                    }
                }
                self.bind(*id, i);
                let extra = match (&a.k, &b.k) {
                    (EK::Int(0), EK::Bin(Op::Add, x, n)) => if let EK::Int(n) = n.k { Some((x.sp.e, b.sp.e, n)) } else { None },
                    _ => None,
                };
                let here = !n.leaves && !n.eff.stops && num(&a.ty) && num(&b.ty);
                let here = here.then_some(Round { i, end: b_, sure: true, line: s.sp.line, extra });
                let outer = std::mem::replace(&mut self.round, here);
                self.body(body);
                self.round = outer;
                self.undo(mark);
                self.dead = false;
            }
            SK::Each(_, _, a, body, id) => {
                let x = self.full(a);
                if self.dead {
                    return;
                }
                let mut n = Scan::default();
                self.scan(body, false, &mut n);
                let l = matches!(a.ty, Ty::Arr(_) | Ty::Str).then(|| self.len_of(a, x));
                self.enter(&mut n);
                let mark = self.trail.len();
                if let Some(l) = l {
                    let one = self.konst(1);
                    self.add_le(one, l, 0); // the body runs only if there was an item at the start
                }
                let item = match &a.ty {
                    Ty::Arr(t) => self.typed(t),
                    Ty::Str => self.typed(&Ty::U8),
                    _ => self.sym(i64::MIN, i64::MAX),
                };
                self.bind(*id, item);
                let outer = self.round.take();
                self.body(body);
                self.round = outer;
                self.undo(mark);
                self.dead = false;
            }
            SK::Conc(_) => self.dead = true, // not there after conc.rs
        }
    }
    fn body(&mut self, b: &[Stmt]) {
        if self.loops < DEEP {
            self.loops += 1;
            self.block(b);
            self.loops -= 1;
        }
    }
    /// A branch that never goes on behind the `if`
    fn aside(&mut self, cond: S, v: bool, b: &[Stmt]) {
        let (mark, kills) = (self.trail.len(), self.kills);
        self.assume(cond, v);
        self.block(b);
        self.undo(mark);
        self.kills = kills;
        self.dead = false;
    }
    fn assign(&mut self, l: &Expr, op: Option<Op>, r: &Expr) {
        if let (EK::Var(_, id), None) = (&l.k, op) {
            let v = self.full(r);
            return self.bind(*id, v);
        }
        let mut eff = self.eff_expr(r);
        eff.add(self.eff_expr(l));
        self.kill(eff);
        let v = if let EK::Match(m) = &r.k { self.matching(m, true) } else { self.ev(r) };
        if self.dead {
            return;
        }
        let old = op.map(|op| (op, self.ev(l)));
        let key = if op.is_none() && !matches!(l.k, EK::Var(..)) { self.place(l) } else { None };
        let value = match old {
            None => v,
            Some((op, old)) if num(&l.ty) && num(&r.ty) && (l.ty == r.ty || matches!(op, Op::Shl | Op::Shr)) => self.arith(op, &l.ty, old, v),
            _ => self.fresh(l),
        };
        self.commit();
        self.kill(eff);
        self.kill(eff_store(l));
        if let EK::Var(_, id) = l.k {
            return self.bind(id, value);
        }
        // the new value is known where the place holds exactly it
        let t = self.p.place(l);
        let inside = matches!(&l.k, EK::Field(x, ..) if self.p.is_value(&x.ty));
        if eff.none() && self.keeps(t) && !inside && !self.dead {
            match key {
                Some(At::Field(s, si, i, _)) => self.note(At::Field(s, si, i, self.epoch(2, of_field(si, i))), value),
                Some(At::Item(a, i, _)) => self.note(At::Item(a, i, self.epoch(3, of_type(t))), value),
                _ => {}
            }
        }
    }
    /// Before a loop: forget what it changes. Its variables get new symbols; one that only goes up or down stays
    /// on that side of where it began.
    fn enter(&mut self, n: &mut Scan) {
        self.kill(n.eff);
        n.vars.sort_unstable();
        for &(v, (up, down)) in &n.vars {
            let old = self.vars[v];
            if old == UNSET {
                continue; // declared in the loop
            }
            let s = self.local(v);
            self.bind(v, s);
            if up {
                self.add_le(old, s, 0);
            }
            if down {
                self.add_le(s, old, 0);
            }
        }
    }
    /// A match. `top`: it is a statement or the whole value of one, so `on` is over before the arms.
    fn matching(&mut self, m: &Match, top: bool) -> S {
        let x = if top { self.full(&m.on) } else { self.ev(&m.on) };
        if self.dead {
            return self.sym(0, 0);
        }
        // `x == none`
        if let [Arm { keys: a, value: Some(Expr { k: EK::Bool(p), .. }), rest: false, body: b1, .. }, Arm { keys: b, value: Some(Expr { k: EK::Bool(q), .. }), rest: false, body: b2, .. }] = &m.arms[..] {
            if let ([Key::Int(0)], [Key::Int(1)], Ty::Enum(..), true, true) = (&a[..], &b[..], &m.on.ty, p != q, b1.is_empty() && b2.is_empty()) {
                return self.truth_sym(Def::Is(x, !*p as i32));
            }
        }
        let gives = m.arms.iter().any(|a| a.value.is_some());
        let known = match &m.on.ty {
            Ty::Enum(..) => Some(self.s[x as usize].tag as i64).filter(|t| *t >= 0),
            t if num(t) => self.const_of(x),
            _ => None,
        };
        if let Some(a) = known.and_then(|k| m.arms.iter().find(|a| a.rest || a.keys.contains(&Key::Int(k)))) {
            return self.arm(x, m, a);
        }
        let sure = self.doubt();
        let over = |a: &Arm| if gives { a.value.is_none() } else { ends(&a.body) };
        for a in m.arms.iter().filter(|a| over(a)) {
            let (mark, kills) = (self.trail.len(), self.kills);
            self.arm(x, m, a);
            self.undo(mark);
            self.kills = kills;
            self.dead = false;
        }
        let on: Vec<&Arm> = m.arms.iter().filter(|a| !over(a)).collect();
        let out = match on[..] {
            [] => {
                self.dead = true;
                self.sym(0, 0)
            }
            [a] => self.arm(x, m, a),
            _ => {
                let mut j = Join::new(self);
                for a in on {
                    let v = self.arm(x, m, a);
                    j.branch(self, gives.then_some(v));
                }
                j.finish(self)
            }
        };
        self.clear(sure);
        out
    }
    fn arm(&mut self, x: S, m: &Match, a: &Arm) -> S {
        if let (false, [Key::Int(k)]) = (a.rest, &a.keys[..]) {
            match &m.on.ty {
                Ty::Enum(..) => self.set_tag(x, *k as i32),
                t if num(t) => {
                    self.add_le(x, ZERO, *k as i128);
                    self.add_le(ZERO, x, -(*k as i128));
                }
                _ => {}
            }
        }
        for (n, id) in &a.binds {
            let known = match (a.rest, &a.keys[..]) {
                (false, [Key::Int(k)]) => self.memo.get(&At::Value(x, *k as usize, *n)).copied(),
                _ => None,
            };
            let v = known.unwrap_or_else(|| self.local(*id));
            self.bind(*id, v);
        }
        self.block(&a.body);
        match &a.value {
            Some(e) if !self.dead => self.full(e),
            _ => self.sym(0, 0),
        }
    }
}

/// How a message calls the array or str
fn name(a: &Expr, or: &str) -> String {
    fn path(a: &Expr) -> Option<String> {
        match &a.k {
            EK::Var(n, _) if !n.contains(['\'', '?']) => Some(n.clone()),
            EK::Field(x, f, ..) => match &x.k {
                EK::Call(_, _, _, Callee::Builtin(B::Globals)) => Some(f.clone()),
                _ => path(x).map(|x| format!("{x}.{f}")),
            },
            _ => None,
        }
    }
    path(a).map_or(or.into(), |n| format!("`{n}`"))
}
/// Is the end of `b` never reached?
fn ends(b: &[Stmt]) -> bool {
    b.last().is_some_and(|s| match &s.k {
        SK::Return(_) | SK::Break | SK::Continue => true,
        SK::Expr(e) => matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::Exit | B::Unhandled | B::Contract))),
        SK::If(_, x, y) => ends(x) && ends(y),
        _ => false,
    })
}

/// Where branches meet again: the values that the variables may have then.
struct Join {
    mark: usize,
    outer: S,
    kills: Eff,
    all: Eff,
    live: usize,
    vars: Vec<Meet>,
}
struct Meet {
    /// variable, or NO_VAR for the value of a match
    id: usize,
    rg: Rg,
    tag: i32,
    /// `it <= y + c`, `y <= it + c`
    above: Vec<(S, i128)>,
    below: Vec<(S, i128)>,
}
const NO_VAR: usize = usize::MAX;
impl Join {
    fn new(w: &mut Walk) -> Join {
        Join { mark: w.trail.len(), outer: w.s.len() as S, kills: std::mem::take(&mut w.kills), all: Eff::default(), live: 0, vars: vec![] }
    }
    /// The end of a branch, which began at the mark.
    fn branch(&mut self, w: &mut Walk, value: Option<S>) {
        self.all.add(std::mem::take(&mut w.kills));
        if w.dead {
            w.undo(self.mark);
            w.dead = false;
            return;
        }
        // the variables that it set, and the symbols that they had before
        let mut here: Vec<(usize, S, S)> = vec![];
        for u in &w.trail[self.mark..] {
            if let Undo::Var(v, old) = u {
                if !here.iter().any(|h| h.0 == *v) {
                    here.push((*v, w.vars[*v], *old));
                }
            }
        }
        here.extend(value.map(|v| (NO_VAR, v, UNSET)));
        let first = self.live == 0;
        for &(id, s, old) in &here {
            if id != NO_VAR && old == UNSET || self.vars.iter().any(|m| m.id == id) {
                continue; // declared in the branch, or there already
            }
            let mut m = Meet { id, rg: (i64::MAX, i64::MIN), tag: w.s[s as usize].tag, above: vec![], below: vec![] };
            // candidates: what it was made of, and what is known of it in the first branch
            let (b, off) = w.at(if first { s } else { old });
            if b < self.outer && b != ZERO {
                m.above.push((b, off as i128));
                m.below.push((b, -(off as i128)));
            }
            if first {
                let mut e = w.s[b as usize].edges;
                while e != NONE && m.above.len() < 5 {
                    let Edge { to, c, next } = w.edges[e as usize];
                    if to < self.outer {
                        m.above.push((to, c as i128 + off as i128));
                    }
                    e = next;
                }
            } else {
                // the earlier branches left it as it was; what they knew of it is gone
                m.rg = old_range(w, self.mark, old);
                m.tag = -1;
            }
            self.vars.push(m);
        }
        for i in 0..self.vars.len() {
            let m = &self.vars[i];
            let s = if m.id == NO_VAR { value.unwrap() } else { w.vars[m.id] };
            let r = w.rg(s);
            let above = m.above.iter().map(|(y, c)| (*y, w.over(s, *y).max(*c))).filter(|x| x.1 < 1 << 40).collect();
            let below = m.below.iter().map(|(y, c)| (*y, w.over(*y, s).max(*c))).filter(|x| x.1 < 1 << 40).collect();
            let tag = w.s[s as usize].tag;
            let m = &mut self.vars[i];
            m.rg = (m.rg.0.min(r.0), m.rg.1.max(r.1));
            if m.tag != tag {
                m.tag = -1;
            }
            (m.above, m.below) = (above, below);
        }
        self.live += 1;
        w.undo(self.mark);
    }
    /// The value of the match, if it has one.
    fn finish(self, w: &mut Walk) -> S {
        w.kills = self.kills;
        w.kill(self.all);
        let mut out = w.sym(0, 0);
        if self.live == 0 {
            w.dead = true;
            return out;
        }
        for m in self.vars {
            let s = w.sym(m.rg.0, m.rg.1);
            w.s[s as usize].tag = m.tag;
            for (y, c) in m.above {
                w.add_le(s, y, c);
            }
            for (y, c) in m.below {
                w.add_le(y, s, c);
            }
            if m.id == NO_VAR { out = s } else { w.bind(m.id, s) }
        }
        out
    }
}
/// The range that a symbol had before the branch that began at `mark`
fn old_range(w: &Walk, mark: usize, s: S) -> Rg {
    let (b, off) = w.at(s);
    let x = &w.s[b as usize];
    let (mut lo, mut hi) = (x.lo, x.hi);
    for u in w.trail[mark..].iter().rev() {
        if let Undo::Range(y, l, h, _) = u {
            if *y == b {
                (lo, hi) = (*l, *h);
            }
        }
    }
    let c = |v: i64| (v as i128 + off as i128).clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    (c(lo), c(hi))
}
