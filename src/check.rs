//! Name resolution and type checking. Reports every error it finds and
//! attaches a ready-to-apply fix when there is one obvious repair.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::HashMap;

struct Local {
    name: String,
    id: usize,
    mutable: bool,
    /// span of the `let` keyword, so a fix can turn it into `var`
    kw: Option<Span>,
}

pub struct Checker<'a> {
    src: &'a str,
    pub errs: Vec<Diag>,
    structs: Vec<(String, Vec<(String, Ty)>)>,
    snames: HashMap<String, usize>,
    funcs: HashMap<String, (usize, Vec<Ty>, Ty)>,
    locals: Vec<Ty>,
    scopes: Vec<Vec<Local>>,
    ret: Ty,
    loops: usize,
}

fn dist(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let d = prev + (ca != b[j]) as usize;
            prev = row[j + 1];
            row[j + 1] = d.min(prev + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}
/// The one clearly closest name, if any. Ties give no suggestion.
fn nearest<'x>(n: &str, all: impl Iterator<Item = &'x str>) -> Option<String> {
    let max = (n.len() / 3).max(1);
    let mut c: Vec<(usize, &str)> = all.map(|x| (dist(n, x), x)).filter(|x| x.0 <= max && x.0 < n.len()).collect();
    c.sort();
    c.dedup();
    match c.as_slice() {
        [a] => Some(a.1.into()),
        [a, b, ..] if a.0 < b.0 => Some(a.1.into()),
        _ => None,
    }
}

/// Is `n` surely a misspelling of `x`? Short words and numbered names such as
/// `dx`/`dy`, `sum`/`num` or `item1`/`item2` are more often two different things,
/// so those get a hint in the message but no automatic fix.
fn misspelt(n: &str, x: &str) -> bool {
    let digits = |s: &str| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
    let (a, b): (Vec<&str>, Vec<&str>) = (n.split('_').collect(), x.split('_').collect());
    let words = if a.len() == b.len() { a.iter().zip(&b).all(|(a, b)| a == b || a.len() > 3) } else { n.len() > 3 };
    words && digits(n) == digits(x)
}
/// Does this int expression divide? Then `float(...)` around it would hide a lost fraction.
fn divides(e: &Expr) -> bool {
    match &e.k {
        EK::Bin(op, l, r) => *op == Op::Div || divides(l) || divides(r),
        EK::Neg(x) => divides(x),
        _ => false,
    }
}

fn returns(b: &[Stmt]) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Return(_) => true,
        SK::Expr(e) => is_exit(e),
        SK::If(_, a, b) => returns(a) && returns(b),
        SK::While(Expr { k: EK::Bool(true), .. }, body) => !breaks(body),
        _ => false,
    })
}
/// `exit(..)` never comes back, so it ends a function like `return`.
fn is_exit(e: &Expr) -> bool {
    matches!(&e.k, EK::Call(n, ..) if n == "exit")
}
fn breaks(b: &[Stmt]) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Break => true,
        SK::If(_, a, b) => breaks(a) || breaks(b),
        _ => false,
    })
}

pub fn check(src: &str, p: &mut Prog) -> Vec<Diag> {
    let mut c = Checker {
        src,
        errs: vec![],
        structs: vec![],
        snames: HashMap::new(),
        funcs: HashMap::new(),
        locals: vec![],
        scopes: vec![],
        ret: Ty::Void,
        loops: 0,
    };
    for (i, s) in p.structs.iter().enumerate() {
        if matches!(s.name.as_str(), "int" | "float" | "bool" | "str") || c.snames.insert(s.name.clone(), i).is_some() {
            c.err("E004", s.sp, format!("type `{}` is already defined", s.name));
        }
        c.structs.push((s.name.clone(), vec![]));
    }
    for (i, s) in p.structs.iter_mut().enumerate() {
        for (n, sp, t) in &s.fields {
            let ty = c.ty(t);
            if c.structs[i].1.iter().any(|f| f.0 == *n) {
                c.err("E004", *sp, format!("field `{n}` is already defined"));
            }
            s.tys.push(ty.clone());
            c.structs[i].1.push((n.clone(), ty));
        }
    }
    for (i, f) in p.funcs.iter_mut().enumerate() {
        let ps: Vec<Ty> = f.params.iter().map(|x| c.ty(&x.2)).collect();
        f.ret_ty = f.ret.as_ref().map_or(Ty::Void, |t| c.ty(t));
        f.nparams = ps.len();
        f.locals = ps.clone();
        if f.is_test {
            continue;
        }
        if BUILTINS.iter().any(|b| b.0 == f.name) {
            c.err("E004", f.sp, format!("`{}` is a built-in function; pick another name", f.name));
        } else if c.funcs.contains_key(&f.name) {
            c.err("E004", f.sp, format!("function `{}` is already defined", f.name));
        } else {
            c.funcs.insert(f.name.clone(), (i, ps, f.ret_ty.clone()));
        }
        if f.name == "main" && (f.nparams > 0 || f.ret_ty != Ty::Void) {
            c.err("E004", f.sp, "`main` takes no parameters and returns nothing");
        }
    }
    for f in p.funcs.iter_mut() {
        c.func(f);
    }
    c.errs
}

impl<'a> Checker<'a> {
    fn err(&mut self, code: &'static str, sp: Span, m: impl Into<String>) {
        self.errs.push(Diag::new(code, sp, m));
    }
    fn text(&self, sp: Span) -> &'a str {
        &self.src[sp.s..sp.e]
    }
    fn name(&self, t: &Ty) -> String {
        match t {
            Ty::Int => "int".into(),
            Ty::Float => "float".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "str".into(),
            Ty::Void => "nothing".into(),
            Ty::Arr(t) => format!("[{}]", self.name(t)),
            Ty::Struct(i) => self.structs[*i].0.clone(),
            Ty::Err => "unknown".into(),
        }
    }
    fn ty(&mut self, t: &TyEx) -> Ty {
        match t {
            TyEx::Arr(t) => Ty::Arr(Box::new(self.ty(t))),
            TyEx::Name(n, sp) => match n.as_str() {
                "int" => Ty::Int,
                "float" => Ty::Float,
                "bool" => Ty::Bool,
                "str" => Ty::Str,
                _ => {
                    if let Some(i) = self.snames.get(n) {
                        return Ty::Struct(*i);
                    }
                    let mut sure = true;
                    let alias = match n.as_str() {
                        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize" | "Int" | "integer" | "long" => Some("int".to_string()),
                        "f32" | "f64" | "double" | "Float" | "number" => Some("float".into()),
                        "String" | "string" | "Str" => Some("str".into()),
                        "boolean" | "Bool" => Some("bool".into()),
                        _ => {
                            let x = nearest(n, self.snames.keys().map(|s| s.as_str()).chain(["int", "float", "bool", "str"]));
                            sure = x.as_ref().is_some_and(|x| misspelt(n, x));
                            x
                        }
                    };
                    let mut d = Diag::new("E005", *sp, format!("unknown type `{n}`"));
                    if let Some(a) = alias {
                        d.msg += &format!("; did you mean `{a}`?");
                        if sure {
                            d = d.fix(sp.s, sp.e, a);
                        }
                    }
                    self.errs.push(d);
                    Ty::Err
                }
            },
        }
    }

    fn declare(&mut self, n: &str, sp: Span, ty: Ty, mutable: bool, kw: Option<Span>) -> usize {
        if self.scopes.last().unwrap().iter().any(|l| l.name == n) {
            self.err("E004", sp, format!("`{n}` is already defined in this block; pick another name"));
        }
        let id = self.locals.len();
        self.locals.push(ty);
        self.scopes.last_mut().unwrap().push(Local { name: n.into(), id, mutable, kw });
        id
    }

    fn func(&mut self, f: &mut Func) {
        self.locals.clear();
        self.scopes = vec![vec![]];
        self.ret = f.ret_ty.clone();
        self.loops = 0;
        for (i, (n, sp, _)) in f.params.iter().enumerate() {
            self.declare(n, *sp, f.locals[i].clone(), false, None);
        }
        // `fn f() -> int { x + 1 }`: the Rust habit of leaving out `return`
        if f.ret_ty != Ty::Void {
            let last = match f.body.last() {
                // a call that cannot be the result, such as print(x), is an ordinary statement
                Some(Stmt { k: SK::Expr(Expr { k: EK::Call(n, ..), .. }), .. })
                    if self.funcs.get(n).map_or(matches!(n.as_str(), "print" | "push" | "write_file" | "exit"), |x| x.2 != f.ret_ty) => None,
                Some(Stmt { k: SK::Expr(e), .. }) => Some(e.sp),
                _ => None,
            };
            if let Some(sp) = last {
                let d = Diag::new("E008", sp, "the last value is not returned automatically; write `return`");
                self.errs.push(d.fix(sp.s, sp.s, "return "));
                let Some(Stmt { k: SK::Expr(e), sp }) = f.body.pop() else { unreachable!() };
                f.body.push(Stmt { k: SK::Return(Some(e)), sp });
            }
        }
        self.block(&mut f.body);
        if f.ret_ty != Ty::Void && !returns(&f.body) {
            self.err("E008", f.sp, format!("`{}` can end without returning {}", f.name, self.name(&f.ret_ty)));
        }
        f.locals = self.locals.clone();
    }

    fn block(&mut self, b: &mut [Stmt]) {
        self.scopes.push(vec![]);
        for s in b.iter_mut() {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    /// Check `e` and require type `want`.
    fn want(&mut self, e: &mut Expr, want: &Ty, what: &str) {
        self.expr(e, Some(want));
        self.same(e, want, what);
    }
    fn same(&mut self, e: &Expr, want: &Ty, what: &str) {
        if e.ty == *want || has_err(&e.ty) || has_err(want) {
            return;
        }
        let d = Diag::new("E006", e.sp, format!("{what} must be {}, found {}", self.name(want), self.name(&e.ty)));
        let d = self.conv(d, e, want);
        self.errs.push(d);
    }
    /// Attach a conversion fix when one exists.
    fn conv(&self, d: Diag, e: &Expr, want: &Ty) -> Diag {
        let t = self.text(e.sp);
        let t = if e.paren { &t[1..t.len() - 1] } else { t };
        // `return(x)` must not become `returnfloat(x)`
        let glued = self.src[..e.sp.s].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let sep = if glued { " " } else { "" };
        let wrap = |f: &str| format!("{sep}{f}({t})");
        match (&e.ty, want) {
            (Ty::Int, Ty::Float) => {
                if let EK::Int(v) = e.k {
                    return d.fix(e.sp.s, e.sp.e, format!("{sep}{v}.0"));
                }
                if divides(e) {
                    let mut d = d;
                    d.msg += "; `/` on ints drops the fraction: write float(a) / float(b) to keep it, or float(a / b)";
                    return d;
                }
                d.fix(e.sp.s, e.sp.e, wrap("float"))
            }
            // int(3.7) would silently be 3
            (Ty::Float, Ty::Int) if matches!(e.k, EK::Float(v) if v.fract() != 0.0) => d,
            (Ty::Float, Ty::Int) => d.fix(e.sp.s, e.sp.e, wrap("int")),
            (Ty::Int | Ty::Float | Ty::Bool, Ty::Str) => d.fix(e.sp.s, e.sp.e, wrap("str")),
            _ => d,
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let sp = s.sp;
        match &mut s.k {
            SK::Let(n, nsp, kw, mutable, t, e, id) => {
                let ty = match t {
                    Some(t) => {
                        let ty = self.ty(t);
                        self.want(e, &ty, &format!("`{n}`"));
                        ty
                    }
                    None => {
                        self.expr(e, None);
                        if e.ty == Ty::Void {
                            self.err("E006", e.sp, "this call returns nothing, so it cannot be stored");
                        }
                        if e.ty == Ty::Void { Ty::Err } else { e.ty.clone() }
                    }
                };
                *id = self.declare(n, *nsp, ty, *mutable, if *mutable { None } else { Some(*kw) });
            }
            SK::Assign(l, op, r) => {
                self.expr(l, None);
                match &l.k {
                    EK::Var(n, _) => {
                        let hit = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n);
                        if let Some(v) = hit.filter(|v| !v.mutable) {
                            let mut d = Diag::new("E007", l.sp, format!("`{n}` cannot be changed; declare it with `var`"));
                            match v.kw {
                                Some(k) => {
                                    // one error per variable is enough: after the fix all assignments are legal
                                    if self.errs.iter().any(|e| e.code == "E007" && e.fix.as_ref().is_some_and(|f| f.s == k.s)) {
                                        d.fix = None;
                                        self.want_assign(l, *op, r);
                                        return;
                                    }
                                    d = d.fix(k.s, k.e, "var");
                                }
                                None => d.msg = format!("`{n}` is a parameter or loop variable and cannot be changed; copy it into a `var`"),
                            }
                            self.errs.push(d);
                        }
                    }
                    EK::Index(a, _) if a.ty == Ty::Str => self.err("E007", l.sp, "strings cannot be changed; build a new one"),
                    EK::Index(..) | EK::Field(..) => {}
                    _ => self.err("E007", l.sp, "only a variable, a field or an array item can be assigned"),
                }
                self.want_assign(l, *op, r);
            }
            SK::Expr(e) => {
                self.expr(e, None);
                if !matches!(e.k, EK::Call(..)) {
                    let m = if matches!(e.k, EK::Bin(Op::Eq, ..)) { "this comparison is unused; use `=` to assign" } else { "this value is unused; only calls can stand alone" };
                    self.err("E008", e.sp, m);
                }
            }
            SK::If(c, a, b) => {
                self.want(c, &Ty::Bool, "a condition");
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => {
                self.want(c, &Ty::Bool, "a condition");
                self.loops += 1;
                self.block(b);
                self.loops -= 1;
            }
            SK::For(n, nsp, a, b, body, id) => {
                self.want(a, &Ty::Int, "a range start");
                self.want(b, &Ty::Int, "a range end");
                self.scopes.push(vec![]);
                *id = self.declare(n, *nsp, Ty::Int, false, None);
                self.loops += 1;
                self.block(body);
                self.loops -= 1;
                self.scopes.pop();
            }
            SK::Return(e) => {
                let ret = self.ret.clone();
                match (e, ret) {
                    (None, Ty::Void) => {}
                    (None, t) => self.err("E006", sp, format!("`return` needs a value of type {}", self.name(&t))),
                    (Some(e), Ty::Void) => {
                        self.expr(e, None);
                        self.err("E006", e.sp, "this function returns nothing; add `-> type` to its header or remove the value");
                    }
                    (Some(e), t) => self.want(e, &t, "the returned value"),
                }
            }
            SK::Break | SK::Continue => {
                if self.loops == 0 {
                    self.err("E008", sp, "`break` and `continue` work only inside a loop");
                }
            }
            SK::Assert(e) => self.want(e, &Ty::Bool, "an assertion"),
        }
    }

    fn want_assign(&mut self, l: &Expr, op: Option<Op>, r: &mut Expr) {
        if let Some(op) = op {
            let ok = matches!(l.ty, Ty::Int | Ty::Float | Ty::Err) || (l.ty == Ty::Str && op == Op::Add);
            if !ok {
                self.err("E006", l.sp, format!("this operator does not work on {}", self.name(&l.ty)));
            } else if l.ty == Ty::Float && op == Op::Rem {
                self.err("E006", l.sp, "`%` works only on int");
            }
        }
        self.want(r, &l.ty.clone(), "the assigned value");
    }

    fn expr(&mut self, e: &mut Expr, hint: Option<&Ty>) {
        e.ty = self.infer(e, hint);
    }

    fn infer(&mut self, e: &mut Expr, hint: Option<&Ty>) -> Ty {
        let sp = e.sp;
        match &mut e.k {
            EK::Int(_) => Ty::Int,
            EK::Float(_) => Ty::Float,
            EK::Bool(_) => Ty::Bool,
            EK::Str(_) => Ty::Str,
            EK::Var(n, id) => {
                if let Some(l) = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n) {
                    *id = l.id;
                    return self.locals[l.id].clone();
                }
                let near = match n.as_str() {
                    "True" => Some("true".to_string()),
                    "False" => Some("false".into()),
                    _ => nearest(n, self.scopes.iter().flatten().map(|l| l.name.as_str())),
                };
                let mut d = Diag::new("E005", sp, format!("unknown name `{n}`"));
                if matches!(n.as_str(), "None" | "null" | "nil") {
                    d.msg = "Fledge has no null; use an empty array, a flag or a special value".into();
                } else if self.funcs.contains_key(n) {
                    d.msg = format!("`{n}` is a function; call it with ( )");
                } else if let Some(x) = near {
                    d.msg += &format!("; did you mean `{x}`?");
                    if misspelt(n, &x) {
                        d = d.fix(sp.s, sp.e, x);
                    }
                }
                self.errs.push(d);
                Ty::Err
            }
            EK::Neg(x) => {
                self.expr(x, hint);
                if !matches!(x.ty, Ty::Int | Ty::Float | Ty::Err) {
                    self.err("E006", sp, format!("`-` needs a number, found {}", self.name(&x.ty)));
                    return Ty::Err;
                }
                x.ty.clone()
            }
            EK::Not(x) => {
                self.want(x, &Ty::Bool, "the value after `!`");
                Ty::Bool
            }
            EK::Bin(op, l, r) => self.bin(*op, l, r, sp),
            EK::Index(a, i) => {
                self.expr(a, None);
                self.want(i, &Ty::Int, "an index");
                match &a.ty {
                    Ty::Arr(t) => (**t).clone(),
                    Ty::Str => Ty::Int,
                    Ty::Err => Ty::Err,
                    t => {
                        self.err("E006", a.sp, format!("only arrays and strings can be indexed, found {}", self.name(t)));
                        Ty::Err
                    }
                }
            }
            EK::Field(x, n, nsp, idx) => {
                self.expr(x, None);
                match x.ty.clone() {
                    Ty::Struct(s) => {
                        if let Some(i) = self.structs[s].1.iter().position(|f| f.0 == *n) {
                            *idx = i;
                            return self.structs[s].1[i].1.clone();
                        }
                        let fs: Vec<&str> = self.structs[s].1.iter().map(|f| f.0.as_str()).collect();
                        let mut d = Diag::new("E005", *nsp, format!("{} has no field `{n}`; fields: {}", self.structs[s].0, fs.join(", ")));
                        if let Some(x) = nearest(n, fs.into_iter()).filter(|x| misspelt(n, x)) {
                            d = d.fix(nsp.s, nsp.e, x);
                        }
                        self.errs.push(d);
                    }
                    Ty::Err => {}
                    t => {
                        let mut d = Diag::new("E005", *nsp, format!("{} has no fields", self.name(&t)));
                        if matches!(n.as_str(), "len" | "length" | "size") && matches!(t, Ty::Arr(_) | Ty::Str) {
                            d.msg = "use len(value)".into();
                            d = d.fix(sp.s, sp.e, format!("len({})", self.text(x.sp)));
                        }
                        self.errs.push(d);
                    }
                }
                Ty::Err
            }
            EK::Array(v) => {
                let mut el = match hint {
                    Some(Ty::Arr(t)) => Some((**t).clone()),
                    _ => None,
                };
                for x in v.iter_mut() {
                    match &el {
                        Some(t) => self.want(x, &t.clone(), "an array item"),
                        None => {
                            self.expr(x, None);
                            if x.ty == Ty::Void {
                                self.err("E006", x.sp, "this call returns nothing");
                                x.ty = Ty::Err;
                            }
                            el = Some(x.ty.clone());
                        }
                    }
                }
                match el {
                    Some(t) => Ty::Arr(Box::new(t)),
                    None => {
                        self.err("E006", sp, "an empty array needs a type: var items: [int] = []");
                        Ty::Err
                    }
                }
            }
            EK::Struct(n, inits) => {
                let Some(&si) = self.snames.get(n.as_str()) else {
                    let mut d = Diag::new("E005", sp, format!("unknown struct `{n}`"));
                    if let Some(x) = nearest(n, self.snames.keys().map(|s| s.as_str())) {
                        d.msg += &format!("; did you mean `{x}`?");
                        if misspelt(n, &x) {
                            d = d.fix(sp.s, sp.s + n.len(), x);
                        }
                    }
                    self.errs.push(d);
                    for i in inits.iter_mut() {
                        self.expr(&mut i.val, None);
                    }
                    return Ty::Err;
                };
                let fields = self.structs[si].1.clone();
                let mut seen = vec![false; fields.len()];
                let mut typo = false;
                for i in inits.iter_mut() {
                    match fields.iter().position(|f| f.0 == i.name) {
                        Some(k) => {
                            i.idx = k;
                            if std::mem::replace(&mut seen[k], true) {
                                self.err("E004", i.sp, format!("field `{}` is set twice", i.name));
                            }
                            self.want(&mut i.val, &fields[k].1, &format!("field `{}`", i.name));
                        }
                        None => {
                            typo = true;
                            let mut d = Diag::new("E005", i.sp, format!("{n} has no field `{}`", i.name));
                            if let Some(x) = nearest(&i.name, fields.iter().map(|f| f.0.as_str())).filter(|x| misspelt(&i.name, x)) {
                                d = d.fix(i.sp.s, i.sp.e, x);
                            }
                            self.errs.push(d);
                            self.expr(&mut i.val, None);
                        }
                    }
                }
                let miss: Vec<String> = fields.iter().zip(&seen).filter(|x| !x.1).map(|x| format!("{}: {}", x.0 .0, self.name(&x.0 .1))).collect();
                if !miss.is_empty() && !typo {
                    self.err("E006", sp, format!("missing fields in {n}: {}", miss.join(", ")));
                }
                Ty::Struct(si)
            }
            EK::Call(n, nsp, args, callee) => {
                if let Some((i, ps, ret)) = self.funcs.get(n.as_str()).cloned() {
                    *callee = Callee::User(i);
                    if ps.len() != args.len() {
                        let sig: Vec<String> = ps.iter().map(|t| self.name(t)).collect();
                        self.err("E006", sp, format!("{n}({}) takes {} argument(s), got {}", sig.join(", "), ps.len(), args.len()));
                    }
                    for (k, a) in args.iter_mut().enumerate() {
                        match ps.get(k) {
                            Some(t) => self.want(a, t, &format!("argument {} of `{n}`", k + 1)),
                            None => self.expr(a, None),
                        }
                    }
                    return ret;
                }
                if let Some(&(_, b, cnt)) = BUILTINS.iter().find(|b| b.0 == n) {
                    *callee = Callee::Builtin(b);
                    if cnt != args.len() {
                        for a in args.iter_mut() {
                            self.expr(a, None);
                        }
                        self.err("E006", sp, format!("`{n}` takes {cnt} argument(s), got {}", args.len()));
                        return Ty::Err;
                    }
                    return self.builtin(b, n, args, hint);
                }
                for a in args.iter_mut() {
                    self.expr(a, None);
                }
                let mut sure = true;
                let near = match n.as_str() {
                    "println" | "printf" | "echo" => Some("print".to_string()),
                    "to_string" | "string" | "String" => Some("str".into()),
                    "length" | "size" => Some("len".into()),
                    "append" => Some("push".into()),
                    _ => {
                        let x = nearest(n, self.funcs.keys().map(|s| s.as_str()).chain(BUILTINS.iter().map(|b| b.0)));
                        sure = x.as_ref().is_some_and(|x| misspelt(n, x));
                        x
                    }
                };
                let mut d = Diag::new("E005", *nsp, format!("unknown function `{n}`"));
                if let Some(x) = near {
                    d.msg += &format!("; did you mean `{x}`?");
                    if sure {
                        d = d.fix(nsp.s, nsp.e, x);
                    }
                }
                self.errs.push(d);
                Ty::Err
            }
        }
    }

    fn bin(&mut self, op: Op, l: &mut Expr, r: &mut Expr, sp: Span) -> Ty {
        if matches!(op, Op::And | Op::Or) {
            self.want(l, &Ty::Bool, "the left side");
            self.want(r, &Ty::Bool, "the right side");
            return Ty::Bool;
        }
        self.expr(l, None);
        self.expr(r, None);
        let out = |t: &Ty| if op.is_cmp() { Ty::Bool } else { t.clone() };
        if has_err(&l.ty) || has_err(&r.ty) {
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        if l.ty != r.ty {
            let d = Diag::new("E006", sp, format!("both sides must have the same type, found {} and {}", self.name(&l.ty), self.name(&r.ty)));
            // convert towards float, or towards str for `+`
            let d = match (&l.ty, &r.ty) {
                _ if matches!(op, Op::Rem | Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr) => d, // int only
                (Ty::Int, Ty::Float) => self.conv(d, l, &Ty::Float),
                (Ty::Float, Ty::Int) => self.conv(d, r, &Ty::Float),
                (Ty::Str, Ty::Int | Ty::Float | Ty::Bool) if op == Op::Add => self.conv(d, r, &Ty::Str),
                (Ty::Int | Ty::Float | Ty::Bool, Ty::Str) if op == Op::Add => self.conv(d, l, &Ty::Str),
                _ => d,
            };
            self.errs.push(d);
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        let ok = match op {
            Op::Add => matches!(l.ty, Ty::Int | Ty::Float | Ty::Str),
            Op::Sub | Op::Mul | Op::Div | Op::Lt | Op::Le | Op::Gt | Op::Ge => matches!(l.ty, Ty::Int | Ty::Float),
            Op::Eq | Op::Ne => matches!(l.ty, Ty::Int | Ty::Float | Ty::Str | Ty::Bool),
            _ => l.ty == Ty::Int,
        };
        if !ok {
            let m = format!("this operator does not work on {}", self.name(&l.ty));
            self.err("E006", sp, m);
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        out(&l.ty)
    }

    fn builtin(&mut self, b: B, n: &str, a: &mut [Expr], hint: Option<&Ty>) -> Ty {
        let arg = |k: usize| format!("argument {k} of `{n}`");
        match b {
            B::Print | B::Str => {
                self.expr(&mut a[0], None);
                if matches!(a[0].ty, Ty::Arr(_) | Ty::Struct(_) | Ty::Void) {
                    self.err("E006", a[0].sp, format!("`{n}` takes int, float, bool or str, found {}", self.name(&a[0].ty)));
                }
                if b == B::Print { Ty::Void } else { Ty::Str }
            }
            B::Len => {
                self.expr(&mut a[0], None);
                if !matches!(a[0].ty, Ty::Arr(_) | Ty::Str | Ty::Err) {
                    self.err("E006", a[0].sp, format!("`len` takes an array or str, found {}", self.name(&a[0].ty)));
                }
                Ty::Int
            }
            B::Push => {
                self.expr(&mut a[0], None);
                match a[0].ty.clone() {
                    Ty::Arr(t) => self.want(&mut a[1], &t, "the pushed value"),
                    t => {
                        self.expr(&mut a[1], None);
                        if t != Ty::Err {
                            self.err("E006", a[0].sp, format!("`push` needs an array, found {}", self.name(&t)));
                        }
                    }
                }
                Ty::Void
            }
            B::Pop => {
                self.expr(&mut a[0], None);
                match a[0].ty.clone() {
                    Ty::Arr(t) => *t,
                    Ty::Err => Ty::Err,
                    t => {
                        self.err("E006", a[0].sp, format!("`pop` needs an array, found {}", self.name(&t)));
                        Ty::Err
                    }
                }
            }
            B::Array => {
                self.want(&mut a[0], &Ty::Int, "the array size");
                match hint {
                    Some(Ty::Arr(t)) => self.want(&mut a[1], t, "the array value"),
                    _ => self.expr(&mut a[1], None),
                }
                if a[1].ty == Ty::Void {
                    self.err("E006", a[1].sp, "this call returns nothing");
                    return Ty::Err;
                }
                Ty::Arr(Box::new(a[1].ty.clone()))
            }
            B::Int | B::Float => {
                self.expr(&mut a[0], None);
                if !matches!(a[0].ty, Ty::Int | Ty::Float | Ty::Str | Ty::Err) {
                    self.err("E006", a[0].sp, format!("`{n}` takes int, float or str, found {}", self.name(&a[0].ty)));
                }
                if b == B::Int { Ty::Int } else { Ty::Float }
            }
            B::Sqrt | B::Floor => {
                self.want(&mut a[0], &Ty::Float, &arg(1));
                Ty::Float
            }
            B::Slice => {
                self.want(&mut a[0], &Ty::Str, &arg(1));
                self.want(&mut a[1], &Ty::Int, &arg(2));
                self.want(&mut a[2], &Ty::Int, &arg(3));
                Ty::Str
            }
            B::Chr => {
                self.want(&mut a[0], &Ty::Int, &arg(1));
                Ty::Str
            }
            B::Args => Ty::Arr(Box::new(Ty::Str)),
            B::ReadInput => Ty::Str,
            B::ReadFile | B::FileExists | B::IsInt | B::IsFloat => {
                self.want(&mut a[0], &Ty::Str, &arg(1));
                if b == B::ReadFile { Ty::Str } else { Ty::Bool }
            }
            B::WriteFile => {
                self.want(&mut a[0], &Ty::Str, &arg(1));
                self.want(&mut a[1], &Ty::Str, &arg(2));
                Ty::Void
            }
            B::Exit => {
                self.want(&mut a[0], &Ty::Int, &arg(1));
                Ty::Void
            }
        }
    }
}

fn has_err(t: &Ty) -> bool {
    match t {
        Ty::Err => true,
        Ty::Arr(t) => has_err(t),
        _ => false,
    }
}
