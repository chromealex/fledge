//! Lower array(n, x) once for every CPU backend, after lift and values::copies.
//! Capture each read and call in order, even when n is zero. Only the constructors
//! run per slot. A nested map similarly prepares one constructor per input item.
use crate::ast::*;
use crate::diag::Span;

pub fn anew(p: &mut Prog) {
    let values: Vec<_> = p.structs.iter().map(|s| s.by_value || s.value).collect();
    let copies: Vec<_> = p.structs.iter().map(|s| s.by_value).collect();
    for i in 0..p.funcs.len() {
        let start = p.funcs.len();
        let f = &mut p.funcs[i];
        let mut m = Maker { start, values: &values, copies: &copies, name: &f.name, made: vec![] };
        crate::lift::each_expr(&mut f.body, &mut |e| {
            shared_fill(e);
            let EK::Call(_, _, a, Callee::Builtin(B::Array)) = &mut e.k else { return };
            if !m.fresh(&a[1]) {
                return;
            }
            let x = a.pop().unwrap();
            let n = a.pop().unwrap();
            if simple(&x) {
                // Small literal rows need no temporary index array. Bound both
                // dimensions and exclude nested expressions to avoid code growth.
                if let EK::Int(count @ 1..=4) = n.k {
                    if matches!(&x.k, EK::Array(row) if row.len() <= 8 && row.iter().all(|v| matches!(v.k, EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_)))) {
                        e.k = EK::Array(vec![x; count as usize]);
                        return;
                    }
                }
                // A plain literal needs no saved environment. Leave the constructor
                // visible to the ownership pass, including inside assignment loops.
                let zero = ex(EK::Int(0), e.sp, Ty::Int);
                let list = call("array", B::Array, vec![n, zero], e.sp, Ty::Arr(Box::new(Ty::Int)));
                let id = f.locals.len();
                f.locals.push(Ty::Int);
                let body = ex(EK::Fun(vec![("_".into(), e.sp, id)], Box::new(x)), e.sp, Ty::Void);
                *e = Expr { paren: e.paren, ..call("map", B::Map, vec![list, body], e.sp, e.ty.clone()) };
                return;
            }
            // The initializer of this inner array is evaluated after n, before
            // the size check, just as in an ordinary array call.
            let ctor = m.constructor(x);
            let EK::Closure(target, _) = ctor.k else { unreachable!() };
            let ty = Ty::Arr(Box::new(ctor.ty.clone()));
            let list = call("array", B::Array, vec![n, ctor], e.sp, ty);
            *e = Expr { paren: e.paren, ..fill(list, e.ty.clone(), &mut f.locals, target) };
        });
        let made = m.made;
        p.funcs.extend(made);
    }
}

/// No field or subscript reads, calls or arithmetic. A later expression
/// must never change a value between its source read and the first slot.
fn simple(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
        EK::Array(v) | EK::Variant(_, _, v) => v.iter().all(simple),
        EK::Struct(_, v) => v.iter().all(|i| simple(&i.val)),
        EK::Map(v) => v.iter().all(|(k, x)| simple(k) && simple(x)),
        _ => false,
    }
}

/// contracts::lower wraps literals with an internal S'inv(S { ... }) call.
/// The apostrophe cannot occur in a user function name.
pub(crate) fn checked_literal(e: &Expr) -> Option<&Expr> {
    let EK::Call(name, _, a, Callee::User(_)) = &e.k else { return None };
    let [lit @ Expr { k: EK::Struct(..), .. }] = a.as_slice() else { return None };
    (name.ends_with("'inv") && lit.ty == e.ty).then_some(lit)
}

/// The explicit shared fill needs just one array. A plain local is read
/// after the length, cannot fail, and cannot change during this map.
fn shared_fill(e: &mut Expr) {
    let EK::Call(_, _, a, Callee::Builtin(B::Map)) = &mut e.k else { return };
    let EK::Fun(names, body) = &a[1].k else { return };
    let EK::Var(_, id) = body.k else { return };
    if names.iter().any(|n| n.2 == id) { return; }
    let EK::Call(_, _, args, Callee::Builtin(b)) = &a[0].k else { return };
    let n = match b {
        B::Array if matches!(args[1].k, EK::Int(0)) => args[0].clone(),
        B::Range if matches!(args[0].k, EK::Int(0)) => {
            if args[1].rg.0 >= 0 { args[1].clone() } else { call("max", B::Max, args.clone(), a[0].sp, Ty::Int) }
        }
        _ => return,
    };
    *e = Expr { paren: e.paren, ..call("array", B::Array, vec![n, (**body).clone()], e.sp, e.ty.clone()) };
}

struct Maker<'a> {
    start: usize,
    values: &'a [bool],
    copies: &'a [bool],
    name: &'a str,
    made: Vec<Func>,
}

fn ex(k: EK, sp: Span, ty: Ty) -> Expr {
    Expr { k, sp, ty, paren: false, height: 1, rg: ANY }
}
fn call(name: &str, b: B, args: Vec<Expr>, sp: Span, ty: Ty) -> Expr {
    let height = args.iter().map(|a| a.height).max().unwrap_or(0) + 1;
    Expr { height, ..ex(EK::Call(name.into(), sp, args, Callee::Builtin(b)), sp, ty) }
}

/// map(prepared, make => make())
fn fill(list: Expr, ty: Ty, locals: &mut Vec<Ty>, target: usize) -> Expr {
    let Ty::Arr(t) = &list.ty else { unreachable!() };
    let Ty::Arr(out) = &ty else { unreachable!() };
    let (sp, id) = (list.sp, locals.len());
    locals.push((**t).clone());
    let make = ex(EK::Var("_".into(), id), sp, (**t).clone());
    // Every element is the same known closure, with its own captured inputs.
    // Pass its environment explicitly so the ownership pass sees its effects.
    let body = ex(EK::Call("array item".into(), sp, vec![make], Callee::User(target)), sp, (**out).clone());
    let f = ex(EK::Fun(vec![("_".into(), sp, id)], Box::new(body)), sp, Ty::Void);
    call("map", B::Map, vec![list, f], sp, ty)
}

struct Recipe {
    args: Vec<Expr>,
    locals: Vec<Ty>,
}

impl Recipe {
    /// Offset by argument number until the layout is known, like lift::lambda.
    fn capture(&mut self, e: Expr) -> Expr {
        let env = ex(EK::Var("closure".into(), 0), e.sp, self.locals[0].clone());
        let v = ex(EK::Cap(Box::new(env), self.args.len() as i32), e.sp, e.ty.clone());
        self.args.push(e);
        v
    }
}

impl Maker<'_> {
    fn fresh(&self, x: &Expr) -> bool {
        if let Some(lit) = checked_literal(x) {
            return self.fresh(lit);
        }
        match &x.k {
            EK::Array(_) | EK::Map(_) => true,
            EK::Struct(_, _) => matches!(x.ty, Ty::Struct(i) if !self.values[i]),
            EK::Variant(_, _, v) => v.iter().any(|e| self.fresh(e)),
            EK::Call(_, _, _, Callee::Builtin(B::Array | B::Map | B::Filter | B::Range | B::Keys | B::Split | B::Unique | B::Slice | B::Copy)) => matches!(x.ty, Ty::Arr(_) | Ty::Map(..)),
            _ => false,
        }
    }

    fn constructor(&mut self, x: Expr) -> Expr {
        let (sp, ty) = (x.sp, x.ty.clone());
        let f = Ty::Fn(vec![], Box::new(ty.clone()));
        let mut recipe = Recipe { args: vec![], locals: vec![f.clone()] };
        let mut body = self.again(x, &mut recipe);
        let env = Layout::new(&recipe.args.iter().map(|e| e.ty.clone()).collect::<Vec<_>>(), 8);
        crate::lift::expr(&mut body, &mut |x| {
            if let EK::Cap(_, offset) = &mut x.k {
                *offset = env.off[*offset as usize];
            }
        }, &mut |_| {});
        let id = self.start + self.made.len();
        self.made.push(Func {
            name: format!("{} array{}", self.name, self.made.len()),
            sp,
            params: vec![],
            ret: None,
            body: vec![Stmt { k: SK::Return(Some(body)), sp }],
            is_test: false,
            ext: None,
            nparams: 1,
            locals: recipe.locals,
            ret_ty: ty,
            env,
            has: 0,
        });
        ex(EK::Closure(id, recipe.args), sp, f)
    }

    /// Check the initialized value in place, before any later argument and
    /// even if there are no slots. Keep its saved inputs, not the struct.
    fn checked(&mut self, mut check: Expr, r: &mut Recipe) -> Expr {
        let (ty, sp) = (check.ty.clone(), check.sp);
        let EK::Call(_, _, a, _) = &mut check.k else { unreachable!() };
        let ctor = self.constructor(a.pop().unwrap());
        let local = ex(EK::Var("make".into(), 0), sp, ctor.ty.clone());
        let EK::Closure(target, _) = ctor.k else { unreachable!() };
        a.push(ex(EK::Call("array item".into(), sp, vec![local.clone()], Callee::User(target)), sp, ty.clone()));
        let id = self.start + self.made.len();
        let name = format!("{} check_array{}", self.name, self.made.len());
        self.made.push(Func {
            name: name.clone(),
            sp,
            params: vec![],
            ret: None,
            body: vec![Stmt { k: SK::Expr(check), sp }, Stmt { k: SK::Return(Some(local)), sp }],
            is_test: false,
            ext: None,
            nparams: 1,
            locals: vec![ctor.ty.clone()],
            ret_ty: ctor.ty.clone(),
            env: Layout::default(),
            has: 0,
        });
        let saved = ctor.ty.clone();
        let make = r.capture(ex(EK::Call(name, sp, vec![ctor], Callee::User(id)), sp, saved));
        ex(EK::Call("array item".into(), sp, vec![make], Callee::User(target)), sp, ty)
    }

    fn again(&mut self, mut e: Expr, r: &mut Recipe) -> Expr {
        if matches!(e.k, EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_)) {
            return e;
        }
        let (ty, sp) = (e.ty.clone(), e.sp);
        if !self.fresh(&e) {
            let x = r.capture(e);
            return if matches!(ty, Ty::Struct(i) if self.copies[i]) { call("copy", B::Copy, vec![x], sp, ty) } else { x };
        }
        if checked_literal(&e).is_some() {
            return self.checked(e, r);
        }
        match &mut e.k {
            EK::Array(v) | EK::Variant(_, _, v) => {
                for x in v {
                    *x = self.again(std::mem::replace(x, ex(EK::Known, sp, Ty::Void)), r);
                }
            }
            EK::Struct(_, v) => {
                for i in v {
                    i.val = self.again(std::mem::replace(&mut i.val, ex(EK::Known, sp, Ty::Void)), r);
                }
            }
            EK::Map(v) => {
                for (key, val) in v {
                    *key = self.again(std::mem::replace(key, ex(EK::Known, sp, Ty::Void)), r);
                    *val = self.again(std::mem::replace(val, ex(EK::Known, sp, Ty::Void)), r);
                }
            }
            EK::Call(_, _, a, Callee::Builtin(B::Map)) => {
                // A nested array was already lowered. Reuse its prepared inputs,
                // never its resulting rows.
                if let EK::Call(_, _, v, Callee::Builtin(B::Array)) = &a[0].k {
                    if let EK::Closure(target, _) = v[1].k {
                        if target >= self.start {
                            let list = r.capture(a.remove(0));
                            return fill(list, ty, &mut r.locals, target);
                        }
                    }
                }
                let EK::Fun(_, body) = &mut a[1].k else { unreachable!() };
                if self.fresh(body) {
                    let x = std::mem::replace(&mut **body, ex(EK::Known, sp, Ty::Void));
                    **body = self.constructor(x);
                    let EK::Closure(target, _) = body.k else { unreachable!() };
                    e.ty = Ty::Arr(Box::new(body.ty.clone()));
                    let list = r.capture(e);
                    return fill(list, ty, &mut r.locals, target);
                }
                return call("copy", B::Copy, vec![r.capture(e)], sp, ty);
            }
            // copy, slice, filter and the other shallow constructors preserve
            // their elements. Take the snapshot before evaluating later calls.
            _ => return call("copy", B::Copy, vec![r.capture(e)], sp, ty),
        }
        e
    }
}
