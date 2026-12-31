//! Interfaces, impls and operators of user types (spec/interfaces.md). src/iface.rs made the items they need:
//! here a call `area(x)` or an operator `a + b` finds its function from the types of the arguments.
use super::*;

/// What a type has for a function of an interface.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    /// a function of its impl, or the function that dispatches on a value of the interface
    Fn(usize),
    /// the default: a generic function in Prog::gfuncs
    Gen(usize),
    /// an operator, found among the operators of the program, or a built-in one
    Op,
    /// none, and why
    No(String),
}

#[derive(Clone, Default)]
pub struct Ifaces {
    /// the interfaces of the program, as src/iface.rs left them
    pub list: Vec<Iface>,
    /// interface, type, a slot per function of the interface, and the variant of the type in the interface's enum
    pub table: Vec<(usize, Ty, Vec<Slot>, usize)>,
    /// operators: name, parameter types, function, result
    pub ops: Vec<(String, Vec<Ty>, usize, Ty)>,
    /// parameter and result types of each function that is not found by its name (others are empty)
    pub sigs: Vec<(Vec<Ty>, Ty)>,
}

/// The interface `n` as the file `file` writes it.
pub fn find(files: &Files, list: &[Iface], file: usize, n: &str) -> Option<usize> {
    let (f, n) = match n.split_once('.') {
        Some((m, n)) => (files.all[file].uses.iter().find(|u| u.name == m)?.file?, n),
        None => (file, n),
    };
    list.iter().position(|i| i.name == n && files.at(i.sp.s) == f)
}

/// The interfaces among the constraints of type parameters, before the checker takes the generics.
pub fn resolve_cons(files: &Files, p: &mut Prog) {
    let list = &p.ifaces;
    let all = p.gfuncs.iter_mut().map(|(t, f)| (t, f.sp)).chain(p.gstructs.iter_mut().map(|(t, s)| (t, s.sp)));
    for (tps, sp) in all {
        let file = files.at(sp.s);
        for t in tps.iter_mut() {
            t.ifs = t.cons.iter().filter_map(|c| find(files, list, file, &c.0)).collect();
        }
    }
}

pub(super) fn op_name(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
        Op::BitAnd => "&",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::Shl => "<<",
        Op::Shr => ">>",
        Op::Eq => "==",
        Op::Ne => "!=",
        Op::Lt => "<",
        Op::Gt => ">",
        Op::Le => "<=",
        Op::Ge => ">=",
        Op::And => "&&",
        Op::Or => "||",
    }
}
/// Does the language itself have this operator, with these types?
fn builtin_op(n: &str, ps: &[Ty], ret: &Ty) -> bool {
    let num = |t: &Ty| t.is_integer() || t.is_float();
    match (n, ps) {
        ("+", [a, b]) => a == b && ret == a && (num(a) || *a == Ty::Str),
        ("-" | "*" | "/", [a, b]) => a == b && ret == a && num(a),
        ("%" | "&" | "|" | "^", [a, b]) => a == b && ret == a && a.is_integer(),
        ("<<" | ">>", [a, b]) => ret == a && a.is_integer() && matches!(b, Ty::Int | Ty::Long),
        ("==", [a, b]) => a == b && *ret == Ty::Bool && (num(a) || matches!(a, Ty::Bool | Ty::Str | Ty::Enum(_, 1..))),
        ("<", [a, b]) => a == b && *ret == Ty::Bool && (num(a) || *a == Ty::Str),
        ("-", [a]) => ret == a && num(a),
        ("~", [a]) => ret == a && a.is_integer(),
        _ => false,
    }
}
/// Put `x` where the first EK::Known in `e` is: the value of an assignment like `g[i] += 1`, checked before.
fn put_known(e: &mut Expr, x: &mut Option<Expr>) {
    match &mut e.k {
        EK::Known => {
            if let Some(v) = x.take() {
                *e = v;
            }
        }
        EK::Bin(_, a, b) => {
            put_known(a, x);
            put_known(b, x);
        }
        EK::Call(_, _, a, _) => a.iter_mut().for_each(|y| put_known(y, x)),
        EK::Widen(a) | EK::Neg(a) | EK::Not(a) | EK::Inv(a) => put_known(a, x),
        _ => {}
    }
}

impl<'a> Checker<'a> {
    /// A struct, or an enum that is not a `T?` or `T!E`: a type that may have operators.
    pub(super) fn user_ty(&self, t: &Ty) -> bool {
        matches!(t, Ty::Struct(_)) || matches!(t, Ty::Enum(..)) && self.wrap_of(t).is_none()
    }
    /// What is wrong with the operator `n` of these types, if anything.
    fn bad_op(&self, n: &str, ps: &[Ty], ret: &Ty) -> Option<String> {
        let user = |t: &Ty| self.user_ty(t) || has_err(t);
        let sig = |k: usize, r: &str| format!("fn {n}({}){r}", ["a: Grid", "i: int", "x: f64", "b: T"][..k].join(", "));
        match (n, ps.len()) {
            ("[]", 2) if user(&ps[0]) && *ret != Ty::Void => None,
            ("[]", _) => Some(format!("`[]` reads an item: {}; the first parameter is your type", sig(2, " -> f64"))),
            ("[]=", 3) if user(&ps[0]) && *ret == Ty::Void => None,
            ("[]=", _) => Some(format!("`[]=` stores an item and returns nothing: {}", sig(3, ""))),
            ("-" | "~", 1) if user(&ps[0]) => None,
            (_, 1) if n == "-" || n == "~" => Some(format!("unary `{n}` takes a struct or enum of yours")),
            ("~", _) => Some("`~` takes one parameter".into()),
            ("==" | "<", 2) if ps[0] != ps[1] || *ret != Ty::Bool && !has_err(ret) => Some(format!("`{n}` takes two values of one type and returns bool: fn {n}(a: T, b: T) -> bool")),
            (_, 2) if user(&ps[0]) || user(&ps[1]) => None,
            (_, 2) => Some(format!("`{n}` of numbers, bool and str is built in; an operator needs a struct or enum of yours on one side")),
            _ => Some(format!("`{n}` takes two parameters: fn {n}(a: T, b: T) -> T")),
        }
    }
    /// Parameter and result types of the function `m` of the interface `i` for the type `t`.
    pub(super) fn member_sig(&mut self, i: usize, m: usize, t: &Ty) -> (Vec<Ty>, Ty) {
        let ifs = self.ifs.clone();
        let (f, home) = (&ifs.list[i].members[m].f, self.files.at(ifs.list[i].sp.s));
        self.within(home, vec![("Self".into(), t.clone())], |c| (f.params.iter().map(|x| c.ty(&x.2)).collect(), f.ret.as_ref().map_or(Ty::Void, |r| c.ty(r))))
    }
    /// Does `t` implement the interface `i`?
    pub(super) fn implements(&self, t: &Ty, i: usize) -> bool {
        match t.val() {
            Ty::Param(p, _) => self.tps.get(p).is_some_and(|p| p.ifs.contains(&i)),
            Ty::Err => true,
            t => self.ifs.table.iter().any(|x| x.0 == i && x.1 == t),
        }
    }
    /// The name of interface `i` as the current file writes it.
    pub(super) fn iface_name(&self, i: usize) -> String {
        let f = &self.ifs.list[i];
        self.called(&f.name, self.files.at(f.sp.s))
    }

    /// After the signatures: operators, the names of functions of interfaces, and what each impl gives.
    pub(super) fn interfaces(&mut self, p: &Prog, sigs: Vec<(Vec<Ty>, Ty)>) {
        let mut ifs = Ifaces { list: p.ifaces.clone(), sigs, ..Ifaces::default() };
        for (i, f) in p.funcs.iter().enumerate().filter(|(_, f)| is_op_name(&f.name) && !f.is_test) {
            let (ps, ret) = ifs.sigs[i].clone();
            self.enter(f.sp);
            if let Some(m) = self.bad_op(&f.name, &ps, &ret) {
                self.err("FDG0006", f.sp, m);
                continue;
            }
            if ifs.ops.iter().any(|o| o.0 == f.name && o.1 == ps) {
                let list: Vec<String> = ps.iter().map(|t| self.name(t)).collect();
                self.err("FDG0004", f.sp, format!("operator `{}` of ({}) is already defined", f.name, list.join(", ")));
                continue;
            }
            ifs.ops.push((f.name.clone(), ps, i, ret));
        }
        for (i, f) in p.ifaces.iter().enumerate() {
            self.define(&f.name, f.sp);
            if is_type(&f.name) || self.snames.contains_key(&f.name) || self.gstructs.contains_key(&f.name) || f.en.is_none() && self.enames.contains_key(&f.name) {
                self.err("FDG0004", f.sp, format!("type `{}` is already defined", f.name));
            }
            for m in f.members.iter().filter(|m| !is_op_name(&m.f.name)) {
                let n = &m.f.name;
                if self.funcs.contains_key(n) || self.gfuncs.contains_key(n) {
                    self.err("FDG0004", m.f.sp, format!("function `{n}` is already defined; a function of an interface is called by its name for every type"));
                } else {
                    self.imethods.entry(n.clone()).or_default().push(i);
                }
            }
        }
        self.ifs = Arc::new(ifs.clone());
        for im in &p.impls {
            let Some(i) = im.of else { continue };
            self.enter(im.sp);
            let t = self.ty(&im.ty);
            if has_err(&t) {
                continue;
            }
            let fits = matches!(t, Ty::Struct(_) | Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Str) || matches!(t, Ty::Enum(..)) && self.wrap_of(&t).is_none() && !p.ifaces.iter().any(|f| f.en.is_some_and(|e| matches!(t, Ty::Enum(x, _) if x == e)));
            let iname = self.iface_name(i);
            if !fits {
                self.err("FDG0016", im.isp, format!("an impl is for a struct, an enum, a number, bool or str; found {}", self.name(&t)));
                continue;
            }
            let tn = self.name(&t);
            let mut slots = vec![];
            let mut seen = vec![false; im.fns.len()];
            let members = &p.ifaces[i].members;
            for (m, mem) in members.iter().enumerate() {
                let (ps, ret) = self.member_sig(i, m, &t);
                let op = is_op_name(&mem.f.name);
                let show = |c: &Self| {
                    let ps: Vec<String> = mem.f.params.iter().zip(&ps).map(|(x, t)| format!("{}: {}", x.0, c.name(t))).collect();
                    format!("fn {}({}){}", mem.f.name, ps.join(", "), if ret == Ty::Void { String::new() } else { format!(" -> {}", c.name(&ret)) })
                };
                let found = im.fns.iter().position(|&j| p.funcs[j].name == mem.f.name && (!op || p.funcs[j].params.len() == mem.f.params.len()));
                let slot = match found {
                    Some(x) => {
                        seen[x] = true;
                        let j = im.fns[x];
                        if ifs.sigs[j] != (ps.clone(), ret.clone()) && !ps.iter().chain([&ret]).any(has_err) {
                            let m = format!("`{}` of `impl {iname} for {tn}` must be {}, as in the interface", mem.f.name, show(self));
                            self.errs.push(Diag::new("FDG0016", p.funcs[j].sp, m));
                        }
                        if op { Slot::Op } else { Slot::Fn(j) }
                    }
                    None if op => {
                        let user = ifs.ops.iter().any(|o| o.0 == mem.f.name && o.1 == ps && o.3 == ret);
                        if user || builtin_op(&mem.f.name, &ps, &ret) {
                            Slot::Op
                        } else {
                            let m = format!("{tn} has no operator {}, which {iname} needs; define it", show(self));
                            self.errs.push(Diag::new("FDG0016", im.isp, m));
                            Slot::No(String::new())
                        }
                    }
                    None => match mem.generic {
                        Some(g) => Slot::Gen(g),
                        None => {
                            let m = format!("`impl {iname} for {tn}` lacks {}", show(self).replacen("fn ", "fn ", 1));
                            self.errs.push(Diag::new("FDG0016", im.isp, m));
                            Slot::No(String::new())
                        }
                    },
                };
                slots.push(slot);
            }
            for (x, &j) in im.fns.iter().enumerate().filter(|x| !seen[x.0]) {
                let f = &p.funcs[j];
                if !is_op_name(&f.name) || !members.iter().any(|m| m.f.name == f.name) {
                    let m = format!("`{}` is not a function of {iname}; write it outside the impl", f.name);
                    self.errs.push(Diag::new("FDG0016", f.sp, m));
                }
                let _ = x;
            }
            ifs.table.push((i, t, slots, im.variant));
        }
        // a value of the interface dispatches
        for (i, f) in p.ifaces.iter().enumerate() {
            let Some(en) = f.en else { continue };
            let slots = f.members.iter().map(|m| match m.dispatch {
                Some(d) => Slot::Fn(d),
                None if is_op_name(&m.f.name) => Slot::No(format!("operator `{}` of {} needs both values of one type; it works on types that implement {}, not on a {} value", m.f.name, f.name, f.name, f.name)),
                None if m.f.params.iter().skip(1).any(|x| crate::iface::has_self(&x.2)) => Slot::No(format!("`{}` takes Self in more places than the first, so it needs to know the type; it works on types that implement {}, not on a {} value", m.f.name, f.name, f.name)),
                None => Slot::No(format!("`{}` returns Self inside another type, which a {} value cannot give; it works on types that implement {}, not on a {} value", m.f.name, f.name, f.name, f.name)),
            });
            ifs.table.push((i, Ty::Enum(en, 0), slots.collect(), 0));
        }
        self.ifs = Arc::new(ifs);
    }

    /// `n(args)` where `n` is a function of the interface `i`: the function of the type of the first argument.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn iface_call(&mut self, is: &[usize], n: &str, nsp: Span, args: &mut [Expr], callee: &mut Callee, sp: Span, hint: Option<&Ty>) -> Ty {
        let ifs = self.ifs.clone();
        let base = n.rsplit('.').next().unwrap();
        self.used(n, nsp);
        if let Some(a) = args.first_mut() {
            self.expr(a, None);
        }
        let t = args.first().map_or(Ty::Err, |a| a.ty.val());
        // the interface that the type of the first argument implements, of those with a function of this name; in an
        // instance of a generic, the one that the constraint of the type parameter gave. `ipicked` has a position, as
        // each call of a generic is checked with one type parameter
        let mut fit: Vec<usize> = is.iter().copied().filter(|i| !has_err(&t) && self.implements(&t, *i)).collect();
        let member = |i: usize| ifs.list[i].members.iter().find(|m| m.f.name == base);
        if fit.iter().any(|&i| member(i).is_some_and(|m| m.f.params.len() == args.len())) {
            fit.retain(|&i| member(i).is_some_and(|m| m.f.params.len() == args.len()));
        }
        let i = match self.ipicked.get(&nsp.s) {
            Some(&i) if fit.contains(&i) => i,
            _ if fit.len() > 1 => {
                let names: Vec<String> = fit.iter().map(|&i| self.iface_name(i)).collect();
                let (list, one, tn) = (names.join(" and "), &names[0], self.name(&t));
                let how = match &t {
                    Ty::Param(..) => format!("call it in a function with one of them: fn f[T: {one}](x: T)"),
                    // a value of the interface does not have every function of it
                    _ if member(fit[0]).is_some_and(|m| m.dispatch.is_none()) => format!("call it in a function with one of them: fn f[T: {one}](x: T)"),
                    _ => format!("say which with a value of the interface: let x: {one} = ..."),
                };
                self.err("FDG0016", nsp, format!("{tn} has a function `{n}` of {list}; {how}"));
                args[1..].iter_mut().for_each(|a| self.expr(a, None));
                return Ty::Err;
            }
            _ => fit.first().copied().unwrap_or(is[0]),
        };
        if matches!(t, Ty::Param(..)) && fit.contains(&i) {
            self.ipicked.insert(nsp.s, i);
        }
        let m = ifs.list[i].members.iter().position(|m| m.f.name == base).unwrap();
        let mem = &ifs.list[i].members[m].f;
        let iname = self.iface_name(i);
        if args.len() != mem.params.len() {
            self.err("FDG0006", sp, format!("`{n}` of {iname} takes {} argument(s), got {}", mem.params.len(), args.len()));
            args.iter_mut().skip(1).for_each(|a| self.expr(a, None));
            return Ty::Err;
        }
        let rest = |c: &mut Self, args: &mut [Expr], ps: &[Ty]| {
            for k in 1..args.len() {
                match ps.get(k) {
                    Some(t) => c.want(&mut args[k], t, &format!("argument {} of `{n}`", k + 1)),
                    // the function of the impl has too few, which is an error at the impl
                    None => c.expr(&mut args[k], None),
                };
            }
        };
        if has_err(&t) {
            args[1..].iter_mut().for_each(|a| self.expr(a, None));
            return Ty::Err;
        }
        if let Ty::Param(pi, _) = t {
            if self.implements(&t, i) {
                let (ps, ret) = self.member_sig(i, m, &t);
                rest(self, args, &ps);
                return ret;
            }
            let want = TParam { name: String::new(), sp, cons: vec![(iname.clone(), sp)], ifs: vec![i] };
            let (at, text) = self.add_cons(pi, &want);
            let pn = self.tps[pi].name.clone();
            let d = Diag::new("FDG0016", args[0].sp, format!("`{n}` needs `{pn}` to implement {iname}; add the constraint: {pn}{text}"));
            self.errs.push(d.fix(at, at, text));
            args[1..].iter_mut().for_each(|a| self.expr(a, None));
            return Ty::Err;
        }
        let Some(slots) = ifs.table.iter().find(|x| x.0 == i && x.1 == t).map(|x| &x.2) else {
            let tn = self.name(&t);
            self.err("FDG0016", args[0].sp, format!("{tn} does not implement {iname}, so `{n}` cannot take it; add `impl {iname} for {tn} {{ ... }}`"));
            args[1..].iter_mut().for_each(|a| self.expr(a, None));
            return Ty::Err;
        };
        match &slots[m] {
            Slot::Fn(j) => {
                *callee = Callee::User(*j);
                let (ps, ret) = ifs.sigs[*j].clone();
                rest(self, args, &ps);
                ret
            }
            Slot::Gen(g) => {
                let a0sp = args[0].sp;
                let a0 = std::mem::replace(&mut args[0], made(EK::Known, a0sp, t.clone()));
                let gname = self.gen.funcs[*g].1.name.clone();
                let (j, ty) = self.generic_call(*g, &gname, nsp, args, None, sp, hint);
                args[0] = a0;
                if let Some(j) = j {
                    *callee = Callee::User(j);
                }
                ty
            }
            Slot::Op | Slot::No(_) => {
                if let Slot::No(why) = &slots[m] {
                    if !why.is_empty() {
                        self.err("FDG0016", sp, why.clone());
                    }
                }
                args[1..].iter_mut().for_each(|a| self.expr(a, None));
                Ty::Err
            }
        }
    }

    /// Is `n(args)` a call of the built-in `n`, although interfaces have a function of that name? It is for a first
    /// argument that no impl can give one, such as an array, or whose type implements none of them.
    pub(super) fn keeps_builtin(&mut self, is: &[usize], n: &str, args: &[Expr]) -> bool {
        if n.contains('.') || !BUILTINS.iter().any(|b| b.0 == n) || self.funcs.get(n).is_some() || self.gfuncs.get(n).is_some() {
            return false;
        }
        let Some(a) = args.first() else { return true };
        // checked as a copy, as the built-in may want to check it in its own way
        let (ne, nw, nl) = (self.errs.len(), self.warns.len(), self.locals.len());
        let mut a = a.clone();
        self.expr(&mut a, None);
        self.errs.truncate(ne);
        self.warns.truncate(nw);
        self.locals.truncate(nl);
        self.ranges.truncate(nl);
        let t = a.ty.val();
        !has_err(&t) && !matches!(t, Ty::Struct(_) | Ty::Param(..)) && !is.iter().any(|&i| self.implements(&t, i))
    }

    /// The operators of name `n` with `k` parameters for these types: of the interfaces of type parameters, and
    /// of the program. Each: parameter types, result, function (none for one of an interface).
    fn op_cands(&mut self, n: &str, k: usize, tys: &[Ty]) -> Vec<(Vec<Ty>, Ty, Option<usize>)> {
        let base = match n {
            "!=" => "==",
            ">" | "<=" | ">=" => "<",
            _ => n,
        };
        let mut out = vec![];
        for t in tys {
            let Ty::Param(p, _) = t else { continue };
            let list = self.tps.get(*p).map_or(vec![], |p| p.ifs.clone());
            for i in list {
                let ms: Vec<usize> = (0..self.ifs.list[i].members.len()).filter(|m| self.ifs.list[i].members[*m].f.name == base && self.ifs.list[i].members[*m].f.params.len() == k).collect();
                for m in ms {
                    let (ps, ret) = self.member_sig(i, m, t);
                    out.push((ps, if base != n { Ty::Bool } else { ret }, None));
                }
            }
        }
        for o in self.ifs.ops.iter().filter(|o| o.0 == n && o.1.len() == k && o.1.iter().zip(tys).any(|(p, t)| p == t)) {
            out.push((o.1.clone(), o.3.clone(), Some(o.2)));
        }
        out
    }
    /// Can `e` be passed as a `t`, perhaps after widening?
    fn fits_op(e: &Expr, t: &Ty) -> bool {
        e.ty.val() == *t || e.ty.widens(t) || *t == Ty::F32 && e.ty == Ty::Float && matches!(e.k, EK::Float(_) | EK::Neg(_))
    }
    fn pass_op(&mut self, e: &mut Expr, t: &Ty) {
        if e.ty.widens(t) {
            self.widen(e, t);
        } else if *t == Ty::F32 && e.ty == Ty::Float {
            self.to_f32(e);
        }
    }
    /// `l op r` where a side is a struct, an enum or a type parameter with an interface: the operator function,
    /// noted in `op_call`. None if there is no such operator at all, so the usual rules apply.
    pub(super) fn user_bin(&mut self, op: Op, l: &mut Expr, r: &mut Expr, sp: Span) -> Option<Ty> {
        let (lt, rt) = (l.ty.val(), r.ty.val());
        let user = |c: &Self, t: &Ty| c.user_ty(t) || matches!(t, Ty::Param(..));
        if !(user(self, &lt) || user(self, &rt)) || matches!(op, Op::And | Op::Or) {
            return None;
        }
        let n = op_name(op);
        let cands = self.op_cands(n, 2, &[lt.clone(), rt.clone()]);
        if cands.is_empty() {
            return None;
        }
        for (ps, ret, j) in &cands {
            if Self::fits_op(l, &ps[0]) && Self::fits_op(r, &ps[1]) {
                self.pass_op(l, &ps[0]);
                self.pass_op(r, &ps[1]);
                if let Some(j) = j {
                    self.op_call = Some((n.into(), *j));
                }
                return Some(ret.clone());
            }
        }
        let list: Vec<String> = cands.iter().map(|c| format!("({}, {})", self.name(&c.0[0]), self.name(&c.0[1]))).collect();
        let m = format!("there is no operator `{n}` for {} and {}; there is `{n}` for {}", self.name(&lt), self.name(&rt), list.join(", "));
        self.err("FDG0006", sp, m);
        Some(if op.is_cmp() { Ty::Bool } else { Ty::Err })
    }
    /// Unary `-x` or `~x` of a struct, enum or type parameter with an interface.
    pub(super) fn user_un(&mut self, n: &str, x: &Expr) -> Option<Ty> {
        let t = x.ty.val();
        if !(self.user_ty(&t) || matches!(t, Ty::Param(..))) {
            return None;
        }
        let cands = self.op_cands(n, 1, std::slice::from_ref(&t));
        let (_, ret, j) = cands.into_iter().find(|c| c.0[0] == t)?;
        if let Some(j) = j {
            self.op_call = Some((n.into(), j));
        }
        Some(ret)
    }
    /// `a[i]` of a struct or enum: the function `[]`.
    pub(super) fn user_index(&mut self, a: &Expr, i: &mut Expr) -> Option<Ty> {
        let t = a.ty.val();
        if !self.user_ty(&t) {
            return None;
        }
        let cands: Vec<(Vec<Ty>, Ty, usize)> = self.ifs.ops.iter().filter(|o| o.0 == "[]" && o.1[0] == t).map(|o| (o.1.clone(), o.3.clone(), o.2)).collect();
        if cands.is_empty() {
            return None;
        }
        self.expr(i, Some(&cands[0].0[1]));
        if has_err(&i.ty) {
            return Some(cands[0].1.clone());
        }
        for (ps, ret, j) in &cands {
            if Self::fits_op(i, &ps[1]) {
                self.pass_op(i, &ps[1]);
                self.op_call = Some(("[]".into(), *j));
                return Some(ret.clone());
            }
        }
        let list: Vec<String> = cands.iter().map(|c| self.name(&c.0[1])).collect();
        self.err("FDG0006", i.sp, format!("the index of {} is {}, found {}", self.name(&t), list.join(" or "), self.name(&i.ty)));
        Some(Ty::Err)
    }
    /// `g[i] = x` and `g[i] += x` of a struct or enum with `[]=`: the call that the statement becomes.
    pub(super) fn index_store(&mut self, l: &mut Expr, op: Option<Op>, r: &mut Expr, sp: Span) -> Option<SK> {
        let EK::Index(a, i) = &mut l.k else { return None };
        let t = self.peek(a).filter(|t| self.user_ty(t))?;
        if !self.ifs.ops.iter().any(|o| o.0 == "[]=" && o.1[0] == t) {
            if let Some(o) = self.ifs.ops.iter().find(|o| o.0 == "[]" && o.1[0] == t) {
                let m = format!("{} has `[]` to read items but no `[]=` to store them: fn []=(a: {}, i: {}, x: {})", self.name(&t), self.name(&t), self.name(&o.1[1]), self.name(&o.3));
                self.err("FDG0006", l.sp, m);
                self.expr(r, None);
                return Some(SK::Expr(made(EK::Known, sp, Ty::Void)));
            }
            return None;
        }
        self.expr(a, None);
        let cands: Vec<(Vec<Ty>, usize)> = self.ifs.ops.iter().filter(|o| o.0 == "[]=" && o.1[0] == t).map(|o| (o.1.clone(), o.2)).collect();
        self.expr(i, Some(&cands[0].0[1]));
        let Some((ps, j)) = cands.iter().find(|c| Self::fits_op(i, &c.0[1])).cloned() else {
            let list: Vec<String> = cands.iter().map(|c| self.name(&c.0[1])).collect();
            self.err("FDG0006", i.sp, format!("the index of {} is {}, found {}", self.name(&t), list.join(" or "), self.name(&i.ty)));
            self.expr(r, None);
            return Some(SK::Expr(made(EK::Known, sp, Ty::Void)));
        };
        self.pass_op(i, &ps[1]);
        let (a, i) = (std::mem::replace(&mut **a, made(EK::Known, sp, Ty::Err)), std::mem::replace(&mut **i, made(EK::Known, sp, Ty::Err)));
        let mut val = std::mem::replace(r, made(EK::Known, sp, Ty::Err));
        if let Some(op) = op {
            let get = self.ifs.ops.iter().find(|o| o.0 == "[]" && o.1 == ps[..2]).map(|o| (o.2, o.3.clone()));
            let Some((jg, gt)) = get else {
                self.err("FDG0005", sp, format!("`{}=` needs `[]` of ({}, {}) too, to read the item", op_name(op), self.name(&ps[0]), self.name(&ps[1])));
                return Some(SK::Expr(made(EK::Known, sp, Ty::Void)));
            };
            if !a.is_simple() || !i.is_simple() {
                self.err("FDG0006", sp, format!("write `x[i] = x[i] {} v` with a variable for the index: here a call would run twice", op_name(op)));
            }
            let read = made(EK::Call("[]".into(), sp, vec![a.clone(), i.clone()], Callee::User(jg)), sp, gt.clone());
            let mut b = made(EK::Bin(op, Box::new(made(EK::Known, sp, gt)), Box::new(val)), sp, Ty::Err);
            self.expr(&mut b, None);
            put_known(&mut b, &mut Some(read));
            self.same(&mut b, &ps[2], "the stored value");
            val = b;
        } else {
            self.want(&mut val, &ps[2], "the stored value");
        }
        Some(SK::Expr(made(EK::Call("[]=".into(), sp, vec![a, i, val], Callee::User(j)), sp, Ty::Void)))
    }
    /// `x op= v` where x is a struct or enum: `x = x op v`. Gives the new value, or None if this is not one.
    pub(super) fn compound(&mut self, l: &Expr, op: Op, r: &mut Expr) -> Option<Expr> {
        if !self.user_ty(&l.ty.val()) && !matches!(l.ty, Ty::Param(..)) {
            return None;
        }
        if !l.is_simple() {
            self.err("FDG0006", l.sp, format!("write `x = x {} v` here: the left side has a call, which would run twice", op_name(op)));
        }
        let sp = r.sp;
        let val = std::mem::replace(r, made(EK::Known, sp, Ty::Err));
        let mut b = made(EK::Bin(op, Box::new(made(EK::Known, l.sp, l.ty.clone())), Box::new(val)), sp, Ty::Err);
        self.expr(&mut b, None);
        let mut x = l.clone();
        x.sp = l.sp;
        put_known(&mut b, &mut Some(x));
        Some(b)
    }
    /// A value of type `have` where the interface `want` is wanted: its enum and variant.
    pub(super) fn iface_variant(&self, want: &Ty, have: &Ty) -> Option<(usize, usize)> {
        let Ty::Enum(en, 0) = want else { return None };
        let i = self.ifs.list.iter().position(|f| f.en == Some(*en))?;
        // in a generic function, whose instances have a type and so a variant each
        if matches!(have, Ty::Param(..)) {
            return self.implements(have, i).then_some((*en, 0));
        }
        let v = self.ifs.table.iter().find(|x| x.0 == i && x.1 == have.val())?.3;
        Some((*en, v))
    }
}
