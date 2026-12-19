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
    let of = |v: usize| if let Ty::Struct(t) = locals[v] { (!structs[t].value).then_some(t) } else { None };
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
