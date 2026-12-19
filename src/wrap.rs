//! `checked` and `unchecked` (spec/numbers.md).
//!
//! The parser keeps the text of each block and expression (`Prog::modes`). An operator has the mode of the innermost
//! one around it, by place: functions called there keep their own, and contract clauses, which stand elsewhere, never
//! get one. The checker asks for the mode where it computes ranges and constants. `lower`, its last step, then puts
//! the mode into the operations, so that no later pass has to know of it:
//! - `unchecked`, int `a + b`: `Wrap(long(a) + long(b))`. The long has an honest range, and passes that conclude
//!   something from "an int does not wrap" see a built-in that gives any int. The same for `- *`, unary `-`, `abs`,
//!   conversions that stop, and values stored in less than an int.
//! - `checked`, long, u64, i128 and u128: B::Checked, which stops, with any result.
//! - `x op= y` becomes an assignment; what the place is made of is evaluated once, before y, as it is for `op=`.
//! - What cannot leave its type stays as it is.
use crate::ast::*;
use crate::diag::Span;

/// The modes by place: which one is around an expression?
#[derive(Clone, Debug, Default)]
pub struct Modes {
    /// sorted by start, each with the one around it
    v: Vec<(Mode, Option<usize>)>,
}
impl Modes {
    pub fn new(m: &[Mode]) -> Modes {
        let mut m = m.to_vec();
        m.sort_by_key(|m| (m.sp.s, std::cmp::Reverse(m.sp.e)));
        let mut v: Vec<(Mode, Option<usize>)> = Vec::with_capacity(m.len());
        for x in m {
            let mut up = v.len().checked_sub(1);
            while let Some(i) = up.filter(|i| v[*i].0.sp.e < x.sp.e) {
                up = v[i].1;
            }
            v.push((x, up));
        }
        Modes { v }
    }
    fn find(&self, sp: Span) -> Option<usize> {
        let mut i = self.v.partition_point(|m| m.0.sp.s <= sp.s).checked_sub(1);
        while let Some(k) = i.filter(|k| self.v[*k].0.sp.e < sp.e) {
            i = self.v[k].1;
        }
        i
    }
    /// Is `e` a whole `checked(x)` or `unchecked(x)`?
    pub fn bracket(&self, e: &Expr) -> bool {
        e.paren && !self.v.is_empty() && self.find(e.sp).is_some_and(|i| self.v[i].0.sp == e.sp)
    }
    /// Some(true) in `checked`, Some(false) in `unchecked`
    pub fn at(&self, sp: Span) -> Option<bool> {
        if self.v.is_empty() {
            return None;
        }
        self.find(sp).map(|i| self.v[i].0.checked)
    }
}

const INT: Rg = (i32::MIN as i64, i32::MAX as i64);

/// The range `r` of a checked expression, or any int when it wraps there.
pub fn range_in(m: &Modes, e: &Expr, r: Rg) -> Rg {
    if e.ty != Ty::Int || m.at(e.sp) != Some(false) {
        return r;
    }
    let wraps = match &e.k {
        EK::Bin(op, l, r) => overflows(*op, &e.ty, l.rg, r.rg),
        EK::Neg(x) => overflows(Op::Sub, &e.ty, (0, 0), x.rg),
        EK::Call(_, _, a, Callee::Builtin(B::Abs)) => overflows(Op::Sub, &e.ty, (0, 0), a[0].rg),
        EK::Call(_, _, a, Callee::Builtin(B::Int)) => !within(a[0].rg, INT),
        _ => false,
    };
    if wraps { INT } else { r }
}

/// `a op b` exactly, None when it has no i128 (or, for a u128, no u128, of which this gives the bits).
fn exactly(op: Op, t: &Ty, a: i128, b: i128) -> Option<i128> {
    if *t == Ty::U128 {
        let (a, b) = (a as u128, b as u128);
        return match op {
            Op::Add => a.checked_add(b),
            Op::Sub => a.checked_sub(b),
            _ => a.checked_mul(b),
        }
        .map(|v| v as i128);
    }
    match op {
        Op::Add => a.checked_add(b),
        Op::Sub => a.checked_sub(b),
        _ => a.checked_mul(b),
    }
}
/// The constant `a op b`, made by `e`, where the mode there says something else than the rules without one.
pub fn constant(m: &Modes, e: &Expr, op: Op, a: i128, b: i128) -> Result<Option<i128>, &'static str> {
    if !matches!(op, Op::Add | Op::Sub | Op::Mul) {
        return Ok(None);
    }
    match (m.at(e.sp), &e.ty) {
        (Some(false), Ty::Int) => {
            let v = match op {
                Op::Add => a + b,
                Op::Sub => a - b,
                _ => a * b,
            };
            Ok(Some(v as i32 as i128))
        },
        (Some(true), t) if *t != Ty::Int => {
            let fits = |v: &i128| match t {
                Ty::Long => *v == *v as i64 as i128,
                Ty::U64 => *v == *v as u64 as i128,
                _ => true,
            };
            exactly(op, t, a, b).filter(fits).map(Some).ok_or("this constant overflows its type, which `checked` does not allow")
        }
        _ => Ok(None),
    }
}
struct Lower<'a> {
    m: &'a Modes,
    p: &'a Prog,
    /// of `m`: it has an operation, and one that it changes
    seen: Vec<bool>,
    used: Vec<bool>,
    locals: Vec<Ty>,
}

/// Put the modes into the operations of all functions.
pub fn lower(p: &mut Prog, m: &Modes) {
    let (mut seen, mut used) = (vec![false; m.v.len()], vec![false; m.v.len()]);
    for i in 0..p.funcs.len() {
        let mut body = std::mem::take(&mut p.funcs[i].body);
        let locals = std::mem::take(&mut p.funcs[i].locals);
        let mut l = Lower { m, p, seen, used, locals };
        l.block(&mut body);
        let locals = l.locals;
        (seen, used) = (l.seen, l.used);
        p.funcs[i].body = body;
        p.funcs[i].locals = locals;
    }
    p.modes = m.v.iter().enumerate().map(|(i, x)| Mode { idle: seen[i] && !used[i], ..x.0 }).collect();
}

fn ex(k: EK, sp: Span, ty: Ty, rg: Rg) -> Expr {
    Expr { k, sp, ty, paren: false, height: 1, rg }
}
fn int(v: i128, sp: Span, ty: Ty) -> Expr {
    ex(EK::Int(v), sp, ty, (v as i64, v as i64))
}
fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, ex(EK::Known, e.sp, Ty::Err, ANY))
}
/// The low bits of `x` as a `t`, which may be a type for stored data.
fn wrap(x: Expr, t: &Ty, sp: Span) -> Expr {
    let rg = if matches!(x.ty, Ty::Int | Ty::Long) && within(x.rg, t.rg()) { x.rg } else { t.rg() };
    let k = int(t.kind() as i128, sp, Ty::Int);
    ex(EK::Call("unchecked".into(), sp, vec![x, k], Callee::Builtin(B::Wrap)), sp, t.val(), rg)
}
/// The int `x` as a long with the same low 32 bits: without a Wrap around it, as only those bits count.
fn low(mut x: Expr) -> Expr {
    if wrapped(&x).is_some_and(|(y, t)| t == Ty::Int && y.ty == Ty::Long) {
        let EK::Call(_, _, a, _) = &mut x.k else { unreachable!() };
        return take(&mut a[0]); // not a copy: a long chain would cost the square of its length
    }
    if let EK::Int(v) = x.k {
        return int(v, x.sp, Ty::Long);
    }
    let (sp, rg) = (x.sp, x.rg);
    ex(EK::Widen(Box::new(x)), sp, Ty::Long, rg)
}
/// `a op b` of ints, as a long
fn long_bin(op: Op, a: Expr, b: Expr, sp: Span) -> Expr {
    let (a, b) = (low(a), low(b));
    let rg = op_range(op, &Ty::Long, a.rg, b.rg);
    ex(EK::Bin(op, Box::new(a), Box::new(b)), sp, Ty::Long, rg)
}
fn arith(op: Op) -> bool {
    matches!(op, Op::Add | Op::Sub | Op::Mul)
}
fn big(t: &Ty) -> bool {
    matches!(t, Ty::Long | Ty::U64 | Ty::I128 | Ty::U128)
}
fn checked(op: i128, mut a: Vec<Expr>, t: &Ty, sp: Span) -> Expr {
    a.insert(0, int(op, sp, Ty::Int));
    ex(EK::Call("checked".into(), sp, a, Callee::Builtin(B::Checked)), sp, t.clone(), ANY)
}
fn code(op: Op) -> i128 {
    match op {
        Op::Add => CK_ADD,
        Op::Sub => CK_SUB,
        _ => CK_MUL,
    }
}
/// Can `l op r` of a type above int leave it?
fn leaves(op: Op, t: &Ty, l: Rg, r: Rg) -> bool {
    *t != Ty::Long || {
        let (a, b) = exact(op, l, r);
        a < i64::MIN as i128 || b > i64::MAX as i128
    }
}

impl Lower<'_> {
    /// The mode at `sp`, where an operation is
    fn at(&mut self, sp: Span) -> Option<bool> {
        let i = self.m.find(sp)?;
        self.seen[i] = true;
        Some(self.m.v[i].0.checked)
    }
    fn mark(&mut self, sp: Span) {
        if let Some(i) = self.m.find(sp) {
            self.used[i] = true;
        }
    }

    fn block(&mut self, b: &mut Vec<Stmt>) {
        for mut s in std::mem::take(b) {
            self.stmt(&mut s, b);
            b.push(s);
        }
    }
    /// What has to run before `s` goes to `out`.
    fn stmt(&mut self, s: &mut Stmt, out: &mut Vec<Stmt>) {
        match &mut s.k {
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::Assign(l, op, r) => {
                self.expr(l);
                self.expr(r);
                match op {
                    Some(o) => {
                        if let Some(v) = self.update(l, *o, r, s.sp, out) {
                            *r = v;
                            *op = None;
                        }
                    }
                    None => {
                        let t = self.p.place(l).clone();
                        self.store(r, &t, s.sp);
                    }
                }
            }
            SK::If(c, x, y) => {
                self.expr(c);
                self.block(x);
                self.block(y);
            }
            SK::While(c, x) => {
                self.expr(c);
                self.block(x);
            }
            SK::For(_, _, a, b, x, _) => {
                self.expr(a);
                self.expr(b);
                self.block(x);
            }
            SK::Each(_, _, e, x, _) => {
                self.expr(e);
                self.block(x);
            }
            SK::Match(m) => self.matching(m),
            SK::Conc(c) => match &mut **c {
                Conc::For { a, b, body, .. } => {
                    self.expr(a);
                    self.expr(b);
                    self.block(body);
                }
                Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| self.expr(&mut l.e)),
                Conc::Lock { m, body, .. } => {
                    self.expr(m);
                    self.block(body);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
    fn matching(&mut self, m: &mut Match) {
        self.expr(&mut m.on);
        for a in &mut m.arms {
            self.block(&mut a.body);
            if let Some(v) = &mut a.value {
                self.expr(v);
            }
        }
    }

    /// `r` goes into a place of type `t` at `sp`: `unchecked` keeps the low bits.
    fn store(&mut self, r: &mut Expr, t: &Ty, sp: Span) {
        if t.small() && *t != Ty::F32 && matches!(r.ty, Ty::Int | Ty::Long) && self.at(sp) == Some(false) && !within(r.rg, t.rg()) {
            self.mark(sp);
            let at = r.sp;
            *r = wrap(take(r), t, at);
        }
    }

    /// The new value for `l op= r`, when the mode there changes what it does.
    fn update(&mut self, l: &mut Expr, op: Op, r: &mut Expr, sp: Span, out: &mut Vec<Stmt>) -> Option<Expr> {
        let t = self.p.place(l).clone();
        if !l.ty.is_integer() {
            return None;
        }
        let checks = self.at(sp)?;
        // as the backends compute it: a small type as a long when r is one
        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
        let (from, fits) = (t.rg(), |rg: Rg| !t.small() || within(rg, t.rg()));
        let wraps = arith(op) && ty == Ty::Int && overflows(op, &ty, from, r.rg);
        let stops = checks && arith(op) && big(&ty) && leaves(op, &ty, from, r.rg);
        if !(stops || !checks && (wraps || !fits(op_range(op, &ty, from, r.rg)))) {
            return None;
        }
        self.mark(sp);
        self.once(l, out);
        let old = Expr { rg: from, ..l.clone() };
        let old = if old.ty != ty { ex(EK::Widen(Box::new(old)), sp, ty.clone(), from) } else { old };
        let mut r = take(r);
        if stops {
            return Some(checked(code(op), vec![old, r], &ty, sp));
        }
        if matches!(op, Op::Shl | Op::Shr) && r.ty == Ty::Long && ty == Ty::Int {
            r = wrap(r, &Ty::Int, sp); // only the lowest bits count
        }
        let to = if t.small() { t } else { Ty::Int };
        Some(if wraps {
            wrap(long_bin(op, old, r, sp), &to, sp)
        } else {
            let rg = op_range(op, &ty, old.rg, r.rg);
            wrap(ex(EK::Bin(op, Box::new(old), Box::new(r)), sp, ty, rg), &to, sp)
        })
    }
    /// Make `l` an expression that may be evaluated twice, before and after the right side: what it calls or reads from memory
    /// goes to new variables in `out`.
    fn once(&mut self, l: &mut Expr, out: &mut Vec<Stmt>) {
        fn plain(e: &Expr) -> bool {
            match &e.k {
                EK::Int(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
                EK::Widen(x) => plain(x),
                EK::Bin(Op::Add | Op::Sub, a, b) => e.ty != Ty::Str && plain(a) && plain(b),
                _ => false,
            }
        }
        // `r` cannot change a local variable: inline functions and arms with a value do not assign, no parameter is a
        // `var`, and a global is a field
        let whole = |e: &Expr| !plain(e);
        match &mut l.k {
            EK::Var(..) => {}
            EK::Field(x, ..) => {
                if self.refers(&x.ty) {
                    if whole(x) && !matches!(x.k, EK::Call(_, _, _, Callee::Builtin(B::Globals))) {
                        self.keep(x, out);
                    }
                } else {
                    self.once(x, out);
                }
            }
            EK::Index(a, i) => {
                // arrays and maps are references
                if whole(a) {
                    self.keep(a, out);
                }
                if whole(i) && !matches!(i.k, EK::Int(_) | EK::Str(_)) {
                    self.keep(i, out);
                }
            }
            _ => {}
        }
    }
    /// Is a `t` a reference, so that a copy of it is the same place?
    fn refers(&self, t: &Ty) -> bool {
        !matches!(t, Ty::Struct(s) if self.p.structs[*s].by_value || crate::values::is_vector(&self.p.structs[*s].name))
    }
    fn keep(&mut self, e: &mut Expr, out: &mut Vec<Stmt>) {
        let id = self.locals.len();
        self.locals.push(e.ty.clone());
        let name = format!("?{id}");
        let v = ex(EK::Var(name.clone(), id), e.sp, e.ty.clone(), e.rg);
        let sp = e.sp;
        out.push(Stmt { k: SK::Let(name, sp, sp, false, None, std::mem::replace(e, v), id), sp });
    }

    fn expr(&mut self, e: &mut Expr) {
        if let EK::Match(m) = &mut e.k {
            return self.matching(m);
        }
        crate::conc::kids(e).into_iter().for_each(|x| self.expr(x));
        let sp = e.sp;
        // what is stored
        match &mut e.k {
            EK::Struct(_, v) => {
                if let Ty::Struct(s) = e.ty {
                    v.iter_mut().for_each(|i| self.store(&mut i.val, &self.p.structs[s].tys[i.idx], sp));
                }
            }
            EK::Variant(n, k, a) => a.iter_mut().zip(&self.p.enums[*n].variants[*k].tys).for_each(|(x, t)| self.store(x, t, sp)),
            EK::Array(a) => {
                if let Ty::Arr(t) = &e.ty {
                    a.iter_mut().for_each(|x| self.store(x, t, sp));
                }
            }
            EK::Map(a) => {
                if let Ty::Map(_, t) = &e.ty {
                    a.iter_mut().for_each(|x| self.store(&mut x.1, t, sp));
                }
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                let (at, t) = match b {
                    B::Push => (1, &a[0].ty),
                    B::Insert => (2, &a[0].ty),
                    B::Array | B::Map => (1, &e.ty),
                    _ => (0, &Ty::Void),
                };
                if let Ty::Arr(t) = t {
                    let t = (**t).clone();
                    match &mut a[at].k {
                        EK::Fun(_, x) if *b == B::Map => self.store(x, &t, sp),
                        _ => self.store(&mut a[at], &t, sp),
                    }
                }
            }
            _ => {}
        }
        // operations
        let made = match &mut e.k {
            EK::Bin(op, l, r) if arith(*op) && e.ty.is_integer() => match self.at(sp) {
                Some(false) if overflows(*op, &e.ty, l.rg, r.rg) => wrap(long_bin(*op, take(l), take(r), sp), &Ty::Int, sp),
                Some(true) if big(&e.ty) && leaves(*op, &e.ty, l.rg, r.rg) => checked(code(*op), vec![take(l), take(r)], &e.ty, sp),
                _ => return,
            },
            EK::Neg(x) if e.ty.is_integer() && !matches!(x.k, EK::Int(_)) => match self.at(sp) {
                Some(false) if overflows(Op::Sub, &e.ty, (0, 0), x.rg) => wrap(long_bin(Op::Sub, int(0, sp, Ty::Int), take(x), sp), &Ty::Int, sp),
                Some(true) if big(&e.ty) && leaves(Op::Sub, &e.ty, (0, 0), x.rg) => checked(CK_SUB, vec![int(0, sp, e.ty.clone()), take(x)], &e.ty, sp),
                _ => return,
            },
            EK::Call(_, _, a, Callee::Builtin(B::Abs)) if e.ty.is_integer() => match self.at(sp) {
                Some(false) if overflows(Op::Sub, &e.ty, (0, 0), a[0].rg) => {
                    let x = take(&mut a[0]);
                    let (xsp, rg) = (x.sp, x.rg);
                    let x = ex(EK::Widen(Box::new(x)), xsp, Ty::Long, rg);
                    wrap(ex(EK::Call("abs".into(), sp, vec![x], Callee::Builtin(B::Abs)), sp, Ty::Long, (0, 1 << 31)), &Ty::Int, sp)
                }
                Some(true) if matches!(e.ty, Ty::Long | Ty::I128) && leaves(Op::Sub, &e.ty, (0, 0), a[0].rg) => checked(CK_ABS, vec![take(&mut a[0])], &e.ty, sp),
                _ => return,
            },
            EK::Call(_, _, a, Callee::Builtin(b @ (B::Int | B::Long | B::U64 | B::I128 | B::U128))) if a[0].ty.is_integer() && a[0].ty != e.ty => {
                let from = &a[0].ty;
                match self.at(sp) {
                    // those that stop without a mode
                    Some(false) if *b == B::Int && !(*from == Ty::Long && within(a[0].rg, INT)) || *b == B::Long && from.is_128() => wrap(take(&mut a[0]), &e.ty, sp),
                    // those that keep the bits without one
                    Some(true) if *b == B::U64 && !(matches!(from, Ty::Int | Ty::Long) && a[0].rg.0 >= 0) || *b == B::Long && *from == Ty::U64 || *b == B::I128 && *from == Ty::U128 || *b == B::U128 && *from != Ty::U64 => {
                        checked(CK_CONV, vec![take(&mut a[0])], &e.ty, sp)
                    }
                    _ => return,
                }
            }
            _ => return,
        };
        self.mark(sp);
        let (paren, height) = (e.paren, e.height);
        *e = Expr { paren, height, ..made };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No program shows a wrong range here today; later passes may read it.
    #[test]
    fn ranges() {
        let sp = Span::default();
        let of = |ty: Ty, a, b, t: &Ty| wrap(ex(EK::Known, sp, ty, (a, b)), t, sp).rg;
        for (t, lo, hi) in [(Ty::I8, -128, 127), (Ty::U8, 0, 255), (Ty::I16, -32768, 32767), (Ty::U16, 0, 65535), (Ty::U32, 0, u32::MAX as i64), (Ty::Int, INT.0, INT.1)] {
            // what fits keeps its range; else any value of the type
            assert_eq!(of(Ty::Long, 3, 100, &t), (3, 100));
            assert_eq!(of(Ty::Long, lo, hi, &t), (lo, hi));
            assert_eq!(of(Ty::Long, 3, hi + 1, &t), (lo, hi));
            assert_eq!(of(Ty::Long, lo - 1, 3, &t), (lo, hi));
            assert_eq!(of(Ty::Long, hi + 1, hi + 2, &t), (lo, hi));
            // the range of a wide integer is not kept, so nothing may follow from it
            for wide in [Ty::U64, Ty::I128, Ty::U128] {
                assert_eq!(of(wide, 3, 4, &t), (lo, hi));
            }
        }
    }
}
