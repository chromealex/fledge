//! Release backend: lowers the checked program to C, one temporary per step so
//! evaluation order stays left to right, and lets clang/gcc -O3 optimise it.
use crate::ast::*;
use crate::fast::{unroll, appended, chain, growing, only_reads, Facts, Sure};
use std::collections::HashSet;
use std::fmt::Write;

pub struct C<'a> {
    p: &'a Prog,
    pub o: String,
    pub n: usize,
    /// functions passed to `sort_by`
    less: Vec<usize>,
    pub facts: Facts,
    /// C functions made for inline functions; they stand before the others
    pub top: String,
    /// true while one of these is made
    pub part: bool,
    /// of the current function: types of its variables, and the ones that hold a growing text
    pub locals: &'a [Ty],
    pub grow: HashSet<usize>,
    /// arrays whose length and address are in locals l{n} and d{n}, see `read_heads`
    pub heads: Vec<(String, usize)>,
    sure: Sure,
    /// the current function, and the end of the name that calls to itself use
    next: (usize, String),
    /// type of what the current function returns, if it frees what it made
    tidy: Option<&'a Ty>,
    /// map lookup that `m[k] = ...` can use again: variables of the map and key, and the address of the value
    found: Option<(usize, usize, String)>,
}

pub fn emit(p: &Prog, runtime: &str) -> String {
    let mut c = C {
        p,
        o: String::new(),
        n: 0,
        less: vec![],
        facts: Facts::new(p),
        top: String::new(),
        part: false,
        locals: &[],
        grow: HashSet::new(),
        heads: vec![],
        next: (0, String::new()),
        sure: Sure::new(),
        tidy: None,
        found: None,
    };
    c.o.push_str("#define TN static __attribute__((unused))\n");
    c.o.push_str(runtime);
    c.o.push_str("\nstatic inline int64_t tn_f2i(double x) { if (x != x) return 0; if (x >= 9223372036854775808.0) return INT64_MAX; if (x < -9223372036854775808.0) return INT64_MIN; return (int64_t)x; }\n");
    for s in &p.structs {
        let _ = writeln!(c.o, "typedef struct S_{0} S_{0};", s.name);
    }
    for s in &p.structs {
        let _ = write!(c.o, "struct S_{} {{ ", s.name);
        for (i, t) in s.tys.iter().enumerate() {
            let t = c.ty(t);
            // every field takes 8 bytes, like in the Cranelift backend
            let _ = write!(c.o, "{t} f{i} __attribute__((aligned(8))); ");
        }
        c.o.push_str(if s.tys.is_empty() { "int64_t pad; };\n" } else { "};\n" });
    }
    let fs: Vec<(usize, &Func)> = p.funcs.iter().enumerate().filter(|f| !f.1.is_test).collect();
    for (i, f) in &fs {
        let s = c.sig(*i, f);
        let _ = writeln!(c.o, "{s};");
    }
    let top = c.o.len();
    for (i, f, k) in fs.iter().flat_map(|(i, f)| (0..=unroll(*i, f)).rev().map(move |k| (i, f, k))) {
        // copy k of a recursive function calls copy k + 1, and the last one calls the function itself
        let s = c.sig(*i, f);
        let (s, next) = (s.replacen(&format!("fn{i}("), &format!("fn{i}{}(", copy(k)), 1), copy(k + 1));
        if k > 0 {
            c.o.push_str("__attribute__((always_inline)) inline ");
        }
        c.next = (*i, if k < unroll(*i, f) { next } else { String::new() });
        let _ = writeln!(c.o, "{s} {{");
        for (k, t) in f.locals.iter().enumerate().skip(f.nparams) {
            let t = c.ty(t);
            let _ = writeln!(c.o, "{t} v{k};");
        }
        c.locals = &f.locals;
        c.grow.clear();
        growing(&f.body, false, &mut c.grow);
        let mut own: Vec<_> = c.grow.iter().collect();
        own.sort();
        for k in own {
            let _ = writeln!(c.o, "int own{k} = 0;");
        }
        c.tidy = c.facts.tidy[*i].then_some(&f.ret_ty);
        if c.tidy.is_some() {
            c.line("char *mark = tn_mark();".into());
        }
        c.block(&f.body);
        if c.tidy == Some(&Ty::Void) {
            c.line("tn_release(mark);".into());
        }
        c.o.push_str("}\n");
    }
    c.less.sort();
    c.less.dedup();
    // the runtime calls them with raw bits, so each gets a wrapper with that signature
    let mut w = String::new();
    for i in &c.less {
        let l = &p.funcs[*i].locals;
        let _ = writeln!(w, "static uint8_t less{i}(int64_t a, int64_t b) {{ return fn{i}(({})a, ({})b); }}", c.ty(&l[0]), c.ty(&l[1]));
    }
    w += &c.top;
    c.o.insert_str(top, &w);
    let m = p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap();
    let _ = writeln!(c.o, "int main(int argc, char **argv) {{ tn_init(); tn_set_args(argc, argv); fn{m}(); tn_flush(); return 0; }}");
    c.o
}

impl<'a> C<'a> {
    pub fn ty(&self, t: &Ty) -> String {
        match t {
            Ty::Int => "int64_t".into(),
            Ty::Float => "double".into(),
            Ty::Bool => "uint8_t".into(),
            Ty::Str => "tn_str *".into(),
            Ty::Void => "void".into(),
            Ty::Arr(_) => "tn_arr *".into(),
            Ty::Map(..) => "tn_map *".into(),
            Ty::Struct(i) => format!("S_{} *", self.p.structs[*i].name),
            Ty::Err => unreachable!(),
        }
    }
    fn sig(&self, i: usize, f: &Func) -> String {
        let ps: Vec<String> = (0..f.nparams).map(|k| format!("{} v{k}", self.ty(&f.locals[k]))).collect();
        format!("static {} fn{i}({})", self.ty(&f.ret_ty), if ps.is_empty() { "void".into() } else { ps.join(", ") })
    }
    fn tmp(&mut self, t: &Ty, v: String) -> String {
        self.n += 1;
        let t = self.ty(t);
        let _ = writeln!(self.o, "{t} t{} = {v};", self.n);
        format!("t{}", self.n)
    }
    /// A name that is safe to repeat in the generated text.
    fn atom(&mut self, t: &Ty, v: &str) -> String {
        if v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') { v.into() } else { self.tmp(t, v.into()) }
    }
    /// Arithmetic has no side effects, so short expressions stay inline.
    fn inline(&mut self, t: &Ty, v: String) -> String {
        if v.len() < 120 { format!("({v})") } else { self.tmp(t, v) }
    }
    pub fn line(&mut self, s: String) {
        self.o.push_str(&s);
        self.o.push('\n');
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    /// The value of an expression that is only read, not kept: a growing text needs no copy there.
    fn peek(&mut self, e: &Expr) -> String {
        match e.k {
            EK::Var(_, id) => format!("v{id}"),
            _ => self.expr(e),
        }
    }
    /// The same for a text that is copied at once, so numbers need no memory of their own.
    fn piece(&mut self, e: &Expr) -> String {
        if let EK::Call(_, _, a, Callee::Builtin(B::Str)) = &e.k {
            let f = match a[0].ty {
                Ty::Int => "int",
                Ty::Float => "float",
                _ => return self.peek(e),
            };
            let x = self.expr(&a[0]);
            self.n += 1;
            let n = self.n;
            self.line(format!("_Alignas(8) char b{n}[72];"));
            return self.tmp(&Ty::Str, format!("tn_str_{f}_at(b{n}, {x})"));
        }
        self.peek(e)
    }
    fn concat(&mut self, v: &[String]) -> String {
        match v {
            [x] => x.clone(),
            [a, b] => self.tmp(&Ty::Str, format!("tn_concat({a}, {b})")),
            _ => self.tmp(&Ty::Str, format!("tn_concat_n((tn_str *[]){{ {} }}, {})", v.join(", "), v.len())),
        }
    }
    fn arith(&mut self, op: Op, ty: &Ty, l: &str, r: &str, line: usize) -> String {
        let v = match (op, ty) {
            (Op::Add, Ty::Str) => return self.tmp(ty, format!("tn_concat({l}, {r})")),
            (Op::Div | Op::Rem, Ty::Int) if divisor(r) => format!("{l} {} {r}", if op == Op::Div { "/" } else { "%" }),
            (Op::Div | Op::Rem, Ty::Int) => {
                let (l, r) = (self.atom(ty, l), self.atom(ty, r));
                self.line(format!("if (__builtin_expect({r} == 0, 0)) tn_panic(2, {line}, 0, 0);"));
                self.line(format!("if (__builtin_expect({r} == -1 && {l} == INT64_MIN, 0)) tn_panic(3, {line}, 0, 0);"));
                format!("{l} {} {r}", if op == Op::Div { "/" } else { "%" })
            }
            (Op::Shl, _) => format!("(int64_t)((uint64_t){l} << ({r} & 63))"),
            (Op::Shr, _) => format!("{l} >> ({r} & 63)"),
            _ => {
                let o = match op {
                    Op::Add => "+", Op::Sub => "-", Op::Mul => "*", Op::Div => "/",
                    Op::BitAnd => "&", Op::BitOr => "|", Op::BitXor => "^", _ => unreachable!(),
                };
                format!("{l} {o} {r}")
            }
        };
        self.inline(ty, v)
    }
    /// address of an array item, after the bounds check
    fn item(&mut self, a: &Expr, i: &Expr, t: &Ty, line: usize) -> String {
        let av = self.expr(a);
        let iv = self.expr(i);
        self.item_at(&av, &iv, t, line)
    }
    fn item_at(&mut self, av: &str, iv: &str, t: &Ty, line: usize) -> String {
        let iv = self.atom(&Ty::Int, iv);
        if let Some(h) = self.head(av) {
            self.line(format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t)l{h}, 0)) tn_panic(1, {line}, {iv}, l{h});"));
            return format!("(({} *)d{h})[{iv}]", self.ty(t));
        }
        self.line(format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t){av}->len, 0)) tn_panic(1, {line}, {iv}, {av}->len);"));
        format!("(({} *){av}->p)[{iv}]", self.ty(t))
    }

    /// key and key kind, as the map functions of the runtime take them
    fn key(&self, t: &Ty, k: &str) -> String {
        format!("(int64_t){k}, {}", (*t == Ty::Str) as i32)
    }

    /// For a loop that can free what each round made: sets the mark, and gives the code for the start of a round
    /// and after the loop.
    fn cleaner(&mut self, cond: Option<&Expr>, body: &[Stmt]) -> String {
        if !self.facts.cleans(cond, body) {
            return String::new();
        }
        self.n += 1;
        let n = self.n;
        self.line(format!("char *m{n} = tn_mark();"));
        format!("tn_release(m{n});")
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Let(_, _, _, _, _, e, id) => {
                let v = self.expr(e);
                self.line(format!("v{id} = {v};"));
                if self.grow.contains(id) {
                    self.line(format!("own{id} = 0;"));
                }
            }
            SK::Assign(l, op, r) => {
                // left side first, then the value, then the bounds check and store
                let ln = l.sp.line;
                if let EK::Var(_, id) = l.k {
                    if self.grow.contains(&id) {
                        if let Some(x) = appended(id, *op, r) {
                            let mut v: Vec<String> = x.iter().map(|x| self.piece(x)).collect();
                            if v.len() > 1 && v.contains(&format!("v{id}")) {
                                v = vec![self.concat(&v)]; // the variable changes with the first piece
                            }
                            for x in v {
                                self.line(format!("v{id} = tn_append(v{id}, own{id}, {x}); own{id} = 1;"));
                            }
                        } else {
                            let v = self.expr(r);
                            self.line(format!("v{id} = {v}; own{id} = 0;"));
                        }
                        return;
                    }
                }
                let place = match &l.k {
                    EK::Var(_, id) => format!("v{id}"),
                    EK::Field(x, _, _, i) => {
                        let x = self.expr(x);
                        format!("{x}->f{i}")
                    }
                    EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                        let m = self.expr(a);
                        let kv = self.expr(k);
                        let key = self.key(&k.ty, &kv);
                        let ty = self.ty(&l.ty);
                        let Some(op) = op else {
                            self.found = None;
                            let rv = if let (Some(m), Some(k), true) = (var(a), var(k), r.is_simple()) { self.value_of_get(r, m, k) } else { self.expr(r) };
                            if let Some((_, _, p)) = self.found.take() {
                                // `get` found the place of the value, and nothing changed the map since
                                self.line(format!("if ({p}) *{p} = {rv}; else"));
                            }
                            self.line(format!("*({ty} *)tn_map_put({m}, {key}) = {rv};"));
                            return;
                        };
                        self.n += 1;
                        let p = format!("t{}", self.n);
                        self.line(format!("{ty} *{p} = tn_map_at({m}, {key}, {ln});"));
                        let old = self.tmp(&l.ty, format!("*{p}"));
                        let rv = self.expr(r);
                        let v = self.arith(*op, &l.ty, &old, &rv, ln);
                        if !r.is_simple() {
                            // the map may have changed in between
                            self.line(format!("{p} = tn_map_at({m}, {key}, {ln});"));
                        }
                        self.line(format!("*{p} = {v};"));
                        return;
                    }
                    EK::Index(a, i) => {
                        if let Some(d) = self.sure.get(&(l as *const Expr)).cloned() {
                            let iv = self.expr(i);
                            let iv = self.atom(&Ty::Int, &iv);
                            let p = format!("(({} *){d})[{iv}]", self.ty(&l.ty));
                            let v = if let Some(op) = op {
                                let old = self.tmp(&l.ty, p.clone());
                                let rv = self.expr(r);
                                self.arith(*op, &l.ty, &old, &rv, ln)
                            } else {
                                self.expr(r)
                            };
                            self.line(format!("{p} = {v};"));
                            return;
                        }
                        let av = self.expr(a);
                        let iv = self.expr(i);
                        let iv = self.atom(&Ty::Int, &iv);
                        if let Some(op) = op {
                            let p = self.item_at(&av, &iv, &l.ty, ln);
                            let old = self.tmp(&l.ty, p.clone());
                            let rv = self.expr(r);
                            let v = self.arith(*op, &l.ty, &old, &rv, ln);
                            let p = if r.is_simple() { p } else { self.item_at(&av, &iv, &l.ty, ln) };
                            self.line(format!("{p} = {v};"));
                        } else {
                            let rv = self.expr(r);
                            let p = self.item_at(&av, &iv, &l.ty, ln);
                            self.line(format!("{p} = {rv};"));
                        }
                        return;
                    }
                    _ => unreachable!(),
                };
                let v = match op {
                    Some(op) => {
                        // only this statement sets a variable, so it needs no copy of the old value
                        let old = if matches!(l.k, EK::Var(..)) { place.clone() } else { self.tmp(&l.ty, place.clone()) };
                        if l.ty == Ty::Str {
                            let mut v = vec![];
                            chain(r, &mut v);
                            let v: Vec<String> = std::iter::once(old).chain(v.iter().map(|x| self.piece(x))).collect();
                            let v = self.concat(&v);
                            self.line(format!("{place} = {v};"));
                            return;
                        }
                        let rv = self.expr(r);
                        self.arith(*op, &l.ty, &old, &rv, ln)
                    }
                    None => self.expr(r),
                };
                self.line(format!("{place} = {v};"));
            }
            SK::Expr(e) => {
                self.expr(e);
            }
            SK::If(c, a, b) => {
                let c = self.expr(c);
                self.line(format!("if ({c}) {{"));
                self.block(a);
                if !b.is_empty() {
                    self.line("} else {".into());
                    self.block(b);
                }
                self.line("}".into());
            }
            SK::While(c, b) => {
                let steady = if self.facts.expr(c).resizes { None } else { self.facts.steady(b) };
                let heads = steady.map(|s| self.read_heads(b, &s)).unwrap_or(self.heads.len());
                let free = self.cleaner(Some(c), b);
                self.line(format!("for (;;) {{ {free}"));
                let c = self.expr(c);
                self.line(format!("if (!{c}) break;"));
                self.block(b);
                self.line(format!("}} {free}"));
                self.heads.truncate(heads);
            }
            SK::For(_, _, a, b, body, id) => {
                let a = self.expr(a);
                let b = self.expr(b);
                // the body may change variables used in the bound, so read it once
                let b = if b.bytes().all(|c| c.is_ascii_digit() || c == b'L') { b } else { self.tmp(&Ty::Int, b) };
                let steady = self.facts.steady(body);
                let heads = steady.as_ref().map(|s| self.read_heads(body, s)).unwrap_or(self.heads.len());
                let free = self.cleaner(None, body);
                let a = self.atom(&Ty::Int, &a);
                let quick = steady.and_then(|s| self.in_range(*id, &a, &b, body, &s));
                if let Some((test, sure)) = quick {
                    self.line(format!("if ({test}) {{\nfor (v{id} = {a}; v{id} < {b}; v{id}++) {{ {free}"));
                    self.sure = sure;
                    self.block(body);
                    self.sure.clear();
                    self.line("}} else".into());
                }
                self.line(format!("for (v{id} = {a}; v{id} < {b}; v{id}++) {{ {free}"));
                self.block(body);
                self.line(format!("}} {free}"));
                self.heads.truncate(heads);
            }
            SK::Each(_, _, a, body, id) => {
                let v = self.expr(a);
                // a copy: the body may assign to the variable that held the array
                let x = self.tmp(&a.ty, v);
                let item = match &a.ty {
                    Ty::Arr(t) => format!("(({} *){x}->p)[i{x}]", self.ty(t)),
                    _ => format!("(uint8_t){x}->d[i{x}]"),
                };
                let steady = self.facts.steady(body);
                let len = if steady.is_some() || a.ty == Ty::Str { self.tmp(&Ty::Int, format!("{x}->len")) } else { format!("{x}->len") };
                let mut heads = self.heads.len();
                if let Some(mut s) = steady {
                    s.changed.insert(*id);
                    heads = self.read_heads(body, &s);
                }
                let free = self.cleaner(None, body);
                self.line(format!("for (int64_t i{x} = 0; i{x} < {len}; i{x}++) {{ {free}\nv{id} = {item};"));
                self.block(body);
                self.line(format!("}} {free}"));
                self.heads.truncate(heads);
            }
            SK::Return(e) => match e {
                Some(e) => {
                    let v = self.expr(e);
                    if self.tidy.is_some() {
                        let v = self.tmp(&e.ty, v);
                        self.line(format!("tn_release(mark); return {v};"));
                    } else {
                        self.line(format!("return {v};"));
                    }
                }
                None if self.tidy.is_some() => self.line("{ tn_release(mark); return; }".into()),
                None => self.line("return;".into()),
            },
            SK::Break => self.line("break;".into()),
            SK::Continue => self.line("continue;".into()),
            SK::Assert(e) => {
                let ln = s.sp.line;
                if let EK::Bin(op, l, r) = &e.k {
                    if op.is_cmp() {
                        let a = self.peek(l);
                        let a = self.atom(&l.ty, &a);
                        let b = self.peek(r);
                        let b = self.atom(&l.ty, &b);
                        let c = self.cmp(*op, &l.ty, &a, &b);
                        let (a, b) = (self.to_str(&l.ty, &a), self.to_str(&l.ty, &b));
                        self.line(format!("if (__builtin_expect(!{c}, 0)) tn_assert_cmp({ln}, {a}, {b});"));
                        return;
                    }
                }
                let c = self.expr(e);
                self.line(format!("if (__builtin_expect(!{c}, 0)) tn_panic(8, {ln}, 0, 0);"));
            }
        }
    }
    /// The new value in `m[k] = r`. Keeps the place that `get(m, k, ...)` finds if it runs in any case.
    fn value_of_get(&mut self, r: &Expr, m: usize, k: usize) -> String {
        match &r.k {
            EK::Call(_, _, a, Callee::Builtin(B::Get)) if var(&a[0]) == Some(m) && var(&a[1]) == Some(k) => {
                let v = self.expr(r);
                self.found = Some((m, k, format!("p{}", self.n - 1)));
                v
            }
            EK::Bin(op, l, x) if *op != Op::And && *op != Op::Or && !op.is_cmp() && r.ty != Ty::Str => {
                let a = self.value_of_get(l, m, k);
                let b = self.expr(x);
                self.arith(*op, &r.ty, &a, &b, r.sp.line)
            }
            _ => self.expr(r),
        }
    }
    fn to_str(&self, t: &Ty, v: &str) -> String {
        match t {
            Ty::Int => format!("tn_str_int({v})"),
            Ty::Float => format!("tn_str_float({v})"),
            Ty::Bool => format!("tn_str_bool({v})"),
            _ => v.into(),
        }
    }
    fn cmp(&mut self, op: Op, t: &Ty, l: &str, r: &str) -> String {
        let v = match (op, t) {
            (Op::Eq, Ty::Str) => format!("(uint8_t)tn_streq({l}, {r})"),
            (Op::Ne, Ty::Str) => format!("(uint8_t)!tn_streq({l}, {r})"),
            (_, Ty::Str) => {
                let o = match op {
                    Op::Lt => "<", Op::Le => "<=", Op::Gt => ">", _ => ">=",
                };
                format!("(uint8_t)(tn_strcmp({l}, {r}) {o} 0)")
            }
            _ => {
                let o = match op {
                    Op::Eq => "==", Op::Ne => "!=", Op::Lt => "<", Op::Le => "<=", Op::Gt => ">", _ => ">=",
                };
                format!("{l} {o} {r}")
            }
        };
        self.inline(&Ty::Bool, v)
    }

    pub fn expr(&mut self, e: &Expr) -> String {
        let ln = e.sp.line;
        match &e.k {
            EK::Int(v) if *v == i64::MIN => "INT64_MIN".into(),
            EK::Int(v) if *v < 0 => format!("({v}L)"),
            EK::Int(v) => format!("{v}L"),
            EK::Float(v) if v.is_infinite() => format!("({}INFINITY)", if *v < 0.0 { "-" } else { "" }),
            EK::Float(v) if v.is_nan() => "((double)NAN)".into(),
            EK::Float(v) => format!("({v:?})"),
            EK::Bool(v) => format!("{}", *v as i32),
            EK::Str(s) => {
                self.n += 1;
                let n = self.n;
                let mut b = String::new();
                for c in s.bytes() {
                    let _ = write!(b, "{},", c as i8);
                }
                let _ = writeln!(self.o, "static const struct {{ int64_t len; char d[{}]; }} s{n} = {{ {}, {{ {b}0 }} }};", s.len() + 1, s.len());
                format!("((tn_str *)&s{n})")
            }
            // locals change only in statements, never in the middle of an expression
            EK::Var(_, id) => {
                if !self.part && self.grow.contains(id) {
                    self.line(format!("own{id} = 0;")); // the text may be kept, so it must not change any more
                }
                format!("v{id}")
            }
            EK::Neg(x) => {
                let v = self.expr(x);
                self.inline(&e.ty, format!("- {v}"))
            }
            EK::Not(x) => {
                let v = self.expr(x);
                self.inline(&Ty::Bool, format!("!{v}"))
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                let t = self.tmp(&Ty::Bool, l);
                self.line(format!("if ({}{t}) {{", if *op == Op::And { "" } else { "!" }));
                let r = self.expr(r);
                self.line(format!("{t} = {r};\n}}"));
                t
            }
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                let mut v = vec![];
                chain(e, &mut v);
                let v: Vec<String> = v.iter().map(|x| self.piece(x)).collect();
                self.concat(&v)
            }
            EK::Bin(op, l, r) => {
                let a = self.peek(l);
                let b = self.peek(r);
                if op.is_cmp() {
                    self.cmp(*op, &l.ty, &a, &b)
                } else {
                    self.arith(*op, &e.ty, &a, &b, ln)
                }
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let a = self.peek(a);
                let i = self.expr(i);
                let i = self.atom(&Ty::Int, &i);
                self.line(format!("if (__builtin_expect((uint64_t){i} >= (uint64_t){a}->len, 0)) tn_panic(1, {ln}, {i}, {a}->len);"));
                self.tmp(&Ty::Int, format!("(uint8_t){a}->d[{i}]"))
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let key = self.key(&k.ty, &kv);
                let ty = self.ty(&e.ty);
                self.tmp(&e.ty, format!("*({ty} *)tn_map_at({m}, {key}, {ln})"))
            }
            EK::Map(v) => {
                let Ty::Map(kt, vt) = &e.ty else { unreachable!() };
                let vs: Vec<(String, String)> = v.iter().map(|(k, x)| (self.expr(k), self.expr(x))).collect();
                let m = self.tmp(&e.ty, format!("tn_map_new({})", vs.len()));
                let ty = self.ty(vt);
                for (k, x) in vs {
                    let key = self.key(kt, &k);
                    self.line(format!("*({ty} *)tn_map_put({m}, {key}) = {x};"));
                }
                m
            }
            EK::Func(f) => {
                self.less.push(*f);
                format!("less{f}")
            }
            EK::Inv(_) | EK::Fun(..) | EK::Known => unreachable!(),
            EK::Index(_, i) if self.sure.contains_key(&(e as *const Expr)) => {
                let d = self.sure[&(e as *const Expr)].clone();
                let i = self.expr(i);
                self.tmp(&e.ty, format!("(({} *){d})[{i}]", self.ty(&e.ty)))
            }
            EK::Index(a, i) => {
                let p = self.item(a, i, &e.ty, ln);
                self.tmp(&e.ty, p)
            }
            EK::Field(x, _, _, i) => {
                let x = self.expr(x);
                self.tmp(&e.ty, format!("{x}->f{i}"))
            }
            EK::Array(v) => {
                let vs: Vec<String> = v.iter().map(|x| self.expr(x)).collect();
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                let ct = self.ty(t);
                let a = self.tmp(&e.ty, format!("tn_arr_new({}, {}, {ln})", vs.len(), size(t)));
                for (i, v) in vs.iter().enumerate() {
                    self.line(format!("(({ct} *){a}->p)[{i}] = {v};"));
                }
                a
            }
            EK::Struct(n, inits) => {
                let vs: Vec<(usize, String)> = inits.iter().map(|i| (i.idx, self.expr(&i.val))).collect();
                let s = self.tmp(&e.ty, format!("tn_alloc(sizeof(S_{n}))"));
                for (i, v) in vs {
                    self.line(format!("{s}->f{i} = {v};"));
                }
                s
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let call = format!("fn{f}{}({})", if *f == self.next.0 { &self.next.1 } else { "" }, a.join(", "));
                if e.ty == Ty::Void {
                    self.line(format!("{call};"));
                    String::new()
                } else {
                    self.tmp(&e.ty, call)
                }
            }
            EK::Call(_, _, args, Callee::Builtin(b)) if matches!(args.get(1), Some(Expr { k: EK::Fun(..), .. })) => {
                if let Some(v) = self.with_pure_fun(*b, &args[0], Some(&args[1]), &e.ty, ln) {
                    return v;
                }
                self.with_fun(*b, &args[0], &args[1], &e.ty, ln)
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                if *b == B::Sum {
                    if let Some(v) = self.with_pure_fun(*b, &args[0], None, &e.ty, ln) {
                        return v;
                    }
                }
                let a: Vec<String> = args.iter().enumerate().map(|(i, x)| if only_reads(*b, i, args) { self.peek(x) } else { self.expr(x) }).collect();
                self.builtin(*b, args, &a, &e.ty, ln)
            }
            EK::Call(..) => unreachable!(),
        }
    }

    /// A value as the runtime takes values of any type.
    fn bits(&self, t: &Ty, v: &str) -> String {
        if *t == Ty::Float { format!("tn_bits({v})") } else { format!("(int64_t){v}") }
    }
    /// A built-in with an inline function, as a loop over the array `a`. Works like the same function in clif.rs.
    fn with_fun(&mut self, b: B, a: &Expr, f: &Expr, ty: &Ty, ln: usize) -> String {
        let EK::Fun(ps, body) = &f.k else { unreachable!() };
        let Ty::Arr(t) = &a.ty else { unreachable!() };
        let x = self.expr(a);
        let x = self.atom(&a.ty, &x);
        self.n += 1;
        let (n, var, ct) = (self.n, ps[0].2, self.ty(t));
        if ps.len() == 2 {
            self.line(format!("tn_sorter *q{n} = tn_sorter_new({x});\nfor (int64_t y{n} = 0; tn_sorter_next(q{n}, y{n});) {{"));
            for (p, v) in ps.iter().zip(["x", "y"]) {
                let v = if **t == Ty::Float { format!("tn_f(q{n}->{v})") } else { format!("({ct})q{n}->{v}") };
                self.line(format!("v{} = {v};", p.2));
            }
            let r = self.expr(body);
            self.line(format!("y{n} = {r};\n}}"));
            return String::new();
        }
        let rt = &body.ty;
        let fixed = body.is_simple();
        let o = format!("t{n}");
        let ot = if b == B::Filter { &**t } else { rt };
        let (oct, os) = (self.ty(ot), size(ot));
        if matches!(b, B::Map | B::Filter | B::SortBy) {
            self.line(format!("tn_arr *{o} = tn_arr_new({x}->len, {os}, {ln});"));
            if !fixed {
                self.line(format!("{o}->len = 0;"));
            } else {
                self.line(format!("{oct} *o{n} = {o}->p;"));
                if b == B::Filter {
                    self.line(format!("int64_t k{n} = 0;"));
                }
            }
        } else {
            let rt = self.ty(ty);
            self.line(format!("{rt} {o} = {};", (b == B::All) as i32));
        }
        if fixed {
            self.line(format!("{ct} *p{n} = {x}->p;\nfor (int64_t i{n} = 0, n{n} = {x}->len; i{n} < n{n}; i{n}++) {{\nv{var} = p{n}[i{n}];"));
        } else {
            self.line(format!("for (int64_t i{n} = 0; i{n} < {x}->len; i{n}++) {{\nv{var} = (({ct} *){x}->p)[i{n}];"));
        }
        let r = self.expr(body);
        self.line(match b {
            B::Map | B::SortBy if fixed => format!("o{n}[i{n}] = {r};"),
            B::Map | B::SortBy => format!("tn_push({o}, {}, {os});", self.bits(rt, &r)),
            B::Filter if fixed => format!("o{n}[k{n}] = v{var}; k{n} += {r};"),
            B::Filter => format!("if ({r}) tn_push({o}, {}, {os});", self.bits(t, &format!("v{var}"))),
            B::Any => format!("if (({o} = {r})) break;"),
            B::All => format!("if (!({o} = {r})) break;"),
            _ => format!("{o} += {r};"),
        });
        self.line("}".into());
        if b == B::SortBy {
            self.line(format!("tn_sort_keys({x}, {o}, {});", sort_kind(rt)));
            return String::new();
        }
        if b == B::Filter && fixed {
            self.line(format!("{o}->len = k{n};"));
        }
        o
    }

    fn builtin(&mut self, b: B, args: &[Expr], a: &[String], ty: &Ty, ln: usize) -> String {
        let v = match b {
            B::Print => {
                let f = match args[0].ty {
                    Ty::Int => "_int", Ty::Float => "_float", Ty::Bool => "_bool", _ => "",
                };
                self.line(format!("tn_print{f}({});", a[0]));
                return String::new();
            }
            B::Str => self.to_str(&args[0].ty, &a[0]),
            B::Len => format!("{}->len", a[0]),
            B::Push => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let (x, ct) = (&a[0], self.ty(t));
                self.line(format!("if (__builtin_expect({x}->len == {x}->cap, 0)) tn_grow({x}, {});", size(t)));
                self.line(format!("(({ct} *){x}->p)[{x}->len++] = {};", a[1]));
                return String::new();
            }
            B::Pop => {
                self.line(format!("if (__builtin_expect({0}->len == 0, 0)) tn_panic(4, {ln}, 0, 0);", a[0]));
                format!("(({} *){1}->p)[--{1}->len]", self.ty(ty), a[0])
            }
            B::Array => {
                let Ty::Arr(t) = ty else { unreachable!() };
                let bits = match **t {
                    Ty::Float => format!("((union {{ double d; int64_t i; }}){{ .d = {} }}).i", a[1]),
                    _ => format!("(int64_t){}", a[1]),
                };
                format!("tn_arr_fill({}, {bits}, {}, {ln})", a[0], size(t))
            }
            B::Int if args[0].ty == Ty::Float => format!("tn_f2i({})", a[0]),
            B::Float if args[0].ty == Ty::Int => return format!("((double){})", a[0]),
            B::Int if args[0].ty == Ty::Str => format!("tn_parse_int({}, {ln})", a[0]),
            B::Float if args[0].ty == Ty::Str => format!("tn_parse_float({}, {ln})", a[0]),
            B::Int | B::Float => return a[0].clone(),
            B::Sqrt => format!("sqrt({})", a[0]),
            B::Floor => format!("floor({})", a[0]),
            B::Slice => format!("tn_slice({}, {}, {}, {ln})", a[0], a[1], a[2]),
            B::Chr => format!("tn_chr({}, {ln})", a[0]),
            B::Args => "tn_args()".into(),
            B::ReadInput => format!("tn_read_input({ln})"),
            B::ReadFile => format!("tn_read_file({}, {ln})", a[0]),
            B::WriteFile => {
                self.line(format!("tn_write_file({}, {}, {ln});", a[0], a[1]));
                return String::new();
            }
            B::FileExists => format!("tn_file_exists({}, {ln})", a[0]),
            B::IsInt => format!("tn_is_int({})", a[0]),
            B::IsFloat => format!("tn_is_float({}, {ln})", a[0]),
            B::Exit => {
                self.line(format!("tn_exit({}, {ln});", a[0]));
                return String::new();
            }
            B::Abs => {
                let x = self.atom(ty, &a[0]);
                if *ty == Ty::Float { format!("fabs({x})") } else { format!("{x} < 0 ? -{x} : {x}") }
            }
            B::Sum | B::Min | B::Max if args.len() == 1 => {
                let op = match b {
                    B::Sum => 0,
                    B::Min => 2,
                    _ => 4,
                };
                if *ty == Ty::Float { format!("tn_f(tn_fold({}, {}, {ln}))", a[0], op + 1) } else { format!("tn_fold({}, {op}, {ln})", a[0]) }
            }
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum => unreachable!(),
            B::Range => format!("tn_range({}, {}, {ln})", a[0], a[1]),
            B::Reverse => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                self.line(format!("tn_reverse({}, {});", a[0], size(t)));
                return String::new();
            }
            B::Unique => format!("tn_unique({}, {}, {ln})", a[0], matches!(ty, Ty::Arr(t) if **t == Ty::Str) as i32),
            B::Contains => match &args[0].ty {
                Ty::Arr(t) => format!("tn_contains({}, {}, {})", a[0], self.bits(t, &a[1]), if **t == Ty::Bool { 3 } else { sort_kind(t) }),
                _ => format!("tn_find({}, {}) >= 0", a[0], a[1]),
            },
            B::StartsWith => format!("tn_starts({}, {})", a[0], a[1]),
            B::EndsWith => format!("tn_ends({}, {})", a[0], a[1]),
            B::Replace => format!("tn_replace({}, {}, {}, {ln})", a[0], a[1], a[2]),
            B::Trim => format!("tn_strip({})", a[0]),
            B::Upper | B::Lower => format!("tn_case({}, {})", a[0], (b == B::Upper) as i32),
            B::Copy => match ty {
                Ty::Map(k, _) => format!("tn_map_copy({}, {})", a[0], (**k == Ty::Str) as i32),
                Ty::Arr(t) => format!("tn_arr_copy({}, {}, {ln})", a[0], size(t)),
                _ => unreachable!(),
            },
            // like the Cranelift backend: the first value unless the second is really smaller or larger
            B::Min | B::Max => {
                let (x, y) = (self.atom(ty, &a[0]), self.atom(ty, &a[1]));
                format!("{y} {} {x} ? {y} : {x}", if b == B::Min { "<" } else { ">" })
            }
            B::Sort => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                self.line(format!("tn_sort({}, {});", a[0], sort_kind(t)));
                return String::new();
            }
            B::SortBy => {
                self.line(format!("tn_sort_by({}, {});", a[0], a[1]));
                return String::new();
            }
            B::Split => format!("tn_split({}, {}, {ln})", a[0], a[1]),
            B::Join => format!("tn_join({}, {})", a[0], a[1]),
            B::Find => format!("tn_find({}, {})", a[0], a[1]),
            B::Has => format!("tn_map_find({}, {}) != 0", a[0], self.key(&args[1].ty, &a[1])),
            B::Get => {
                self.n += 1;
                let (p, t) = (format!("p{}", self.n), self.ty(ty));
                self.line(format!("{t} *{p} = tn_map_find({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                format!("{p} ? *{p} : {}", a[2])
            }
            B::Remove => {
                self.line(format!("tn_map_del({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                return String::new();
            }
            B::Keys => format!("tn_map_keys({}, {ln})", a[0]),
        };
        self.tmp(ty, v)
    }
}

/// An int literal that a number can be divided by without checks
fn divisor(v: &str) -> bool {
    v.strip_suffix('L').is_some_and(|d| d != "0" && d.bytes().all(|c| c.is_ascii_digit()))
}
fn copy(k: usize) -> String {
    if k == 0 { String::new() } else { format!("_{k}") }
}
fn var(e: &Expr) -> Option<usize> {
    if let EK::Var(_, id) = e.k { Some(id) } else { None }
}

/// The `kind` argument of tn_sort
pub fn sort_kind(t: &Ty) -> i64 {
    match t {
        Ty::Int => 0,
        Ty::Float => 1,
        _ => 2,
    }
}

pub fn size(t: &Ty) -> i64 {
    if *t == Ty::Bool { 1 } else { 8 }
}
