//! Generic functions and structs (spec/generics.md). Each list of type arguments gets an instance: a copy of the
//! function or struct with real types, checked and compiled like any other, so backends never see a type
//! parameter. Type arguments are found from the arguments of a call; constraints are a fixed set (ast::CONS).
use super::*;

/// The generic functions and structs as written.
pub struct Generics {
    pub funcs: Vec<(Vec<TParam>, Func)>,
    pub structs: Vec<(Vec<TParam>, Struct)>,
}

/// An instance of a generic function or struct.
#[derive(Clone)]
pub struct Inst {
    /// the generic one, and the type arguments
    pub t: usize,
    pub args: Vec<Ty>,
    /// number in Prog::funcs or Prog::structs
    pub idx: usize,
    /// of a function: parameter and result types
    pub ps: Vec<Ty>,
    pub ret: Ty,
    /// how many instances led to this one
    pub depth: usize,
}

/// More instances inside each other than this is a generic that calls itself with ever larger types.
const DEEP: usize = 40;
/// So is a generic whose types have names with more letters than this: `f(Pair { a: x, b: x })` doubles them each time.
const LONG: usize = 1000000;
/// With more instances than this the last one made is checked next, and not the first: a generic that makes several more
/// each time has 2^40 of them before the first one is DEEP. In that order a generic that ends can be DEEP too, by a longer
/// way than the first one: it is an error only when its types have longer names than those of the first MANY.
const MANY: usize = 2000;
const LARGER: &str = " with ever larger types";

/// Type names for a message, not more than fits a line.
fn cut(s: String) -> String {
    match s.char_indices().nth(200) {
        Some((i, _)) => format!("{}...", &s[..i]),
        None => s,
    }
}

/// Constraints of a type parameter, as bits.
fn bits(p: &TParam) -> u8 {
    p.cons.iter().filter_map(|c| CONS.iter().find(|x| x.0 == c.0)).fold(0, |b, x| b | x.1)
}
/// Does `t` have the constraints `b`?
pub fn satisfies(t: &Ty, b: u8) -> bool {
    let t = t.val();
    if let Ty::Param(_, c) = t {
        return c & b == b;
    }
    let num = t.is_integer() || t.is_float();
    t == Ty::Err
        || (b & EQ == 0 || num || matches!(t, Ty::Bool | Ty::Str | Ty::Enum(_, 1..)))
            && (b & ORD == 0 || num || t == Ty::Str)
            && (b & NUM == 0 || num)
            && (b & KEY == 0 || matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Str | Ty::Enum(_, 1..)))
}
/// Does the type `te` use one of the type parameters?
fn mentions(te: &TyEx, tps: &[TParam]) -> bool {
    match te {
        TyEx::Name(n, _) => tps.iter().any(|p| p.name == *n),
        TyEx::Arr(x) | TyEx::Opt(x, _) => mentions(x, tps),
        TyEx::Map(k, _, v) => mentions(k, tps) || mentions(v, tps),
        TyEx::Res(v, e, _) => v.iter().chain(e.iter()).any(|x| mentions(x, tps)),
        TyEx::Fn(ps, r) => ps.iter().chain(r.iter().map(|r| &**r)).any(|x| mentions(x, tps)),
        TyEx::Gen(_, _, a) => a.iter().any(|x| mentions(x, tps)),
    }
}
/// Is the type parameter `n` the error of a `T!E` in `te`?
fn fails_with(te: &TyEx, n: &str) -> bool {
    match te {
        TyEx::Name(..) => false,
        TyEx::Arr(x) | TyEx::Opt(x, _) => fails_with(x, n),
        TyEx::Map(k, _, v) => fails_with(k, n) || fails_with(v, n),
        TyEx::Res(v, e, _) => matches!(e.as_deref(), Some(TyEx::Name(m, _)) if m == n) || v.iter().any(|x| fails_with(x, n)),
        TyEx::Fn(ps, r) => ps.iter().chain(r.iter().map(|r| &**r)).any(|x| fails_with(x, n)),
        TyEx::Gen(_, _, a) => a.iter().any(|x| fails_with(x, n)),
    }
}
/// Are all type parameters that `te` uses known?
fn known(te: &TyEx, tps: &[TParam], b: &[Option<Ty>]) -> bool {
    tps.iter().zip(b).all(|(p, b)| b.is_some() || !mentions(te, std::slice::from_ref(p)))
}
/// An argument whose type depends on where it goes, so it is checked after the others: a number, `[]`, `{}`,
/// `none` or an inline function.
fn flexible(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Huge(_) | EK::Array(_) | EK::Map(_) | EK::Fun(..) => true,
        EK::Neg(x) => matches!(x.k, EK::Int(_)),
        EK::Var(n, _) => NONES.contains(&n.as_str()),
        _ => false,
    }
}
/// Take `ty` as the type of a type parameter, which may already have one from another argument.
fn bind(slot: &mut Option<Ty>, ty: &Ty) {
    if has_err(ty) || *ty == Ty::Void {
        return;
    }
    match slot {
        None => *slot = Some(ty.clone()),
        // an int beside a long makes it a long; an int beside a [u8] makes it a u8
        Some(old) if old.widens(ty) || ty.small() && ty.val() == *old => *slot = Some(ty.clone()),
        _ => {}
    }
}

/// Is all known that the check of an argument that waited needs? An inline function needs its parameters only.
fn ready(a: &Expr, te: &TyEx, tps: &[TParam], b: &[Option<Ty>]) -> bool {
    match te {
        TyEx::Fn(ps, _) if matches!(a.k, EK::Fun(..)) => ps.iter().all(|x| known(x, tps, b)),
        _ => known(te, tps, b),
    }
}

impl<'a> Checker<'a> {
    /// An argument that tells nothing about its type and needs to be told: `[]`, `{}`, `none`, or an array or map
    /// whose first value is one of them.
    fn waits(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Array(v) => v.first().is_none_or(|x| self.waits(x)),
            EK::Map(v) => v.first().is_none_or(|x| self.waits(&x.1)),
            EK::Var(n, _) => is_none(e) && !self.is_local(n) && !self.consts.contains_key(n) && !self.variants.contains_key(n),
            _ => false,
        }
    }
    /// Names of the generic functions and structs, before anything else is checked.
    pub(super) fn declare_generics(&mut self) {
        let g = self.gen.clone();
        for (i, (tps, f)) in g.funcs.iter().enumerate() {
            self.define(&f.name, f.sp);
            if self.gfuncs.insert(f.name.clone(), i).is_some() {
                self.err("FDG0004", f.sp, format!("function `{}` is already defined", f.name));
            }
            self.no_shadow(tps);
        }
        for (i, (tps, s)) in g.structs.iter().enumerate() {
            self.define(&s.name, s.sp);
            if is_type(&s.name) || self.snames.contains_key(&s.name) || self.gstructs.insert(s.name.clone(), i).is_some() {
                self.err("FDG0004", s.sp, format!("type `{}` is already defined", s.name));
            }
            self.no_shadow(tps);
        }
    }
    /// A type parameter must not have the name of a type, and its constraints must exist.
    fn no_shadow(&mut self, tps: &[TParam]) {
        for p in tps {
            if is_type(&p.name) {
                self.err("FDG0004", p.sp, format!("`{}` is a type; name type parameters T, U, K, V", p.name));
            }
            for (c, sp) in &p.cons {
                if CONS.iter().any(|x| x.0 == c) || super::iface::find(self.files, &self.ifs.list, self.at, c).is_some() {
                    continue;
                }
                let all: Vec<String> = CONS.iter().map(|x| format!("{} ({})", x.0, x.2)).collect();
                let mut d = Diag::new("FDG0005", *sp, format!("unknown constraint `{c}`; there are {}, and the interfaces of the program", all.join(", ")));
                let low = c.to_lowercase();
                if let Some(x) = nearest(&low, CONS.iter().map(|x| x.0)).filter(|x| misspelt(&low, x)) {
                    d = d.fix(sp.s, sp.e, x);
                }
                self.errs.push(d);
            }
        }
    }

    /// Run `f` in the file `home` with the type parameters `env`.
    pub(super) fn within<R>(&mut self, home: usize, env: Vec<(String, Ty)>, f: impl FnOnce(&mut Self) -> R) -> R {
        let (at, old) = (self.at, std::mem::replace(&mut self.tenv, env));
        self.enter_file(home);
        let r = f(self);
        self.tenv = old;
        self.enter_file(at);
        r
    }
    fn env(tps: &[TParam], args: &[Ty]) -> Vec<(String, Ty)> {
        tps.iter().map(|p| p.name.clone()).zip(args.iter().cloned()).collect()
    }
    /// The type parameters that make `te` the type `ty`, as far as it tells; in the file `home`.
    fn unify(&mut self, home: usize, te: &TyEx, ty: &Ty, tps: &[TParam], b: &mut [Option<Ty>]) {
        let at = self.at;
        self.enter_file(home);
        self.unify_in(te, ty, tps, b);
        self.enter_file(at);
    }
    fn unify_in(&self, te: &TyEx, ty: &Ty, tps: &[TParam], b: &mut [Option<Ty>]) {
        match te {
            TyEx::Name(n, _) => {
                if let Some(k) = tps.iter().position(|p| p.name == *n) {
                    bind(&mut b[k], ty);
                }
            }
            TyEx::Arr(x) => {
                if let Ty::Arr(y) = ty {
                    self.unify_in(x, y, tps, b);
                }
            }
            TyEx::Map(k, _, v) => {
                if let Ty::Map(x, y) = ty {
                    self.unify_in(k, x, tps, b);
                    self.unify_in(v, y, tps, b);
                }
            }
            TyEx::Opt(x, _) => match self.wrap_of(ty) {
                Some((_, w)) if w.err.is_none() => self.unify_in(x, &w.val, tps, b),
                Some(_) => {}
                None => self.unify_in(x, ty, tps, b), // a T becomes a T?
            },
            TyEx::Res(v, e, _) => match self.wrap_of(ty) {
                Some((_, w)) if w.err.is_some() => {
                    if let Some(v) = v {
                        self.unify_in(v, &w.val, tps, b);
                    }
                    if let (Some(e), Some(et)) = (e, &w.err) {
                        self.unify_in(e, et, tps, b);
                    }
                }
                Some(_) => {}
                None => {
                    if let Some(v) = v {
                        self.unify_in(v, ty, tps, b);
                    }
                }
            },
            TyEx::Fn(ps, r) => {
                if let Ty::Fn(qs, s) = ty {
                    ps.iter().zip(qs).for_each(|(p, q)| self.unify_in(p, q, tps, b));
                    if let Some(r) = r {
                        self.unify_in(r, s, tps, b);
                    }
                }
            }
            TyEx::Gen(n, _, args) if handle_kind(n).is_some() && !self.gstructs.contains_key(n) => {
                if let (Ty::Handle(k, x), [a]) = (ty, &args[..]) {
                    if Some(*k) == handle_kind(n) {
                        self.unify_in(a, x, tps, b);
                    }
                }
            }
            TyEx::Gen(n, _, args) => {
                if let Ty::Struct(i) = ty {
                    if let Some(si) = self.sinst.iter().find(|x| x.idx == *i) {
                        if self.gstructs.get(n) == Some(&si.t) {
                            args.iter().zip(&si.args).for_each(|(a, t)| self.unify_in(a, t, tps, b));
                        }
                    }
                }
            }
        }
    }
    /// Type arguments to show in an error: those that are known, and for the others an int, or a str for the error
    /// of a `T!E`. `tes`: the types that use them.
    fn example<'t>(&self, tps: &[TParam], b: &[Option<Ty>], tes: impl Iterator<Item = &'t TyEx>) -> Vec<String> {
        let tes: Vec<&TyEx> = tes.collect();
        let other = |p: &TParam| if tes.iter().any(|t| fails_with(t, &p.name)) { "str" } else { "int" };
        tps.iter().zip(b).map(|(p, t)| t.as_ref().map_or(other(p).to_string(), |t| self.name(t))).collect()
    }
    /// The type `te` of the generic one in `home`, with what is known of its type parameters.
    fn bound_ty(&mut self, home: usize, tps: &[TParam], b: &[Option<Ty>], te: &TyEx) -> Ty {
        let env = tps.iter().zip(b).filter_map(|(p, t)| Some((p.name.clone(), t.clone()?))).collect();
        self.within(home, env, |c| c.ty(te))
    }
    /// Report a type argument without the constraints of its parameter.
    fn fits(&mut self, tps: &[TParam], args: &[Ty], n: &str, sp: Span) -> bool {
        for (p, t) in tps.iter().zip(args) {
            let b = bits(p);
            if !satisfies(t, b) {
                let want: Vec<String> = p.cons.iter().filter_map(|c| CONS.iter().find(|x| x.0 == c.0)).map(|x| format!("{} ({})", x.0, x.2)).collect();
                let mut m = format!("`{}` of `{n}` must be {}; {} is not", p.name, want.join(" and "), self.name(t));
                if let Ty::Param(i, _) = t {
                    m += &format!("; add the constraint: {}", self.add_cons(*i, p).1);
                }
                let mut d = Diag::new("FDG0016", sp, m);
                if let Ty::Param(i, _) = t {
                    let (at, text) = self.add_cons(*i, p);
                    d = d.fix(at, at, text);
                }
                self.errs.push(d);
                return false;
            }
            for &i in &p.ifs {
                if !self.implements(t, i) {
                    let iname = self.iface_name(i);
                    let mut m = format!("`{}` of `{n}` must implement {iname}; {} does not", p.name, self.name(t));
                    let mut d = Diag::new("FDG0016", sp, String::new());
                    if let Ty::Param(k, _) = t {
                        let want = TParam { ifs: vec![i], cons: vec![(iname.clone(), sp)], ..TParam::default() };
                        let (at, text) = self.add_cons(*k, &want);
                        m += &format!("; add the constraint: {}", text.trim_start_matches([':', ' ']));
                        d = d.fix(at, at, text);
                    } else {
                        m += &format!(": add impl {iname} for {} {{ ... }}", self.name(t));
                    }
                    d.msg = m;
                    self.errs.push(d);
                    return false;
                }
            }
        }
        true
    }
    /// Report a type argument that is the error of a `T!E` in one of `tes` but no enum or str.
    fn errors_fit<'t>(&mut self, tps: &[TParam], args: &[Ty], tes: impl Iterator<Item = &'t TyEx>, n: &str, sp: Span) -> bool {
        let tes: Vec<&TyEx> = tes.collect();
        for (p, t) in tps.iter().zip(args) {
            let ok = matches!(t, Ty::Enum(..) | Ty::Str | Ty::Param(..) | Ty::Err) && self.wrap_of(t).is_none();
            if !ok && tes.iter().any(|te| fails_with(te, &p.name)) {
                let m = format!("`{}` of `{n}` is the error of a `T!{0}`, so it must be an enum or str; {} is not", p.name, self.name(t));
                self.err("FDG0016", sp, m);
                return false;
            }
        }
        true
    }
    /// Where and what to write so that the type parameter `i` of the function being checked gets the constraints
    /// of `want`.
    pub(super) fn add_cons(&self, i: usize, want: &TParam) -> (usize, String) {
        let p = &self.tps[i];
        let new: Vec<&str> = want.cons.iter().map(|c| c.0.as_str()).filter(|c| !p.cons.iter().any(|x| x.0 == *c)).collect();
        match p.cons.last() {
            None => (p.sp.e, format!(": {}", new.join(" + "))),
            Some((_, sp)) => (sp.e, format!(" + {}", new.join(" + "))),
        }
    }
    /// In a generic function checked for itself: does the type parameter `t` have the constraint `c`?
    /// `what` is the operation that needs it.
    pub(super) fn need(&mut self, t: &Ty, c: &str, what: &str, sp: Span) -> bool {
        let Ty::Param(i, have) = *t else { return true };
        let (_, b, desc) = *CONS.iter().find(|x| x.0 == c).unwrap();
        if have & b == b {
            return true;
        }
        let want = TParam { name: String::new(), sp, cons: vec![(c.into(), sp)], ifs: vec![] };
        let (at, text) = self.add_cons(i, &want);
        let p = &self.tps[i];
        let m = format!("{what} needs `{}` to be {c} ({desc}); add the constraint: {}{}", p.name, p.name, if p.cons.is_empty() { text.clone() } else { format!(": ... {}", text.trim_start()) });
        self.errs.push(Diag::new("FDG0016", sp, m).fix(at, at, text));
        false
    }

    /// The instance of the generic function `t` for these types, made if it is new.
    fn inst_func(&mut self, t: usize, args: Vec<Ty>, sp: Span) -> Option<Inst> {
        if let Some(i) = self.finst.iter().find(|i| i.t == t && i.args == args) {
            return Some(i.clone());
        }
        let g = self.gen.clone();
        let (tps, f) = &g.funcs[t];
        let name = args.iter().map(|t| self.name(t)).collect::<Vec<_>>().join(", ");
        let many = self.finst.len() > MANY;
        if !many {
            self.longest = self.longest.max(name.len().min(1000));
        }
        if self.depth >= DEEP && (!many || name.len() > self.longest) || name.len() > LONG {
            self.err("FDG0016", sp, format!("`{}` calls itself{LARGER}, here {}[{}]; generics are made for each type, so this never ends", f.name, f.name, cut(name)));
            return None;
        }
        let home = self.files.at(f.sp.s);
        let n = self.errs.len();
        let (ps, ret) = self.within(home, Self::env(tps, &args), |c| (f.params.iter().map(|p| c.ty(&p.2)).collect::<Vec<_>>(), f.ret.as_ref().map_or(Ty::Void, |r| c.ty(r))));
        if self.errs.len() > n {
            // such as a T? for a T that is already a T?: show it at the call
            let shown: Vec<String> = args.iter().map(|t| self.name(t)).collect();
            for d in &mut self.errs[n..] {
                d.span = sp;
                d.fix = None;
                d.msg += &format!(", in the types of {}[{}]", f.name, cut(shown.join(", ")));
            }
            return None;
        }
        let inst = Inst { t, args, idx: self.nfuncs + self.finst.len(), ps, ret, depth: self.depth + 1 };
        self.finst.push(inst.clone());
        Some(inst)
    }
    /// The instance of the generic struct `t` for these types.
    fn inst_struct(&mut self, t: usize, args: Vec<Ty>, sp: Span) -> Ty {
        if let Some(i) = self.sinst.iter().find(|i| i.t == t && i.args == args) {
            return Ty::Struct(i.idx);
        }
        let g = self.gen.clone();
        let (tps, s) = &g.structs[t];
        let shown = args.iter().map(|t| self.name(t)).collect::<Vec<_>>().join(", ");
        if self.sdepth > 0 && self.errs.iter().any(|d| d.msg.contains(LARGER)) {
            return Ty::Err; // the first one says it
        }
        if self.sdepth >= DEEP || shown.len() > LONG {
            self.err("FDG0016", sp, format!("struct `{}` holds itself{LARGER}; generics are made for each type, so this never ends", s.name));
            return Ty::Err;
        }
        let home = self.files.at(s.sp.s);
        let idx = self.structs.len();
        self.structs.push((format!("{}[{shown}]", s.name), vec![], s.by_value));
        self.homes.0.push(home);
        self.sinst.push(Inst { t, args: args.clone(), idx, ps: vec![], ret: Ty::Void, depth: 0 });
        self.sdepth += 1;
        let fields: Vec<(String, Ty)> = self.within(home, Self::env(tps, &args), |c| s.fields.iter().map(|(n, _, te)| (n.clone(), c.stored(te))).collect());
        self.sdepth -= 1;
        if s.by_value {
            let name = self.structs[idx].0.clone();
            self.value_fields(&name, &fields, &vec![sp; fields.len()]);
        }
        self.structs[idx].1 = fields;
        if s.by_value && !self.errs.iter().any(|d| d.msg.contains(LARGER)) {
            self.value_ends(idx, &[sp]);
        }
        Ty::Struct(idx)
    }

    /// The type `Pair[int, str]`.
    pub(super) fn generic_type(&mut self, n: &str, sp: Span, args: &[TyEx]) -> Ty {
        let tys: Vec<Ty> = args.iter().map(|t| self.stored(t)).collect();
        if let Some(k) = handle_kind(n).filter(|_| !self.gstructs.contains_key(n)) {
            // task[T], chan[T], mutex[T]: spec/concurrency.md
            if tys.len() != 1 || matches!(k, ATOMIC | ATOMICS | GRAPH) {
                self.err("FDG0016", sp, format!("`{n}` takes one type: {n}[int]"));
                return Ty::Err;
            }
            if tys.iter().any(has_err) {
                return Ty::Err;
            }
            if k == SHARED_PTR && !matches!(tys[0], Ty::Struct(i) if self.shared_tags.contains(&i)) {
                self.err("FDG0012", sp, "`shared_ptr[Tag]` needs an empty tag struct from a file with `link \"library\" threadsafe`");
                return Ty::Err;
            }
            if tys[0] == Ty::Ptr {
                self.err("FDG0012", sp, "a ptr cannot go to another thread");
                return Ty::Err;
            }
            return Ty::Handle(k, Box::new(tys[0].val()));
        }
        let Some(&t) = self.gstructs.get(n) else {
            let mut d = Diag::new("FDG0005", sp, format!("unknown generic struct `{n}`"));
            let other = self.files.all[self.at].uses.iter().map(|u| format!("{}.{n}", u.name)).find(|m| self.gstructs.contains_key(m));
            if let Some(m) = other {
                d = Diag::new("FDG0005", sp, format!("`{n}` is `{m}`")).fix(sp.s, sp.s + n.len(), m);
            } else if self.snames.contains_key(n) || self.enames.contains_key(n) {
                d = Diag::new("FDG0016", sp, format!("`{n}` has no type parameters; write `{n}`")).fix(sp.s, sp.e, n);
            } else if let Some(x) = nearest(n, self.gstructs.keys().map(|s| s.as_str())) {
                d.msg += &format!("; did you mean `{x}`?");
                if misspelt(n, &x) {
                    d = d.fix(sp.s, sp.s + n.len(), x);
                }
            }
            self.errs.push(d);
            return Ty::Err;
        };
        self.used(n, sp);
        let g = self.gen.clone();
        let tps = &g.structs[t].0;
        if tys.len() != tps.len() {
            self.err("FDG0016", sp, format!("`{n}` takes {} type argument(s): {n}{}, got {}", tps.len(), crate::parser::show_params(tps), tys.len()));
            return Ty::Err;
        }
        if tys.iter().any(has_err) || !self.fits(tps, &tys, n, sp) || !self.errors_fit(tps, &tys, g.structs[t].1.fields.iter().map(|f| &f.2), n, sp) {
            return Ty::Err;
        }
        self.inst_struct(t, tys, sp)
    }

    /// A call of the generic function `t`, with the type arguments as written, if they are. Gives the instance
    /// and the result type.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn generic_call(&mut self, t: usize, n: &str, nsp: Span, args: &mut [Expr], explicit: Option<Vec<TyEx>>, sp: Span, hint: Option<&Ty>) -> (Option<usize>, Ty) {
        let g = self.gen.clone();
        let (tps, f) = &g.funcs[t];
        let home = self.files.at(f.sp.s);
        self.used(n, nsp);
        let fail = |c: &mut Self, args: &mut [Expr]| {
            args.iter_mut().filter(|a| a.ty == Ty::Err && !matches!(a.k, EK::Known)).for_each(|a| c.expr(a, None));
            (None, Ty::Err)
        };
        if f.params.len() != args.len() {
            let sig: Vec<String> = f.params.iter().map(|p| crate::parser::show_ty(&p.2)).collect();
            self.err("FDG0006", sp, format!("{n}({}) takes {} argument(s), got {}", sig.join(", "), f.params.len(), args.len()));
            return fail(self, args);
        }
        let mut b: Vec<Option<Ty>> = vec![None; tps.len()];
        let mut done = vec![false; args.len()];
        let mut unknown = false;
        if let Some(x) = explicit {
            if x.len() != tps.len() {
                self.err("FDG0016", nsp, format!("`{n}` takes {} type argument(s): {n}{}, got {}", tps.len(), crate::parser::show_params(tps), x.len()));
                return fail(self, args);
            }
            for (k, te) in x.iter().enumerate() {
                b[k] = Some(self.stored(te));
            }
            let tys: Vec<Ty> = b.iter().flatten().cloned().collect();
            if !self.errors_fit(tps, &tys, f.params.iter().map(|p| &p.2).chain(&f.ret), n, nsp) {
                return fail(self, args);
            }
            for (k, a) in args.iter_mut().enumerate() {
                let ty = self.bound_ty(home, tps, &b, &f.params[k].2);
                self.want(a, &ty, &format!("argument {} of `{n}`", k + 1));
                done[k] = true;
            }
        } else {
            // first the arguments whose type does not depend on where they go, inline functions last. An `[]`, `{}`
            // or `none`, and an inline function whose parameters nothing tells yet, wait for all the others
            let mut late = vec![];
            for pass in 0..3 {
                for (k, a) in args.iter_mut().enumerate() {
                    let kind = if matches!(a.k, EK::Fun(..)) { 2 } else { flexible(a) as usize };
                    if kind != pass {
                        continue;
                    }
                    let pt = &f.params[k].2;
                    if pass > 0 && known(pt, tps, &b) {
                        let ty = self.bound_ty(home, tps, &b, pt);
                        self.want(a, &ty, &format!("argument {} of `{n}`", k + 1));
                        done[k] = true;
                    } else if self.waits(a) || matches!((&a.k, pt), (EK::Fun(..), TyEx::Fn(..))) {
                        late.push(k);
                    } else {
                        self.expr(a, None);
                        let ty = a.ty.clone();
                        self.unify(home, pt, &ty, tps, &mut b);
                    }
                }
            }
            for with_result in [false, true] {
                // the type that the result should have, for what is still unknown
                if let (true, Some(h), Some(r)) = (with_result, hint, &f.ret) {
                    let mut more = vec![None; tps.len()];
                    self.unify(home, r, h, tps, &mut more);
                    b.iter_mut().zip(more).filter(|x| x.0.is_none()).for_each(|(x, m)| *x = m);
                }
                // each one that is checked may tell what another waits for
                while let Some(i) = late.iter().position(|&k| ready(&args[k], &f.params[k].2, tps, &b)) {
                    let k = late.remove(i);
                    let (a, pt) = (&mut args[k], &f.params[k].2);
                    match pt {
                        TyEx::Fn(fps, _) if matches!(a.k, EK::Fun(..)) && !known(pt, tps, &b) => {
                            let ps: Vec<Ty> = fps.iter().map(|x| self.bound_ty(home, tps, &b, x)).collect();
                            let ty = self.lambda(a, &ps, None);
                            a.ty = ty.clone();
                            self.unify(home, pt, &ty, tps, &mut b);
                        }
                        _ => {
                            let ty = self.bound_ty(home, tps, &b, pt);
                            self.want(a, &ty, &format!("argument {} of `{n}`", k + 1));
                        }
                    }
                    done[k] = true;
                }
            }
            // nothing tells the types of these. Where an `[]` is the reason, the error below says what to write
            unknown = late.iter().any(|&k| !matches!(args[k].k, EK::Fun(..)));
            if !unknown {
                late.iter().for_each(|&k| self.expr(&mut args[k], None));
            }
            late.iter().for_each(|&k| done[k] = true);
        }
        if let Some(k) = b.iter().position(|x| x.is_none()) {
            if !args.iter().zip(&done).any(|(a, done)| has_err(&a.ty) && !(unknown && *done)) {
                let p = &tps[k].name;
                let list = self.example(tps, &b, f.params.iter().map(|p| &p.2).chain(&f.ret));
                let m = format!("the arguments do not tell what `{p}` of `{n}` is; write it: {n}[{}](...)", list.join(", "));
                self.err("FDG0016", nsp, m);
            }
            return (None, Ty::Err);
        }
        let b: Vec<Ty> = b.into_iter().map(Option::unwrap).collect();
        if b.iter().any(has_err) || !self.fits(tps, &b, n, nsp) || !self.errors_fit(tps, &b, f.params.iter().map(|p| &p.2).chain(&f.ret), n, nsp) {
            return (None, Ty::Err);
        }
        let Some(inst) = self.inst_func(t, b, nsp) else { return (None, Ty::Err) };
        for (k, a) in args.iter_mut().enumerate().filter(|(k, _)| !done[*k]) {
            self.same(a, &inst.ps[k], &format!("argument {} of `{n}`", k + 1));
        }
        (Some(inst.idx), inst.ret)
    }

    /// The instance for a struct literal of the generic struct `t`: from the type arguments as written, else from
    /// the wanted type, else from the values. Values it checked are marked in `done`.
    pub(super) fn generic_literal(&mut self, t: usize, n: &str, sp: Span, inits: &mut [Init], explicit: Option<Vec<TyEx>>, hint: Option<&Ty>, done: &mut [bool]) -> Ty {
        let g = self.gen.clone();
        let (tps, s) = &g.structs[t];
        let home = self.files.at(s.sp.s);
        self.used(n, sp);
        if let Some(x) = explicit {
            return self.generic_type(n, sp, &x);
        }
        if let Some(Ty::Struct(i)) = hint {
            if let Some(si) = self.sinst.iter().find(|x| x.idx == *i && x.t == t) {
                return Ty::Struct(si.idx);
            }
        }
        let mut b: Vec<Option<Ty>> = vec![None; tps.len()];
        // as for a call: an `[]`, `{}` or `none` waits for the other fields
        for pass in 0..3 {
            for (k, i) in inits.iter_mut().enumerate() {
                let Some(f) = s.fields.iter().find(|f| f.0 == i.name) else { continue };
                let kind = if self.waits(&i.val) { 2 } else { flexible(&i.val) as usize };
                if kind != pass {
                    continue;
                }
                if pass == 2 && !known(&f.2, tps, &b) {
                    done[k] = true; // the error below says what to write
                    continue;
                }
                if pass > 0 && known(&f.2, tps, &b) {
                    let env = tps.iter().zip(&b).filter_map(|(p, t)| Some((p.name.clone(), t.clone()?))).collect();
                    let ty = self.within(home, env, |c| c.stored(&f.2));
                    self.want(&mut i.val, &ty, &format!("field `{}`", i.name));
                } else {
                    self.expr(&mut i.val, None);
                    let ty = i.val.ty.clone();
                    self.unify(home, &f.2, &ty, tps, &mut b);
                }
                done[k] = true;
            }
        }
        if let Some(k) = b.iter().position(|x| x.is_none()) {
            // a wrong name says why a type is unknown
            let wrong: Vec<&Init> = inits.iter().filter(|i| !s.fields.iter().any(|f| f.0 == i.name)).collect();
            wrong.iter().for_each(|i| self.no_field(n, i, s.fields.iter().map(|f| f.0.as_str())));
            if wrong.is_empty() && !inits.iter().any(|i| has_err(&i.val.ty) && !self.waits(&i.val)) {
                let list = self.example(tps, &b, s.fields.iter().map(|f| &f.2));
                let m = format!("the fields do not tell what `{}` of `{n}` is; write it: {n}[{}] {{ ... }}, or give the variable a type", tps[k].name, list.join(", "));
                self.err("FDG0016", sp, m);
            }
            return Ty::Err;
        }
        let b: Vec<Ty> = b.into_iter().map(Option::unwrap).collect();
        if b.iter().any(has_err) || !self.fits(tps, &b, n, sp) || !self.errors_fit(tps, &b, s.fields.iter().map(|f| &f.2), n, sp) {
            return Ty::Err;
        }
        self.inst_struct(t, b, sp)
    }

    /// The generic function `n` as a value where a function of type `want` is expected: an instance whose
    /// parameters are those of `want`.
    pub(super) fn generic_value(&mut self, n: &str, sp: Span, ps: &[Ty], ret: Option<&Ty>) -> Option<(usize, Vec<Ty>, Ty)> {
        let &t = self.gfuncs.get(n)?;
        let g = self.gen.clone();
        let (tps, f) = &g.funcs[t];
        let home = self.files.at(f.sp.s);
        self.used(n, sp);
        let mut b = vec![None; tps.len()];
        if f.params.len() == ps.len() {
            for (p, t) in f.params.iter().zip(ps) {
                self.unify(home, &p.2, t, tps, &mut b);
            }
        }
        if let (Some(r), Some(fr)) = (ret, &f.ret) {
            let mut more = vec![None; tps.len()];
            self.unify(home, fr, r, tps, &mut more);
            b.iter_mut().zip(more).filter(|x| x.0.is_none()).for_each(|(x, m)| *x = m);
        }
        if b.iter().any(|x| x.is_none()) || f.params.len() != ps.len() {
            let x: Vec<&str> = ["x", "y", "z", "w", "v", "u"].into_iter().take(f.params.len()).collect();
            let m = format!("`{n}` is generic, so it is no value by itself; call it in an inline function: ({}) => {n}({})", x.join(", "), x.join(", "));
            self.err("FDG0016", sp, m);
            return Some((usize::MAX, vec![], Ty::Err));
        }
        let b: Vec<Ty> = b.into_iter().map(Option::unwrap).collect();
        if !self.fits(tps, &b, n, sp) || !self.errors_fit(tps, &b, f.params.iter().map(|p| &p.2).chain(&f.ret), n, sp) {
            return Some((usize::MAX, vec![], Ty::Err));
        }
        Some(match self.inst_func(t, b, sp) {
            Some(i) => (i.idx, i.ps, i.ret),
            None => (usize::MAX, vec![], Ty::Err), // its error is there
        })
    }

    /// After the functions of the program: check each generic for itself, then the instances, which may make
    /// more of them; add them to the program.
    /// Runs `f` and then undoes what it made: instances, enums of `T?`, warnings, needs and the state of the
    /// function being checked. Gives the errors it found. The same as running `f` on a clone of the checker,
    /// without copying all of it (which made checking a program with many generics quadratic).
    fn aside(&mut self, f: impl FnOnce(&mut Self)) -> Vec<Diag> {
        use std::mem::take;
        let lens = (self.structs.len(), self.homes.0.len(), self.homes.1.len(), self.enums.len(), self.wraps.len(), self.finst.len(), self.sinst.len(), self.needs.len(), self.warns.len());
        let errs = take(&mut self.errs);
        let at = self.at;
        let state = (take(&mut self.locals), take(&mut self.unwrapped), take(&mut self.ranges), take(&mut self.narrowed), take(&mut self.scopes), take(&mut self.tenv), take(&mut self.tps), self.ret.clone());
        let flags = (self.loops, self.in_main, self.top, self.funs, self.fence, self.depth, self.sdepth, self.grow, self.f32_at);
        f(self);
        let new = std::mem::replace(&mut self.errs, errs);
        self.structs.truncate(lens.0);
        self.homes.0.truncate(lens.1);
        self.homes.1.truncate(lens.2);
        self.enums.truncate(lens.3);
        self.wraps.truncate(lens.4);
        self.finst.truncate(lens.5);
        self.sinst.truncate(lens.6);
        self.needs.truncate(lens.7);
        self.warns.truncate(lens.8);
        (self.locals, self.unwrapped, self.ranges, self.narrowed, self.scopes, self.tenv, self.tps, self.ret) = state;
        (self.loops, self.in_main, self.top, self.funs, self.fence, self.depth, self.sdepth, self.grow, self.f32_at) = flags;
        self.enter_file(at);
        new
    }

    pub(super) fn generics(&mut self, p: &mut Prog, nstructs: usize) {
        let g = self.gen.clone();
        // each generic function, with its type parameters as types of their own (Ty::Param)
        let mut bad = HashSet::new();
        for (t, (tps, f)) in g.funcs.iter().enumerate() {
            let mut errs = self.aside(|c| {
                c.enter(f.sp);
                c.tps = tps.clone();
                c.tenv = tps.iter().enumerate().map(|(i, p)| (p.name.clone(), Ty::Param(i, bits(p)))).collect();
                let mut f = f.clone();
                let ps: Vec<Ty> = f.params.iter().map(|x| c.ty(&x.2)).collect();
                f.ret_ty = f.ret.as_ref().map_or(Ty::Void, |r| c.ty(r));
                f.nparams = ps.len();
                f.locals = ps;
                c.func(&mut f);
            });
            if !errs.is_empty() {
                bad.insert(t);
            }
            self.errs.append(&mut errs);
        }
        for (tps, s) in g.structs.iter() {
            // uses of names in the fields count in the instances only
            let used = self.used.as_ref().map(|u| u.len());
            let mut errs = self.aside(|c| {
                c.enter(s.sp);
                c.tps = tps.clone();
                c.tenv = tps.iter().enumerate().map(|(i, p)| (p.name.clone(), Ty::Param(i, bits(p)))).collect();
                let mut seen = HashSet::new();
                for (n, sp, te) in &s.fields {
                    c.stored(te);
                    if !seen.insert(n) {
                        c.err("FDG0004", *sp, format!("field `{n}` is already defined"));
                    }
                }
            });
            if let (Some(u), Some(n)) = (&mut self.used, used) {
                u.truncate(n);
            }
            self.errs.append(&mut errs);
        }
        // the instances of generic functions, which may need more instances
        let mut made: Vec<Option<Func>> = vec![];
        let mut next = 0;
        let mut larger = false;
        while next < self.finst.len() {
            made.resize_with(self.finst.len(), || None);
            if made[next].is_some() {
                next += 1;
                continue;
            }
            // in the order in which they were made, but see MANY
            let k = if made.len() > MANY { (next..made.len()).rev().find(|k| made[*k].is_none()).unwrap() } else { next };
            let i = self.finst[k].clone();
            let (tps, tf) = &g.funcs[i.t];
            let mut f = tf.clone();
            if larger {
                made[k] = Some(f); // there is an error already, and the rest may double without end
                continue;
            }
            let shown: Vec<String> = i.args.iter().map(|t| self.name(t)).collect();
            f.name = format!("{}[{}]", f.name, shown.join(", "));
            f.ret_ty = i.ret.clone();
            f.nparams = i.ps.len();
            f.locals = i.ps.clone();
            self.depth = i.depth;
            let n = self.errs.len();
            let home = self.files.at(f.sp.s);
            self.within(home, Self::env(tps, &i.args), |c| c.func(&mut f));
            self.depth = 0;
            // an error in an instance that the generic function itself does not have: show the types
            let new = self.errs.split_off(n);
            larger |= new.iter().any(|d| d.msg.contains(LARGER));
            if !bad.contains(&i.t) {
                for mut d in new {
                    if !self.errs.iter().any(|x| x.span == d.span && x.msg.starts_with(&d.msg)) {
                        d.msg += &format!(" (in {}, where {})", cut(f.name.clone()), tps.iter().zip(&shown).map(|(p, t)| format!("{} is {}", p.name, cut(t.clone()))).collect::<Vec<_>>().join(", "));
                        d.fix = None;
                        self.errs.push(d);
                    }
                }
            }
            made[k] = Some(f);
        }
        p.funcs.extend(made.into_iter().flatten());
        // the instances of generic structs, named for C
        for i in nstructs..self.structs.len() {
            let si = self.sinst.iter().find(|x| x.idx == i).unwrap();
            let s = &g.structs[si.t].1;
            let tys: Vec<Ty> = self.structs[i].1.iter().map(|f| f.1.clone()).collect();
            let at = if s.c { Layout::c(&tys) } else { Layout::new(&tys, 0) };
            p.structs.push(Struct { name: format!("{}__{i}", s.name), sp: s.sp, fields: s.fields.clone(), tys, at, value: false, vat: Layout::default(), by_value: s.by_value, c: s.c, del: false, own: false });
        }
    }
}
