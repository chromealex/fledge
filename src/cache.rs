//! Release backend: during a loop, keeps the fields of one struct that the loop changes in C locals.
//!
//! Two struct variables hold either the same struct or two that do not overlap, but clang cannot know this.
//! So in `a.v += b.v` it must store a.v and read it again in every round. Here the loop reads such fields of
//! `a` into locals before it starts and stores them after it ends. Each round first compares the other
//! variables that reach those fields with `a`; when one is `a`, that round runs on memory as written.
use crate::ast::*;
use crate::fast::{parts, scalar};
use std::collections::HashMap;

pub struct Plan {
    /// the variable that holds the struct
    pub a: usize,
    /// its fields that the loop changes
    pub fields: Vec<usize>,
    /// statements at the start of the body that come before the check
    pub lead: usize,
    /// the other variables of the same type that reach those fields
    pub others: Vec<usize>,
}

#[derive(Default)]
struct Scan {
    /// how often each variable is set in the body
    set: HashMap<usize, usize>,
    /// fields reached through a variable, and whether they are written
    reach: Vec<(usize, usize, bool)>,
    /// fields reached in another way: struct type and field
    other: Vec<(usize, usize)>,
    bad: bool,
}

impl Scan {
    /// `whole`: a struct may stand here as a value, because it is only kept, not looked into.
    fn expr(&mut self, e: &Expr, whole: bool) {
        if matches!(e.ty, Ty::Struct(_)) && !whole {
            self.bad = true;
            return;
        }
        match &e.k {
            EK::Field(x, _, _, i) => {
                match (&x.k, &x.ty) {
                    (EK::Var(_, v), _) => self.reach.push((*v, *i, false)),
                    (_, Ty::Struct(s)) => self.other.push((*s, *i)),
                    _ => {}
                }
                self.expr(x, true);
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                let numbers = args.iter().all(|a| scalar(&a.ty) || a.ty == Ty::Str);
                match b {
                    B::Len => args.iter().for_each(|a| self.expr(a, false)),
                    B::Sqrt | B::Floor | B::Abs | B::Min | B::Max | B::Int | B::Long | B::Float | B::U64 | B::I128 | B::U128 | B::Wrap | B::Checked | B::Print | B::Str if numbers => {
                        args.iter().for_each(|a| self.expr(a, false))
                    }
                    _ => self.bad = true,
                }
            }
            EK::Call(..) | EK::Fun(..) | EK::Func(_) | EK::Match(_) => self.bad = true,
            EK::Struct(_, inits) => inits.iter().for_each(|i| self.expr(&i.val, true)),
            EK::Array(v) => v.iter().for_each(|x| self.expr(x, true)),
            _ => parts(e, &mut |x| self.expr(x, false)),
        }
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(.., e, id) => {
                *self.set.entry(*id).or_default() += 1;
                self.expr(e, true);
            }
            SK::Assign(l, _, r) => {
                match &l.k {
                    EK::Var(_, id) => *self.set.entry(*id).or_default() += 1,
                    EK::Field(x, _, _, i) => match &x.k {
                        EK::Var(_, v) => self.reach.push((*v, *i, true)),
                        _ => self.bad = true,
                    },
                    EK::Index(a, i) => {
                        self.expr(a, false);
                        self.expr(i, false);
                    }
                    _ => self.bad = true,
                }
                self.expr(r, true);
            }
            SK::Expr(e) | SK::Assert(e) => self.expr(e, false),
            SK::If(c, x, y) => {
                self.expr(c, false);
                self.block(x);
                self.block(y);
            }
            SK::While(c, b) => {
                self.expr(c, false);
                self.block(b);
            }
            SK::For(_, _, a, b, body, id) => {
                *self.set.entry(*id).or_default() += 1;
                self.expr(a, false);
                self.expr(b, false);
                self.block(body);
            }
            // a jump out of the body would skip the code that keeps memory and locals in step
            SK::Each(..) | SK::Return(_) | SK::Break | SK::Continue | SK::Match(_) => self.bad = true,
        }
    }
}

/// The plan for a loop with this body, if it has a struct to keep in locals.
pub fn plan(body: &[Stmt], locals: &[Ty], structs: &[Struct]) -> Option<Plan> {
    let mut s = Scan::default();
    s.block(body);
    if s.bad {
        return None;
    }
    // a value struct (spec/values.md) is in C locals already
    let of = |v: usize| if let Ty::Struct(t) = locals[v] { (!structs[t].value && !structs[t].del).then_some(t) } else { None };
    let (a, t) = s.reach.iter().find(|r| r.2 && !s.set.contains_key(&r.0)).map(|r| (r.0, of(r.0)))?;
    let t = t?;
    let mut fields: Vec<usize> = s.reach.iter().filter(|r| r.0 == a && r.2 && scalar(&structs[t].tys[r.1])).map(|r| r.1).collect();
    fields.sort();
    fields.dedup();
    if fields.is_empty() || s.other.iter().any(|o| o.0 == t && fields.contains(&o.1)) {
        return None;
    }
    let mut others: Vec<usize> = s.reach.iter().filter(|r| r.0 != a && of(r.0) == Some(t) && fields.contains(&r.1)).map(|r| r.0).collect();
    others.sort();
    others.dedup();
    // Each other variable is set nowhere in the body, or once, by a `let` in the statements before the check.
    // Those statements do not reach the fields.
    let mut lead = 0;
    for v in &others {
        match s.set.get(v) {
            None => {}
            Some(1) => lead = lead.max(body.iter().position(|s| matches!(s.k, SK::Let(.., id) if id == *v))? + 1),
            _ => return None,
        }
    }
    let mut first = Scan::default();
    for s in &body[..lead] {
        if !matches!(s.k, SK::Let(..) | SK::Expr(_)) {
            return None;
        }
        first.stmt(s);
    }
    if first.reach.iter().any(|r| of(r.0) == Some(t) && fields.contains(&r.1)) {
        return None;
    }
    Some(Plan { a, fields, lead, others })
}

/// Whether a loop in `body`, at any depth, has a plan.
pub fn inside(body: &[Stmt], locals: &[Ty], structs: &[Struct]) -> bool {
    body.iter().any(|s| match &s.k {
        SK::For(.., b, _) => plan(b, locals, structs).is_some() || inside(b, locals, structs),
        SK::If(_, x, y) => inside(x, locals, structs) || inside(y, locals, structs),
        SK::While(_, b) | SK::Each(.., b, _) => inside(b, locals, structs),
        _ => false,
    })
}

/// A counted loop whose only work is appending text to one field can use the
/// growing buffer of a local on all CPU backends. Even an alias of the receiver
/// cannot see the intermediate values: neither the bounds nor the pieces read
/// fields or call user code. The buffer starts unowned, so old snapshots survive.
pub fn grow_fields(p: &mut Prog) {
    // With callbacks, globals, an exported entry point or invariant checks,
    // a partial update can be observed. Concurrent programs skip this pass
    // in Files::prepare as well (handlers can recover from a runtime error).
    if !p.globals.is_empty() || p.attrs.iter().any(|a| matches!(a.name.as_str(), "export" | "c"))
        || p.funcs.iter().any(|f| f.name.ends_with("'inv") || f.ext.is_some() && f.locals[..f.nparams].iter().any(|t| matches!(t, Ty::Fn(..)))) {
        return;
    }
    fn piece(e: &Expr) -> bool {
        match &e.k {
            EK::Int(_) | EK::Huge(_) | EK::Bool(_) | EK::Float(_) | EK::Str(_) => true,
            EK::Var(..) => scalar(&e.ty) || e.ty == Ty::Str,
            // Arithmetic, parsing and chr can fail after earlier successful appends.
            EK::Widen(x) => piece(x),
            EK::Call(_, _, v, Callee::Builtin(B::Str | B::Len)) => v.iter().all(piece),
            _ => false,
        }
    }
    // A nest of one or more loops, with no other way out or other writes.
    fn append(s: &mut Stmt) -> Option<&mut Vec<Stmt>> {
        let SK::For(_, _, a, b, body, _) = &mut s.k else { return None };
        if !piece(a) || !piece(b) || body.len() != 1 { return None; }
        match &body[0].k {
            SK::For(..) => append(&mut body[0]),
            SK::Assign(l, Some(Op::Add), r) if l.ty == Ty::Str && piece(r) &&
                matches!(&l.k, EK::Field(x, ..) if matches!(x.k, EK::Var(..))) => Some(body),
            _ => None,
        }
    }
    fn block(b: &mut Vec<Stmt>, locals: &mut Vec<Ty>) {
        if !b.iter().any(|s| matches!(s.k, SK::For(..) | SK::If(..) | SK::While(..) | SK::Each(..))) { return; }
        for mut s in std::mem::take(b) {
            if let Some(inner) = append(&mut s) {
                let SK::Assign(l, ..) = &mut inner[0].k else { unreachable!() };
                let sp = l.sp;
                let expr = |k, ty: Ty| Expr { k, sp, rg: ty.rg(), ty, paren: false, height: 1 };
                let stmt = |k| Stmt { k, sp };
                let id = locals.len();
                locals.extend([Ty::Str, Ty::Bool]);
                let tmp = expr(EK::Var("field text".into(), id), Ty::Str);
                let changed = expr(EK::Var("field changed".into(), id + 1), Ty::Bool);
                let field = std::mem::replace(l, tmp.clone());
                b.push(stmt(SK::Let("field text".into(), sp, sp, true, None, field.clone(), id)));
                b.push(stmt(SK::Let("field changed".into(), sp, sp, true, None, expr(EK::Bool(false), Ty::Bool), id + 1)));
                inner.push(stmt(SK::Assign(changed.clone(), None, expr(EK::Bool(true), Ty::Bool))));
                b.push(s);
                // No store if one of the ranges was empty.
                b.push(stmt(SK::If(changed, vec![stmt(SK::Assign(field, None, tmp))], vec![])));
                continue;
            }
            match &mut s.k {
                SK::For(.., body, _) | SK::Each(.., body, _) | SK::While(_, body) => block(body, locals),
                SK::If(_, x, y) => { block(x, locals); block(y, locals); }
                _ => {}
            }
            b.push(s);
        }
    }
    for f in p.funcs.iter_mut().filter(|f| f.may(has::STORE)) {
        block(&mut f.body, &mut f.locals);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::Files;

    #[test]
    fn only_unobserved_text_updates_can_wait() {
        fn deferred(piece: &str, extra: &str, clause: &str) -> bool {
            let code = format!("struct Log {{ text: str\n{clause} }}\n{extra}\nfn add(o: Log, n: int) {{ for i in 0..n {{ o.text += {piece} }} }}\nfn main() {{}}\n");
            let mut files = Files::read("grow.fdg", HashMap::from([("grow.fdg".into(), code)])).unwrap();
            let p = files.front().unwrap_or_else(|_| panic!("cannot check {piece} {extra} {clause}"));
            let add = p.funcs.iter().find(|f| f.name == "add").unwrap();
            add.body.iter().any(|s| matches!(&s.k, SK::Let(n, ..) if n == "field text"))
        }
        assert!(deferred("str(i)", "", ""));
        for piece in ["chr(i)", "str(10/(n-i-1))", "str(i+n)", "str(int(str(i)))"] {
            assert!(!deferred(piece, "", ""));
        }
        assert!(!deferred("str(i)", "let state = Log { text: \"\" }", ""));
        assert!(!deferred("str(i)", "", "invariant len(text)<8"));
        assert!(!deferred("str(i)", "fn hold() { let m = mutex(0) }", ""));
    }
}
