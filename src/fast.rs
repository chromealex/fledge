//! What the release backend does beyond a plain translation: built-ins with inline functions become one loop,
//! which may run on several threads; texts grow in place; small recursive functions are unrolled.
//! None of it may change what a program does, so most of this file finds out what code cannot do.
use crate::ast::*;
use crate::cgen::C;
use std::collections::{HashMap, HashSet};

/// What is known about a function or an expression.
#[derive(Clone, Copy)]
pub struct Info {
    /// changes nothing that existed before, reads no input and prints nothing
    pub pure: bool,
    /// may stop with a runtime error
    pub fails: bool,
    /// about the time of one run in quarters of a nanosecond; None when it has loops or recursion
    pub cost: Option<i64>,
    /// makes texts, arrays and so on in the memory that `tn_release` frees
    pub makes: bool,
    /// may store something it made in data that existed before, or make such data larger
    pub keeps: bool,
    /// may change the length of an array that existed before
    pub resizes: bool,
}
const NOTHING: Info = Info { pure: true, fails: false, cost: Some(0), makes: false, keeps: false, resizes: false };
impl Info {
    fn and(self, o: Info) -> Info {
        Info {
            pure: self.pure && o.pure,
            fails: self.fails || o.fails,
            cost: self.cost.zip(o.cost).map(|(a, b)| a + b),
            makes: self.makes || o.makes,
            keeps: self.keeps || o.keeps,
            resizes: self.resizes || o.resizes,
        }
    }
}

/// Calls `f` for every direct part of an expression.
pub fn parts<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.k {
        EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) | EK::Func(_) | EK::Known | EK::Generic(..) => {}
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Fun(_, x) => f(x),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            f(l);
            f(r)
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) => a.iter().for_each(f),
        EK::Struct(_, v) => v.iter().for_each(|i| f(&i.val)),
        EK::Cap(x, _) => f(x),
        EK::Closure(_, a) | EK::Fmt(a) => a.iter().for_each(f),
        EK::CallFn(g, a) => {
            f(g);
            a.iter().for_each(f)
        }
        EK::Map(v) => v.iter().for_each(|(k, x)| {
            f(k);
            f(x)
        }),
        EK::Match(m) => {
            f(&m.on);
            m.arms.iter().filter_map(|a| a.value.as_ref()).for_each(f);
        }
    }
}
/// The match in a statement; as an expression it is always the whole value.
pub(crate) fn match_of(s: &Stmt) -> Option<&Match> {
    match &s.k {
        SK::Match(m) => Some(m),
        SK::Let(.., e, _) | SK::Return(Some(e)) | SK::Assign(_, _, e) => if let EK::Match(m) = &e.k { Some(m) } else { None },
        _ => None,
    }
}
/// The blocks directly inside a statement
pub(crate) fn blocks(s: &Stmt) -> Vec<&[Stmt]> {
    match &s.k {
        SK::If(_, x, y) => vec![x, y],
        SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => vec![x],
        // before src/conc.rs (values::decide runs there too)
        SK::Conc(c) => match &**c {
            Conc::For { body, .. } | Conc::Lock { body, .. } => vec![body],
            Conc::Block { .. } => vec![],
        },
        _ => match_of(s).map_or(vec![], |m| m.arms.iter().map(|a| &a.body[..]).collect()),
    }
}
/// The variables that a statement declares, not those in its blocks
pub(crate) fn declares(s: &Stmt) -> Vec<usize> {
    let mut v: Vec<usize> = match_of(s).map_or(vec![], |m| m.arms.iter().flat_map(|a| a.binds.iter().map(|b| b.1)).collect());
    if let SK::Let(.., id) | SK::For(.., id) | SK::Each(.., id) = &s.k {
        v.push(*id);
    }
    v
}
/// The expressions of a statement, not those in its blocks, and whether they are always computed
pub(crate) fn exprs(s: &Stmt) -> Vec<(&Expr, bool)> {
    let mut v = match &s.k {
        SK::Conc(c) => match &**c {
            Conc::For { a, b, .. } => vec![a, b],
            Conc::Block { lines, .. } => lines.iter().map(|l| &l.e).collect(),
            Conc::Lock { m, .. } => vec![m],
        },
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) | SK::If(e, ..) | SK::While(e, _) | SK::Each(_, _, e, ..) => vec![e],
        SK::Assign(l, _, r) => vec![l, r],
        SK::For(_, _, a, b, ..) => vec![a, b],
        SK::Return(None) | SK::Break | SK::Continue => vec![],
        SK::Match(m) => vec![&m.on],
    };
    if let (Some(m), false) = (match_of(s), matches!(s.k, SK::Match(_))) {
        v.pop();
        v.push(&m.on);
    }
    let values = match_of(s).into_iter().flat_map(|m| m.arms.iter().filter_map(|a| a.value.as_ref()));
    v.into_iter().map(|e| (e, true)).chain(values.map(|e| (e, false))).collect()
}

/// An array, map or struct that was just made, so that nothing else knows it.
pub(crate) fn fresh(e: &Expr) -> bool {
    match &e.k {
        EK::Array(_) | EK::Map(_) | EK::Struct(..) => true,
        EK::Match(m) => m.arms.iter().all(|a| a.value.as_ref().is_none_or(fresh)),
        // threads: arrays that tn_conc makes in this thread's memory (slots, received values, sums)
        EK::Call(_, _, a, Callee::Builtin(B::Conc)) => matches!(a[0].k, EK::Int(op::NEW_SLOT | op::RECV_ARR | op::PAR_FOR)),
        EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Array | B::Split | B::Range | B::Keys | B::Unique | B::Copy | B::Map | B::Filter),
        _ => false,
    }
}
pub(crate) fn var(e: &Expr) -> Option<usize> {
    if let EK::Var(_, id) = e.k { Some(id) } else { None }
}

/// Variables whose every value was made by this run of the function.
pub(crate) fn own_data(b: &[Stmt], good: &mut HashSet<usize>, bad: &mut HashSet<usize>) {
    for s in b {
        bad.extend(declares(s));
        match &s.k {
            SK::Let(.., e, id) if fresh(e) => {
                good.insert(*id);
                bad.remove(id); // declared only once
            }
            SK::Assign(l, None, r) if !fresh(r) => bad.extend(var(l)),
            _ => {}
        }
        blocks(s).into_iter().for_each(|b| own_data(b, good, bad));
    }
}
pub fn scalar(t: &Ty) -> bool {
    t.is_integer() || t.small() || t.is_plain_enum() || matches!(t, Ty::Float | Ty::F32 | Ty::Bool | Ty::Ptr | Ty::Void)
}

/// Which structs and which enums are values (spec/values.md).
pub struct Vals(pub Vec<bool>, pub Vec<bool>);

/// A scalar, or a value struct or enum (spec/values.md): nothing in it points into memory that a region frees.
pub fn plain(t: &Ty, values: &Vals) -> bool {
    scalar(t) || matches!(t, Ty::Struct(i) if values.0[*i]) || matches!(t, Ty::Enum(i, 0) if values.1[*i])
}

/// Conservative effect summary for a function, independent of arena lowering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryEffects {
    pub scalar_store: bool,
    pub reference_store: bool,
    pub unknown_call: bool,
}
impl MemoryEffects {
    fn merge(&mut self, other: Self) {
        self.scalar_store |= other.scalar_store;
        self.reference_store |= other.reference_store;
        self.unknown_call |= other.unknown_call;
    }
}
fn memory_effects(body: &[Stmt], values: &Vals) -> MemoryEffects {
    fn expression(e: &Expr, out: &mut MemoryEffects) {
        match &e.k {
            EK::Call(_, _, _, Callee::User(_)) => {},
            EK::Call(..) | EK::CallFn(..) => out.unknown_call = true,
            _ => {}
        }
        parts(e, &mut |x| expression(x, out));
    }
    let mut out = MemoryEffects::default();
    for s in body {
        if let SK::Assign(l, _, _) = &s.k {
            if plain(&l.ty, values) { out.scalar_store = true; }
            else { out.reference_store = true; }
        }
        for (e, _) in exprs(s) { expression(e, &mut out); }
        for b in blocks(s) { out.merge(memory_effects(b, values)); }
    }
    out
}

/// Diagnostic parameter effects. Unknown provenance is deliberately not a proof of non-escape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParamEffects {
    pub scalar_write: bool,
    pub reference_write: bool,
    pub may_escape: bool,
    pub returned: bool,
}
impl ParamEffects {
    fn merge(&mut self, o: Self) {
        self.scalar_write |= o.scalar_write;
        self.reference_write |= o.reference_write;
        self.may_escape |= o.may_escape;
        self.returned |= o.returned;
    }
}
fn param_root(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Var(_, id) => Some(*id),
        EK::Field(x, ..) | EK::Index(x, _) => param_root(x),
        _ => None,
    }
}
/// Flow-insensitive union of direct local aliases. Diagnostic only: a
/// missing root does not establish that a value is independent.
fn parameter_aliases(f: &Func) -> HashMap<usize, HashSet<usize>> {
    fn edges(body: &[Stmt], out: &mut Vec<(usize, usize)>) {
        for s in body {
            match &s.k {
                SK::Let(.., e, id) => {
                    if let Some(root) = param_root(e) { out.push((*id, root)); }
                }
                SK::Assign(l, None, r) => {
                    if let (Some(dst), Some(src)) = (var(l), param_root(r)) {
                        out.push((dst, src));
                    }
                }
                _ => {}
            }
            for b in blocks(s) { edges(b, out); }
        }
    }
    let mut aliases: HashMap<usize, HashSet<usize>> = (0..f.nparams)
        .map(|i| (i, std::iter::once(i).collect())).collect();
    let mut links = Vec::new();
    edges(&f.body, &mut links);
    loop {
        let mut changed = false;
        for &(dst, src) in &links {
            if let Some(roots) = aliases.get(&src).cloned() {
                let target = aliases.entry(dst).or_default();
                let before = target.len();
                target.extend(roots);
                changed |= before != target.len();
            }
        }
        if !changed { break; }
    }
    aliases
}
fn parameter_effects(f: &Func, values: &Vals) -> Vec<ParamEffects> {
    fn walk(b: &[Stmt], values: &Vals, aliases: &HashMap<usize, HashSet<usize>>, out: &mut [ParamEffects]) {
        for s in b {
            if let SK::Assign(l, _, _) = &s.k {
                if !matches!(l.k, EK::Var(..)) {
                    if let Some(roots) = param_root(l).and_then(|i| aliases.get(&i)) {
                        for &root in roots {
                            if let Some(p) = out.get_mut(root) {
                                if plain(&l.ty, values) { p.scalar_write = true; }
                                else { p.reference_write = true; }
                            }
                        }
                    }
                }
            }
            if let SK::Return(Some(e)) = &s.k {
                fn returned_roots(e: &Expr, aliases: &HashMap<usize, HashSet<usize>>, out: &mut [ParamEffects], values: &Vals) {
                    if plain(&e.ty, values) { return; }
                    if let Some(roots) = param_root(e).and_then(|i| aliases.get(&i)) {
                        for &root in roots {
                            if let Some(p) = out.get_mut(root) { p.returned = true; }
                        }
                    }
                    // Overapproximate aggregate and expression provenance.
                    parts(e, &mut |x| returned_roots(x, aliases, out, values));
                }
                returned_roots(e, aliases, out, values);
            }
            // Until alias and call-argument propagation are proven, no negative
            // escape result may be inferred from this diagnostic summary.
            for child in blocks(s) { walk(child, values, aliases, out); }
        }
    }
    // Plain values contain no arena references. Raw pointers are excluded:
    // they may encode addresses not represented by the language type system.
    let mut out: Vec<_> = (0..f.nparams).map(|i| {
        let no_reference = f.locals.get(i).is_some_and(|t|
            plain(t, values) && *t != Ty::Ptr);
        ParamEffects { may_escape: !no_reference, ..ParamEffects::default() }
    }).collect();
    let aliases = parameter_aliases(f);
    walk(&f.body, values, &aliases, &mut out);
    out
}

/// Direct call argument provenance, for diagnostic effect propagation.
fn parameter_calls(body: &[Stmt], out: &mut Vec<(usize, Vec<Option<usize>>)>) {
    fn visit(e: &Expr, out: &mut Vec<(usize, Vec<Option<usize>>)>) {
        if let EK::Call(_, _, args, Callee::User(f)) = &e.k {
            out.push((*f, args.iter().map(param_root).collect()));
        }
        parts(e, &mut |x| visit(x, out));
    }
    for s in body {
        for (e, _) in exprs(s) { visit(e, out); }
        for b in blocks(s) { parameter_calls(b, out); }
    }
}
fn propagate_parameter_effects(p: &Prog, effects: &mut [Vec<ParamEffects>]) {
    let calls: Vec<_> = p.funcs.iter().map(|f| {
        let aliases = parameter_aliases(f);
        let mut edges = Vec::new();
        parameter_calls(&f.body, &mut edges);
        edges.into_iter().map(|(callee, args)| {
            let roots: Vec<Vec<usize>> = args.into_iter().map(|root| {
                root.and_then(|id| aliases.get(&id))
                    .map(|set| {
                        let mut v: Vec<_> = set.iter().copied().collect();
                        v.sort_unstable();
                        v
                    }).unwrap_or_default()
            }).collect();
            (callee, roots)
        }).collect::<Vec<_>>()
    }).collect();
    let mut reverse = vec![Vec::new(); effects.len()];
    for (caller, edges) in calls.iter().enumerate() {
        for (callee, _) in edges {
            if let Some(r) = reverse.get_mut(*callee) { r.push(caller); }
        }
    }
    let mut pending: Vec<_> = (0..effects.len()).collect();
    let mut queued = vec![true; effects.len()];
    while let Some(caller) = pending.pop() {
        queued[caller] = false;
        let mut changed = false;
        for (callee, args) in &calls[caller] {
            for (index, root) in args.iter().enumerate() {
                let Some(source) = effects.get(*callee).and_then(|v| v.get(index)).copied() else { continue };
                for &id in root {
                    let Some(target) = effects[caller].get_mut(id) else { continue };
                    let old = *target;
                    target.merge(source);
                    changed |= old != *target;
                }
            }
        }
        if changed {
            for &parent in &reverse[caller] {
                if !queued[parent] { queued[parent] = true; pending.push(parent); }
            }
        }
    }
}

pub struct Facts {
    funcs: Vec<Info>,
    memory_effects: Vec<MemoryEffects>,
    parameter_effects: Vec<Vec<ParamEffects>>,
    /// of a function of parallel code (src/conc.rs): the captured values it stores into, by index
    stores: Vec<Vec<usize>>,
    /// functions that free what they made when they return
    pub tidy: Vec<bool>,
    /// which structs are values (spec/values.md)
    values: Vals,
}
/// Looks at one function body; `calls` collects the functions it calls.
struct Look<'a> {
    own: HashSet<usize>,
    calls: Vec<usize>,
    /// infos of functions that are already known, else None
    known: &'a dyn Fn(usize) -> Info,
    /// stores into older data do not count as keeping (src/own.rs makes them safe)
    free: bool,
    /// the value structs (spec/values.md), which hold no pointers and need no memory of the arena
    values: &'a Vals,
    /// a function of parallel code: its stores into captured values are slots of its caller, which B::Conc counts
    caps_mine: bool,
    stores: &'a [Vec<usize>],
}
impl Look<'_> {
    fn block(&mut self, b: &[Stmt]) -> Info {
        b.iter().fold(NOTHING, |i, s| i.and(self.stmt(s)))
    }
    fn stmt(&mut self, s: &Stmt) -> Info {
        let looped = |i: Info| Info { cost: None, ..i };
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(.., e, _) | SK::Expr(e) => self.expr(e),
            SK::Assign(l, op, r) => {
                let i = self.expr(l).and(self.expr(r));
                // the checks of `l op= r`, and those for storing in less than an int
                let risky = !matches!(l.k, EK::Var(..)) || op.is_some_and(|op| overflows(op, &r.ty, l.ty.rg(), r.rg));
                let i = if let Some(op) = op { i.and(divides(*op, r)) } else { i };
                let i = Info { fails: i.fails || risky, ..i };
                let mine = match &l.k {
                    EK::Var(..) => true,
                    EK::Field(x, ..) | EK::Index(x, _) => var(x).is_some_and(|v| self.own.contains(&v)) || self.caps_mine && matches!(x.k, EK::Cap(..)),
                    _ => false,
                };
                let grows = matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..)));
                let makes = i.makes || grows || l.ty == Ty::Str && op.is_some();
                Info { pure: i.pure && mine, makes, keeps: i.keeps || !mine && !self.free && (grows || !plain(&l.ty, self.values)), ..i }
            }
            // a false contract (src/contracts.rs) stops the program: what its message makes needs no freeing
            SK::If(c, x, y) if stops(x) => self.expr(c).and(Info { fails: true, ..NOTHING }).and(self.block(y)),
            SK::If(c, x, y) => self.expr(c).and(self.block(x)).and(self.block(y)),
            SK::While(c, x) => looped(self.expr(c).and(self.block(x))),
            SK::For(_, _, a, b, x, _) => looped(self.expr(a).and(self.expr(b)).and(self.block(x))),
            SK::Each(_, _, a, x, _) => looped(self.expr(a).and(self.block(x))),
            SK::Return(Some(e)) => self.expr(e),
            SK::Return(None) | SK::Break | SK::Continue => NOTHING,
            SK::Assert(e) => Info { fails: true, ..self.expr(e) },
            SK::Match(m) => self.matching(m),
        }
    }
    fn matching(&mut self, m: &Match) -> Info {
        let i = self.expr(&m.on).and(cost(2));
        m.arms.iter().fold(i, |i, a| {
            let i = i.and(self.block(&a.body));
            a.value.as_ref().map_or(i, |e| i.and(self.expr(e)))
        })
    }
    fn expr(&mut self, e: &Expr) -> Info {
        if let EK::Match(m) = &e.k {
            return self.matching(m);
        }
        let mut i = NOTHING;
        parts(e, &mut |x| i = i.and(self.expr(x)));
        i.and(match &e.k {
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => made(80),
            EK::Bin(op, l, r) => {
                let i = cost(if op.is_cmp() && l.ty == Ty::Str { 20 } else if l.ty.is_128() { 8 } else { 1 });
                Info { fails: overflows(*op, &e.ty, l.rg, r.rg), ..i }.and(divides(*op, r))
            }
            EK::Neg(x) => Info { fails: overflows(Op::Sub, &e.ty, (0, 0), x.rg), ..cost(1) },
            EK::Index(a, _) => Info { fails: true, ..cost(if matches!(a.ty, Ty::Map(..)) { 60 } else { 2 }) },
            EK::Field(..) => cost(2),
            EK::Variant(_, _, a) if a.is_empty() => NOTHING,
            // storing in less than an int may fail
            EK::Struct(..) | EK::Variant(..) if plain(&e.ty, self.values) => Info { fails: true, ..cost(4) },
            EK::Array(_) | EK::Struct(..) | EK::Variant(..) => Info { fails: true, ..made(20) },
            EK::Map(_) => Info { fails: true, ..made(400) },
            EK::Call(_, _, _, Callee::User(f)) => {
                self.calls.push(*f);
                (self.known)(*f).and(cost(8))
            }
            EK::Func(f) => {
                self.calls.push(*f);
                (self.known)(*f)
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                let i = self.builtin(*b, a);
                Info { fails: i.fails || matches!(&e.ty, Ty::Arr(t) if t.small()), ..i }
            }
            // what a function value does is not known here
            EK::Call(..) | EK::CallFn(..) => Info { pure: false, fails: true, cost: None, makes: true, keeps: true, resizes: true },
            EK::Closure(_, a) if a.is_empty() => NOTHING,
            EK::Closure(..) => made(20),
            EK::Cap(..) => cost(2),
            _ => NOTHING,
        })
    }
    fn builtin(&mut self, b: B, a: &[Expr]) -> Info {
        let mine = a.first().and_then(var).is_some_and(|v| self.own.contains(&v));
        let full = |x: &Expr| matches!(&x.k, EK::Str(s) if !s.is_empty());
        let (pure, fails, cost) = match b {
            B::Len => (true, false, Some(1)),
            B::Abs => (true, overflows(Op::Sub, &a[0].ty, (0, 0), a[0].rg), Some(1)),
            B::Min | B::Max if a.len() == 2 => (true, false, Some(1)),
            B::Sqrt => (true, false, Some(16)),
            B::Floor => (true, false, Some(4)),
            B::Int | B::Long | B::Float | B::F32 | B::U64 | B::I128 | B::U128 => {
                let x = &a[0];
                let large = match b {
                    B::Int => x.ty == Ty::U64 || x.ty.is_128() || x.ty == Ty::Long && !within(x.rg, Ty::Int.rg()),
                    B::Long => x.ty.is_128(),
                    _ => false,
                };
                (true, large || x.ty == Ty::Str, Some(if x.ty == Ty::Str { 60 } else { 2 }))
            }
            B::Str => (true, false, Some(80)),
            B::Slice | B::Chr => (true, true, Some(40)),
            B::IsInt | B::IsLong | B::IsFloat | B::Trim | B::Upper | B::Lower | B::StartsWith | B::EndsWith => (true, false, Some(40)),
            B::Find => (true, false, Some(60)),
            B::Hash => (true, false, Some(4)),
            B::Contains => (true, false, if a[0].ty == Ty::Str { Some(60) } else { None }),
            B::Has | B::Get => (true, false, Some(60)),
            B::Split | B::Replace => (true, !full(&a[1]), Some(200)),
            B::Join => (true, false, Some(200)),
            // these take as long as their array; a loop over it counts like one in the source
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Keys | B::Unique | B::Copy => (true, false, None),
            B::Sum => (true, false, None),
            B::Min | B::Max | B::Array | B::Range => (true, true, None),
            B::Push => (mine, matches!(&a[0].ty, Ty::Arr(t) if t.small()), Some(10)),
            B::Insert => (mine, true, None),
            B::Pop => (mine, true, Some(4)),
            B::Remove if matches!(a[0].ty, Ty::Arr(_)) => (mine, true, None),
            B::Sort | B::SortBy | B::Reverse | B::Remove => (mine, false, None),
            B::Print | B::Args | B::ReadInput | B::ReadFile | B::WriteFile | B::FileExists | B::Snap | B::Exit | B::Unhandled | B::Contract => (false, true, None),
            // a thread-local line for the message of a false `requires`: no effect a program can see
            B::Line | B::CallLine => (false, false, Some(1)),
            B::Conc => return self.conc(a),
            B::Globals => (true, false, Some(1)),
        };
        let makes = !matches!(b, B::Globals | B::Hash | B::Len | B::Abs | B::Sqrt | B::Floor | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::Chr | B::Print | B::Exit | B::Unhandled | B::Contract | B::Line | B::CallLine | B::WriteFile | B::FileExists | B::Snap)
            && !matches!(b, B::Find | B::Contains | B::StartsWith | B::EndsWith | B::IsInt | B::IsLong | B::IsFloat | B::Has | B::Get | B::Pop | B::Remove)
            && !matches!(b, B::Min | B::Max | B::Sum | B::Any | B::All | B::Count | B::Sort | B::Reverse);
        // own.rs makes pushes into older arrays safe, not inserts
        Info { pure, fails, cost, makes, keeps: (b == B::Push && !self.free || b == B::Insert) && !mine, resizes: matches!(b, B::Push | B::Pop | B::Insert | B::Remove) && !mine }
    }
}
impl Look<'_> {
    /// tn_conc of src/runtime.c. Parallel code runs functions of closures; what they store into captured values
    /// is stored into those values here. Other operations copy into memory of their own, except the results that
    /// they give.
    fn conc(&mut self, a: &[Expr]) -> Info {
        let EK::Int(o) = a[0].k else { unreachable!() };
        let mut i = Info { pure: false, fails: true, cost: None, makes: false, keeps: false, resizes: false };
        match o {
            op::PAR_FOR | op::PAR_LINES => {
                let mut cls = vec![];
                for x in a {
                    match &x.k {
                        EK::Closure(f, caps) => cls.push((*f, caps)),
                        EK::Array(v) => v.iter().for_each(|c| {
                            if let EK::Closure(f, caps) = &c.k {
                                cls.push((*f, caps))
                            }
                        }),
                        _ => {}
                    }
                }
                for (f, caps) in cls {
                    self.calls.push(f);
                    i = i.and((self.known)(f));
                    let older = |k: &usize| caps.get(*k).and_then(var).is_none_or(|v| !self.own.contains(&v));
                    i.keeps |= !self.free && self.stores.get(f).is_some_and(|s| s.iter().any(older));
                }
                // parts on other threads leave their memory to this one
                i.makes = true;
                i.pure = false;
            }
            op::WAIT | op::RECV | op::RECV_ARR | op::LOCK | op::NEW_SLOT => i.makes = true,
            op::ATOMIC_ADD | op::ATOMIC_GET | op::ATOMIC_SET | op::ATOMIC_CAS | op::DEEP => i.fails = false,
            _ => {}
        }
        i
    }
}
/// The captured values that the function of parallel code f stores into, by their index in the closure.
fn cap_stores(f: &Func) -> Vec<usize> {
    if !f.name.ends_with(" parallel for") && !f.name.ends_with(" parallel line") {
        return vec![];
    }
    let mut v = vec![];
    fn root(e: &Expr) -> Option<i32> {
        match &e.k {
            EK::Cap(_, off) => Some(*off),
            EK::Index(x, _) | EK::Field(x, ..) => root(x),
            _ => None,
        }
    }
    fn walk(b: &[Stmt], f: &Func, v: &mut Vec<usize>) {
        for s in b {
            match &s.k {
                SK::Assign(l, _, _) => {
                    if let Some(off) = root(l).filter(|_| !scalar(&l.ty) || matches!(l.k, EK::Index(ref x, _) if matches!(x.ty, Ty::Map(..)))) {
                        if let Some(k) = f.env.off.iter().position(|o| *o == off) {
                            v.push(k);
                        }
                    }
                }
                SK::If(_, x, y) => {
                    walk(x, f, v);
                    walk(y, f, v);
                }
                SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => walk(x, f, v),
                SK::Match(m) => m.arms.iter().for_each(|a| walk(&a.body, f, v)),
                _ => {}
            }
        }
    }
    walk(&f.body, f, &mut v);
    v
}
/// A block that ends in the stop of a false contract.
pub fn stops(b: &[Stmt]) -> bool {
    matches!(b.last(), Some(Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, _, Callee::Builtin(B::Contract)), .. }), .. }))
}
fn made(n: i64) -> Info {
    Info { makes: true, ..cost(n) }
}
fn cost(n: i64) -> Info {
    Info { cost: Some(n), ..NOTHING }
}
/// The risk and time of an `op r` that is a division
fn divides(op: Op, r: &Expr) -> Info {
    if !r.ty.is_integer() || !matches!(op, Op::Div | Op::Rem) {
        return NOTHING;
    }
    let fails = within((0, 0), r.rg) || within((-1, -1), r.rg) && !r.ty.unsigned();
    Info { fails, ..cost(if r.rg.0 == r.rg.1 { 3 } else { 12 }) }
}

impl Facts {
    pub fn new(p: &Prog) -> Facts {
        // every function by itself, then what the functions it calls add
        let n = p.funcs.len();
        let values = Vals(p.structs.iter().map(|s| s.value).collect(), p.enums.iter().map(|e| e.value).collect());
        let mut calls = vec![vec![]; n];
        let mut funcs: Vec<Info> = vec![];
        let stores: Vec<Vec<usize>> = p.funcs.iter().map(cap_stores).collect();
        for (i, f) in p.funcs.iter().enumerate() {
            let (mut own, mut bad) = (HashSet::new(), HashSet::new());
            own_data(&f.body, &mut own, &mut bad);
            own.retain(|v| !bad.contains(v));
            let mut l = Look { own, calls: vec![], known: &|_| NOTHING, free: false, caps_mine: !stores[i].is_empty() || f.name.ends_with(" parallel for") || f.name.ends_with(" parallel line"), stores: &stores, values: &values };
            funcs.push(match &f.ext {
                // C may do anything but change Fledge data in other ways than writing into the items of an array.
                // Texts are copied for C and from C, and numbers of a smaller C type are checked.
                Some(x) => {
                    let texts = x.ret == Ty::Str || (0..x.params.len()).any(|k| x.params[k] == Ty::Str && !crate::inline::in_place(x, k));
                    let fails = texts || x.params.iter().any(|t| t.small() && *t != Ty::F32);
                    Info { pure: false, fails, cost: None, makes: texts, keeps: false, resizes: false }
                }
                None => l.block(&f.body),
            });
            calls[i] = l.calls;
        }
        let mut callers = vec![vec![]; n];
        let mut open = vec![0; n]; // calls whose cost is not known yet
        for (i, c) in calls.iter().enumerate() {
            open[i] = c.len();
            c.iter().for_each(|f| callers[*f].push(i));
        }
        // a cost is final when those of all called functions are; functions in a circle never get there
        let mut todo: Vec<usize> = (0..n).filter(|i| open[*i] == 0).collect();
        while let Some(f) = todo.pop() {
            for c in &callers[f] {
                funcs[*c].cost = funcs[*c].cost.zip(funcs[f].cost).map(|(a, b)| (a + b).min(1 << 40));
                open[*c] -= 1;
                if open[*c] == 0 {
                    todo.push(*c);
                }
            }
        }
        for i in 0..n {
            if open[i] > 0 {
                funcs[i].cost = None;
                funcs[i].fails = true; // recursion may be too deep
            }
        }
        let mut tidy = vec![false; n];
        for what in 0..5 {
            if what == 3 {
                for (i, f) in p.funcs.iter().enumerate() {
                    tidy[i] = plain(&f.ret_ty, &values) && !funcs[i].keeps && stores[i].is_empty() && f.name != "main" && !f.is_test && f.ext.is_none() && !ends_in_call(&f.body);
                }
            }
            // a tidy function that makes something is not a reason for its callers to clean up
            let bad = |i: &Info| [!i.pure, i.fails, i.keeps, i.makes, i.resizes][what];
            let mut todo: Vec<usize> = (0..n).filter(|i| bad(&funcs[*i])).collect();
            while let Some(f) = todo.pop() {
                if what == 3 && tidy[f] {
                    continue;
                }
                for c in &callers[f] {
                    let i = &mut funcs[*c];
                    if !bad(i) {
                        match what {
                            0 => i.pure = false,
                            1 => i.fails = true,
                            2 => i.keeps = true,
                            3 => i.makes = true,
                            _ => i.resizes = true,
                        }
                        todo.push(*c);
                    }
                }
            }
        }
        for i in 0..n {
            tidy[i] &= funcs[i].makes;
            funcs[i].makes &= !tidy[i];
        }
        let mut memory_effects: Vec<_> = p.funcs.iter().map(|f| {
            let mut effects = memory_effects(&f.body, &values);
            effects.unknown_call |= f.ext.is_some();
            effects
        }).collect();
        let mut pending: Vec<usize> = (0..n).collect();
        while let Some(f) = pending.pop() {
            let effects = memory_effects[f];
            for &caller in &callers[f] {
                let old = memory_effects[caller];
                memory_effects[caller].merge(effects);
                if old != memory_effects[caller] { pending.push(caller); }
            }
        }
        let mut parameter_effects: Vec<_> = p.funcs.iter().map(|f| parameter_effects(f, &values)).collect();
        propagate_parameter_effects(p, &mut parameter_effects);
        Facts { funcs, stores, tidy, values, memory_effects, parameter_effects }
    }
    pub fn parameter_effects(&self, i: usize) -> &[ParamEffects] {
        &self.parameter_effects[i]
    }
    pub fn memory_effects(&self, i: usize) -> MemoryEffects {
        self.memory_effects[i]
    }
    /// What is known about function `i`, and whether it frees what it made when it returns (hot reload, src/hot.rs).
    pub fn info(&self, i: usize) -> (Info, bool) {
        (self.funcs[i], self.tidy[i])
    }
    /// Does the function make texts, arrays and so on itself or in functions that leave them behind?
    pub fn makes(&self, i: usize) -> bool {
        self.tidy[i] || self.funcs[i].makes
    }
    /// True when a loop can free at the start of every round what the round before made. A `return` in the loop
    /// may still give such a thing back, because it ends the loop first.
    pub fn cleans(&self, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        let (mut own, mut bad) = (HashSet::new(), HashSet::new());
        own_data(body, &mut own, &mut bad);
        own.retain(|v| !bad.contains(v));
        if sets_outer(body, &mut HashSet::new(), &self.values) {
            return false;
        }
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], free: false, caps_mine: false, stores: &self.stores, values: &self.values };
        let i = l.block(body);
        let i = cond.map_or(i, |c| i.and(l.expr(c)));
        i.makes && !i.keeps
    }
    /// What `cleans` asks, except that stores into older data are allowed: (makes, keeps otherwise).
    pub fn cleans_but_stores(&self, cond: Option<&Expr>, body: &[Stmt]) -> (bool, bool) {
        let (mut own, mut bad) = (HashSet::new(), HashSet::new());
        own_data(body, &mut own, &mut bad);
        own.retain(|v| !bad.contains(v));
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], free: true, caps_mine: false, stores: &self.stores, values: &self.values };
        let i = l.block(body);
        let i = cond.map_or(i, |c| i.and(l.expr(c)));
        (i.makes, i.keeps)
    }
    /// What a loop body leaves alone, or None when it may change the length of some array from outside.
    pub fn steady(&self, body: &[Stmt]) -> Option<Steady> {
        let (mut own, mut bad) = (HashSet::new(), HashSet::new());
        own_data(body, &mut own, &mut bad);
        own.retain(|v| !bad.contains(v));
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], free: false, caps_mine: false, stores: &self.stores, values: &self.values };
        if l.block(body).resizes {
            return None;
        }
        let mut s = Steady { changed: HashSet::new(), rows: l.calls.iter().all(|f| self.funcs[*f].pure), inner: true, size: 0 };
        s.block(body);
        Some(s)
    }
    /// For an expression in a place where no local array may be changed, such as an inline function.
    pub fn expr(&self, e: &Expr) -> Info {
        Look { own: HashSet::new(), calls: vec![], known: &|f| self.funcs[f], free: false, caps_mine: false, stores: &self.stores, values: &self.values }.expr(e)
    }
}

/// How many copies of a small recursive function to put into itself: a call costs more than the rest of its work.
pub fn unroll(i: usize, f: &Func) -> usize {
    let (mut calls, mut size) = (0, 0);
    count_calls(&f.body, i, &mut calls, &mut size);
    if calls == 0 || calls > 3 {
        return 0;
    }
    let (mut k, mut copies, mut total) = (0, 1, 1);
    while k < 6 {
        copies *= calls;
        total += copies;
        if total * size > 800 {
            break;
        }
        k += 1;
    }
    k
}
fn count_calls(b: &[Stmt], i: usize, calls: &mut usize, size: &mut usize) {
    fn expr(e: &Expr, i: usize, calls: &mut usize, size: &mut usize) {
        *size += 1;
        *calls += matches!(e.k, EK::Call(_, _, _, Callee::User(f)) if f == i) as usize;
        *size += matches!(e.k, EK::Fun(..)) as usize * 1000; // has a loop, so calls cost little in comparison
        parts(e, &mut |x| expr(x, i, calls, size));
    }
    for s in b {
        *size += 1;
        exprs(s).into_iter().for_each(|e| expr(e.0, i, calls, size));
        blocks(s).into_iter().for_each(|b| count_calls(b, i, calls, size));
    }
}

pub struct Steady {
    /// variables that are set in the loop
    pub changed: HashSet<usize>,
    /// nothing replaces an array that is an item or a field
    pub rows: bool,
    /// has no loop and no inline function inside
    pub inner: bool,
    /// number of expressions
    pub size: usize,
}
impl Steady {
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.changed.extend(declares(s));
            if let SK::Assign(l, ..) = &s.k {
                if let EK::Var(_, id) = l.k {
                    self.changed.insert(id);
                } else if matches!(l.ty, Ty::Arr(_)) {
                    self.rows = false;
                }
            }
            self.inner &= !matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..));
            exprs(s).into_iter().for_each(|e| self.expr(e.0));
            blocks(s).into_iter().for_each(|b| self.block(b));
        }
    }
    fn expr(&mut self, e: &Expr) {
        self.size += 1;
        if let EK::Fun(ps, _) = &e.k {
            self.inner = false;
            self.changed.extend(ps.iter().map(|p| p.2));
        }
        parts(e, &mut |x| self.expr(x));
    }
}

/// Calls `f` for every `a[i]` on an array in `b`, and whether it runs in every round.
fn items<'e>(b: &'e [Stmt], always: bool, f: &mut dyn FnMut(&'e Expr, bool)) {
    fn expr<'e>(e: &'e Expr, always: bool, f: &mut dyn FnMut(&'e Expr, bool)) {
        if let EK::Bin(Op::And | Op::Or, l, r) = &e.k {
            expr(l, always, f);
            return expr(r, false, f);
        }
        parts(e, &mut |x| expr(x, always, f));
        if matches!(&e.k, EK::Index(a, _) if matches!(a.ty, Ty::Arr(_))) {
            f(e, always);
        }
    }
    for s in b {
        exprs(s).into_iter().for_each(|(e, sure)| expr(e, always && sure, f));
        blocks(s).into_iter().for_each(|b| items(b, false, f));
    }
}
/// An int or long that is the same in every round, made of variables, literals, + - and *
fn constant(e: &Expr, changed: &HashSet<usize>) -> bool {
    matches!(e.ty, Ty::Int | Ty::Long)
        && match &e.k {
            EK::Int(_) => true,
            EK::Var(_, v) => !changed.contains(v),
            EK::Neg(x) | EK::Widen(x) => constant(x, changed),
            EK::Bin(Op::Add | Op::Sub | Op::Mul, l, r) => constant(l, changed) && constant(r, changed),
            _ => false,
        }
}
fn has_literal(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) => true,
        EK::Widen(x) => has_literal(x),
        EK::Bin(Op::Add | Op::Sub, l, r) => has_literal(l) || has_literal(r),
        _ => false,
    }
}

impl C<'_> {
    /// Reads length and address of the arrays that a loop uses before it starts. Returns how many `heads` there were.
    pub fn read_heads(&mut self, body: &[Stmt], s: &Steady) -> usize {
        let before = self.heads.len();
        let mut vars = vec![];
        items(body, true, &mut |e, _| {
            if let EK::Index(a, _) = &e.k {
                vars.extend(var(a).filter(|v| !s.changed.contains(v)));
            }
        });
        for v in vars {
            if self.head(&format!("v{v}")).is_none() {
                self.n += 1;
                let n = self.n;
                self.line(format!("int64_t l{n} = v{v}->len; void *d{n} = v{v}->p;"));
                self.heads.push((format!("v{v}"), n));
            }
        }
        before
    }
    pub fn head(&self, a: &str) -> Option<usize> {
        self.heads.iter().find(|h| h.0 == a).map(|h| h.1)
    }

    /// For a small innermost loop `for v in a..b`: the condition under which all its items `x[v + c]` are in range.
    /// The loop then stands twice, and the one for this case has no checks, which lets C compilers use vectors.
    pub fn in_range(&mut self, v: usize, a: &str, b: &str, body: &[Stmt], s: &Steady) -> Option<(String, Sure)> {
        if !s.inner || s.size > 150 {
            return None;
        }
        let mut changed = s.changed.clone();
        changed.insert(v);
        let mut found = vec![];
        items(body, true, &mut |e, always| found.push((e, always)));
        let mut sure = Sure::new();
        let mut tests: Vec<String> = vec![];
        for (e, always) in found {
            let EK::Index(x, i) = &e.k else { unreachable!() };
            // `if i > 0 { x[i - 1] }` would only spoil the case for the others
            if !always && has_literal(i) {
                continue;
            }
            let mut need = vec![];
            let Some(c) = self.offset(i, v, (a, b), &changed, &mut need) else { continue };
            let (len, data) = match &x.k {
                EK::Var(_, a) if !changed.contains(a) => match self.head(&format!("v{a}")) {
                    Some(h) => (format!("l{h}"), format!("d{h}")),
                    None => continue,
                },
                EK::Field(p, _, _, k) if s.rows && var(p).is_some_and(|p| !changed.contains(&p)) => {
                    let Ty::Struct(si) = p.ty else { continue };
                    let f = self.fld(si, *k);
                    self.row(format!("v{}->{f}", var(p).unwrap()))
                }
                EK::Index(g, r) if s.rows && constant(r, &changed) && var(g).is_some_and(|g| self.head(&format!("v{g}")).is_some()) => {
                    let h = self.head(&format!("v{}", var(g).unwrap())).unwrap();
                    let r = self.fixed(r, &mut need);
                    self.row(format!("(uint64_t){r} < (uint64_t)l{h} ? ((tn_arr **)d{h})[{r}] : 0"))
                }
                _ => continue,
            };
            need.push(format!("tn_fits({c}, {a}, {b}, {len})"));
            for t in need {
                if !tests.contains(&t) {
                    tests.push(t);
                }
            }
            sure.insert(e, data);
        }
        (!sure.is_empty()).then(|| (tests.join(" && "), sure))
    }
    /// The c in `v + c`, as 64 bits. `need` gets the conditions for no overflow in between for v from a to b-1.
    fn offset(&mut self, e: &Expr, v: usize, (a, b): (&str, &str), changed: &HashSet<usize>, need: &mut Vec<String>) -> Option<String> {
        if !matches!(e.ty, Ty::Int | Ty::Long) {
            return None;
        }
        let (op, x, c, l, r) = match &e.k {
            EK::Var(_, id) if *id == v => return Some("INT64_C(0)".into()),
            EK::Widen(x) => return self.offset(x, v, (a, b), changed, need),
            EK::Bin(op @ (Op::Add | Op::Sub), l, r) if constant(r, changed) => (*op, l, r, l, r),
            EK::Bin(Op::Add, l, r) if constant(l, changed) => (Op::Add, r, l, l, r),
            _ => return None,
        };
        let x = self.offset(x, v, (a, b), changed, need)?;
        let c = self.fixed(c, need);
        let t = self.tmp(&Ty::Long, format!("{x} {} {c}", if op == Op::Add { "+" } else { "-" }));
        if overflows(op, &e.ty, l.rg, r.rg) {
            need.push(format!("tn_fits_int({t}, {a}, {b})"));
        }
        Some(t)
    }
    /// The value of a `constant`, as 64 bits. `need` gets the conditions for no overflow.
    fn fixed(&mut self, e: &Expr, need: &mut Vec<String>) -> String {
        let (op, l, r) = match &e.k {
            EK::Widen(x) => return self.fixed(x, need),
            EK::Neg(x) => {
                let v = self.fixed(x, need);
                let t = self.tmp(&Ty::Long, format!("-{v}"));
                if overflows(Op::Sub, &e.ty, (0, 0), x.rg) {
                    need.push(format!("{t} == (int32_t){t}"));
                }
                return t;
            }
            EK::Bin(op, l, r) => (op, l, r),
            _ => {
                let v = self.expr(e);
                return self.tmp(&Ty::Long, v);
            }
        };
        let (a, b) = (self.fixed(l, need), self.fixed(r, need));
        let o = match op {
            Op::Add => "+",
            Op::Sub => "-",
            _ => "*",
        };
        let t = self.tmp(&Ty::Long, format!("{a} {o} {b}"));
        if overflows(*op, &e.ty, l.rg, r.rg) {
            need.push(format!("{t} == (int32_t){t}"));
        }
        t
    }
    /// An index for which `in_range` has shown that nothing overflows
    pub fn plain(&mut self, e: &Expr) -> String {
        match &e.k {
            EK::Widen(x) => self.plain(x),
            EK::Neg(x) => {
                let v = self.plain(x);
                format!("(- {v})")
            }
            EK::Bin(op, l, r) => {
                let (a, b) = (self.plain(l), self.plain(r));
                format!("({a} {} {b})", if *op == Op::Add { "+" } else if *op == Op::Sub { "-" } else { "*" })
            }
            _ => {
                let v = self.expr(e);
                format!("(int64_t){v}")
            }
        }
    }
    fn row(&mut self, a: String) -> (String, String) {
        self.n += 1;
        let n = self.n;
        self.line(format!("tn_arr *r{n} = {a}; int64_t l{n} = r{n} ? r{n}->len : 0; void *d{n} = r{n} ? r{n}->p : 0;"));
        (format!("l{n}"), format!("d{n}"))
    }
}
/// Int variables that a small innermost loop only counts: every change in its body is `v += k` or `v -= k`
/// with a literal k, all of one sign, and v is declared before the loop. Gives each with the most it changes
/// in one round, and the right sides of those statements. If `tn_counts` holds for the rounds of the loop,
/// none of them can overflow, and the loop stands twice (as for `in_range`): the copy for that case adds without
/// a check, which lets C compilers use vectors; the other one stops at the overflow as always.
pub fn counters(body: &[Stmt], s: &Steady) -> Vec<(usize, i64, Vec<*const Expr>)> {
    fn walk(b: &[Stmt], found: &mut std::collections::BTreeMap<usize, (i64, i64, Vec<*const Expr>)>, bad: &mut HashSet<usize>) {
        for s in b {
            bad.extend(declares(s));
            if let SK::Assign(l, op, r) = &s.k {
                if let EK::Var(_, id) = l.k {
                    match (op, &r.k) {
                        (Some(op @ (Op::Add | Op::Sub)), EK::Int(k)) if l.ty == Ty::Int && r.ty == Ty::Int && k.unsigned_abs() < 1 << 29 => {
                            let k = if *op == Op::Add { *k as i64 } else { -(*k as i64) };
                            let e = found.entry(id).or_insert((0, 0, vec![]));
                            if k > 0 { e.0 += k } else { e.1 += k }
                            e.2.push(r as *const Expr);
                        }
                        _ => {
                            bad.insert(id);
                        }
                    }
                }
            }
            blocks(s).into_iter().for_each(|b| walk(b, found, bad));
        }
    }
    if !s.inner || s.size > 150 {
        return vec![];
    }
    let (mut found, mut bad) = (Default::default(), HashSet::new());
    walk(body, &mut found, &mut bad);
    found
        .into_iter()
        .filter(|(id, (up, down, _))| !bad.contains(id) && (*up == 0 || *down == 0) && up - down < 1 << 30)
        .map(|(id, (up, down, rs))| (id, up + down, rs))
        .collect()
}

/// Uses of array items that need no check, with the address of the array data
pub type Sure = std::collections::HashMap<*const Expr, String>;

/// True when `b` gives a text, array, map or struct to a variable from outside. `inside`: the other variables,
/// as far as they are already known.
pub(crate) fn sets_outer(b: &[Stmt], inside: &mut HashSet<usize>, values: &Vals) -> bool {
    b.iter().any(|s| {
        inside.extend(declares(s));
        matches!(&s.k, SK::Assign(l, ..) if !plain(&l.ty, values) && var(l).is_some_and(|v| !inside.contains(&v)))
            || blocks(s).into_iter().any(|b| sets_outer(b, inside, values))
    })
}
/// A `return f(x)` is a jump in release builds, if nothing is left to do after the call.
fn ends_in_call(b: &[Stmt]) -> bool {
    let call = |e: &Expr| matches!(e.k, EK::Call(_, _, _, Callee::User(_)));
    b.iter().any(|s| matches!(s.k, SK::Return(_)) && exprs(s).iter().any(|e| call(e.0)) || blocks(s).into_iter().any(ends_in_call))
}

/// Text variables that get longer in a loop. They keep free space behind the text, see `tn_append`.
pub fn growing(b: &[Stmt], in_loop: bool, out: &mut HashSet<usize>) {
    for s in b {
        if let SK::Assign(l, op, r) = &s.k {
            if let Some(v) = var(l).filter(|v| in_loop && l.ty == Ty::Str && (op.is_some() || starts_with_var(r, *v))) {
                out.insert(v);
            }
        }
        let in_loop = in_loop || matches!(s.k, SK::While(..) | SK::For(..) | SK::Each(..));
        blocks(s).into_iter().for_each(|b| growing(b, in_loop, out));
    }
}
/// `v + ...`
fn starts_with_var(e: &Expr, v: usize) -> bool {
    matches!(&e.k, EK::Bin(Op::Add, l, _) if var(l) == Some(v) || starts_with_var(l, v))
}
/// The texts that a chain of `+` joins, in order
pub fn chain<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match &e.k {
        EK::Bin(Op::Add, l, r) if e.ty == Ty::Str => {
            chain(l, out);
            chain(r, out);
        }
        _ => out.push(e),
    }
}
/// For `s = s + a + b` the texts after s, for `s += a + b` all of them
pub fn appended<'a>(v: usize, op: Option<Op>, r: &'a Expr) -> Option<Vec<&'a Expr>> {
    let mut x = vec![];
    if op.is_some() {
        chain(r, &mut x);
        return Some(x);
    }
    starts_with_var(r, v).then(|| {
        chain(r, &mut x);
        x.remove(0);
        x
    })
}
/// Arguments of which nothing is kept, so a growing text may go there as it is
pub fn only_reads(b: B, i: usize, args: &[Expr]) -> bool {
    match b {
        B::Print | B::Len | B::Slice | B::IsInt | B::IsLong | B::IsFloat | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::Split | B::Find | B::Contains | B::Upper | B::Lower => true,
        B::StartsWith | B::EndsWith | B::WriteFile | B::ReadFile | B::FileExists | B::Snap | B::Join => true,
        B::Has | B::Remove | B::Replace => i > 0,
        B::Get => i == 1,
        B::Str => args[i].ty != Ty::Str,
        _ => false,
    }
}

/// `map(filter(a, f), g)` and so on: where the items come from, and what happens to each one
pub struct Pipe<'a> {
    from: &'a Expr,
    /// start, end and line of a `range`
    range: Option<(&'a Expr, &'a Expr, usize)>,
    steps: Vec<Step<'a>>,
}
struct Step<'a> {
    filter: bool,
    var: usize,
    body: &'a Expr,
    /// for `map`: how the items of its result are stored
    to: Option<&'a Ty>,
}
/// Can a value of `e` be stored as a `t` without a check?
fn fits(e: &Expr, t: &Ty) -> bool {
    !t.small() || *t == Ty::F32 || within(e.rg, t.rg())
}
fn items_of(t: &Ty) -> Option<&Ty> {
    if let Ty::Arr(t) = t { Some(t) } else { None }
}
/// what the loop makes of the items
#[derive(Clone, Copy, PartialEq)]
enum Sink {
    /// an array
    Items,
    Sum,
    Any,
    All,
}

impl C<'_> {
    fn pipe<'e>(&self, e: &'e Expr) -> Pipe<'e> {
        if let EK::Call(_, _, a, Callee::Builtin(b)) = &e.k {
            match (b, a.get(1).map(|f| &f.k)) {
                // The steps now alternate, so an earlier one must not fail: its error would come too late.
                (B::Map | B::Filter, Some(EK::Fun(ps, body))) if { let i = self.facts.expr(body); i.pure && !i.fails && (*b == B::Filter || items_of(&e.ty).is_some_and(|t| fits(body, t))) } => {
                    let mut p = self.pipe(&a[0]);
                    p.steps.push(Step { filter: *b == B::Filter, var: ps[0].2, body, to: items_of(&e.ty).filter(|_| *b == B::Map) });
                    return p;
                }
                (B::Range, _) => return Pipe { from: e, range: Some((&a[0], &a[1], self.ln(e.sp.line))), steps: vec![] },
                _ => {}
            }
        }
        Pipe { from: e, range: None, steps: vec![] }
    }

    /// A built-in with an inline function without effects, or `sum` of what such a built-in gives.
    pub fn with_pure_fun(&mut self, b: B, a: &Expr, f: Option<&Expr>, ty: &Ty, ln: usize) -> Option<String> {
        let last = match f.map(|f| &f.k) {
            Some(EK::Fun(ps, body)) => {
                if !self.facts.expr(body).pure {
                    return None;
                }
                if ps.len() == 2 {
                    self.sort_by_pure(a, ps, body);
                    return Some(String::new());
                }
                Some((ps[0].2, &**body))
            }
            _ => None,
        };
        // the array to sort has to exist anyway
        let mut p = if b == B::SortBy { Pipe { from: a, range: None, steps: vec![] } } else { self.pipe(a) };
        if last.is_none() && p.steps.is_empty() && p.range.is_none() {
            return None;
        }
        if let Some((var, body)) = last {
            p.steps.push(Step { filter: matches!(b, B::Filter | B::Count), var, body, to: items_of(ty).filter(|_| b == B::Map) });
        }
        let sink = match b {
            B::Map | B::Filter | B::SortBy => Sink::Items,
            B::Any => Sink::Any,
            B::All => Sink::All,
            _ => Sink::Sum,
        };
        // how an item is stored after the last step
        let out = match p.steps.iter().rev().find(|s| !s.filter) {
            Some(s) => s.to.unwrap_or(&s.body.ty).clone(),
            None => items_of(&p.from.ty).unwrap().clone(),
        };

        self.n += 1;
        let n = self.n;
        // where the items come from
        let first = match p.range {
            Some((a, b, line)) => {
                let (a, b) = (self.expr(a), self.expr(b));
                self.line(format!("int64_t a{n} = {a}, n{n} = tn_range_len(a{n}, {b}, {line});"));
                format!("a{n} + i{n}")
            }
            None => {
                let x = self.expr(p.from);
                let Ty::Arr(t) = &p.from.ty else { unreachable!() };
                let t = self.item_ty(t);
                self.line(format!("tn_arr *x{n} = {x};\nint64_t n{n} = x{n}->len;\n{t} *p{n} = x{n}->p;"));
                format!("p{n}[i{n}]")
            }
        };
        let (oct, os) = (self.item_ty(&out), self.size(&out));
        let packed = p.steps.iter().any(|s| s.filter) && b != B::Count;
        let rt = self.ty(ty);
        if sink == Sink::Items {
            self.line(format!("tn_arr *t{n} = tn_arr_new(n{n}, {os}, {ln});\n{oct} *o{n} = t{n}->p;"));
        } else {
            self.line(format!("{rt} t{n} = {};", (sink == Sink::All) as i32));
        }

        let mut info = p.steps.iter().fold(cost(2), |i, s| i.and(self.facts.expr(s.body)));
        if sink == Sink::Items {
            info = info.and(cost(2));
        }
        // what one item needed can be freed, unless it is in the result
        let clean = info.makes && (sink != Sink::Items || p.steps.iter().all(|s| scalar(&s.body.ty)));
        // Float sums depend on the order, so only their items can be worked out in parallel, when that is most of the work.
        let floats = sink == Sink::Sum && ty.is_float();
        let short = matches!(sink, Sink::Any | Sink::All);
        let par = !self.part && !ty.is_128() && (!short || info.cost.is_some()) && (!floats || info.cost.is_none());
        if par {
            let mut used = vec![];
            for s in &p.steps {
                free_vars(s.body, &mut vec![], &mut used);
            }
            let inner: Vec<usize> = p.steps.iter().map(|s| s.var).collect();
            let mut bound = inner.clone();
            p.steps.iter().for_each(|s| bound_vars(s.body, &mut bound));
            used.retain(|v| !inner.contains(v));
            let locals = self.locals;
            let src = if p.range.is_some() { ("int64_t".to_string(), format!("a{n}")) } else { (first_type(self, &p), format!("p{n}")) };
            // a function that does items lo to hi-1
            let mut c = format!("struct c{n} {{ {} {}; {oct} *o{n}; ", src.0, src.1);
            let mut w = format!("static void w{n}(void *c_, int64_t lo, int64_t hi, int64_t *acc, int64_t base) {{\nstruct c{n} *c = c_;\n");
            w += &format!("{} {} = c->{}; {oct} *o{n} = c->o{n};\n", src.0, src.1, src.1);
            let to = if sink == Sink::Items { format!("o{n}") } else if floats { format!("f{n}") } else { "0".into() };
            let mut init = format!("{}, {to}", src.1);
            for v in &used {
                let t = self.ty(&locals[*v]);
                c += &format!("{t} v{v}; ");
                w += &format!("{t} v{v} = c->v{v};\n");
                init += &format!(", v{v}");
                if self.grow.contains(v) {
                    self.line(format!("own{v} = 0;"));
                }
            }
            for v in &bound {
                w += &format!("{} v{v};\n", self.ty(&locals[*v]));
            }
            let body = std::mem::take(&mut self.o);
            let heads = std::mem::take(&mut self.heads);
            self.part = true;
            if clean {
                self.line(format!("char *m{n} = tn_mark();"));
            }
            let kept = if sink == Sink::Items || floats { Sink::Items } else { sink };
            match kept {
                Sink::Items if packed => self.line(format!("int64_t k{n} = base + *acc;")),
                Sink::Sum => self.line(format!("{rt} t{n} = *acc;")),
                _ => {}
            }
            self.line(format!("for (int64_t i{n} = lo; i{n} < hi; i{n}++) {{"));
            if clean {
                self.line(format!("tn_release(m{n});"));
            }
            self.steps(&p, b, kept, n, &first, packed, "{ *acc = 1; return; }");
            if clean {
                self.line(format!("tn_release(m{n});"));
            }
            match kept {
                Sink::Items if packed => self.line(format!("*acc = k{n} - base;")),
                Sink::Sum => self.line(format!("*acc = t{n};")),
                _ => {}
            }
            self.part = false;
            self.heads = heads;
            let work = std::mem::replace(&mut self.o, body);
            self.top += &format!("{c}}};\n{w}{work}}}\n");

            let mode = short as i32 + 2 * (info.cost.is_none() && info.fails) as i32;
            let call = format!("tn_par(w{n}, &c{n}, sizeof c{n}, n{n}, {}, {mode})", info.cost.map_or(0, |c| c.max(1)));
            if floats {
                self.line(format!("{oct} *f{n} = n{n} > 1 && tn_threads() > 1 ? tn_tmp((size_t)n{n} * 8) : 0;"));
            }
            self.line(format!("struct c{n} c{n} = {{ {init} }};"));
            self.line(format!("if ({}{call}) {{", if floats { format!("f{n} && ") } else { String::new() }));
            match sink {
                Sink::Items if packed => self.line(format!("t{n}->len = tn_par_pack(o{n}, {os});")),
                Sink::Items => {}
                Sink::Sum if floats => {
                    let k = if packed { format!("tn_par_pack(f{n}, {os})") } else { format!("n{n}") };
                    self.line(format!("int64_t k{n} = {k};\nfor (int64_t i = 0; i < k{n}; i++) t{n} += f{n}[i];"));
                }
                Sink::Sum => self.line(format!("t{n} = tn_par_sum();")),
                Sink::Any => self.line(format!("t{n} = tn_par_any();")),
                Sink::All => self.line(format!("t{n} = !tn_par_any();")),
            }
            self.line("} else {".into());
        }
        if packed && sink == Sink::Items {
            self.line(format!("int64_t k{n} = 0;"));
        }
        if clean {
            self.line(format!("char *m{n} = tn_mark();"));
        }
        self.line(format!("for (int64_t i{n} = 0; i{n} < n{n}; i{n}++) {{"));
        if clean {
            self.line(format!("tn_release(m{n});"));
        }
        let found = format!("{{ t{n} = {}; break; }}", (sink == Sink::Any) as i32);
        self.steps(&p, b, sink, n, &first, packed, &found);
        if clean {
            self.line(format!("tn_release(m{n});"));
        }
        if packed && sink == Sink::Items {
            self.line(format!("t{n}->len = k{n};"));
        }
        if par {
            self.line("}".into());
            if floats {
                self.line(format!("if (f{n}) tn_tmp_free(f{n}, (size_t)n{n} * 8);"));
            }
        }
        if b == B::SortBy {
            self.line(format!("tn_sort_keys(x{n}, {}, t{n}, {});", self.size(items_of(&a.ty).unwrap()), out.kind()));
            return Some(String::new());
        }
        Some(format!("t{n}"))
    }

    /// The body of the loop and its closing bracket. `found` is what `any` and `all` do at the item that decides.
    fn steps(&mut self, p: &Pipe, b: B, sink: Sink, n: usize, first: &str, packed: bool, found: &str) {
        let mut x = first.to_string();
        let mut open = 0;
        let last = p.steps.len();
        for (k, s) in p.steps.iter().enumerate() {
            self.line(format!("v{} = {x};", s.var));
            x = format!("v{}", s.var);
            // a filter at the end needs no jump
            if s.filter && !(k + 1 == last && (sink == Sink::Items || b == B::Count)) {
                let c = self.expr(s.body);
                self.line(format!("if ({c}) {{"));
                open += 1;
            } else {
                x = match s.to {
                    Some(t) => self.stored(s.body, t),
                    None => self.expr(s.body),
                };
                if let Some(t) = s.to.filter(|t| t.small()) {
                    x = format!("(({}){x})", self.ty(t)); // an f32 has fewer digits
                }
            }
        }
        let tail = p.steps.last().filter(|s| s.filter);
        let end = match (sink, tail) {
            (Sink::Items, Some(s)) => format!("o{n}[k{n}] = v{}; k{n} += {x};", s.var),
            (Sink::Items, None) if packed => format!("o{n}[k{n}++] = {x};"),
            (Sink::Items, None) => format!("o{n}[i{n}] = {x};"),
            (Sink::Any, _) => format!("if ({x}) {found}"),
            (Sink::All, _) => format!("if (!{x}) {found}"),
            (Sink::Sum, _) => format!("t{n} += {x};"),
        };
        self.line(end);
        self.line("}".repeat(open + 1));
    }

    /// sort_by with (x, y) => bool, as a sort of its own with the function inside
    fn sort_by_pure(&mut self, a: &Expr, ps: &[(String, crate::diag::Span, usize)], body: &Expr) {
        let x = self.expr(a);
        let t = self.item_ty(items_of(&a.ty).unwrap());
        self.n += 1;
        let n = self.n;
        let (mut used, mut bound) = (vec![], vec![]);
        free_vars(body, &mut vec![], &mut used);
        used.retain(|v| !ps.iter().any(|p| p.2 == *v));
        bound_vars(body, &mut bound);
        let locals = self.locals;
        let mut c = "typedef struct { int64_t none; ".to_string();
        let mut w = format!("static inline uint8_t l{n}(c{n} *c, {} v{}, {} v{}) {{\n", self.ty(&locals[ps[0].2]), ps[0].2, self.ty(&locals[ps[1].2]), ps[1].2);
        let mut init = "0".to_string();
        for v in &used {
            let t = self.ty(&locals[*v]);
            c += &format!("{t} v{v}; ");
            w += &format!("{t} v{v} = c->v{v};\n");
            init += &format!(", v{v}");
            if self.grow.contains(v) {
                self.line(format!("own{v} = 0;"));
            }
        }
        for v in &bound {
            w += &format!("{} v{v};\n", self.ty(&locals[*v]));
        }
        let before = std::mem::take(&mut self.o);
        let part = std::mem::replace(&mut self.part, true);
        let heads = std::mem::take(&mut self.heads);
        let r = self.expr(body);
        self.part = part;
        self.heads = heads;
        let work = std::mem::replace(&mut self.o, before);
        let i = self.facts.expr(body);
        let (mark, free) = if i.makes { ("char *m = tn_mark();\n", "tn_release(m);\n") } else { ("", "") };
        self.top += &format!("{c}}} c{n};\n{w}{mark}{work}uint8_t r = {r};\n{free}return r;\n}}\nTN_SORT_BY(s{n}, {t}, c{n}, l{n})\n");
        let par = !i.fails && i.cost.is_some();
        self.line(format!("c{n} q{n} = {{ {init} }};\ns{n}(&q{n}, {x}, {});", par as i32));
    }
}

fn first_type(c: &C, p: &Pipe) -> String {
    format!("{} *", c.item_ty(items_of(&p.from.ty).unwrap()))
}
/// Variables that `e` reads and does not declare itself
fn free_vars(e: &Expr, bound: &mut Vec<usize>, out: &mut Vec<usize>) {
    if let EK::Var(_, v) = e.k {
        if !bound.contains(&v) && !out.contains(&v) {
            out.push(v);
        }
    }
    let n = bound.len();
    if let EK::Fun(ps, _) = &e.k {
        bound.extend(ps.iter().map(|p| p.2));
    }
    parts(e, &mut |x| free_vars(x, bound, out));
    bound.truncate(n);
}
/// Parameters of inline functions inside `e`
fn bound_vars(e: &Expr, out: &mut Vec<usize>) {
    if let EK::Fun(ps, _) = &e.k {
        out.extend(ps.iter().map(|p| p.2));
    }
    parts(e, &mut |x| bound_vars(x, out));
}
