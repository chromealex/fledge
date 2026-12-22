//! An array of texts that a function only pushes into and then joins once is built as the text itself
//! (spec/memory.md, "Texts joined once"):
//!
//!     let out: [str] = []                 var out = ""
//!     for .. { push(out, x) }       =>    var more = false
//!     let t = join(out, ";")              for .. { if more { out += ";" }  out += x  more = true }
//!                                         let t = out
//!
//! So the program never holds the array and its texts next to the joined text. Only where all of this shows at the
//! place itself: the `let` with `[]`, then only `push(out, x)` statements and, in a later statement of the same block
//! that has no push, the one `join(out, "...")` with a literal separator. Any other use of the variable (a read, a
//! `len`, a closure that captures it, a second join, a push in `parallel` code) keeps the array.
//! Runs for every CPU backend after lift and before values::copies.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

pub fn joins(p: &mut Prog) {
    for f in &mut p.funcs {
        if f.ext.is_some() {
            continue;
        }
        let mut locals = std::mem::take(&mut f.locals);
        block(&mut f.body, &mut locals);
        f.locals = locals;
    }
}

fn block(b: &mut Vec<Stmt>, locals: &mut Vec<Ty>) {
    last_texts(b);
    let mut i = 0;
    while i < b.len() {
        if let Some((id, at, sep)) = candidate(b, i) {
            rewrite(b, i, at, id, &sep, locals);
        }
        i += 1;
    }
    for s in b.iter_mut() {
        for inner in blocks_mut(s) {
            block(inner, locals);
        }
    }
}

/// `let out: [str] = []` at b[i]: the variable, the statement with the join and its separator
fn candidate(b: &[Stmt], i: usize) -> Option<(usize, usize, String)> {
    let SK::Let(_, _, _, _, _, init, id) = &b[i].k else { return None };
    let id = *id;
    if !matches!(&init.k, EK::Array(v) if v.is_empty()) || !matches!(&init.ty, Ty::Arr(t) if **t == Ty::Str) {
        return None;
    }
    let mut join = None;
    for (j, s) in b.iter().enumerate().skip(i + 1) {
        let mut u = Uses::default();
        stmt(s, id, &mut u, false);
        if u.other || u.parallel_push {
            return None;
        }
        if u.joins > 0 {
            // the one join, in a statement of its own block with no push, after every push
            if u.joins > 1 || u.pushes > 0 || join.is_some() {
                return None;
            }
            join = Some((j, u.sep?));
        } else if u.pushes > 0 && join.is_some() {
            return None;
        }
    }
    let (at, sep) = join?;
    Some((id, at, sep))
}

#[derive(Default)]
struct Uses {
    pushes: usize,
    joins: usize,
    sep: Option<String>,
    /// a use that is neither a push statement nor the join
    other: bool,
    parallel_push: bool,
}

fn stmt(s: &Stmt, id: usize, u: &mut Uses, parallel: bool) {
    if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push)), .. }) = &s.k {
        if is(&a[0], id) {
            u.pushes += 1;
            u.parallel_push |= parallel;
            expr(&a[1], id, u);
            return;
        }
    }
    if let SK::Let(.., v) | SK::For(.., v) | SK::Each(.., v) = &s.k {
        if *v == id {
            u.other = true; // a second `let` of the same local: not this simple shape
        }
    }
    for (e, _) in exprs(s) {
        expr(e, id, u);
    }
    let parallel = parallel || matches!(s.k, SK::Conc(_));
    for inner in blocks(s) {
        for s in inner {
            stmt(s, id, u, parallel);
        }
    }
}

fn expr(e: &Expr, id: usize, u: &mut Uses) {
    match &e.k {
        EK::Var(_, v) if *v == id => u.other = true,
        EK::Call(_, _, a, Callee::Builtin(B::Join)) if is(&a[0], id) => {
            u.joins += 1;
            match &a[1].k {
                EK::Str(s) => u.sep = Some(s.clone()),
                _ => u.other = true,
            }
        }
        _ => parts(e, &mut |x| expr(x, id, u)),
    }
}

fn is(e: &Expr, id: usize) -> bool {
    matches!(e.k, EK::Var(_, v) if v == id)
}

fn ex(k: EK, sp: crate::diag::Span, ty: Ty) -> Expr {
    Expr { k, sp, ty, paren: false, height: 1, rg: ANY }
}

fn rewrite(b: &mut Vec<Stmt>, i: usize, at: usize, id: usize, sep: &str, locals: &mut Vec<Ty>) {
    let SK::Let(name, nsp, lsp, mutable, ty, init, _) = &mut b[i].k else { unreachable!() };
    let sp = init.sp;
    *mutable = true;
    *ty = None;
    *init = ex(EK::Str(String::new()), sp, Ty::Str);
    locals[id] = Ty::Str;
    let (text, nsp, lsp) = (name.clone(), *nsp, *lsp);
    let var = |sp| ex(EK::Var(text.clone(), id), sp, Ty::Str);
    // the flag: a separator goes before every text but the first
    let flag = (!sep.is_empty()).then(|| {
        locals.push(Ty::Bool);
        (locals.len() - 1, format!("{text} more"))
    });
    for s in &mut b[i + 1..at] {
        pushes(s, id, &var, sep, &flag);
    }
    // join(out, sep) is the text
    each_expr(&mut b[at], &mut |e| {
        if let EK::Call(_, _, a, Callee::Builtin(B::Join)) = &e.k {
            if is(&a[0], id) {
                *e = Expr { paren: e.paren, ..var(e.sp) };
            }
        }
    });
    if let Some((m, n)) = flag {
        let s = Stmt { k: SK::Let(n, nsp, lsp, true, None, ex(EK::Bool(false), sp, Ty::Bool), m), sp: b[i].sp };
        b.insert(i + 1, s);
    }
}

fn pushes(s: &mut Stmt, id: usize, var: &dyn Fn(crate::diag::Span) -> Expr, sep: &str, flag: &Option<(usize, String)>) {
    if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Push)), sp, .. }) = &mut s.k {
        if is(&a[0], id) {
            let sp = *sp;
            let x = a.pop().unwrap();
            let add = |x: Expr| Stmt { k: SK::Assign(var(sp), Some(Op::Add), x), sp };
            let mut v = vec![];
            if let Some((m, n)) = flag {
                let f = |sp| ex(EK::Var(n.clone(), *m), sp, Ty::Bool);
                v.push(Stmt { k: SK::If(f(sp), vec![add(ex(EK::Str(sep.into()), sp, Ty::Str))], vec![]), sp });
                v.push(add(x));
                v.push(Stmt { k: SK::Assign(f(sp), None, ex(EK::Bool(true), sp, Ty::Bool)), sp });
            } else {
                v.push(add(x));
            }
            s.k = SK::If(ex(EK::Bool(true), sp, Ty::Bool), v, vec![]);
            return;
        }
    }
    for inner in blocks_mut(s) {
        for s in inner.iter_mut() {
            pushes(s, id, var, sep, flag);
        }
    }
}

fn each_expr(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr)) {
    crate::lift::each_expr(std::slice::from_mut(s), f);
}

/// The blocks directly inside a statement, as `fast::blocks`
fn blocks_mut(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match &mut s.k {
        SK::If(_, a, b) => vec![a, b],
        SK::While(_, b) | SK::For(.., b, _) | SK::Each(.., b, _) => vec![b],
        SK::Conc(c) => match &mut **c {
            Conc::For { body, .. } | Conc::Lock { body, .. } => vec![body],
            Conc::Block { .. } => vec![],
        },
        SK::Match(m) => m.arms.iter_mut().map(|a| &mut a.body).collect(),
        SK::Let(.., e, _) | SK::Return(Some(e)) | SK::Assign(_, _, e) => match &mut e.k {
            EK::Match(m) => m.arms.iter_mut().map(|a| &mut a.body).collect(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// Marks a variable read that is the last use of a text that only its variable has (`last_texts`): `fast::fresh_text`
/// takes it as a text that nothing else knows, so `trim`, `upper`, `lower`, `replace` and `split` may use its buffer.
pub const LAST: char = '\u{1}';

/// `var csv = ""`, then only `csv += x` and `len(csv)`, then one `trim(csv)` (or `upper`, `lower`, `replace`) in a later
/// statement of the same block, and no other use: that call gets the text's own buffer. The value starts as a short
/// literal, so a text that the program has elsewhere is never the variable's value, and `+=` gives it a buffer of its
/// own (a short literal is copied by `tn_strip_own` and the others).
fn last_texts(b: &mut [Stmt]) {
    for i in 0..b.len() {
        let SK::Let(_, _, _, _, _, init, id) = &b[i].k else { continue };
        let id = *id;
        if !matches!(&init.k, EK::Str(s) if s.len() < 64) {
            continue;
        }
        let mut last = None;
        let mut ok = true;
        for (j, s) in b.iter().enumerate().skip(i + 1) {
            let mut u = TextUses::default();
            text_stmt(s, id, &mut u);
            if u.other || u.calls > 1 || u.calls == 1 && (u.appends > 0 || last.is_some()) || u.appends > 0 && last.is_some() {
                ok = false;
                break;
            }
            if u.calls == 1 {
                last = Some(j);
            }
        }
        let (true, Some(j)) = (ok, last) else { continue };
        crate::lift::each_expr(std::slice::from_mut(&mut b[j]), &mut |e| {
            if let EK::Call(_, _, a, Callee::Builtin(B::Trim | B::Replace | B::Upper | B::Lower)) = &mut e.k {
                if let EK::Var(n, v) = &mut a[0].k {
                    if *v == id && !n.ends_with(LAST) {
                        n.push(LAST);
                    }
                }
            }
        });
    }
}

#[derive(Default)]
struct TextUses {
    appends: usize,
    calls: usize,
    other: bool,
}

fn text_stmt(s: &Stmt, id: usize, u: &mut TextUses) {
    if let SK::Assign(l, Some(Op::Add), r) = &s.k {
        if is(l, id) {
            u.appends += 1;
            text_expr(r, id, u);
            return;
        }
    }
    // parallel code: any mention keeps the text as it is
    if matches!(s.k, SK::Conc(_)) {
        let mut t = TextUses::default();
        for (e, _) in exprs(s) {
            text_expr(e, id, &mut t);
        }
        for inner in blocks(s) {
            for s in inner {
                text_stmt(s, id, &mut t);
            }
        }
        u.other |= t.appends + t.calls > 0 || t.other;
        return;
    }
    if let SK::Let(.., v) | SK::For(.., v) | SK::Each(.., v) = &s.k {
        u.other |= *v == id;
    }
    for (e, _) in exprs(s) {
        text_expr(e, id, u);
    }
    for inner in blocks(s) {
        for s in inner {
            text_stmt(s, id, u);
        }
    }
}

fn text_expr(e: &Expr, id: usize, u: &mut TextUses) {
    match &e.k {
        EK::Var(_, v) if *v == id => u.other = true,
        EK::Call(_, _, a, Callee::Builtin(B::Len)) if is(&a[0], id) => {}
        EK::Call(_, _, a, Callee::Builtin(B::Trim | B::Replace | B::Upper | B::Lower)) if is(&a[0], id) => {
            u.calls += 1;
            a[1..].iter().for_each(|x| text_expr(x, id, u));
        }
        _ => parts(e, &mut |x| text_expr(x, id, u)),
    }
}
