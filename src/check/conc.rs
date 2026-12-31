//! Types of `parallel`, `spawn`, `lock`, channels, atomics and mutexes (spec/concurrency.md). What parallel code
//! may change is checked after all functions, in src/conc.rs, which also turns all of it into plain code.
use super::*;

impl Checker<'_> {
    /// `wait`, `channel`, `send`, ... when the program has no function of that name; `spawn f(x)`.
    pub(super) fn conc_call(&mut self, n: &str, args: &mut Vec<Expr>, callee: &mut Callee, sp: Span, hint: Option<&Ty>) -> Option<Ty> {
        if n == "spawn " {
            *callee = Callee::Builtin(B::Conc);
            args.insert(0, made(EK::Int(op::SPAWN), sp, Ty::Int));
            return Some(self.conc_builtin(args, hint));
        }
        let &(_, mut o, cnt) = op::NAMES.iter().find(|x| x.0 == n)?;
        // atomic_add(a, i, x) and the others with an index work on atomics; job(g, f, after) waits for jobs
        let more = matches!(o, op::ATOMIC_ADD | op::ATOMIC_GET | op::ATOMIC_SET | op::ATOMIC_CAS | op::JOB);
        if more && args.len() == cnt + 1 {
            o = match o {
                op::ATOMIC_ADD => op::ATOMICS_ADD,
                op::ATOMIC_GET => op::ATOMICS_GET,
                op::ATOMIC_SET => op::ATOMICS_SET,
                op::ATOMIC_CAS => op::ATOMICS_CAS,
                _ => o,
            };
        } else if args.len() != cnt {
            for a in args.iter_mut() {
                self.expr(a, None);
            }
            self.err("FDG0006", sp, format!("`{n}` takes {cnt} argument(s), got {}", args.len()));
            return Some(Ty::Err);
        }
        *callee = Callee::Builtin(B::Conc);
        args.insert(0, made(EK::Int(o), sp, Ty::Int));
        Some(self.conc_builtin(args, hint))
    }

    /// The type of a B::Conc call; `a[0]` is the operation.
    pub(super) fn conc_builtin(&mut self, a: &mut [Expr], hint: Option<&Ty>) -> Ty {
        self.has |= has::CONC;
        let EK::Int(o) = a[0].k else { unreachable!() };
        let sp = a[0].sp;
        let o1 = match o {
            op::ATOMICS_ADD => op::ATOMIC_ADD,
            op::ATOMICS_GET => op::ATOMIC_GET,
            op::ATOMICS_SET => op::ATOMIC_SET,
            op::ATOMICS_CAS => op::ATOMIC_CAS,
            _ => o,
        };
        let n = op::NAMES.iter().find(|x| x.1 == o1).map_or("spawn", |x| x.0);
        // the handle in a[1], of kind k
        let handle = |c: &mut Self, a: &mut [Expr], k: u8| -> Option<Ty> {
            c.expr(&mut a[1], None);
            match &a[1].ty {
                Ty::Handle(h, t) if *h == k => Some((**t).clone()),
                Ty::Err => None,
                t => {
                    let what = ["a task", "a channel", "a mutex", "an atomic", "atomics", "a ring", "a graph"][k as usize];
                    let m = format!("`{n}` needs {what}, found {}", c.name(t));
                    c.err("FDG0006", a[1].sp, m);
                    None
                }
            }
        };
        match o {
            op::SPAWN => {
                let ok = matches!(a[1].k, EK::Call(ref f, ..) if f != "spawn ") || matches!(a[1].k, EK::CallFn(..));
                self.expr(&mut a[1], None);
                if !ok {
                    self.err("FDG0012", a[1].sp, "`spawn` needs a call of a function: spawn f(x)");
                    return Ty::Err;
                }
                let args: &[Expr] = match &a[1].k {
                    EK::Call(_, _, v, _) => v,
                    EK::CallFn(_, v) => v,
                    _ => {
                        // `f()?` became a match
                        self.err("FDG0012", a[1].sp, "`spawn` needs a call of a function: spawn f(x); handle errors of the task after `wait`");
                        return Ty::Err;
                    }
                };
                let bad = args.iter().map(|x| (x.sp, x.ty.clone())).chain([(a[1].sp, a[1].ty.clone())]).find_map(|(sp, t)| self.stays(&t).map(|w| (sp, w)));
                if let Some((sp, what)) = bad {
                    self.err("FDG0012", sp, format!("{what} cannot go to another thread: a task gets copies of its values{}", way(what)));
                    return Ty::Err;
                }
                if args.iter().any(|x| matches!(x.k, EK::Fun(..))) {
                    self.err("FDG0012", a[1].sp, "`spawn` of a built-in that takes an inline function; put the call into a function of yours");
                    return Ty::Err;
                }
                // these become calls of the runtime, which no task can start (src/conc.rs)
                if let EK::Call(f, _, v, Callee::Builtin(b)) = &a[1].k {
                    if *b == B::Conc || *b == B::Len && v.first().is_some_and(|x| matches!(x.ty, Ty::Handle(..))) {
                        let m = format!("`spawn` of the built-in `{f}`; put the call into a function of yours and spawn that");
                        self.err("FDG0012", a[1].sp, m);
                        return Ty::Err;
                    }
                }
                if has_err(&a[1].ty) {
                    return Ty::Err;
                }
                Ty::Handle(TASK, Box::new(a[1].ty.clone()))
            }
            op::WAIT => handle(self, a, TASK).unwrap_or(Ty::Err),
            op::CANCEL => handle(self, a, TASK).map_or(Ty::Err, |_| Ty::Bool),
            op::CANCELLED => Ty::Bool,
            op::CHAN_NEW => {
                self.want(&mut a[1], &Ty::Int, "the number of values a channel holds");
                match hint {
                    Some(t @ Ty::Handle(CHAN, _)) => t.clone(),
                    Some(t) if has_err(t) => return Ty::Err, // its type is an error already
                    _ => {
                        self.err("FDG0006", sp, "`channel(n)` needs a known type: let c: chan[int] = channel(10)");
                        Ty::Err
                    }
                }
            }
            op::SEND => {
                let Some(t) = handle(self, a, CHAN) else {
                    self.expr(&mut a[2], None);
                    return Ty::Void;
                };
                self.want(&mut a[2], &t, "the value sent");
                if let Some(what) = self.stays(&t) {
                    self.err("FDG0012", a[2].sp, format!("{what} cannot go to another thread: a channel sends copies{}", way(what)));
                }
                Ty::Void
            }
            op::RECV => {
                let Some(t) = handle(self, a, CHAN) else { return Ty::Err };
                self.wrap_ty(Wrap { val: t, err: None }, sp)
            }
            op::CLOSE => {
                handle(self, a, CHAN);
                Ty::Void
            }
            op::ATOMIC_NEW => {
                self.expr(&mut a[1], Some(&Ty::Long));
                if !matches!(a[1].ty, Ty::Int | Ty::Long | Ty::Err) {
                    let m = format!("an atomic holds a long, found {}", self.name(&a[1].ty));
                    self.err("FDG0006", a[1].sp, m);
                } else {
                    self.same(&mut a[1], &Ty::Long, "the value of an atomic");
                }
                Ty::Handle(ATOMIC, Box::new(Ty::Void))
            }
            op::ATOMIC_ADD | op::ATOMIC_GET | op::ATOMIC_SET | op::ATOMIC_CAS => {
                handle(self, a, ATOMIC);
                for x in a[2..].iter_mut() {
                    self.want(x, &Ty::Long, "a value of an atomic (a long)");
                }
                match o {
                    op::ATOMIC_SET => Ty::Void,
                    op::ATOMIC_CAS => Ty::Bool,
                    _ => Ty::Long,
                }
            }
            op::MUTEX_NEW => {
                match hint {
                    Some(Ty::Handle(MUTEX, t)) => {
                        let t = (**t).clone();
                        self.want(&mut a[1], &t, "the value of the mutex")
                    }
                    _ => self.expr(&mut a[1], None),
                }
                match &a[1].ty {
                    Ty::Err => Ty::Err,
                    Ty::Void => {
                        self.err("FDG0006", a[1].sp, "a mutex holds a value");
                        Ty::Err
                    }
                    t if self.stays(t).is_some() => {
                        let what = self.stays(t).unwrap();
                        self.err("FDG0012", a[1].sp, format!("{what} cannot go to another thread: a mutex holds a value that tasks share{}", way(what)));
                        Ty::Err
                    }
                    t => Ty::Handle(MUTEX, Box::new(t.clone())),
                }
            }
            op::FREEZE => {
                self.expr(&mut a[1], hint);
                let t = a[1].ty.clone();
                if t == Ty::Void {
                    self.err("FDG0006", a[1].sp, "`freeze` needs a value");
                    return Ty::Err;
                }
                if let Some(what) = self.stays(&t) {
                    self.err("FDG0012", a[1].sp, format!("{what} cannot be frozen: threads share a frozen value{}", way(what)));
                    return Ty::Err;
                }
                t
            }
            op::ATOMICS_NEW => {
                self.want(&mut a[1], &Ty::Int, "the number of atomics");
                Ty::Handle(ATOMICS, Box::new(Ty::Void))
            }
            op::ATOMICS_ADD | op::ATOMICS_GET | op::ATOMICS_SET | op::ATOMICS_CAS => {
                handle(self, a, ATOMICS);
                self.want(&mut a[2], &Ty::Int, "an index of atomics");
                for x in a[3..].iter_mut() {
                    self.want(x, &Ty::Long, "a value of an atomic (a long)");
                }
                match o {
                    op::ATOMICS_SET => Ty::Void,
                    op::ATOMICS_CAS => Ty::Bool,
                    _ => Ty::Long,
                }
            }
            op::RING_NEW => {
                self.want(&mut a[1], &Ty::Int, "the number of values a ring holds");
                match hint {
                    Some(t @ Ty::Handle(RING, x)) => {
                        if !self.plain_data(x, &mut vec![]) {
                            let m = format!("a ring holds plain values (numbers, bool, enums without values and structs of these), found {}; use a channel", self.name(x));
                            self.err("FDG0012", sp, m);
                            return Ty::Err;
                        }
                        t.clone()
                    }
                    Some(t) if has_err(t) => return Ty::Err,
                    _ => {
                        self.err("FDG0006", sp, "`ring(n)` needs a known type: let r: ring[f32] = ring(4096)");
                        Ty::Err
                    }
                }
            }
            op::RING_PUSH => {
                let Some(t) = handle(self, a, RING) else {
                    self.expr(&mut a[2], None);
                    return Ty::Bool;
                };
                self.want(&mut a[2], &t, "the value pushed");
                Ty::Bool
            }
            op::RING_POP => {
                let Some(t) = handle(self, a, RING) else { return Ty::Err };
                self.wrap_ty(Wrap { val: t, err: None }, sp)
            }
            op::RING_READ | op::RING_WRITE => {
                let Some(t) = handle(self, a, RING) else {
                    self.expr(&mut a[2], None);
                    return Ty::Int;
                };
                self.want(&mut a[2], &Ty::Arr(Box::new(t)), if o == op::RING_READ { "the array that gets the values" } else { "the values written" });
                Ty::Int
            }
            op::GRAPH_NEW => Ty::Handle(GRAPH, Box::new(Ty::Void)),
            op::JOB => {
                handle(self, a, GRAPH);
                let f = Ty::Fn(vec![], Box::new(Ty::Void));
                self.want(&mut a[2], &f, "the job, a function: () => f(x)");
                if a.len() > 3 {
                    self.want(&mut a[3], &Ty::Arr(Box::new(Ty::Int)), "the jobs it waits for");
                }
                Ty::Int
            }
            op::RUN => {
                handle(self, a, GRAPH);
                Ty::Void
            }
            _ => unreachable!("made by src/conc.rs"),
        }
    }

    /// Data without pointers: numbers, bool, enums without values, and structs of these.
    fn plain_data(&self, t: &Ty, seen: &mut Vec<usize>) -> bool {
        match t {
            Ty::Struct(i) => {
                if seen.contains(i) {
                    return false;
                }
                seen.push(*i);
                self.structs.get(*i).is_some_and(|s| s.1.iter().all(|f| self.plain_data(&f.1, seen)))
            }
            Ty::Enum(_, k) => *k > 0,
            t => t.is_integer() || matches!(t, Ty::Float | Ty::F32 | Ty::Bool | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64 | Ty::I128 | Ty::U128),
        }
    }

    /// What in a value of type t cannot go to another thread: a ptr (C memory), or a function value, whose
    /// captured values the threads would share.
    fn stays(&self, t: &Ty) -> Option<&'static str> {
        fn go(c: &Checker, t: &Ty, seen: &mut Vec<Ty>) -> Option<&'static str> {
            if seen.contains(t) {
                return None;
            }
            seen.push(t.clone());
            match t {
                Ty::Ptr => Some("a ptr"),
                Ty::Fn(..) => Some("a function value"),
                Ty::Handle(GRAPH, _) => Some("a job graph"),
                Ty::Arr(x) => go(c, x, seen),
                Ty::Map(k, v) => go(c, k, seen).or_else(|| go(c, v, seen)),
                Ty::Struct(i) if c.shared_types.contains(i) => None,
                Ty::Struct(i) => c.structs.get(*i)?.1.iter().find_map(|f| go(c, &f.1, seen)),
                Ty::Enum(i, 0) => c.enums.get(*i)?.1.iter().flat_map(|v| v.1.iter()).find_map(|t| go(c, t, seen)),
                _ => None,
            }
        }
        go(self, t, &mut vec![])
    }

    /// `parallel for`, `parallel { }` and `lock`.
    pub(super) fn conc_stmt(&mut self, c: &mut Conc, sp: Span) {
        match c {
            Conc::For { name, nsp, a, b, each, body, id, end, .. } => {
                let t = if *each {
                    self.expr(b, None);
                    match &b.ty {
                        Ty::Arr(t) => t.val(),
                        Ty::Err => Ty::Err,
                        t => {
                            let mut m = format!("`parallel for` loops over a range or an array, found {}", self.name(t));
                            if matches!(t, Ty::Struct(_)) {
                                m += "; a value with a `next` is read in order: use `for`, or push what it gives to an array first";
                            }
                            self.err(if *t == Ty::Str { "FDG0012" } else { "FDG0006" }, b.sp, m);
                            Ty::Err
                        }
                    }
                } else {
                    self.expr(a, None);
                    let of = a.ty.clone();
                    self.expr(b, Some(&of).filter(|t| t.is_integer()));
                    self.join(a, b);
                    let t = if matches!(a.ty, Ty::Int | Ty::Long) { a.ty.clone() } else { Ty::Int };
                    self.same(a, &t, "a range start");
                    self.same(b, &t, "a range end");
                    t
                };
                self.scopes.push(vec![]);
                *id = self.declare(name, *nsp, t, false, None);
                self.loops += 1;
                self.block(body);
                self.loops -= 1;
                self.scopes.pop();
                *end = self.locals.len();
            }
            Conc::Block { lines, .. } => {
                let names: Vec<String> = lines.iter().filter_map(|l| l.name.as_ref().map(|n| n.0.clone())).collect();
                for l in lines.iter_mut() {
                    let mine = l.name.as_ref().map(|n| n.0.clone());
                    let mut other = None;
                    crate::shader::lower::walk_expr(&l.e, &mut |x| {
                        if let EK::Var(n, _) = &x.k {
                            if names.contains(n) && Some(n) != mine.as_ref() && other.is_none() {
                                other = Some((n.clone(), x.sp));
                            }
                        }
                    });
                    if let Some((n, at)) = other {
                        self.err("FDG0012", at, format!("`{n}` is made by another line of `parallel {{ }}`; the lines run at the same time, so use it after the block"));
                    }
                    l.start = self.locals.len();
                    self.top = true;
                    match &l.ty {
                        Some(t) => {
                            let t = self.ty(t);
                            self.want(&mut l.e, &t, "the value of the line")
                        }
                        None => self.expr(&mut l.e, None),
                    }
                    l.end = self.locals.len();
                    if l.name.is_some() && l.e.ty == Ty::Void {
                        self.err("FDG0006", l.e.sp, "this call gives nothing to name");
                    }
                }
                for l in lines.iter_mut() {
                    if let Some((n, nsp)) = &l.name {
                        l.id = self.declare(n, *nsp, l.e.ty.clone(), false, None);
                    }
                }
                let _ = sp;
            }
            Conc::Lock { m, name, nsp, body, id } => {
                self.expr(m, None);
                let t = match &m.ty {
                    Ty::Handle(MUTEX, t) => (**t).clone(),
                    Ty::Err => Ty::Err,
                    t => {
                        let msg = format!("`lock` needs a mutex, found {}: let m = mutex(value)", self.name(t));
                        self.err("FDG0006", m.sp, msg);
                        Ty::Err
                    }
                };
                self.scopes.push(vec![]);
                *id = self.declare(name, *nsp, t, true, None);
                self.block(body);
                self.scopes.pop();
            }
        }
    }
}

/// A statement or an expression, for `visit`.
#[derive(Clone, Copy)]
pub(super) enum Node<'a> {
    S(&'a Stmt),
    E(&'a Expr),
}
/// Every statement and expression of `b`, the outer ones first, also in arms of matches and in parallel code.
pub(super) fn visit<'a>(b: &'a [Stmt], f: &mut dyn FnMut(Node<'a>)) {
    b.iter().for_each(|s| visit_stmt(s, f));
}
fn visit_stmt<'a>(s: &'a Stmt, f: &mut dyn FnMut(Node<'a>)) {
    f(Node::S(s));
    match &s.k {
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => visit_expr(e, f),
        SK::Assign(l, _, r) => {
            visit_expr(l, f);
            visit_expr(r, f);
        }
        SK::If(c, a, b) => {
            visit_expr(c, f);
            visit(a, f);
            visit(b, f);
        }
        SK::While(c, b) | SK::Each(_, _, c, b, _) => {
            visit_expr(c, f);
            visit(b, f);
        }
        SK::For(_, _, a, b, body, _) => {
            visit_expr(a, f);
            visit_expr(b, f);
            visit(body, f);
        }
        SK::Match(m) => visit_match(m, f),
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                visit_expr(a, f);
                visit_expr(b, f);
                visit(body, f);
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| visit_expr(&l.e, f)),
            Conc::Lock { m, body, .. } => {
                visit_expr(m, f);
                visit(body, f);
            }
        },
        SK::Return(None) | SK::Break | SK::Continue => {}
    }
}
fn visit_match<'a>(m: &'a Match, f: &mut dyn FnMut(Node<'a>)) {
    visit_expr(&m.on, f);
    for a in &m.arms {
        visit(&a.body, f);
        if let Some(v) = &a.value {
            visit_expr(v, f);
        }
    }
}
pub(super) fn visit_expr<'a>(e: &'a Expr, f: &mut dyn FnMut(Node<'a>)) {
    f(Node::E(e));
    match &e.k {
        EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Field(x, ..) | EK::Fun(_, x) | EK::Cap(x, _) | EK::Generic(_, x) => visit_expr(x, f),
        EK::Bin(_, a, b) | EK::Index(a, b) => {
            visit_expr(a, f);
            visit_expr(b, f);
        }
        EK::Call(_, _, v, _) | EK::Array(v) | EK::Variant(_, _, v) | EK::Fmt(v) | EK::Closure(_, v) => v.iter().for_each(|x| visit_expr(x, f)),
        EK::CallFn(x, v) => {
            visit_expr(x, f);
            v.iter().for_each(|x| visit_expr(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|x| visit_expr(&x.val, f)),
        EK::Map(v) => v.iter().for_each(|(a, b)| {
            visit_expr(a, f);
            visit_expr(b, f)
        }),
        EK::Match(m) => visit_match(m, f),
        _ => {}
    }
}

/// What the parts of the parallel code in f store in items (part_stores): of each `parallel for` by the local id of its
/// variable, of each `parallel { }` by the place of its first line.
pub(crate) fn all_part_stores(p: &Prog, f: &Func) -> (HashMap<usize, u8>, HashMap<usize, u8>) {
    let (mut loops, mut blocks) = (HashMap::new(), HashMap::new());
    visit(&f.body, &mut |n| {
        let Node::S(s) = n else { return };
        let SK::Conc(c) = &s.k else { return };
        let k = || part_stores(p, f, &|f| visit_stmt(s, f));
        match &**c {
            Conc::For { id, .. } => _ = loops.insert(*id, k()),
            Conc::Block { lines, .. } if !lines.is_empty() => _ = blocks.insert(lines[0].sp.s, k()),
            _ => {}
        }
    });
    (loops, blocks)
}
/// Does a part of parallel code in `host` store memory that it makes in an item of a `parallel for`, its own or that of a
/// loop inside it: bit 0 in compiled code, bit 1 in the interpreter, which has value structs on the heap too? Such
/// memory must outlive the part. No other way leads to data from outside, except slots, which src/conc.rs sees. It goes
/// by the types that the items lead to, in the code (`walk` visits it) and all functions that it names; arrays, maps and
/// structs made there count only when they are stored.
fn part_stores<'a>(p: &'a Prog, host: &Func, walk: &dyn Fn(&mut dyn FnMut(Node<'a>))) -> u8 {
    let mut todo: Vec<Ty> = vec![];
    let mut stores: Vec<(&Expr, bool)> = vec![]; // the place or the array, and whether that grows
    let (mut seen, mut calls) = (HashSet::new(), vec![None]);
    while let Some(f) = calls.pop() {
        let (mut made, mut other) = (HashSet::new(), HashSet::new());
        let mut here: Vec<(&Expr, bool)> = vec![];
        let mut look = |n: Node<'a>| match n {
            Node::S(Stmt { k: SK::Let(.., e, id), .. }) if crate::fast::fresh(e) => _ = made.insert(*id),
            Node::S(Stmt { k: SK::Assign(Expr { k: EK::Var(_, v), .. }, _, r), .. }) => {
                if !crate::fast::fresh(r) {
                    other.insert(*v);
                }
            }
            Node::S(Stmt { k: SK::Assign(l, ..), .. }) => here.push((l, false)),
            Node::S(Stmt { k: SK::Conc(c), .. }) => {
                // the items of `parallel for i in a..b` are those of an array that it changes in place (items.rs)
                if let Conc::For { b, each, own, .. } = &**c {
                    let at = own.get().and_then(|o| o.0).map(|o| &f.map_or(host, |f| &p.funcs[f]).locals[o.0]);
                    if let Some(Ty::Arr(t)) = at.or(each.then_some(&b.ty)) {
                        todo.push((**t).clone());
                    }
                }
            }
            Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push | B::Insert)), .. }) => here.extend(a.first().map(|x| (x, true))),
            Node::E(Expr { k: EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) | EK::Closure(f, _), .. }) if *f < p.funcs.len() && seen.insert(*f) => calls.push(Some(*f)),
            _ => {}
        };
        match f {
            None => walk(&mut look),
            Some(f) => visit(&p.funcs[f].body, &mut look),
        }
        // `xs[i] = v` and `push(xs, v)` of an array made in this function change only that
        let own = |e: &Expr| matches!(e.k, EK::Var(_, v) if made.contains(&v) && !other.contains(&v));
        stores.extend(here.into_iter().filter(|(e, grows)| !if *grows { own(e) } else { matches!(&e.k, EK::Index(x, _) | EK::Field(x, ..) if own(x)) }));
    }
    let mut of: Vec<Ty> = vec![];
    while let Some(t) = todo.pop() {
        if !matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) || of.contains(&t) {
            continue;
        }
        of.push(t.clone());
        match &t {
            Ty::Arr(x) | Ty::Map(_, x) => todo.push((**x).clone()),
            Ty::Struct(s) => todo.extend(p.structs[*s].tys.iter().cloned()),
            Ty::Enum(e, _) => todo.extend(p.enums[*e].variants.iter().flat_map(|v| v.tys.iter().cloned())),
            _ => {}
        }
    }
    let mut keeps = 0;
    for (l, grows) in stores {
        if grows {
            keeps |= if of.contains(&l.ty) { 3 } else { 0 };
            continue;
        }
        let (mut at, mut hit, mut inner) = (l, false, false);
        while let EK::Field(x, ..) | EK::Index(x, _) = &at.k {
            hit |= of.contains(&x.ty);
            inner |= p.is_value(&x.ty); // a field of a value struct in the item
            if of.contains(&x.ty) && matches!(x.ty, Ty::Map(..)) {
                keeps = 3; // a new key makes the map grow
            }
            at = x;
        }
        if hit && (inner || !crate::conc::bits(&l.ty)) {
            keeps |= 2 | !(crate::conc::bits(&l.ty) || p.is_value(&l.ty)) as u8;
        }
    }
    keeps
}

/// The local a place is in: `x`, `x[i]`, `x.f`.
fn root(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Var(_, v) => Some(*v),
        EK::Index(x, _) | EK::Field(x, ..) => root(x),
        _ => None,
    }
}
/// Holds memory that another name can share: an array, a map, a struct or an enum with values.
fn shared(t: &Ty) -> bool {
    matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0))
}
/// The argument that a built-in changes.
fn changes_first(b: B) -> bool {
    matches!(b, B::Push | B::Pop | B::Sort | B::SortBy | B::Reverse | B::Remove | B::Insert | B::Delete)
}

/// What one function knows of its locals.
struct Locals<'a> {
    f: &'a Func,
    /// name, where it was made, and the `let` without a type that made it
    names: HashMap<usize, (&'a str, Span, Option<Span>)>,
    /// the locals whose data a local may be: `let y = x.items` makes y one of x
    of: Vec<Vec<usize>>,
    /// the value of a `let`
    init: HashMap<usize, &'a Expr>,
}
impl<'a> Locals<'a> {
    fn new(f: &'a Func) -> Self {
        let mut l = Locals { f, names: HashMap::new(), of: (0..f.locals.len()).map(|i| vec![i]).collect(), init: HashMap::new() };
        for (k, (n, sp, _)) in f.params.iter().enumerate() {
            l.names.insert(k, (n.as_str(), *sp, None));
        }
        let join = |l: &mut Self, id: usize, e: &Expr| {
            if let Some(r) = root(e).filter(|_| id < l.of.len() && shared(&l.f.locals[id])) {
                let add = l.of[r].clone();
                for a in add {
                    if !l.of[id].contains(&a) {
                        l.of[id].push(a);
                    }
                }
            }
        };
        let mut lets = vec![];
        visit(&f.body, &mut |n| match n {
            Node::S(Stmt { k: SK::Let(name, nsp, _, _, t, e, id), .. }) => lets.push((*id, name.as_str(), *nsp, t.is_none(), Some(e))),
            Node::S(Stmt { k: SK::Each(name, nsp, e, _, id), .. }) => lets.push((*id, name.as_str(), *nsp, false, Some(e))),
            Node::S(Stmt { k: SK::For(name, nsp, _, _, _, id), .. }) => lets.push((*id, name.as_str(), *nsp, false, None)),
            Node::S(Stmt { k: SK::Conc(c), .. }) => match &**c {
                Conc::For { name, nsp, id, .. } | Conc::Lock { name, nsp, id, .. } => lets.push((*id, name.as_str(), *nsp, false, None)),
                Conc::Block { lines, .. } => {
                    for ln in lines {
                        if let Some((n, sp)) = &ln.name {
                            lets.push((ln.id, n.as_str(), *sp, false, Some(&ln.e)));
                        }
                    }
                }
            },
            Node::S(Stmt { k: SK::Assign(Expr { k: EK::Var(_, v), .. }, None, e), .. }) => lets.push((*v, "", Span::default(), false, Some(e))),
            _ => {}
        });
        for (id, n, sp, untyped, e) in lets {
            if !n.is_empty() {
                l.names.insert(id, (n, sp, untyped.then_some(sp)));
                if let Some(e) = e {
                    l.init.insert(id, e);
                }
            }
            if let Some(e) = e {
                // `for x in items` makes x one of items too
                join(&mut l, id, e);
            }
        }
        l
    }
    fn name(&self, id: usize) -> String {
        self.names.get(&id).map_or("a value".into(), |n| format!("`{}`", n.0))
    }
    fn made(&self, id: usize) -> String {
        match self.names.get(&id) {
            Some((_, sp, _)) if sp.line > 0 => format!(" (made at line {})", sp.line),
            _ => String::new(),
        }
    }
}

/// What each function changes of its parameters, found for all functions together.
fn effects(p: &Prog, ls: &[Locals]) -> Vec<Vec<bool>> {
    let n = p.funcs.len();
    let many = n >= super::MIN_PARALLEL;
    // Each function by itself first (on all cores for a large program), as if its calls changed nothing; and the
    // functions it calls.
    let none: Vec<Vec<bool>> = p.funcs.iter().map(|f| vec![false; f.nparams]).collect();
    let first = crate::modules::parallel((0..n).collect(), many, |fi| {
        let f = &p.funcs[fi];
        let (mut mine, mut calls) = (vec![false; f.nparams], vec![]);
        if f.ext.is_some() || f.nparams == 0 {
            return (mine, calls);
        }
        let l = &ls[fi];
        visit(&f.body, &mut |x| {
            if let Node::E(Expr { k: EK::Call(_, _, _, Callee::User(g)), .. }) = x {
                calls.push(*g);
            }
            changed(x, &none, None, &mut |r, _, _| {
                for &b in &l.of[r] {
                    if b < f.nparams {
                        mine[b] = true;
                    }
                }
            })
        });
        (mine, calls)
    });
    let mut callers: Vec<Vec<usize>> = vec![vec![]; n];
    let mut ch = vec![];
    for (fi, (mine, calls)) in first.into_iter().enumerate() {
        for g in calls {
            if g < n && callers[g].last() != Some(&fi) {
                callers[g].push(fi);
            }
        }
        ch.push(mine);
    }
    // Then a function is looked at again only when one that it calls changes more: a long chain of calls takes
    // one pass, not one pass of the whole program per link.
    let mut waiting = vec![false; n];
    let mut todo = vec![];
    for g in (0..n).rev().filter(|g| ch[*g].contains(&true)) {
        for &c in &callers[g] {
            if !waiting[c] {
                waiting[c] = true;
                todo.push(c);
            }
        }
    }
    while let Some(fi) = todo.pop() {
        waiting[fi] = false;
        let f = &p.funcs[fi];
        let l = &ls[fi];
        let mut hit = vec![];
        visit(&f.body, &mut |n| changed(n, &ch, None, &mut |r, _, _| hit.push(r)));
        let mut more = false;
        for r in hit {
            for &b in &l.of[r] {
                if b < f.nparams && !ch[fi][b] {
                    ch[fi][b] = true;
                    more = true;
                }
            }
        }
        if more {
            for &c in &callers[fi] {
                if !waiting[c] {
                    waiting[c] = true;
                    todo.push(c);
                }
            }
        }
    }
    ch
}
/// Function values that may change data: the types of inline functions that change what they capture or get
/// (or call such values), and of named functions used as values that change a parameter; and the functions that
/// call such values (`calls`). Calls of these cannot be checked like calls of known functions, so parallel code
/// may not make them and a job that makes them may change all it holds.
struct FnFx {
    types: Vec<Ty>,
    calls: Vec<bool>,
}
impl FnFx {
    fn new(p: &Prog, ls: &[Locals], ch: &[Vec<bool>]) -> FnFx {
        let mut fx = FnFx { types: vec![], calls: vec![false; p.funcs.len()] };
        loop {
            let mut more = false;
            for (fi, f) in p.funcs.iter().enumerate() {
                if f.ext.is_some() {
                    continue;
                }
                let l = &ls[fi];
                let mut new_types: Vec<Ty> = vec![];
                let mut calls = false;
                visit(&f.body, &mut |n| {
                    calls |= fx.risky(n);
                    let Node::E(e) = n else { return };
                    match &e.k {
                        EK::Func(g) if ch[*g].iter().any(|x| *x) || fx.calls[*g] => new_types.push(e.ty.clone()),
                        EK::Closure(LAMBDA, v) => {
                            let EK::Fun(params, body) = &v[0].k else { return };
                            let num = |x: &Expr| if let EK::Int(n) = x.k { n as usize } else { 0 };
                            let own = num(&v[1])..num(&v[2]);
                            let ps: Vec<usize> = params.iter().map(|x| x.2).collect();
                            let mut m = false;
                            visit_expr(body, &mut |n| {
                                m |= fx.risky(n);
                                let mut hit = |r: usize| m |= !own.contains(&r) || l.of[r].iter().any(|b| !own.contains(b) || ps.contains(b));
                                changed(n, ch, None, &mut |r, _, _| hit(r));
                            });
                            if m {
                                new_types.push(e.ty.clone());
                            }
                        }
                        _ => {}
                    }
                });
                if calls && !fx.calls[fi] {
                    fx.calls[fi] = true;
                    more = true;
                }
                for t in new_types {
                    if !fx.types.contains(&t) {
                        fx.types.push(t);
                        more = true;
                    }
                }
            }
            if !more {
                return fx;
            }
        }
    }
    /// Is node n a call of a function value that may change data, or of a function that makes one?
    fn risky(&self, n: Node) -> bool {
        match n {
            Node::E(Expr { k: EK::CallFn(x, _), .. }) => self.types.contains(&x.ty),
            Node::E(Expr { k: EK::Call(_, _, _, Callee::User(g)), .. }) => self.calls.get(*g) == Some(&true),
            _ => false,
        }
    }
}

/// The changes that node `n` makes to data: `f(root local, span, the function that changes it, if not an
/// assignment)`. Plain assignments of names are not included.
fn changed(n: Node, ch: &[Vec<bool>], own: Option<&Own>, f: &mut dyn FnMut(usize, Span, Option<&str>)) {
    match n {
        Node::S(Stmt { k: SK::Assign(l, _, _), sp }) if !matches!(l.k, EK::Var(..)) => {
            if let Some(r) = root(l) {
                f(r, *sp, None)
            }
        }
        Node::E(Expr { k: EK::Call(name, _, a, c), sp, .. }) => match c {
            // ring_read(r, out) fills out
            Callee::Builtin(B::Conc) if matches!(a[0].k, EK::Int(op::RING_READ)) => {
                if let Some(r) = root(&a[2]) {
                    f(r, *sp, Some("ring_read"))
                }
            }
            Callee::Builtin(b) if changes_first(*b) && !a.is_empty() => {
                if let Some(r) = root(&a[0]) {
                    f(r, *sp, Some(name))
                }
            }
            Callee::User(g) if *g < ch.len() => {
                for (k, x) in a.iter().enumerate() {
                    if ch[*g].get(k) == Some(&true) && !is_item(x, own) {
                        if let Some(r) = root(x) {
                            f(r, *sp, Some(name))
                        }
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// The items of its own that a part changes in place (src/check/items.rs): `es[i]`, and other names for it.
struct Own {
    es: usize,
    i: usize,
    names: Vec<usize>,
}
fn is_item(e: &Expr, own: Option<&Own>) -> bool {
    match (&e.k, own) {
        (EK::Index(a, k), Some(o)) => matches!(a.k, EK::Var(_, v) if v == o.es) && matches!(k.k, EK::Var(_, v) if v == o.i),
        (EK::Var(_, v), Some(o)) => o.names.contains(v),
        _ => false,
    }
}

/// In `fill(rows[i], i)` prove that the selected row is the only shared
/// object the part can access. The runtime checks row identity before any
/// part starts. Neither the matrix nor a second view of a row may reach the
/// helper, even just for reading. A resize also needs different memory rules.
fn row_owner(p: &Prog, body: &[Stmt], index: usize, changes: &[Vec<bool>]) -> Option<crate::ast::Own> {
    fn scalar(t: &Ty) -> bool {
        t.is_integer() || t.small() || t.is_float() || *t == Ty::Bool
    }
    let [Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, args, Callee::User(id)), .. }), .. }] = body else { return None };
    let f = p.funcs.get(*id)?;
    if f.ext.is_some() || f.ret_ty != Ty::Void { return None; }
    let mut row = None;
    for (j, arg) in args.iter().enumerate() {
        if scalar(&arg.ty) && matches!(arg.k, EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_)) { continue; }
        let EK::Index(a, k) = &arg.k else { return None };
        let EK::Var(name, v) = &a.k else { return None };
        if row.is_some() || *v >= index || !matches!(k.k, EK::Var(_, i) if i == index) ||
            !matches!(&arg.ty, Ty::Arr(t) if scalar(t)) || !matches!(a.ty, Ty::Arr(_)) ||
            changes.get(*id)?.get(j) != Some(&true) {
            return None;
        }
        row = Some((j, *v, a.sp, name));
    }
    let (param, v, sp, name) = row?;
    let mut safe = true;
    visit(&f.body, &mut |node| {
        safe &= match node {
            Node::S(s) => !matches!(s.k, SK::Conc(..)),
            Node::E(e) => match &e.k {
                EK::Var(_, id) if *id == param => true,
                EK::Call(_, _, _, Callee::Builtin(B::Len | B::Int | B::Long | B::U64 | B::Float | B::F32 |
                    B::Sqrt | B::Floor | B::Max | B::Min | B::Abs)) => true,
                EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Bin(..) | EK::Neg(_) |
                    EK::Not(_) | EK::Inv(_) | EK::Widen(_) | EK::Index(..) | EK::Match(_) => scalar(&e.ty),
                _ => false,
            }
        };
    });
    safe.then(|| (Some((v, sp)), name.clone()))
}

/// FDG0011 and FDG0012 of parallel code: what it may change (spec/concurrency.md, "The rule").
pub(super) fn races(p: &Prog) -> Vec<Diag> {
    let mut errs = vec![];
    for f in p.funcs.iter().filter(|f| f.ext.is_none()) {
        visit(&f.body, &mut |n| {
            if let Some((cl, sp)) = job_of(n) {
                job_values(p, f, cl, sp, &mut errs);
            }
        });
    }
    let par = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= super::MIN_PARALLEL, |f| f.ext.is_none() && has_parallel(&f.body));
    if !par.contains(&true) {
        return errs;
    }
    let ls: Vec<Locals> = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= super::MIN_PARALLEL, Locals::new);
    let ch = effects(p, &ls);
    let own = |i: usize, c: &Conc| {
        let Conc::For { body, id, end, .. } = c else { return false };
        let l = &ls[i];
        let item = |o: usize| o == *id || !(*id..*end).contains(&o) && matches!(&l.f.locals[o], Ty::Arr(t) if matches!(**t, Ty::Struct(_)));
        let mut y = false;
        visit(body, &mut |n| changed(n, &ch, None, &mut |r, _, _| y |= l.of[r].iter().any(|o| item(*o))));
        y
    };
    errs.extend(super::items::own(p, &par, &own));
    if !errs.is_empty() {
        return errs;
    }
    let bv: Vec<bool> = p.structs.iter().map(|s| s.by_value).collect();
    let fx = FnFx::new(p, &ls, &ch);
    for (fi, f) in p.funcs.iter().enumerate() {
        if !par[fi] {
            continue;
        }
        let l = &ls[fi];
        visit(&f.body, &mut |n| {
            let Node::S(Stmt { k: SK::Conc(c), sp }) = n else { return };
            match &**c {
                Conc::For { body, id, end, each, own, .. } => {
                    let inside = |v: usize| v >= *id && v < *end;
                    if !*each && own.get().is_none() {
                        if let Some(row) = row_owner(p, body, *id, &ch) { _ = own.set(row); }
                    }
                    let mut own = own.get().and_then(|o| o.0).map(|o| Own { es: o.0, i: *id, names: vec![] });
                    if own.is_some() {
                        visit(body, &mut |n| {
                            if let Node::S(Stmt { k: SK::Let(_, _, _, false, _, e, v), .. }) = n {
                                if is_item(e, own.as_ref()) {
                                    own.iter_mut().for_each(|o| o.names.push(*v));
                                }
                            }
                        });
                    }
                    par_body(p, &fx, body, &inside, Some((*id, *each, *sp)), own.as_ref(), l, &ch, &bv, &mut errs);
                    jumps(body, 0, &mut errs);
                }
                Conc::Block { lines, .. } => {
                    for ln in lines {
                        if let (Some((name, at)), Some(what)) = (&ln.name, ptr_in(p, &ln.e.ty, &mut vec![])) {
                            errs.push(Diag::new("FDG0012", *at, format!("`{name}` holds {what}, which cannot go to another thread: a line of `parallel {{ }}` may run on one, and its value is used here{WAY}")));
                        }
                        let inside = |v: usize| v >= ln.start && v < ln.end;
                        let one = [Stmt { k: SK::Expr(ln.e.clone()), sp: ln.sp }];
                        par_body(p, &fx, &one, &inside, None, None, l, &ch, &bv, &mut errs);
                        jumps(&one, 1, &mut errs);
                    }
                }
                Conc::Lock { .. } => {}
            }
        });
    }
    errs
}
fn has_parallel(b: &[Stmt]) -> bool {
    let mut y = false;
    visit(b, &mut |n| y |= matches!(n, Node::S(Stmt { k: SK::Conc(c), .. }) if !matches!(**c, Conc::Lock { .. })));
    y
}
/// `break` (at `depth` 0) and `return` (also from `?`) leave parallel code: FDG0012.
fn jumps<'a>(b: &'a [Stmt], depth: usize, errs: &mut Vec<Diag>) {
    for s in b {
        let mut inner: Vec<(&'a [Stmt], usize)> = vec![];
        match &s.k {
            SK::Break if depth == 0 => errs.push(Diag::new("FDG0012", s.sp, "no `break` in `parallel for`: the items run in any order; `continue` ends one item")),
            SK::Return(_) => errs.push(Diag::new("FDG0012", s.sp, "no `return` (or `?`) in parallel code: its parts run at the same time; write slots and look at them after the loop")),
            SK::If(_, a, b) => inner.extend([(&a[..], depth), (&b[..], depth)]),
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => inner.push((x, depth + 1)),
            SK::Match(m) => m.arms.iter().for_each(|a| inner.push((&a.body, depth))),
            SK::Conc(c) => {
                if let Conc::Lock { body, .. } = &**c {
                    inner.push((body, depth))
                }
            }
            _ => {}
        }
        // `?` in an expression is a match with a return
        let mut arms: Vec<&'a [Stmt]> = vec![];
        let mut look = |e: &'a Expr| {
            visit_expr(e, &mut |n| {
                if let Node::E(Expr { k: EK::Match(m), .. }) = n {
                    m.arms.iter().for_each(|a| arms.push(&a.body));
                }
            })
        };
        match &s.k {
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) => look(e),
            SK::Assign(a, _, b) => {
                look(a);
                look(b)
            }
            _ => {}
        }
        for a in arms {
            for s in a.iter().filter(|s| matches!(s.k, SK::Return(_))) {
                errs.push(Diag::new("FDG0012", s.sp, "no `return` (or `?`) in parallel code: its parts run at the same time; write slots and look at them after the loop"));
            }
        }
        for (x, d) in inner {
            jumps(x, d, errs);
        }
    }
}

/// The checks of one body of `parallel for` (`lp` is its loop variable, whether it loops over items, and the
/// statement) or one line of `parallel { }`.
fn par_body(p: &Prog, fx: &FnFx, body: &[Stmt], inside: &dyn Fn(usize) -> bool, lp: Option<(usize, bool, Span)>, own: Option<&Own>, l: &Locals, ch: &[Vec<bool>], bv: &[bool], errs: &mut Vec<Diag>) {
    let modes = crate::wrap::Modes::new(&p.modes);
    let f = l.f;
    let first = errs.len();
    // `ts[i].pos.x += 1.0` in `parallel for i in a..b`, for an array of value structs, which holds them inline: each
    // part changes only its own item (spec/values.md). Gives the array.
    let in_place = |place: &Expr| -> Option<usize> {
        let (i, each, _) = lp?;
        let mut e = place;
        while let EK::Field(x, ..) = &e.k {
            e = x;
        }
        let EK::Index(a, k) = &e.k else { return None };
        let EK::Var(_, out) = a.k else { return None };
        let by_value = matches!(&f.locals[out], Ty::Arr(t) if matches!(**t, Ty::Struct(s) if bv.get(s) == Some(&true)));
        (by_value && !each && !inside(out) && matches!(k.k, EK::Var(_, x) if x == i) && l.of[out].len() == 1).then_some(out)
    };
    let mut items: Vec<usize> = vec![];
    // the outside local that data of local r is part of
    let outside = |r: usize| -> Option<usize> {
        if !inside(r) {
            return Some(r);
        }
        l.of[r].iter().copied().find(|b| !inside(*b))
    };
    if let Some((name, sp, what)) = ptr_uses(p, &f.locals, body, &|v| !inside(v)).into_iter().next() {
        errs.push(Diag::new("FDG0012", sp, format!("`{name}` holds {what}, which cannot go to another thread: the parts of parallel code run on several{WAY}")));
    }
    let mut slots: Vec<(usize, Span)> = vec![];
    let mut sums: Vec<(usize, Span)> = vec![];
    let mut seen: Vec<usize> = vec![];
    let mut bad = |errs: &mut Vec<Diag>, d: Diag, v: usize| {
        // one error per name
        if !seen.contains(&v) {
            seen.push(v);
            errs.push(d);
        }
    };
    visit(body, &mut |n| {
        if let Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), sp, .. }) = n {
            if let EK::Int(o @ (op::JOB | op::RUN)) = a[0].k {
                let m = format!("no `{}` in parallel code: the jobs of a graph change data that other parts may read; run the graph before or after", if o == op::JOB { "job" } else { "run" });
                errs.push(Diag::new("FDG0012", *sp, m));
            }
        }
        if fx.risky(n) {
            if let Node::E(e) = n {
                let m = match &e.k {
                    EK::Call(name, ..) => format!("`{name}` calls a function value, and a function value of that type changes data (it pushes to or writes what it captured or gets), which parts of parallel code may not do; call the functions directly"),
                    _ => "this function value may change data (a function value of its type pushes to or writes what it captured or gets), which parts of parallel code may not do; call the function directly".to_string(),
                };
                errs.push(Diag::new("FDG0011", e.sp, m));
            }
        }
        // `out[i] = v` of a vector or matrix is a call after shader lowering (src/shader/lower.rs)
        // changes of an item of its own, also of a vector in it (src/shader/lower.rs makes those calls)
        let place = match n {
            Node::S(Stmt { k: SK::Assign(place, ..), .. }) => Some(place),
            Node::S(Stmt { k: SK::Expr(Expr { k: EK::Call(name, _, a, Callee::User(_)), .. }), .. }) if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|p| name.starts_with(p)) => a.first(),
            _ => None,
        };
        if let Some(out) = place.and_then(|p| in_place(p)) {
            items.push(out);
            return;
        }
        let assign = match n {
            Node::S(Stmt { k: SK::Assign(place, op, _), sp }) => Some((place, op, sp)),
            Node::S(Stmt { k: SK::Expr(Expr { k: EK::Call(name, _, a, Callee::User(_)), .. }), sp }) if name.starts_with("shader_assign_") && a.len() == 2 => Some((&a[0], &None, sp)),
            _ => None,
        };
        if let Some((place, op, sp)) = assign {
            let mut x = place;
            while let EK::Field(y, ..) = &x.k {
                x = y;
            }
            if !matches!(place.k, EK::Index(..)) && is_item(x, own) {
                return; // a field of its own item, see src/check/items.rs
            }
            match &place.k {
                EK::Var(_, v) if !inside(*v) => {
                    let t = &f.locals[*v];
                    let (name, made) = (l.name(*v), l.made(*v));
                    if *op == Some(Op::Add) && lp.is_some() {
                        match t {
                            Ty::Long | Ty::U64 => {
                                if let Some((w, _)) = sums.iter().find(|s| f.locals[s.0] != *t) {
                                    let m = format!("the sums of one `parallel for` have one type: {} is a {} and {name} a {}; make both long", l.name(*w), super::type_name(&f.locals[*w]), super::type_name(t));
                                    bad(errs, Diag::new("FDG0011", *sp, m), *v);
                                }
                                if modes.at(*sp) == Some(true) {
                                    // whether a part of the sum fits depends on how the rounds are split
                                    let m = format!("{name} is a sum of `parallel for` inside `checked`: its parts are added in any order, so it would not always stop at the same sum; add outside of `checked` (a {} then wraps), or use a plain `for`", super::type_name(t));
                                    bad(errs, Diag::new("FDG0011", *sp, m), *v);
                                }
                                sums.push((*v, place.sp));
                            }
                            Ty::Int | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 => {
                                let m = format!("{name}{made} is a {}; a sum of `parallel for` is a long, so that parts can be added in any order: var total: long = 0", super::type_name(t));
                                let mut d = Diag::new("FDG0011", *sp, m);
                                if let Some((_, _, Some(at))) = l.names.get(v) {
                                    d = d.fix(at.e, at.e, ": long");
                                }
                                bad(errs, d, *v);
                            }
                            _ => {
                                let m = format!("{name}{made} is a {}: parts of a sum of floats added in another order give other results; write the values into slots (out[i] = ...) and sum them after the loop", super::type_name(t));
                                bad(errs, Diag::new("FDG0011", *sp, m), *v);
                            }
                        }
                    } else {
                        let m = format!("{name}{made} is from outside of parallel code, which may not change it; give each item a slot (out[i] = ...){}", if lp.is_some() { " or add to a long with +=" } else { ", or make a new name in the line: let x2 = ..." });
                        bad(errs, Diag::new("FDG0011", *sp, m), *v);
                    }
                }
                EK::Index(a, k) if matches!(a.k, EK::Var(..)) && lp.is_some() => {
                    let EK::Var(_, out) = a.k else { unreachable!() };
                    let Some(o) = outside(out) else { return };
                    let (i, each, at) = lp.unwrap();
                    let (name, made) = (l.name(o), l.made(o));
                    if o != out || !matches!(f.locals[out], Ty::Arr(_)) {
                        let m = format!("{name}{made} is from outside of `parallel for`, which may not change it; only a fresh array gets slots: out[i] = ...");
                        bad(errs, Diag::new("FDG0011", *sp, m), o);
                    } else if each || !matches!(k.k, EK::Var(_, x) if x == i) {
                        let m = format!("{name}{made} gets slots only at the loop variable of a range: {}[i] with `parallel for i in a..b`; other items belong to other parts", l.names.get(&o).map_or("out", |n| n.0));
                        bad(errs, Diag::new("FDG0011", *sp, m), o);
                    } else if !fresh(l, out, at) && !shared_slots(p, l, out, body, inside) {
                        let by = given_at(l, out, at).filter(|u| u.line > 0).map_or(String::new(), |u| format!(" (line {} gives it to something else)", u.line));
                        let m = format!("{name}{made} is not a fresh array{by}: slots of `parallel for` go into an array made in this function (array(n, x), [], map, copy) that nothing else has yet, or into an array of plain values (numbers, value structs of numbers) when the body reads no other data that could hold it; write let {0} = copy({0}) before the loop", l.names.get(&o).map_or("out", |n| n.0));
                        bad(errs, Diag::new("FDG0011", *sp, m), o);
                    } else {
                        slots.push((out, a.sp));
                    }
                }
                _ => {
                    if let Some(o) = root(place).and_then(outside) {
                        let m = format!("this changes {}{}, which is from outside of parallel code: parts would change the same data; change a copy (let c = copy(x)) or write slots", l.name(o), l.made(o));
                        bad(errs, Diag::new("FDG0011", *sp, m), o);
                    }
                }
            }
            return;
        }
        changed(n, ch, own, &mut |r, sp, by| {
            if by.is_some_and(|b| b.starts_with("shader_assign_")) {
                return; // an assignment, above
            }
            if let (Some(o), Some(by)) = (outside(r), by) {
                let m = if let Some(way) = lp.and_then(|lp| item_field(n, lp.0)) {
                    format!("`{by}` changes what an item of {}{} holds, and another item may hold the same: {way}", l.name(o), l.made(o))
                } else if changes_first(BUILTINS.iter().find(|b| b.0 == by).map_or(B::Print, |b| b.1)) {
                    format!("`{by}` changes {}{}, which is from outside of parallel code; collect values in slots, or in an array made in the body", l.name(o), l.made(o))
                } else {
                    format!("`{by}` changes its argument {}{}, which is from outside of parallel code; give it a copy (copy(x)) or a value made in the body", l.name(o), l.made(o))
                };
                bad(errs, Diag::new("FDG0011", sp, m), o);
            }
        });
    });
    if errs.len() > first {
        return;
    }
    // arrays changed in place, and all others of their type, which may be the same: only item i, and len
    if let Some((i, _, at)) = lp.filter(|_| !items.is_empty()) {
        let tys: Vec<&Ty> = items.iter().map(|v| &f.locals[*v]).collect();
        let watched = |v: usize| !inside(v) && tys.contains(&&f.locals[v]);
        let mut fine: Vec<Span> = vec![];
        visit(body, &mut |n| match n {
            Node::E(Expr { k: EK::Index(a, k), .. }) if matches!(k.k, EK::Var(_, x) if x == i) => fine.push(a.sp),
            Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Len)), .. }) => fine.push(a[0].sp),
            _ => {}
        });
        visit(body, &mut |n| {
            let Node::E(Expr { k: EK::Var(_, v), sp, .. }) = n else { return };
            if watched(*v) && !fine.contains(sp) {
                let m = format!("{}{} has items that parts of this loop change in place, so the body may only use item i of it ({}[i]) and its length", l.name(*v), l.made(*v), l.names.get(v).map_or("items", |n| n.0));
                bad(errs, Diag::new("FDG0011", *sp, m), *v);
            }
        });
        // and no data that may hold one of them, but for fields that cannot: w.dt, not w.ts
        for &o in items.iter().filter(|o| !fresh(l, **o, at)) {
            let t = &f.locals[o];
            let mut fine: Vec<Span> = vec![];
            visit(body, &mut |n| {
                let Node::E(e) = n else { return };
                let mut x = e;
                while let EK::Field(y, ..) = &x.k {
                    x = y;
                }
                if !holds(p, &e.ty, t, &mut vec![]) {
                    fine.push(x.sp);
                }
            });
            visit(body, &mut |n| {
                let Node::E(Expr { k: EK::Var(_, v), sp, .. }) = n else { return };
                if !inside(*v) && f.locals[*v] != *t && !fine.contains(sp) && holds(p, &f.locals[*v], t, &mut vec![]) {
                    let m = format!("{}{} may hold the items that parts of this loop change in place ({}), so the body may not use it; read what it needs before the loop", l.name(*v), l.made(*v), l.name(o));
                    bad(errs, Diag::new("FDG0011", *sp, m), *v);
                }
            });
        }
    }
    // slot arrays and sums are not read in the body, but for the item of the part: out[i]
    let mut own: Vec<Span> = vec![];
    if let Some((i, false, _)) = lp {
        visit(body, &mut |n| {
            if let Node::E(Expr { k: EK::Index(a, k), .. }) = n {
                if matches!(k.k, EK::Var(_, x) if x == i) && matches!(a.k, EK::Var(_, v) if slots.iter().any(|s| s.0 == v)) {
                    own.push(a.sp);
                }
            }
        });
    }
    visit(body, &mut |n| {
        let Node::E(Expr { k: EK::Var(_, v), sp, .. }) = n else { return };
        if slots.iter().any(|s| s.0 == *v) && !slots.iter().any(|s| s.1 == *sp) && !own.contains(sp) {
            let m = format!("{}{} gets slots in this loop, so its other items are being written: the body may only write and read {}[i]; read a copy made before the loop", l.name(*v), l.made(*v), l.names.get(v).map_or("out", |n| n.0));
            bad(errs, Diag::new("FDG0011", *sp, m), *v);
        }
        if sums.iter().any(|s| s.0 == *v) && !sums.iter().any(|s| s.1 == *sp) {
            let m = format!("{}{} is a sum of this loop: the body may only add to it (+=); its value is known after the loop", l.name(*v), l.made(*v));
            bad(errs, Diag::new("FDG0011", *sp, m), *v);
        }
    });
}

/// `push(es[i].path, x)` with the loop variable i: what to write instead.
fn item_field(n: Node, i: usize) -> Option<String> {
    let Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(_)), .. }) = n else { return None };
    let EK::Field(x, field, ..) = &a.first()?.k else { return None };
    let EK::Index(es, k) = &x.k else { return None };
    let (EK::Var(es, _), EK::Var(k, v)) = (&es.k, &k.k) else { return None };
    let what = if matches!(a[0].ty, Ty::Map(..)) { "map" } else { "array" };
    (*v == i).then(|| format!("make a new {what} and store it in the item: `{es}[{k}].{field} = ...`"))
}
/// Can `parallel for` write slots of `out`, an array that other names may share: its items are plain (so a slot
/// is a store of bytes in place), and the body reads no other data that could hold out (an array of another type
/// that holds such arrays, a struct, a map, a function value). Another name of the same type may be out itself:
/// src/conc.rs compares them before the loop and runs the loop on one thread when they are the same.
fn shared_slots(p: &Prog, l: &Locals, out: usize, body: &[Stmt], inside: &dyn Fn(usize) -> bool) -> bool {
    let t = &l.f.locals[out];
    let Ty::Arr(item) = t else { return false };
    if !plain(p, item, &mut vec![]) {
        return false;
    }
    let mut ok = true;
    visit(body, &mut |n| {
        if let Node::E(Expr { k: EK::Var(_, v), ty, .. }) = n {
            if !inside(*v) && *v != out && ty != t {
                ok &= !holds(p, ty, t, &mut vec![]);
            }
        }
    });
    ok
}
/// Numbers, bool, enums without values and structs of these.
pub(crate) fn plain(p: &Prog, t: &Ty, seen: &mut Vec<usize>) -> bool {
    match t {
        Ty::Struct(i) => {
            if seen.contains(i) {
                return false;
            }
            seen.push(*i);
            p.structs[*i].tys.iter().all(|f| plain(p, f, seen))
        }
        Ty::Enum(_, k) => *k > 0,
        Ty::Str | Ty::Arr(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Ptr | Ty::Obj | Ty::Handle(..) | Ty::Void | Ty::Err => false,
        _ => true,
    }
}
/// May a value of type t hold (or be) a value of type x? Function values may hold anything.
fn holds(p: &Prog, t: &Ty, x: &Ty, seen: &mut Vec<Ty>) -> bool {
    if t == x || matches!(t, Ty::Fn(..)) {
        return true;
    }
    if seen.contains(t) {
        return false;
    }
    seen.push(t.clone());
    match t {
        Ty::Arr(y) => holds(p, y, x, seen),
        Ty::Map(k, v) => holds(p, k, x, seen) || holds(p, v, x, seen),
        Ty::Struct(i) => p.structs[*i].tys.iter().any(|f| holds(p, f, x, seen)),
        Ty::Enum(i, 0) => p.enums[*i].variants.iter().flat_map(|v| v.tys.iter()).any(|f| holds(p, f, x, seen)),
        _ => false,
    }
}

/// Is `out` made in this function by a value of its own, and does nothing else have it when the loop at `at` starts?
/// In a function value that may stay after the line that makes it every use counts as another way to the array, also
/// `out[i]`. When the loop is in another loop that does not make `out`, the uses after it count too: the next round
/// comes after them.
fn fresh(l: &Locals, out: usize, at: Span) -> bool {
    given_at(l, out, at).is_none()
}
/// None for a fresh array, else the use that gives the array to something else; a span without a line when `out` is not
/// made here by a value of its own. Only the uses in `ok` are harmless, any other one counts.
fn given_at(l: &Locals, out: usize, at: Span) -> Option<Span> {
    let elsewhere = Some(Span { s: 0, e: 0, line: 0 });
    let Some(init) = l.init.get(&out) else { return elsewhere };
    let made = match &init.k {
        EK::Array(_) => true,
        EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Array | B::Map | B::Copy | B::Range | B::Filter | B::Keys | B::Split | B::Unique),
        // array(n, v) of a vector or matrix, see src/shader/lower.rs
        EK::Call(name, _, _, Callee::User(_)) => name.starts_with("shader_fill_"),
        _ => false,
    };
    if !made || out < l.f.nparams {
        return elsewhere;
    }
    let is_out = |x: &Expr| matches!(x.k, EK::Var(_, v) if v == out);
    let mut ok: Vec<Span> = vec![];
    let mut uses: Vec<Span> = vec![];
    let mut kept: Vec<Span> = vec![]; // uses in function values that may stay
    let mut now: Vec<*const Expr> = vec![]; // function values that a built-in calls and forgets
    let mut again: Vec<Span> = vec![]; // uses in a loop around this one
    // `for x in out` reads it and keeps at most its items
    visit(&l.f.body, &mut |n| {
        if let Node::S(Stmt { k: SK::Each(_, _, x, ..), .. }) = n {
            if is_out(x) {
                ok.push(x.sp)
            }
        }
    });
    visit(&l.f.body, &mut |n| match n {
        Node::S(Stmt { k: SK::While(_, b) | SK::For(_, _, _, _, b, _) | SK::Each(_, _, _, b, _), .. }) if again.is_empty() => {
            let (mut here, mut makes, mut all, mut last) = (false, false, vec![], vec![]);
            visit(b, &mut |n| match n {
                Node::S(Stmt { k: SK::Let(.., id), .. }) if *id == out => makes = true,
                Node::S(Stmt { k: SK::Conc(_), sp }) if sp.s <= at.s && at.s < sp.e => here = true,
                // no round comes after a `return`
                Node::S(Stmt { k: SK::Return(Some(x)), .. }) => visit_expr(x, &mut |n| {
                    if let Node::E(e) = n {
                        last.push(e.sp)
                    }
                }),
                Node::E(e) if is_out(e) => all.push(e.sp),
                _ => {}
            });
            if here && !makes {
                all.retain(|u| !last.contains(u));
                again = all;
            }
        }
        Node::S(_) => {}
        Node::E(e) => match &e.k {
            EK::Var(_, v) if *v == out => uses.push(e.sp),
            EK::Index(a, _) if is_out(a) => ok.push(a.sp),
            EK::Call(_, _, a, Callee::Builtin(b)) if matches!(b, B::Len | B::Push | B::Sum | B::Min | B::Max | B::Any | B::All | B::Count | B::Find | B::Contains | B::Map | B::Filter | B::Copy | B::Join) => {
                if is_out(&a[0]) {
                    ok.push(a[0].sp)
                }
                if matches!(b, B::Any | B::All | B::Count | B::Find | B::Map | B::Filter) {
                    now.extend(a.iter().skip(1).map(|x| x as *const Expr));
                }
            }
            EK::Closure(LAMBDA, v) if !now.contains(&(e as *const Expr)) => v.iter().for_each(|x| {
                visit_expr(x, &mut |n| {
                    if let Node::E(x) = n {
                        if is_out(x) {
                            kept.push(x.sp)
                        }
                    }
                })
            }),
            _ => {}
        },
    });
    uses.into_iter().find(|u| (u.s < at.s || again.contains(u)) && (!ok.contains(u) || kept.contains(u)))
}

/// The function of a `job(g, f)` call and the span of the call.
fn job_of(n: Node<'_>) -> Option<(&Expr, Span)> {
    let Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), sp, .. }) = n else { return None };
    matches!(a[0].k, EK::Int(op::JOB)).then(|| (&a[2], *sp))
}
/// The locals of `f` that the inline function `cl` (EK::Closure before `lift`) captures, and its own locals.
fn captured(cl: &Expr) -> Option<(Vec<usize>, std::ops::Range<usize>, &Expr)> {
    let EK::Closure(LAMBDA, v) = &cl.k else { return None };
    let num = |x: &Expr| if let EK::Int(n) = x.k { n as usize } else { 0 };
    let own = num(&v[1])..num(&v[2]);
    let EK::Fun(_, body) = &v[0].k else { return None };
    let mut caps = vec![];
    visit_expr(body, &mut |n| {
        if let Node::E(Expr { k: EK::Var(_, id), .. }) = n {
            if !own.contains(id) && !caps.contains(id) {
                caps.push(*id);
            }
        }
    });
    Some((caps, own, body))
}
/// What to do instead, for messages about a ptr; "" for other values.
fn way(what: &str) -> &'static str {
    if what == "a ptr" { WAY } else { "" }
}
pub(super) const WAY: &str = "; let one task own the C object, and the others send it requests through a channel (fledge spec c)";

/// Where in a value of type t a ptr is: "a ptr" or "a ptr (Box.p)". A C library may not allow calls from several
/// threads, and nothing counts who still uses its object, so a ptr stays on its thread. None for the types whose C side
/// is made for several threads (`Prog::is_database`, `Prog::is_shared`): a mark for such types of programs can be added there.
pub(super) fn ptr_in<'a>(p: &'a Prog, t: &'a Ty, seen: &mut Vec<&'a Ty>) -> Option<String> {
    if !matches!(t, Ty::Ptr | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) || seen.contains(&t) {
        return None;
    }
    seen.push(t);
    match t {
        Ty::Ptr => Some("a ptr".into()),
        Ty::Arr(x) => ptr_in(p, x, seen),
        Ty::Map(k, v) => ptr_in(p, k, seen).or_else(|| ptr_in(p, v, seen)),
        Ty::Struct(i) => {
            let s = p.structs.get(*i)?;
            if p.is_database(s) || p.is_shared(s) {
                return None;
            }
            s.tys.iter().zip(&s.fields).find_map(|(t, f)| {
                let at = ptr_in(p, t, seen)?;
                Some(if at == "a ptr" { format!("a ptr ({}.{})", s.name, f.0) } else { at })
            })
        }
        Ty::Enum(i, 0) => p.enums.get(*i)?.variants.iter().flat_map(|v| v.tys.iter()).find_map(|t| ptr_in(p, t, seen)),
        _ => None,
    }
}
/// The variables that b uses and `outside` names, whose value carries a ptr there: name, place, and what it holds.
/// `w.width` of a struct with a ptr in another field carries none.
pub(super) fn ptr_uses(p: &Prog, locals: &[Ty], b: &[Stmt], outside: &dyn Fn(usize) -> bool) -> Vec<(String, Span, String)> {
    let mut fine: Vec<Span> = vec![];
    let mut all = vec![];
    let mut seen = vec![]; // one for all calls: this runs for each field and name in parallel code
    visit(b, &mut |n| {
        let Node::E(e) = n else { return };
        match &e.k {
            EK::Field(..) | EK::Index(..) => {
                seen.clear();
                if ptr_in(p, &e.ty, &mut seen).is_some() {
                    return;
                }
                let mut x = e;
                while let EK::Field(y, ..) | EK::Index(y, _) = &x.k {
                    x = y;
                }
                fine.push(x.sp);
            }
            EK::Var(name, v) if outside(*v) => {
                seen.clear();
                if let Some(what) = locals.get(*v).and_then(|t| ptr_in(p, t, &mut seen)) {
                    all.push((name.clone(), e.sp, what));
                }
            }
            _ => {}
        }
    });
    all.retain(|x| !fine.contains(&x.1));
    all
}

/// What in a value of type t cannot go to another thread (as Checker::stays, from the program).
fn stays_in(p: &Prog, t: &Ty, seen: &mut Vec<Ty>) -> Option<&'static str> {
    if seen.contains(t) {
        return None;
    }
    seen.push(t.clone());
    match t {
        Ty::Ptr => Some("a ptr"),
        Ty::Fn(..) => Some("a function value"),
        Ty::Handle(GRAPH, _) => Some("a job graph"),
        Ty::Arr(x) => stays_in(p, x, seen),
        Ty::Map(k, v) => stays_in(p, k, seen).or_else(|| stays_in(p, v, seen)),
        Ty::Struct(i) if p.structs.get(*i).is_some_and(|s| p.is_shared(s)) => None,
        Ty::Struct(i) => p.structs.get(*i)?.tys.iter().find_map(|t| stays_in(p, t, seen)),
        Ty::Enum(i, 0) => p.enums.get(*i)?.variants.iter().flat_map(|v| v.tys.iter()).find_map(|t| stays_in(p, t, seen)),
        _ => None,
    }
}
/// FDG0012 for the function of a job: an inline function or a function by name, whose captured values may go to
/// other threads.
fn job_values(p: &Prog, f: &Func, cl: &Expr, sp: Span, errs: &mut Vec<Diag>) {
    if matches!(cl.k, EK::Func(_)) {
        return; // a function by name captures nothing
    }
    let Some((caps, _, _)) = captured(cl) else {
        errs.push(Diag::new("FDG0012", cl.sp, "`job` needs an inline function or the name of a function, so that the compiler sees what it changes: job(g, () => step(xs))"));
        return;
    };
    for c in caps {
        if let Some(what) = f.locals.get(c).and_then(|t| stays_in(p, t, &mut vec![])) {
            errs.push(Diag::new("FDG0012", sp, format!("the job uses {what}, which cannot go to another thread: jobs run on the threads of the pool{}", way(what))));
            return;
        }
    }
}

/// For each `job(g, f)`: which captured locals f may change, and what memory it may store into them, for
/// src/conc.rs. Added to the call as a text "id:what ...", where id -1 stands for every captured value and what is
/// 0 (only plain values), 1 (memory: push, insert, a map entry, a string, an array...) or `s` and the ids of the
/// structs it stores, "s3,5", which hold memory unless they are value structs (values::decide runs later).
pub(crate) fn jobs(p: &mut Prog) {
    let any = p.funcs.iter().any(|f| {
        let mut y = false;
        visit(&f.body, &mut |n| y |= job_of(n).is_some());
        y
    });
    if !any {
        return;
    }
    let ls: Vec<Locals> = p.funcs.iter().map(Locals::new).collect();
    let ch = effects(p, &ls);
    let gr = grows(p, &ls);
    let fx = FnFx::new(p, &ls, &ch);
    let mut found: Vec<(usize, Span, String)> = vec![];
    for (fi, f) in p.funcs.iter().enumerate() {
        if f.ext.is_some() {
            continue;
        }
        visit(&f.body, &mut |n| {
            let Some((cl, sp)) = job_of(n) else { return };
            if matches!(cl.k, EK::Func(_)) {
                found.push((fi, sp, String::new()));
                return;
            }
            let Some((caps, own, body)) = captured(cl) else { return };
            let one = [Stmt { k: SK::Expr(body.clone()), sp }];
            let mut w: Vec<(i64, Keep)> = vec![];
            let mut add = |id: i64, g: &Keep| match w.iter_mut().find(|x| x.0 == id) {
                Some(x) => {
                    x.1.add(g);
                }
                None => w.push((id, g.clone())),
            };
            visit(&one, &mut |n| {
                if fx.risky(n) {
                    add(-1, &Keep::MEM);
                }
                let mut hits = vec![];
                changed(n, &ch, None, &mut |r, _, _| hits.push((r, Keep::default())));
                grown(n, &gr, &mut |r, k| hits.push((r, k.clone())));
                for (r, g) in hits {
                    if own.contains(&r) {
                        // a local of the inline function may be data of a captured value
                        add(-1, &g);
                    } else if caps.contains(&r) {
                        // other names of the same data are found when the graph runs
                        add(r as i64, &g);
                    }
                }
            });
            let text: Vec<String> = w.iter().map(|(id, g)| format!("{id}:{}", g.text())).collect();
            found.push((fi, sp, text.join(" ")));
        });
    }
    for (fi, sp, text) in found {
        let mut body = std::mem::take(&mut p.funcs[fi].body);
        crate::conc::each_expr_mut(&mut body, &mut |e: &mut Expr| {
            if e.sp == sp {
                if let EK::Call(_, _, a, Callee::Builtin(B::Conc)) = &mut e.k {
                    if matches!(a[0].k, EK::Int(op::JOB)) && a.len() < 5 {
                        if a.len() == 3 {
                            a.push(made(EK::Int(0), sp, Ty::Int));
                        }
                        a.push(made(EK::Str(text.clone()), sp, Ty::Str));
                    }
                }
            }
        });
        p.funcs[fi].body = body;
    }
}

/// Memory that a function may store into data: `mem` for any memory (push, insert, a new entry of a map, a string,
/// an array...), and the structs that it stores, which hold none in compiled code when they are value structs.
#[derive(Clone, Default, PartialEq)]
struct Keep {
    mem: bool,
    structs: Vec<usize>,
}
impl Keep {
    const MEM: Keep = Keep { mem: true, structs: vec![] };
    /// What a store of a value of type t keeps.
    fn of(t: &Ty) -> Keep {
        match t {
            _ if crate::conc::bits(t) => Keep::default(),
            Ty::Struct(i) => Keep { mem: false, structs: vec![*i] },
            _ => Keep::MEM,
        }
    }
    /// Adds o; whether that changed self.
    fn add(&mut self, o: &Keep) -> bool {
        let mut more = o.mem && !self.mem;
        self.mem |= o.mem;
        for &i in &o.structs {
            if !self.structs.contains(&i) {
                self.structs.push(i);
                more = true;
            }
        }
        more
    }
    fn text(&self) -> String {
        match (self.mem, self.structs.is_empty()) {
            (true, _) => "1".into(),
            (false, true) => "0".into(),
            _ => format!("s{}", self.structs.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")),
        }
    }
}

/// What memory each function may store into its parameters, for all functions together.
fn grows(p: &Prog, ls: &[Locals]) -> Vec<Vec<Keep>> {
    let mut gr: Vec<Vec<Keep>> = p.funcs.iter().map(|f| vec![Keep::default(); f.nparams]).collect();
    loop {
        let mut more = false;
        for (fi, f) in p.funcs.iter().enumerate() {
            if f.ext.is_some() || f.nparams == 0 {
                continue;
            }
            let l = &ls[fi];
            let mut hit = vec![];
            visit(&f.body, &mut |n| grown(n, &gr, &mut |r, k| hit.push((r, k.clone()))));
            for (r, k) in hit {
                for &b in &l.of[r] {
                    if b < f.nparams {
                        more |= gr[fi][b].add(&k);
                    }
                }
            }
        }
        if !more {
            return gr;
        }
    }
}
/// The data that node n may store memory into, and what: push and insert, an entry of a map, a store of a value
/// that is not plain (a string, an array, a struct...), and calls that do so to an argument.
fn grown(n: Node, gr: &[Vec<Keep>], f: &mut dyn FnMut(usize, &Keep)) {
    match n {
        Node::S(Stmt { k: SK::Assign(l, _, r), .. }) => {
            let k = if matches!(&l.k, EK::Index(x, _) if matches!(x.ty, Ty::Map(..))) { Keep::MEM } else { Keep::of(&r.ty) };
            if k != Keep::default() {
                if let Some(x) = root(l) {
                    f(x, &k)
                }
            }
        }
        Node::E(Expr { k: EK::Call(_, _, a, c), .. }) => match c {
            Callee::Builtin(B::Push | B::Insert) if !a.is_empty() => {
                if let Some(r) = root(&a[0]) {
                    f(r, &Keep::MEM)
                }
            }
            // ring_read(r, out) fills out
            Callee::Builtin(B::Conc) if matches!(a[0].k, EK::Int(op::RING_READ)) && a.len() > 2 => {
                if let Some(r) = root(&a[2]) {
                    if !matches!(&a[2].ty, Ty::Arr(x) if crate::conc::bits(x)) {
                        f(r, &Keep::MEM)
                    }
                }
            }
            Callee::User(g) if *g < gr.len() => {
                for (k, x) in a.iter().enumerate() {
                    if let Some(w) = gr[*g].get(k).filter(|w| **w != Keep::default()) {
                        if let Some(r) = root(x) {
                            f(r, w)
                        }
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}
