//! `parallel for e in es { step(e) }` with ordinary structs: each part changes fields of its own item in place. No two
//! parts touch the same field of the same struct when (spec/concurrency.md, "Items changed in place")
//! - every change of a field goes through the item itself: `e.x`, `es[i].x` with the loop variable, or a parameter
//!   that gets exactly that item;
//! - every read of a field that the loop changes does so too;
//! - and no struct stands twice in the array, which the loop looks at before it starts (FDG1034, tn_distinct).
//!
//! This file proves the first two and marks the loop (`Conc::For::own`). It goes by how a field is reached and not by
//! which data it may be, so other names, globals and captured values need no care: they are not the item. What a part
//! makes and stores in its item outlives the part (part_stores in conc.rs). The contents of an array, map or struct that
//! an item points to may not change (shared.rs): two items may point to the same one.
use super::conc::{ptr_in, visit, visit_expr, Node, WAY};
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A field of a struct type.
type Fld = (usize, usize);
#[derive(Clone, Default)]
struct Use {
    reads: BTreeMap<Fld, Span>,
    writes: BTreeMap<Fld, Span>,
}
impl Use {
    fn add(&mut self, o: &Use, at: Option<Span>) {
        for (f, sp) in &o.reads {
            self.reads.entry(*f).or_insert(at.unwrap_or(*sp));
        }
        for (f, sp) in &o.writes {
            self.writes.entry(*f).or_insert(at.unwrap_or(*sp));
        }
    }
}
/// What a function does with fields: of the structs that its parameters are, of all others, and which types of
/// function values it calls.
#[derive(Clone, Default)]
struct Fx {
    own: Vec<Use>,
    loose: Use,
    calls: Vec<Ty>,
    /// a struct goes to C code here
    c: Option<Span>,
}
impl Fx {
    fn size(&self) -> usize {
        let n = |u: &Use| u.reads.len() + u.writes.len();
        self.own.iter().map(n).sum::<usize>() + n(&self.loose) + self.calls.len() + self.c.is_some() as usize
    }
}

struct Walk<'a> {
    p: &'a Prog,
    fx: &'a HashMap<usize, Fx>,
    /// locals that are exactly an item, and the number of it in `out.own`
    items: HashMap<usize, usize>,
    /// `for i in a..b`: i, and the arrays `es` of `es[i]` with their numbers
    range: Option<usize>,
    arrs: BTreeMap<usize, (usize, Span)>,
    /// `es[i] = x`: the struct type
    replaced: Option<(usize, Span)>,
    /// locals made in the loop
    inside: std::ops::Range<usize>,
    out: Fx,
}

fn by_value(p: &Prog, s: usize) -> bool {
    p.structs[s].by_value || crate::values::is_vector(&p.structs[s].name)
}
fn struct_of(p: &Prog, t: &Ty) -> Option<usize> {
    if let Ty::Struct(s) = t { Some(*s).filter(|s| !by_value(p, *s)) } else { None }
}
/// All structs that a value of type t leads to.
fn structs_in(p: &Prog, t: &Ty, out: &mut BTreeSet<usize>, seen: &mut HashSet<Ty>) {
    if !matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) || !seen.insert(t.clone()) {
        return;
    }
    match t {
        Ty::Arr(x) | Ty::Map(_, x) => structs_in(p, x, out, seen),
        Ty::Struct(s) => {
            if !by_value(p, *s) {
                out.insert(*s);
            }
            p.structs[*s].tys.iter().for_each(|t| structs_in(p, t, out, seen));
        }
        Ty::Enum(e, _) => p.enums[*e].variants.iter().flat_map(|v| &v.tys).for_each(|t| structs_in(p, t, out, seen)),
        _ => {}
    }
}

impl<'a> Walk<'a> {
    fn new(p: &'a Prog, fx: &'a HashMap<usize, Fx>) -> Self {
        Walk { p, fx, items: HashMap::new(), range: None, arrs: BTreeMap::new(), replaced: None, inside: 0..0, out: Fx::default() }
    }
    /// The number of the item that e is exactly.
    fn item(&mut self, e: &Expr) -> Option<usize> {
        match &e.k {
            EK::Var(_, v) => self.items.get(v).copied(),
            EK::Index(a, k) => {
                let (EK::Var(_, es), EK::Var(_, i), Some(var)) = (&a.k, &k.k, self.range) else { return None };
                if *i != var || self.inside.contains(es) || !matches!(a.ty, Ty::Arr(_)) || struct_of(self.p, &e.ty).is_none() {
                    return None;
                }
                let n = self.out.own.len();
                let k = self.arrs.entry(*es).or_insert((n, e.sp)).0;
                if k == n {
                    self.out.own.push(Use::default());
                }
                Some(k)
            }
            _ => None,
        }
    }
    /// The field f of the struct x, which is not a value struct.
    fn field(&mut self, x: &Expr, s: usize, f: usize, sp: Span, read: bool, write: bool) {
        let k = self.item(x);
        let u = match k {
            Some(k) => &mut self.out.own[k],
            None => &mut self.out.loose,
        };
        if read {
            u.reads.entry((s, f)).or_insert(sp);
        }
        if write {
            u.writes.entry((s, f)).or_insert(sp);
        }
        if k.is_none() {
            self.expr(x);
        }
    }
    /// Something reads all that e holds: `print`, `copy`, `==`, a value for another thread.
    fn whole(&mut self, e: &Expr, write: bool) {
        let p = self.p;
        let (mut all, mut seen) = (BTreeSet::new(), HashSet::new());
        if let (Some(s), Some(k), false) = (struct_of(p, &e.ty), self.item(e), write) {
            for (f, t) in p.structs[s].tys.iter().enumerate() {
                self.out.own[k].reads.entry((s, f)).or_insert(e.sp);
                structs_in(p, t, &mut all, &mut seen);
            }
        } else {
            structs_in(p, &e.ty, &mut all, &mut seen);
            self.expr(e);
        }
        for s in all {
            for f in 0..p.structs[s].tys.len() {
                self.out.loose.reads.entry((s, f)).or_insert(e.sp);
                if write {
                    self.out.loose.writes.entry((s, f)).or_insert(e.sp);
                }
            }
        }
    }
    /// The target of an assignment; `read`: of `+=`.
    fn place(&mut self, e: &Expr, read: bool) {
        match &e.k {
            EK::Var(..) => {}
            EK::Field(x, _, _, f) => match struct_of(self.p, &x.ty) {
                Some(s) => self.field(x, s, *f, e.sp, read, true),
                None => self.place(x, read),
            },
            EK::Index(a, i) => {
                if self.item(e).is_some() {
                    self.replaced = struct_of(self.p, &e.ty).map(|s| (s, e.sp));
                }
                self.expr(i);
                // a lane of a vector is part of the field; an item of an array is not
                if matches!(a.ty, Ty::Struct(_)) { self.place(a, read) } else { self.expr(a) }
            }
            _ => self.expr(e),
        }
    }
    /// A function that runs with arguments that are not known here.
    fn called(&mut self, f: usize, at: Span) {
        let Some(x) = self.fx.get(&f) else { return };
        for u in x.own.iter().chain([&x.loose]) {
            self.out.loose.add(u, Some(at));
        }
        self.more(x, at);
    }
    fn more(&mut self, x: &Fx, at: Span) {
        for t in &x.calls {
            self.calls(t);
        }
        if x.c.is_some() {
            self.out.c.get_or_insert(at);
        }
    }
    fn calls(&mut self, t: &Ty) {
        if !self.out.calls.contains(t) {
            self.out.calls.push(t.clone());
        }
    }
    fn expr(&mut self, e: &Expr) {
        if self.item(e).is_some() {
            return; // only its address
        }
        match &e.k {
            EK::Field(x, _, _, f) => match struct_of(self.p, &x.ty) {
                Some(s) => self.field(x, s, *f, e.sp, true, false),
                None => self.expr(x),
            },
            EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Cap(x, _) | EK::Generic(_, x) | EK::Fun(_, x) => self.expr(x),
            EK::Bin(op, a, b) if op.is_cmp() => {
                self.whole(a, false);
                self.whole(b, false);
            }
            EK::Bin(_, a, b) | EK::Index(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            EK::Call(name, _, a, Callee::User(f)) => {
                // an assignment of a vector or matrix, see src/shader/lower.rs
                if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|p| name.starts_with(p)) && !a.is_empty() {
                    self.place(&a[0], true);
                    a[1..].iter().for_each(|x| self.expr(x));
                    return;
                }
                if self.p.funcs[*f].ext.is_some() {
                    let (mut all, mut seen) = (BTreeSet::new(), HashSet::new());
                    a.iter().for_each(|x| structs_in(self.p, &x.ty, &mut all, &mut seen));
                    if !all.is_empty() {
                        self.out.c.get_or_insert(e.sp);
                    }
                    a.iter().for_each(|x| self.whole(x, !all.is_empty()));
                    return;
                }
                let fx = self.fx;
                for (j, x) in a.iter().enumerate() {
                    let k = self.item(x);
                    if let Some(u) = fx.get(f).and_then(|x| x.own.get(j)) {
                        match k {
                            Some(k) => self.out.own[k].add(u, Some(e.sp)),
                            None => self.out.loose.add(u, Some(e.sp)),
                        }
                    }
                    if k.is_none() {
                        self.expr(x);
                    }
                }
                if let Some(x) = fx.get(f) {
                    self.out.loose.add(&x.loose, Some(e.sp));
                    self.more(x, e.sp);
                }
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                // these look at no item that they get or give
                let only_moves = matches!(b, B::Len | B::Push | B::Pop | B::Insert | B::Remove | B::Get | B::Has | B::Keys | B::Filter | B::Map | B::Any | B::All | B::Count | B::SortBy | B::Reverse | B::Globals | B::Line | B::CallLine | B::Contract);
                for x in a {
                    match &x.k {
                        EK::Func(f) => self.called(*f, x.sp),
                        EK::Fun(..) | EK::Int(_) => self.expr(x),
                        EK::Call(_, _, v, _) if *b == B::Conc => {
                            v.iter().for_each(|x| self.whole(x, false)); // `spawn f(x)`
                            self.expr(x);
                        }
                        _ if matches!(x.ty, Ty::Fn(..)) => {
                            self.calls(&x.ty);
                            if *b == B::Conc {
                                // another thread gets copies of what it captured
                                visit_expr(x, &mut |n| {
                                    if let Node::E(v @ Expr { k: EK::Var(..), .. }) = n {
                                        self.whole(v, false);
                                    }
                                });
                            }
                            self.expr(x);
                        }
                        _ if only_moves => self.expr(x),
                        _ => self.whole(x, *b == B::Conc && matches!(a[0].k, EK::Int(op::FREEZE))),
                    }
                }
            }
            EK::Call(_, _, a, _) => a.iter().for_each(|x| self.whole(x, true)),
            EK::CallFn(f, a) => {
                self.calls(&f.ty);
                self.expr(f);
                a.iter().for_each(|x| self.expr(x));
            }
            EK::Array(v) | EK::Variant(_, _, v) | EK::Closure(_, v) => v.iter().for_each(|x| self.expr(x)),
            EK::Fmt(v) => v.iter().for_each(|x| self.whole(x, false)),
            EK::Struct(_, v) => v.iter().for_each(|x| self.expr(&x.val)),
            EK::Map(v) => v.iter().for_each(|(k, x)| {
                self.expr(k);
                self.expr(x);
            }),
            EK::Match(m) => self.matching(m),
            _ => {}
        }
    }
    fn matching(&mut self, m: &Match) {
        self.expr(&m.on);
        for a in &m.arms {
            self.block(&a.body);
            if let Some(v) = &a.value {
                self.expr(v);
            }
        }
    }
    fn block(&mut self, b: &[Stmt]) {
        b.iter().for_each(|s| self.stmt(s));
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Let(_, _, _, mutable, _, e, id) => {
                self.expr(e);
                if let (false, Some(k)) = (*mutable, self.item(e)) {
                    self.items.insert(*id, k); // another name for exactly the item
                }
            }
            SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::Assign(l, op, r) => {
                self.place(l, op.is_some());
                self.expr(r);
            }
            SK::If(c, a, b) => {
                self.expr(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) | SK::Each(_, _, c, b, _) => {
                self.expr(c);
                self.block(b);
            }
            SK::For(_, _, a, b, body, _) => {
                self.expr(a);
                self.expr(b);
                self.block(body);
            }
            SK::Match(m) => self.matching(m),
            SK::Conc(c) => match &**c {
                Conc::For { a, b, body, .. } => {
                    self.expr(a);
                    self.expr(b);
                    self.block(body);
                }
                Conc::Block { lines, .. } => lines.iter().for_each(|l| self.expr(&l.e)),
                Conc::Lock { m, body, .. } => {
                    self.expr(m);
                    self.block(body);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
}

/// The locals that get another value somewhere in b.
fn assigned(b: &[Stmt]) -> HashSet<usize> {
    let mut v = HashSet::new();
    visit(b, &mut |n| {
        if let Node::S(Stmt { k: SK::Assign(Expr { k: EK::Var(_, x), .. }, ..), .. }) = n {
            v.insert(*x);
        }
    });
    v
}
/// May the body of this loop change items of `es` in place? Cheap, to look at few loops only.
fn may(p: &Prog, f: &Func, c: &Conc) -> bool {
    let Conc::For { b, each, body, id, .. } = c else { return false };
    if *each {
        return matches!(&b.ty, Ty::Arr(t) if struct_of(p, t).is_some());
    }
    let mut y = false;
    visit(body, &mut |n| {
        if let Node::E(Expr { k: EK::Index(a, k), ty, .. }) = n {
            y |= matches!(a.k, EK::Var(_, v) if v < *id && v < f.locals.len()) && matches!(k.k, EK::Var(_, v) if v == *id) && struct_of(p, ty).is_some();
        }
    });
    y
}

/// Marks the loops that change their items in place, and refuses those that change them in another way. `par`: the
/// functions with parallel code; `changes`: whether a loop changes something of an item, by names (src/check/conc.rs).
pub(super) fn own(p: &Prog, par: &[bool], changes: &dyn Fn(usize, &Conc) -> bool) -> Vec<Diag> {
    let mut loops: Vec<(usize, &Conc)> = vec![];
    for (i, f) in p.funcs.iter().enumerate().filter(|f| par[f.0]) {
        visit(&f.body, &mut |n| {
            if let Node::S(Stmt { k: SK::Conc(c), .. }) = n {
                if may(p, f, c) && changes(i, c) {
                    loops.push((i, &**c));
                }
            }
        });
    }
    if loops.is_empty() {
        return vec![];
    }
    look(p, &loops)
}

/// What the statements b of f do, and the arrays `es` whose `es[i]` they use.
fn walk(p: &Prog, fx: &HashMap<usize, Fx>, f: &Func, b: &[Stmt], c: Option<&Conc>) -> (Fx, BTreeMap<usize, (usize, Span)>) {
    let mut w = Walk::new(p, fx);
    let again = assigned(b);
    match c {
        Some(Conc::For { id, end, each, .. }) => {
            w.inside = *id..*end;
            if *each {
                w.out.own.push(Use::default());
                w.items.insert(*id, 0);
            } else {
                w.range = Some(*id);
            }
        }
        _ => {
            w.out.own = vec![Use::default(); f.nparams];
            w.items = (0..f.nparams).filter(|k| !again.contains(k)).map(|k| (k, k)).collect();
        }
    }
    w.block(b);
    // an item that gets a new struct in the loop may be one that another part has too
    if let Some((s, sp)) = w.replaced {
        for f in 0..p.structs[s].tys.len() {
            w.out.loose.writes.entry((s, f)).or_insert(sp);
        }
    }
    (w.out, w.arrs)
}

/// The functions that b calls or names.
fn named(b: &[Stmt], out: &mut Vec<usize>) {
    visit(b, &mut |n| {
        if let Node::E(Expr { k: EK::Call(_, _, _, Callee::User(f)) | EK::Func(f), .. }) = n {
            out.push(*f);
        }
    });
}
/// What the functions do that `from` leads to (only those that `with` accepts), until it does not grow any more.
fn effects(p: &Prog, from: Vec<usize>, with: &dyn Fn(usize) -> bool) -> HashMap<usize, Fx> {
    let mut users: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order: Vec<usize> = vec![];
    let mut seen: HashSet<usize> = HashSet::new();
    let mut stack: Vec<(usize, bool)> = from.into_iter().map(|f| (f, false)).collect();
    while let Some((f, done)) = stack.pop() {
        if done {
            order.push(f);
        } else if p.funcs[f].ext.is_none() && with(f) && seen.insert(f) {
            stack.push((f, true));
            let mut calls = vec![];
            named(&p.funcs[f].body, &mut calls);
            for g in calls {
                users.entry(g).or_default().push(f);
                stack.push((g, false));
            }
        }
    }
    // called functions first
    let at: HashMap<usize, usize> = order.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    let mut fx: HashMap<usize, Fx> = HashMap::new();
    let mut todo: BTreeSet<usize> = (0..order.len()).collect();
    while let Some(i) = todo.pop_first() {
        let f = order[i];
        let x = walk(p, &fx, &p.funcs[f], &p.funcs[f].body, None).0;
        let had = fx.get(&f).map(|o| o.size());
        if had != Some(x.size()) {
            fx.insert(f, x);
            if let Some(u) = users.get(&f) {
                todo.extend(u.iter().map(|g| at[g]).filter(|g| *g <= i));
            }
        }
    }
    fx
}

fn look(p: &Prog, loops: &[(usize, &Conc)]) -> Vec<Diag> {
    // first only what the loops do with their items: most change none. An item goes to functions with such a parameter
    let mut items: BTreeSet<usize> = BTreeSet::new();
    let mut from = vec![];
    for (_, c) in loops {
        let Conc::For { body, b, each, id, .. } = c else { continue };
        if let (true, Ty::Arr(t)) = (*each, &b.ty) {
            items.extend(struct_of(p, t));
        }
        visit(body, &mut |n| {
            if let Node::E(Expr { k: EK::Index(_, i), ty, .. }) = n {
                if matches!(i.k, EK::Var(_, v) if v == *id) {
                    items.extend(struct_of(p, ty));
                }
            }
        });
        named(body, &mut from);
    }
    let gets = |f: usize| p.funcs[f].locals[..p.funcs[f].nparams].iter().any(|t| matches!(t, Ty::Struct(s) if items.contains(s)));
    let fx = effects(p, from, &gets);
    let loops: Vec<&(usize, &Conc)> = loops
        .iter()
        .filter(|(f, c)| {
            let Conc::For { body, .. } = c else { return false };
            walk(p, &fx, &p.funcs[*f], body, Some(c)).0.own.iter().any(|u| !u.writes.is_empty())
        })
        .collect();
    if loops.is_empty() {
        return vec![];
    }
    // then all that these loops run, and what any function value of a type does
    let mut values: HashMap<&Ty, Vec<Result<usize, &Expr>>> = HashMap::new();
    let mut from = vec![];
    for f in p.funcs.iter().filter(|f| f.ext.is_none()) {
        visit(&f.body, &mut |n| {
            if let Node::E(Expr { k: EK::Closure(g, v), ty, .. }) = n {
                let code = if *g == LAMBDA { Err(&v[0]) } else { Ok(*g) };
                from.extend(code.ok());
                if let Err(e) = code {
                    visit_expr(e, &mut |n| {
                        if let Node::E(Expr { k: EK::Call(_, _, _, Callee::User(f)) | EK::Func(f), .. }) = n {
                            from.push(*f);
                        }
                    });
                }
                values.entry(ty).or_default().push(code);
            }
        });
    }
    for (_, c) in &loops {
        let Conc::For { body, .. } = c else { continue };
        named(body, &mut from);
    }
    let fx = effects(p, from, &|_| true);
    let mut by_type: HashMap<&Ty, Fx> = HashMap::new();
    for (t, all) in &values {
        let mut x = Fx::default();
        for code in all {
            let one = match code {
                Ok(g) => fx.get(g).cloned().unwrap_or_default(),
                Err(e) => {
                    let mut w = Walk::new(p, &fx);
                    w.expr(e);
                    w.out
                }
            };
            for u in one.own.iter().chain([&one.loose]) {
                x.loose.add(u, None);
            }
            for t in one.calls {
                if !x.calls.contains(&t) {
                    x.calls.push(t);
                }
            }
            x.c = x.c.or(one.c);
        }
        by_type.insert(t, x);
    }
    let mut errs = vec![];
    for (f, c) in loops {
        let Conc::For { body, b, each, own, .. } = c else { continue };
        let (mut x, arrs) = walk(p, &fx, &p.funcs[*f], body, Some(c));
        let at = body.first().map_or(Span::default(), |s| s.sp);
        let mut done = 0;
        while done < x.calls.len() {
            if let Some(v) = by_type.get(&x.calls[done]) {
                x.loose.add(&v.loose, Some(at));
                for t in &v.calls {
                    if !x.calls.contains(t) {
                        x.calls.push(t.clone());
                    }
                }
                x.c = x.c.or(v.c.map(|_| at));
            }
            done += 1;
        }
        match judge(p, &p.funcs[*f], body, b, *each, x, &arrs) {
            Some(Ok(o)) => _ = own.set(o),
            Some(Err(d)) => errs.push(d),
            None => {}
        }
    }
    errs
}

fn judge(p: &Prog, f: &Func, body: &[Stmt], b: &Expr, each: bool, mut x: Fx, arrs: &BTreeMap<usize, (usize, Span)>) -> Option<Result<Own, Diag>> {
    let with: Vec<usize> = (0..x.own.len()).filter(|k| !x.own[*k].writes.is_empty()).collect();
    let k = *with.first()?;
    let array = arrs.iter().find(|a| a.1 .0 == k).map(|a| (*a.0, a.1 .1));
    let var_name = |v: usize| {
        let mut name = f.params.get(v).map(|p| p.0.clone());
        visit(body, &mut |n| {
            if let Node::E(Expr { k: EK::Var(n, x), .. }) = n {
                if *x == v && name.is_none() {
                    name = Some(n.clone());
                }
            }
        });
        name.unwrap_or("the array".into())
    };
    let name = match (array, &b.k) {
        (Some((v, _)), _) => var_name(v),
        (None, EK::Var(n, _)) if each => n.clone(),
        _ => "the items".into(),
    };
    let me = std::mem::take(&mut x.own[k]);
    for o in &x.own {
        x.loose.add(o, None);
    }
    let fld = |(s, f): &Fld| format!("{}.{}", p.structs[*s].name, p.structs[*s].fields[*f].0);
    let fail = |sp: Span, m: String| Some(Err(Diag::new("FDG0011", sp, m)));
    let s = me.writes.keys().next().unwrap().0;
    if let Some((sp, what)) = me.writes.iter().find_map(|(w, sp)| Some((*sp, ptr_in(p, &p.structs[w.0].tys[w.1], &mut vec![])?))) {
        return Some(Err(Diag::new("FDG0012", sp, format!("a part of this `parallel for` stores {what} in its item, and a C object stays on the thread that made it{WAY}"))));
    }
    if let Some((w, sp)) = x.loose.writes.iter().find(|(w, _)| w.0 == s) {
        let how = if x.c.is_some() { "C code gets a struct here and may change it" } else { "this changes it in a struct that may be the item of another part" };
        return fail(*sp, format!("the parts of this `parallel for` change fields of their own items in place, and {how} (`{}`); change only the item itself (`e.x`, or a function that gets exactly e), and collect changes of others in slots for after the loop", fld(w)));
    }
    if let Some((w, sp)) = x.loose.reads.iter().find(|(w, _)| me.writes.contains_key(w)) {
        return fail(*sp, format!("the parts of this `parallel for` change `{}` of their own items, and this reads it in a struct that may be the item of another part: the value would depend on which part is first; read it before the loop into an array (`let old = map({}, e => e.{})`), or write the new values into slots and store them after the loop", fld(w), if name == "the items" { "es" } else { &name }, p.structs[w.0].fields[w.1].0));
    }
    Some(Ok((array, name)))
}
