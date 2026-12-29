//! `@export fn` and `fledge build --release --lib`: compiled Fledge as a C library with a header (spec/export.md).
//!
//! Each exported function gets a C function of its own name (or the name in `@export(name)`) that converts the
//! C values, calls the Fledge function inside tn_lib_enter / sigsetjmp, and converts the result back. The header
//! declares the same functions and the C types they use; it is pasted into the unit of these wrappers too, so that
//! C checks that both agree.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::HashMap;
use std::fmt::Write;

/// How a library is built: the prefix of its own functions (`physics_` of `physics_init`), the prefix of the
/// exported functions and of the C types (`--prefix`, else empty), whether it is shared, and whether it is a debug
/// library, which checks the pointers it gets from the host (FDG1031).
pub struct Lib {
    pub prefix: String,
    pub names: String,
    pub shared: bool,
    pub windows: bool,
    pub debug: bool,
}

/// A type at the C boundary.
#[derive(Clone, PartialEq, Debug)]
enum K {
    /// int, long, u64, f64, f32, ptr, an enum without values
    Num(Ty),
    Bool,
    Str,
    Struct(usize),
    /// `[T]`: the type of the items in memory
    Arr(Ty),
    Strs,
    Fn(Vec<K>, Box<K>),
    Void,
}
/// What C gets back: a value, or a status and the value through `out`.
#[derive(Clone, Debug)]
enum Ret {
    Plain(K),
    /// `T?`: the enum of it
    Opt(K, usize),
    /// `T!` and `T!E`: the enum, the value (Void for `!`) and the error type
    Res(K, usize, Ty),
}
/// A parameter: a value, or for `T?` a pointer that is null for none.
#[derive(Clone, Debug)]
enum Par {
    Plain(K),
    Opt(K, usize),
}

/// The exported functions: index and C name.
pub fn exports(p: &Prog) -> Vec<(usize, String)> {
    let mut v = vec![];
    for a in p.attrs.iter().filter(|a| a.name == "export") {
        if let Some(i) = p.funcs.iter().position(|f| f.sp == a.on && !f.is_test && f.ext.is_none()) {
            v.push((i, a.args.first().cloned().unwrap_or_else(|| p.funcs[i].name.clone())));
        }
    }
    v
}

const KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int",
    "long", "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile",
    "while", "bool", "true", "false", "class", "delete", "new", "namespace", "operator", "private", "protected", "public", "template", "this", "throw",
    "try", "catch", "typename", "using", "virtual", "friend", "explicit", "mutable", "export", "main", "out",
];

fn c_ident(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The name a struct or enum has in Fledge: the backends put the number of its file in front of some.
fn plain_name(n: &str) -> String {
    let n = match n.split_once('_') {
        Some((d, rest)) if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => n,
    };
    n.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

/// FDG0019 for every `@export` that cannot be one, and every `@c struct` that C cannot have.
pub fn check(p: &Prog) -> Vec<Diag> {
    let mut errs = vec![];
    for a in p.attrs.iter().filter(|a| a.name == "c") {
        // the first instance of a generic struct that fails is enough
        if let Some(Err(m)) = (0..p.structs.len()).filter(|i| p.structs[*i].sp == a.on).map(|i| plain_struct(p, i)).find(|r| r.is_err()) {
            errs.push(Diag::new("FDG0019", a.sp, format!("a @c struct is laid out as in C, but {m}")));
        }
    }
    let mut seen: HashMap<String, Span> = HashMap::new();
    for a in p.attrs.iter().filter(|a| a.name == "export") {
        let e = |m: String| Diag::new("FDG0019", a.sp, m);
        if p.gfuncs.iter().any(|(_, g)| g.sp == a.on) {
            errs.push(e("a generic function cannot be exported: export a function with concrete types that calls it".into()));
            continue;
        }
        let Some(fi) = p.funcs.iter().position(|f| f.sp == a.on) else {
            errs.push(e("@export stands before a function: @export fn name(...) or @export(c_name) fn name(...)".into()));
            continue;
        };
        let f = &p.funcs[fi];
        if f.is_test || f.ext.is_some() {
            errs.push(e("@export stands before a function with a body, not a test or an `extern fn`".into()));
            continue;
        }
        if a.args.len() > 1 {
            errs.push(e("@export takes at most one C name: @export(c_name)".into()));
            continue;
        }
        let name = a.args.first().cloned().unwrap_or_else(|| f.name.clone());
        if !c_ident(&name) || KEYWORDS.contains(&name.as_str()) {
            errs.push(e(format!("`{name}` is no C name for an exported function; give one: @export(c_name)")));
            continue;
        }
        if ["tn_", "f_", "fdg_", "x_", "fl_"].iter().any(|x| name.starts_with(x)) {
            errs.push(e(format!("C names that start with tn_, f_, fdg_, x_ or fl_ belong to the Fledge runtime: rename `{name}` with @export(c_name)")));
            continue;
        }
        if seen.insert(name.clone(), a.sp).is_some() {
            errs.push(e(format!("the C name `{name}` is exported twice: give one of them another with @export(c_name)")));
            continue;
        }
        for k in 0..f.nparams {
            if let Err(m) = param(p, &f.locals[k], Some(&f.params[k].2)) {
                errs.push(e(format!("parameter `{}` cannot cross to C: {m}", f.params[k].0)));
            }
        }
        if let Err(m) = ret(p, &f.ret_ty, f.ret.as_ref()) {
            errs.push(e(format!("the result cannot cross to C: {m}")));
        }
    }
    // a library (exported functions and no `main`) keeps only globals that it reads (main.rs, no_globals)
    if !seen.is_empty() && !p.funcs.iter().any(|f| f.name == "main") {
        for (g, _) in crate::check::global::constant(p).iter().enumerate().filter(|x| !x.1) {
            let n = &p.globals[g].name;
            errs.push(Diag::new("FDG0019", p.globals[g].sp, format!("a library may have `let` globals that it only reads, such as tables, which are set at its first call; `{n}` is a `var`, is changed, is given to a function or holds shared data: keep such state in a struct that the host passes to each call")));
        }
    }
    errs
}

const SUPPORTED: &str = "exported functions take and give numbers, bool, str, ptr, enums without values, structs of those, arrays of numbers, bool, value structs or str, function values of those, and give `T?` and `T!`";

fn show(p: &Prog, t: &Ty) -> String {
    match t {
        Ty::Struct(i) => plain_name(&p.structs[*i].name),
        Ty::Enum(i, _) => plain_name(&p.enums[*i].name),
        Ty::Arr(t) => format!("[{}]", show(p, t)),
        Ty::Map(..) => "a map".into(),
        Ty::Fn(..) => "a function value".into(),
        Ty::Float => "f64".into(),
        t => format!("{t:?}").to_lowercase(),
    }
}

/// Fields of only numbers, bool, plain enums, ptr and value structs of those: the struct is the same in C.
fn plain_struct(p: &Prog, i: usize) -> Result<(), String> {
    let s = &p.structs[i];
    if s.tys.is_empty() {
        return Err(format!("struct {} has no fields", plain_name(&s.name)));
    }
    for (k, t) in s.tys.iter().enumerate() {
        let ok = match t {
            Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Ptr | Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 | Ty::Enum(_, 1..) => true,
            Ty::Struct(j) if p.structs[*j].value => plain_struct(p, *j).is_ok(),
            _ => false,
        };
        if !ok {
            let why = if matches!(t, Ty::Struct(_)) { " (a struct whose fields are changed somewhere is no value)" } else { "" };
            return Err(format!("field `{}` of struct {} is {}{why}; a struct for C holds numbers, bool, ptr, enums without values and value structs", s.fields[k].0, plain_name(&s.name), show(p, t)));
        }
    }
    Ok(())
}

/// Whether nothing of a result stays in the memory of the call: numbers, and structs of only those, which C gets as a copy.
fn no_memory(p: &Prog, k: &K) -> bool {
    fn plain(p: &Prog, i: usize) -> bool {
        p.structs[i].tys.iter().all(|t| match t {
            Ty::Ptr => false,
            Ty::Struct(j) => plain(p, *j),
            _ => true,
        })
    }
    match k {
        K::Void | K::Bool => true,
        K::Num(t) => *t != Ty::Ptr,
        K::Struct(i) => plain(p, *i),
        _ => false,
    }
}

/// A value inside: a parameter, a field of a callback or the value of a result.
fn kind(p: &Prog, t: &Ty) -> Result<K, String> {
    Ok(match t {
        Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Ptr | Ty::Enum(_, 1..) => K::Num(t.clone()),
        Ty::Bool => K::Bool,
        Ty::Str => K::Str,
        Ty::Void => K::Void,
        Ty::Struct(i) => {
            plain_struct(p, *i)?;
            K::Struct(*i)
        }
        Ty::Arr(x) => match &**x {
            Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Ptr | Ty::Bool | Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 | Ty::Enum(_, 1..) => K::Arr((**x).clone()),
            Ty::Str => K::Strs,
            Ty::Struct(i) if p.structs[*i].value => {
                plain_struct(p, *i)?;
                K::Arr((**x).clone())
            }
            Ty::Struct(i) => {
                return Err(format!(
                    "the items of [{0}] are not in place, as a field of {0} is changed somewhere (spec/values.md); C gets arrays of numbers, bool, value structs or str",
                    plain_name(&p.structs[*i].name)
                ))
            }
            x => return Err(format!("C gets arrays of numbers, bool, value structs or str, not [{}]", show(p, x))),
        },
        Ty::Fn(ps, r) => {
            let mut ks = vec![];
            for t in ps.iter().chain([&**r]) {
                let k = kind(p, t)?;
                if !matches!(k, K::Num(_) | K::Bool | K::Str | K::Struct(_) | K::Arr(_) | K::Void) || (k == K::Void && !std::ptr::eq(t, &**r)) {
                    return Err(format!("a function value for C takes and gives numbers, bool, str, ptr, enums without values, structs of those and arrays without str, not {}", show(p, t)));
                }
                ks.push(k);
            }
            let r = ks.pop().unwrap();
            K::Fn(ks, Box::new(r))
        }
        t => return Err(format!("{SUPPORTED}, not {}", show(p, t))),
    })
}

fn param(p: &Prog, t: &Ty, tx: Option<&TyEx>) -> Result<Par, String> {
    if let (Ty::Enum(i, 0), Some(TyEx::Opt(..))) = (t, tx) {
        let k = kind(p, &p.enums[*i].variants[0].tys[0].val())?;
        if !matches!(k, K::Num(_) | K::Bool | K::Str | K::Struct(_)) {
            return Err("a `T?` parameter is a pointer in C, so T is a number, bool, str, ptr or a struct".into());
        }
        return Ok(Par::Opt(k, *i));
    }
    if let Ty::Enum(_, 0) = t {
        return Err(format!("{SUPPORTED}, not {}", show(p, t)));
    }
    let k = kind(p, t)?;
    if k == K::Void {
        return Err(SUPPORTED.into());
    }
    Ok(Par::Plain(k))
}

fn ret(p: &Prog, t: &Ty, tx: Option<&TyEx>) -> Result<Ret, String> {
    match (t, tx) {
        (Ty::Enum(i, 0), Some(TyEx::Opt(..))) => Ok(Ret::Opt(kind(p, &p.enums[*i].variants[0].tys[0].val())?, *i)),
        (Ty::Enum(i, 0), Some(TyEx::Res(..))) => {
            let e = &p.enums[*i];
            let v = match e.variants[0].tys.first() {
                Some(t) => kind(p, &t.val())?,
                None => K::Void,
            };
            Ok(Ret::Res(v, *i, e.variants[1].tys[0].clone()))
        }
        (Ty::Enum(_, 0), _) => Err(format!("{SUPPORTED}, not {}", show(p, t))),
        _ => Ok(Ret::Plain(kind(p, t)?)),
    }
}

/// Names in the C of the header and of the wrappers.
struct Gen<'a> {
    p: &'a Prog,
    /// C types of the internal values, from cgen
    ity: &'a dyn Fn(&Ty) -> String,
    /// typedefs of the header, each once: arrays, function values
    types: Vec<String>,
    seen: std::collections::HashSet<String>,
    structs: Vec<usize>,
    enums: Vec<usize>,
    /// wrappers of function values: signature -> number
    fns: Vec<(Vec<K>, K)>,
    /// C of the trampolines and shims
    code: String,
    /// error enums with a table of their names
    names: Vec<usize>,
    /// `--prefix` of the C types
    tp: String,
    /// a debug library: check the pointers C gives (tn_lib_chk)
    debug: bool,
    /// C names of the structs and enums that the exported functions reach (`c_names`)
    cn: (HashMap<usize, String>, HashMap<usize, String>),
}

impl Gen<'_> {
    /// The C name of a struct or enum.
    fn sname(&self, i: usize) -> String {
        format!("{}{}", self.tp, self.cn.0.get(&i).cloned().unwrap_or_else(|| plain_name(&self.p.structs[i].name)))
    }
    fn ename(&self, i: usize) -> String {
        format!("{}{}", self.tp, self.cn.1.get(&i).cloned().unwrap_or_else(|| plain_name(&self.p.enums[i].name)))
    }
    /// Statements that check a C value `v` of `k` in a debug library: a pointer into memory that has expired is
    /// FDG1031 (tn_lib_chk). `what` says where the value is, for the message.
    fn checks(&self, k: &K, v: &str, what: &str) -> String {
        if !self.debug {
            return String::new();
        }
        let what = what.replace('\\', "\\\\").replace('"', "\\\"");
        match k {
            K::Str | K::Arr(_) => format!("tn_lib_chk(({v}).ptr, \"{what}\"); "),
            K::Strs => format!("tn_lib_chk_strs(({v}).ptr, ({v}).len, \"{what}\"); "),
            K::Fn(..) => format!("tn_lib_chk(({v}).ctx, \"{what}\"); "),
            _ => String::new(),
        }
    }
    fn mangle(&self, t: &Ty) -> String {
        match t {
            Ty::Int => "int".into(),
            Ty::Long => "long".into(),
            Ty::U64 => "u64".into(),
            Ty::Float => "f64".into(),
            Ty::F32 => "f32".into(),
            Ty::I8 => "i8".into(),
            Ty::U8 => "u8".into(),
            Ty::I16 => "i16".into(),
            Ty::U16 => "u16".into(),
            Ty::U32 => "u32".into(),
            Ty::Bool => "bool".into(),
            Ty::Ptr => "ptr".into(),
            Ty::Str => "str".into(),
            Ty::Enum(i, _) => self.ename(*i),
            Ty::Struct(i) => self.sname(*i),
            _ => "x".into(),
        }
    }
    fn kmangle(&self, k: &K) -> String {
        match k {
            K::Num(t) => self.mangle(t),
            K::Bool => "bool".into(),
            K::Str => "str".into(),
            K::Struct(i) => self.mangle(&Ty::Struct(*i)),
            K::Arr(t) => format!("arr_{}", self.mangle(t)),
            K::Void => "void".into(),
            _ => "x".into(),
        }
    }
    /// The C type of an item in memory, or of a number.
    fn item(&mut self, t: &Ty) -> String {
        match t {
            Ty::Int => "int32_t".into(),
            Ty::Long => "int64_t".into(),
            Ty::U64 => "uint64_t".into(),
            Ty::Float => "double".into(),
            Ty::F32 => "float".into(),
            Ty::I8 => "int8_t".into(),
            Ty::U8 => "uint8_t".into(),
            Ty::I16 => "int16_t".into(),
            Ty::U16 => "uint16_t".into(),
            Ty::U32 => "uint32_t".into(),
            Ty::Bool => "bool".into(),
            Ty::Ptr => "void *".into(),
            Ty::Enum(i, _) => {
                self.enum_(*i);
                self.ename(*i)
            }
            Ty::Struct(i) => {
                self.struct_(*i);
                self.sname(*i)
            }
            _ => unreachable!(),
        }
    }
    fn enum_(&mut self, i: usize) {
        if !self.enums.contains(&i) {
            self.enums.push(i);
        }
    }
    fn struct_(&mut self, i: usize) {
        if self.structs.contains(&i) {
            return;
        }
        for t in self.p.structs[i].tys.clone() {
            if let Ty::Struct(j) = t {
                self.struct_(j);
            }
            if let Ty::Enum(j, _) = t {
                self.enum_(j);
            }
        }
        self.structs.push(i);
    }
    fn typedef(&mut self, name: &str, body: String, align: &str) {
        if self.seen.insert(name.to_string()) {
            self.types.push(format!("#ifndef FL_TYPE_{name}\n#define FL_TYPE_{name}\ntypedef {body} {name};\nFL_STATIC_ASSERT(FL_ALIGNOF({name}) == FL_ALIGNOF({align}));\n#endif\n"));
        }
    }
    /// The C type of `k` in the header.
    fn cty(&mut self, k: &K) -> String {
        match k {
            K::Num(t) => self.item(t),
            K::Bool => "bool".into(),
            K::Str => "fl_str".into(),
            K::Struct(i) => self.item(&Ty::Struct(*i)),
            K::Void => "void".into(),
            K::Arr(t) => {
                let (it, n) = (self.item(t), format!("fl_arr_{}", self.mangle(t)));
                self.typedef(&n, format!("struct {{ {it} *ptr; int64_t len; }}"), "int64_t");
                n
            }
            K::Strs => {
                self.typedef("fl_arr_str", "struct { fl_str *ptr; int64_t len; }".into(), "int64_t");
                "fl_arr_str".into()
            }
            K::Fn(ps, r) => {
                let ms: Vec<String> = ps.iter().map(|k| self.kmangle(k)).collect();
                let n = format!("fl_fn_{}__{}", if ms.is_empty() { "void".into() } else { ms.join("_") }, self.kmangle(r));
                let rt = self.cty(r);
                let pt: String = ps.iter().map(|k| format!(", {}", self.cty(k))).collect();
                self.typedef(&n, format!("struct {{ {rt} (*fn)(void *ctx{pt}); void *ctx; }}"), "void *");
                n
            }
        }
    }
    /// The C type of `k` inside, as cgen has it.
    fn ity(&self, k: &K) -> String {
        match k {
            K::Num(t) => (self.ity)(t),
            K::Bool => "uint8_t".into(),
            K::Str => "tn_str *".into(),
            K::Struct(i) => (self.ity)(&Ty::Struct(*i)),
            K::Void => "void".into(),
            K::Arr(_) | K::Strs => "tn_arr *".into(),
            K::Fn(..) => "void *".into(),
        }
    }
    /// A C value `v` of `k` as Fledge has it.
    fn cin(&mut self, k: &K, v: &str) -> String {
        match k {
            K::Num(t) => format!("({})({v})", (self.ity)(t)),
            K::Bool => format!("(uint8_t)(({v}) != 0)"),
            K::Str => format!("tn_lib_str(({v}).ptr, ({v}).len)"),
            K::Struct(i) => {
                let s = self.sname(*i);
                if self.p.structs[*i].value { format!("fl_in_{s}({v})") } else { format!("fl_inp_{s}({v})") }
            }
            K::Arr(t) => {
                let it = if let Ty::Struct(_) = t { (self.ity)(t) } else { self.item(t) };
                format!("tn_lib_view(({v}).ptr, ({v}).len, sizeof({it}))")
            }
            K::Strs => format!("tn_lib_strs(({v}).ptr, ({v}).len)"),
            K::Fn(ps, r) => {
                let n = self.fn_index(ps, r);
                format!("tn_lib_closure((void *)fl_tramp{n}, (void *)({v}).fn, ({v}).ctx)")
            }
            K::Void => unreachable!(),
        }
    }
    /// A Fledge value `v` of `k` as C gets it.
    fn cout(&mut self, k: &K, v: &str) -> String {
        match k {
            K::Num(t) => format!("({})({v})", self.item(t)),
            K::Bool => format!("(({v}) != 0)"),
            K::Str => format!("(fl_str){{ tn_lib_cstr({v}), ({v})->len }}"),
            K::Struct(i) => {
                let s = self.sname(*i);
                if self.p.structs[*i].value { format!("fl_out_{s}({v})") } else { format!("fl_out_{s}(*({v}))") }
            }
            K::Arr(t) => {
                let n = self.cty(k);
                let it = self.item(t);
                format!("({n}){{ ({it} *)({v})->p, ({v})->len }}")
            }
            K::Strs => format!("(fl_arr_str){{ (fl_str *)tn_lib_out_strs({v}), ({v})->len }}"),
            K::Fn(ps, r) => {
                let n = self.fn_index(ps, r);
                let t = self.cty(k);
                format!("({t}){{ fl_shim{n}, {v} }}")
            }
            K::Void => unreachable!(),
        }
    }
    /// The number of a signature of function values; makes its trampoline (C function in a Fledge value) and
    /// shim (Fledge value as a C function) the first time.
    fn fn_index(&mut self, ps: &[K], r: &K) -> usize {
        if let Some(i) = self.fns.iter().position(|(a, b)| a == ps && b == r) {
            return i;
        }
        let n = self.fns.len();
        self.fns.push((ps.to_vec(), r.clone()));
        let (crt, irt) = (self.cty(r), self.ity(r));
        let cps: Vec<String> = ps.iter().map(|k| self.cty(k)).collect();
        let ips: Vec<String> = ps.iter().map(|k| self.ity(k)).collect();
        let mut o = String::new();
        // Fledge calls a C function: (self, values as Fledge has them)
        let params: String = ips.iter().enumerate().map(|(i, t)| format!(", {t} b{i}")).collect();
        let _ = writeln!(o, "static {irt} fl_tramp{n}(void *self{params}) {{");
        let args: Vec<String> = ps.iter().enumerate().map(|(i, k)| self.cout(k, &format!("b{i}"))).collect();
        let cpt: String = cps.iter().map(|t| format!(", {t}")).collect();
        let call = format!("(({crt} (*)(void *{cpt}))((void **)self)[1])(((void **)self)[2]{})", args.iter().map(|a| format!(", {a}")).collect::<String>());
        if *r == K::Void {
            let _ = writeln!(o, "\t{call};\n}}");
        } else {
            let chk = self.checks(r, "r", "the result of a C function that Fledge called through a function value");
            let _ = writeln!(o, "\t{crt} r = {call};\n\t{chk}return {};\n}}", self.cin(r, "r"));
        }
        // C calls a Fledge function value: (ctx, values as C has them)
        let params: String = cps.iter().enumerate().map(|(i, t)| format!(", {t} a{i}")).collect();
        let _ = writeln!(o, "static {crt} fl_shim{n}(void *ctx{params}) {{");
        let args: Vec<String> = ps.iter().enumerate().map(|(i, k)| self.cin(k, &format!("a{i}"))).collect();
        let ipt: String = ips.iter().map(|t| format!(", {t}")).collect();
        let call = format!("(({irt} (*)(void *{ipt}))*(void **)ctx)(ctx{})", args.iter().map(|a| format!(", {a}")).collect::<String>());
        o.push_str("\ttn_lib_frame fr;\n");
        o.push_str("\ttn_lib_enter(&fr, 0);\n\tif (!sigsetjmp(fr.j, 0)) {\n\t\ttn_lib_globals_ready();\n");
        if self.debug {
            let _ = writeln!(o, "\t\ttn_lib_chk(ctx, \"the ctx of a function value that C called\");");
            for (i, k) in ps.iter().enumerate() {
                let c = self.checks(k, &format!("a{i}"), &format!("parameter {} of a function value that C called", i + 1));
                if !c.is_empty() {
                    let _ = writeln!(o, "\t\t{c}");
                }
            }
        }
        if *r == K::Void {
            let _ = writeln!(o, "\t\t{call};\n\t\ttn_lib_ok();");
        } else {
            let _ = writeln!(o, "\t\t{irt} x = {call};\n\t\ttn_lib_ok();\n\t\t{crt} r = {};", self.cout(r, "x"));
        }
        o.push_str(&after(if *r == K::Void { "" } else { &crt }, "memset(&r, 0, sizeof r)", false));
        self.code.push_str(&o);
        n
    }
}

/// Whether a value of type `t` can hold a function value: the C function behind it may keep what it gets.
fn holds_fn(p: &Prog, t: &Ty, seen: &mut Vec<(bool, usize)>) -> bool {
    match t {
        Ty::Fn(..) => true,
        Ty::Arr(x) => holds_fn(p, x, seen),
        Ty::Map(k, v) => holds_fn(p, k, seen) || holds_fn(p, v, seen),
        Ty::Struct(i) if !seen.contains(&(true, *i)) => {
            seen.push((true, *i));
            p.structs[*i].tys.iter().any(|x| holds_fn(p, x, seen))
        }
        Ty::Enum(i, _) if !seen.contains(&(false, *i)) => {
            seen.push((false, *i));
            p.enums[*i].variants.iter().flat_map(|v| &v.tys).any(|x| holds_fn(p, x, seen))
        }
        _ => false,
    }
}

/// The end of a wrapper that has the result, a `ty`, in `r` ("": none): `none` sets `r` after a runtime error, `num`: what the
/// call made is garbage now (tn_lib_leave_num).
/// No variable lives across the jump, which would have to be volatile.
fn after(ty: &str, none: &str, num: bool) -> String {
    let leave = if num { "tn_lib_leave_num" } else { "tn_lib_leave" };
    if ty.is_empty() {
        return format!("\t\t{leave}(&fr);\n\t}} else tn_lib_failed(&fr);\n}}\n");
    }
    format!("\t\t{leave}(&fr);\n\t\treturn r;\n\t}}\n\ttn_lib_failed(&fr);\n\t{};\n\t{none};\n\treturn r;\n}}\n", decl(ty, "r"))
}

/// `int32_t n`, `void *p`
fn decl(t: &str, n: &str) -> String {
    if t.ends_with('*') { format!("{t}{n}") } else { format!("{t} {n}") }
}

/// The C type of `t` for C, and how a `T?` parameter looks.
fn par_cty(g: &mut Gen, x: &Par) -> String {
    match x {
        Par::Plain(k) => g.cty(k),
        Par::Opt(k, _) => format!("const {}*", decl(&g.cty(k), "")),
    }
}

/// The structs and enums that the exported functions reach through their parameters and results.
fn reached(p: &Prog) -> (Vec<usize>, Vec<usize>) {
    fn walk(p: &Prog, t: &Ty, o: &mut (Vec<usize>, Vec<usize>)) {
        match t {
            Ty::Arr(x) => walk(p, x, o),
            Ty::Map(k, v) => {
                walk(p, k, o);
                walk(p, v, o);
            }
            Ty::Fn(ps, r) => {
                ps.iter().for_each(|x| walk(p, x, o));
                walk(p, r, o);
            }
            Ty::Struct(i) if !o.0.contains(i) => {
                o.0.push(*i);
                p.structs[*i].tys.iter().for_each(|x| walk(p, x, o));
            }
            Ty::Enum(i, _) if !o.1.contains(i) => {
                o.1.push(*i);
                p.enums[*i].variants.iter().flat_map(|v| &v.tys).for_each(|x| walk(p, x, o));
            }
            _ => {}
        }
    }
    let mut o = (vec![], vec![]);
    for (fi, _) in exports(p) {
        let f = &p.funcs[fi];
        (0..f.nparams).for_each(|k| walk(p, &f.locals[k], &mut o));
        walk(p, &f.ret_ty, &mut o);
    }
    o
}

/// C names of the structs and enums of the header: the Fledge name, or, when two of them have the same one (`a.Vec3`
/// and `b.Vec3`), the name of the file in front: `a_Vec3`, `b_Vec3`. Where that is taken too, folders in front of the
/// file (`x_a_Vec3`), and last a number behind (`a_Vec3_2`).
fn c_names(p: &Prog) -> (HashMap<usize, String>, HashMap<usize, String>) {
    let (ss, es) = reached(p);
    // each file: its first line (the lines of all files are counted together) and the parts of its path, the last first
    let files: Vec<(usize, Vec<String>)> = p
        .files
        .lines()
        .filter_map(|l| {
            let (n, path) = l.split_once(' ')?;
            let path = path.trim_matches('"').trim_end_matches(".fdg");
            Some((n.parse().ok()?, path.rsplit(['/', '\\']).filter(|x| !matches!(*x, "" | "." | "..")).map(plain_name).collect()))
        })
        .collect();
    let file = |sp: Span| files.iter().rev().find(|f| f.0 <= sp.line).map_or(&[][..], |f| &f.1[..]);
    let all: Vec<(bool, usize, String, &[String])> = ss
        .iter()
        .map(|i| (true, *i, plain_name(&p.structs[*i].name), file(p.structs[*i].sp)))
        .chain(es.iter().map(|i| (false, *i, plain_name(&p.enums[*i].name), file(p.enums[*i].sp))))
        .collect();
    let mut names: Vec<String> = all.iter().map(|x| x.2.clone()).collect();
    let twice = |names: &[String]| -> Vec<usize> { (0..names.len()).filter(|&i| names.iter().filter(|n| **n == names[i]).count() > 1).collect() };
    // a name that only one type has stays: the others give way to it
    let (first, deepest) = (twice(&names), all.iter().map(|x| x.3.len()).max().unwrap_or(0));
    for parts in 1..=deepest {
        for i in twice(&names).into_iter().filter(|i| first.contains(i)) {
            let (n, f) = (&all[i].2, all[i].3);
            let path: Vec<&str> = f[..parts.min(f.len())].iter().rev().map(|x| x.as_str()).chain([n.as_str()]).collect();
            names[i] = path.join("_");
            if names[i].starts_with(|c: char| c.is_ascii_digit()) {
                names[i].insert(0, '_');
            }
        }
    }
    for i in twice(&names).into_iter().filter(|i| first.contains(i)) {
        if twice(&names).contains(&i) {
            names[i] = (2..).map(|k| format!("{}_{k}", names[i])).find(|n| !names.contains(n)).unwrap();
        }
    }
    let mut out = (HashMap::new(), HashMap::new());
    for ((st, i, ..), n) in all.iter().zip(names) {
        if *st { out.0.insert(*i, n) } else { out.1.insert(*i, n) };
    }
    out
}

/// Which functions of the program can neither stop with an error nor take memory, by their C (`texts`): it calls nothing
/// that could, and reaches nothing through a pointer. Arithmetic, conditions and structs of numbers are left.
struct Plain<'a> {
    bodies: HashMap<&'a str, &'a str>,
    known: HashMap<&'a str, bool>,
}
impl<'a> Plain<'a> {
    fn new(p: &Prog, names: &'a [String], texts: &'a [String]) -> Self {
        let mut bodies = HashMap::new();
        for d in texts.iter().flat_map(|t| t.split(crate::cgen::DEF)) {
            let Some((head, body)) = d.split_once(") {\n") else { continue };
            let head = &head[..head.find('(').unwrap_or(0)];
            let name = &head[head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i + 1)..];
            bodies.insert(name, body);
        }
        // functions of the C library for numbers
        let math = p.funcs.iter().zip(names).filter(|(f, _)| f.ext.as_ref().is_some_and(|x| crate::inline::libm(x) || crate::inline::pure(x)));
        Plain { bodies, known: math.map(|(_, n)| (n.as_str(), true)).collect() }
    }
    fn is(&mut self, name: &'a str) -> bool {
        if let Some(k) = self.known.get(name) {
            return *k;
        }
        self.known.insert(name, false); // also for a function that calls itself
        let ok = self.bodies.get(name).copied().is_some_and(|b| self.body(b));
        self.known.insert(name, ok);
        ok
    }
    fn body(&mut self, b: &'a str) -> bool {
        const CALLS: [&str; 33] = [
            "if", "while", "for", "switch", "return", "sizeof", "__builtin_expect", "__builtin_unreachable", "INT64_C", "UINT64_C", "tn_f2i", "tn_f2i32", "tn_f2u",
            "tn_lt_f32", "tn_lt_f64", "tn_min_f32", "tn_min_f64", "tn_max_f32", "tn_max_f64", "sqrt", "sqrtf", "floor", "floorf", "ceil",
            "ceilf", "trunc", "truncf", "fabs", "fabsf", "fmin", "fmax", "fminf", "fmaxf",
        ];
        if ["->", "\"", "#", "(&", " &tn", "= &"].iter().any(|w| b.contains(w)) {
            return false;
        }
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let (x, mut i) = (b.as_bytes(), 0);
        while i < x.len() {
            if !word(x[i]) {
                i += 1;
                continue;
            }
            let from = i;
            while i < x.len() && word(x[i]) {
                i += 1;
            }
            let w = &b[from..i];
            if w.starts_with(|c: char| c.is_ascii_digit()) || CALLS.contains(&w) {
                continue;
            }
            // whatever belongs to the runtime can stop, take memory or be a variable of the module
            if w.starts_with("tn_") || w.contains("asm") || b[i..].trim_start().starts_with('(') && !self.is(w) {
                return false;
            }
        }
        true
    }
}

/// The header, and the C of the wrappers that goes into a unit of its own. `names`: C names of the functions
/// (cgen), `ity`: C types of the values inside (cgen), `texts`: the C of the program.
pub fn emit(p: &Prog, names: &[String], ity: &dyn Fn(&Ty) -> String, lib: &Lib, stem: &str, texts: &[String]) -> (String, String) {
    let mut plain = Plain::new(p, names, texts);
    let mut g = Gen { p, ity, types: vec![], seen: Default::default(), structs: vec![], enums: vec![], fns: vec![], code: String::new(), names: vec![], tp: lib.names.clone(), debug: lib.debug, cn: c_names(p) };
    let pre = &lib.prefix;
    let api = if lib.windows && lib.shared { "__declspec(dllexport)" } else if lib.windows { "" } else { "__attribute__((visibility(\"default\")))" };
    let mut decls = String::new();
    let mut wraps = String::new();
    // memory that a call made can outlive it only in a task, or where C keeps a function value
    let away = crate::conc::first_spawn(p).is_some() || p.funcs.iter().filter_map(|f| f.ext.as_ref()).any(|x| x.params.iter().any(|t| matches!(t, Ty::Fn(..))));
    for (fi, cname) in exports(p) {
        let cname = format!("{}{cname}", lib.names);
        let f = &p.funcs[fi];
        let pars: Vec<Par> = (0..f.nparams).map(|k| param(p, &f.locals[k], Some(&f.params[k].2)).unwrap()).collect();
        let r = ret(p, &f.ret_ty, f.ret.as_ref()).unwrap();
        let pnames: Vec<String> = (0..f.nparams)
            .map(|k| {
                let n = &f.params[k].0;
                if c_ident(n) && !KEYWORDS.contains(&n.as_str()) && !n.starts_with("fl_") && !n.starts_with("tn_") { n.clone() } else { format!("a{k}") }
            })
            .collect();
        let (rty, out) = match &r {
            Ret::Plain(k) => (g.cty(k), None),
            Ret::Opt(k, _) | Ret::Res(k, ..) => ("int32_t".to_string(), (*k != K::Void).then(|| g.cty(k))),
        };
        // in the header with the names of Fledge, in the wrapper with names that no local there has
        let mut sigs = vec![];
        for names in [pnames.clone(), (0..pnames.len()).map(|k| format!("fl_a{k}")).collect()] {
            let mut ps: Vec<String> = pars.iter().zip(&names).map(|(x, n)| decl(&par_cty(&mut g, x), n)).collect();
            if let Some(o) = &out {
                ps.push(decl(&format!("{}*", decl(o, "")), if sigs.is_empty() { "out" } else { "fl_out" }));
            }
            sigs.push(format!("{}({})", decl(&rty, &cname), if ps.is_empty() { "void".into() } else { ps.join(", ") }));
        }
        let sig = &sigs[0];
        let pnames: Vec<String> = (0..pnames.len()).map(|k| format!("fl_a{k}")).collect();
        let doc = match &r {
            Ret::Plain(_) => String::new(),
            Ret::Opt(..) => " /* 0 and *out: a value; 1: none; 101: a runtime error */".into(),
            Ret::Res(..) => format!(" /* 0{}: done; 1: an error of `fail`, see {pre}error(); 101: a runtime error */", if out.is_some() { " and *out" } else { "" }),
        };
        // the one rule a host gets wrong: how long what it gets lives
        let rk = match &r {
            Ret::Plain(k) | Ret::Opt(k, _) | Ret::Res(k, ..) => k,
        };
        if matches!(rk, K::Str | K::Arr(_) | K::Strs | K::Fn(..)) {
            let what = if matches!(r, Ret::Plain(_)) { "the result" } else { "*out" };
            let _ = writeln!(decls, "/* {what} lives until the call after next on this thread: copy it, or call {pre}keep() to keep it until {pre}thread_end() */");
        }
        let _ = writeln!(decls, "{sig};{doc}");
        // arithmetic only: nothing to guard, and no memory to give back
        let number = |k: &K| matches!(k, K::Num(_) | K::Bool) || matches!(k, K::Struct(i) if p.structs[*i].value);
        if let (Ret::Plain(k), false) = (&r, lib.debug) {
            if number(k) && pars.iter().all(|x| matches!(x, Par::Plain(k) if number(k))) && plain.is(&names[fi]) {
                let args: Vec<String> = pars.iter().zip(&pnames).map(|(x, n)| if let Par::Plain(k) = x { g.cin(k, n) } else { unreachable!() }).collect();
                let call = format!("{}({})", names[fi], args.join(", "));
                let _ = writeln!(wraps, "{api} {} {{\n\ttn_lib_ok();\n\t{} x = {call};\n\treturn {};\n}}", sigs[1], (g.ity)(&f.ret_ty), g.cout(k, "x"));
                continue;
            }
        }
        // the wrapper
        let mut w = format!("{api} {} {{\n\ttn_lib_frame fr;\n", sigs[1]);
        if lib.debug {
            let _ = writeln!(w, "\ttn_lib_fn = \"{cname}\";");
        }
        // a result that is no memory: the call can give all its memory back at once, if nobody else may hold some of it
        let num = !lib.debug && !away && no_memory(p, rk) && !matches!(r, Ret::Res(..)) && f.locals[..f.nparams].iter().all(|t| !holds_fn(p, t, &mut vec![]));
        w.push_str(if num { "\ttn_lib_enter_num(&fr);\n" } else { "\ttn_lib_enter(&fr, 1);\n" });
        w.push_str("\tif (!sigsetjmp(fr.j, 0)) {\n\t\ttn_lib_globals_ready();\n");
        if lib.debug {
            for (k, x) in pars.iter().enumerate() {
                let what = format!("{cname}: parameter `{}`", f.params[k].0);
                let c = match x {
                    Par::Plain(kk) => g.checks(kk, &pnames[k], &what),
                    Par::Opt(kk, _) => {
                        let n = &pnames[k];
                        format!("tn_lib_chk({n}, \"{what}\"); if ({n}) {{ {}}}", g.checks(kk, &format!("(*{n})"), &what))
                    }
                };
                if !c.is_empty() {
                    let _ = writeln!(w, "\t\t{c}");
                }
            }
        }
        let args: Vec<String> = (0..pars.len()).map(|k| format!("q{k}")).collect();
        // arrays last and together: the other values may take memory, so one question whether all headers fit is enough
        let (arrs, rest): (Vec<usize>, Vec<usize>) = (0..pars.len()).partition(|&k| matches!(pars[k], Par::Plain(K::Arr(_))));
        let room = arrs.len() > 1;
        for &k in rest.iter().chain(&arrs) {
            let (x, n) = (&pars[k], &pnames[k]);
            let it = (g.ity)(&f.locals[k]);
            if room && k == arrs[0] {
                let _ = writeln!(w, "\t\tint room = tn_lib_room({});", arrs.len());
            }
            let v = match x {
                Par::Plain(kk @ K::Arr(_)) if room => g.cin(kk, n).replacen("tn_lib_view(", "tn_lib_view_in(&room, ", 1),
                Par::Plain(kk) => g.cin(kk, n),
                Par::Opt(kk, e) => {
                    let inner = g.cin(kk, &format!("(*{n})"));
                    if p.enums[*e].value {
                        format!("{n} ? (E{e}){{ .tag = 0, .v0_0 = {inner} }} : (E{e}){{ .tag = 1 }}")
                    } else {
                        let _ = writeln!(w, "\t\ttn_enum *o{k} = (tn_enum *)&tags[1];\n\t\tif ({n}) {{ V{e}_0 *fl_o = tn_alloc(sizeof(V{e}_0)); fl_o->tag = 0; fl_o->f0 = {inner}; o{k} = (tn_enum *)fl_o; }}");
                        format!("o{k}")
                    }
                }
            };
            let _ = writeln!(w, "\t\t{it} q{k} = {v};");
        }
        let call = format!("{}({})", names[fi], args.join(", "));
        let irt = (g.ity)(&f.ret_ty);
        match &r {
            Ret::Plain(K::Void) => {
                let _ = writeln!(w, "\t\t{call};\n\t\ttn_lib_ok();");
            }
            Ret::Plain(k) => {
                let _ = writeln!(w, "\t\t{irt} x = {call};\n\t\ttn_lib_ok();\n\t\t{} = {};", decl(&rty, "r"), g.cout(k, "x"));
            }
            Ret::Opt(k, e) | Ret::Res(k, e, _) => {
                let value = p.enums[*e].value;
                let _ = writeln!(w, "\t\tint32_t r;\n\t\t{irt} x = {call};\n\t\ttn_lib_ok();");
                let tag = if value { "x.tag".to_string() } else { "((tn_enum *)x)->tag".into() };
                let payload = |v: usize| if value { format!("x.v{v}_0") } else { format!("((V{e}_{v} *)x)->f0") };
                let mut body = String::new();
                if *k != K::Void {
                    let _ = write!(body, "if (fl_out) *fl_out = {}; ", g.cout(k, &payload(0)));
                }
                let _ = writeln!(w, "\t\tif ({tag} == 0) {{ {body}r = 0; }}");
                match &r {
                    Ret::Res(_, _, et) => {
                        let ev = payload(1);
                        let fail = match et {
                            Ty::Str => format!("tn_lib_fail(({ev})->d, ({ev})->len, -1)"),
                            Ty::Enum(en, size) => {
                                if !g.names.contains(en) {
                                    g.names.push(*en);
                                    let names: Vec<String> = p.enums[*en].variants.iter().map(|v| format!("\"{}\"", v.name)).collect();
                                    let _ = writeln!(g.code, "static const char *const fl_en{en}[] = {{ {} }};", names.join(", "));
                                }
                                let t = if *size > 0 { format!("(int32_t)({ev})") } else if p.enums[*en].value { format!("({ev}).tag") } else { format!("((tn_enum *)({ev}))->tag") };
                                format!("int32_t t = {t}; tn_lib_fail(fl_en{en}[t], -1, t)")
                            }
                            _ => unreachable!(),
                        };
                        let _ = writeln!(w, "\t\telse {{ {fail}; r = 1; }}");
                    }
                    _ => {
                        let _ = writeln!(w, "\t\telse r = 1;");
                    }
                }
            }
        }
        w.push_str(&match &r {
            Ret::Plain(K::Void) => after("", "", num),
            Ret::Plain(_) => after(&rty, "memset(&r, 0, sizeof r)", num),
            _ => after(&rty, "r = 101", num),
        });
        wraps.push_str(&w);
    }
    // the header
    let guard: String = format!("FLEDGE_{}H", pre.to_uppercase());
    let mut h = String::new();
    let how = if lib.debug { "a debug library, made by `fledge build --lib`: it checks what you pass back (FDG1031)" } else { "made by `fledge build --release --lib`" };
    let _ = writeln!(h, "/* {stem}.h: the C interface of the Fledge library {stem}, {how}. Do not edit.");
    h.push_str(" * Rules (spec/export.md): call from any thread; a str, array or function value you get stays valid during the next\n");
    let _ = writeln!(h, " * call on the same thread and is freed when the call after it starts, unless {pre}keep() keeps it until {pre}thread_end(). */");
    let _ = writeln!(h, "#ifndef {guard}\n#define {guard}\n#include <stdint.h>\n#include <stddef.h>\n#ifndef __cplusplus\n#include <stdbool.h>\n#endif\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n");
    h.push_str("#ifndef FL_STATIC_ASSERT\n#ifdef __cplusplus\n#define FL_STATIC_ASSERT(x) static_assert(x, #x)\n#else\n#define FL_STATIC_ASSERT(x) _Static_assert(x, #x)\n#endif\n#endif\n\n");
    h.push_str("#ifndef FL_ALIGNOF\n#ifdef __cplusplus\n#define FL_ALIGNOF(T) alignof(T)\n#else\n#define FL_ALIGNOF(T) _Alignof(T)\n#endif\n#endif\n");
    h.push_str("#ifndef FL_TYPE_fl_str\n#define FL_TYPE_fl_str\n/* a text: len bytes at ptr, then a zero byte. Given to Fledge, len -1 means up to the zero byte. */\n");
    h.push_str("typedef struct { const char *ptr; int64_t len; } fl_str;\nstatic inline fl_str fl_cstr(const char *s) { fl_str r; r.ptr = s; r.len = -1; return r; }\n#endif\n");
    h.push_str("FL_STATIC_ASSERT(FL_ALIGNOF(fl_str) == FL_ALIGNOF(int64_t));\n");
    let mut body = String::new();
    // enums and structs, each after those it holds
    for e in g.enums.clone() {
        let en = &p.enums[e];
        let n = g.ename(e);
        let it = match en.variants.len() {
            0..=256 => "uint8_t",
            257..=65536 => "uint16_t",
            _ => "int32_t",
        };
        let vs: Vec<String> = en.variants.iter().enumerate().map(|(k, v)| format!("{n}_{} = {k}", v.name)).collect();
        let _ = writeln!(body, "typedef {it} {n};\nenum {{ {} }};", vs.join(", "));
    }
    for s in g.structs.clone() {
        let st = &p.structs[s];
        let n = g.sname(s);
        let mut fs = String::new();
        for i in &st.vat.order {
            let t = st.tys[*i].clone();
            let ct = g.item(&t);
            let _ = write!(fs, "{ct} {}; ", st.fields[*i].0);
        }
        let how = if st.c { "in the order of the Fledge struct (@c)" } else { "largest first, as Fledge keeps them" };
        let _ = writeln!(body, "typedef struct {n} {{ {fs}}} {n}; /* fields: {how} */");
        // The allocator can raise the alignment of a mutable struct to eight.
        // Its C value has the alignment of its most aligned field, even when nested.
        let align = st.tys.iter().map(|t| match t {
            Ty::Struct(j) => p.structs[*j].vat.align,
            _ => t.size(),
        }).max().unwrap_or(1);
        let size = st.vat.size;
        let _ = writeln!(body, "FL_STATIC_ASSERT(sizeof({n}) == {});", (size + align - 1) / align * align);
        let _ = writeln!(body, "FL_STATIC_ASSERT(FL_ALIGNOF({n}) == {align});");
        for i in &st.vat.order {
            let _ = writeln!(body, "FL_STATIC_ASSERT(offsetof({n}, {}) == {});", st.fields[*i].0, st.vat.off[*i]);
        }
    }
    h.push_str(&body);
    for t in &g.types {
        h.push_str(t);
    }
    let _ = writeln!(h, "\n/* the library: {pre}init is optional (the first call does it); see spec/export.md */");
    let _ = writeln!(h, "#define FLEDGE_{}ABI_VERSION {ABI_VERSION}u", pre.to_uppercase());
    let _ = writeln!(h, "uint32_t {pre}abi_version(void); /* compare before calling the library */");
    let _ = writeln!(h, "void {pre}init(void);\nvoid {pre}keep(void); /* what calls on this thread made so far stays until {pre}thread_end */");
    let _ = writeln!(h, "void {pre}thread_end(void); /* frees all memory of this thread; call before it ends */");
    let _ = writeln!(h, "const char *{pre}error(void); /* after a call on this thread: NULL, the text of `fail`, or the JSON of a runtime error */");
    let _ = writeln!(h, "int32_t {pre}error_code(void); /* the variant of an error enum after `fail`, else -1 */");
    let _ = writeln!(h, "void {pre}on_error(void (*handler)(void *ctx, const char *json), void *ctx); /* called on every runtime error */");
    let _ = writeln!(h, "typedef struct fl_memory fl_memory; /* memory for data that stays between calls (spec/export.md, Memory of its own) */");
    let _ = writeln!(h, "fl_memory *{pre}memory_new(int64_t bytes); /* bytes: about how much it will hold, or 0; NULL without memory */");
    let _ = writeln!(h, "fl_memory *{pre}memory_use(fl_memory *m); /* calls on this thread keep what they make in m, NULL: as usual; gives what was used before */");
    let _ = writeln!(h, "int32_t {pre}memory_free(fl_memory *m); /* frees all that is in m, on any thread; 0 when m is in use */\n");
    h.push_str(&decls);
    let _ = writeln!(h, "\n#ifdef __cplusplus\n}}\n#endif\n#endif");
    // the unit: the header without its include of the C++ parts, helpers for structs, function values, wrappers
    let mut c = String::from("\n// ---- exported functions (src/export.rs) ----\n");
    c.push_str(&h);
    for s in g.structs.clone() {
        let n = g.sname(s);
        let it = format!("S_{}", p.structs[s].name);
        let _ = writeln!(c, "static inline {n} fl_out_{n}({it} v) {{ {n} r; memcpy(&r, &v, sizeof r); return r; }}");
        if p.structs[s].value {
            let _ = writeln!(c, "static inline {it} fl_in_{n}({n} v) {{ {it} r; memcpy(&r, &v, sizeof r); return r; }}");
        } else {
            let _ = writeln!(c, "static inline {it} *fl_inp_{n}({n} v) {{ {it} *r = tn_alloc(sizeof *r); memcpy(r, &v, sizeof *r); return r; }}");
        }
        let _ = writeln!(c, "FL_STATIC_ASSERT(sizeof({n}) == sizeof({it}));");
    }
    c.push_str(&g.code);
    c.push_str(&wraps);
    let _ = writeln!(c, "{api} uint32_t {pre}abi_version(void) {{ return {ABI_VERSION}u; }}");
    let _ = writeln!(c, "{api} void {pre}init(void) {{ tn_lib_init(); }}");
    let _ = writeln!(c, "{api} void {pre}keep(void) {{ tn_lib_keep(); }}");
    let _ = writeln!(c, "{api} void {pre}thread_end(void) {{ tn_lib_thread_end(); }}");
    let _ = writeln!(c, "{api} const char *{pre}error(void) {{ return tn_lib_error(); }}");
    let _ = writeln!(c, "{api} int32_t {pre}error_code(void) {{ return tn_lib_error_code(); }}");
    let _ = writeln!(c, "{api} void {pre}on_error(void (*h)(void *, const char *), void *ctx) {{ tn_lib_on_error(h, ctx); }}");
    let _ = writeln!(c, "{api} fl_memory *{pre}memory_new(int64_t bytes) {{ return (fl_memory *)tn_lib_memory_new(bytes); }}");
    let _ = writeln!(c, "{api} fl_memory *{pre}memory_use(fl_memory *m) {{ return (fl_memory *)tn_lib_memory_use((tn_lib_memory *)m); }}");
    let _ = writeln!(c, "{api} int32_t {pre}memory_free(fl_memory *m) {{ return tn_lib_memory_free((tn_lib_memory *)m); }}");
    if lib.debug {
        let _ = writeln!(c, "__attribute__((constructor)) static void fl_check(void) {{ tn_lib_check = 1; tn_lib_prefix = \"{pre}\"; }}");
    }
    // the `let` globals that the library only reads (main.rs, no_globals): set once by the first call (tn_lib_globals_ready), file by file as
    // before `main` (check/global.rs, order)
    let mut inits: Vec<usize> = (0..p.funcs.len()).filter(|i| p.funcs[*i].name.starts_with("0init")).collect();
    inits.sort_by_key(|i| std::cmp::Reverse(p.funcs[*i].name[5..].parse::<usize>().unwrap_or(0)));
    if !inits.is_empty() {
        let calls: String = inits.iter().map(|i| format!(" {}();", names[*i])).collect();
        let _ = writeln!(c, "static void fl_globals(void) {{{calls} }}\n__attribute__((constructor)) static void fl_globals_set(void) {{ tn_lib_globals = fl_globals; }}");
    }
    if !p.files.is_empty() {
        c.push_str("extern const char tn_prog_files[];\n__attribute__((constructor)) static void fl_files(void) { tn_lib_files = tn_prog_files; }\n");
    }
    if let Some(caps) = &p.caps {
        let _ = writeln!(c, "__attribute__((constructor)) static void fl_caps(void) {{ static const char s[] = {{ {}0 }}; tn_lib_caps = s; }}", crate::cgen::c_str(caps));
    }
    (h, c)
}

/// The ABI of generated C entry points, independent of the compiler version.
/// Bump only for an incompatible change (spec/export.md).
pub const ABI_VERSION: u32 = 1;
pub const LIB_FUNCTIONS: [&str; 10] = ["abi_version", "init", "keep", "thread_end", "error", "error_code", "on_error", "memory_new", "memory_use", "memory_free"];

/// The C names the library gives: for the list of exported symbols of the linker. `prefix`: of the functions of
/// the library (`geo_`), `names`: of the exported functions (`--prefix`).
pub fn symbols(p: &Prog, prefix: &str, names: &str) -> Vec<String> {
    let mut v: Vec<String> = exports(p).into_iter().map(|x| format!("{names}{}", x.1)).collect();
    for s in LIB_FUNCTIONS {
        v.push(format!("{prefix}{s}"));
    }
    v
}
