//! Turns `parallel`, `spawn`, `lock`, channels, mutexes and atomics (spec/concurrency.md) into plain code after
//! `lift`: closures made here and calls of the runtime (B::Conc, `tn_conc` in src/runtime.c), so that the backends
//! need nothing else. A body of `parallel for`, a line of `parallel { }` and a call of `spawn` become functions
//! of their own whose first parameter is the closure, like the functions that `lift` makes. Values that go to
//! another thread are copied by the runtime as a descriptor of their type says (`Desc`). At the end, every
//! task, channel, mutex and atomic is a Ptr.
use crate::ast::*;
use crate::diag::Span;
use std::collections::HashMap;

mod habits;
pub use habits::habits;

/// The function with the first `spawn` of the lowered program, if any: wasm32 builds have no threads for it.
pub fn first_spawn(p: &Prog) -> Option<&str> {
    p.funcs.iter().find(|f| {
        let mut found = false;
        each_expr(&f.body, &mut |e| found |= is_op(e, op::SPAWN));
        found
    }).map(|f| f.name.as_str())
}

/// C functions of the standard modules that call a function value later, on threads of their own.
pub const HANDS: &[&str] = &["fdg_http_serve", "fdg_http_start", "fdg_jobs_add", "fdg_websocket_serve", "fdg_websocket_start"];

/// Function values that go to other threads are copied, as arguments are. Only a closure itself can say what it
/// holds, so in a program that gives one away, each closure gets a descriptor of its values behind the address of
/// its code (tn_cp_val in src/runtime.c, `f`), and the calls of HANDS get a copy.
fn describe(p: &mut Prog) {
    let hands = |p: &Prog, e: &Expr| match &e.k {
        EK::Call(_, _, _, Callee::User(f)) => p.funcs.get(*f).and_then(|f| f.ext.as_ref()).is_some_and(|x| HANDS.contains(&x.sym.as_str())),
        EK::Call(_, _, a, Callee::Builtin(B::Conc)) => matches!(a[0].k, EK::Int(op::SPAWN)) && matches!(a[1].k, EK::CallFn(..)),
        _ => false,
    };
    // nothing gives one away
    let mut any = p.funcs.iter().any(|f| f.ext.as_ref().is_some_and(|x| HANDS.contains(&x.sym.as_str())));
    for f in p.funcs.iter().filter(|f| f.may(has::CONC)) {
        each_expr(&f.body, &mut |e| any |= hands(p, e));
    }
    if !any {
        return;
    }
    any = false;
    // all functions of the program, which a host may call too, and those of the standard modules that they reach
    let mut seen: Vec<bool> = p.funcs.iter().map(|f| f.ext.is_none() && p.std_at(f.sp).is_none()).collect();
    let mut todo: Vec<usize> = (0..seen.len()).filter(|i| seen[*i]).collect();
    while let (Some(i), false) = (todo.pop(), any) {
        let mut next = vec![];
        each_expr(&p.funcs[i].body, &mut |e| {
            any |= hands(p, e);
            if let EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) | EK::Closure(f, _) = &e.k {
                next.push(*f);
            }
        });
        for f in next {
            if p.funcs.get(f).is_some_and(|f| f.ext.is_none()) && !seen[f] {
                seen[f] = true;
                todo.push(f);
            }
        }
    }
    if !any {
        return;
    }
    // the descriptors, from the layouts as they are now; all values move by 8 bytes
    let mut texts: HashMap<usize, String> = HashMap::new();
    for f in &p.funcs {
        each_expr(&f.body, &mut |e| {
            let EK::Closure(g, caps) = &e.k else { return };
            if texts.contains_key(g) {
                return;
            }
            let env = &p.funcs[*g].env;
            let tys: Vec<Ty> = caps.iter().map(|c| c.ty.clone()).collect();
            let off: Vec<i32> = env.off.iter().map(|o| o + 8).collect();
            let size = if caps.is_empty() { 16 } else { env.size + 8 };
            let t = Desc::all(p, true, |d| {
                d.own = true;
                d.ents.push(String::new());
                let f = d.env(size, &tys, &off);
                d.ents[0] = format!("r {f}");
                d.ents.join("|")
            });
            texts.insert(*g, t);
        });
    }
    for g in texts.keys() {
        let f = &mut p.funcs[*g];
        f.env.off.iter_mut().for_each(|o| *o += 8);
        f.env.off.insert(0, 8);
        f.env.order.iter_mut().for_each(|o| *o += 1);
        f.env.order.insert(0, 0);
        f.env.size = if f.env.off.len() == 1 { 16 } else { f.env.size + 8 };
        f.env.align = f.env.align.max(8);
        each_expr_mut(&mut f.body, &mut |e| {
            if let EK::Cap(_, o) = &mut e.k {
                *o += 8;
            }
        });
    }
    let give: Vec<bool> = p.funcs.iter().map(|f| f.ext.as_ref().is_some_and(|x| HANDS.contains(&x.sym.as_str()))).collect();
    for f in &mut p.funcs {
        each_expr_mut(&mut f.body, &mut |e| {
            let sp = e.sp;
            match &mut e.k {
                EK::Closure(g, caps) => caps.insert(0, text(texts[g].clone(), sp)),
                EK::Call(_, _, a, Callee::User(g)) if give.get(*g) == Some(&true) => {
                    for x in a.iter_mut().filter(|x| matches!(x.ty, Ty::Fn(..))) {
                        let (ty, sp) = (x.ty.clone(), x.sp);
                        let was = std::mem::replace(x, ex(EK::Known, sp, Ty::Void));
                        *x = conc(op::HAND, vec![was], sp, ty);
                    }
                }
                _ => {}
            }
        });
    }
}

/// Gives whether there was anything to lower. `run`: the program goes on to the backends, which know handles only as
/// addresses.
pub fn lower(p: &mut Prog, run: bool) -> bool {
    describe(p);
    // which functions have anything to lower, and whether there is a `spawn`; on all cores for a large program
    let found = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= 1000, |f| {
        let (mut spawns, mut any) = (false, false);
        if !f.may(has::CONC) {
            return (false, false);
        }
        let lowered = |s: &Stmt| matches!(s.k, SK::Conc(_)) || s.k.stream().is_some() || matches!(&s.k, SK::Each(_, _, c, ..) if matches!(c.ty, Ty::Handle(CHAN, _)));
        each_expr(&f.body, &mut |e| {
            spawns |= is_op(e, op::SPAWN);
            any |= matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::Conc)));
            // the loop of `sum(q, f)` over a stream stands in a match (src/check/stream.rs), which may be anywhere
            if let EK::Match(m) = &e.k {
                m.arms.iter().for_each(|a| each_stmt(&a.body, &mut |s| any |= lowered(s)));
            }
        });
        each_stmt(&f.body, &mut |s| any |= lowered(s));
        (spawns, any)
    });
    let spawns = found.iter().any(|x| x.0);
    // before any function is lowered, as a body may call each of them
    let mut stores: HashMap<usize, _> = (0..p.funcs.len()).filter(|i| found[*i].1).map(|i| (i, crate::check::all_part_stores(p, &p.funcs[i]))).collect();
    for i in 0..p.funcs.len() {
        let f = &p.funcs[i];
        if f.ext.is_some() || !found[i].1 && !(spawns && (f.name == "main" || f.is_test)) {
            continue;
        }
        let stores = stores.remove(&i).unwrap_or_default();
        let mut body = std::mem::take(&mut p.funcs[i].body);
        let mut l = Low { p, f: i, stores };
        l.block(&mut body);
        let f = &p.funcs[i];
        if spawns && (f.name == "main" || f.is_test) {
            // `main` and each test wait for their tasks at the end
            let sp = f.sp;
            let join = || Stmt { k: SK::Expr(conc(op::JOIN_ALL, vec![int(sp.line as i128, sp)], sp, Ty::Void)), sp };
            before_returns(&mut body, &join);
            if !matches!(body.last(), Some(Stmt { k: SK::Return(_), .. })) {
                body.push(join());
            }
        }
        p.funcs[i].body = body;
    }
    for f in p.funcs.iter_mut().filter(|f| f.may(has::CONC)) {
        moves(f);
    }
    let any = found.iter().any(|x| x.1) || spawns;
    if !run {
        return any;
    }
    // a handle is an address for the backends, and its region has a reference (see Ty::counted)
    let many = p.funcs.len() >= 1000;
    crate::modules::parallel(p.funcs.chunks_mut(64).collect(), many, |part| {
        for f in part {
            f.locals.iter_mut().for_each(plain);
            plain(&mut f.ret_ty);
            each_expr_mut(&mut f.body, &mut |e| plain(&mut e.ty));
        }
    });
    p.structs.iter_mut().for_each(|s| s.tys.iter_mut().for_each(plain));
    p.enums.iter_mut().for_each(|e| e.variants.iter_mut().for_each(|v| v.tys.iter_mut().for_each(plain)));
    any
}

fn plain(t: &mut Ty) {
    let counted = t.counted();
    match t {
        Ty::Handle(_, x) if counted => **x = Ty::Void,
        Ty::Handle(..) => *t = Ty::Ptr,
        Ty::Arr(x) => plain(x),
        Ty::Map(k, v) => {
            plain(k);
            plain(v)
        }
        Ty::Fn(ps, r) => {
            ps.iter_mut().for_each(plain);
            plain(r)
        }
        _ => {}
    }
}

fn is_op(e: &Expr, o: i128) -> bool {
    matches!(&e.k, EK::Call(_, _, a, Callee::Builtin(B::Conc)) if matches!(a[0].k, EK::Int(x) if x == o))
}
fn ex(k: EK, sp: Span, ty: Ty) -> Expr {
    Expr { k, sp, rg: ty.rg(), ty, paren: false, height: 1 }
}
fn int(v: i128, sp: Span) -> Expr {
    Expr { k: EK::Int(v), sp, ty: Ty::Int, paren: false, height: 1, rg: (v as i64, v as i64) }
}
fn text(s: String, sp: Span) -> Expr {
    ex(EK::Str(s), sp, Ty::Str)
}
fn var(id: usize, ty: &Ty, sp: Span) -> Expr {
    ex(EK::Var(format!("v{id}"), id), sp, ty.clone())
}
fn conc(o: i128, args: Vec<Expr>, sp: Span, ty: Ty) -> Expr {
    let mut a = vec![int(o, sp)];
    a.extend(args);
    ex(EK::Call("conc".into(), sp, a, Callee::Builtin(B::Conc)), sp, ty)
}
/// an int of a long that fits
fn narrow(e: Expr) -> Expr {
    let sp = e.sp;
    ex(EK::Call("int".into(), sp, vec![e], Callee::Builtin(B::Int)), sp, Ty::Int)
}
fn long(e: Expr) -> Expr {
    if e.ty == Ty::Long {
        return e;
    }
    let sp = e.sp;
    ex(EK::Widen(Box::new(e)), sp, Ty::Long)
}
fn item(a: Expr, ty: &Ty) -> Expr {
    let sp = a.sp;
    ex(EK::Index(Box::new(a), Box::new(int(0, sp))), sp, ty.clone())
}
fn stmt(k: SK, sp: Span) -> Stmt {
    Stmt { k, sp }
}
fn let_(id: usize, e: Expr, mutable: bool) -> Stmt {
    let sp = e.sp;
    stmt(SK::Let(format!("v{id}"), sp, sp, mutable, None, e, id), sp)
}
/// A value that holds no memory of a thread: copied as its bytes, and kept by a part as it is.
pub(crate) fn bits(t: &Ty) -> bool {
    !matches!(t, Ty::Str | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0) | Ty::Fn(..) | Ty::Obj) && !t.counted()
}

/// Bytes of `t` in compiled code, where value structs and enums are in place (spec/values.md; values::decide
/// ran before this pass).
fn csize(p: &Prog, t: &Ty) -> i64 {
    match (p.value(t), p.venum(t)) {
        (Some(s), _) => p.structs[s].vat.size,
        (_, Some(e)) => p.enums[e].vat.size,
        _ => t.size(),
    }
}

/// The descriptor of a type for the runtime, see tn_cp_val in src/runtime.c. Compiled code has its layouts
/// (`vat`), in which value structs and enums are `n Z`, copied as their bytes (they hold no pointers); the
/// interpreter keeps all structs on the heap (`at`). When the two differ the text is "compiled#interpreter".
struct Desc<'a> {
    p: &'a Prog,
    heap: bool,
    /// function values are copied too; else they are shared, as in the jobs of a graph
    fns: bool,
    /// for what a function value captured: a database is one for all threads
    own: bool,
    ents: Vec<String>,
    seen: Vec<(Ty, usize)>,
}
impl<'a> Desc<'a> {
    /// the descriptor that `make` writes, for compiled code and for the interpreter
    fn both(p: &'a Prog, make: impl Fn(&mut Desc<'a>) -> String) -> String {
        Desc::all(p, true, make)
    }
    fn all(p: &'a Prog, fns: bool, make: impl Fn(&mut Desc<'a>) -> String) -> String {
        let c = make(&mut Desc { p, heap: false, fns, own: false, ents: vec![], seen: vec![] });
        let h = make(&mut Desc { p, heap: true, fns, own: false, ents: vec![], seen: vec![] });
        if c == h { c } else { format!("{c}#{h}") }
    }
    fn of(p: &Prog, t: &Ty) -> String {
        Desc::both(p, |d| {
            d.ent(t);
            d.ents.join("|")
        })
    }
    fn value(&self, t: &Ty) -> bool {
        !self.heap && self.p.is_value(t)
    }
    fn size(&self, t: &Ty) -> i64 {
        if self.heap { t.size() } else { csize(self.p, t) }
    }
    fn ent(&mut self, t: &Ty) -> usize {
        if let Some((_, i)) = self.seen.iter().find(|x| x.0 == *t) {
            return *i;
        }
        let i = self.ents.len();
        self.ents.push(String::new());
        self.seen.push((t.clone(), i));
        let s = match t {
            _ if self.value(t) => format!("n {}", self.size(t)),
            Ty::Str => "s".to_string(),
            Ty::Arr(x) => format!("a {} {}", self.size(x), self.ent(x)),
            Ty::Map(k, v) => {
                let v = if v.is_128() {
                    self.ents.push("b".into());
                    self.ents.len() - 1
                } else if self.value(v) {
                    // a map has a pointer to it, where an array and a struct have the value itself
                    self.ents.push(format!("r {} 0", self.size(v)));
                    self.ents.len() - 1
                } else {
                    self.ent(v)
                };
                format!("m {} {v}", crate::cgen::key_str(k))
            }
            Ty::Struct(s) if self.own && self.p.is_database(&self.p.structs[*s]) => "h".into(),
            Ty::Struct(s) => {
                let st = &self.p.structs[*s];
                let l = if self.heap { &st.at } else { &st.vat };
                let (size, tys, off) = (l.size, st.tys.clone(), l.off.clone());
                format!("r {}", self.fields(size, &tys, &off))
            }
            Ty::Enum(e, 0) => {
                let vs: Vec<(i64, Vec<Ty>, Vec<i32>)> = self.p.enums[*e].variants.iter().map(|v| if self.heap { &v.at } else { &v.vat }).zip(&self.p.enums[*e].variants).map(|(l, v)| (l.size, v.tys.clone(), l.off.clone())).collect();
                let all: Vec<String> = vs.iter().map(|(z, tys, off)| if tys.is_empty() { "0 0".into() } else { self.fields(*z, tys, off) }).collect();
                format!("e {} {}", vs.len(), all.join(" "))
            }
            Ty::Obj => "q".into(), // the same object, with a reference of the other thread
            Ty::Fn(..) if self.fns => "f".into(),
            t if t.counted() => "k".into(), // the same one, with a reference of the region that the copy is in
            Ty::Handle(..) | Ty::Ptr | Ty::Fn(..) => "h".into(),
            _ => format!("n {}", t.size()),
        };
        self.ents[i] = s;
        i
    }
    /// `Z N (o t)*` of a block of `size` bytes, in which value structs and enums are in place
    fn fields(&mut self, size: i64, tys: &[Ty], off: &[i32]) -> String {
        let mut v = vec![];
        for (k, t) in tys.iter().enumerate() {
            if (!bits(t) || matches!(t, Ty::Fn(..))) && !self.value(t) {
                let e = self.ent(t);
                v.push(format!("{} {e}", off[k]));
            }
        }
        format!("{size} {} {}", v.len(), v.join(" ")).trim_end().to_string()
    }
    /// `Z N (o t)*` of the values of a closure, where each value struct or enum is a box of its own
    fn env(&mut self, size: i64, tys: &[Ty], off: &[i32]) -> String {
        let mut f = self.fields(size, tys, off);
        let mut boxes: Vec<String> = vec![];
        for (k, t) in tys.iter().enumerate() {
            if self.value(t) {
                let e = format!("r {} 0", self.size(t));
                self.ents.push(e);
                boxes.push(format!("{} {}", off[k], self.ents.len() - 1));
            }
        }
        if !boxes.is_empty() {
            let mut w = f.splitn(3, ' ');
            let (z, n, rest) = (w.next().unwrap(), w.next().unwrap().parse::<usize>().unwrap(), w.next().unwrap_or(""));
            f = format!("{z} {} {rest} {}", n + boxes.len(), boxes.join(" ")).split_whitespace().collect::<Vec<_>>().join(" ");
        }
        f
    }
}

struct Low<'a> {
    p: &'a mut Prog,
    f: usize,
    /// what parts store in items, of loops and of `parallel { }` (check::all_part_stores)
    stores: (HashMap<usize, u8>, HashMap<usize, u8>),
}
impl Low<'_> {
    fn local(&mut self, t: Ty) -> usize {
        let l = &mut self.p.funcs[self.f].locals;
        l.push(t);
        l.len() - 1
    }
    fn ty(&self, id: usize) -> Ty {
        self.p.funcs[self.f].locals[id].clone()
    }
    fn block(&mut self, b: &mut Vec<Stmt>) {
        for s in std::mem::take(b) {
            self.stmt(s, b);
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
    fn stmt(&mut self, mut s: Stmt, out: &mut Vec<Stmt>) {
        // what is inside first
        match &mut s.k {
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::Assign(l, _, r) => {
                self.expr(l);
                self.expr(r);
            }
            SK::If(c, a, b) => {
                self.expr(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => {
                self.expr(c);
                self.block(b);
            }
            SK::For(_, _, a, b, body, _) => {
                self.expr(a);
                self.expr(b);
                self.block(body);
            }
            SK::Each(_, _, e, body, _) => {
                self.expr(e);
                self.block(body);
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
        let sp = s.sp;
        match s.k {
            SK::Conc(c) => match *c {
                Conc::For { a, b, each, body, id, own, keeps, .. } => self.par_for(a, b, each, body, id, own.into_inner(), keeps.into_inner(), sp, out),
                Conc::Block { lines, keeps } => self.par_lines(lines, keeps.into_inner(), sp, out),
                Conc::Lock { m, body, id, .. } => self.lock(m, body, id, sp, out),
            },
            SK::Each(_, _, c, body, id) if matches!(c.ty, Ty::Handle(CHAN, _)) => self.receive_all(c, body, id, sp, out),
            k if k.stream().is_some() => self.stream(k, out),
            k => out.push(stmt(k, sp)),
        }
    }
    fn expr(&mut self, e: &mut Expr) {
        if let EK::Match(m) = &mut e.k {
            return self.matching(m);
        }
        kids(e).into_iter().for_each(|x| self.expr(x));
        // len of atomics or of a ring
        if let EK::Call(_, _, a, Callee::Builtin(B::Len)) = &mut e.k {
            if let Ty::Handle(k, _) = a[0].ty {
                let sp = e.sp;
                let h = a.pop().unwrap();
                *e = narrow(conc(op::LEN, vec![h, int(k as i128, sp)], sp, Ty::Long));
            }
            return;
        }
        let EK::Call(_, _, a, Callee::Builtin(B::Conc)) = &mut e.k else { return };
        let EK::Int(o) = a[0].k else { unreachable!() };
        let (sp, line) = (e.sp, int(e.sp.line as i128, e.sp));
        let mut a: Vec<Expr> = std::mem::take(a).into_iter().skip(1).collect();
        let inner = |t: &Ty| match t {
            Ty::Handle(_, x) => (**x).clone(),
            _ => unreachable!(),
        };
        *e = match o {
            op::SPAWN => self.spawn(a.pop().unwrap(), sp, e.ty.clone()),
            op::WAIT => {
                let r = inner(&a[0].ty);
                if r == Ty::Void {
                    conc(o, vec![a.pop().unwrap(), text(String::new(), sp), line], sp, Ty::Void)
                } else {
                    let arr = Ty::Arr(Box::new(r.clone()));
                    item(conc(o, vec![a.pop().unwrap(), text(Desc::of(self.p, &arr), sp), line], sp, arr), &r)
                }
            }
            op::CHAN_NEW | op::CLOSE => {
                a.push(line);
                conc(o, a, sp, e.ty.clone())
            }
            op::SEND => {
                let t = inner(&a[0].ty);
                let x = a.pop().unwrap();
                if t == x.ty && matches!(t, Ty::Int | Ty::Long | Ty::U64) {
                    let bytes = int(if t == Ty::Int { 4 } else { 8 }, sp);
                    conc(op::SEND_INT, vec![a.pop().unwrap(), x, bytes, line], sp, Ty::Void)
                } else {
                    let one = ex(EK::Array(vec![x]), sp, Ty::Arr(Box::new(t.clone())));
                    conc(o, vec![a.pop().unwrap(), one, text(Desc::of(self.p, &t), sp), line], sp, Ty::Void)
                }
            }
            op::RECV => {
                let t = inner(&a[0].ty);
                let Ty::Enum(w, 0) = e.ty else { unreachable!() };
                // values::decide keeps this enum on the heap: the runtime gives its address
                let v0 = &self.p.enums[w].variants[0];
                let desc = Desc::both(self.p, |d| {
                    let some = if d.heap { &v0.at } else { &v0.vat };
                    d.ents.push(String::new());
                    let v = d.ent(&t);
                    d.ents[0] = format!("o {} {} {v}", some.size, some.off[0]);
                    d.ents.join("|")
                });
                conc(o, vec![a.pop().unwrap(), text(desc, sp), line], sp, e.ty.clone())
            }
            op::MUTEX_NEW => {
                let t = inner(&e.ty);
                let x = a.pop().unwrap();
                let one = ex(EK::Array(vec![x]), sp, Ty::Arr(Box::new(t.clone())));
                conc(o, vec![one, text(Desc::of(self.p, &t), sp)], sp, e.ty.clone())
            }
            op::FREEZE => {
                let t = e.ty.clone();
                let arr = Ty::Arr(Box::new(t.clone()));
                let one = ex(EK::Array(vec![a.pop().unwrap()]), sp, arr.clone());
                item(conc(o, vec![one, text(Desc::of(self.p, &t), sp)], sp, arr), &t)
            }
            op::ATOMICS_NEW => {
                a.push(line);
                conc(o, a, sp, e.ty.clone())
            }
            op::ATOMICS_ADD | op::ATOMICS_GET | op::ATOMICS_SET | op::ATOMICS_CAS => {
                // the index in the low 32 bits, the line above them
                let i = a.remove(1);
                let low = ex(EK::Bin(Op::BitAnd, Box::new(long(i)), Box::new(ex(EK::Int(0xFFFF_FFFF), sp, Ty::Long))), sp, Ty::Long);
                let at = ex(EK::Bin(Op::BitOr, Box::new(low), Box::new(ex(EK::Int((sp.line as i128) << 32), sp, Ty::Long))), sp, Ty::Long);
                a.insert(1, at);
                conc(o, a, sp, e.ty.clone())
            }
            op::RING_NEW => {
                let t = inner(&e.ty);
                // the bytes of an item in place, or (the interpreter) in a box of its own
                conc(o, vec![a.pop().unwrap(), text(Desc::of(self.p, &t), sp), line], sp, e.ty.clone())
            }
            op::RING_PUSH => {
                let t = inner(&a[0].ty);
                let x = a.pop().unwrap();
                let one = ex(EK::Array(vec![x]), sp, Ty::Arr(Box::new(t)));
                conc(o, vec![a.pop().unwrap(), one], sp, Ty::Bool)
            }
            op::RING_POP => {
                let Ty::Enum(w, 0) = e.ty else { unreachable!() };
                let v0 = &self.p.enums[w].variants[0];
                let desc = Desc::both(self.p, |d| {
                    let some = if d.heap { &v0.at } else { &v0.vat };
                    format!("o {} {} 0", some.size, some.off[0])
                });
                conc(o, vec![a.pop().unwrap(), text(desc, sp)], sp, e.ty.clone())
            }
            op::RING_READ | op::RING_WRITE => narrow(conc(o, a, sp, Ty::Long)),
            op::JOB => self.job(a, sp),
            op::RUN => {
                a.push(line);
                conc(o, a, sp, Ty::Void)
            }
            _ => conc(o, a, sp, e.ty.clone()),
        };
    }

    /// `job(g, f, after)`: the closure of f and a text for the runtime, "line keeps offsets...;descriptor" (see
    /// tn_job_add in src/runtime.c). check::conc::jobs added the locals that f may change and whether it grows them.
    fn job(&mut self, mut a: Vec<Expr>, sp: Span) -> Expr {
        let info = match a.last() {
            Some(Expr { k: EK::Str(s), .. }) if a.len() == 4 => {
                let s = s.clone();
                a.pop();
                s
            }
            _ => "-1:1".into(),
        };
        let after = if a.len() == 3 { a.pop().unwrap() } else { ex(EK::Int(0), sp, Ty::Long) };
        let cl = a.pop().unwrap();
        let g = a.pop().unwrap();
        let (env, caps) = match &cl.k {
            EK::Closure(f, caps) => (self.p.funcs[*f].env.clone(), caps.clone()),
            _ => (Layout::new(&[], 8), vec![]),
        };
        let tys: Vec<Ty> = caps.iter().map(|c| c.ty.clone()).collect();
        let desc = Desc::all(self.p, false, |d| {
            d.ents.push(String::new());
            let f = d.env(env.size, &tys, &env.off);
            d.ents[0] = format!("r {f}");
            d.ents.join("|")
        });
        // a captured array or struct keeps the job's memory when the job stores memory into it (check::conc::jobs
        // says what): a value struct holds none in compiled code, the interpreter keeps value structs on the heap
        let p = &*self.p;
        let (mut kc, mut ki) = (false, false);
        let mut offs: Vec<String> = vec![];
        for w in info.split_whitespace() {
            let (id, what) = w.split_once(':').unwrap_or((w, "1"));
            let id = id.parse::<i64>().unwrap_or(-1);
            let structs: Option<Vec<usize>> = match what {
                "0" => Some(vec![]),
                _ => what.strip_prefix('s').and_then(|l| l.split(',').map(|i| i.parse().ok()).collect()),
            };
            let at = caps.iter().position(|c| matches!(c.k, EK::Var(_, v) if v as i64 == id));
            match (at, structs) {
                (Some(k), Some(ss)) if matches!(tys[k], Ty::Arr(_) | Ty::Struct(_)) => {
                    offs.push(env.off[k].to_string());
                    kc |= ss.iter().any(|&i| !p.is_value(&Ty::Struct(i)));
                    ki |= !ss.is_empty();
                }
                (Some(k), _) => {
                    // grows, or a type whose memory the job may change otherwise: kept as it is
                    offs.push(env.off[k].to_string());
                    kc = true;
                    ki = true;
                }
                (None, _) => {
                    offs.push("-1".into());
                    kc = true;
                    ki = true;
                }
            }
        }
        let keeps = kc as u8 | (ki as u8) << 1;
        let t = format!("{} {keeps} {};{desc}", sp.line, offs.join(" "));
        narrow(conc(op::JOB, vec![g, cl, text(t, sp), after], sp, Ty::Long))
    }

    /// `spawn f(x, y)`: a function of the closure and an array for the result, which calls f with the values
    /// in the closure
    fn spawn(&mut self, call: Expr, sp: Span, ty: Ty) -> Expr {
        let r = call.ty.clone();
        let (g, args) = match call.k {
            EK::Call(n, nsp, args, c) => (Err((n, nsp, c)), args),
            EK::CallFn(g, args) => (Ok(*g), args),
            _ => unreachable!(),
        };
        let mut caps: Vec<Expr> = vec![];
        if let Ok(g) = &g {
            caps.push(g.clone());
        }
        caps.extend(args);
        let env = Layout::new(&caps.iter().map(|c| c.ty.clone()).collect::<Vec<_>>(), 8);
        let out = Ty::Arr(Box::new(r.clone()));
        let fty = Ty::Fn(vec![out.clone()], Box::new(Ty::Void));
        let me = ex(EK::Var("closure".into(), 0), sp, fty.clone());
        let mut vals: Vec<Expr> = caps.iter().enumerate().map(|(k, c)| ex(EK::Cap(Box::new(me.clone()), env.off[k]), c.sp, c.ty.clone())).collect();
        let body = match g {
            Ok(_) => {
                let g = vals.remove(0);
                ex(EK::CallFn(Box::new(g), vals), sp, r.clone())
            }
            Err((n, nsp, c)) => ex(EK::Call(n, nsp, vals, c), sp, r.clone()),
        };
        let body = if r == Ty::Void { body } else { ex(EK::Call("push".into(), sp, vec![var(1, &out, sp), body], Callee::Builtin(B::Push)), sp, Ty::Void) };
        // what the runtime copies for the task: the closure with the values in it
        let tys: Vec<Ty> = caps.iter().map(|c| c.ty.clone()).collect();
        let env_desc = Desc::all(self.p, true, |d| {
            d.ents.push(String::new());
            let f = d.env(env.size, &tys, &env.off);
            d.ents[0] = format!("r {f}");
            d.ents.join("|")
        });
        let res = if r == Ty::Void { String::new() } else { Desc::of(self.p, &r) };
        let parent = &self.p.funcs[self.f];
        self.p.funcs.push(Func {
            name: format!("{} spawn", parent.name),
            sp,
            params: vec![],
            ret: None,
            body: vec![stmt(SK::Expr(body), sp)],
            is_test: false,
            ext: None,
            nparams: 2,
            locals: vec![fty.clone(), out],
            ret_ty: Ty::Void,
            env,
            has: 0,
        });
        let cl = ex(EK::Closure(self.p.funcs.len() - 1, caps), sp, fty);
        conc(op::SPAWN, vec![cl, text(env_desc, sp), text(res, sp), int(sp.line as i128, sp)], sp, ty)
    }

    /// Makes a function of `body` (written with the local ids of this function), whose parameters after the
    /// closure are the locals `params`. Locals that `body` declares become locals of the new function, others
    /// it reads are captured; `sums` are locals that become new ones. Gives the closure.
    fn outline(&mut self, mut body: Vec<Stmt>, params: &[usize], what: &str) -> Expr {
        let sp = body.first().map_or(Span::default(), |s| s.sp);
        let mut decl = vec![];
        declared(&body, &mut decl);
        decl.sort_unstable();
        decl.dedup();
        let parent = &self.p.funcs[self.f];
        let ptys: Vec<Ty> = params.iter().map(|i| parent.locals[*i].clone()).collect();
        let fty = Ty::Fn(ptys.clone(), Box::new(Ty::Void));
        let mut locals = vec![fty.clone()];
        let mut map: HashMap<usize, usize> = HashMap::new();
        for (k, p) in params.iter().enumerate() {
            map.insert(*p, k + 1);
            locals.push(ptys[k].clone());
        }
        for d in &decl {
            if !map.contains_key(d) {
                map.insert(*d, locals.len());
                locals.push(parent.locals[*d].clone());
            }
        }
        // the captured variables, by first use
        let mut caps: Vec<usize> = vec![];
        each_expr(&body, &mut |e| {
            if let EK::Var(_, id) = e.k {
                if !map.contains_key(&id) && !caps.contains(&id) {
                    caps.push(id);
                }
            }
        });
        let ctys: Vec<Ty> = caps.iter().map(|c| parent.locals[*c].clone()).collect();
        let env = Layout::new(&ctys, 8);
        let me = ex(EK::Var("closure".into(), 0), sp, fty.clone());
        // A body of `parallel for` reads its captured values into locals first: it cannot change them, and the
        // loop of a part then knows that they stay, as the loop of a plain `for` does (checks of an index once for
        // the part, src/fast.rs `in_range`), instead of reading them again from the closure after every store.
        // Only plain values and arrays of them: a store of memory into data from outside is the business of src/own.rs,
        // which must see that the data is the closure's.
        let mut first = vec![];
        if what == "parallel for" {
            for (k, c) in caps.iter().enumerate() {
                if !(bits(&ctys[k]) || matches!(&ctys[k], Ty::Arr(t) if bits(t))) {
                    continue;
                }
                let n = locals.len();
                locals.push(ctys[k].clone());
                map.insert(*c, n);
                first.push(let_(n, ex(EK::Cap(Box::new(me.clone()), env.off[k]), sp, ctys[k].clone()), false));
            }
        }
        walk(&mut body, &mut |e| {
            if let EK::Var(_, id) = e.k {
                e.k = match map.get(&id) {
                    Some(n) => EK::Var(format!("v{n}"), *n),
                    None => EK::Cap(Box::new(me.clone()), env.off[caps.iter().position(|c| *c == id).unwrap()]),
                };
            }
        }, &mut |id| *id = map[id]);
        first.append(&mut body);
        let body = first;
        let name = format!("{} {what}", parent.name);
        let cl: Vec<Expr> = caps.iter().zip(&ctys).map(|(c, t)| var(*c, t, sp)).collect();
        self.p.funcs.push(Func { name, sp, params: vec![], ret: None, body, is_test: false, ext: None, nparams: 1 + params.len(), locals, ret_ty: Ty::Void, env, has: 0 });
        ex(EK::Closure(self.p.funcs.len() - 1, cl), sp, fty)
    }

    #[allow(clippy::too_many_arguments)]
    fn par_for(&mut self, a: Expr, b: Expr, each: bool, body: Vec<Stmt>, id: usize, own: Option<Own>, seen: Option<u8>, sp: Span, out: &mut Vec<Stmt>) {
        let mut decl = vec![id];
        declared(&body, &mut decl);
        // the sums: `total += e` of a long or u64 from outside
        let mut sums: Vec<usize> = vec![];
        each_stmt(&body, &mut |s| {
            if let SK::Assign(Expr { k: EK::Var(_, v), .. }, Some(Op::Add), _) = &s.k {
                if !decl.contains(v) && !sums.contains(v) {
                    sums.push(*v);
                }
            }
        });
        let st = sums.first().map_or(Ty::Long, |v| self.ty(*v));
        // a store of memory into data from outside keeps the part's memory: in compiled code (1) a value struct, as a
        // simd vector, is in place and holds none; the interpreter (2) keeps it on the heap
        let mut keeps = 0u8;
        let p = &*self.p;
        each_stmt(&body, &mut |s| {
            if let SK::Assign(l, _, r) = &s.k {
                if root(l).is_some_and(|v| !decl.contains(&v)) && !bits(&r.ty) {
                    keeps |= if p.is_value(&r.ty) { 2 } else { 3 };
                }
            }
        });
        let (lo, hi, acc) = (self.local(Ty::Long), self.local(Ty::Long), self.local(Ty::Arr(Box::new(st.clone()))));
        let rs: Vec<usize> = sums.iter().map(|_| self.local(st.clone())).collect();
        let mut check = None;
        let (from, to) = if each {
            let items = self.local(b.ty.clone());
            let n = ex(EK::Call("len".into(), sp, vec![var(items, &b.ty, sp)], Callee::Builtin(B::Len)), sp, Ty::Int);
            let t = b.ty.clone();
            out.push(let_(items, b, false));
            if let Some((_, name)) = own {
                check = Some(distinct(var(items, &t, sp), long(int(0, sp)), long(n.clone()), &name, sp));
            }
            (long(int(0, sp)), long(n))
        } else if let Some((Some((v, _)), name)) = own {
            // by its number: the body may name it only in a loop of its own, which is a function by now
            let es = var(v, &self.ty(v), sp);
            let (from, to) = (self.local(Ty::Long), self.local(Ty::Long));
            out.push(let_(from, long(a), false));
            out.push(let_(to, long(b), false));
            check = Some(distinct(es, var(from, &Ty::Long, sp), var(to, &Ty::Long, sp), &name, sp));
            (var(from, &Ty::Long, sp), var(to, &Ty::Long, sp))
        } else {
            (long(a), long(b))
        };
        // the part: items lo to hi-1
        let mut body = body;
        if !sums.is_empty() {
            let map: HashMap<usize, usize> = sums.iter().copied().zip(rs.iter().copied()).collect();
            walk(&mut body, &mut |e| {
                if let EK::Var(_, v) = e.k {
                    if let Some(r) = map.get(&v) {
                        e.k = EK::Var(format!("v{r}"), *r);
                    }
                }
            }, &mut |_| {});
        }
        let narrow = |v: usize| {
            let x = var(v, &Ty::Long, sp);
            ex(EK::Call("int".into(), sp, vec![x], Callee::Builtin(B::Int)), sp, Ty::Int)
        };
        let lt = self.ty(id);
        let mut part: Vec<Stmt> = rs.iter().map(|r| let_(*r, ex(EK::Int(0), sp, st.clone()), true)).collect();
        if each {
            let Ty::Arr(it) = self.ty(match &out.last().unwrap().k {
                SK::Let(.., i) => *i,
                _ => unreachable!(),
            }) else {
                unreachable!()
            };
            let items = match &out.last().unwrap().k {
                SK::Let(.., i) => *i,
                _ => unreachable!(),
            };
            let j = self.local(Ty::Int);
            let mut inner = vec![let_(id, ex(EK::Index(Box::new(var(items, &Ty::Arr(it.clone()), sp)), Box::new(var(j, &Ty::Int, sp))), sp, lt.clone()), false)];
            inner.extend(body);
            part.push(stmt(SK::For(format!("v{j}"), sp, narrow(lo), narrow(hi), inner, j), sp));
        } else if lt == Ty::Long {
            part.push(stmt(SK::For(format!("v{id}"), sp, var(lo, &Ty::Long, sp), var(hi, &Ty::Long, sp), body, id), sp));
        } else {
            part.push(stmt(SK::For(format!("v{id}"), sp, narrow(lo), narrow(hi), body, id), sp));
        }
        let at = Ty::Arr(Box::new(st.clone()));
        for (k, r) in rs.iter().enumerate() {
            let slot = ex(EK::Index(Box::new(var(acc, &at, sp)), Box::new(int(k as i128, sp))), sp, st.clone());
            part.push(stmt(SK::Assign(slot, None, var(*r, &st, sp)), sp));
        }
        // slots into arrays that other names of the body may share (check::conc::shared_slots): one thread when
        // they are the same
        let mut slot_arrs: Vec<usize> = vec![];
        let mut used: Vec<usize> = vec![];
        each_stmt(&part, &mut |s| {
            if let SK::Assign(Expr { k: EK::Index(a, _), .. }, _, _) = &s.k {
                if let EK::Var(_, v) = a.k {
                    if !decl.contains(&v) && !slot_arrs.contains(&v) {
                        slot_arrs.push(v);
                    }
                }
            }
        });
        each_expr(&part, &mut |e| {
            if let EK::Var(_, v) = e.k {
                if !decl.contains(&v) && !used.contains(&v) {
                    used.push(v);
                }
            }
        });
        // a slot of data keeps it in both; what goes into the item itself may be memory in the interpreter only
        let stores = self.stores.0.get(&id).copied().unwrap_or(0);
        let keeps = both(keeps | stores, seen, sp);
        let mut flags = int(sums.len() as i128 | (keeps as i128) << 8, sp);
        for &o in &slot_arrs {
            let t = self.ty(o);
            for &u in used.iter().filter(|u| **u != o && self.ty(**u) == t) {
                let same = conc(op::SAME, vec![var(o, &t, sp), var(u, &t, sp)], sp, Ty::Long);
                let bit = ex(EK::Bin(Op::Mul, Box::new(same), Box::new(ex(EK::Int(1024), sp, Ty::Long))), sp, Ty::Long);
                flags = ex(EK::Bin(Op::Add, Box::new(long(flags)), Box::new(bit)), sp, Ty::Long);
            }
        }
        let cl = self.outline(part, &[lo, hi, acc], "parallel for");
        out.extend(check);
        let call = conc(op::PAR_FOR, vec![from, to, cl, flags], sp, if sums.is_empty() { Ty::Void } else { at.clone() });
        if sums.is_empty() {
            out.push(stmt(SK::Expr(call), sp));
            return;
        }
        let got = self.local(at.clone());
        out.push(let_(got, call, false));
        for (k, v) in sums.iter().enumerate() {
            let x = ex(EK::Index(Box::new(var(got, &at, sp)), Box::new(int(k as i128, sp))), sp, st.clone());
            out.push(stmt(SK::Assign(var(*v, &st, sp), Some(Op::Add), x), sp));
        }
    }

    /// `parallel { }`: deep in recursion the lines as they are, else closures for the runtime
    fn par_lines(&mut self, lines: Vec<Line>, seen: Option<u8>, sp: Span, out: &mut Vec<Stmt>) {
        let plain: Vec<Stmt> = lines
            .iter()
            .map(|l| match &l.name {
                Some((n, nsp)) => stmt(SK::Let(n.clone(), *nsp, l.sp, false, None, l.e.clone(), l.id), l.sp),
                None => stmt(SK::Expr(l.e.clone()), l.sp),
            })
            .collect();
        let mut par = vec![];
        self.par_lines_conc(lines, seen, sp, &mut par);
        out.push(stmt(SK::If(conc(op::DEEP, vec![], sp, Ty::Bool), plain, par), sp));
    }
    fn par_lines_conc(&mut self, lines: Vec<Line>, seen: Option<u8>, sp: Span, out: &mut Vec<Stmt>) {
        let mut cls = vec![];
        let stores = lines.first().and_then(|l| self.stores.1.get(&l.sp.s)).copied().unwrap_or(0);
        let mut keeps = false;
        let mut named = vec![];
        let at: Vec<String> = lines.iter().map(|l| l.sp.line.to_string()).collect();
        for l in lines {
            let lsp = l.sp;
            let body = match &l.name {
                Some(_) => {
                    let t = l.e.ty.clone();
                    let at = Ty::Arr(Box::new(t.clone()));
                    let slot = self.local(at.clone());
                    out.push(let_(slot, conc(op::NEW_SLOT, vec![int(csize(self.p, &t) as i128, lsp)], lsp, at.clone()), false));
                    keeps |= !bits(&t);
                    named.push((l.name.clone().unwrap(), l.id, slot, t.clone(), lsp));
                    stmt(SK::Assign(item(var(slot, &at, lsp), &t), None, l.e), lsp)
                }
                None => stmt(SK::Expr(l.e), lsp),
            };
            cls.push(self.outline(vec![body], &[], "parallel line"));
        }
        let ft = Ty::Fn(vec![], Box::new(Ty::Void));
        let arr = ex(EK::Array(cls), sp, Ty::Arr(Box::new(ft)));
        out.push(stmt(SK::Expr(conc(op::PAR_LINES, vec![arr, int(both(if keeps { 3 } else { stores }, seen, sp) as i128, sp), text(at.join(" "), sp)], sp, Ty::Void)), sp));
        for ((n, nsp), id, slot, t, lsp) in named {
            let v = item(var(slot, &Ty::Arr(Box::new(t.clone())), lsp), &t);
            out.push(stmt(SK::Let(n, nsp, lsp, false, None, v, id), lsp));
        }
    }

    fn lock(&mut self, m: Expr, mut body: Vec<Stmt>, id: usize, sp: Span, out: &mut Vec<Stmt>) {
        let t = self.ty(id);
        let mv = match m.k {
            EK::Var(_, v) => v,
            _ => {
                let v = self.local(m.ty.clone());
                out.push(let_(v, m, false));
                v
            }
        };
        let mt = self.ty(mv);
        let desc = Desc::of(self.p, &t);
        let at = Ty::Arr(Box::new(t.clone()));
        let line = int(sp.line as i128, sp);
        let got = conc(op::LOCK, vec![var(mv, &mt, sp), text(desc.clone(), sp), line.clone()], sp, at.clone());
        out.push(stmt(SK::Let(format!("v{id}"), sp, sp, true, None, item(got, &t), id), sp));
        let unlock = || {
            let one = ex(EK::Array(vec![var(id, &t, sp)]), sp, at.clone());
            stmt(SK::Expr(conc(op::UNLOCK, vec![var(mv, &mt, sp), one, text(desc.clone(), sp), line.clone()], sp, Ty::Void)), sp)
        };
        let ret = self.p.funcs[self.f].ret_ty.clone();
        let hold = |l: &mut Self| l.local(ret.clone());
        leave(&mut body, 0, &unlock, &mut |e| {
            let r = hold(self);
            (let_(r, e, false), var(r, &ret, sp))
        });
        body.push(unlock());
        out.extend(body);
    }

    /// `for r in q` over a stream, as src/check/stream.rs makes it: without its block, and with the `stop` that
    /// follows the loop also before each `return` in it
    fn stream(&mut self, k: SK, out: &mut Vec<Stmt>) {
        let SK::If(_, mut b, _) = k else { unreachable!() };
        // no longer the mark: the block around may be all of a user's `if`, which would look like a stream then
        if let SK::Let(n, ..) = &mut b[0].k {
            *n = "_".into();
        }
        if b.len() == 3 {
            let stop = b.pop().unwrap();
            let ret = self.p.funcs[self.f].ret_ty.clone();
            // depth 1: a `break` or `continue` goes on to the loop or to the `stop` after it
            leave(&mut b, 1, &|| stop.clone(), &mut |e| {
                let (r, sp) = (self.local(ret.clone()), e.sp);
                (let_(r, e, false), var(r, &ret, sp))
            });
            b.push(stop);
        }
        out.extend(b);
    }

    /// `for x in c`: receives until c is closed and empty
    fn receive_all(&mut self, c: Expr, mut body: Vec<Stmt>, id: usize, sp: Span, out: &mut Vec<Stmt>) {
        let t = self.ty(id);
        let cv = match c.k {
            EK::Var(_, v) => v,
            _ => {
                let v = self.local(c.ty.clone());
                out.push(let_(v, c, false));
                v
            }
        };
        let ct = self.ty(cv);
        // Every int fits in a long. A closed channel therefore needs no
        // array or in-band int value to distinguish it from a message.
        if t == Ty::Int {
            let m = self.local(Ty::Long);
            let got = conc(op::NEXT_INT, vec![var(cv, &ct, sp), int(sp.line as i128, sp)], sp, Ty::Long);
            let end = ex(EK::Int(i64::MAX as i128), sp, Ty::Long);
            let empty = ex(EK::Bin(Op::Eq, Box::new(var(m, &Ty::Long, sp)), Box::new(end)), sp, Ty::Bool);
            let mut each = vec![let_(m, got, false), stmt(SK::If(empty, vec![stmt(SK::Break, sp)], vec![]), sp), let_(id, narrow(var(m, &Ty::Long, sp)), false)];
            each.append(&mut body);
            out.push(stmt(SK::While(ex(EK::Bool(true), sp, Ty::Bool), each), sp));
            return;
        }
        let at = Ty::Arr(Box::new(t.clone()));
        let m = self.local(at.clone());
        let got = conc(op::RECV_ARR, vec![var(cv, &ct, sp), text(Desc::of(self.p, &t), sp), int(sp.line as i128, sp)], sp, at.clone());
        let n = ex(EK::Call("len".into(), sp, vec![var(m, &at, sp)], Callee::Builtin(B::Len)), sp, Ty::Int);
        let empty = ex(EK::Bin(Op::Eq, Box::new(n), Box::new(int(0, sp))), sp, Ty::Bool);
        let mut each = vec![let_(m, got, false), stmt(SK::If(empty, vec![stmt(SK::Break, sp)], vec![]), sp), let_(id, item(var(m, &at, sp), &t), false)];
        each.append(&mut body);
        out.push(stmt(SK::While(ex(EK::Bool(true), sp, Ty::Bool), each), sp));
    }
}

/// The local at the root of a place: `x`, `x[i]`, `x.f[i]`.
fn root(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Var(_, v) => Some(*v),
        EK::Index(x, _) | EK::Field(x, ..) => root(x),
        _ => None,
    }
}

/// Puts `unlock` before each way out of a lock block: `return` (its value first held in a local made by
/// `hold`), also the one that `?` makes inside an expression, and `break` and `continue` of loops outside of it.
fn leave(b: &mut Vec<Stmt>, depth: usize, unlock: &dyn Fn() -> Stmt, hold: &mut dyn FnMut(Expr) -> (Stmt, Expr)) {
    for mut s in std::mem::take(b) {
        let sp = s.sp;
        match &mut s.k {
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => leave_expr(e, depth, unlock, hold),
            SK::Assign(l, _, r) => {
                leave_expr(l, depth, unlock, hold);
                leave_expr(r, depth, unlock, hold);
            }
            SK::If(c, x, y) => {
                leave_expr(c, depth, unlock, hold);
                leave(x, depth, unlock, hold);
                leave(y, depth, unlock, hold);
            }
            SK::While(c, x) | SK::Each(_, _, c, x, _) => {
                leave_expr(c, depth, unlock, hold);
                leave(x, depth + 1, unlock, hold);
            }
            SK::For(_, _, i, n, x, _) => {
                leave_expr(i, depth, unlock, hold);
                leave_expr(n, depth, unlock, hold);
                leave(x, depth + 1, unlock, hold);
            }
            SK::Match(m) => leave_match(m, depth, unlock, hold),
            SK::Conc(_) | SK::Return(None) | SK::Break | SK::Continue => {}
        }
        match s.k {
            SK::Return(Some(e)) => {
                let (h, v) = hold(e);
                b.extend([h, unlock(), stmt(SK::Return(Some(v)), sp)]);
            }
            SK::Return(None) => b.extend([unlock(), s]),
            SK::Break | SK::Continue if depth == 0 => b.extend([unlock(), s]),
            _ => b.push(s),
        }
    }
}
fn leave_match(m: &mut Match, depth: usize, unlock: &dyn Fn() -> Stmt, hold: &mut dyn FnMut(Expr) -> (Stmt, Expr)) {
    leave_expr(&mut m.on, depth, unlock, hold);
    for a in &mut m.arms {
        leave(&mut a.body, depth, unlock, hold);
        if let Some(v) = &mut a.value {
            leave_expr(v, depth, unlock, hold);
        }
    }
}
fn leave_expr(e: &mut Expr, depth: usize, unlock: &dyn Fn() -> Stmt, hold: &mut dyn FnMut(Expr) -> (Stmt, Expr)) {
    match &mut e.k {
        EK::Match(m) => leave_match(m, depth, unlock, hold),
        _ => kids(e).into_iter().for_each(|x| leave_expr(x, depth, unlock, hold)),
    }
}

/// Puts `join` before every `return` of a function.
fn before_returns(b: &mut Vec<Stmt>, join: &dyn Fn() -> Stmt) {
    for s in std::mem::take(b) {
        let mut s = s;
        match &mut s.k {
            SK::Return(_) => b.push(join()),
            SK::If(_, x, y) => {
                before_returns(x, join);
                before_returns(y, join);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => before_returns(x, join),
            SK::Match(m) => m.arms.iter_mut().for_each(|a| before_returns(&mut a.body, join)),
            SK::Let(.., e, _) | SK::Assign(_, _, e) | SK::Expr(e) => {
                if let EK::Match(m) = &mut e.k {
                    m.arms.iter_mut().for_each(|a| before_returns(&mut a.body, join));
                }
            }
            _ => {}
        }
        b.push(s);
    }
}

/// The direct parts of an expression, except those of a match.
pub(crate) fn kids(e: &mut Expr) -> Vec<&mut Expr> {
    match &mut e.k {
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) | EK::Fun(_, x) | EK::Generic(_, x) => vec![&mut **x],
        EK::Bin(_, l, r) | EK::Index(l, r) => vec![&mut **l, &mut **r],
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) | EK::Closure(_, a) => a.iter_mut().collect(),
        EK::CallFn(g, a) => {
            let mut v = vec![&mut **g];
            v.extend(a.iter_mut());
            v
        }
        EK::Struct(_, v) => v.iter_mut().map(|i| &mut i.val).collect(),
        EK::Map(v) => v.iter_mut().flat_map(|(k, x)| [k, x]).collect(),
        _ => vec![],
    }
}

/// Calls `f` for every expression in `b` (inner ones first) and `id` for every local that it declares.
pub(crate) fn walk(b: &mut [Stmt], f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    for s in b {
        match &mut s.k {
            SK::Let(.., e, i) => {
                walk_expr(e, f, id);
                id(i);
            }
            SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => walk_expr(e, f, id),
            SK::Assign(l, _, r) => {
                walk_expr(l, f, id);
                walk_expr(r, f, id);
            }
            SK::If(c, x, y) => {
                walk_expr(c, f, id);
                walk(x, f, id);
                walk(y, f, id);
            }
            SK::While(c, x) => {
                walk_expr(c, f, id);
                walk(x, f, id);
            }
            SK::For(_, _, a, b, x, i) => {
                walk_expr(a, f, id);
                walk_expr(b, f, id);
                id(i);
                walk(x, f, id);
            }
            SK::Each(_, _, e, x, i) => {
                walk_expr(e, f, id);
                id(i);
                walk(x, f, id);
            }
            SK::Match(m) => walk_match(m, f, id),
            SK::Conc(c) => match &mut **c {
                Conc::For { a, b, body, id: i, .. } => {
                    walk_expr(a, f, id);
                    walk_expr(b, f, id);
                    id(i);
                    walk(body, f, id);
                }
                Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| walk_expr(&mut l.e, f, id)),
                Conc::Lock { m, body, id: i, .. } => {
                    walk_expr(m, f, id);
                    id(i);
                    walk(body, f, id);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
}
fn walk_match(m: &mut Match, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    walk_expr(&mut m.on, f, id);
    for a in &mut m.arms {
        a.binds.iter_mut().for_each(|b| id(&mut b.1));
        walk(&mut a.body, f, id);
        if let Some(v) = &mut a.value {
            walk_expr(v, f, id);
        }
    }
}
pub(crate) fn walk_expr(e: &mut Expr, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    match &mut e.k {
        EK::Match(m) => walk_match(m, f, id),
        EK::Fun(names, x) => {
            names.iter_mut().for_each(|n| id(&mut n.2));
            walk_expr(x, f, id);
        }
        _ => kids(e).into_iter().for_each(|x| walk_expr(x, f, id)),
    }
    f(e);
}
/// The locals that `b` declares.
fn declared(b: &[Stmt], out: &mut Vec<usize>) {
    look(b, &mut |_| {}, &mut |i| out.push(i));
}
fn each_expr(b: &[Stmt], f: &mut dyn FnMut(&Expr)) {
    look(b, f, &mut |_| {});
}
/// `walk` without changing anything: the same order of calls.
fn look(b: &[Stmt], f: &mut dyn FnMut(&Expr), id: &mut dyn FnMut(usize)) {
    for s in b {
        match &s.k {
            SK::Let(.., e, i) => {
                look_expr(e, f, id);
                id(*i);
            }
            SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => look_expr(e, f, id),
            SK::Assign(l, _, r) => {
                look_expr(l, f, id);
                look_expr(r, f, id);
            }
            SK::If(c, x, y) => {
                look_expr(c, f, id);
                look(x, f, id);
                look(y, f, id);
            }
            SK::While(c, x) => {
                look_expr(c, f, id);
                look(x, f, id);
            }
            SK::For(_, _, a, b, x, i) => {
                look_expr(a, f, id);
                look_expr(b, f, id);
                id(*i);
                look(x, f, id);
            }
            SK::Each(_, _, e, x, i) => {
                look_expr(e, f, id);
                id(*i);
                look(x, f, id);
            }
            SK::Match(m) => look_match(m, f, id),
            SK::Conc(c) => match &**c {
                Conc::For { a, b, body, id: i, .. } => {
                    look_expr(a, f, id);
                    look_expr(b, f, id);
                    id(*i);
                    look(body, f, id);
                }
                Conc::Block { lines, .. } => lines.iter().for_each(|l| look_expr(&l.e, f, id)),
                Conc::Lock { m, body, id: i, .. } => {
                    look_expr(m, f, id);
                    id(*i);
                    look(body, f, id);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
}
fn look_match(m: &Match, f: &mut dyn FnMut(&Expr), id: &mut dyn FnMut(usize)) {
    look_expr(&m.on, f, id);
    for a in &m.arms {
        a.binds.iter().for_each(|b| id(b.1));
        look(&a.body, f, id);
        if let Some(v) = &a.value {
            look_expr(v, f, id);
        }
    }
}
fn look_expr(e: &Expr, f: &mut dyn FnMut(&Expr), id: &mut dyn FnMut(usize)) {
    match &e.k {
        EK::Match(m) => look_match(m, f, id),
        EK::Fun(names, x) => {
            names.iter().for_each(|n| id(n.2));
            look_expr(x, f, id);
        }
        // the same parts as `kids`
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) | EK::Generic(_, x) => look_expr(x, f, id),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            look_expr(l, f, id);
            look_expr(r, f, id);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) | EK::Closure(_, a) => a.iter().for_each(|x| look_expr(x, f, id)),
        EK::CallFn(g, a) => {
            look_expr(g, f, id);
            a.iter().for_each(|x| look_expr(x, f, id));
        }
        EK::Struct(_, v) => v.iter().for_each(|i| look_expr(&i.val, f, id)),
        EK::Map(v) => v.iter().for_each(|(k, x)| {
            look_expr(k, f, id);
            look_expr(x, f, id);
        }),
        _ => {}
    }
    f(e);
}
pub fn each_expr_mut(b: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    walk(b, f, &mut |_| {});
}
/// What parts store in memory from outside, so that it outlives the part: `stores` goes by the types, `seen` is what the
/// check for shared data met (src/check/shared.rs). The first must cover the second. Should it ever not, the memory is
/// kept all the same, and with FLEDGE_SELF_CHECK set, as in our tests, the compiler stops.
fn both(stores: u8, seen: Option<u8>, sp: Span) -> u8 {
    let seen = seen.unwrap_or(0);
    if seen & !stores == 0 {
        return stores;
    }
    if std::env::var_os("FLEDGE_SELF_CHECK").is_some() {
        panic!("line {}: parts store memory ({seen}) that the memory rule does not see ({stores})", sp.line);
    }
    3
}
/// Stops when a struct or row stands twice in items from to to-1 of `es`, which the parts change in place (FDG1034).
fn distinct(es: Expr, from: Expr, to: Expr, name: &str, sp: Span) -> Stmt {
    let op = if matches!(&es.ty, Ty::Arr(t) if matches!(**t, Ty::Arr(_))) { op::DISTINCT_ROWS } else { op::DISTINCT };
    stmt(SK::Expr(conc(op, vec![es, from, to, text(format!("{} {name}", sp.line), sp)], sp, Ty::Void)), sp)
}
/// Calls `f` for every statement in `b`, also those in blocks and in arms of matches.
fn each_stmt(b: &[Stmt], f: &mut dyn FnMut(&Stmt)) {
    for s in b {
        f(s);
        match &s.k {
            SK::If(_, x, y) => {
                each_stmt(x, f);
                each_stmt(y, f);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => each_stmt(x, f),
            SK::Match(m) => m.arms.iter().for_each(|a| each_stmt(&a.body, f)),
            SK::Let(.., e, _) | SK::Assign(_, _, e) | SK::Expr(e) | SK::Return(Some(e)) => {
                if let EK::Match(m) = &e.k {
                    m.arms.iter().for_each(|a| each_stmt(&a.body, f));
                }
            }
            _ => {}
        }
    }
}

/// `send(c, x)` of an array x that was made in this block, only had items read or written, was measured or pushed
/// to, and is not used after the send: nothing else can see x any more, so the runtime may give its data to the
/// receiver instead of copying it (SEND_MOVE). Sends in other places copy.
fn moves(f: &mut Func) {
    let mut sends: Vec<(usize, *const Stmt)> = vec![];
    find_moves(&f.body, f, &mut sends);
    if sends.is_empty() {
        return;
    }
    let mut body = std::mem::take(&mut f.body);
    fn mark(b: &mut [Stmt], sends: &[(usize, *const Stmt)]) {
        for s in b.iter_mut() {
            if sends.iter().any(|x| std::ptr::eq(x.1, s)) {
                if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), .. }) = &mut s.k {
                    a[0].k = EK::Int(op::SEND_MOVE);
                }
            }
            match &mut s.k {
                SK::If(_, x, y) => {
                    mark(x, sends);
                    mark(y, sends);
                }
                SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => mark(x, sends),
                SK::Match(m) => m.arms.iter_mut().for_each(|a| mark(&mut a.body, sends)),
                _ => {}
            }
        }
    }
    mark(&mut body, &sends);
    f.body = body;
}
fn find_moves(b: &[Stmt], f: &Func, out: &mut Vec<(usize, *const Stmt)>) {
    for (j, s) in b.iter().enumerate() {
        match &s.k {
            SK::If(_, x, y) => {
                find_moves(x, f, out);
                find_moves(y, f, out);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => find_moves(x, f, out),
            SK::Match(m) => m.arms.iter().for_each(|a| find_moves(&a.body, f, out)),
            SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), .. }) if matches!(a[0].k, EK::Int(op::SEND)) => {
                let EK::Array(v) = &a[2].k else { continue };
                let [Expr { k: EK::Var(_, x), .. }] = &v[..] else { continue };
                let x = *x;
                if x < f.nparams || !matches!(f.locals.get(x), Some(Ty::Arr(_))) {
                    continue;
                }
                let Some(i) = b[..j].iter().position(|s| matches!(&s.k, SK::Let(.., e, id) if *id == x && crate::fast::fresh(e) && !matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::Conc))))) else { continue };
                // every use of x in the function, and the safe ones between the let and the send
                let (mut all, mut safe) = (0, 0);
                each_expr(&f.body, &mut |e| all += matches!(e.k, EK::Var(_, v) if v == x) as usize);
                let mut assigned = false;
                each_stmt(&f.body, &mut |s| assigned |= matches!(&s.k, SK::Assign(Expr { k: EK::Var(_, v), .. }, ..) if *v == x));
                each_expr(&b[i + 1..j], &mut |e| match &e.k {
                    EK::Index(a, _) if matches!(a.k, EK::Var(_, v) if v == x) => safe += 1,
                    EK::Call(_, _, a, Callee::Builtin(B::Len | B::Push)) if matches!(a[0].k, EK::Var(_, v) if v == x) => safe += 1,
                    _ => {}
                });
                if !assigned && all == safe + 1 {
                    out.push((x, s as *const Stmt));
                }
            }
            _ => {}
        }
    }
}
