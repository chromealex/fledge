//! Interfaces and operators of user types (spec/interfaces.md), before checking. Everything becomes items the
//! checker and the backends already know:
//! - the functions of an `impl` become ordinary functions, with `Self` replaced by the type;
//! - a value of an interface is an enum with one variant per implementing type (the program is compiled as a
//!   whole, so the list is closed), and each function of the interface gets a function on that enum that
//!   `match`es and calls the function of the type: dynamic dispatch as a switch, not a table of pointers;
//! - a default body becomes a generic function `fn Shape::name[Self: Shape](s: Self)`;
//! - `fn <(a: T, b: T) -> bool` gives `>`, `<=` and `>=`, and `==` gives `!=`.
//! The checker then picks the function for a call or an operator from the types of the arguments.
use crate::ast::*;
use crate::check::{misspelt, nearest};
use crate::diag::{Diag, Span};

fn ex(k: EK, sp: Span) -> Expr {
    Expr { k, sp, ty: Ty::Err, paren: false, height: 2, rg: ANY }
}
fn var(n: &str, sp: Span) -> Expr {
    ex(EK::Var(n.into(), 0), sp)
}
fn stmt(k: SK, sp: Span) -> Stmt {
    Stmt { k, sp }
}
/// `t` with `Self` replaced by `by`.
pub fn subst(t: &TyEx, by: &TyEx) -> TyEx {
    let s = |x: &TyEx| Box::new(subst(x, by));
    match t {
        TyEx::Name(n, _) if n == "Self" => by.clone(),
        TyEx::Name(..) => t.clone(),
        TyEx::Arr(x) => TyEx::Arr(s(x)),
        TyEx::Map(k, sp, v) => TyEx::Map(s(k), *sp, s(v)),
        TyEx::Opt(x, sp) => TyEx::Opt(s(x), *sp),
        TyEx::Res(v, e, sp) => TyEx::Res(v.as_ref().map(|x| s(x)), e.as_ref().map(|x| s(x)), *sp),
        TyEx::Fn(ps, r) => TyEx::Fn(ps.iter().map(|x| subst(x, by)).collect(), r.as_ref().map(|x| s(x))),
        TyEx::Gen(n, sp, a) => TyEx::Gen(n.clone(), *sp, a.iter().map(|x| subst(x, by)).collect()),
    }
}
/// Does `t` mention `Self`?
pub fn has_self(t: &TyEx) -> bool {
    match t {
        TyEx::Name(n, _) => n == "Self",
        TyEx::Arr(x) | TyEx::Opt(x, _) => has_self(x),
        TyEx::Map(k, _, v) => has_self(k) || has_self(v),
        TyEx::Res(v, e, _) => v.iter().chain(e.iter()).any(|x| has_self(x)),
        TyEx::Fn(ps, r) => ps.iter().chain(r.iter().map(|r| &**r)).any(has_self),
        TyEx::Gen(_, _, a) => a.iter().any(has_self),
    }
}
fn is_self(t: &TyEx) -> bool {
    matches!(t, TyEx::Name(n, _) if n == "Self")
}

/// `at`: the file of a position; `uses`: the file that a file calls by a name.
pub fn lower(p: &mut Prog, at: &dyn Fn(usize) -> usize, uses: &dyn Fn(usize, &str) -> Option<usize>) -> Vec<Diag> {
    let mut errs = vec![];
    // interfaces: names once per file; a function of one takes Self first
    for (i, f) in p.ifaces.iter().enumerate() {
        if p.ifaces[..i].iter().any(|g| g.name == f.name && at(g.sp.s) == at(f.sp.s)) {
            errs.push(Diag::new("FDG0004", f.sp, format!("interface `{}` is already defined", f.name)));
        }
        for (k, m) in f.members.iter().enumerate() {
            let n = &m.f.name;
            if f.members[..k].iter().any(|x| x.f.name == *n && (!is_op_name(n) || x.f.params.len() == m.f.params.len())) {
                errs.push(Diag::new("FDG0004", m.f.sp, format!("`{n}` is already in interface `{}`", f.name)));
            }
            if is_op_name(n) {
                if m.default {
                    errs.push(Diag::new("FDG0002", m.f.sp, "an operator of an interface has no default body; each type defines it"));
                }
                if !m.f.params.iter().any(|x| is_self(&x.2)) {
                    errs.push(Diag::new("FDG0006", m.f.sp, format!("`{n}` of an interface takes a Self: fn {n}(a: Self, b: Self) -> Self")));
                }
            } else if !m.f.params.first().is_some_and(|x| is_self(&x.2)) {
                let d = Diag::new("FDG0006", m.f.sp, format!("the first parameter of a function of an interface is the value itself, of type Self: fn {n}(x: Self, ...)"));
                errs.push(d);
            }
        }
    }
    // each impl: its interface, and its functions as ordinary ones
    let mut seen: Vec<(usize, String)> = vec![];
    for k in 0..p.impls.len() {
        let im = &p.impls[k];
        let file = at(im.sp.s);
        let (f, n) = match im.iface.split_once('.') {
            Some((m, n)) => (uses(file, m), n),
            None => (Some(file), im.iface.as_str()),
        };
        let found = f.and_then(|f| p.ifaces.iter().position(|i| i.name == n && at(i.sp.s) == f && (f == file || !n.starts_with('_'))));
        let shown = crate::parser::show_ty(&im.ty);
        match found {
            None => {
                let mut d = Diag::new("FDG0005", im.isp, format!("unknown interface `{}`", im.iface));
                let here: Vec<&str> = p.ifaces.iter().filter(|i| at(i.sp.s) == file).map(|i| i.name.as_str()).collect();
                if let Some(x) = nearest(&im.iface, here.into_iter()) {
                    d.msg += &format!("; did you mean `{x}`?");
                    if misspelt(&im.iface, &x) {
                        d = d.fix(im.isp.s, im.isp.e, x);
                    }
                }
                errs.push(d);
            }
            Some(i) if seen.contains(&(i, shown.clone())) => {
                errs.push(Diag::new("FDG0004", im.isp, format!("`{}` is already implemented for {shown}", im.iface)));
            }
            Some(i) => {
                seen.push((i, shown));
                p.impls[k].of = Some(i);
                p.ifaces[i].impls.push(k);
            }
        }
        let im = &mut p.impls[k];
        let ty = im.ty.clone();
        for mut f in std::mem::take(&mut im.funcs) {
            for x in &mut f.params {
                x.2 = subst(&x.2, &ty);
            }
            f.ret = f.ret.as_ref().map(|r| subst(r, &ty));
            im.fns.push(p.funcs.len());
            p.funcs.push(f);
        }
    }
    // the enum of each interface, the defaults as generic functions, and the functions that dispatch
    for i in 0..p.ifaces.len() {
        let f = &p.ifaces[i];
        let (name, sp) = (f.name.clone(), f.sp);
        let mut variants: Vec<Variant> = vec![];
        for &k in &f.impls {
            let im = &p.impls[k];
            let full = crate::parser::show_ty(&im.ty);
            let short = full.rsplit('.').next().unwrap().to_string();
            let vn = if variants.iter().any(|v| v.name == short) { full.replace('.', "_") } else { short };
            variants.push(Variant { name: vn, sp: im.isp, args: vec![im.ty.clone()], tys: vec![], at: Layout::default(), vat: Layout::default() });
        }
        for (v, &k) in f.impls.clone().iter().enumerate() {
            p.impls[k].variant = v;
        }
        let me = TyEx::Name(name.clone(), sp);
        for m in 0..p.ifaces[i].members.len() {
            let mem = &p.ifaces[i].members[m];
            if mem.default && !is_op_name(&mem.f.name) {
                let mut g = mem.f.clone();
                g.name = format!("{name}::{}", mem.f.name);
                let tp = TParam { name: "Self".into(), sp, cons: vec![(name.clone(), sp)], ifs: vec![i] };
                p.ifaces[i].members[m].generic = Some(p.gfuncs.len());
                p.gfuncs.push((vec![tp], g));
            }
            let mem = &p.ifaces[i].members[m];
            let f = &mem.f;
            let can = !is_op_name(&f.name) && !variants.is_empty() && f.params.first().is_some_and(|x| is_self(&x.2)) && !f.params[1..].iter().any(|x| has_self(&x.2));
            if !can {
                continue;
            }
            // fn area(s: Shape, ...) -> R { match s { Circle(x) => { return area(x, ...) } ... } }
            let fsp = f.sp;
            let x = "__self";
            let args = |first: Expr| -> Vec<Expr> { std::iter::once(first).chain(f.params[1..].iter().map(|q| var(&q.0, fsp))).collect() };
            let arms = variants.iter().map(|v| {
                let call = ex(EK::Call(f.name.clone(), fsp, args(var(x, fsp)), Callee::Unresolved), fsp);
                let body = if f.ret.is_some() { stmt(SK::Return(Some(call)), fsp) } else { stmt(SK::Expr(call), fsp) };
                let pat = Pat { k: PK::Name(None, v.name.clone(), fsp, Some(vec![(x.to_string(), fsp)])), sp: fsp };
                Arm { pats: vec![pat], body: vec![body], value: None, sp: fsp, keys: vec![], rest: false, binds: vec![] }
            });
            let body = vec![stmt(SK::Match(Match { on: var(&f.params[0].0, fsp), arms: arms.collect() }), fsp)];
            let params = f.params.iter().map(|q| (q.0.clone(), q.1, subst(&q.2, &me))).collect();
            let d = Func { name: f.name.clone(), sp: fsp, params, ret: f.ret.as_ref().map(|r| subst(r, &me)), body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default() };
            p.ifaces[i].members[m].dispatch = Some(p.funcs.len());
            p.funcs.push(d);
        }
        if !variants.is_empty() {
            let names = variants.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(" ");
            p.ifaces[i].en = Some(p.enums.len());
            p.enums.push(Enum { name, sp, variants, names, value: false, vat: Layout::default() });
        }
    }
    // `>`, `<=` and `>=` from `<`; `!=` from `==`
    for k in 0..p.funcs.len() {
        let f = &p.funcs[k];
        if f.is_test || f.ext.is_some() || f.params.len() != 2 || !(f.name == "<" || f.name == "==") {
            continue;
        }
        let (a, b, sp, params, ret) = (f.params[0].0.clone(), f.params[1].0.clone(), f.sp, f.params.clone(), f.ret.clone());
        let made: &[(&str, bool, bool)] = if f.name == "<" { &[(">", true, false), ("<=", true, true), (">=", false, true)] } else { &[("!=", false, true)] };
        let op = if f.name == "<" { Op::Lt } else { Op::Eq };
        for &(n, swap, not) in made {
            let (l, r) = if swap { (&b, &a) } else { (&a, &b) };
            let mut e = ex(EK::Bin(op, Box::new(var(l, sp)), Box::new(var(r, sp))), sp);
            if not {
                e = ex(EK::Not(Box::new(e)), sp);
            }
            let g = Func { name: n.into(), sp, params: params.clone(), ret: ret.clone(), body: vec![stmt(SK::Return(Some(e)), sp)], is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default() };
            p.funcs.push(g);
        }
    }
    errs
}
