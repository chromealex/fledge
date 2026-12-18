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
        let &(_, o, cnt) = op::NAMES.iter().find(|x| x.0 == n)?;
        if args.len() != cnt {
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
        let EK::Int(o) = a[0].k else { unreachable!() };
        let sp = a[0].sp;
        let n = op::NAMES.iter().find(|x| x.1 == o).map_or("spawn", |x| x.0);
        // the handle in a[1], of kind k
        let handle = |c: &mut Self, a: &mut [Expr], k: u8| -> Option<Ty> {
            c.expr(&mut a[1], None);
            match &a[1].ty {
                Ty::Handle(h, t) if *h == k => Some((**t).clone()),
                Ty::Err => None,
                t => {
                    let what = ["a task", "a channel", "a mutex", "an atomic"][k as usize];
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
                    self.err("FDG0012", sp, format!("{what} cannot go to another thread: a task gets copies of its values"));
                    return Ty::Err;
                }
                if args.iter().any(|x| matches!(x.k, EK::Fun(..))) {
                    self.err("FDG0012", a[1].sp, "`spawn` of a built-in that takes an inline function; put the call into a function of yours");
                    return Ty::Err;
                }
                if has_err(&a[1].ty) {
                    return Ty::Err;
                }
                Ty::Handle(TASK, Box::new(a[1].ty.clone()))
            }
            op::WAIT => handle(self, a, TASK).unwrap_or(Ty::Err),
            op::CHAN_NEW => {
                self.want(&mut a[1], &Ty::Int, "the number of values a channel holds");
                match hint {
                    Some(t @ Ty::Handle(CHAN, _)) => t.clone(),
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
                    self.err("FDG0012", a[2].sp, format!("{what} cannot go to another thread: a channel sends copies"));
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
                        self.err("FDG0012", a[1].sp, format!("{what} cannot go to another thread: a mutex holds a value that tasks share"));
                        Ty::Err
                    }
                    t => Ty::Handle(MUTEX, Box::new(t.clone())),
                }
            }
            _ => unreachable!("made by src/conc.rs"),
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
                Ty::Arr(x) => go(c, x, seen),
                Ty::Map(k, v) => go(c, k, seen).or_else(|| go(c, v, seen)),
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
                            let m = format!("`parallel for` loops over a range or an array, found {}", self.name(t));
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
    matches!(b, B::Push | B::Pop | B::Sort | B::SortBy | B::Reverse | B::Remove | B::Insert)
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
            changed(x, &none, &mut |r, _, _| {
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
        visit(&f.body, &mut |n| changed(n, &ch, &mut |r, _, _| hit.push(r)));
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
/// The changes that node `n` makes to data: `f(root local, span, the function that changes it, if not an
/// assignment)`. Plain assignments of names are not included.
fn changed(n: Node, ch: &[Vec<bool>], f: &mut dyn FnMut(usize, Span, Option<&str>)) {
    match n {
        Node::S(Stmt { k: SK::Assign(l, _, _), sp }) if !matches!(l.k, EK::Var(..)) => {
            if let Some(r) = root(l) {
                f(r, *sp, None)
            }
        }
        Node::E(Expr { k: EK::Call(name, _, a, c), sp, .. }) => match c {
            Callee::Builtin(b) if changes_first(*b) && !a.is_empty() => {
                if let Some(r) = root(&a[0]) {
                    f(r, *sp, Some(name))
                }
            }
            Callee::User(g) if *g < ch.len() => {
                for (k, x) in a.iter().enumerate() {
                    if ch[*g].get(k) == Some(&true) {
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

/// FDG0011 and FDG0012 of parallel code: what it may change (spec/concurrency.md, "The rule").
pub(super) fn races(p: &Prog) -> Vec<Diag> {
    let par = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= super::MIN_PARALLEL, |f| f.ext.is_none() && has_parallel(&f.body));
    if !par.contains(&true) {
        return vec![];
    }
    let ls: Vec<Locals> = crate::modules::parallel(p.funcs.iter().collect(), p.funcs.len() >= super::MIN_PARALLEL, Locals::new);
    let ch = effects(p, &ls);
    let bv: Vec<bool> = p.structs.iter().map(|s| s.by_value).collect();
    let mut errs = vec![];
    for (fi, f) in p.funcs.iter().enumerate() {
        if !par[fi] {
            continue;
        }
        let l = &ls[fi];
        visit(&f.body, &mut |n| {
            let Node::S(Stmt { k: SK::Conc(c), sp }) = n else { return };
            match &**c {
                Conc::For { body, id, end, each, .. } => {
                    let inside = |v: usize| v >= *id && v < *end;
                    par_body(body, &inside, Some((*id, *each, *sp)), l, &ch, &bv, &mut errs);
                    jumps(body, 0, &mut errs);
                }
                Conc::Block { lines, .. } => {
                    for ln in lines {
                        let inside = |v: usize| v >= ln.start && v < ln.end;
                        let one = [Stmt { k: SK::Expr(ln.e.clone()), sp: ln.sp }];
                        par_body(&one, &inside, None, l, &ch, &bv, &mut errs);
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
fn par_body(body: &[Stmt], inside: &dyn Fn(usize) -> bool, lp: Option<(usize, bool, Span)>, l: &Locals, ch: &[Vec<bool>], bv: &[bool], errs: &mut Vec<Diag>) {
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
                    } else if !fresh(l, out, at) {
                        let m = format!("{name}{made} is not a fresh array: slots of `parallel for` go into an array made in this function (array(n, x), [], map, copy) that nothing else has yet; write let {0} = copy({0}) before the loop", l.names.get(&o).map_or("out", |n| n.0));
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
        changed(n, ch, &mut |r, sp, by| {
            if by.is_some_and(|b| b.starts_with("shader_assign_")) {
                return; // an assignment, above
            }
            if let (Some(o), Some(by)) = (outside(r), by) {
                let m = if changes_first(BUILTINS.iter().find(|b| b.0 == by).map_or(B::Print, |b| b.1)) {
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
    if let Some((i, ..)) = lp.filter(|_| !items.is_empty()) {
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
    }
    // slot arrays and sums are not read in the body
    visit(body, &mut |n| {
        let Node::E(Expr { k: EK::Var(_, v), sp, .. }) = n else { return };
        if slots.iter().any(|s| s.0 == *v) && !slots.iter().any(|s| s.1 == *sp) {
            let m = format!("{}{} gets slots in this loop, so its other items are being written: the body may only write {}[i]; read a copy made before the loop", l.name(*v), l.made(*v), l.names.get(v).map_or("out", |n| n.0));
            bad(errs, Diag::new("FDG0011", *sp, m), *v);
        }
        if sums.iter().any(|s| s.0 == *v) && !sums.iter().any(|s| s.1 == *sp) {
            let m = format!("{}{} is a sum of this loop: the body may only add to it (+=); its value is known after the loop", l.name(*v), l.made(*v));
            bad(errs, Diag::new("FDG0011", *sp, m), *v);
        }
    });
}

/// Is `out` made in this function by a value of its own, and only read, written by item, measured or pushed to
/// before the loop at `at`?
fn fresh(l: &Locals, out: usize, at: Span) -> bool {
    let Some(init) = l.init.get(&out) else { return false };
    let made = match &init.k {
        EK::Array(_) => true,
        EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Array | B::Map | B::Copy | B::Range | B::Filter | B::Keys | B::Split | B::Unique),
        // array(n, v) of a vector or matrix, see src/shader/lower.rs
        EK::Call(name, _, _, Callee::User(_)) => name.starts_with("shader_fill_"),
        _ => false,
    };
    if !made || out < l.f.nparams {
        return false;
    }
    let mut ok: Vec<Span> = vec![];
    let mut uses: Vec<Span> = vec![];
    visit(&l.f.body, &mut |n| match n {
        Node::E(Expr { k: EK::Index(a, _), .. }) => {
            if matches!(a.k, EK::Var(_, v) if v == out) {
                ok.push(a.sp)
            }
        }
        Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Len | B::Push)), .. }) => {
            if matches!(a[0].k, EK::Var(_, v) if v == out) {
                ok.push(a[0].sp)
            }
        }
        Node::S(Stmt { k: SK::Assign(Expr { k: EK::Var(_, v), sp, .. }, ..), .. }) if *v == out => uses.push(*sp),
        Node::E(Expr { k: EK::Var(_, v), sp, .. }) if *v == out => uses.push(*sp),
        _ => {}
    });
    uses.iter().all(|u| u.s >= at.s || ok.contains(u))
}
