//! Turns each inline function used as a value into a function of its own, after checking. Such a function
//! gets the closure as its first parameter, reads the values it captured from there (EK::Cap), and the place
//! where it was written makes the closure (EK::Closure).
use crate::ast::*;

pub fn lift(p: &mut Prog) {
    for i in 0..p.funcs.len() {
        if !p.funcs[i].may(has::INLINE) {
            continue;
        }
        let mut body = std::mem::take(&mut p.funcs[i].body);
        let mut made = vec![];
        let at = p.funcs.len();
        for s in body.iter_mut() {
            stmt(s, &mut |e| lambda(e, &p.funcs[i], at, &mut made), &mut |_| {});
        }
        p.funcs[i].body = body;
        p.funcs[i].has &= !has::INLINE;
        p.funcs.extend(made);
    }
}

/// A fresh local whose sole use is a call argument cannot already have
/// another name in the caller. Include captures and assignment targets
/// when counting uses. A repeated call in a loop is still one use site.
fn private_callbacks(body: &mut [Stmt]) -> std::collections::HashMap<usize, (usize, usize)> {
    let mut fields = std::collections::HashMap::new();
    for s in body.iter() {
        let SK::Let(_, _, _, false, _, init, local) = &s.k else { continue };
        let EK::Struct(_, inits) = &init.k else { continue };
        for item in inits {
            let EK::Closure(target, caps) = &item.val.k else { continue };
            if caps.is_empty() && matches!(item.val.ty, Ty::Fn(..)) {
                fields.insert(*local, (item.idx, *target));
                break;
            }
        }
    }
    if !fields.is_empty() {
        let mut used = crate::fast::Ids::default();
        each_expr(body, &mut |x| {
            if let Some(id) = crate::fast::var(x) {
                if fields.contains_key(&id) && !used.insert(id) { fields.remove(&id); }
            }
        });
    }
    fields
}

/// A direct call with a known, capture-free function argument or field
/// can use a private copy of the callee. Call the lifted function with its original
/// environment, so effects and escapes come from its actual body rather
/// than the conservative summary of an unknown function value.
pub fn direct_arguments(p: &mut Prog) {
    let mut copies = std::collections::HashMap::new();
    let original = p.funcs.len();
    // Bound code growth even for a large function called with thousands
    // of different lambdas. Further callers keep the original dispatch.
    const LIMIT: u8 = 8;
    let mut count = vec![0u8; original];
    let mut indirect = std::collections::HashSet::new();
    for caller in 0..original {
        let mut body = std::mem::take(&mut p.funcs[caller].body);
        let fields = private_callbacks(&mut body);
        each_expr(&mut body, &mut |e| {
            let EK::Call(name, _, args, Callee::User(id)) = &mut e.k else { return };
            if *id == caller || *id >= original || p.funcs[*id].ext.is_some() { return; }
            for (param, arg) in args.iter().enumerate() {
                let (field, target) = match &arg.k {
                    EK::Closure(target, caps) if caps.is_empty() && matches!(arg.ty, Ty::Fn(..)) => (None, *target),
                    EK::Var(_, local) => {
                        let Some(&(field, target)) = fields.get(local) else { continue };
                        (Some(field), target)
                    }
                    _ => continue,
                };
                if target >= original { continue; }
                let key = (*id, param, field, target);
                if indirect.contains(&(*id, param, field)) || count[*id] >= LIMIT && !copies.contains_key(&key) { continue; }
                let index = copies.entry(key).or_insert_with(|| {
                    let mut f = p.funcs[*id].clone();
                    let (mut uses, mut other, mut calls) = (0, 0, 0);
                    let owner = |e: &Expr| crate::fast::var(e) == Some(param) && e.ty == arg.ty;
                    each_expr(&mut f.body, &mut |x| {
                        if let Some(idx) = field {
                            if crate::fast::var(x) == Some(param) { uses += 1; }
                            if matches!(&x.k, EK::Field(o, .., i) if owner(o) && *i != idx) { other += 1; }
                        }
                        let EK::CallFn(g, a) = &mut x.k else { return };
                        match field {
                            None if owner(g) => {}
                            Some(idx) if matches!(&g.k, EK::Field(o, .., i) if owner(o) && *i == idx) => {}
                            _ => return,
                        }
                        // Preserve the actual environment as the first argument.
                        let mut passed = vec![(**g).clone()];
                        passed.append(a);
                        x.k = EK::Call(p.funcs[target].name.clone(), g.sp, passed, Callee::User(target));
                        calls += 1;
                    });
                    // Every use of a struct parameter must select another
                    // field or invoke this one. This excludes passing or
                    // capturing the owner and assigning the callback itself.
                    if calls == 0 || field.is_some() && uses != other + calls {
                        indirect.insert((*id, param, field));
                        return None;
                    }
                    count[*id] += 1;
                    let at = p.funcs.len();
                    f.name = format!("{} direct'{at}", f.name);
                    p.homes.push(p.homes[*id].clone());
                    p.funcs.push(f);
                    Some(at)
                });
                if let Some(at) = *index {
                    *id = at;
                    *name = p.funcs[at].name.clone();
                    break;
                }
            }
        });
        p.funcs[caller].body = body;
    }
}

/// A fresh SQLite statement belongs to its Rows, outside the Fledge arena.
/// An unused binding of `sqlite.query(...)?` cannot be stopped by the user.
/// Close it on the success path, without stepping it or changing the error
/// path. Run after lift, so each capture is a visible use at the closure site.
pub(crate) fn close_unused_queries(p: &mut Prog) {
    let sqlite = |f: &Func| p.std_at(f.sp) == Some("sqlite");
    let Some((stop, f)) = p.funcs.iter().enumerate().find(|(_, f)| f.name == "stop" && sqlite(f)) else { return };
    let [Ty::Struct(s)] = &f.locals[..f.nparams] else { return };
    // The checked stop parameter identifies Rows by type id even when
    // module qualification has changed its internal spelling.
    if p.std_at(p.structs[*s].sp) != Some("sqlite") { return; }
    let rows = Ty::Struct(*s);
    let opens: Vec<usize> = p.funcs.iter().enumerate().filter_map(|(id, f)| {
        (sqlite(f) && matches!(f.name.as_str(), "query" | "query_now")).then_some(id)
    }).collect();
    fn visit(b: &mut [Stmt], reads: &[bool], opens: &[usize], stop: usize, rows: &Ty) {
        for s in b {
            let m = match &mut s.k {
                SK::While(_, body) | SK::For(.., body, _) | SK::Each(.., body, _) => {
                    visit(body, reads, opens, stop, rows);
                    continue;
                }
                SK::If(_, a, b) => {
                    visit(a, reads, opens, stop, rows);
                    visit(b, reads, opens, stop, rows);
                    continue;
                }
                SK::Match(m) => { for a in &mut m.arms { visit(&mut a.body, reads, opens, stop, rows); } continue; }
                SK::Let(_, _, _, false, _, Expr { k: EK::Match(m), ty, .. }, id) if ty == rows && !reads[*id] => m,
                _ => continue,
            };
            let EK::Call(_, _, _, Callee::User(id)) = &m.on.k else { continue };
            if !opens.contains(id) { continue; }
            // Only the checker's successful unwrap, never an arbitrary
            // match or a fallback that could return somebody else's Rows.
            let [ok, err] = m.arms.as_mut_slice() else { continue };
            if !ok.pats.is_empty() || !ok.body.is_empty() || err.value.is_some() || !matches!(ok.keys.as_slice(), [Key::Int(0)]) { continue; }
            let ([(0, bound)], Some(value)) = (ok.binds.as_slice(), &ok.value) else { continue };
            if crate::fast::var(value) != Some(*bound) || value.ty != *rows { continue; }
            let sp = value.sp;
            let k = EK::Call("stop".into(), sp, vec![value.clone()], Callee::User(stop));
            let call = Expr { k, sp, ty: Ty::Void, rg: Ty::Void.rg(), height: 1, paren: false };
            ok.body.push(Stmt { k: SK::Expr(call), sp });
        }
    }
    for f in &mut p.funcs {
        if !f.locals.contains(&rows) { continue; }
        let mut reads = vec![false; f.locals.len()];
        each_expr(&mut f.body, &mut |e| {
            if let EK::Var(_, id) = e.k { reads[id] = true; }
        });
        visit(&mut f.body, &reads, &opens, stop, &rows);
    }
}

/// Lift the inline function `e` of `parent`, if it is one; the new function gets index `at + made.len()`.
fn lambda(e: &mut Expr, parent: &Func, at: usize, made: &mut Vec<Func>) {
    let EK::Closure(LAMBDA, v) = &mut e.k else { return };
    let num = |x: &Expr| match x.k {
        EK::Int(v) => v as usize,
        _ => unreachable!(),
    };
    let (start, end) = (num(&v[1]), num(&v[2]));
    let EK::Fun(names, mut body) = std::mem::replace(&mut v[0].k, EK::Known) else { unreachable!() };
    let ty = e.ty.clone();
    let Ty::Fn(_, ret) = &ty else { unreachable!() };
    // the variables of the function around it, by first use
    let mut caps: Vec<Expr> = vec![];
    let mut found = |x: &mut Expr| {
        let EK::Var(_, id) = x.k else { return };
        if id >= start {
            x.k = match &x.k {
                EK::Var(n, _) => EK::Var(n.clone(), id - start + 1),
                _ => unreachable!(),
            };
            return;
        }
        let k = caps.iter().position(|c| matches!(c.k, EK::Var(_, i) if i == id)).unwrap_or_else(|| {
            caps.push(x.clone());
            caps.len() - 1
        });
        x.k = EK::Cap(Box::new(Expr { k: EK::Var("closure".into(), 0), ty: ty.clone(), ..x.clone() }), k as i32);
    };
    expr(&mut body, &mut found, &mut |id| *id = *id - start + 1);
    let env = Layout::new(&caps.iter().map(|c| c.ty.clone()).collect::<Vec<_>>(), 8);
    // offsets are known now
    expr(&mut body, &mut |x| {
        if let EK::Cap(_, k) = &mut x.k {
            *k = env.off[*k as usize];
        }
    }, &mut |_| {});
    let sp = body.sp;
    let s = if **ret == Ty::Void { SK::Expr(*body) } else { SK::Return(Some(*body)) };
    let mut locals = vec![ty.clone()];
    locals.extend_from_slice(&parent.locals[start..end]);
    made.push(Func {
        name: format!("{} lambda", parent.name),
        sp,
        params: vec![],
        ret: None,
        body: vec![Stmt { k: s, sp }],
        is_test: false,
        ext: None,
        nparams: 1 + names.len(),
        locals,
        ret_ty: (**ret).clone(),
        env,
        has: parent.has & !has::INLINE,
    });
    e.k = EK::Closure(at + made.len() - 1, caps);
}

/// Calls `f` for every expression of `body`, inner ones first.
pub fn each_expr(body: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    body.iter_mut().for_each(|s| stmt(s, f, &mut |_| {}));
}

/// Calls `f` for every expression, inner ones first, and `id` for every local that is declared.
fn stmt(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    let block = |b: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)| b.iter_mut().for_each(|s| stmt(s, f, id));
    match &mut s.k {
        SK::Conc(c) => match &mut **c {
            Conc::For { a, b, body, id: i, .. } => {
                expr(a, f, id);
                expr(b, f, id);
                id(i);
                block(body, f, id);
            }
            Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| {
                expr(&mut l.e, f, id);
                if l.name.is_some() {
                    id(&mut l.id);
                }
            }),
            Conc::Lock { m, body, id: i, .. } => {
                expr(m, f, id);
                id(i);
                block(body, f, id);
            }
        },
        SK::Let(.., e, i) => {
            expr(e, f, id);
            id(i);
        }
        SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => expr(e, f, id),
        SK::Assign(l, _, r) => {
            expr(l, f, id);
            expr(r, f, id);
        }
        SK::If(c, a, b) => {
            expr(c, f, id);
            block(a, f, id);
            block(b, f, id);
        }
        SK::While(c, b) => {
            expr(c, f, id);
            block(b, f, id);
        }
        SK::For(_, _, a, b, body, i) => {
            expr(a, f, id);
            expr(b, f, id);
            id(i);
            block(body, f, id);
        }
        SK::Each(_, _, e, body, i) => {
            expr(e, f, id);
            id(i);
            block(body, f, id);
        }
        SK::Match(m) => matching(m, f, id),
        SK::Return(None) | SK::Break | SK::Continue => {}
    }
}
fn matching(m: &mut Match, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    expr(&mut m.on, f, id);
    for a in m.arms.iter_mut() {
        a.binds.iter_mut().for_each(|b| id(&mut b.1));
        a.body.iter_mut().for_each(|s| stmt(s, f, id));
        if let Some(v) = &mut a.value {
            expr(v, f, id);
        }
    }
}
pub(crate) fn expr(e: &mut Expr, f: &mut dyn FnMut(&mut Expr), id: &mut dyn FnMut(&mut usize)) {
    match &mut e.k {
        EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) | EK::Func(_) | EK::Known | EK::Generic(..) => {}
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => expr(x, f, id),
        EK::Fun(names, x) => {
            names.iter_mut().for_each(|n| id(&mut n.2));
            expr(x, f, id);
        }
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            expr(l, f, id);
            expr(r, f, id);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) => a.iter_mut().for_each(|x| expr(x, f, id)),
        EK::Closure(LAMBDA, a) => expr(&mut a[0], f, id), // not lifted yet: only in `lambda`, where this comes first
        EK::Closure(_, a) => a.iter_mut().for_each(|x| expr(x, f, id)),
        EK::CallFn(g, a) => {
            expr(g, f, id);
            a.iter_mut().for_each(|x| expr(x, f, id));
        }
        EK::Struct(_, v) => v.iter_mut().for_each(|i| expr(&mut i.val, f, id)),
        EK::Map(v) => v.iter_mut().for_each(|(k, x)| {
            expr(k, f, id);
            expr(x, f, id);
        }),
        EK::Match(m) => matching(m, f, id),
    }
    f(e);
}
