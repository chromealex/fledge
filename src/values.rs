//! Value structs (spec/values.md): which structs compiled code passes, returns and stores by value.
//!
//! Structs are shared in Fledge, so this must not be visible. A struct qualifies when nothing can change it after
//! it was made, so that a copy and the original can never differ: no field of it is ever assigned, also not
//! through an inline field of a struct that holds it, and C never sees it. Vectors and matrices are values in the
//! language anyway (spec/shaders.md), so they qualify even though their fields are assigned. Its fields must be
//! numbers, bools, enums without values or value structs, so that it holds no pointers and the memory regions of
//! own.rs never need to look at it; and it must be small, at most `MAX` bytes (matrices may be larger).
//!
//! An enum with values is a value too when all its values are numbers or value structs and it is small, as a
//! `T?` of a number or a vector: a tag and the values of all its variants side by side, never overlapping, so
//! that code can copy all of them without looking at the tag.
//!
//! The interpreter and the bytecode VM ignore this and keep every struct on the heap. The backends read
//! `Struct::value` and the layouts `vat`, in which value structs are stored in place.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// Largest user struct that is a value, in bytes.
pub const MAX: i64 = 64;

/// The vectors and matrices of the shader prelude (spec/shaders.md).
pub fn is_vector(name: &str) -> bool {
    let n = own_name(name);
    crate::shader::VEC_NAMES[..15].contains(&n) || matches!(n, "half2" | "half3" | "half4")
}

/// Sets `value` and `vat` of every struct and enum and `vat` of every variant.
pub fn decide(p: &mut Prog) {
    let n = p.structs.len();
    // structs whose fields are assigned somewhere, or that C sees
    let mut changed = vec![false; n];
    let mut seen_enums = vec![false; p.enums.len()];
    // an object that `delete` frees has an address
    p.structs.iter().zip(&mut changed).for_each(|(s, c)| *c |= s.del);
    for f in p.funcs.iter().filter(|f| f.ext.is_some()) {
        let mut seen = vec![false; n];
        // a struct that C returns by value is a copy that C never sees again (src/cret.rs)
        let by_value = f.ext.as_ref().is_some_and(|x| x.by_value);
        for t in f.locals[..f.nparams].iter().chain((!by_value).then_some(&f.ret_ty)) {
            reach(p, t, &mut seen, &mut seen_enums);
        }
        for (i, s) in seen.into_iter().enumerate() {
            changed[i] |= s;
        }
    }
    // the functions one by one (on all cores for a large program): the structs they change, the enums they receive
    let found = crate::modules::parallel(p.funcs.iter().filter(|f| f.ext.is_none()).collect(), p.funcs.len() >= 1000, |f| {
        let (mut ch, mut en) = (vec![], vec![]);
        if f.may(has::STORE) {
            block(&f.body, p, &mut ch);
        }
        if f.may(has::CONC) {
            threads(&f.body, p, &mut en);
        }
        (ch, en)
    });
    for (ch, en) in found {
        ch.into_iter().for_each(|i| changed[i] = true);
        en.into_iter().for_each(|i| seen_enums[i] = true);
    }
    for (s, c) in p.structs.iter_mut().zip(&changed) {
        s.fixed = !c && !s.by_value && s.name != GLOBALS;
    }
    let scalar = |t: &Ty| matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::Bool | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32) || t.is_plain_enum();
    // grows from nothing, so that a struct that holds itself never qualifies
    let mut value = vec![false; n];
    loop {
        let mut more = false;
        for i in 0..n {
            if value[i] {
                continue;
            }
            let s = &p.structs[i];
            // a `value struct` is copied where it is stored (copies() below), so it may change
            let vector = is_vector(&s.name) || s.by_value;
            if !s.tys.is_empty() && (vector || !changed[i]) && s.tys.iter().all(|t| scalar(t) || matches!(t, Ty::Struct(j) if value[*j])) {
                let l = Layout::placed(&sizes(p, &s.tys, &value, &[]), 0, s.c);
                if vector || l.size <= MAX {
                    p.structs[i].vat = l;
                    value[i] = true;
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
    for i in 0..n {
        p.structs[i].value = value[i];
    }
    // enums with values: a value when all of them are numbers or value structs, as a T? of a number
    for e in 0..p.enums.len() {
        let en = &p.enums[e];
        let tys: Vec<Ty> = en.variants.iter().flat_map(|v| v.tys.clone()).collect();
        if tys.is_empty() || seen_enums[e] || !tys.iter().all(|t| scalar(t) || matches!(t, Ty::Struct(j) if value[*j])) {
            continue;
        }
        let mut l = Layout::sized(&sizes(p, &tys, &value, &[]), 4);
        l.align = l.align.max(4); // the tag; sizeof is a multiple of it, also for a bool?
        l.size = (l.size + l.align - 1) / l.align * l.align;
        if l.size > MAX {
            continue;
        }
        let mut k = 0;
        for v in &mut p.enums[e].variants {
            let n = v.tys.len();
            v.vat = Layout { off: l.off[k..k + n].to_vec(), order: (0..n).collect(), size: l.size, align: l.align };
            k += n;
        }
        p.enums[e].vat = Layout { size: l.size, align: l.align, ..Layout::default() };
        p.enums[e].value = true;
    }
    let venums: Vec<bool> = p.enums.iter().map(|e| e.value).collect();
    for i in 0..n {
        if !value[i] {
            let tys = p.structs[i].tys.clone();
            let own = p.structs[i].del && tys.iter().any(|t| matches!(t, Ty::Struct(j) if value[*j]) || matches!(t, Ty::Enum(j, 0) if venums[*j]));
            p.structs[i].vat = place(p, &tys, &value, &venums, 0, &p.structs[i].at, p.structs[i].c);
            if own {
                crate::delete::room(&mut p.structs[i].vat); // `at` has it already
            }
        }
    }
    for e in 0..p.enums.len() {
        if venums[e] {
            continue;
        }
        for v in 0..p.enums[e].variants.len() {
            let x = &p.enums[e].variants[v];
            p.enums[e].variants[v].vat = place(p, &x.tys, &value, &venums, 4, &x.at, false);
        }
    }
}

/// The layout of fields in compiled code: `at` unless a field is a value struct or enum.
fn place(p: &Prog, tys: &[Ty], value: &[bool], venums: &[bool], start: i64, at: &Layout, c: bool) -> Layout {
    if tys.iter().any(|t| matches!(t, Ty::Struct(j) if value[*j]) || matches!(t, Ty::Enum(j, 0) if venums[*j])) {
        let mut l = Layout::placed(&sizes(p, tys, value, venums), start, c);
        l.align = l.align.max(8);
        l
    } else {
        at.clone()
    }
}

/// Size and alignment of each type in compiled code.
fn sizes(p: &Prog, tys: &[Ty], value: &[bool], venums: &[bool]) -> Vec<(i64, i64)> {
    tys.iter()
        .map(|t| match t {
            Ty::Struct(j) if value[*j] => (p.structs[*j].vat.size, p.structs[*j].vat.align),
            Ty::Enum(j, 0) if venums.get(*j) == Some(&true) => (p.enums[*j].vat.size, p.enums[*j].vat.align),
            t => (t.size(), t.size().min(8)),
        })
        .collect()
}

/// Marks the structs that data of type `t` can hold.
fn reach(p: &Prog, t: &Ty, seen: &mut Vec<bool>, enums: &mut Vec<bool>) {
    match t {
        Ty::Arr(x) => reach(p, x, seen, enums),
        Ty::Map(k, v) => {
            reach(p, k, seen, enums);
            reach(p, v, seen, enums);
        }
        Ty::Fn(a, r) => a.iter().chain([&**r]).for_each(|x| reach(p, x, seen, enums)),
        Ty::Handle(_, x) => reach(p, x, seen, enums),
        Ty::Struct(i) if !seen[*i] => {
            seen[*i] = true;
            for x in &p.structs[*i].tys {
                reach(p, x, seen, enums);
            }
        }
        Ty::Enum(i, 0) if !enums[*i] => {
            enums[*i] = true;
            for v in &p.enums[*i].variants {
                for x in &v.tys {
                    reach(p, x, seen, enums);
                }
            }
        }
        _ => {}
    }
}

/// Marks the enums that `receive` gives (op RECV of src/conc.rs): the runtime makes them, on the heap. All other
/// values go to other threads in place, see Desc in src/conc.rs.
fn threads(b: &[Stmt], p: &Prog, enums: &mut Vec<usize>) {
    fn expr(e: &Expr, p: &Prog, enums: &mut Vec<usize>) {
        if let (EK::Call(_, _, a, Callee::Builtin(B::Conc)), Ty::Enum(i, 0)) = (&e.k, &e.ty) {
            if matches!(a[0].k, EK::Int(o) if o == op::RECV || o == op::RING_POP) {
                enums.push(*i);
            }
        }
        if let EK::Match(m) = &e.k {
            for a in &m.arms {
                threads(&a.body, p, enums);
            }
        }
        parts(e, &mut |x| expr(x, p, enums));
    }
    for s in b {
        for (e, _) in exprs(s) {
            expr(e, p, enums);
        }
        for b in blocks(s) {
            threads(b, p, enums);
        }
    }
}

fn block(b: &[Stmt], p: &Prog, changed: &mut Vec<usize>) {
    for s in b {
        if let SK::Assign(l, ..) = &s.k {
            if let EK::Field(x, ..) = &l.k {
                inside(x, changed);
            }
        }
        for (e, _) in exprs(s) {
            expr(e, p, changed);
        }
        for b in blocks(s) {
            block(b, p, changed);
        }
    }
}

/// `x` changes in place: so do the structs it is a field of, which hold it in place.
fn inside(x: &Expr, changed: &mut Vec<usize>) {
    let mut e = x;
    loop {
        if let Ty::Struct(i) = e.ty {
            changed.push(i);
        }
        match &e.k {
            EK::Field(b, ..) => e = b,
            _ => return,
        }
    }
}

fn expr(e: &Expr, p: &Prog, changed: &mut Vec<usize>) {
    if let EK::Call(_, _, a, Callee::User(f)) = &e.k {
        // the prelude functions that change a vector or matrix in place, see shader/lower.rs
        let n = &p.funcs[*f].name;
        if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|s| n.starts_with(s)) {
            if let EK::Field(x, ..) = &a[0].k {
                inside(x, changed);
            }
        }
    }
    if let EK::Match(m) = &e.k {
        for a in &m.arms {
            block(&a.body, p, changed);
        }
    }
    parts(e, &mut |x| expr(x, p, changed));
}

/// Copies for `value struct`s (spec/values.md): wherever one is stored in a new place — a variable, item, field,
/// map value, variant, capture, argument or result — and it is not new already, it becomes `copy(x)`. Compiled code
/// keeps value structs in place, so there the copy costs nothing (the backends pass it through); the interpreter
/// and the VM, which keep every struct on the heap, copy it, and so give the same results.
/// Runs after `lift`, so that captures are expressions.
pub fn copies(p: &mut Prog) {
    let bv: Vec<bool> = p.structs.iter().map(|s| s.by_value).collect();
    if !bv.contains(&true) {
        return;
    }
    let c = Copies { bv: &bv };
    for f in p.funcs.iter_mut().filter(|f| f.ext.is_none()) {
        c.block(&mut f.body);
    }
}

struct Copies<'a> {
    bv: &'a [bool],
}
impl Copies<'_> {
    fn is(&self, t: &Ty) -> bool {
        matches!(t, Ty::Struct(i) if self.bv[*i])
    }
    fn block(&self, b: &mut [Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn stmt(&self, s: &mut Stmt) {
        match &mut s.k {
            SK::Let(.., e, _) | SK::Return(Some(e)) => self.own(e),
            SK::Assign(l, op, r) => {
                self.expr(l);
                if op.is_none() && self.is(&l.ty) { self.own(r) } else { self.expr(r) }
            }
            SK::Expr(e) | SK::Assert(e) => self.expr(e),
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
            SK::Conc(c) => match &mut **c {
                Conc::For { a, b, body, .. } => {
                    self.expr(a);
                    self.expr(b);
                    self.block(body);
                }
                Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| self.own(&mut l.e)),
                Conc::Lock { m, body, .. } => {
                    self.expr(m);
                    self.block(body);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
    fn matching(&self, m: &mut Match) {
        self.expr(&mut m.on);
        for a in &mut m.arms {
            self.block(&mut a.body);
            if let Some(v) = &mut a.value {
                self.expr(v); // the match as a whole is copied where it is stored
            }
        }
    }
    /// `e` is stored in a place of its own.
    fn own(&self, e: &mut Expr) {
        self.expr(e);
        let new = match &e.k {
            EK::Struct(..) | EK::CallFn(..) => true,
            EK::Call(_, _, _, Callee::User(_)) => true, // its `return` copies
            EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Copy | B::Pop | B::Remove),
            _ => false,
        };
        if self.is(&e.ty) && !new {
            let x = std::mem::replace(e, Expr { k: EK::Known, sp: e.sp, ty: Ty::Void, paren: false, height: 1, rg: ANY });
            *e = Expr { k: EK::Call("copy".into(), x.sp, vec![], Callee::Builtin(B::Copy)), sp: x.sp, ty: x.ty.clone(), paren: false, height: x.height + 1, rg: ANY };
            if let EK::Call(_, _, a, _) = &mut e.k {
                a.push(x);
            }
        }
    }
    fn expr(&self, e: &mut Expr) {
        match &mut e.k {
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) | EK::Func(_) | EK::Known | EK::Generic(..) => {}
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => self.expr(x),
            EK::Fun(_, x) => self.own(x),
            EK::Bin(_, l, r) | EK::Index(l, r) => {
                self.expr(l);
                self.expr(r);
            }
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                // the argument that the built-in keeps
                let kept = match b {
                    B::Push | B::Array => Some(1),
                    B::Insert => Some(2),
                    _ => None,
                };
                for (k, x) in a.iter_mut().enumerate() {
                    if Some(k) == kept { self.own(x) } else { self.expr(x) }
                }
            }
            EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Closure(_, a) => a.iter_mut().for_each(|x| self.own(x)),
            EK::Fmt(a) => a.iter_mut().for_each(|x| self.expr(x)),
            EK::CallFn(g, a) => {
                self.expr(g);
                a.iter_mut().for_each(|x| self.own(x));
            }
            EK::Struct(_, v) => v.iter_mut().for_each(|i| self.own(&mut i.val)),
            EK::Map(v) => v.iter_mut().for_each(|(k, x)| {
                self.expr(k);
                self.own(x);
            }),
            EK::Match(m) => self.matching(m),
        }
    }
}

/// Changes to a `var` that holds a value struct which nothing reads afterwards: as in `var e = items[i]` and
/// `e.hp -= 1`, written for shared structs, where the change was meant for the item. `vars` tells which locals
/// hold value structs. Gives the place changed, and the name and value of the `let`/`var`.
pub fn lost(body: &[Stmt], vars: &[bool]) -> Vec<(crate::diag::Span, String, Option<crate::diag::Span>)> {
    let mut w = Walk { vars, pos: 0, loops: vec![], decl: Default::default(), reads: vec![], writes: vec![] };
    w.block(body);
    let mut out = vec![];
    for (v, at, sp, loops) in &w.writes {
        let (d, name, init) = w.decl.get(v).cloned().unwrap_or((0, String::new(), None));
        let later = |r: usize| r > *at || loops.iter().any(|(s, e)| *s > d && (*s..=*e).contains(&r));
        if !w.reads.iter().any(|(x, r)| x == v && later(*r)) && !name.is_empty() {
            out.push((*sp, name, init));
        }
    }
    out
}
struct Walk<'a> {
    vars: &'a [bool],
    pos: usize,
    /// loops around: where they start, and their end once known (usize::MAX until then)
    loops: Vec<usize>,
    decl: std::collections::HashMap<usize, (usize, String, Option<crate::diag::Span>)>,
    reads: Vec<(usize, usize)>,
    /// local, position, place, and the loops around it as (start, end)
    writes: Vec<(usize, usize, crate::diag::Span, Vec<(usize, usize)>)>,
}
impl Walk<'_> {
    fn tick(&mut self) -> usize {
        self.pos += 1;
        self.pos
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn looped(&mut self, f: &mut dyn FnMut(&mut Self)) {
        let start = self.tick();
        self.loops.push(start);
        let first = self.writes.len();
        f(self);
        self.loops.pop();
        let end = self.tick();
        for w in &mut self.writes[first..] {
            for l in &mut w.3 {
                if l.0 == start {
                    l.1 = end;
                }
            }
        }
    }
    /// `x` is changed in place: returns the local it changes, when that holds a value struct.
    fn root(&self, x: &Expr) -> Option<usize> {
        let mut e = x;
        while let EK::Field(b, ..) = &e.k {
            e = b;
        }
        match e.k {
            EK::Var(_, id) if !std::ptr::eq(e, x) && self.vars.get(id) == Some(&true) => Some(id),
            _ => None,
        }
    }
    fn write(&mut self, v: usize, sp: crate::diag::Span) {
        let at = self.tick();
        let loops = self.loops.iter().map(|s| (*s, usize::MAX)).collect();
        self.writes.push((v, at, sp, loops));
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Let(n, _, _, _, _, e, id) => {
                self.expr(e);
                let at = self.tick();
                if self.vars.get(*id) == Some(&true) {
                    self.decl.insert(*id, (at, n.clone(), Some(e.sp).filter(|_| matches!(e.k, EK::Index(..) | EK::Field(..) | EK::Var(..)))));
                }
            }
            SK::Assign(l, _, r) => {
                self.expr(r);
                match self.root(l) {
                    Some(v) => self.write(v, l.sp),
                    None if matches!(l.k, EK::Var(..)) => {}
                    None => self.expr(l),
                }
            }
            SK::Expr(e) => match &e.k {
                EK::Call(n, _, a, _) if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|p| n.starts_with(p)) && self.root(&a[0]).is_some() => {
                    a[1..].iter().for_each(|x| self.expr(x));
                    let v = self.root(&a[0]).unwrap();
                    self.write(v, e.sp);
                }
                _ => self.expr(e),
            },
            SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::If(c, a, b) => {
                self.expr(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => self.looped(&mut |w| {
                w.expr(c);
                w.block(b);
            }),
            SK::For(_, _, a, b, body, _) => {
                self.expr(a);
                self.expr(b);
                self.looped(&mut |w| w.block(body));
            }
            SK::Each(_, _, a, body, _) => {
                self.expr(a);
                self.looped(&mut |w| w.block(body));
            }
            SK::Match(m) => self.matching(m),
            SK::Conc(c) => match &**c {
                Conc::For { a, b, body, .. } => {
                    self.expr(a);
                    self.expr(b);
                    self.looped(&mut |w| w.block(body));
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
    fn matching(&mut self, m: &Match) {
        self.expr(&m.on);
        for a in &m.arms {
            self.block(&a.body);
            if let Some(v) = &a.value {
                self.expr(v);
            }
        }
    }
    fn expr(&mut self, e: &Expr) {
        match &e.k {
            EK::Var(_, id) => {
                let at = self.tick();
                self.reads.push((*id, at));
            }
            EK::Match(m) => self.matching(m),
            _ => parts(e, &mut |x| self.expr(x)),
        }
    }
}
