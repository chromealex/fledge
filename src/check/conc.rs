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
                if let Some(x) = args.iter().find(|x| x.ty == Ty::Ptr) {
                    self.err("FDG0012", x.sp, "a ptr cannot go to another thread");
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
                    Ty::Ptr => {
                        self.err("FDG0012", a[1].sp, "a ptr cannot go to another thread");
                        Ty::Err
                    }
                    t => Ty::Handle(MUTEX, Box::new(t.clone())),
                }
            }
            _ => unreachable!("made by src/conc.rs"),
        }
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
