//! Release backend: lowers the checked program to C, one temporary per step so
//! evaluation order stays left to right, and lets clang/gcc -O3 optimise it.
use crate::ast::*;
use std::fmt::Write;

pub struct C<'a> {
    p: &'a Prog,
    o: String,
    n: usize,
    /// functions passed to `sort_by`
    less: Vec<usize>,
    /// the loops around the current statement: a label after each, and whether it is used
    loops: Vec<(usize, bool)>,
    /// inside a C `switch` of the innermost loop, where `break` would leave only the switch
    in_switch: bool,
}

pub fn emit(p: &Prog, runtime: &str) -> String {
    let mut c = C { p, o: String::new(), n: 0, less: vec![], loops: vec![], in_switch: false };
    c.o.push_str("#define TN static __attribute__((unused))\n");
    c.o.push_str(runtime);
    c.o.push_str("\nstatic inline int64_t tn_f2i(double x) { if (x != x) return 0; if (x >= 9223372036854775808.0) return INT64_MAX; if (x < -9223372036854775808.0) return INT64_MIN; return (int64_t)x; }\n");
    for s in &p.structs {
        let _ = writeln!(c.o, "typedef struct S_{0} S_{0};", s.name);
    }
    if !p.enums.is_empty() {
        c.o.push_str("typedef struct { int64_t tag; } tn_enum;\n");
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
    // A variant is an int in an enum without values, else a tn_enum with the values behind it. The tag is
    // always accessed as a tn_enum, the values as a V_. One without values is the same constant for all enums.
    let mut most = 0;
    for (i, e) in p.enums.iter().enumerate() {
        let name = c_str(&e.names);
        let _ = writeln!(c.o, "static const struct {{ int64_t len; char d[{}]; }} names{i} = {{ {}, {{ {name}0 }} }};", e.names.len() + 1, e.names.len());
        most = most.max(e.variants.len());
        for (k, v) in e.variants.iter().enumerate().filter(|v| !v.1.tys.is_empty()) {
            let _ = write!(c.o, "typedef struct {{ int64_t tag; ");
            for (j, t) in v.tys.iter().enumerate() {
                let t = c.ty(t);
                let _ = write!(c.o, "{t} f{j} __attribute__((aligned(8))); ");
            }
            let _ = writeln!(c.o, "}} V{i}_{k};");
        }
    }
    if most > 0 {
        let tags: Vec<String> = (0..most).map(|i| format!("{{{i}}}")).collect();
        let _ = writeln!(c.o, "static const tn_enum tags[] = {{ {} }};", tags.join(", "));
    }
    let fs: Vec<(usize, &Func)> = p.funcs.iter().enumerate().filter(|f| !f.1.is_test).collect();
    for (i, f) in &fs {
        let s = c.sig(*i, f);
        let _ = writeln!(c.o, "{s};");
    }
    let top = c.o.len();
    for (i, f) in &fs {
        let s = c.sig(*i, f);
        let _ = writeln!(c.o, "{s} {{");
        for (k, t) in f.locals.iter().enumerate().skip(f.nparams) {
            let t = c.ty(t);
            let _ = writeln!(c.o, "{t} v{k};");
        }
        c.block(&f.body);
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
    c.o.insert_str(top, &w);
    let m = p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap();
    let _ = writeln!(c.o, "int main(int argc, char **argv) {{ tn_init(); tn_set_args(argc, argv); fn{m}(); tn_flush(); return 0; }}");
    c.o
}

/// The bytes of a string as C integers, each with a comma.
fn c_str(s: &str) -> String {
    let mut b = String::new();
    for c in s.bytes() {
        let _ = write!(b, "{},", c as i8);
    }
    b
}

impl<'a> C<'a> {
    fn ty(&self, t: &Ty) -> String {
        match t {
            Ty::Int => "int64_t".into(),
            Ty::Float => "double".into(),
            Ty::Bool => "uint8_t".into(),
            Ty::Str => "tn_str *".into(),
            Ty::Void => "void".into(),
            Ty::Arr(_) => "tn_arr *".into(),
            Ty::Map(..) => "tn_map *".into(),
            Ty::Struct(i) => format!("S_{} *", self.p.structs[*i].name),
            Ty::Enum(_, 1) => "uint8_t".into(),
            Ty::Enum(_, 8) => "int64_t".into(),
            Ty::Enum(..) => "tn_enum *".into(),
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
    fn line(&mut self, s: String) {
        self.o.push_str(&s);
        self.o.push('\n');
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn arith(&mut self, op: Op, ty: &Ty, l: &str, r: &str, line: usize) -> String {
        let v = match (op, ty) {
            (Op::Add, Ty::Str) => return self.tmp(ty, format!("tn_concat({l}, {r})")),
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
        self.line(format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t){av}->len, 0)) tn_panic(1, {line}, {iv}, {av}->len);"));
        format!("(({} *){av}->p)[{iv}]", self.ty(t))
    }

    /// key and key kind, as the map functions of the runtime take them
    fn key(&self, t: &Ty, k: &str) -> String {
        format!("(int64_t){k}, {}", (*t == Ty::Str) as i32)
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Let(_, _, _, _, _, e, id) => {
                let v = self.expr(e);
                self.line(format!("v{id} = {v};"));
            }
            SK::Assign(l, op, r) => {
                // left side first, then the value, then the bounds check and store
                let ln = l.sp.line;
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
                            let rv = self.expr(r);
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
                        let old = self.tmp(&l.ty, place.clone());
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
                self.line("for (;;) {".into());
                let c = self.expr(c);
                self.line(format!("if (!{c}) break;"));
                self.body(b);
            }
            SK::For(_, _, a, b, body, id) => {
                let a = self.expr(a);
                let b = self.expr(b);
                // the body may change variables used in the bound, so read it once
                let b = self.tmp(&Ty::Int, b);
                self.line(format!("for (v{id} = {a}; v{id} < {b}; v{id}++) {{"));
                self.body(body);
            }
            SK::Each(_, _, a, body, id) => {
                let v = self.expr(a);
                // a copy: the body may assign to the variable that held the array
                let x = self.tmp(&a.ty, v);
                let item = match &a.ty {
                    Ty::Arr(t) => format!("(({} *){x}->p)[i{x}]", self.ty(t)),
                    _ => format!("(uint8_t){x}->d[i{x}]"),
                };
                self.line(format!("for (int64_t i{x} = 0; i{x} < {x}->len; i{x}++) {{\nv{id} = {item};"));
                self.body(body);
            }
            SK::Return(e) => match e {
                Some(e) => {
                    let v = self.expr(e);
                    self.line(format!("return {v};"));
                }
                None => self.line("return;".into()),
            },
            SK::Break if self.in_switch => {
                let l = self.loops.last_mut().unwrap();
                l.1 = true;
                let n = l.0;
                self.line(format!("goto end{n};"));
            }
            SK::Break => self.line("break;".into()),
            SK::Continue => self.line("continue;".into()),
            SK::Assert(e) => {
                let ln = s.sp.line;
                if let EK::Bin(op, l, r) = &e.k {
                    if op.is_cmp() {
                        let a = self.expr(l);
                        let a = self.atom(&l.ty, &a);
                        let b = self.expr(r);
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
            SK::Match(m) => self.matching(m, ""),
        }
    }
    /// The body of a loop and its closing brace.
    fn body(&mut self, b: &[Stmt]) {
        self.n += 1;
        self.loops.push((self.n, false));
        let old = std::mem::replace(&mut self.in_switch, false);
        self.block(b);
        self.in_switch = old;
        self.line("}".into());
        if let Some((n, true)) = self.loops.pop() {
            self.line(format!("end{n}:;"));
        }
    }
    /// `out` is the variable that gets the value, or empty.
    fn matching(&mut self, m: &Match, out: &str) {
        let x = self.expr(&m.on);
        // a copy: an arm may assign to the variable that held the value
        let x = self.tmp(&m.on.ty, x);
        if m.on.ty == Ty::Str {
            // all literals first, then one chain of comparisons
            let tests: Vec<String> = m
                .arms
                .iter()
                .map(|a| {
                    let lit = |k: &Key| if let Key::Str(s) = k { self.expr(&Expr { k: EK::Str(s.clone()), sp: a.sp, ty: Ty::Str, paren: false, height: 0 }) } else { unreachable!() };
                    let keys: Vec<String> = a.keys.iter().map(lit).collect();
                    if a.rest { "1".into() } else { keys.iter().map(|k| format!("tn_streq({x}, {k})")).collect::<Vec<_>>().join(" || ") }
                })
                .collect();
            for (a, t) in m.arms.iter().zip(tests) {
                self.line(format!("if ({t}) {{"));
                self.arm(a, out);
                self.line("} else".into());
            }
            self.line("__builtin_unreachable();".into());
            return;
        }
        let of = match m.on.ty {
            Ty::Enum(i, 0) => Some(i),
            _ => None,
        };
        self.line(format!("switch ({x}{}) {{", if of.is_some() { "->tag" } else { "" }));
        let old = std::mem::replace(&mut self.in_switch, true);
        for a in &m.arms {
            for k in &a.keys {
                let Key::Int(v) = k else { unreachable!() };
                self.line(if *v == i64::MIN { "case INT64_MIN:".into() } else { format!("case INT64_C({v}):") });
            }
            self.line(if a.rest { "default: {" } else { "{" }.into());
            for (i, id) in &a.binds {
                let Key::Int(v) = a.keys[0] else { unreachable!() };
                self.line(format!("v{id} = ((V{}_{v} *){x})->f{i};", of.unwrap()));
            }
            self.arm(a, out);
            self.line("break;\n}".into());
        }
        if !m.arms.iter().any(|a| a.rest) {
            self.line("default: __builtin_unreachable();".into());
        }
        self.in_switch = old;
        self.line("}".into());
    }
    fn arm(&mut self, a: &Arm, out: &str) {
        self.block(&a.body);
        if let Some(e) = &a.value {
            let v = self.expr(e);
            self.line(format!("{out} = {v};"));
        } else if out != "" {
            self.line("__builtin_unreachable();".into()); // the checker proved it
        }
    }
    fn to_str(&self, t: &Ty, v: &str) -> String {
        match t {
            Ty::Int => format!("tn_str_int({v})"),
            Ty::Float => format!("tn_str_float({v})"),
            Ty::Bool => format!("tn_str_bool({v})"),
            Ty::Enum(i, _) => format!("tn_name((tn_str *)&names{i}, {v})"),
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

    fn expr(&mut self, e: &Expr) -> String {
        let ln = e.sp.line;
        match &e.k {
            EK::Int(v) if *v == i64::MIN => "INT64_MIN".into(),
            EK::Int(v) => format!("INT64_C({v})"),
            EK::Float(v) if v.is_infinite() => format!("({}INFINITY)", if *v < 0.0 { "-" } else { "" }),
            EK::Float(v) if v.is_nan() => "((double)NAN)".into(),
            EK::Float(v) => format!("({v:?})"),
            EK::Bool(v) => format!("{}", *v as i32),
            EK::Str(s) => {
                self.n += 1;
                let n = self.n;
                let b = c_str(s);
                let _ = writeln!(self.o, "static const struct {{ int64_t len; char d[{}]; }} s{n} = {{ {}, {{ {b}0 }} }};", s.len() + 1, s.len());
                format!("((tn_str *)&s{n})")
            }
            // locals change only in statements, never in the middle of an expression
            EK::Var(_, id) => format!("v{id}"),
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
            EK::Bin(op, l, r) => {
                let a = self.expr(l);
                let b = self.expr(r);
                if op.is_cmp() {
                    self.cmp(*op, &l.ty, &a, &b)
                } else {
                    self.arith(*op, &e.ty, &a, &b, ln)
                }
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let a = self.expr(a);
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
            EK::Variant(_, v, _) if e.ty.is_plain_enum() => format!("INT64_C({v})"),
            EK::Variant(_, v, args) if args.is_empty() => format!("((tn_enum *)&tags[{v}])"),
            EK::Variant(i, v, args) => {
                let vs: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let p = self.tmp(&e.ty, format!("tn_alloc(sizeof(V{i}_{v}))"));
                self.line(format!("{p}->tag = {v};"));
                for (k, x) in vs.iter().enumerate() {
                    self.line(format!("((V{i}_{v} *){p})->f{k} = {x};"));
                }
                p
            }
            EK::Match(m) => {
                self.n += 1;
                let (o, t) = (format!("t{}", self.n), self.ty(&e.ty));
                self.line(format!("{t} {o};"));
                self.matching(m, &o);
                o
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let call = format!("fn{f}({})", a.join(", "));
                if e.ty == Ty::Void {
                    self.line(format!("{call};"));
                    String::new()
                } else {
                    self.tmp(&e.ty, call)
                }
            }
            EK::Call(_, _, args, Callee::Builtin(b)) if matches!(args.get(1), Some(Expr { k: EK::Fun(..), .. })) => {
                self.with_fun(*b, &args[0], &args[1], &e.ty, ln)
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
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
                let v = if let Ty::Enum(..) = args[0].ty { self.to_str(&args[0].ty, &a[0]) } else { a[0].clone() };
                self.line(format!("tn_print{f}({v});"));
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
            B::Unique => format!("tn_unique({}, {}, {ln})", a[0], key_kind(ty)),
            B::Contains => match &args[0].ty {
                Ty::Arr(t) => format!("tn_contains({}, {}, {})", a[0], self.bits(t, &a[1]), if t.size() == 1 { 3 } else { sort_kind(t) }),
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
                let (p, t) = (format!("t{}", self.n), self.ty(ty));
                self.line(format!("{t} *{p} = tn_map_find({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                format!("{p} ? *{p} : {}", a[2])
            }
            B::Remove => {
                self.line(format!("tn_map_del({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                return String::new();
            }
            B::Keys => format!("tn_map_keys({}, {}, {ln})", a[0], key_kind(ty)),
        };
        self.tmp(ty, v)
    }
}

/// How tn_unique and tn_map_keys store the items of their result: 0 int, 1 str, 2 in one byte
pub fn key_kind(t: &Ty) -> i64 {
    match t {
        Ty::Arr(t) if **t == Ty::Str => 1,
        Ty::Arr(t) if t.size() == 1 => 2,
        _ => 0,
    }
}

/// The `kind` argument of tn_sort
pub fn sort_kind(t: &Ty) -> i64 {
    match t {
        Ty::Int | Ty::Enum(_, 8) => 0,
        Ty::Float => 1,
        _ => 2,
    }
}

pub fn size(t: &Ty) -> i64 {
    t.size()
}
