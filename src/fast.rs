//! What the release backend does beyond a plain translation: built-ins with inline functions become one loop,
//! which may run on several threads; texts grow in place; small recursive functions are unrolled.
//! None of it may change what a program does, so most of this file finds out what code cannot do.
use crate::ast::*;
use crate::cgen::C;
use crate::links::Links;
use std::collections::HashSet;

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
    /// takes Objective-C objects (objc.id), which may come autoreleased: its region gets an autorelease pool
    pub objc: bool,
}
const NOTHING: Info = Info { pure: true, fails: false, cost: Some(0), makes: false, keeps: false, resizes: false, objc: false };
impl Info {
    fn and(self, o: Info) -> Info {
        Info {
            pure: self.pure && o.pure,
            fails: self.fails || o.fails,
            cost: self.cost.zip(o.cost).map(|(a, b)| a + b),
            makes: self.makes || o.makes,
            keeps: self.keeps || o.keeps,
            resizes: self.resizes || o.resizes,
            objc: self.objc || o.objc,
        }
    }
}

/// Calls `f` for every direct part of an expression, also in the statements of a match inside it: `any(q, x => ..)` of a stream
/// is a loop there. A match that is the whole value of a statement does not come here, see `exprs` and `blocks`.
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
            for a in &m.arms {
                all_exprs(&a.body, f);
                a.value.iter().for_each(&mut *f);
            }
        }
    }
}
/// Calls `f` for the expressions of all statements in `b`, also in their blocks
fn all_exprs<'a>(b: &'a [Stmt], f: &mut dyn FnMut(&'a Expr)) {
    for s in b {
        exprs(s).into_iter().for_each(|(e, _)| f(e));
        blocks(s).into_iter().for_each(|b| all_exprs(b, f));
    }
}
/// The variables that the statements in the arms of a match declare, not the names of its patterns
pub(crate) fn declared(m: &Match) -> Vec<usize> {
    fn block(b: &[Stmt], out: &mut Vec<usize>) {
        for s in b {
            out.extend(declares(s));
            blocks(s).into_iter().for_each(|b| block(b, out));
        }
    }
    let mut out = vec![];
    m.arms.iter().for_each(|a| block(&a.body, &mut out));
    out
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
pub(crate) fn declares(s: &Stmt) -> impl Iterator<Item = usize> + '_ {
    let one = if let SK::Let(.., id) | SK::For(.., id) | SK::Each(.., id) = &s.k { Some(*id) } else { None };
    match_of(s).into_iter().flat_map(|m| m.arms.iter().flat_map(|a| a.binds.iter().map(|b| b.1))).chain(one)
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
/// A text that nothing else can know: one just read from a file, or made from such a text by a function that
/// returns a new text or the one it got
pub fn fresh_text(e: &Expr) -> bool {
    match &e.k {
        EK::Call(_, _, _, Callee::Builtin(B::ReadFile)) => true,
        // the last use of a text that only its variable has (joins.rs, `last_texts`)
        EK::Var(n, _) => n.ends_with(crate::joins::LAST),
        EK::Call(_, _, a, Callee::Builtin(B::Trim | B::Replace | B::Upper | B::Lower)) => fresh_text(&a[0]),
        _ => false,
    }
}
pub(crate) fn var(e: &Expr) -> Option<usize> {
    if let EK::Var(_, id) = e.k { Some(id) } else { None }
}

/// Variables, by number
pub(crate) type Ids = HashSet<usize, crate::names::Quickly>;
/// Variables whose every value was made by this run of the function.
pub(crate) fn own_vars(b: &[Stmt]) -> Ids {
    own_vars_by(b, &fresh)
}
/// The same for a whole function, where a value that a call of a function of the program makes new
/// (`own::new_value`: `let all = new_part()`) is made by this run too.
pub(crate) fn own_vars_of(p: &Prog, values: &Vals, b: &[Stmt]) -> Ids {
    own_vars_by(b, &|e| fresh(e) || matches!(e.k, EK::Call(_, _, _, Callee::User(_))) && crate::own::new_value(p, values, e, 0))
}
fn own_vars_by(b: &[Stmt], new: &dyn Fn(&Expr) -> bool) -> Ids {
    let (mut own, mut bad) = (Ids::default(), Ids::default());
    own_data(b, &mut own, &mut bad, new);
    own.retain(|v| !bad.contains(v));
    own
}
fn own_data(b: &[Stmt], good: &mut Ids, bad: &mut Ids, new: &dyn Fn(&Expr) -> bool) {
    for s in b {
        bad.extend(declares(s));
        match &s.k {
            SK::Let(.., e, id) if new(e) => {
                good.insert(*id);
                bad.remove(id); // declared only once
            }
            SK::Assign(l, None, r) if !new(r) => bad.extend(var(l)),
            _ => {}
        }
        blocks(s).into_iter().for_each(|b| own_data(b, good, bad, new));
    }
}
pub fn scalar(t: &Ty) -> bool {
    t.is_integer() || t.small() || t.is_plain_enum() || matches!(t, Ty::Float | Ty::F32 | Ty::Bool | Ty::Ptr | Ty::Void)
}

/// Which structs and which enums are values (spec/values.md), and for each type of function value the functions that a value
/// of it may run, with the types that they capture (`own::makers`).
#[derive(Clone)]
pub struct Vals(pub Vec<bool>, pub Vec<bool>, pub crate::own::Makers, pub Vec<bool>, pub crate::own::Known);
impl Vals {
    fn of(p: &Prog) -> Vals {
        Vals(p.structs.iter().map(|s| s.value).collect(), p.enums.iter().map(|e| e.value).collect(), crate::own::makers(p), p.structs.iter().map(|s| s.del).collect(), Default::default())
    }
}

/// A scalar, or a value struct or enum (spec/values.md): nothing in it points into memory that a region frees.
pub fn plain(t: &Ty, values: &Vals) -> bool {
    scalar(t) || matches!(t, Ty::Struct(i) if values.0[*i]) || matches!(t, Ty::Enum(i, 0) if values.1[*i])
}

pub struct Facts {
    funcs: Vec<Info>,
    /// of a function of parallel code (src/conc.rs): the captured values it stores into, by index
    stores: Vec<Vec<usize>>,
    /// functions that free what they made when they return
    pub tidy: Vec<bool>,
    /// which structs are values (spec/values.md)
    pub values: Vals,
    /// functions that keep only by storing into the data of their parameters (and of what they reach), with values
    /// that can be put into any older arena. A keep loop may call them: the call gets the arena of the round's
    /// older data through `tn_ks`, and their stores go there (src/own.rs).
    pub pkeep: Vec<bool>,
    /// those of them that store nothing there and only take out (`Facts::removers`)
    pub removes: Vec<bool>,
    /// what the functions of `pkeep` store there as it is, without making it (src/own.rs)
    pub lent: Vec<crate::own::Lent>,
    /// those of `pkeep` that need no arena for it: they make and free nothing there (`own::idle`)
    pub idle: Vec<bool>,
    /// functions that call one of `pkeep`
    pub asks: Vec<bool>,
    /// what may be reached from what, for `keeps` of calls and stores
    pub links: Links,
    back: Vec<Back>,
    /// types of function values whose calls keep nothing (see `Look::quiet`)
    pub quiet: HashSet<Ty>,
    /// where the program puts values that may have another place already (src/own.rs)
    pub seconds: std::sync::OnceLock<crate::own::Seconds>,
    /// what each function may free in the arena of its caller (see `Facts::kdrops`)
    kdrops: Vec<std::sync::OnceLock<crate::own::Drops>>,
}
/// A function value as a callback of Objective-C (spec/modules/objc.md), which lends it its objects.
/// What its code does first; the closure is the first parameter.
#[derive(Clone, Default, PartialEq)]
pub struct Back {
    /// it may keep what it gets: its region takes a reference to these parameters (tn_objc_take)
    pub takes: Vec<usize>,
    /// it keeps nothing: when C made the call, these are held until it returns (tn_cb_hold)
    pub holds: Vec<usize>,
    /// it gives an object and keeps nothing: what it made is freed when it returns to C (tn_cb_frees)
    pub frees: bool,
}
impl Back {
    /// an ordinary function: nothing to do when C calls it
    pub fn none(&self) -> bool {
        self.takes.is_empty() && self.holds.is_empty() && !self.frees
    }
}
/// A callback can store a value without storing every object that Objective-C lent it.
/// Follow direct arguments, including through recursive helpers. Only tests of the address
/// need no reference. A copy, a return, a capture or any unknown use still takes one.
fn needs_object(p: &Prog, f: usize, k: usize) -> bool {
    fn used(e: &Expr, k: usize, todo: &mut Vec<(usize, usize)>) -> bool {
        if let EK::Call(_, _, args, Callee::User(id)) = &e.k {
            return args.iter().enumerate().any(|(i, a)| {
                if var(a) != Some(k) { return used(a, k, todo); }
                todo.push((*id, i));
                false
            });
        }
        let mut found = var(e) == Some(k);
        parts(e, &mut |a| found |= used(a, k, todo));
        found
    }
    fn body(b: &[Stmt], k: usize, todo: &mut Vec<(usize, usize)>) -> bool {
        b.iter().any(|s| exprs(s).iter().any(|(e, _)| used(e, k, todo)) || blocks(s).into_iter().any(|b| body(b, k, todo)))
    }
    let mut todo = vec![(f, k)];
    let mut seen = HashSet::new();
    while let Some((id, arg)) = todo.pop() {
        if !seen.insert((id, arg)) { continue; }
        let f = &p.funcs[id];
        if let Some(ext) = &f.ext {
            if !matches!(ext.sym.as_str(), "fdg_objc_is_nil" | "fdg_objc_key") { return true; }
        } else if body(&f.body, arg, &mut todo) {
            return true;
        }
    }
    false
}
/// Looks at one function body; `calls` collects the functions it calls.
struct Look<'a> {
    own: Ids,
    calls: Vec<usize>,
    /// infos of functions that are already known, else None
    known: &'a dyn Fn(usize) -> Info,
    /// the stores into older data, and the calls of functions in `pkeep`, that do not count as keeping because
    /// src/own.rs makes them safe: the addresses of the statements and calls. It has to know each of them
    /// (`own::plan`, `own::seen`), else nothing is freed. None: they count.
    trust: Option<Vec<usize>>,
    pkeep: &'a [bool],
    /// the value structs (spec/values.md), which hold no pointers and need no memory of the arena
    values: &'a Vals,
    /// a function of parallel code: its stores into captured values are slots of its caller, which B::Conc counts
    caps_mine: bool,
    stores: &'a [Vec<usize>],
    /// is all that a place or an argument leads to made inside what is looked at (src/links.rs)? Then a store
    /// there keeps nothing.
    young: &'a dyn Fn(&Expr) -> bool,
    /// which arguments the functions store into; none while that is not known yet
    links: Option<&'a Links>,
    /// types of function values whose calls keep nothing: no function of that type that is made a value keeps
    quiet: &'a HashSet<Ty>,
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
                let keeps = !mine && (grows || !plain(&l.ty, self.values)) && !(self.young)(l) && !self.trusted(s);
                Info { pure: i.pure && mine, makes, keeps: i.keeps || keeps, ..i }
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
            // a struct that `delete` may have freed: a check first
            EK::Field(x, ..) => Info { fails: matches!(x.ty, Ty::Struct(s) if self.values.3[s]), ..cost(2) },
            EK::Variant(_, _, a) if a.is_empty() => NOTHING,
            // storing in less than an int may fail
            EK::Struct(..) | EK::Variant(..) if plain(&e.ty, self.values) => Info { fails: true, ..cost(4) },
            EK::Array(_) | EK::Struct(..) | EK::Variant(..) => Info { fails: true, ..made(20) },
            EK::Map(_) => Info { fails: true, ..made(400) },
            EK::Call(_, _, a, Callee::User(f)) => {
                self.calls.push(*f);
                let mut i = (self.known)(*f);
                if let (true, Some(l)) = (i.keeps, self.links) {
                    let s = &l.sums[*f];
                    i.keeps = s.wild || a.iter().zip(&s.writes).any(|(x, w)| *w && !(self.young)(x));
                    i.keeps = i.keeps && !(self.pkeep.get(*f) == Some(&true) && self.trusted(e));
                }
                i.and(cost(8))
            }
            EK::Func(f) => {
                self.calls.push(*f);
                (self.known)(*f)
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                let mut i = self.builtin(*b, a);
                i.keeps = i.keeps && !(matches!(b, B::Push | B::Insert) && self.trusted(e));
                Info { fails: i.fails || matches!(&e.ty, Ty::Arr(t) if t.small()), ..i }
            }
            // what a function value does is not known here, only whether any function that can be one keeps
            EK::CallFn(g, _) => Info { pure: false, fails: true, cost: None, makes: true, keeps: !self.quiet.contains(&g.ty), resizes: true, objc: false },
            EK::Call(..) => Info { pure: false, fails: true, cost: None, makes: true, keeps: true, resizes: true, objc: false },
            EK::Closure(_, a) if a.is_empty() => NOTHING,
            EK::Closure(..) => made(20),
            EK::Cap(..) => cost(2),
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) | EK::Widen(_) | EK::Not(_) | EK::Inv(_) => NOTHING,
            // inline functions, whose body `parts` gives, and what is gone after checking
            EK::Fun(..) | EK::Match(_) | EK::Fmt(_) | EK::Known | EK::Generic(..) => NOTHING,
        })
    }
    /// Does src/own.rs make this store or call safe? It is told so, see `trust`.
    fn trusted<T>(&mut self, at: &T) -> bool {
        self.trust.as_mut().is_some_and(|v| {
            v.push(at as *const T as usize);
            true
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
            // the copy of a value struct (values::copies) is free in compiled code
            B::Copy if plain(&a[0].ty, self.values) => (true, false, Some(0)),
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Keys | B::Unique | B::Copy => (true, false, None),
            B::Sum => (true, false, None),
            B::Min | B::Max | B::Array | B::Range => (true, true, None),
            B::Push => (mine, matches!(&a[0].ty, Ty::Arr(t) if t.small()), Some(10)),
            B::Insert => (mine, true, None),
            B::Pop => (mine, true, Some(4)),
            B::Delete => (false, true, Some(20)),
            B::Remove if matches!(a[0].ty, Ty::Arr(_)) => (mine, true, None),
            B::Sort | B::SortBy | B::Reverse | B::Remove => (mine, false, None),
            B::Print | B::Args | B::ReadInput | B::ReadFile | B::WriteFile | B::FileExists | B::Snap | B::Exit | B::Unhandled | B::Contract => (false, true, None),
            // a thread-local line for the message of a false `requires`: no effect a program can see
            B::Line | B::CallLine => (false, false, Some(1)),
            B::Conc => return self.conc(a),
            B::Globals | B::Wrap => (true, false, Some(1)),
            B::Checked => (true, true, Some(2)),
        };
        let makes = !matches!(b, B::Globals | B::Wrap | B::Checked | B::Hash | B::Len | B::Abs | B::Sqrt | B::Floor | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::Chr | B::Print | B::Exit | B::Unhandled | B::Contract | B::Line | B::CallLine | B::WriteFile | B::FileExists | B::Snap)
            && !(b == B::F32 && a[0].ty != Ty::Str)
            && !matches!(b, B::Find | B::Contains | B::StartsWith | B::EndsWith | B::IsInt | B::IsLong | B::IsFloat | B::Has | B::Get | B::Pop | B::Remove | B::Delete)
            && !matches!(b, B::Min | B::Max | B::Sum | B::Any | B::All | B::Count | B::Sort | B::Reverse)
            && !(b == B::Copy && plain(&a[0].ty, self.values));
        // every built-in is named here: what stores into its first argument, and what stores nothing
        let keeps = match b {
            B::Push | B::Insert => !mine && !(self.young)(&a[0]),
            B::Print | B::Str | B::Len | B::Pop | B::Array | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::F32 | B::Sqrt | B::Floor | B::Wrap | B::Checked | B::Slice | B::Chr => false,
            B::Args | B::ReadInput | B::ReadFile | B::WriteFile | B::FileExists | B::IsInt | B::IsLong | B::IsFloat | B::Exit | B::Snap => false,
            B::Abs | B::Min | B::Max | B::Sort | B::SortBy | B::Split | B::Join | B::Find | B::Has | B::Get | B::Remove | B::Keys => false,
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum | B::Range | B::Reverse | B::Unique | B::Contains | B::Replace | B::Trim | B::Upper | B::Lower => false,
            B::StartsWith | B::EndsWith | B::Delete | B::Copy | B::Hash | B::Unhandled | B::Globals | B::Contract | B::Line | B::CallLine => false,
            B::Conc => true, // not here, see above
        };
        Info { pure, fails, cost, makes, keeps, resizes: b == B::Delete || matches!(b, B::Push | B::Pop | B::Insert | B::Remove) && !mine, objc: false }
    }
}
impl Look<'_> {
    /// tn_conc of src/runtime.c. Parallel code runs functions of closures; what they store into captured values
    /// is stored into those values here. Other operations copy into memory of their own, except the results that
    /// they give.
    fn conc(&mut self, a: &[Expr]) -> Info {
        let EK::Int(o) = a[0].k else { unreachable!() };
        let mut i = Info { pure: false, fails: true, cost: None, makes: false, keeps: false, resizes: false, objc: false };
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
                    // what a part stores is in memory that goes to the arena of this thread, the one of the round
                    let older = |k: &usize| caps.get(*k).and_then(var).is_none_or(|v| !self.own.contains(&v));
                    i.keeps |= self.stores.get(f).is_some_and(|s| s.iter().any(older));
                }
                // parts on other threads leave their memory to this one
                i.makes = true;
                i.pure = false;
            }
            op::WAIT | op::RECV | op::RECV_ARR | op::LOCK | op::NEW_SLOT | op::FREEZE | op::RING_POP => i.makes = true,
            // the region has a reference of the new handle
            op::SPAWN | op::CHAN_NEW | op::ATOMIC_NEW | op::MUTEX_NEW | op::ATOMICS_NEW | op::RING_NEW => i.makes = true,
            // With a memory limit these still account for the original one-item array.
            op::SEND_INT | op::NEXT_INT => i.makes = true,
            op::ATOMIC_ADD | op::ATOMIC_GET | op::ATOMIC_SET | op::ATOMIC_CAS | op::DEEP | op::LEN => i.fails = false,
            // a job keeps its function and what it holds; running the graph runs functions that are not known here
            op::JOB | op::RUN => i = Info { pure: false, fails: true, cost: None, makes: true, keeps: true, resizes: true, objc: false },
            // ring_read writes the items of its array
            op::RING_READ => i.resizes = false,
            // these copy what they are given, or take no more than numbers and their own handles
            op::JOIN_ALL | op::SEND | op::SEND_MOVE | op::CLOSE | op::UNLOCK | op::HAND => {}
            op::ATOMICS_ADD | op::ATOMICS_GET | op::ATOMICS_SET | op::ATOMICS_CAS => {}
            op::RING_PUSH | op::RING_WRITE | op::GRAPH_NEW | op::SAME => {}
            // an operation that is not named here may keep anything
            _ => i.keeps = true,
        }
        i
    }
}
/// The captured values that the function of parallel code f stores into something that points to memory, by their index
/// in the closure.
fn cap_stores(f: &Func, values: &Vals) -> Vec<usize> {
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
    fn walk(b: &[Stmt], f: &Func, v: &mut Vec<usize>, values: &Vals) {
        for s in b {
            if let SK::Assign(l, _, _) = &s.k {
                if let Some(off) = root(l).filter(|_| !plain(&l.ty, values) || matches!(l.k, EK::Index(ref x, _) if matches!(x.ty, Ty::Map(..)))) {
                    if let Some(k) = f.env.off.iter().position(|o| *o == off) {
                        v.push(k);
                    }
                }
            }
            blocks(s).into_iter().for_each(|b| walk(b, f, v, values));
        }
    }
    walk(&f.body, f, &mut v, values);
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
        Facts::with(p, Vals::of(p), true)
    }
    /// Without functions that store what exists already (`lent`), which the graph pass of src/cgen.rs keeps in its own way
    pub fn unlent(p: &Prog) -> Facts {
        Facts::with(p, Vals::of(p), false)
    }
    /// For the interpreter and the VM, which keep every struct and enum with data on the heap (spec/values.md):
    /// there a struct made in a call or a round of a loop is in memory that the call or the round frees.
    pub fn heap(p: &Prog) -> Facts {
        Facts::with(p, Vals(vec![false; p.structs.len()], vec![false; p.enums.len()], crate::own::makers(p), p.structs.iter().map(|s| s.del).collect(), Default::default()), true)
    }
    /// Native code can turn a final call into a jump if no cleanup follows.
    pub fn closed_calls(self, p: &Prog, fixed: bool) -> Self {
        self.private_calls(p, fixed, true)
    }
    /// Both interpreters return through the wrapper's frame even for a
    /// final call. They can free its scratch data before popping the frame.
    pub fn interpreted(p: &Prog, fixed: bool) -> Self {
        let facts = Self::heap(p);
        if fixed { facts.removers(p).private_calls(p, true, false) } else { facts.private_calls(p, false, false) }
    }
    /// Scalars and immutable text give a capture-free function no way to
    /// retain temporary objects in its arguments. A scalar global can
    /// record a side effect but cannot keep a reference to those objects.
    fn private_calls(mut self, p: &Prog, fixed: bool, tail_jumps: bool) -> Self {
        let foreign = |f: &Func| f.ext.as_ref().is_some_and(|x| {
            p.std_at(f.sp) != Some("math") || !(crate::inline::libm(x) || crate::inline::pure(x))
        });
        let number = |t: &Ty| scalar(t) && *t != Ty::Ptr;
        let globals_ok = p.globals.is_empty() || p.structs.iter().find(|s| s.name == GLOBALS)
            .is_some_and(|s| s.tys.len() == p.globals.len() && s.tys.iter().all(number));
        if !fixed && !self.quiet.is_empty() {
            // code that may still change (--hot, a library): a callback of later code may keep what it gets
            let removers = self.removes.contains(&true);
            self = Facts::with_quiet(p, self.values.clone(), HashSet::new(), true);
            if removers {
                self = self.removers(p);
            }
        }
        if !fixed || !globals_ok || p.funcs.iter().any(|f| f.may(has::CONC) || foreign(f)) {
            return self;
        }
        // A text field cannot hold scratch data if the whole program only
        // reads it. Check writes through aliases and callbacks by struct type.
        fn writes(body: &[Stmt], changed: &mut [bool]) {
            for s in body {
                if let SK::Assign(dst, ..) = &s.k {
                    if let EK::Field(base, ..) = &dst.k {
                        if let Ty::Struct(i) = base.ty {
                            if dst.ty == Ty::Str { changed[i] = true; }
                        }
                    }
                }
                for b in blocks(s) { writes(b, changed); }
            }
        }
        let mut changed = vec![false; p.structs.len()];
        if p.structs.iter().any(|s| s.tys.contains(&Ty::Str)) {
            for f in &p.funcs { writes(&f.body, &mut changed); }
        }
        // A numeric array can retain scratch storage only by replacing its
        // buffer. Check growth by array type throughout this closed program,
        // including aliases, lifted closures and calls in nested expressions.
        fn growth(e: &Expr, grows: &mut HashSet<Ty>) {
            if let EK::Call(_, _, args, Callee::Builtin(B::Push | B::Insert)) = &e.k {
                if let Ty::Arr(item) = &args[0].ty {
                    grows.insert((**item).clone());
                }
            }
            parts(e, &mut |x| growth(x, grows));
        }
        fn scan(body: &[Stmt], grows: &mut HashSet<Ty>) {
            for s in body {
                for (e, _) in exprs(s) { growth(e, grows); }
                for b in blocks(s) { scan(b, grows); }
            }
        }
        let mut grows = HashSet::new();
        if p.funcs.iter().zip(&self.funcs).any(|(f, i)| i.keeps && f.locals[..f.nparams].iter()
            .any(|t| matches!(t, Ty::Arr(item) if number(item)))) {
            for f in &p.funcs { scan(&f.body, &mut grows); }
        }
        let input = |t: &Ty| number(t) || *t == Ty::Str
            || matches!(t, Ty::Arr(item) if number(item) && !grows.contains(&**item))
            || matches!(t, Ty::Struct(i) if p.structs[*i].tys.iter()
                .all(|field| number(field) || *field == Ty::Str && !changed[*i]));
        for (i, f) in p.funcs.iter().enumerate() {
            let info = &mut self.funcs[i];
            // a function that keeps nothing and ends in a call: the interpreters make no jump of that call, so it can
            // free its work after it
            if !info.keeps && info.makes && !tail_jumps && plain(&f.ret_ty, &self.values) && self.stores[i].is_empty()
                && f.name != "main" && !f.is_test && f.ext.is_none() {
                self.tidy[i] = true;
                info.makes = false;
                continue;
            }
            if !info.keeps || !f.env.off.is_empty() || !number(&f.ret_ty)
                || !f.locals[..f.nparams].iter().all(input) {
                continue;
            }
            info.keeps = false;
            // A caller may retain other data from the same round. Free the
            // private work here when doing so preserves tail calls.
            if info.makes && self.stores[i].is_empty() && f.name != "main" && !f.is_test
                && f.ext.is_none() && (!tail_jumps || !ends_in_call(&f.body)) {
                self.tidy[i] = true;
                info.makes = false;
            }
        }
        self
    }
    /// A call of a function value keeps nothing when no function of its type that the program makes a value keeps.
    /// Its type gives back a number, bool or nothing, or data that each such function makes anew (`own::fresh_fn`).
    /// That is found from the most hopeful start: every type is quiet, then each round drops the types of which a
    /// function keeps, until none is dropped. Then each function made a value of a quiet type keeps nothing, also
    /// through the calls of function values in it.
    fn with(p: &Prog, values: Vals, lend: bool) -> Facts {
        let (made, called) = made_values(p);
        // function values that C or JavaScript make: of exported functions' parameters, of what C functions give
        let mut foreign = HashSet::new();
        for (i, _) in crate::export::exports(p) {
            p.funcs[i].locals[..p.funcs[i].nparams].iter().for_each(|t| fn_types(t, &mut foreign));
        }
        p.funcs.iter().filter(|f| f.ext.is_some()).for_each(|f| fn_types(&f.ret_ty, &mut foreign));
        let mut quiet: HashSet<Ty> = made.iter().map(|(t, _)| t.clone()).filter(|t| called.contains(t) && !foreign.contains(t)).collect();
        // by type, as `fn(int) -> Unit`, or by what the function does, as `fn(Board, Move) -> Board` that makes a new board
        let fresh = |f: &Facts, t: &Ty, g: usize| matches!(t, Ty::Fn(_, r) if scalar(r)) || crate::own::fresh_fn(p, &values, t) || f.links.sums[g].new_result();
        // a type that the program calls and makes no value of: `tell: fn(Note)?` of a library that nobody gives a function.
        // Such a call never runs
        let mut outside = HashSet::new();
        let mut seen = HashSet::new();
        let exported = crate::export::exports(p).into_iter().map(|(i, _)| &p.funcs[i]);
        p.funcs.iter().filter(|f| f.ext.is_some()).chain(exported).for_each(|f| {
            f.locals[..f.nparams].iter().chain([&f.ret_ty]).for_each(|t| fn_types_deep(p, t, &mut seen, &mut outside));
        });
        quiet.extend(called.iter().filter(|t| !made.iter().any(|(m, _)| m == *t) && !foreign.contains(t) && !outside.contains(t)).cloned());
        loop {
            let f = Facts::with_quiet(p, values.clone(), quiet.clone(), lend);
            let loud: HashSet<Ty> = made.iter().filter(|(t, g)| f.funcs[*g].keeps || !f.stores[*g].is_empty() || !fresh(&f, t, *g)).map(|(t, _)| t.clone()).collect();
            if loud.iter().all(|t| !quiet.contains(t)) {
                return f;
            }
            quiet.retain(|t| !loud.contains(t));
        }
    }
    fn with_quiet(p: &Prog, values: Vals, quiet: HashSet<Ty>, lend: bool) -> Facts {
        let quiet = &quiet;
        // every function by itself, then what the functions it calls add
        let n = p.funcs.len();
        let mut calls = vec![vec![]; n];
        let mut funcs: Vec<Info> = vec![];
        let stores: Vec<Vec<usize>> = p.funcs.iter().map(|f| cap_stores(f, &values)).collect();
        let caps_mine: Vec<bool> = p.funcs.iter().zip(&stores).map(|(f, s)| !s.is_empty() || f.name.ends_with(" parallel for") || f.name.ends_with(" parallel line")).collect();
        let owns: Vec<Ids> = p.funcs.iter().map(|f| own_vars_of(p, &values, &f.body)).collect();
        for (i, f) in p.funcs.iter().enumerate() {
            let own = owns[i].clone();
            // what it keeps besides stores and calls, which src/links.rs looks at
            let mut l = Look { own, calls: vec![], known: &|_| NOTHING, trust: None, pkeep: &[], caps_mine: caps_mine[i], stores: &stores, values: &values, young: &|_| true, links: None, quiet };
            funcs.push(match &f.ext {
                // C may do anything but change Fledge data in other ways than writing into the items of an array.
                // Texts are copied for C and from C, and numbers of a smaller C type are checked.
                Some(x) => {
                    let texts = x.ret == Ty::Str || (0..x.params.len()).any(|k| x.params[k] == Ty::Str && !crate::inline::in_place(x, k));
                    let fails = texts || x.params.iter().any(|t| t.small() && *t != Ty::F32);
                    // an objc.id result is recorded in the region of the call, which releases it (spec/modules/objc.md)
                    // a function value given to C or JavaScript may be called after the call returns (an event handler):
                    // it and what it holds must stay, so callers keep what they made; servers and timers get a copy
                    let keeps = x.params.iter().any(|t| matches!(t, Ty::Fn(..))) && !crate::conc::HANDS.contains(&x.sym.as_str());
                    Info { pure: false, fails, cost: None, makes: texts || x.ret == Ty::Obj, keeps, resizes: false, objc: x.ret == Ty::Obj }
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
        let wild: Vec<bool> = funcs.iter().map(|i| i.keeps).collect();
        let links = Links::new(p, &wild, &caps_mine, &owns, &calls, quiet);
        // a function of parallel code that stores into what its captured values hold keeps that, whatever its caller knows
        funcs.iter_mut().zip(&links.sums).for_each(|(i, s)| i.keeps = s.wild || s.writes.contains(&true) || s.cap_deep);
        let mut tidy = vec![false; n];
        for what in 0..6 {
            if what == 3 {
                continue; // what a function keeps is known from its calls (links.rs)
            }
            if what == 4 {
                for (i, f) in p.funcs.iter().enumerate() {
                    // `return f(x)` stays a jump, so that recursion needs no stack; a function that takes Objective-C
                    // objects and is not recursive releases them first
                    let jumps = ends_in_call(&f.body) && !(funcs[i].objc && open[i] == 0);
                    tidy[i] = plain(&f.ret_ty, &values) && !funcs[i].keeps && stores[i].is_empty() && f.name != "main" && !f.is_test && f.ext.is_none() && !jumps;
                }
            }
            // a tidy function that makes something is not a reason for its callers to clean up
            let bad = |i: &Info| [i.objc, !i.pure, i.fails, i.keeps, i.makes, i.resizes][what];
            let mut todo: Vec<usize> = (0..n).filter(|i| bad(&funcs[*i])).collect();
            while let Some(f) = todo.pop() {
                if what == 4 && tidy[f] {
                    continue;
                }
                for c in &callers[f] {
                    let i = &mut funcs[*c];
                    if !bad(i) {
                        match what {
                            0 => i.objc = true,
                            1 => i.pure = false,
                            2 => i.fails = true,
                            3 => i.keeps = true,
                            4 => i.makes = true,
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
        // callbacks: function values that get or give Objective-C objects
        let mut called = vec![false; n];
        fn marks(b: &[Stmt], called: &mut Vec<bool>) {
            fn go(e: &Expr, called: &mut Vec<bool>) {
                if let EK::Closure(f, _) = &e.k {
                    if let Some(c) = called.get_mut(*f) {
                        *c = true;
                    }
                }
                parts(e, &mut |x| go(x, called));
            }
            for s in b {
                exprs(s).iter().for_each(|e| go(e.0, called));
                blocks(s).into_iter().for_each(|b| marks(b, called));
            }
        }
        // (most programs have none, so that nothing has to be looked through)
        let objs = |f: &Func| f.ret_ty == Ty::Obj || f.locals[..f.nparams].contains(&Ty::Obj);
        if p.funcs.iter().any(objs) {
            p.funcs.iter().for_each(|f| marks(&f.body, &mut called));
        }
        let mut back = vec![Back::default(); n];
        for (i, f) in p.funcs.iter().enumerate().filter(|(i, _)| called[*i]) {
            if funcs[i].keeps || !stores[i].is_empty() {
                let takes: Vec<_> = (0..f.nparams).filter(|&k| f.locals[k] == Ty::Obj && needs_object(p, i, k)).collect();
                back[i] = Back { takes, ..Back::default() };
            } else if f.name.ends_with(" lambda") {
                // (else made by conc.rs, for threads)
                let holds: Vec<_> = (0..f.nparams).filter(|&k| f.locals[k] == Ty::Obj).collect();
                back[i] = Back { holds, frees: f.ret_ty == Ty::Obj, ..Back::default() };
            }
        }
        let mut f = Facts { funcs, stores, tidy, values, back, pkeep: vec![false; n], removes: vec![false; n], lent: vec![], idle: vec![], asks: vec![], links, quiet: quiet.clone(), seconds: Default::default(), kdrops: (0..n).map(|_| Default::default()).collect() };
        (f.pkeep, f.lent) = f.param_keepers(p, owns, lend);
        f.idle = (0..n).map(|i| f.pkeep[i] && crate::own::idle(p, &p.funcs[i], &f.lent[i])).collect();
        f.arenas();
        f
    }
    /// `idle` and `asks` after `pkeep`
    fn arenas(&mut self) {
        // one that they call may not take an arena either
        loop {
            let gone: Vec<usize> = (0..self.idle.len()).filter(|i| self.idle[*i] && self.links.calls[*i].iter().any(|g| self.pkeep[*g] && !self.idle[*g])).collect();
            if gone.is_empty() {
                break;
            }
            gone.into_iter().for_each(|i| self.idle[i] = false);
        }
        self.asks = self.links.calls.iter().map(|c| c.iter().any(|g| self.pkeep[*g])).collect();
    }
    /// `fn kill(w: World, id: int) { remove(w.all, id) }` keeps nothing, but it may free what it takes out in the arena of
    /// its caller: it is one of `pkeep` too, and so is one that calls it with data of its own caller. Before `closed_calls`, which changes `keeps`. Not
    /// under `--hot`, where loops do not let functions free (`own::dcalls`) and a new body may remove nothing.
    pub fn removers(mut self, p: &Prog) -> Self {
        let mut may: Vec<bool> = (0..p.funcs.len()).map(|i| !self.funcs[i].keeps && may_take(&p.funcs[i]) && self.stores[i].is_empty()).collect();
        let mut callers = vec![vec![]; p.funcs.len()];
        self.links.calls.iter().enumerate().for_each(|(i, c)| c.iter().for_each(|g| callers[*g].push(i)));
        let mut todo: Vec<usize> = (0..p.funcs.len()).collect();
        while let Some(i) = todo.pop() {
            if may[i] && crate::own::removes(p, &self.values, &p.funcs[i].body, &self.removes, &|e| self.links.young(i, e)) {
                (may[i], self.pkeep[i], self.removes[i]) = (false, true, true);
                todo.extend(&callers[i]);
            }
        }
        self.arenas();
        self
    }
    /// What function `g` may free in the arena that its caller gives it
    pub fn kdrops(&self, p: &Prog, g: usize) -> &crate::own::Drops {
        self.kdrops[g].get_or_init(|| crate::own::kdrops_of(p, self, g))
    }
    /// The functions that keep only through stores into their parameters' data (see `pkeep`): the largest set
    /// where each one, with the calls of the others allowed, keeps nothing else, and stores only values that
    /// `own::dyn_ok` accepts.
    fn param_keepers(&self, p: &Prog, owns: Vec<Ids>, lend: bool) -> (Vec<bool>, Vec<crate::own::Lent>) {
        let n = p.funcs.len();
        let found: Vec<Option<crate::own::Lent>> = (0..n)
            .map(|i| {
                let f = &p.funcs[i];
                let may = self.funcs[i].keeps && may_take(f) && self.stores[i].is_empty();
                may.then(|| crate::own::dyn_ok(p, f, &owns[i], &self.values, &|e| self.links.young(i, e))).flatten().filter(|l| lend || l.types.is_empty())
            })
            .collect();
        let mut pk: Vec<bool> = found.iter().map(|l| l.is_some()).collect();
        let mut lent: Vec<_> = found.into_iter().map(|l| l.unwrap_or_default()).collect();
        // look again at a function when one that it calls has left the set, or stores more of what it gets as it is
        let mut callers = vec![vec![]; n];
        let mut first = true;
        let mut todo: Vec<usize> = (0..n).filter(|i| pk[*i]).collect();
        while !todo.is_empty() {
            let mut gone = vec![];
            for i in std::mem::take(&mut todo) {
                if !pk[i] {
                    continue;
                }
                let mut l = Look { own: owns[i].clone(), calls: vec![], known: &|f| self.funcs[f], trust: Some(vec![]), pkeep: &pk, caps_mine: false, stores: &self.stores, values: &self.values, young: &|e| self.links.young(i, e), links: Some(&self.links), quiet: &self.quiet };
                let mut keeps = l.block(&p.funcs[i].body).keeps;
                let trust = l.trust.take().unwrap_or_default();
                keeps |= first && !crate::own::seen(&p.funcs[i].body, &trust);
                let more = crate::own::lends(&p.funcs[i], &trust, &lent);
                keeps |= more.is_none();
                if first {
                    l.calls.iter().for_each(|g| callers[*g].push(i));
                }
                if keeps {
                    pk[i] = false;
                    lent[i] = Default::default();
                    gone.push(i);
                } else if let Some(more) = more.filter(|m| !m.is_subset(&lent[i].params)) {
                    lent[i].params.extend(more);
                    gone.push(i);
                }
            }
            first = false;
            for g in gone {
                todo.extend(&callers[g]);
            }
        }
        (pk, lent)
    }
    /// What is known about function `i`, and whether it frees what it made when it returns (hot reload, src/hot.rs).
    pub fn info(&self, i: usize) -> (Info, bool) {
        (self.funcs[i], self.tidy[i])
    }
    /// Does the function make texts, arrays and so on itself or in functions that leave them behind?
    pub fn makes(&self, i: usize) -> bool {
        self.tidy[i] || self.funcs[i].makes
    }
    /// Does function `i` take Objective-C objects, itself or in functions it calls? Then a tidy one gets an
    /// autorelease pool that its region pops (spec/modules/objc.md).
    pub fn objc(&self, i: usize) -> bool {
        self.funcs[i].objc
    }
    /// What function `i` does at its start because C may call it as a callback.
    pub fn back(&self, i: usize) -> &Back {
        &self.back[i]
    }
    /// The same for a loop body that frees its rounds: a pool per round.
    pub fn objc_body(&self, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        let mut l = Look { own: Ids::default(), calls: vec![], known: &|f| self.funcs[f], trust: None, pkeep: &[], caps_mine: false, stores: &self.stores, values: &self.values, young: &|_| false, links: None, quiet: &self.quiet };
        let i = l.block(body);
        cond.map_or(i, |c| i.and(l.expr(c))).objc
    }
    /// True when a loop can free at the start of every round what the round before made. A `return` in the loop
    /// may still give such a thing back, because it ends the loop first.
    pub fn cleans(&self, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        self.cleans_making(cond, body, false)
    }
    /// The same for a loop that makes something in each round outside its body too: `for w in split(s, sep)`, whose
    /// pieces tn_split_next makes (own::lazy_split). Each round may then free its piece when the body keeps nothing.
    pub fn cleans_making(&self, cond: Option<&Expr>, body: &[Stmt], made: bool) -> bool {
        let own = own_vars(body);
        if sets_outer(body, &mut HashSet::new(), &self.values) {
            return false;
        }
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], trust: None, pkeep: &[], caps_mine: false, stores: &self.stores, values: &self.values, young: &|e| self.links.young_in(crate::links::name(body), e), links: Some(&self.links), quiet: &self.quiet };
        let i = l.block(body);
        let i = cond.map_or(i, |c| i.and(l.expr(c)));
        (i.makes || made) && !i.keeps
    }
    /// For a loop that does not clean: would it, if the stores into older data were made safe that this gives (their
    /// addresses, see `Look::trust`)? `older`: a variable of the body whose data counts as older than the loop (`born`
    /// in own.rs).
    pub fn cleans_but_stores(&self, cond: Option<&Expr>, body: &[Stmt], older: Option<usize>) -> Option<Vec<usize>> {
        let mut own = own_vars(body);
        own.retain(|v| Some(*v) != older);
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], trust: Some(vec![]), pkeep: &self.pkeep, caps_mine: false, stores: &self.stores, values: &self.values, young: &|e| self.links.young_in(crate::links::name(body), e), links: Some(&self.links), quiet: &self.quiet };
        let keeps = l.block(body).keeps || cond.is_some_and(|c| l.expr(c).keeps);
        if keeps { None } else { l.trust }
    }
    pub fn values(&self) -> &Vals {
        &self.values
    }
    /// What a loop body leaves alone, or None when it may change the length of some array from outside.
    pub fn steady(&self, body: &[Stmt]) -> Option<Steady> {
        let own = own_vars(body);
        let mut l = Look { own, calls: vec![], known: &|f| self.funcs[f], trust: None, pkeep: &[], caps_mine: false, stores: &self.stores, values: &self.values, young: &|_| false, links: None, quiet: &self.quiet };
        if l.block(body).resizes {
            return None;
        }
        let mut s = Steady { changed: HashSet::new(), rows: l.calls.iter().all(|f| self.funcs[*f].pure), inner: true, size: 0 };
        s.block(body);
        Some(s)
    }
    /// For an expression in a place where no local array may be changed, such as an inline function.
    pub fn expr(&self, e: &Expr) -> Info {
        Look { own: Ids::default(), calls: vec![], known: &|f| self.funcs[f], trust: None, pkeep: &[], caps_mine: false, stores: &self.stores, values: &self.values, young: &|_| false, links: None, quiet: &self.quiet }.expr(e)
    }
}

/// May this function take the arena of its caller?
fn may_take(f: &Func) -> bool {
    f.ext.is_none() && !f.is_test && f.name != "main" && !f.name.ends_with(" parallel for") && !f.name.ends_with(" parallel line")
}
/// The function types in a type
fn fn_types(t: &Ty, out: &mut HashSet<Ty>) {
    match t {
        Ty::Fn(ps, r) => {
            out.insert(t.clone());
            ps.iter().for_each(|x| fn_types(x, out));
            fn_types(r, out);
        }
        Ty::Arr(x) => fn_types(x, out),
        Ty::Map(k, v) => {
            fn_types(k, out);
            fn_types(v, out);
        }
        _ => {}
    }
}

/// All types of function values that a value of type `t` can hold, also through structs and enums
fn fn_types_deep(p: &Prog, t: &Ty, seen: &mut HashSet<Ty>, out: &mut HashSet<Ty>) {
    if !seen.insert(t.clone()) {
        return;
    }
    match t {
        Ty::Fn(ps, r) => {
            out.insert(t.clone());
            ps.iter().chain([&**r]).for_each(|x| fn_types_deep(p, x, seen, out));
        }
        Ty::Arr(x) | Ty::Handle(_, x) => fn_types_deep(p, x, seen, out),
        Ty::Map(k, v) => [k, v].into_iter().for_each(|x| fn_types_deep(p, x, seen, out)),
        Ty::Struct(i) => p.structs[*i].tys.iter().for_each(|x| fn_types_deep(p, x, seen, out)),
        Ty::Enum(i, _) => p.enums[*i].variants.iter().flat_map(|v| &v.tys).for_each(|x| fn_types_deep(p, x, seen, out)),
        _ => {}
    }
}

/// The functions that the program makes function values, with the type of the value (a call of a function value
/// can only reach one of them), and the types of the function values that it calls.
fn made_values(p: &Prog) -> (Vec<(Ty, usize)>, HashSet<Ty>) {
    type Out = (Vec<(Ty, usize)>, HashSet<Ty>);
    fn go(e: &Expr, out: &mut Out) {
        match &e.k {
            EK::Func(f) | EK::Closure(f, _) => out.0.push((e.ty.clone(), *f)),
            EK::CallFn(g, _) => {
                out.1.insert(g.ty.clone());
            }
            _ => {}
        }
        parts(e, &mut |x| go(x, out));
    }
    fn block(b: &[Stmt], out: &mut Out) {
        for s in b {
            exprs(s).iter().for_each(|e| go(e.0, out));
            blocks(s).into_iter().for_each(|b| block(b, out));
        }
    }
    let mut out = (vec![], HashSet::new());
    p.funcs.iter().for_each(|f| block(&f.body, &mut out));
    p.globals.iter().for_each(|g| go(&g.val, &mut out));
    out
}

/// How many copies of a small recursive function to put into itself: a call costs more than the rest of its work.
pub fn unroll(i: usize, f: &Func) -> usize {
    let (mut calls, mut size) = (0, 0);
    if !count_calls(&f.body, i, &mut calls, &mut size, false) || calls == 0 || calls > 3 {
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
/// A short-circuit test inside a loop can skip a whole recursive search.
/// Keep its call out of the copies that the C compiler may unroll again.
fn count_calls(b: &[Stmt], i: usize, calls: &mut usize, size: &mut usize, in_loop: bool) -> bool {
    fn expr(e: &Expr, i: usize, calls: &mut usize, size: &mut usize) {
        *size += 1;
        *calls += matches!(e.k, EK::Call(_, _, _, Callee::User(f)) if f == i) as usize;
        *size += matches!(e.k, EK::Fun(..)) as usize * 1000; // has a loop, so calls cost little in comparison
        parts(e, &mut |x| expr(x, i, calls, size));
    }
    for s in b {
        *size += 1;
        exprs(s).into_iter().for_each(|e| expr(e.0, i, calls, size));
        if in_loop {
            if let SK::If(Expr { k: EK::Bin(Op::And | Op::Or, _, rhs), .. }, ..) = &s.k {
                if matches!(rhs.k, EK::Call(_, _, _, Callee::User(id)) if id == i) {
                    return false;
                }
            }
        }
        let nested = in_loop || matches!(s.k, SK::For(..) | SK::Each(..) | SK::While(..));
        if !blocks(s).into_iter().all(|b| count_calls(b, i, calls, size, nested)) {
            return false;
        }
    }
    true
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
        match &e.k {
            EK::Fun(ps, _) => {
                self.inner = false;
                self.changed.extend(ps.iter().map(|p| p.2));
            }
            EK::Match(m) if m.arms.iter().any(|a| !a.body.is_empty()) => {
                self.inner = false;
                self.changed.extend(declared(m));
            }
            _ => {}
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
        if let EK::Match(m) = &e.k {
            expr(&m.on, always, f);
            for a in &m.arms {
                items(&a.body, false, f);
                a.value.iter().for_each(|x| expr(x, false, f));
            }
            return;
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
        // loads and stores of vectors
        crate::lint::walk(body, &mut |x| {
            // bytes of a text: its length never changes, but behind a store clang would read it again
            if let crate::lint::Node::Expr(Expr { k: EK::Index(a, _), .. }) = x {
                vars.extend(var(a).filter(|v| self.locals[*v] == Ty::Str && !s.changed.contains(v)));
            }
            let crate::lint::Node::Expr(Expr { k: EK::Call(_, _, args, Callee::User(f)), .. }) = x else { return };
            if self.p.std_at(self.p.funcs[*f].sp) == Some("simd") {
                vars.extend(args.iter().filter(|a| matches!(a.ty, Ty::Arr(_))).filter_map(var).filter(|v| !s.changed.contains(v)));
            }
        });
        for v in vars {
            if self.head(&format!("v{v}")).is_none() {
                self.n += 1;
                let n = self.n;
                let items = if self.locals[v] == Ty::Str { "d" } else { "p" };
                self.line(format!("int64_t l{n} = v{v}->len; void *d{n} = (void *)v{v}->{items};"));
                self.heads.push((format!("v{v}"), n));
            }
        }
        before
    }
    pub fn head(&self, a: &str) -> Option<usize> {
        self.heads.iter().find(|h| h.0 == a).map(|h| h.1)
    }

    /// An ascending int loop with array stores and one final index update.
    /// For a positive step every visited index is in [start, end). The last
    /// update may overshoot, so check end - 1 + step in 64 bits as well.
    pub fn in_stride(&mut self, cond: &Expr, body: &[Stmt], s: &Steady) -> Option<(String, Sure, *const Expr)> {
        let EK::Bin(op @ (Op::Lt | Op::Le), index, limit) = &cond.k else { return None };
        let (last, stores) = body.split_last()?;
        let SK::Assign(dst, Some(Op::Add), step) = &last.k else { return None };
        let i = var(index)?;
        let fixed = |e: &Expr| e.ty == Ty::Int && (matches!(e.k, EK::Int(_)) || var(e).is_some_and(|v| !s.changed.contains(&v)));
        if self.locals[i] != Ty::Int || var(dst)? != i || !fixed(limit) || !fixed(step) || stores.is_empty() {
            return None;
        }
        for store in stores {
            let SK::Assign(place, _, value) = &store.k else { return None };
            let EK::Index(a, _) = &place.k else { return None };
            if var(a).is_none() || !matches!(a.ty, Ty::Arr(_)) || !value.is_simple() {
                return None;
            }
        }
        let start = format!("v{i}");
        let end = format!("((int64_t){} + {})", self.expr(limit), i32::from(*op == Op::Le));
        let delta = self.expr(step);
        let (fits, sure) = self.in_range(i, &start, &end, body, s)?;
        let guard = format!("{delta} > 0 && {end} - 1 + {delta} <= INT32_MAX && {fits}");
        Some((guard, sure, step as *const Expr))
    }
    /// For a small innermost loop `for v in a..b`: the condition under which all its items `x[v + c]` and
    /// `x[v * k + c]`, with a literal k, are in range; k is -1 in `x[c - v]`.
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
            let Some((c, k)) = self.offset(i, v, (a, b), &changed, &mut need) else { continue };
            let (a, b) = span(k, a, b);
            let (len, data) = match &x.k {
                EK::Var(_, a) if !changed.contains(a) => match self.head(&format!("v{a}")) {
                    Some(h) => (format!("l{h}"), format!("d{h}")),
                    None => continue,
                },
                EK::Field(p, _, _, k) if s.rows && var(p).is_some_and(|p| !changed.contains(&p)) => {
                    let Ty::Struct(si) = p.ty else { continue };
                    let f = self.fld(si, *k);
                    let v = var(p).unwrap();
                    // a deleted struct has no array here, so the loop with all checks runs and stops at the use
                    self.row(match self.live_mark(si) {
                        Some(off) => format!("(int32_t)TN_HD(v{v}, {off})->mark < 0 ? 0 : v{v}->{f}"),
                        None => format!("v{v}->{f}"),
                    })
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
    /// The c, as 64 bits, and the k in `v * k + c`. `need` gets the conditions for no overflow in between for v from a to b-1.
    fn offset(&mut self, e: &Expr, v: usize, (a, b): (&str, &str), changed: &HashSet<usize>, need: &mut Vec<String>) -> Option<(String, i64)> {
        if !matches!(e.ty, Ty::Int | Ty::Long) {
            return None;
        }
        let (op, x, c, l, r) = match &e.k {
            EK::Var(_, id) if *id == v => return Some(("INT64_C(0)".into(), 1)),
            EK::Widen(x) => return self.offset(x, v, (a, b), changed, need),
            EK::Bin(op @ (Op::Add | Op::Sub), l, r) if constant(r, changed) => (*op, l, r, l, r),
            EK::Bin(Op::Add, l, r) if constant(l, changed) => (Op::Add, r, l, l, r),
            // backwards, as in `x[n - 1 - i]`
            EK::Bin(Op::Sub, l, r) if constant(l, changed) => {
                let (x, k) = self.offset(r, v, (a, b), changed, need)?;
                let c = self.fixed(l, need);
                let t = self.tmp(&Ty::Long, format!("{c} - {x}"));
                if overflows(Op::Sub, &e.ty, l.rg, r.rg) {
                    let (a, b) = span(-k, a, b);
                    need.push(format!("tn_fits_int({t}, {a}, {b})"));
                }
                return Some((t, -k));
            }
            // ints only: with k below 2^16 nothing here leaves 64 bits
            EK::Bin(Op::Mul, l, r) if e.ty == Ty::Int => {
                let (x, by) = match (&l.k, &r.k) {
                    (_, EK::Int(by)) => (l, *by as i64),
                    (EK::Int(by), _) => (r, *by as i64),
                    _ => return None,
                };
                if !(1..1 << 8).contains(&by) {
                    return None;
                }
                let (c, k) = self.offset(x, v, (a, b), changed, need)?;
                let k = k * by;
                if k.abs() >= 1 << 16 {
                    return None;
                }
                let t = self.tmp(&Ty::Long, format!("{c} * {by}"));
                if overflows(Op::Mul, &e.ty, l.rg, r.rg) {
                    let (a, b) = span(k, a, b);
                    need.push(format!("tn_fits_int({t}, {a}, {b})"));
                }
                return Some((t, k));
            }
            _ => return None,
        };
        let (x, k) = self.offset(x, v, (a, b), changed, need)?;
        let (a, b) = span(k, a, b);
        let c = self.fixed(c, need);
        let t = self.tmp(&Ty::Long, format!("{x} {} {c}", if op == Op::Add { "+" } else { "-" }));
        if overflows(op, &e.ty, l.rg, r.rg) {
            need.push(format!("tn_fits_int({t}, {a}, {b})"));
        }
        Some((t, k))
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
/// Where `v * k` begins and ends for v from a to b-1: the least value, and one more than the greatest.
fn span(k: i64, a: &str, b: &str) -> (String, String) {
    if k == 1 {
        return (a.into(), b.into());
    }
    if k < 0 {
        return (format!("((int64_t)({b}) - 1) * {k}"), format!("(int64_t)({a}) * {k} + 1"));
    }
    (format!("(int64_t)({a}) * {k}"), format!("((int64_t)({b}) - 1) * {k} + 1"))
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
        let (mut round, mut end) = (String::new(), String::new()); // the region, for `delete`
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
                (round, end) = self.region();
            }
            let kept = if sink == Sink::Items || floats { Sink::Items } else { sink };
            match kept {
                Sink::Items if packed => self.line(format!("int64_t k{n} = base + *acc;")),
                Sink::Sum => self.line(format!("{rt} t{n} = *acc;")),
                _ => {}
            }
            self.line(format!("for (int64_t i{n} = lo; i{n} < hi; i{n}++) {{"));
            if clean {
                self.line(format!("tn_release(m{n});{round}"));
            }
            self.steps(&p, b, kept, n, &first, packed, &format!("{{ *acc = 1;{end} return; }}"));
            if clean {
                self.line(format!("tn_release(m{n});{end}"));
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
            (round, end) = self.region();
        }
        self.line(format!("for (int64_t i{n} = 0; i{n} < n{n}; i{n}++) {{"));
        if clean {
            self.line(format!("tn_release(m{n});{round}"));
        }
        let found = format!("{{ t{n} = {}; break; }}", (sink == Sink::Any) as i32);
        self.steps(&p, b, sink, n, &first, packed, &found);
        if clean {
            self.line(format!("tn_release(m{n});{end}"));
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
        let (begin, end) = if i.makes && self.p.has_delete() { ("int64_t dr = tn_del_in();\n", "tn_del_out(dr);\n") } else { ("", "") };
        self.top += &format!("{c}}} c{n};\n{w}{mark}{begin}{work}uint8_t r = {r};\n{free}{end}return r;\n}}\nTN_SORT_BY(s{n}, {t}, c{n}, l{n})\n");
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
    match &e.k {
        EK::Fun(ps, _) => bound.extend(ps.iter().map(|p| p.2)),
        EK::Match(m) => bound.extend(declared(m)),
        _ => {}
    }
    parts(e, &mut |x| free_vars(x, bound, out));
    bound.truncate(n);
}
/// Parameters of inline functions and variables of blocks inside `e`
fn bound_vars(e: &Expr, out: &mut Vec<usize>) {
    match &e.k {
        EK::Fun(ps, _) => out.extend(ps.iter().map(|p| p.2)),
        EK::Match(m) => out.extend(declared(m)),
        _ => {}
    }
    parts(e, &mut |x| bound_vars(x, out));
}

/// A function value of type fn([int]) -> int that keeps what it gets, so that calls of that type are not quiet
/// (Facts::with) and the tests below see private_calls alone.
#[cfg(all(test, not(target_family = "wasm")))]
const LOUD: &str = "fn add(all: [[int]], row: [int]) -> int { push(all, row)\n return 0 }\nfn hold(all: [[int]]) -> int { return apply(row => add(all, row)) }";

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn isolated_struct_parameters() {
    for (field, clean) in [("int", true), ("ptr", false), ("[int]", false), ("str", true), ("str", false), ("Nested", false)] {
        let source = format!(r#"
struct Nested {{ value: int }}
struct Config {{
    count: int
    extra: {field}
}}
fn apply(read: fn([int]) -> int) -> int {{ return read(array(64, 1)) }}
{LOUD}
fn score(cfg: Config) -> int {{
    let part = apply(row => pop(row)+cfg.count)
    cfg.count += 1
    return part+1
}}
fn main() {{}}
"#, LOUD = LOUD);
        let source = if field == "str" && !clean {
            source + r#"
fn save(alias: Config, n: int) {
    if n > 0 { alias.extra += str(n) }
}
"#
        } else { source };
        let name = "config.fdg";
        let mut files = crate::modules::Files::read(name, [(name.into(), source)].into()).unwrap();
        let p = files.front().ok().unwrap();
        let id = p.funcs.iter().position(|f| f.name == "score").unwrap();
        for fixed in [false, true] {
            for facts in [Facts::new(&p).closed_calls(&p, fixed), Facts::interpreted(&p, fixed)] {
                assert_eq!(facts.tidy[id], fixed && clean, "{field}, fixed={fixed}");
                assert_eq!(facts.info(id).0.keeps, !(fixed && clean), "{field}, fixed={fixed}");
            }
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn isolated_callback_rounds() {
    fn check(prefix: &str, body: &str, fixed: bool, clean: bool) {
        let source = format!(r#"{prefix}
struct Handler {{ read: fn([int]) -> int }}
fn call(h: Handler) -> int {{ return h.read(array(64, 1)) }}
{LOUD_HANDLER}
fn isolated() -> int {{ return call(Handler {{ read: row => {body} }}) }}
fn read_text(s: str) -> int {{
    let a = call(Handler {{ read: row => len(s)+{body} }})
    return a+1
}}
fn keep_text(s: str) -> str {{
    return s+str(call(Handler {{ read: row => len(s)+{body} }}))
}}
fn offset(n: int, b: bool) -> int {{
    if b {{ return call(Handler {{ read: row => n+{body} }}) }}
    return 0
}}
fn main() {{
    for i in 0..10 {{ print(isolated()) }}
    for i in 0..10 {{ print(offset(i, true)) }}
    print(read_text("label"))
    print(keep_text("label"))
}}
"#, LOUD_HANDLER = "fn add(all: [[int]], row: [int]) -> int { push(all, row)\n return 0 }\nfn hold(all: [[int]]) -> int { return call(Handler { read: row => add(all, row) }) }");
        let name = "callback.fdg";
        let mut files = crate::modules::Files::read(name, [(name.into(), source)].into()).unwrap();
        let p = files.front().ok().unwrap();
        let main = p.funcs.iter().find(|f| f.name == "main").unwrap();
        let rounds: Vec<_> = main.body.iter().filter_map(|s| match &s.k {
            SK::For(_, _, _, _, b, _) => Some(b),
            _ => None,
        }).collect();
        assert_eq!(rounds.len(), 2);
        let call = p.funcs.iter().position(|f| f.name == "call").unwrap();
        for facts in [Facts::new(&p), Facts::heap(&p)] {
            let facts = facts.closed_calls(&p, fixed);
            for round in &rounds {
                assert_eq!(facts.cleans(None, round), clean, "{prefix}");
            }
            assert!(facts.info(call).0.keeps);
            let id = |name| p.funcs.iter().position(|f| f.name == name).unwrap();
            assert_eq!(facts.tidy[id("read_text")], clean, "{prefix}");
            assert!(!facts.tidy[id("keep_text")]);
            assert!(!facts.tidy[id("offset")]);
        }
        let interp = Facts::interpreted(&p, fixed);
        for name in ["isolated", "offset", "read_text"] {
            let i = p.funcs.iter().position(|f| f.name == name).unwrap();
            assert_eq!(interp.tidy[i], clean, "{prefix} {name}");
            assert_eq!(interp.info(i).0.makes, !clean, "{prefix} {name}");
        }
        assert!(interp.info(call).0.keeps);
        assert!(!interp.tidy[p.funcs.iter().position(|f| f.name == "keep_text").unwrap()]);
    }
    check("", "len(row)", true, true);
    check("", "len(row)", false, false);
    check("use math", "len(row)+int(math.cos(0.0))", true, true);
    check("extern fn cos(x: f64) -> f64", "len(row)+int(cos(0.0))", true, false);
    check("let bonus: int = 1\nvar visits = 0\nfn visit() -> int { visits += 1\nreturn bonus }", "len(row)+visit()", true, true);
    check("var count = 0\nvar saved = \"\"\nfn save(a: [int]) -> int { saved = str(a[0])\nreturn len(a) }", "save(row)", true, false);
    check("var saved: [int] = []\nfn save(a: [int]) -> int { saved = a\nreturn len(a) }", "save(row)", true, false);
    check("link \"c\"\nextern fn getpid() -> int", "len(row)", true, false);
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn guarded_search_in_loop() {
    let source = r#"
fn any_left(n: int) -> bool {
    for k in 0..n {
        if k>0 {
            if k==1||any_left(k-1) { return true }
        }
    }
    return false
}
fn all_left(n: int) -> bool {
    var k = n
    while k>0 {
        k -= 1
        if k>0&&all_left(k) { return true }
    }
    return false
}
fn plain(n: int) -> bool {
    for k in 0..n {
        if plain(k) { return true }
    }
    return false
}
fn left(n: int) -> bool {
    for k in 0..n {
        if left(k)||k==1 { return true }
    }
    return false
}
fn outside(n: int) -> bool {
    for k in 0..n { print(k) }
    if n==0||outside(n-1) { return true }
    return false
}
fn main() {}
"#;
    let name = "guarded.fdg";
    let mut files = crate::modules::Files::read(name, [(name.into(), source.into())].into()).unwrap();
    let p = files.front().unwrap_or_else(|errs| panic!("{}", crate::diag::report(&files, &errs)));
    let copies = |name| {
        let i = p.funcs.iter().position(|f| f.name == name).unwrap();
        unroll(i, &p.funcs[i])
    };
    assert_eq!(copies("any_left"), 0);
    assert_eq!(copies("all_left"), 0);
    for f in ["plain", "left", "outside"] {
        assert!(copies(f) > 0, "{f}");
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn isolated_array_parameters() {
    for (field, extra, clean) in [
        ("long", "", true),
        ("long", "fn other(xs: [int]) { push(xs, 1) }", true),
        ("long", "fn extend(xs: [long]) { let alias = xs\n push(alias, 1) }", false),
        ("long", "fn extend(xs: [long]) { if len(xs)==0 { insert(xs, 0, 1) } }", false),
        ("long", "struct Box { xs: [long] }\nfn extend(b: Box) { push(b.xs, 1) }", false),
        ("[long]", "", false),
        ("str", "", false),
        ("ptr", "", false),
    ] {
        let source = format!(r#"
fn apply(read: fn([int]) -> int) -> int {{ return read(array(64, 1)) }}
{LOUD}
fn score(xs: [{field}]) -> int {{
    let part = apply(row => len(row)+len(xs))
    return part+1
}}
{extra}
fn main() {{}}
"#, LOUD = LOUD);
        let name = "array.fdg";
        let mut files = crate::modules::Files::read(name, [(name.into(), source)].into()).unwrap();
        let p = files.front().unwrap_or_else(|_| panic!("invalid {field} {extra}"));
        let i = p.funcs.iter().position(|f| f.name == "score").unwrap();
        for fixed in [false, true] {
            for facts in [Facts::new(&p).closed_calls(&p, fixed), Facts::interpreted(&p, fixed)] {
                assert_eq!(facts.tidy[i], fixed && clean, "{field} {extra}, fixed={fixed}");
                assert_eq!(facts.info(i).0.keeps, !(fixed && clean), "{field} {extra}, fixed={fixed}");
            }
        }
    }
}

/// A call of a function value keeps nothing only in code that stays as it is: with --hot or in a library, later code
/// could make a value of the same type that keeps what it gets.
#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn quiet_callbacks_only_in_fixed_code() {
    let source = "fn apply(read: fn([int]) -> int) -> int { return read(array(64, 1)) }\nfn score(n: int) -> int { return apply(row => len(row)+n)+1 }\nfn main() {}\n";
    let name = "quiet.fdg";
    let mut files = crate::modules::Files::read(name, [(name.into(), source.into())].into()).unwrap();
    let p = files.front().ok().unwrap();
    let apply = p.funcs.iter().position(|f| f.name == "apply").unwrap();
    for fixed in [false, true] {
        for facts in [Facts::new(&p).closed_calls(&p, fixed), Facts::interpreted(&p, fixed)] {
            assert_eq!(facts.quiet.is_empty(), !fixed, "fixed={fixed}");
            assert_eq!(facts.info(apply).0.keeps, !fixed, "fixed={fixed}");
        }
    }
}
