//! Release backend: runs several rounds of an outer loop side by side inside one inner loop (unroll-and-jam).
//!
//!     for k in 0..n { let x = a[k]  for j in 0..m { c[j] += x*b[k*m+j] } }
//!
//! reads and writes every c[j] n times. With four rounds of k in one j loop c[j] stays in a register for four
//! steps. Every item still sees the same operations in the same order, so floats give the same bits. Where the
//! inner loop adds up a float, whose order C compilers must keep, several sums now grow side by side.
//!
//! How it works, in four parts that do not trust each other:
//! - `scan` accepts only a nest of `for` loops whose bodies are `let`s and assignments of numbers: no calls, no
//!   `if`, nothing that can fail except an index or the int arithmetic that leads to one. Such a loop cannot
//!   change the length of an array or what an array of arrays holds.
//! - `plan` decides whether jamming pays, and lists the facts that make it right (`Fact`).
//! - `checked` looks at the plan, the original and the copies again: every copy must be the original with other
//!   names, every index must mean what the plan says, and each pair of accesses that the new order could swap must
//!   have a fact that keeps them apart. If it finds a gap, the loop stays as it is.
//! - `jam` writes C that tests the facts at run time, before the first of the rounds. A test changes nothing and
//!   covers all indexes of these rounds, so errors come only from the original loop, which stays for the last
//!   rounds and for a failed test.
//! Off in debug builds, with FLEDGE_NO_JAM=1 in the environment of the compiler, and with ON = false. See spec/tools.md.
use crate::ast::*;
use crate::cgen::C;
use crate::fast::{exprs, parts, var, Sure};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// false: no program gets jammed loops (the quick way out if the pass is found to be wrong)
/// tests/jam.sh then fails where it counts jammed loops: say so there in the same commit
pub const ON: bool = true;

/// The fewest rounds of the innermost loop for which the test before it is worth its time.
const INNER: i64 = 8;

/// `b` with calls of small functions that only compute a value replaced by their code, as `let`s before the statement
/// with variables from `next` on. Only the jammed copies use it: in them nothing can fail, so it does not matter that
/// a `let` runs earlier than the call did.
fn inlined(p: &Prog, b: &[Stmt], next: &mut usize, deep: usize) -> Option<Vec<Stmt>> {
    fn expr(p: &Prog, e: &mut Expr, next: &mut usize, out: &mut Vec<Stmt>, deep: usize) -> Option<()> {
        match &mut e.k {
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => expr(p, x, next, out, deep),
            EK::Bin(_, l, r) | EK::Index(l, r) => {
                expr(p, l, next, out, deep)?;
                expr(p, r, next, out, deep)
            }
            EK::Call(_, sp, a, to) => {
                a.iter_mut().try_for_each(|x| expr(p, x, next, out, deep))?;
                let Callee::User(f) = *to else { return Some(()) };
                let f = &p.funcs[f];
                let (last, lets) = f.body.split_last()?;
                let SK::Return(Some(value)) = &last.k else { return None };
                if deep == 0 || out.len() > 40 || f.ext.is_some() || lets.len() > 8 || !lets.iter().all(|s| matches!(s.k, SK::Let(..))) {
                    return None;
                }
                let mut m = Names::new();
                let mut own = vec![];
                for (k, x) in std::mem::take(a).into_iter().enumerate() {
                    m.insert(k, *next);
                    own.push(Stmt { k: SK::Let(String::new(), *sp, *sp, false, None, x, *next), sp: *sp });
                    *next += 1;
                }
                for s in lets {
                    let SK::Let(.., id) = &s.k else { unreachable!() };
                    m.insert(*id, *next);
                    *next += 1;
                }
                let mut value = value.clone();
                rename(&mut value, &m);
                value.ty = e.ty.clone();
                out.append(&mut own);
                out.append(&mut inlined(p, &copy(lets, &m), next, deep - 1)?);
                expr(p, &mut value, next, out, deep - 1)?;
                *e = value;
                Some(())
            }
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Var(..) => Some(()),
            _ => None,
        }
    }
    let mut out = vec![];
    for s in b {
        let mut s = s.clone();
        match &mut s.k {
            SK::Let(.., e, _) => expr(p, e, next, &mut out, deep)?,
            SK::Assign(l, _, r) => {
                expr(p, l, next, &mut out, deep)?;
                expr(p, r, next, &mut out, deep)?;
            }
            SK::For(_, _, a, b, body, _) => {
                expr(p, a, next, &mut out, deep)?;
                expr(p, b, next, &mut out, deep)?;
                *body = inlined(p, body, next, deep)?;
            }
            _ => return None,
        }
        out.push(s);
    }
    Some(out)
}

/// Something with the same value during the whole nest, or a loop variable of it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Leaf {
    Var(usize),
    /// an entry of `Scan::opaque`
    Opaque(usize),
}
/// A sum of products of leaves, each with a literal factor.
#[derive(Clone, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
struct Poly(BTreeMap<Vec<Leaf>, i64>);
impl Poly {
    fn lit(v: i64) -> Poly {
        Poly(if v == 0 { BTreeMap::new() } else { [(vec![], v)].into() })
    }
    fn leaf(l: Leaf) -> Poly {
        Poly([(vec![l], 1)].into())
    }
    fn add(&self, o: &Poly, sign: i64) -> Option<Poly> {
        let mut p = self.0.clone();
        for (m, c) in &o.0 {
            let e = p.entry(m.clone()).or_insert(0);
            *e = e.checked_add(c.checked_mul(sign)?)?;
        }
        p.retain(|_, c| *c != 0);
        Some(Poly(p))
    }
    fn mul(&self, o: &Poly) -> Option<Poly> {
        let mut p = Poly::default();
        for (m, c) in &self.0 {
            for (n, d) in &o.0 {
                let mut k = [&m[..], &n[..]].concat();
                k.sort();
                p = p.add(&Poly([(k, c.checked_mul(*d)?)].into()), 1)?;
            }
        }
        Some(p)
    }
    fn has(&self, v: usize) -> bool {
        self.0.keys().any(|m| m.contains(&Leaf::Var(v)))
    }
    /// What `v` is multiplied with; None when v itself is in there.
    fn coef(&self, v: usize) -> Option<Poly> {
        let mut p = BTreeMap::new();
        for (m, c) in &self.0 {
            let rest: Vec<Leaf> = m.iter().copied().filter(|l| *l != Leaf::Var(v)).collect();
            match m.len() - rest.len() {
                0 => {}
                1 => {
                    p.insert(rest, *c);
                }
                _ => return None,
            }
        }
        Some(Poly(p))
    }
    fn literal(&self) -> Option<i64> {
        match self.0.len() {
            0 => Some(0),
            1 => self.0.get(&vec![]).copied(),
            _ => None,
        }
    }
    /// Upper bound of the size when every leaf is at most 2^bits
    fn most(&self, bits: u32) -> f64 {
        self.0.iter().map(|(m, c)| (*c as f64).abs() * 2f64.powi(bits as i32 * m.len() as i32)).sum()
    }
}

/// What an int result lies between, for the test that it stays an int
#[derive(Clone, PartialEq, Debug)]
enum Span {
    Of(Poly),
    Known(i64, i64),
    Op(Op, Box<(Span, Span)>),
    /// divided by a positive literal
    Part(Box<Span>, i64),
}
impl Span {
    fn polys<'a>(&'a self, out: &mut Vec<&'a Poly>) {
        match self {
            Span::Of(p) => out.push(p),
            Span::Known(..) => {}
            Span::Op(_, x) => {
                x.0.polys(out);
                x.1.polys(out);
            }
            Span::Part(x, _) => x.polys(out),
        }
    }
}

/// An array: where its variable is, as text that is the same for the same place.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Base {
    Fixed(String),
    /// an item of a fixed array of arrays
    Row(String, Poly),
}
#[derive(Clone, Debug)]
struct Ref {
    base: usize,
    at: Poly,
    /// how the items are stored
    ty: Ty,
    read: bool,
    write: bool,
    /// in the innermost loop
    inner: bool,
}
/// Why two accesses in different copies cannot be swapped; tested at run time.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fact {
    /// the arrays of two bases, each in a copy, are not the same one
    Arrays((usize, usize), (usize, usize)),
    /// all items that two refs use in these rounds are apart
    Ranges(usize, usize),
    /// a ref moves on by more than it covers in one round
    Steps(usize),
    /// a ref moves in the innermost loop, so two rounds of it never meet
    Moves(usize),
}

struct Loop<'a> {
    id: usize,
    from: &'a Expr,
    to: &'a Expr,
    body: &'a [Stmt],
}
/// The only `for` in `b`, with the statements before and after it. None if there is no or more than one.
fn split(b: &[Stmt]) -> Option<(&[Stmt], Loop<'_>, &[Stmt])> {
    let k = b.iter().position(|s| matches!(s.k, SK::For(..)))?;
    let SK::For(_, _, from, to, body, id) = &b[k].k else { unreachable!() };
    Some((&b[..k], Loop { id: *id, from, to, body }, &b[k + 1..]))
}
fn literal(e: &Expr) -> Option<i64> {
    match &e.k {
        EK::Int(v) => i64::try_from(*v).ok(),
        EK::Widen(x) => literal(x),
        _ => None,
    }
}
fn number(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool)
}
/// Division or rest by something that may be 0 or -1
fn divides(op: Op, r: &Expr) -> bool {
    matches!(op, Op::Div | Op::Rem) && r.ty.is_integer() && (within((0, 0), r.rg) || within((-1, -1), r.rg) && !r.ty.unsigned())
}

/// What a nest reads and writes.
struct Scan<'a> {
    p: &'a Prog,
    /// the jammed loop first, the innermost last
    loops: Vec<usize>,
    /// `let`s of the nest with their values, and the loop body they are in (0: of the jammed loop)
    lets: HashMap<usize, (&'a Expr, usize)>,
    /// variables that an assignment changes, and the loop bodies where
    sets: HashMap<usize, Vec<usize>>,
    /// fields and lengths used in indexes
    opaque: Vec<(String, &'a Expr)>,
    /// arrays, with an expression that gives a fixed one, or the array of a row
    bases: Vec<(Base, &'a Expr)>,
    /// int results that must stay in the range of an int
    ints: Vec<Span>,
    /// the expressions that `ints` is about
    tested: HashSet<*const Expr>,
    refs: Vec<Ref>,
    /// the ref that an index expression belongs to
    of: HashMap<*const Expr, usize>,
    size: usize,
}
impl<'a> Scan<'a> {
    fn new(p: &'a Prog, u: usize, body: &'a [Stmt]) -> Option<Scan<'a>> {
        let mut s = Scan { p, tested: HashSet::new(), loops: vec![u], lets: HashMap::new(), sets: HashMap::new(), opaque: vec![], bases: vec![], ints: vec![], refs: vec![], of: HashMap::new(), size: 0 };
        s.names(body, 0)?;
        if s.sets.keys().any(|v| s.loops.contains(v)) {
            return None;
        }
        s.block(body, 0)?;
        Some(s)
    }
    /// First the variables, then everything that uses them.
    fn names(&mut self, b: &'a [Stmt], depth: usize) -> Option<()> {
        for s in b {
            match &s.k {
                SK::Let(.., e, id) => {
                    self.lets.insert(*id, (e, depth));
                }
                SK::Assign(Expr { k: EK::Var(_, id), .. }, ..) => self.sets.entry(*id).or_default().push(depth),
                SK::Assign(Expr { k: EK::Index(..), .. }, ..) => {}
                SK::For(.., body, id) if depth < 2 && self.loops.len() == depth + 1 => {
                    self.loops.push(*id);
                    self.names(body, depth + 1)?;
                }
                _ => return None,
            }
        }
        Some(())
    }
    fn block(&mut self, b: &'a [Stmt], depth: usize) -> Option<()> {
        let inner = depth + 1 == self.loops.len();
        for s in b {
            self.size += 1;
            match &s.k {
                SK::Let(.., e, _) if matches!(e.ty, Ty::Arr(_)) => {
                    self.base(e)?;
                    self.rows(e, inner)?;
                }
                SK::Let(.., e, _) if self.p.value(&e.ty).is_some() => {
                    let EK::Index(a, i) = &e.k else { return None };
                    self.rows(a, inner)?;
                    self.item(e, a, i, true, false, inner)?;
                }
                SK::Let(.., e, _) => self.value(e, inner)?,
                SK::Assign(l, op, r) => {
                    let (EK::Var(..) | EK::Index(..)) = &l.k else { return None };
                    if !number(&l.ty) {
                        return None;
                    }
                    let t = match &l.k {
                        EK::Index(a, _) => if let Ty::Arr(t) = &a.ty { (**t).clone() } else { return None },
                        _ => l.ty.clone(),
                    };
                    let rg = match op {
                        Some(op) if matches!(op, Op::And | Op::Or) || op.is_cmp() || overflows(*op, &r.ty, t.rg(), r.rg) || divides(*op, r) => return None,
                        Some(op) => op_range(*op, &r.ty, t.rg(), r.rg),
                        None => r.rg,
                    };
                    // a store that may not fit stops the program
                    if t.small() && !within(rg, t.rg()) {
                        return None;
                    }
                    if let EK::Index(a, i) = &l.k {
                        self.rows(a, inner)?;
                        self.item(l, a, i, op.is_some(), true, inner)?;
                    }
                    self.value(r, inner)?;
                }
                SK::For(_, _, a, b, body, _) => {
                    if !matches!(a.ty, Ty::Int | Ty::Long) || !matches!(b.ty, Ty::Int | Ty::Long) {
                        return None;
                    }
                    for e in [a, b] {
                        let p = self.poly(e)?;
                        if self.loops.iter().any(|v| p.has(*v)) {
                            return None; // the copies would have different rounds
                        }
                    }
                    self.block(body, depth + 1)?;
                }
                _ => return None,
            }
        }
        Some(())
    }
    /// Is variable `v` the same during the nest?
    fn still(&self, v: usize) -> bool {
        !self.loops.contains(&v) && !self.lets.contains_key(&v) && !self.sets.contains_key(&v)
    }
    /// A name for a variable, global or field that the nest does not change. It stores only numbers into
    /// arrays, so no field changes.
    fn fixed(&self, e: &Expr) -> Option<String> {
        match &e.k {
            EK::Var(_, v) if self.still(*v) => Some(format!("v{v}")),
            EK::Field(x, _, _, i) => Some(format!("{}.{i}", self.fixed(x)?)),
            EK::Call(_, _, _, Callee::Builtin(B::Globals)) => Some("G".into()),
            // what parallel code gets from outside: no other thread may change it (spec/concurrency.md)
            EK::Cap(x, off) => Some(format!("{}@{off}", self.fixed(x)?)),
            _ => None,
        }
    }
    fn opaque(&mut self, name: String, e: &'a Expr) -> Poly {
        let k = self.opaque.iter().position(|o| o.0 == name).unwrap_or_else(|| {
            self.opaque.push((name, e));
            self.opaque.len() - 1
        });
        Poly::leaf(Leaf::Opaque(k))
    }
    /// An int or long as a polynomial. Int arithmetic in it that may overflow goes to `ints`.
    fn poly(&mut self, e: &'a Expr) -> Option<Poly> {
        if !matches!(e.ty, Ty::Int | Ty::Long) {
            return None;
        }
        let (op, l, r) = match &e.k {
            EK::Int(v) => return i64::try_from(*v).ok().filter(|v| v.unsigned_abs() < 1 << 31).map(Poly::lit),
            EK::Widen(x) => return self.poly(x),
            EK::Call(_, _, a, Callee::Builtin(B::Long)) => return self.poly(&a[0]),
            EK::Call(_, _, a, Callee::Builtin(B::Len)) if matches!(a[0].ty, Ty::Arr(_)) => {
                let n = self.fixed(&a[0])?;
                return Some(self.opaque(format!("len {n}"), e));
            }
            EK::Field(..) | EK::Cap(..) => {
                let n = self.fixed(e)?;
                return Some(self.opaque(n, e));
            }
            EK::Var(_, v) if self.loops.contains(v) || self.still(*v) => return Some(Poly::leaf(Leaf::Var(*v))),
            EK::Var(_, v) if !self.sets.contains_key(v) => return self.poly(self.lets.get(v)?.0),
            EK::Neg(x) => {
                let p = Poly::default().add(&self.poly(x)?, -1)?;
                if overflows(Op::Sub, &e.ty, (0, 0), x.rg) {
                    self.int(e, Span::Of(p.clone()));
                }
                return Some(p);
            }
            EK::Bin(op, l, r) => (*op, l, r),
            _ => return None,
        };
        let (a, b) = (self.poly(l)?, self.poly(r)?);
        let p = match op {
            Op::Add => a.add(&b, 1)?,
            Op::Sub => a.add(&b, -1)?,
            Op::Mul => a.mul(&b)?,
            _ => return None,
        };
        if overflows(op, &e.ty, l.rg, r.rg) {
            self.int(e, Span::Of(p.clone()));
        }
        Some(p)
    }
    fn int(&mut self, e: &Expr, s: Span) {
        self.tested.insert(e);
        if !self.ints.contains(&s) {
            self.ints.push(s);
        }
    }
    /// The range of an int that is no polynomial. What may overflow in it goes to `ints`.
    fn span(&mut self, e: &'a Expr, inner: bool) -> Option<Span> {
        let (mark, seen) = (self.ints.len(), self.tested.clone());
        if let Some(p) = self.poly(e) {
            return Some(Span::Of(p));
        }
        self.ints.truncate(mark);
        self.tested = seen;
        match &e.k {
            EK::Bin(op @ (Op::Add | Op::Sub | Op::Mul), l, r) if e.ty == Ty::Int => {
                let s = Span::Op(*op, Box::new((self.span(l, inner)?, self.span(r, inner)?)));
                if overflows(*op, &e.ty, l.rg, r.rg) {
                    self.int(e, s.clone());
                }
                Some(s)
            }
            EK::Bin(Op::Div, l, r) if e.ty == Ty::Int && literal(r).is_some_and(|k| k > 0) => Some(Span::Part(Box::new(self.span(l, inner)?), literal(r)?)),
            EK::Var(_, v) if e.ty == Ty::Int && self.lets.contains_key(v) && !self.sets.contains_key(v) => self.span(self.lets[v].0, inner),
            _ => {
                self.value(e, inner)?;
                (within(e.rg, Ty::Int.rg()) && e.rg != Ty::Int.rg()).then_some(Span::Known(e.rg.0, e.rg.1))
            }
        }
    }
    /// The array that `e` stands for, through `let`s.
    fn base(&mut self, e: &'a Expr) -> Option<usize> {
        let (b, from) = match &e.k {
            EK::Var(_, v) if self.lets.contains_key(v) && !self.sets.contains_key(v) => return self.base(self.lets[v].0),
            EK::Index(a, i) if matches!(a.ty, Ty::Arr(_)) => {
                // the array of arrays itself, through `let`s too
                let k = self.base(a)?;
                let (Base::Fixed(n), _) = &self.bases[k] else { return None };
                let n = n.clone();
                (Base::Row(n, self.poly(i)?), &**a)
            }
            _ => (Base::Fixed(self.fixed(e)?), e),
        };
        Some(self.bases.iter().position(|x| x.0 == b).unwrap_or_else(|| {
            self.bases.push((b, from));
            self.bases.len() - 1
        }))
    }
    /// An array in an expression: if it is an item of another one, that is a read.
    fn rows(&mut self, e: &'a Expr, inner: bool) -> Option<()> {
        match &e.k {
            EK::Index(a, i) => self.item(e, a, i, true, false, inner),
            _ => Some(()),
        }
    }
    fn item(&mut self, e: &'a Expr, a: &'a Expr, i: &'a Expr, read: bool, write: bool, inner: bool) -> Option<()> {
        let Ty::Arr(t) = &a.ty else { return None }; // a map or text
        let base = self.base(a)?;
        let at = self.poly(i)?;
        self.of.insert(e, self.refs.len());
        self.refs.push(Ref { base, at, ty: (**t).clone(), read, write, inner });
        Some(())
    }
    /// A number made without effects, that cannot fail but for its indexes.
    fn value(&mut self, e: &'a Expr, inner: bool) -> Option<()> {
        self.size += 1;
        if !number(&e.ty) {
            return None;
        }
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Var(..) => Some(()),
            // a field of a value struct that is an item (spec/values.md)
            EK::Field(x, ..) if matches!(&x.k, EK::Index(a, _) if matches!(a.ty, Ty::Arr(_))) && self.p.value(&x.ty).is_some() => {
                let EK::Index(a, i) = &x.k else { unreachable!() };
                self.rows(a, inner)?;
                self.item(x, a, i, true, false, inner)
            }
            EK::Field(x, ..) if matches!(x.k, EK::Var(_, v) if self.lets.contains_key(&v)) && self.p.value(&x.ty).is_some() => Some(()),
            EK::Field(..) | EK::Cap(..) => self.fixed(e).map(|_| ()),
            EK::Widen(x) | EK::Not(x) | EK::Inv(x) => self.value(x, inner),
            EK::Neg(x) if !overflows(Op::Sub, &e.ty, (0, 0), x.rg) => self.value(x, inner),
            EK::Bin(Op::And | Op::Or, ..) => None,
            EK::Bin(op, l, r) if !overflows(*op, &e.ty, l.rg, r.rg) && !divides(*op, r) => {
                self.value(l, inner)?;
                self.value(r, inner)
            }
            // may overflow: fine if its range can be told before the nest
            EK::Neg(_) | EK::Bin(Op::Add | Op::Sub | Op::Mul, ..) => self.span(e, inner).map(|_| ()),
            EK::Index(a, i) => {
                self.rows(a, inner)?;
                self.item(e, a, i, true, false, inner)
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                let x = a.first()?;
                let fine = match b {
                    B::Len => return (matches!(x.ty, Ty::Arr(_)) && self.fixed(x).is_some()).then_some(()),
                    B::Sqrt | B::Floor | B::Float | B::F32 => true,
                    B::Min | B::Max => a.len() == 2,
                    B::Abs => !overflows(Op::Sub, &x.ty, (0, 0), x.rg),
                    B::Int => x.ty != Ty::U64 && (x.ty != Ty::Long || within(x.rg, Ty::Int.rg())),
                    B::Long => true,
                    _ => false,
                };
                if !fine {
                    return None;
                }
                a.iter().try_for_each(|x| self.value(x, inner))
            }
            _ => None,
        }
    }
}

/// Is variable `v` read or set in `b`?
fn mentions(b: &[Stmt], v: usize) -> bool {
    fn expr(e: &Expr, v: usize) -> bool {
        let mut found = var(e) == Some(v);
        parts(e, &mut |x| found |= expr(x, v));
        found
    }
    b.iter().any(|s| exprs(s).iter().any(|e| expr(e.0, v)) || crate::fast::blocks(s).into_iter().any(|b| mentions(b, v)))
}

struct Plan<'a> {
    s: Scan<'a>,
    body: &'a [Stmt],
    /// rounds side by side: of the jammed loop, and of the loop between it and the innermost one (else 1)
    by: (usize, usize),
    facts: Vec<Fact>,
    /// bases that are another array in each copy
    moving: Vec<bool>,
    /// refs whose items stay in C locals during the innermost loop (Some(true)) or during one round of it
    hold: Vec<Option<bool>>,
    /// the innermost loop may be told to use vectors
    wide: bool,
    bits: u32,
}

impl Plan<'_> {
    fn u(&self) -> usize {
        self.s.loops[0]
    }
    fn j(&self) -> usize {
        *self.s.loops.last().unwrap()
    }
    /// Is it the same item in all copies?
    fn shared(&self, r: &Ref) -> bool {
        !self.moving[r.base] && !r.at.has(self.u())
    }
    /// The same item in the same copy
    fn same(a: &Ref, b: &Ref) -> bool {
        a.base == b.base && a.at == b.at
    }
    /// Two refs to items of different kinds are never in the same array.
    fn kinds(a: &Ref, b: &Ref) -> bool {
        a.ty != b.ty
    }
    /// The facts that keep `a` and `b`, one of them a write, in order in all copies; None if there are none.
    fn needs(&self, x: usize, y: usize) -> Option<Vec<Fact>> {
        let (a, b) = (&self.s.refs[x], &self.s.refs[y]);
        if Self::kinds(a, b) {
            return Some(vec![]);
        }
        let mut f = vec![];
        if a.base != b.base || self.moving[a.base] {
            // all pairs of copies, but for one base within one copy
            for p in 0..if self.moving[a.base] { self.by.0 } else { 1 } {
                for q in 0..if self.moving[b.base] { self.by.0 } else { 1 } {
                    let (p, q) = ((a.base, p), (b.base, q));
                    if p != q {
                        f.push(Fact::Arrays(p.min(q), p.max(q)));
                    }
                }
            }
        }
        if a.base != b.base {
            return Some(f);
        }
        if a.at != b.at {
            // always the same distance: they meet, or a fixed offset keeps them apart, which is not worth a test
            if a.at.add(&b.at, -1)?.literal().is_some() {
                return None;
            }
            f.push(Fact::Ranges(x.min(y), x.max(y)));
            return Some(f);
        }
        // the same index: other rounds of the innermost loop and other copies must use other items
        if self.shared(a) {
            if !a.inner || !b.inner {
                return None;
            }
            f.push(Fact::Moves(x));
        } else if !self.moving[a.base] {
            f.push(Fact::Steps(x));
        }
        Some(f)
    }
}

/// Finds out whether jamming the loop over `u` from `from` to `to` pays and can be right.
fn plan<'a>(prog: &'a Prog, u: usize, rounds: (&Expr, &Expr), body: &'a [Stmt]) -> Option<Plan<'a>> {
    let (_, mid, _) = split(body)?;
    let deep = split(mid.body).is_some();
    let last = split(mid.body).map_or(Loop { ..mid }, |x| x.1);
    let few = |a: &Expr, b: &Expr, n: i64| literal(a).zip(literal(b)).is_some_and(|(a, b)| b.saturating_sub(a) < n);
    if few(last.from, last.to, INNER) || few(rounds.0, rounds.1, 2) {
        return None;
    }
    let s = Scan::new(prog, u, body)?;
    if s.size > 150 {
        return None;
    }
    let j = *s.loops.last().unwrap();
    // every index moves by a fixed step in each loop
    for p in s.refs.iter().map(|r| &r.at).chain(s.bases.iter().filter_map(|b| if let Base::Row(_, p) = &b.0 { Some(p) } else { None })) {
        for v in &s.loops {
            let c = p.coef(*v)?;
            if s.loops.iter().any(|w| c.has(*w)) {
                return None;
            }
        }
    }
    let mut moving = vec![];
    for (b, _) in &s.bases {
        moving.push(match b {
            Base::Row(_, p) if s.loops[1..].iter().any(|v| p.has(*v)) => return None,
            Base::Row(_, p) => p.has(u),
            _ => false,
        });
    }
    let mut p = Plan { hold: vec![None; s.refs.len()], s, body, by: (4, 1), facts: vec![], moving, wide: true, bits: 0 };
    let depth = p.s.loops.len() - 1;
    if !order(&p) {
        return None;
    }
    let floats = |t: &Ty| t.is_float();
    let reads = |p: &Plan, w: &Ref| p.s.refs.iter().any(|r| r.read && r.inner && Plan::same(r, w));
    let writes: Vec<Ref> = p.s.refs.iter().filter(|r| r.write).cloned().collect();
    // a float that grows from round to round of the innermost loop, in a variable or in memory
    let mut sums = false;
    for (v, at) in &p.s.sets {
        if at.contains(&depth) && p.s.lets.get(v).is_none_or(|l| l.1 < depth) {
            p.wide = false;
            sums |= p.s.lets.get(v).is_some_and(|l| floats(&l.0.ty));
        }
    }
    if deep {
        // each round of the middle loop changes the same items, and the copies of the outer one share what they read
        let k = p.s.loops[1];
        if !p.wide || writes.is_empty() || !writes.iter().all(|w| w.inner && !w.at.has(k) && w.at.has(j) && !p.shared(w) && reads(&p, w)) {
            return None;
        }
        if !p.s.refs.iter().any(|r| r.inner && !r.write && p.shared(r) && r.at.has(j)) {
            return None;
        }
        p.by = (2, 4);
    } else {
        let meets = writes.iter().any(|w| w.inner && p.shared(w) && w.at.has(j) && reads(&p, w));
        sums |= writes.iter().any(|w| w.inner && !p.shared(w) && !w.at.has(j) && floats(&w.ty) && reads(&p, w));
        if !meets && !sums {
            return None;
        }
    }
    let step = |r: &Ref| r.at.coef(j).and_then(|c| c.literal());
    for k in 0..p.s.refs.len() {
        let r = &p.s.refs[k];
        if r.inner {
            let still = !r.at.has(j);
            p.wide &= number(&r.ty.val()) && matches!(step(r), Some(1)) || still && !writes.iter().any(|w| Plan::same(w, r));
            if writes.iter().any(|w| w.inner && Plan::same(w, r)) {
                p.hold[k] = Some(still);
            }
        }
    }
    for x in 0..p.s.refs.len() {
        for y in 0..p.s.refs.len() {
            if p.s.refs[x].write {
                for f in p.needs(x, y)? {
                    if !p.facts.contains(&f) {
                        p.facts.push(f);
                    }
                }
            }
        }
    }
    if p.facts.len() > 24 {
        return None;
    }
    // sizes for which no 64-bit step of the tests overflows
    let mut ints = vec![];
    p.s.ints.iter().for_each(|x| x.polys(&mut ints));
    let mut all: Vec<Poly> = p.s.refs.iter().map(|r| &r.at).chain(ints).cloned().collect();
    for e in [mid.from, mid.to, last.from, last.to] {
        all.push(p.s.poly(e)?);
    }
    all.extend(p.s.bases.iter().filter_map(|b| if let Base::Row(_, p) = &b.0 { Some(p.clone()) } else { None }));
    p.bits = [31, 20, 15].into_iter().find(|b| all.iter().all(|p| p.most(*b) < 2f64.powi(60)))?;
    Some(p)
}

/// Variables that the nest sets keep their values in order: one made in a round belongs to that round, and one
/// from outside is used only before or only after the inner loops, whose copies run one after the other.
fn order(p: &Plan) -> bool {
    let Some((pre, mid, post)) = split(p.body) else { return false };
    let deep = p.s.loops.len() > 2;
    p.s.sets.iter().all(|(v, at)| match p.s.lets.get(v) {
        Some((_, depth)) => !deep || at.iter().all(|a| a == depth || a > depth && *depth > 0),
        None => {
            !deep && !mentions(mid.body, *v) && !mentions(std::slice::from_ref(&p.body[pre.len()]), *v) && (!mentions(pre, *v) || !mentions(post, *v))
        }
    })
}

/// New names for the variables of one copy.
type Names = HashMap<usize, usize>;
fn rename(e: &mut Expr, m: &Names) {
    match &mut e.k {
        EK::Var(_, v) => {
            if let Some(n) = m.get(v) {
                *v = *n;
            }
        }
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => rename(x, m),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            rename(l, m);
            rename(r, m);
        }
        EK::Call(_, _, a, _) => a.iter_mut().for_each(|x| rename(x, m)),
        _ => {}
    }
}
/// Straight code with other names
fn copy(b: &[Stmt], m: &Names) -> Vec<Stmt> {
    let mut b = b.to_vec();
    for s in &mut b {
        match &mut s.k {
            SK::Let(.., e, id) => {
                rename(e, m);
                if let Some(n) = m.get(id) {
                    *id = *n;
                }
            }
            SK::Assign(l, _, r) => {
                rename(l, m);
                rename(r, m);
            }
            _ => unreachable!("only straight code"),
        }
    }
    b
}
/// One copy of a piece of straight code: the round of the outer and of the middle loop it stands for.
struct Copy<'a> {
    of: &'a [Stmt],
    at: (usize, usize),
    names: Names,
    code: Vec<Stmt>,
}

/// Calls `f` with every index expression of `b` and `c`, which are the same but for names.
fn indexes<'a>(b: &'a [Stmt], c: &'a [Stmt], f: &mut dyn FnMut(&'a Expr, &'a Expr)) {
    fn expr<'a>(e: &'a Expr, g: &'a Expr, f: &mut dyn FnMut(&'a Expr, &'a Expr)) {
        let (mut a, mut b) = (vec![], vec![]);
        parts(e, &mut |x| a.push(x));
        parts(g, &mut |x| b.push(x));
        a.into_iter().zip(b).for_each(|(x, y)| expr(x, y, f));
        if matches!(e.k, EK::Index(..)) {
            f(e, g);
        }
    }
    for (s, t) in b.iter().zip(c) {
        exprs(s).into_iter().zip(exprs(t)).for_each(|(x, y)| expr(x.0, y.0, f));
    }
}

/// The second look, on its own: does the plan fit the code, and has every pair of accesses a reason to stay in order?
fn checked(p: &Plan, copies: &[Copy]) -> bool {
    let (s, (u, j)) = (&p.s, (p.u(), p.j()));
    // copies: the original with other names, which no other copy of a round uses
    let mut owner: HashMap<usize, (usize, usize)> = HashMap::new();
    for c in copies {
        let back: Names = c.names.iter().map(|(a, b)| (*b, *a)).collect();
        if back.len() != c.names.len() || format!("{:?}", copy(&c.code, &back)) != format!("{:?}", c.of) {
            return false;
        }
        for (old, new) in &c.names {
            // a variable of the outer round is shared by the rounds of the middle loop in it
            let level = if *old == u { 0 } else { s.lets.get(old).map_or(1, |l| l.1) };
            let at = if level == 0 { (c.at.0, usize::MAX) } else { c.at };
            if s.lets.contains_key(new) || s.loops.contains(new) || *owner.entry(*new).or_insert(at) != at {
                return false;
            }
        }
        // everything the round makes or counts has a name of its own
        let mine = c.of.iter().all(|st| if let SK::Let(.., id) = &st.k { c.names.contains_key(id) } else { true });
        if !mine || !c.names.contains_key(&u) {
            return false;
        }
    }
    // indexes: what the code computes is what the polynomials say
    fn eval(s: &Scan, e: &Expr, seed: u64) -> Option<i64> {
        let pick = |k: u64| (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03)) as i64 >> 40;
        Some(match &e.k {
            EK::Int(v) => *v as i64,
            EK::Widen(x) => eval(s, x, seed)?,
            EK::Call(_, _, a, Callee::Builtin(B::Long)) => eval(s, &a[0], seed)?,
            EK::Var(_, v) => match s.lets.get(v) {
                Some((x, _)) if !s.sets.contains_key(v) => eval(s, x, seed)?,
                Some(_) => return None,
                None => pick(*v as u64 * 2),
            },
            EK::Neg(x) => eval(s, x, seed)?.wrapping_neg(),
            EK::Bin(Op::Add, l, r) => eval(s, l, seed)?.wrapping_add(eval(s, r, seed)?),
            EK::Bin(Op::Sub, l, r) => eval(s, l, seed)?.wrapping_sub(eval(s, r, seed)?),
            EK::Bin(Op::Mul, l, r) => eval(s, l, seed)?.wrapping_mul(eval(s, r, seed)?),
            EK::Field(..) | EK::Cap(..) | EK::Call(_, _, _, Callee::Builtin(B::Len)) => {
                let name = if let EK::Call(_, _, a, _) = &e.k { format!("len {}", s.fixed(&a[0])?) } else { s.fixed(e)? };
                pick(s.opaque.iter().position(|o| o.0 == name)? as u64 * 2 + 1)
            }
            _ => return None,
        })
    }
    let value = |p: &Poly, seed: u64| {
        let pick = |k: u64| (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03)) as i64 >> 40;
        p.0.iter().fold(0i64, |sum, (m, c)| sum.wrapping_add(m.iter().fold(*c, |x, l| x.wrapping_mul(pick(match l { Leaf::Var(v) => *v as u64 * 2, Leaf::Opaque(k) => *k as u64 * 2 + 1 })))))
    };
    // int arithmetic that may overflow has a test
    fn tested(s: &Scan, e: &Expr) -> bool {
        let risky = match &e.k {
            EK::Bin(op, l, r) => overflows(*op, &e.ty, l.rg, r.rg),
            EK::Neg(x) => overflows(Op::Sub, &e.ty, (0, 0), x.rg),
            _ => false,
        };
        let mut fine = !risky || s.tested.contains(&(e as *const Expr));
        parts(e, &mut |x| fine &= tested(s, x));
        fine
    }
    let mut fine = true;
    for c in copies {
        fine &= c.of.iter().all(|st| exprs(st).iter().all(|e| tested(s, e.0)));
        indexes(c.of, c.of, &mut |e, _| {
            let EK::Index(_, i) = &e.k else { unreachable!() };
            fine &= s.of.get(&(e as *const Expr)).is_some_and(|r| (1..4).all(|seed| eval(s, i, seed) == Some(value(&s.refs[*r].at, seed))));
        });
        // and every store is a ref that is written
        for st in c.of {
            if let SK::Assign(l, op, _) = &st.k {
                fine &= matches!(l.k, EK::Var(..)) || s.of.get(&(l as *const Expr)).is_some_and(|r| s.refs[*r].write && (op.is_none() || s.refs[*r].read));
            }
        }
    }
    // pairs: each two accesses to what may be the same item, with a write, in two copies or two inner rounds
    for (x, a) in s.refs.iter().enumerate().filter(|r| r.1.write) {
        for (y, b) in s.refs.iter().enumerate() {
            if a.ty != b.ty {
                continue;
            }
            for c in 0..p.by.0 {
                for d in 0..p.by.0 {
                    let (m, n) = ((a.base, if p.moving[a.base] { c } else { 0 }), (b.base, if p.moving[b.base] { d } else { 0 }));
                    fine &= if m != n {
                        p.facts.contains(&Fact::Arrays(m.min(n), m.max(n)))
                    } else if a.at != b.at {
                        p.facts.contains(&Fact::Ranges(x.min(y), x.max(y)))
                    } else if c == d {
                        // one copy keeps its own order; the copies of a middle loop meet only at the same inner round
                        p.by.1 == 1 || a.inner && b.inner && a.at.has(j) && !a.at.has(s.loops[1])
                    } else if a.at.has(u) {
                        p.facts.iter().any(|f| matches!(f, Fact::Steps(z) if s.refs[*z].base == a.base && s.refs[*z].at == a.at))
                    } else {
                        p.by.1 == 1 && a.inner && b.inner && p.facts.iter().any(|f| matches!(f, Fact::Moves(z) if s.refs[*z].base == a.base && s.refs[*z].at == a.at))
                    };
                }
            }
        }
    }
    fine && order(p)
}

/// Names of the C locals with the values of leaves, and the ranges of the loop variables
struct Values {
    leaf: HashMap<Leaf, String>,
    range: HashMap<usize, (String, String)>,
}
impl Values {
    fn text(&self, p: &Poly) -> String {
        if p.0.is_empty() {
            return "INT64_C(0)".into();
        }
        let term = |(m, c): (&Vec<Leaf>, &i64)| {
            let mut t: Vec<String> = if *c == 1 && !m.is_empty() { vec![] } else { vec![format!("INT64_C({c})")] };
            t.extend(m.iter().map(|l| self.leaf[l].clone()));
            t.join("*")
        };
        format!("({})", p.0.iter().map(term).collect::<Vec<_>>().join(" + "))
    }
}

impl<'a> C<'a> {
    /// The body to jam for `for u in from..to { body }`, if that is worth it: `body` with small functions inlined.
    pub fn jam_body(&mut self, u: usize, from: &Expr, to: &Expr, body: &[Stmt]) -> Option<Vec<Stmt>> {
        if !self.jam || self.proven || self.part || !matches!(to.ty, Ty::Int | Ty::Long) || split(body).is_none() {
            return None;
        }
        let mut next = 2_000_000;
        let b = inlined(self.p, body, &mut next, 3)?;
        plan(self.p, u, (from, to), &b).is_some().then_some(b)
    }
    fn long_tmp(&mut self, v: String) -> String {
        self.tmp(&Ty::Long, v)
    }
    /// The range of a product
    fn times(&mut self, a: &(String, String), b: &(String, String)) -> (String, String) {
        self.n += 1;
        let n = self.n;
        self.line(format!("int64_t lo{n}, hi{n}; tn_jam_times({}, {}, {}, {}, &lo{n}, &hi{n});", a.0, a.1, b.0, b.1));
        (format!("lo{n}"), format!("hi{n}"))
    }
    fn span(&mut self, s: &Span, v: &Values, loops: &[usize]) -> (String, String) {
        match s {
            Span::Of(p) => self.range(p, v, loops),
            Span::Known(a, b) => (format!("INT64_C({a})"), format!("INT64_C({b})")),
            Span::Part(x, k) => {
                let (a, b) = self.span(x, v, loops);
                (self.long_tmp(format!("{a} / {k}")), self.long_tmp(format!("{b} / {k}")))
            }
            Span::Op(op, x) => {
                let (a, b) = (self.span(&x.0, v, loops), self.span(&x.1, v, loops));
                match op {
                    Op::Add => (self.long_tmp(format!("{} + {}", a.0, b.0)), self.long_tmp(format!("{} + {}", a.1, b.1))),
                    Op::Sub => (self.long_tmp(format!("{} - {}", a.0, b.1)), self.long_tmp(format!("{} - {}", a.1, b.0))),
                    _ => self.times(&a, &b),
                }
            }
        }
    }
    /// The smallest and the largest value of `p` in these rounds
    fn range(&mut self, p: &Poly, v: &Values, loops: &[usize]) -> (String, String) {
        let moves = |m: &[Leaf]| m.iter().filter(|l| matches!(l, Leaf::Var(x) if loops.contains(x))).count();
        if p.0.keys().any(|m| moves(m) > 1) {
            // each product on its own
            let (mut lo, mut hi) = (vec![], vec![]);
            for (m, c) in &p.0 {
                let mut at = (format!("INT64_C({c})"), format!("INT64_C({c})"));
                for l in m {
                    let r = match l {
                        Leaf::Var(x) if loops.contains(x) => v.range[x].clone(),
                        _ => (v.leaf[l].clone(), v.leaf[l].clone()),
                    };
                    at = self.times(&at, &r);
                }
                lo.push(at.0);
                hi.push(at.1);
            }
            return (self.long_tmp(lo.join(" + ")), self.long_tmp(hi.join(" + ")));
        }
        let rest = Poly(p.0.iter().filter(|(m, _)| !m.iter().any(|l| matches!(l, Leaf::Var(x) if loops.contains(x)))).map(|(m, c)| (m.clone(), *c)).collect());
        let (mut lo, mut hi) = (vec![v.text(&rest)], vec![v.text(&rest)]);
        for l in loops.iter().filter(|l| p.has(**l)) {
            let c = p.coef(*l).unwrap();
            let (a, b) = &v.range[l];
            let (x, y) = match c.literal() {
                Some(k) => {
                    let (x, y) = (format!("INT64_C({k})*{a}"), format!("INT64_C({k})*{b}"));
                    if k < 0 { (y, x) } else { (x, y) }
                }
                None => {
                    let c = self.long_tmp(v.text(&c));
                    let (x, y) = (self.long_tmp(format!("{c}*{a}")), self.long_tmp(format!("{c}*{b}")));
                    (format!("({c} < 0 ? {y} : {x})"), format!("({c} < 0 ? {x} : {y})"))
                }
            };
            lo.push(x);
            hi.push(y);
        }
        (self.long_tmp(lo.join(" + ")), self.long_tmp(hi.join(" + ")))
    }

    /// At the start of a round of the loop over v{u}, which ends at `end`: when the next rounds can run side by
    /// side, runs them and goes on behind them.
    pub fn jam<'b>(&mut self, u: usize, (from, to): (&Expr, &Expr), body: &'b [Stmt], end: &str) where 'a: 'b {
        let prog: &'b Prog = self.p;
        let Some(p) = &plan(prog, u, (from, to), body) else { return };
        let (s, j) = (&p.s, p.j());
        let (pre, mid, post) = split(p.body).unwrap();
        let deep = split(mid.body);
        let last = deep.as_ref().map_or(&mid, |d| &d.1);

        // the copies, with names for their variables
        let mut made: HashMap<(usize, usize, usize), usize> = HashMap::new();
        let mut types: Vec<(usize, Ty)> = vec![];
        let mut vars: Vec<(usize, usize, Ty)> = s.lets.iter().map(|(v, (e, depth))| (*v, *depth, e.ty.clone())).collect();
        vars.sort_by_key(|v| v.0);
        vars.push((u, 0, self.locals[u].clone()));
        if deep.is_some() {
            vars.push((mid.id, 1, self.locals[mid.id].clone()));
        }
        for (v, depth, t) in &vars {
            for a in 0..p.by.0 {
                for b in 0..if *depth == 0 { 1 } else { p.by.1 } {
                    self.n += 1;
                    let id = 1_000_000 + self.n;
                    made.insert((*v, a, b), id);
                    types.push((id, t.clone()));
                }
            }
        }
        let names = |a: usize, b: usize| -> Names { vars.iter().map(|(v, depth, _)| (*v, made[&(*v, a, if *depth == 0 { 0 } else { b })])).collect() };
        let make = |of: &'b [Stmt], by: usize| -> Vec<Copy<'b>> {
            (0..p.by.0).flat_map(|a| (0..by).map(move |b| (a, b))).map(|(a, b)| Copy { of, at: (a, b), names: names(a, b), code: copy(of, &names(a, b)) }).collect()
        };
        let mut all = make(pre, 1);
        let outer = all.len();
        let inner: &'b [Stmt] = match &deep {
            Some((pre, l, post)) => {
                all.extend(make(pre, p.by.1));
                all.extend(make(post, p.by.1));
                l.body
            }
            None => mid.body,
        };
        let code = all.len();
        all.extend(make(inner, p.by.1));
        let after = all.len();
        all.extend(make(post, 1));
        if !checked(p, &all) {
            return;
        }

        // the tests; what they compute stays in scope for the loops
        self.line(format!("/* jam {}x{} */", p.by.0, p.by.1));
        let mut open = 1;
        self.line(format!("if ((int64_t){end} - v{u} >= {}) {{", p.by.0));
        let mut v = Values { leaf: HashMap::new(), range: HashMap::new() };
        let mut tests: Vec<String> = vec![];
        let mut used: BTreeSet<Leaf> = BTreeSet::new();
        let mut q = Scan::new(s.p, u, p.body).unwrap();
        let mut bounds = vec![];
        for l in [Some(&mid), deep.as_ref().map(|d| &d.1)].into_iter().flatten() {
            bounds.push((l.id, q.poly(l.from).unwrap(), q.poly(l.to).unwrap()));
        }
        let rows: Vec<&Poly> = s.bases.iter().filter_map(|b| if let Base::Row(_, p) = &b.0 { Some(p) } else { None }).collect();
        let mut ints = vec![];
        s.ints.iter().for_each(|x| x.polys(&mut ints));
        for x in s.refs.iter().map(|r| &r.at).chain(ints).chain(rows).chain(bounds.iter().flat_map(|b| [&b.1, &b.2])) {
            used.extend(x.0.keys().flatten());
        }
        let small = |x: &str| format!("tn_jam_small({x}, {})", p.bits);
        for l in used.into_iter().filter(|l| !matches!(l, Leaf::Var(v) if s.loops.contains(v))) {
            let (t, int) = match l {
                Leaf::Var(x) => (self.long_tmp(format!("v{x}")), self.locals[x] == Ty::Int),
                Leaf::Opaque(k) => {
                    let e = s.opaque[k].1;
                    let x = self.expr(e);
                    (self.long_tmp(x), e.ty == Ty::Int)
                }
            };
            if !int || p.bits < 31 {
                tests.push(small(&t));
            }
            v.leaf.insert(l, t);
        }
        for x in &s.loops {
            v.leaf.insert(Leaf::Var(*x), format!("(int64_t)v{x}"));
        }
        let first = self.long_tmp(format!("v{u}"));
        tests.push(small(&first));
        tests.push(small(&format!("(int64_t){end}")));
        v.range.insert(u, (first.clone(), format!("({first} + {})", p.by.0 - 1)));
        let mut ends = HashMap::new();
        for (id, a, b) in &bounds {
            let (a, b) = (self.long_tmp(v.text(a)), self.long_tmp(v.text(b)));
            let least = if *id == j { INNER } else { p.by.1 as i64 };
            tests.push(format!("{} && {} && {b} - {a} >= {least}", small(&a), small(&b)));
            v.range.insert(*id, (a.clone(), format!("({b} - 1)")));
            ends.insert(*id, (a, b));
        }
        self.line(format!("if ({}) {{", tests.join(" && ")));
        open += 1;
        tests.clear();
        for x in &s.ints {
            let (lo, hi) = self.span(x, &v, &s.loops);
            tests.push(format!("{lo} >= INT32_MIN && {hi} <= INT32_MAX"));
        }
        // the arrays, then the arrays in them
        let mut data: HashMap<(usize, usize), (String, String)> = HashMap::new();
        let mut ranges: Vec<(Poly, String, String)> = vec![];
        for k in 0..s.bases.len() {
            if let (Base::Fixed(_), e) = &s.bases[k] {
                let a = self.expr(e);
                self.n += 1;
                let n = self.n;
                self.line(format!("void *d{n} = {a}->p; int64_t l{n} = {a}->len;"));
                data.insert((k, 0), (format!("d{n}"), format!("l{n}")));
            }
        }
        let fixed = |n: &str| s.bases.iter().position(|b| matches!(&b.0, Base::Fixed(m) if m == n)).unwrap();
        for k in 0..s.bases.len() {
            let Base::Row(n, at) = &s.bases[k].0 else { continue };
            let (d, l) = data[&(fixed(n), 0)].clone();
            let (lo, hi) = self.range(at, &v, &s.loops);
            tests.push(format!("{lo} >= 0 && {hi} < {l}"));
            self.line(format!("if ({}) {{", tests.join(" && ")));
            open += 1;
            tests.clear();
            for a in 0..if p.moving[k] { p.by.0 } else { 1 } {
                let i = if a == 0 { v.text(at) } else { format!("{} + {a}*{}", v.text(at), v.text(&at.coef(u).unwrap())) };
                self.n += 1;
                let n = self.n;
                self.line(format!("tn_arr *r{n} = ((tn_arr **){d})[{i}]; void *d{n} = r{n} ? r{n}->p : 0; int64_t l{n} = r{n} ? r{n}->len : 0;"));
                data.insert((k, a), (format!("d{n}"), format!("l{n}")));
            }
        }
        for (k, r) in s.refs.iter().enumerate() {
            if s.refs[..k].iter().any(|o| Plan::same(o, r)) {
                continue;
            }
            let (lo, hi) = match ranges.iter().find(|x| x.0 == r.at) {
                Some(x) => (x.1.clone(), x.2.clone()),
                None => {
                    let (lo, hi) = self.range(&r.at, &v, &s.loops);
                    tests.push(format!("{lo} >= 0"));
                    ranges.push((r.at.clone(), lo.clone(), hi.clone()));
                    (lo, hi)
                }
            };
            let _ = lo;
            for a in 0..if p.moving[r.base] { p.by.0 } else { 1 } {
                tests.push(format!("{hi} < {}", data[&(r.base, a)].1));
            }
        }
        let range_of = |r: usize| ranges.iter().find(|x| x.0 == s.refs[r].at).map(|x| (x.1.clone(), x.2.clone())).unwrap();
        for f in &p.facts {
            let t = match f {
                Fact::Arrays(a, b) => format!("{} != {}", data[a].0, data[b].0),
                Fact::Ranges(a, b) => {
                    let ((a, b), (c, d)) = (range_of(*a), range_of(*b));
                    format!("({b} < {c} || {d} < {a})")
                }
                Fact::Steps(a) => {
                    let (lo, hi) = range_of(*a);
                    let c = s.refs[*a].at.coef(u).unwrap();
                    let size = match c.literal() {
                        // nothing but u in it: always a step further
                        Some(_) if !s.loops[1..].iter().any(|l| s.refs[*a].at.has(*l)) => continue,
                        Some(k) => k.abs().to_string(),
                        None => {
                            let c = self.long_tmp(v.text(&c));
                            format!("({c} < 0 ? -{c} : {c})")
                        }
                    };
                    format!("{size}*{} > {hi} - {lo}", p.by.0)
                }
                Fact::Moves(a) => {
                    let c = s.refs[*a].at.coef(j).unwrap();
                    match c.literal() {
                        Some(k) if k != 0 => continue,
                        _ => format!("{} != 0", v.text(&c)),
                    }
                }
            };
            if !tests.contains(&t) {
                tests.push(t);
            }
        }
        self.line(format!("if ({}) {{", tests.join(" && ")));
        open += 1;

        // the rounds
        for (id, t) in &types {
            let t = self.ty(t);
            self.line(format!("{t} v{id};"));
        }
        for a in 0..p.by.0 {
            self.line(format!("v{} = v{u} + {a};", made[&(u, a, 0)]));
        }
        let old = std::mem::take(&mut self.sure);
        self.proven = true;
        for c in &all[..outer] {
            self.copied(p, c, &data, &HashMap::new());
        }
        let (a, b) = ends[&mid.id].clone();
        let ids = |b: usize| -> Vec<String> { (0..p.by.0).map(|a| format!("v{}", made[&(mid.id, a, b)])).collect() };
        if deep.is_some() {
            let k = mid.id;
            for by in [p.by.1, 1] {
                let from = if by > 1 { format!("v{k} = {a}") } else { String::new() };
                self.line(format!("for ({from}; {b} - v{k} >= {by}; v{k} += {by}) {{"));
                for q in 0..by {
                    self.line(format!("{} = v{k} + {q};", ids(q).join(" = ")));
                }
                let some: Vec<&Copy> = all[outer..code].iter().filter(|c| c.at.1 < by).collect();
                let (x, y) = some.split_at(p.by.0 * by);
                x.iter().for_each(|c| self.copied(p, c, &data, &HashMap::new()));
                self.innermost(p, last.id, &ends[&last.id], all[code..after].iter().filter(|c| c.at.1 < by), &data);
                y.iter().for_each(|c| self.copied(p, c, &data, &HashMap::new()));
                self.line("}".into());
            }
        } else {
            self.innermost(p, last.id, &(a, b), all[code..after].iter(), &data);
        }
        for c in &all[after..] {
            self.copied(p, c, &data, &HashMap::new());
        }
        self.proven = false;
        self.sure = old;
        self.line(format!("v{u} += {}; continue;\n{}", p.by.0 - 1, "}".repeat(open)));
    }
    /// The innermost loop with these copies of its body
    fn innermost<'b>(&mut self, p: &Plan, j: usize, (a, b): &(String, String), code: impl Iterator<Item = &'b Copy<'b>>, data: &HashMap<(usize, usize), (String, String)>) {
        let code: Vec<&Copy> = code.collect();
        // items that are written live in locals: in order of first use, each with its place
        let mut held: HashMap<(usize, usize), String> = HashMap::new();
        let (mut once, mut each) = (vec![], vec![]);
        for c in &code {
            let mut found = vec![];
            indexes(c.of, &c.code, &mut |e, g| found.push((p.s.of[&(e as *const Expr)], g)));
            for (r, g) in found {
                let Some(still) = p.hold[r] else { continue };
                let x = &p.s.refs[r];
                let key = (p.s.refs.iter().position(|o| Plan::same(o, x)).unwrap(), if p.shared(x) { 0 } else { c.at.0 });
                if held.contains_key(&key) {
                    continue;
                }
                let EK::Index(_, i) = &g.k else { unreachable!() };
                let i = self.plain(i);
                let t = self.item_ty(&x.ty);
                self.n += 1;
                let n = format!("h{}", self.n);
                let d = &data[&(x.base, if p.moving[x.base] { c.at.0 } else { 0 })].0;
                let place = format!("(({t} *){d})[{i}]");
                if still { &mut once } else { &mut each }.push((format!("{t} {n} = {place};"), format!("{place} = {n};")));
                held.insert(key, n);
            }
        }
        once.iter().for_each(|h| self.line(h.0.clone()));
        if p.wide {
            self.line("#ifdef __clang__\n#pragma clang loop vectorize(assume_safety)\n#elif defined(__GNUC__)\n#pragma GCC ivdep\n#endif".into());
        }
        self.line(format!("for (v{j} = {a}; v{j} < {b}; v{j}++) {{"));
        each.iter().for_each(|h| self.line(h.0.clone()));
        code.iter().for_each(|c| self.copied(p, c, data, &held));
        each.iter().for_each(|h| self.line(h.1.clone()));
        self.line("}".into());
        once.iter().for_each(|h| self.line(h.1.clone()));
    }
    /// The statements of a copy, whose indexes need no check any more
    fn copied(&mut self, p: &Plan, c: &Copy, data: &HashMap<(usize, usize), (String, String)>, held: &HashMap<(usize, usize), String>) {
        let mut sure = Sure::new();
        indexes(c.of, &c.code, &mut |e, g| {
            let r = p.s.of[&(e as *const Expr)];
            let x = &p.s.refs[r];
            let key = (p.s.refs.iter().position(|o| Plan::same(o, x)).unwrap(), if p.shared(x) { 0 } else { c.at.0 });
            let d = match held.get(&key).filter(|_| p.hold[r].is_some()) {
                Some(h) => format!("={h}"),
                None => data[&(x.base, if p.moving[x.base] { c.at.0 } else { 0 })].0.clone(),
            };
            sure.insert(g as *const Expr, d);
        });
        self.sure = sure;
        for s in &c.code {
            self.stmt(s);
        }
        self.sure.clear();
    }
}
