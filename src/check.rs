//! Name resolution and type checking. Reports every error it finds and
//! attaches a ready-to-apply fix when there is one obvious repair.
use crate::ast::*;
use crate::derive::{self, Kind, Need};
use crate::diag::{Diag, Span};
use crate::modules::{parallel_with, Files};
use crate::names::{links, Names, Variants};
use crate::shader::{lower::Found, G, S};
use crate::wrap::Modes;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod conc;
mod delete;
mod items;
pub(crate) use conc::all_part_stores;
mod shared;
mod generic;
mod stream;
mod sums;
pub mod global;
mod reflect;
mod cfg;
use conc::{visit, visit_expr, Node};
mod iface;
use iface::Ifaces;
use generic::{Generics, Inst};

#[derive(Clone)]
struct Local {
    name: String,
    id: usize,
    mutable: bool,
    /// span of the `let` keyword, so a fix can turn it into `var`
    kw: Option<Span>,
}

/// Checks the functions of one file after the other; `enter` sets the file, and with it the visible names.
#[derive(Clone)]
pub struct Checker<'a> {
    src: &'a str,
    /// `checked` and `unchecked` of the program
    modes: Arc<Modes>,
    files: &'a Files,
    /// number of the current file
    at: usize,
    /// the files of the structs and enums
    homes: (Vec<usize>, Vec<usize>),
    /// where names are used, if somebody asks: place, then file and name of the function, type or constant
    pub used: Option<Vec<(Span, usize, String)>>,
    /// expressions whose type src/shader/lower.rs did not know, and those of them that are vectors, matrices or numbers
    found: &'a Found,
    /// the nearest names of unknown functions, by name and number of arguments
    near: HashMap<(String, usize), Option<String>>,
    seen: Vec<(Span, G)>,
    pub errs: Vec<Diag>,
    /// variables of a T? or T! that an error already showed used as a T, in this function: later uses add nothing
    unwrapped: Vec<usize>,
    /// the structs that Prog::is_shared names
    shared_types: Vec<usize>,
    /// `@c` structs, which `delete` cannot free
    c_structs: Vec<usize>,
    /// Empty tag structs declared beside a single explicitly thread-safe C library.
    shared_tags: Vec<usize>,
    /// FDG2xxx, which do not stop the program; `front` takes them out of the errors
    pub warns: Vec<Diag>,
    /// the type of the `let` being checked, when it is written `float` or `f32`: a fix of FDG2003 makes it f64
    f32_at: Option<Span>,
    /// inside so many copies that are checked ahead, see `ahead`
    ahead: u32,
    /// name, fields, and whether it is a `value struct`
    structs: Vec<(String, Vec<(String, Ty)>, bool)>,
    snames: Names<usize>,
    /// name and variants
    enums: Vec<(String, Vec<(String, Vec<Ty>)>)>,
    enames: Names<Ty>,
    /// the enums that have a variant of this name
    variants: Variants,
    funcs: Names<(usize, Vec<Ty>, Ty)>,
    /// a literal per constant; None until its definition is reached
    consts: Names<Option<Expr>>,
    locals: Vec<Ty>,
    /// the values each local can have
    ranges: Vec<Rg>,
    /// per block: ranges narrowed by an `if` that leaves the block, with their old values
    narrowed: Vec<Vec<(usize, Rg)>>,
    scopes: Vec<Vec<Local>>,
    ret: Ty,
    loops: usize,
    /// readers and writers that derive.rs has to make
    pub needs: Vec<Need>,
    /// for each enum, what it holds if it was made for a `T?` or `T!E`
    wraps: Vec<Option<Wrap>>,
    /// the function that is checked has a `delete`
    deletes: bool,
    /// in `main` or a test, where an error that `?` finds stops the program
    in_main: bool,
    /// in the `?` of `ended(q)` at the end of a loop over a stream: an error stops the program where it cannot return
    stream_end: bool,
    /// map, filter, sum, count, any or all over a stream, with the type of its items: src/check/stream.rs `fold`
    fold: Option<(B, Ty)>,
    /// for Func::has of this function
    has: u8,
    /// the next expression is the whole value of a `let`, `=`, `return` or call statement
    top: bool,
    /// inside so many inline functions, where `?` cannot return
    funs: usize,
    /// the functions of the standard module regex that take a pattern first
    regex: Vec<usize>,
    /// functions with `requires` (src/contracts.rs), and generic ones by their index in `gen`: their calls tell
    /// the runtime the line of the call
    takes: HashSet<usize>,
    gtakes: HashSet<usize>,
    /// the extern functions of the standard module math
    libm: Vec<usize>,
    /// inside a function value: the first local id of it; the variables before it are copies there
    fence: usize,
    /// generic functions and structs as written, and their names
    gen: Arc<Generics>,
    gfuncs: Names<usize>,
    gstructs: Names<usize>,
    /// types of the type parameters of the generic function or struct being checked or made
    tenv: Vec<(String, Ty)>,
    /// the type parameters of the generic function that is checked for itself, see Ty::Param
    tps: Vec<TParam>,
    /// instances of generic functions and structs
    finst: Vec<Inst>,
    sinst: Vec<Inst>,
    /// functions written in the program; instances come after them
    nfuncs: usize,
    /// how many instances led to the one being checked, and struct instances being made inside each other
    depth: usize,
    sdepth: usize,
    /// may new enums for `T?` and `T!E` be made now; not while functions are checked in parallel
    grow: bool,
    /// module-level variables by name: their number in `Prog::globals`
    globals: Names<usize>,
    /// of each global: type (Err until known), whether it is a `var`
    gtys: Vec<(Ty, bool)>,
    /// the struct `GLOBALS`, if the program has globals
    gstruct: Option<usize>,
    /// checking the function that sets the globals, which may set a `let` too
    initing: bool,
    /// interfaces, impls and operators (src/check/iface.rs)
    ifs: Arc<Ifaces>,
    /// per file: the names of the functions of its interfaces, with the interface
    imethods: Names<Vec<usize>>,
    /// where a generic calls a function of an interface on its type parameter: the interface, for the instances
    ipicked: HashMap<usize, usize>,
    /// an operator call that `infer` makes of the expression just checked: name and function
    op_call: Option<(String, usize)>,
}

/// What a `T?` or `T!E` holds: the value (Void for `!E`), and the error (None for `T?`, Str for `T!`).
/// Each is an enum with the variants `some(T)` and `none`, or `ok(T)` and `err(E)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrap {
    pub val: Ty,
    pub err: Option<Ty>,
}

/// An expression made by the checker.
/// Whether a function starts with `let at'line = ?call_line()` (src/contracts.rs).
fn takes_line(f: &Func) -> bool {
    matches!(f.body.first(), Some(Stmt { k: SK::Let(n, ..), .. }) if n == "at'line")
}
/// The last argument of a call that can carry the line of the call (`?line(n, x)`, see B::Line): a number, bool,
/// str, array or map, so that every backend passes it as one value.
fn line_arg(args: &mut [Expr], sp: Span) {
    let ok = |t: &Ty| matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Str | Ty::Arr(_) | Ty::Map(..));
    if let Some(a) = args.iter_mut().rev().find(|a| ok(&a.ty)) {
        let (ty, rg, asp) = (a.ty.clone(), a.rg, a.sp);
        let x = std::mem::replace(a, made(EK::Bool(false), asp, Ty::Bool));
        let n = made(EK::Int(sp.line as i128), sp, Ty::Long);
        *a = Expr { rg, ..made(EK::Call("?line".into(), sp, vec![n, x], Callee::Builtin(B::Line)), asp, ty) };
    }
}
fn made(k: EK, sp: Span, ty: Ty) -> Expr {
    Expr { k, sp, rg: ty.rg(), ty, paren: false, height: 1 }
}
/// The arm of a made match for variant `v`.
fn made_arm(v: usize, binds: Vec<(usize, usize)>, body: Vec<Stmt>, value: Option<Expr>, sp: Span) -> Arm {
    Arm { pats: vec![], body, value, sp, keys: vec![Key::Int(v as i64)], rest: false, binds }
}
/// `e` as the first variant of the enum `en`, of type `ty`. A match gets it in each arm.
fn wrap(e: &mut Expr, en: usize, ty: &Ty) {
    wrap_as(e, en, 0, ty)
}
/// `e` as the variant `v` of the enum `en`, of type `ty`.
fn wrap_as(e: &mut Expr, en: usize, v: usize, ty: &Ty) {
    if let EK::Match(m) = &mut e.k {
        m.arms.iter_mut().filter_map(|a| a.value.as_mut()).for_each(|x| wrap_as(x, en, v, ty));
        e.ty = ty.clone();
        e.rg = ANY;
        return;
    }
    let x = std::mem::replace(e, made(EK::Known, e.sp, ty.clone()));
    e.paren = x.paren;
    e.k = EK::Variant(en, v, vec![x]);
}
/// The types written in `let` statements.
fn let_types<'t>(b: &'t [Stmt], out: &mut Vec<&'t TyEx>) {
    let arms = |m: &'t Match, out: &mut Vec<&'t TyEx>| m.arms.iter().for_each(|a| let_types(&a.body, out));
    for s in b {
        match &s.k {
            SK::Let(_, _, _, _, t, e, _) => {
                out.extend(t.iter());
                if let EK::Match(m) = &e.k {
                    arms(m, out);
                }
            }
            SK::Assign(_, _, e) | SK::Return(Some(e)) => {
                if let EK::Match(m) = &e.k {
                    arms(m, out);
                }
            }
            SK::If(_, x, y) => {
                let_types(x, out);
                let_types(y, out);
            }
            SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => let_types(x, out),
            SK::Match(m) => arms(m, out),
            SK::Conc(c) => match &**c {
                Conc::For { body, .. } | Conc::Lock { body, .. } => let_types(body, out),
                Conc::Block { lines, .. } => out.extend(lines.iter().filter_map(|l| l.ty.as_ref())),
            },
            _ => {}
        }
    }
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
/// The file in front of a name, if any, and the name there: `shapes.area`.
fn split(n: &str) -> (&str, &str) {
    n.split_once('.').unwrap_or(("", n))
}
/// The one clearly closest name, if any. Ties give no suggestion.
pub fn nearest<'x>(n: &str, all: impl Iterator<Item = &'x str>) -> Option<String> {
    let (file, n) = split(n);
    let max = (n.len() / 3).max(1);
    let mut elsewhere = vec![];
    let mut near = |x: &'x str| {
        let (f, short) = split(x);
        if f == file {
            return Some((dist(n, short), x));
        }
        if file == "" && short == n {
            elsewhere.push(x); // `area` instead of `shapes.area`
        }
        None
    };
    let mut c: Vec<(usize, &str)> = all.filter_map(&mut near).filter(|x| x.0 <= max && x.0 < n.len()).collect();
    elsewhere.sort();
    elsewhere.dedup();
    if let [x] = elsewhere[..] {
        return if c.is_empty() { Some(x.into()) } else { None };
    }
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
pub fn misspelt(n: &str, x: &str) -> bool {
    let (n, x) = (split(n).1, split(x).1);
    let digits = |s: &str| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
    let (a, b): (Vec<&str>, Vec<&str>) = (n.split('_').collect(), x.split('_').collect());
    let words = if a.len() == b.len() { a.iter().zip(&b).all(|(a, b)| a == b || a.len() > 3) } else { n.len() > 3 };
    words && digits(n) == digits(x)
}
/// The built-in that a name from another language stands for.
fn alias(n: &str) -> Option<&'static str> {
    Some(match n {
        "println" | "printf" | "echo" => "print",
        "to_string" | "toString" | "string" | "String" => "str",
        "length" | "size" => "len",
        "append" => "push",
        "contains_key" | "containsKey" | "has_key" => "has",
        "fabs" => "abs",
        "is_float" => "is_f64",
        "includes" => "contains",
        "strip" => "trim",
        "to_upper" | "to_uppercase" | "toUpperCase" | "to_ascii_uppercase" => "upper",
        "to_lower" | "to_lowercase" | "toLowerCase" | "to_ascii_lowercase" => "lower",
        "startswith" | "startsWith" => "starts_with",
        "endswith" | "endsWith" => "ends_with",
        "replace_all" | "replaceAll" => "replace",
        "index_of" | "indexOf" | "index" => "find",
        "substring" => "slice",
        "isize" | "usize" => "long",
        // other languages: spec/from/*.md
        "parseInt" | "intval" | "atoi" => "int",
        "parseFloat" | "floatval" | "tonumber" | "Number" | "atof" => "f64",
        "file_get_contents" => "read_file",
        "file_put_contents" => "write_file",
        "ToUpper" | "ToUpperInvariant" | "uppercase" | "uppercased" | "upcase" => "upper",
        "ToLower" | "ToLowerInvariant" | "lowercase" | "lowercased" | "downcase" => "lower",
        "Trim" => "trim",
        "Contains" => "contains",
        "StartsWith" | "hasPrefix" => "starts_with",
        "EndsWith" | "hasSuffix" => "ends_with",
        "Replace" => "replace",
        "IndexOf" => "find",
        "Split" => "split",
        "ContainsKey" => "has",
        "add" | "Add" | "push_back" | "add_last" | "addLast" => "push",
        "ToString" => "str",
        "clone" | "Clone" => "copy",
        _ => return None,
    })
}
/// A function of PHP or Lua with `argc` arguments: the built-in, and which arguments it takes in which order.
fn php_call(n: &str, argc: usize) -> Option<(&'static str, &'static [usize])> {
    Some(match (n, argc) {
        ("strlen" | "count" | "sizeof", 1) => ("len", &[0]),
        ("explode", 2) => ("split", &[1, 0]),
        ("implode", 2) => ("join", &[1, 0]),
        ("str_replace", 3) => ("replace", &[2, 0, 1]),
        ("strpos", 2) => ("find", &[0, 1]),
        ("array_push", 2) => ("push", &[0, 1]),
        ("in_array", 2) => ("contains", &[1, 0]),
        ("array_key_exists", 2) => ("has", &[1, 0]),
        ("strtoupper", 1) => ("upper", &[0]),
        ("strtolower", 1) => ("lower", &[0]),
        ("str_contains", 2) => ("contains", &[0, 1]),
        ("str_starts_with", 2) => ("starts_with", &[0, 1]),
        ("str_ends_with", 2) => ("ends_with", &[0, 1]),
        ("array_sum", 1) => ("sum", &[0]),
        ("array_keys", 1) => ("keys", &[0]),
        ("array_map", 2) => ("map", &[1, 0]),
        ("array_filter", 2) => ("filter", &[0, 1]),
        ("tostring" | "strval", 1) => ("str", &[0]),
        _ => return None,
    })
}
/// The $"..." string of a printf format `f` (its source, in quotes) with the values `args`, if each `%` is a
/// plain %d, %i, %u, %s, %v, %f, %g or %%. With `line`, the format must end in \n, which print adds.
fn printf_text(f: &str, args: &[String], line: bool) -> Option<String> {
    let body = f.strip_prefix('"')?.strip_suffix('"')?;
    let body = if line { body.strip_suffix("\\n")? } else { body };
    let (mut out, mut k, mut it) = (String::new(), 0, body.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '{' => out.push_str("{{"),
            '}' => out.push_str("}}"),
            '%' => match it.next()? {
                '%' => out.push('%'),
                'd' | 'i' | 'u' | 's' | 'v' | 'f' | 'g' => {
                    out.push_str(&format!("{{{}}}", args.get(k)?));
                    k += 1;
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    (k == args.len()).then(|| if k == 0 { format!("\"{body}\"") } else { format!("$\"{out}\"") })
}
/// Values printed with spaces between them, as Python's print(a, b) and console.log(a, b) do: one str.
fn spaced(list: &[String]) -> String {
    let lit = |a: &str| a.len() >= 2 && a.starts_with('"') && a.ends_with('"') && !a[1..a.len() - 1].contains(['{', '}', '\\', '"']);
    let parts: Vec<String> = list.iter().map(|a| if lit(a) { a[1..a.len() - 1].to_string() } else { format!("{{{a}}}") }).collect();
    let all = parts.join(" ");
    if list.iter().all(|a| lit(a)) { format!("\"{all}\"") } else { format!("$\"{all}\"") }
}
/// Does this int expression divide? Then `float(...)` around it would hide a lost fraction.
fn divides(e: &Expr) -> bool {
    match &e.k {
        EK::Bin(op, l, r) => *op == Op::Div || divides(l) || divides(r),
        EK::Neg(x) => divides(x),
        _ => false,
    }
}

/// The names of the built-in types, which a struct or enum cannot have. The first name of a type is the one
/// that messages and the docs use; the others are synonyms, accepted everywhere the first one is.
/// Renaming a type: change it here, in BUILTINS (its conversion function), and in `habit` below.
pub const TYPE_NAMES: &[(&str, Ty)] = &[
    ("int", Ty::Int),
    ("long", Ty::Long),
    ("u64", Ty::U64),
    ("i128", Ty::I128),
    ("u128", Ty::U128),
    ("f64", Ty::Float),
    ("f32", Ty::F32),
    ("bool", Ty::Bool),
    ("str", Ty::Str),
    ("ptr", Ty::Ptr),
    ("objc.id", Ty::Obj),
    ("i8", Ty::I8),
    ("i16", Ty::I16),
    ("u8", Ty::U8),
    ("u16", Ty::U16),
    ("u32", Ty::U32),
    // synonyms
    ("i32", Ty::Int),
    ("i64", Ty::Long),
    ("ulong", Ty::U64),
    ("double", Ty::Float),
    ("float", Ty::F32),
    ("byte", Ty::U8),
    ("sbyte", Ty::I8),
    ("short", Ty::I16),
    ("ushort", Ty::U16),
    ("uint", Ty::U32),
];
/// The built-in type of this name.
fn type_named(n: &str) -> Option<Ty> {
    TYPE_NAMES.iter().find(|x| x.0 == n).map(|x| x.1.clone())
}
/// The name that messages use for a built-in type.
pub(crate) fn type_name(t: &Ty) -> &'static str {
    TYPE_NAMES.iter().find(|x| x.1 == *t).map_or("?", |x| x.0)
}
pub(crate) fn is_type(n: &str) -> bool {
    TYPE_NAMES.iter().any(|x| x.0 == n)
}

/// Only numbers, so that it can take any integer type?
fn is_literal(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Huge(_) => true,
        EK::Neg(x) | EK::Inv(x) => is_literal(x),
        EK::Bin(op, l, r) => !op.is_cmp() && is_literal(l) && is_literal(r),
        _ => false,
    }
}
/// `is_literal`, or a `? :` or `match` that chooses such a one?
fn is_number(e: &Expr) -> bool {
    match &e.k {
        EK::Match(m) => m.arms.iter().all(|a| a.value.as_ref().is_some_and(is_number)),
        _ => is_literal(e),
    }
}
/// Only f64 numbers as written, so that it can be an f32?
fn float_literal(e: &Expr) -> bool {
    match &e.k {
        EK::Float(_) => true,
        EK::Neg(x) => float_literal(x),
        EK::Bin(op, l, r) => matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) && float_literal(l) && float_literal(r),
        // sqrt(2.0), max(0.5, 1e9): of literals only, so the same in f32
        EK::Call(_, _, a, Callee::Builtin(B::Sqrt | B::Floor | B::Abs | B::Min | B::Max)) => e.ty == Ty::Float && !a.is_empty() && a.len() <= 2 && a.iter().all(float_literal),
        EK::Match(m) => m.arms.iter().all(|a| a.value.as_ref().is_some_and(float_literal)),
        _ => false,
    }
}
/// `v`, or for `c ? a : b` the first of its values, that is `own`.
fn own_part<'e>(v: &'e Expr, own: &dyn Fn(&Expr) -> bool) -> Option<&'e Expr> {
    match &v.k {
        EK::Match(m) if choice(m).is_some() => choice(m)?.into_iter().find_map(|x| own_part(x, own)),
        _ => own(v).then_some(v),
    }
}
/// The two values of `c ? a : b`.
fn choice(m: &Match) -> Option<[&Expr; 2]> {
    match &m.arms[..] {
        [a, b] if matches!(a.pats[..], [Pat { k: PK::Lit(_), .. }]) && matches!(b.pats[..], [Pat { k: PK::Rest, .. }]) => Some([a.value.as_ref()?, b.value.as_ref()?]),
        _ => None,
    }
}
/// Does a `? :` or a `match` give the value of `e`, or a part of it? An expected type is a rule for each arm.
fn chooses(e: &Expr) -> bool {
    match &e.k {
        EK::Match(_) => true,
        EK::Neg(x) | EK::Inv(x) => chooses(x),
        EK::Bin(op, l, r) => !op.is_cmp() && (chooses(l) || chooses(r)),
        EK::Call(_, _, a, _) if is_call(e, "min") || is_call(e, "max") || is_call(e, "abs") => a.iter().any(chooses),
        _ => false,
    }
}
/// The values that `e` can have, from those of its parts.
fn range(e: &Expr) -> Rg {
    let all = e.ty.rg();
    if !matches!(e.ty, Ty::Int | Ty::Long) {
        return ANY;
    }
    let both = |a: Rg, b: Rg| if a.0.max(b.0) <= a.1.min(b.1) { (a.0.max(b.0), a.1.min(b.1)) } else { b };
    match &e.k {
        EK::Int(v) => (*v as i64, *v as i64),
        EK::Bin(op, l, r) => op_range(*op, &e.ty, l.rg, r.rg),
        EK::Neg(x) => op_range(Op::Sub, &e.ty, (0, 0), x.rg),
        EK::Inv(x) => (!x.rg.1, !x.rg.0),
        EK::Call(_, _, a, Callee::Builtin(b)) => match (b, a.as_slice()) {
            (B::Len | B::Count, _) => (0, all.1.min(i32::MAX as i64)),
            (B::Find, _) => (-1, i32::MAX as i64),
            (B::Int | B::Long, [x]) if matches!(x.ty, Ty::Int | Ty::Long) => both(x.rg, all),
            (B::Min, [x, y]) => (x.rg.0.min(y.rg.0), x.rg.1.min(y.rg.1)),
            (B::Max, [x, y]) => (x.rg.0.max(y.rg.0), x.rg.1.max(y.rg.1)),
            (B::Abs, [x]) if x.rg.0 >= 0 => x.rg,
            (B::Abs, _) if e.ty == Ty::Int => (0, all.1),
            _ => all,
        },
        _ => all,
    }
}

fn returns(b: &[Stmt]) -> bool {
    stops(b, false)
}
/// Is the end of `b` never reached? With `jumps`, also because of `break` and `continue`.
pub(crate) fn stops(b: &[Stmt], jumps: bool) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Return(_) => true,
        SK::Break | SK::Continue => jumps,
        SK::Match(m) => m.arms.iter().all(|a| stops(&a.body, jumps)),
        SK::Expr(e) => matches!(e.k, EK::Call(_, _, _, Callee::Builtin(B::Exit | B::Unhandled | B::Contract))), // never comes back
        SK::If(Expr { k: EK::Bool(true), .. }, a, _) => stops(a, jumps),
        SK::If(Expr { k: EK::Bool(false), .. }, _, b) => stops(b, jumps),
        SK::If(_, a, b) => stops(a, jumps) && stops(b, jumps),
        SK::While(Expr { k: EK::Bool(true), .. }, body) => !breaks(body),
        _ => false,
    })
}
fn breaks(b: &[Stmt]) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Break => true,
        SK::If(_, a, b) => breaks(a) || breaks(b),
        SK::Match(m) => m.arms.iter().any(|a| breaks(&a.body)),
        SK::Let(_, _, _, _, _, e, _) | SK::Assign(_, _, e) | SK::Return(Some(e)) => match &e.k {
            EK::Match(m) => m.arms.iter().any(|a| breaks(&a.body)),
            _ => false,
        },
        _ => false,
    })
}

/// Below this many functions, starting threads costs more than it saves.
const MIN_PARALLEL: usize = 300;

/// `uses`: gets all places where functions, types and constants are used, as in `Checker::used`.
pub fn check(files: &Files, p: &mut Prog, uses: Option<&mut Vec<(Span, usize, String)>>, found: &Found) -> (Vec<Diag>, Vec<Need>, Vec<(Span, G)>) {
    for f in &mut p.funcs {
        if let Some(x) = &mut f.ext {
            let module = files.all.get(files.at(f.sp.s)).is_some_and(|m| m.std);
            let length = |n: &str| matches!(n, "n" | "m" | "len" | "pn") || n.ends_with("_n");
            x.sized = (0..f.params.len()).map(|k| module && f.params.get(k + 1).is_some_and(|p| length(&p.0))).collect();
        }
    }
    let mut t = std::time::Instant::now();
    let links = links(files);
    iface::resolve_cons(files, p);
    let mut c = Checker {
        modes: Arc::new(Modes::new(&p.modes)),
        src: &files.src,
        files,
        at: 0,
        homes: (p.structs.iter().map(|s| files.at(s.sp.s)).collect(), p.enums.iter().map(|e| files.at(e.sp.s)).collect()),
        used: uses.as_ref().map(|_| vec![]),
        found,
        near: HashMap::new(),
        seen: vec![],
        errs: vec![],
        unwrapped: vec![],
        shared_types: vec![],
        c_structs: vec![],
        shared_tags: vec![],
        structs: vec![],
        snames: Names::new(&links),
        enums: vec![],
        enames: Names::new(&links),
        variants: Variants::new(&links),
        funcs: Names::new(&links),
        consts: Names::new(&links),
        locals: vec![],
        ranges: vec![],
        narrowed: vec![],
        scopes: vec![],
        ret: Ty::Void,
        loops: 0,
        needs: vec![],
        wraps: vec![None; p.enums.len()],
        deletes: false,
        in_main: false,
        stream_end: false,
        fold: None,
        has: 0,
        top: false,
        funs: 0,
        regex: p.funcs.iter().enumerate().filter(|(_, f)| {
            let file = &files.all[files.at(f.sp.s)];
            file.std && file.path == "regex" && ["is_match", "find", "find_all", "replace", "split"].contains(&f.name.as_str())
        }).map(|(i, _)| i).collect(),
        libm: p.funcs.iter().enumerate().filter(|(_, f)| {
            let file = &files.all[files.at(f.sp.s)];
            file.std && crate::stdlib::module_of(&file.path) == "math" && f.ext.is_some()
        }).map(|(i, _)| i).collect(),
        fence: 0,
        takes: p.funcs.iter().enumerate().filter(|(_, f)| takes_line(f)).map(|(i, _)| i).collect(),
        gtakes: p.gfuncs.iter().enumerate().filter(|(_, f)| takes_line(&f.1)).map(|(i, _)| i).collect(),
        gen: Arc::new(Generics { funcs: std::mem::take(&mut p.gfuncs), structs: std::mem::take(&mut p.gstructs) }),
        gfuncs: Names::new(&links),
        gstructs: Names::new(&links),
        tenv: vec![],
        tps: vec![],
        finst: vec![],
        sinst: vec![],
        nfuncs: p.funcs.len(),
        depth: 0,
        sdepth: 0,
        grow: true,
        warns: vec![],
        f32_at: None,
        ahead: 0,
        globals: Names::new(&links),
        gtys: vec![],
        gstruct: None,
        initing: false,
        ifs: Arc::new(Ifaces { list: p.ifaces.clone(), ..Ifaces::default() }),
        imethods: Names::new(&links),
        ipicked: HashMap::new(),
        op_call: None,
    };
    for sp in &p.threadsafe_links {
        let home = files.at(sp.s);
        if p.links.iter().filter(|(_, s)| files.at(s.s) == home).count() != 1 {
            c.err("FDG0012", *sp, "a thread-safe C library needs its own file with exactly one `link`");
            continue;
        }
        c.shared_tags.extend(p.structs.iter().enumerate().filter(|(_, s)| s.fields.is_empty() && files.at(s.sp.s) == home).map(|(i, _)| i));
    }
    let nstructs = p.structs.len();
    for (i, s) in p.structs.iter().enumerate() {
        c.define(&s.name, s.sp);
        if is_type(&s.name) || c.snames.insert(s.name.clone(), i).is_some() {
            c.err("FDG0004", s.sp, format!("type `{}` is already defined", s.name));
        }
        c.structs.push((s.name.clone(), vec![], s.by_value));
        if p.is_shared(s) {
            c.shared_types.push(i);
        }
        if s.c {
            c.c_structs.push(i);
        }
    }
    c.declare_globals(p);
    c.declare_generics();
    for (i, e) in p.enums.iter().enumerate() {
        c.define(&e.name, e.sp);
        let plain = e.variants.iter().all(|v| v.args.is_empty());
        let store = match e.variants.len() {
            _ if !plain => 0,
            0..=256 => 1,
            257..=65536 => 2,
            _ => 4,
        };
        let known = is_type(&e.name) || c.snames.contains_key(&e.name) || c.gstructs.contains_key(&e.name);
        if c.enames.insert(e.name.clone(), Ty::Enum(i, store)).is_some() || known {
            c.err("FDG0004", e.sp, format!("type `{}` is already defined", e.name));
        }
        for v in &e.variants {
            let of = c.variants.entry(v.name.clone()).or_default();
            if of.contains(&i) {
                c.err("FDG0004", v.sp, format!("variant `{}` is already defined", v.name));
            } else {
                of.push(i);
            }
        }
    }
    // Every `T?` and `T!E` of the program becomes an enum here, before the functions are checked in parallel.
    let mine = p.enums.len();
    c.enums = p.enums.iter().map(|e| (e.name.clone(), vec![])).collect();
    let mut all: Vec<(Span, TyEx)> = vec![];
    {
        let mut add = |sp: Span, t: &TyEx| all.push((sp, t.clone()));
        p.structs.iter().for_each(|s| s.fields.iter().for_each(|f| add(s.sp, &f.2)));
        p.enums.iter().for_each(|e| e.variants.iter().for_each(|v| v.args.iter().for_each(|t| add(e.sp, t))));
        p.consts.iter().for_each(|k| k.ty.iter().for_each(|t| add(k.sp, t)));
        p.globals.iter().for_each(|g| g.ty.iter().for_each(|t| add(g.sp, t)));
        for f in &p.funcs {
            f.params.iter().for_each(|x| add(f.sp, &x.2));
            f.ret.iter().for_each(|t| add(f.sp, t));
            let mut v = vec![];
            let_types(&f.body, &mut v);
            v.into_iter().for_each(|t| add(f.sp, t));
        }
    }
    let used = c.used.take();
    for (sp, t) in &all {
        c.enter(*sp);
        c.make_wraps(t);
    }
    c.used = used;
    // the enum of an interface holds types of the files of its impls
    let homes: Vec<Option<Vec<Span>>> = (0..p.enums.len()).map(|i| p.ifaces.iter().find(|f| f.en == Some(i)).map(|f| f.impls.iter().map(|k| p.impls[*k].sp).collect())).collect();
    for (i, e) in p.enums.iter_mut().enumerate() {
        c.enter(e.sp);
        for (k, v) in e.variants.iter_mut().enumerate() {
            if let Some(h) = &homes[i] {
                c.enter(h[k]);
            }
            v.tys = v.args.iter().map(|t| c.stored(t)).collect();
            v.at = Layout::new(&v.tys, 4);
        }
        c.enums[i].1 = e.variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
    }
    for (i, s) in p.structs.iter_mut().enumerate() {
        if Some(i) == c.gstruct {
            continue; // global::types, once functions have types
        }
        c.enter(s.sp);
        for (n, sp, t) in &s.fields {
            let ty = c.stored(t);
            if c.structs[i].1.iter().any(|f| f.0 == *n) {
                c.err("FDG0004", *sp, format!("field `{n}` is already defined"));
            }
            s.tys.push(ty.clone());
            c.structs[i].1.push((n.clone(), ty));
        }
        if s.by_value {
            let fs = c.structs[i].1.clone();
            c.value_fields(&s.name, &fs, &s.fields.iter().map(|f| f.1).collect::<Vec<_>>());
        }
        s.at = if s.c { Layout::c(&s.tys) } else { Layout::new(&s.tys, 0) };
    }
    let mut syms = HashMap::new();
    // functions of impls and dispatch, and operators, are found by the types of their arguments, not by name
    let hidden: HashSet<usize> = p.impls.iter().flat_map(|m| m.fns.iter().copied()).chain(p.ifaces.iter().flat_map(|f| f.members.iter().filter_map(|m| m.dispatch))).collect();
    let mut sigs: Vec<(Vec<Ty>, Ty)> = vec![(vec![], Ty::Void); p.funcs.len()];
    for (i, f) in p.funcs.iter_mut().enumerate() {
        c.enter(f.sp);
        let ps: Vec<Ty> = match &mut f.ext {
            Some(x) => {
                x.params = f.params.iter().map(|p| c.c_type(&p.2, false, p.1)).collect();
                x.ret = f.ret.as_ref().map_or(Ty::Void, |t| c.c_type(t, true, f.sp));
                x.by_value = matches!(x.ret, Ty::Struct(_)) && !c.files.all[c.at].std && !crate::interp::EMBEDDED.load(std::sync::atomic::Ordering::Relaxed);
                f.ret_ty = x.ret.val();
                c.symbol(x, f.sp, &mut syms);
                let ps = x.params.iter().map(|t| t.val()).collect();
                // Preserve the nominal types in Fledge until concurrency lowering.
                // C sees only void pointers, never a Fledge struct or a hidden tag.
                let types = || x.params.iter().chain([&x.ret]);
                if types().any(|t| matches!(t, Ty::Handle(SHARED_PTR, _))) {
                    if types().any(|t| matches!(t, Ty::Ptr | Ty::Arr(_) | Ty::Obj | Ty::Fn(..))) {
                        c.err("FDG0012", f.sp, "a C function using a `shared_ptr` cannot also take or return raw pointers, arrays, objects or callbacks");
                    }
                    for t in x.params.iter_mut().chain([&mut x.ret]) {
                        if matches!(t, Ty::Handle(SHARED_PTR, _)) { *t = Ty::Ptr; }
                    }
                }
                ps
            }
            None => {
                f.ret_ty = f.ret.as_ref().map_or(Ty::Void, |t| c.ty(t));
                f.params.iter().map(|x| c.ty(&x.2)).collect()
            }
        };
        f.nparams = ps.len();
        f.locals = ps.clone();
        if f.is_test {
            continue;
        }
        if hidden.contains(&i) || is_op_name(&f.name) {
            sigs[i] = (ps, f.ret_ty.clone());
            continue;
        }
        c.define(&f.name, f.sp);
        // a function named like a built-in replaces it
        if c.funcs.here(&f.name) || c.gfuncs.here(&f.name) {
            c.err("FDG0004", f.sp, format!("function `{}` is already defined", f.name));
        } else {
            c.funcs.insert(f.name.clone(), (i, ps, f.ret_ty.clone()));
        }
        if f.name == "main" && (f.nparams > 0 || f.ret_ty != Ty::Void) {
            c.err("FDG0004", f.sp, "`main` takes no parameters and returns nothing");
        }
    }
    c.hide_own(p);
    c.interfaces(p, sigs);
    for k in &p.consts {
        c.define(&k.name, k.sp);
        if c.consts.insert(k.name.clone(), None).is_some() {
            c.err("FDG0004", k.sp, format!("constant `{}` is already defined", k.name));
        }
    }
    for i in c.const_order(&p.consts) {
        c.enter(p.consts[i].sp);
        c.constant(&mut p.consts[i]);
    }
    c.global_types(p);
    // All signatures are known, so functions can be checked in any order. The results are joined in source order.
    // Instances of generics, and the enums of the `T?` in them, are made on the way, so then one after the other.
    crate::modules::phase("declarations", &mut t);
    let many = p.funcs.len() >= MIN_PARALLEL;
    // a function of the shader prelude declared without body, for `fledge shader` (shader/prelude.rs)
    let gpu = files.gpu;
    let bodiless = |f: &Func| gpu && f.body.is_empty() && (f.sp.e == 0 && f.name.starts_with("shader_") || f.name.starts_with("shader_copy_"));
    if many {
        // Each function is checked on all cores, on a copy of the checker as it is now. One that needs something
        // new (an instance of a generic, the enum of a `T?` in it) is checked again below, in order, on this
        // checker: so instances get the same numbers as when all are checked one after the other. The results
        // are joined in source order.
        let start = c.clone();
        let size = |c: &Checker| (c.structs.len(), c.homes.0.len(), c.homes.1.len(), c.enums.len(), c.wraps.len(), c.finst.len(), c.sinst.len());
        let base = size(&start);
        let copy = || Checker { errs: vec![], warns: vec![], needs: vec![], seen: vec![], used: start.used.as_ref().map(|_| vec![]), ..start.clone() };
        // a function is changed while it is checked, so the worker keeps a copy to put back if it is checked again
        let parts = parallel_with(p.funcs.chunks_mut(50).enumerate().collect(), many, copy, |c, (k, part)| {
            let mut done = vec![];
            for (j, f) in part.iter_mut().enumerate().filter(|f| f.1.ext.is_none() && !bodiless(f.1)) {
                let old = f.clone();
                c.enter(f.sp);
                c.func(f);
                if size(c) != base {
                    *f = old;
                    c.structs.truncate(base.0);
                    c.homes.0.truncate(base.1);
                    c.homes.1.truncate(base.2);
                    c.enums.truncate(base.3);
                    c.wraps.truncate(base.4);
                    c.finst.truncate(base.5);
                    c.sinst.truncate(base.6);
                    c.errs.clear();
                    c.warns.clear();
                    c.needs.clear();
                    c.seen.clear();
                    c.used.iter_mut().for_each(|u| u.clear());
                    done.push((k * 50 + j, None));
                } else {
                    done.push((k * 50 + j, Some((std::mem::take(&mut c.errs), std::mem::take(&mut c.warns), c.used.as_mut().map(std::mem::take), std::mem::take(&mut c.needs), std::mem::take(&mut c.seen)))));
                }
            }
            done
        });
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        if crate::modules::TIME.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("  functions checked again in order: {} of {}", parts.iter().filter(|x| x.1.is_none()).count(), parts.len());
        }
        for (i, r) in parts {
            match r {
                Some((errs, warns, used, needs, seen)) => {
                    c.seen.extend(seen);
                    c.errs.extend(errs);
                    c.warns.extend(warns);
                    c.needs.extend(needs);
                    c.used.iter_mut().for_each(|u| u.extend(used.iter().flatten().cloned()));
                }
                None => {
                    let f = &mut p.funcs[i];
                    c.enter(f.sp);
                    c.func(f);
                }
            }
        }
    } else {
        for f in p.funcs.iter_mut().filter(|f| f.ext.is_none() && !bodiless(f)) {
            c.enter(f.sp);
            c.func(f);
        }
    }
    crate::modules::phase("functions", &mut t);
    c.generics(p, nstructs + c.gstruct.is_some() as usize);
    crate::modules::phase("generics", &mut t);
    // The passes below change the program, so they wait for its errors. Warnings (FDG2xxx, such as a change of a value
    // struct that is lost) share the list but do not stop the build: before 23 Dec one of them anywhere left out the
    // checks of invariants after stores, the job orders and the integer modes of the whole program.
    let fatal = |e: &[Diag]| e.iter().any(|d| !d.code.starts_with("FDG2"));
    if !fatal(&c.errs) && !files.gpu {
        crate::contracts::stores(p);
    }
    if !fatal(&c.errs) && c.gstruct.is_some() {
        let e = global::order(p);
        c.errs.extend(e);
        c.errs.extend(global::tables(p));
    }
    // the enums of all `T?` and `T!E`; the checks below look into their values
    for i in mine..c.wraps.len() {
        let w = c.wraps[i].clone().unwrap();
        let (names, tys): ([&str; 2], [Vec<Ty>; 2]) = match &w.err {
            None => (["some", "none"], [vec![w.val.clone()], vec![]]),
            Some(e) => (["ok", "err"], [if w.val == Ty::Void { vec![] } else { vec![w.val.clone()] }, vec![e.clone()]]),
        };
        let sp = Span::default();
        let variants = names.iter().zip(tys).map(|(n, tys)| Variant { name: n.to_string(), sp, args: vec![], at: Layout::new(&tys, 4), vat: Layout::default(), tys }).collect();
        p.enums.push(Enum { name: c.enums[i].0.clone(), sp, variants, names: names.join(" "), value: false, vat: Layout::default() });
    }
    // what parallel code changes, once all functions have types. A program without parallel code, jobs or
    // spawns (most of them) has nothing to look at: one walk says so, not one for each of the three
    // Not for `fledge shader`: the vector functions have no bodies there, so nothing knows what they give
    let conc = !fatal(&c.errs) && !files.gpu && shared::needed(p);
    if conc {
        c.errs.extend(conc::races(p));
    }
    crate::modules::phase("races", &mut t);
    // what each job may change, for the runtime that orders jobs (src/conc.rs)
    if conc && !fatal(&c.errs) {
        conc::jobs(p);
    }
    if conc && !fatal(&c.errs) {
        c.errs.extend(shared::races(p));
    }
    // the last step: from here on no pass has to know about `checked` and `unchecked`. Not for the text of a shader:
    // ints wrap on a GPU, and a struct is copied there, also one that is an item of a buffer
    if !fatal(&c.errs) && !p.modes.is_empty() && !files.gpu {
        crate::wrap::lower(p, &c.modes);
    }
    if let Some(u) = uses {
        u.extend(c.used.unwrap());
    }
    let seen = std::mem::take(&mut c.seen);
    // the generics as written, for `fledge outline --calls`
    if let Ok(g) = Arc::try_unwrap(std::mem::replace(&mut c.gen, Arc::new(Generics { funcs: vec![], structs: vec![] }))) {
        (p.gfuncs, p.gstructs) = (g.funcs, g.structs);
    }
    c.errs.append(&mut c.warns);
    (c.errs, c.needs, seen)
}

impl<'a> Checker<'a> {
    /// Make `e`, an f64 literal or an expression of only such literals, an f32. False if it is something else.
    fn to_f32(&mut self, e: &mut Expr) -> bool {
        if !float_literal(e) {
            return false;
        }
        match &mut e.k {
            EK::Float(v) => {
                let x = *v as f32;
                if x.is_infinite() && v.is_finite() {
                    self.err("FDG0006", e.sp, format!("{} is too large for f32, which holds up to 3.4e38; use f64", self.text(e.sp)));
                }
                let short = format!("{x:?}");
                // only for a number as written, not for a constant such as math.PI
                if x.is_finite() && short.parse::<f64>() != Ok(*v) && self.text(e.sp).starts_with(|c: char| c.is_ascii_digit()) {
                    let mut d = Diag::new("FDG2003", e.sp, format!("{} has more digits than an f32 keeps; it is {short}. For all of them use f64 (or double)", self.text(e.sp)));
                    if let Some(sp) = self.f32_at {
                        d = d.fix(sp.s, sp.e, "f64");
                    }
                    self.warns.push(d);
                }
                *v = x as f64;
            }
            EK::Neg(x) => {
                self.to_f32(x);
            }
            EK::Bin(_, l, r) => {
                self.to_f32(l);
                self.to_f32(r);
            }
            EK::Call(_, _, a, _) => {
                for x in a.iter_mut() {
                    self.to_f32(x);
                }
            }
            EK::Match(m) => {
                for x in m.arms.iter_mut().filter_map(|a| a.value.as_mut()) {
                    self.to_f32(x);
                }
            }
            _ => unreachable!(),
        }
        e.ty = Ty::F32;
        true
    }
    /// The type of `e`, checked on a copy, without a trace of that; None when it has errors, or inside so many other
    /// copies that the time would double with each.
    fn ahead(&mut self, e: &Expr) -> Option<Ty> {
        if self.ahead > 2 {
            return None;
        }
        let lens = (self.errs.len(), self.warns.len(), self.needs.len(), self.locals.len(), self.ranges.len(), self.used.as_ref().map_or(0, |u| u.len()));
        let unwrapped = self.unwrapped.clone();
        let mut e = e.clone();
        self.ahead += 1;
        self.expr(&mut e, None);
        self.ahead -= 1;
        // a warning (FDG2xxx) is no error
        let ok = self.errs[lens.0..].iter().all(|d| d.code.starts_with("FDG2"));
        self.errs.truncate(lens.0);
        self.warns.truncate(lens.1);
        self.needs.truncate(lens.2);
        self.locals.truncate(lens.3);
        self.ranges.truncate(lens.4);
        if let Some(u) = &mut self.used {
            u.truncate(lens.5);
        }
        self.unwrapped = unwrapped;
        ok.then_some(e.ty)
    }
    /// Does a `? :` or `match` in `e` give an f32 or f64? Then `long(e)` expects no integer of its arms.
    fn chooses_float(&mut self, e: &Expr) -> bool {
        chooses(e) && matches!(self.ahead(e), Some(Ty::Float | Ty::F32 | Ty::Bool | Ty::Str))
    }
    /// The first of `values` may take its type from a later one: `[]` and `{}` any type, `none` a `T?`, a number as written
    /// an f32 or a wider integer. Gives that type, of the first value that is not such a one.
    fn later_type<'e>(&mut self, mut values: impl Iterator<Item = &'e Expr>) -> Option<Ty> {
        let empty = |v: &Expr| is_none(v) || matches!(&v.k, EK::Array(a) if a.is_empty()) || matches!(&v.k, EK::Map(m) if m.is_empty());
        let first = values.next()?;
        let (any, int, float) = (empty(first), is_number(first), float_literal(first));
        if !any && !int && !float {
            return None;
        }
        let own = |v: &Expr| !empty(v) && (any || !is_number(v) && !float_literal(v));
        let t = self.ahead(values.find_map(|v| own_part(v, &own))?)?;
        let fits = match t {
            Ty::Void | Ty::Err => false,
            _ if is_none(first) => self.wrap_of(&t).is_some(),
            Ty::F32 => any || float,
            Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 => any || int,
            _ => any,
        };
        fits.then_some(t)
    }
    /// An f64 literal beside an f32 becomes an f32: `x * 2.0`.
    /// Are the arguments f32, and none of them f64, without errors?
    fn f32_args(&mut self, args: &[Expr]) -> bool {
        let (ne, nw) = (self.errs.len(), self.warns.len());
        let mut f32 = false;
        let mut ok = true;
        for a in args {
            let mut x = a.clone();
            self.expr(&mut x, None);
            match x.ty {
                Ty::F32 => f32 = true,
                Ty::Float if matches!(x.k, EK::Float(_) | EK::Neg(_)) || matches!(x.k, EK::Match(_)) && float_literal(&x) => {}
                _ => ok = false,
            }
        }
        self.errs.truncate(ne);
        self.warns.truncate(nw);
        f32 && ok
    }
    fn same_float(&mut self, l: &mut Expr, r: &mut Expr) {
        match (&l.ty, &r.ty) {
            (Ty::F32, Ty::Float) => {
                self.to_f32(r);
            }
            (Ty::Float, Ty::F32) => {
                self.to_f32(l);
            }
            _ => {}
        }
    }
    /// `json.read(T, text)`, `json.write(x)`, `json.pretty(x)` and `config.read(T, path)` go to functions that
    /// derive.rs makes. Until they exist, note what is needed.
    fn derived(&mut self, n: &str, args: &mut Vec<Expr>, callee: &mut Callee, sp: Span) -> Option<Ty> {
        let (file, f) = self.funcs.place(n)?;
        if !self.files.all[file].std {
            return None;
        }
        let kind = match (self.files.all[file].path.as_str(), f) {
            ("json", "read") => Kind::Read,
            ("json", "write" | "pretty") => Kind::Write,
            ("config", "read") => Kind::Config,
            ("reflect", "encode") => Kind::Encode,
            ("reflect", "decode") => Kind::Decode,
            ("prop", "any") => Kind::Any,
            _ => return None,
        };
        // the first argument is a value, not a type
        let one = matches!(kind, Kind::Write | Kind::Encode);
        let want = if one || kind == Kind::Any { 1 } else { 2 };
        if args.len() != want {
            for a in args.iter_mut() {
                self.expr(a, None);
            }
            let how = match kind {
                Kind::Write | Kind::Encode => format!("{n}(value)"),
                Kind::Read => format!("{n}(Type, text)"),
                Kind::Decode => format!("{n}(Type, bytes)"),
                Kind::Config => format!("{n}(Type, path)"),
                Kind::Any => format!("{n}(Type)"),
                Kind::Snap => unreachable!("not a module function"),
            };
            self.err("FDG0006", sp, format!("`{n}` takes {want} argument(s), got {}: {how}", args.len()));
            return Some(Ty::Err);
        }
        let ty = if one {
            self.expr(&mut args[0], None);
            let t = args[0].ty.clone();
            if kind == Kind::Encode && has_err(&t) {
                return Some(Ty::Arr(Box::new(Ty::U8)));
            }
            let value = kind == Kind::Write && matches!(t, Ty::Enum(i, _) if self.homes.1[i] == file && self.enums[i].0 == "Value");
            if value || has_err(&t) {
                // the function of json.fdg; its argument is checked already
                let (i, ps, ret) = self.funcs.get(n)?.clone();
                *callee = Callee::User(i);
                self.same(&mut args[0], &ps[0], &format!("argument 1 of `{n}`"));
                return Some(ret);
            }
            t
        } else {
            match type_of(&args[0]) {
                Some(TyEx::Opt(_, at)) if kind != Kind::Any => {
                    self.err("FDG0006", at, format!("`{n}` gives a T!, and a value is wrapped only once, so T cannot be a `T?`; put the `T?` into a struct"));
                    Ty::Err
                }
                Some(t) => self.ty(&t),
                None => {
                    self.expr(&mut args[0], None);
                    let rest = match kind {
                        Kind::Read => ", text",
                        Kind::Decode => ", bytes",
                        Kind::Any => "",
                        _ => ", path",
                    };
                    self.err("FDG0006", args[0].sp, format!("the first argument of `{n}` is a type: {n}(User{rest})"));
                    Ty::Err
                }
            }
        };
        let func = derive::func(kind, &self.key(&ty));
        let made = self.files.derived.and_then(|d| self.funcs.of(d, &func).cloned());
        if !has_err(&ty) {
            self.needs.push(Need { kind, ty: ty.clone(), func, sp });
        }
        match kind {
            Kind::Write => args.push(Expr { k: EK::Int(if f == "write" { -1 } else { 0 }), sp, ty: Ty::Err, paren: false, height: 0, rg: ANY }),
            Kind::Encode => {}
            _ => {
                args.remove(0);
            }
        }
        let Some((i, ps, ret)) = made else {
            if !one && kind != Kind::Any {
                let t = if kind == Kind::Decode { Ty::Arr(Box::new(Ty::U8)) } else { Ty::Str };
                self.want(&mut args[0], &t, &format!("argument 2 of `{n}`"));
            }
            if kind == Kind::Write {
                return Some(Ty::Str);
            }
            if kind == Kind::Encode {
                return Some(Ty::Arr(Box::new(Ty::U8)));
            }
            if kind == Kind::Any {
                return Some(ty);
            }
            // T! exists only once the made file names it; until then the call has no type
            let w = Wrap { val: ty, err: Some(Ty::Str) };
            return Some(self.wraps.iter().position(|x| x.as_ref() == Some(&w)).map_or(Ty::Err, |i| Ty::Enum(i, 0)));
        };
        *callee = Callee::User(i);
        for (k, a) in args.iter_mut().enumerate().skip(if one { 1 } else { 0 }) {
            self.want(a, &ps[k], &format!("argument {} of `{n}`", k + 1));
        }
        Some(ret)
    }
    /// A name for a type that is the same each time the program is checked: of an instance of a generic struct and
    /// of a `T?` or `T!E` not the number, which depends on what else the program has, but what it is made of.
    /// Declared structs, enums and generics keep their numbers, also two of one name in two files.
    fn key(&self, t: &Ty) -> String {
        match t {
            Ty::Arr(t) => format!("A{}", self.key(t)),
            Ty::Map(k, v) => format!("M{}_{}", self.key(k), self.key(v)),
            Ty::Struct(i) => match self.sinst.iter().find(|x| x.idx == *i) {
                Some(x) => format!("G{}_{}", x.t, x.args.iter().map(|t| self.key(t)).collect::<Vec<_>>().join("_")),
                None => derive::mangle(t),
            },
            Ty::Enum(i, _) => match self.wraps.get(*i) {
                Some(Some(Wrap { val, err: None })) => format!("O{}", self.key(val)),
                Some(Some(Wrap { val, err: Some(e) })) => format!("R{}_{}", self.key(val), self.key(e)),
                _ => derive::mangle(t),
            },
            t => derive::mangle(t),
        }
    }
    /// `snap(name, x)` becomes `snap(name, text, file)`: the text of x, which derive.rs writes for types other than
    /// str, and the snapshot file next to the source, with `=` before it for a str as it is and `~` for a text
    /// in Fledge's form, which the runtime lays out in lines.
    fn snap(&mut self, args: &mut Vec<Expr>, sp: Span) -> Ty {
        self.want(&mut args[0], &Ty::Str, "argument 1 of `snap`");
        self.expr(&mut args[1], None);
        let t = args[1].ty.clone();
        if has_err(&t) {
            return Ty::Void;
        }
        if let Ty::Param(..) = t {
            return Ty::Void; // each instance of the generic function is checked with its types
        }
        let kind = if t == Ty::Str {
            '='
        } else {
            let func = derive::func(Kind::Snap, &self.key(&t));
            let found = self.files.derived.and_then(|d| self.funcs.of(d, &func).cloned());
            self.needs.push(Need { kind: Kind::Snap, ty: t, func: func.clone(), sp });
            if let Some((i, _, _)) = found {
                let x = std::mem::replace(&mut args[1], made(EK::Bool(false), sp, Ty::Bool));
                let xsp = x.sp;
                args[1] = made(EK::Call(func, xsp, vec![x], Callee::User(i)), xsp, Ty::Str);
            }
            '~'
        };
        let file = &self.files.all[self.files.at(sp.s)];
        let path = std::path::Path::new(&file.shown);
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
        let dir = std::fs::canonicalize(dir).map_or_else(|_| dir.to_string_lossy().into_owned(), crate::modules::plain_path);
        let stem = path.file_stem().map_or("main".into(), |s| s.to_string_lossy().into_owned());
        let at = format!("{kind}{dir}/__snapshots__/{stem}.snap");
        args.push(made(EK::Str(at), sp, Ty::Str));
        Ty::Void
    }
    /// The type of a variable, or of fields and items of one, or of a call of a function that is not generic, or of
    /// `a ?? b` (that of b) or `c ? a : b`, before it is checked; nothing else.
    fn peek(&self, e: &Expr) -> Option<Ty> {
        match &e.k {
            EK::Match(m) => choice(m)?.iter().find_map(|x| self.peek(x)),
            EK::Call(n, _, a, Callee::Unresolved) if n == "??" && a.len() == 2 => self.peek(&a[1]),
            EK::Call(n, _, a, Callee::Unresolved) => {
                let n = match (n.contains('.'), a.first()) {
                    (false, Some(x)) => self.dispatch(n, x).unwrap_or_else(|| n.clone()),
                    _ => n.clone(),
                };
                if self.gfuncs.get(&n).is_some() {
                    return None;
                }
                self.funcs.get(&n).map(|f| f.2.clone())
            }
            EK::Var(n, _) => self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n).map(|l| self.locals[l.id].clone()).or_else(|| self.globals.get(n).map(|i| self.gtys[*i].0.clone())),
            EK::Field(x, n, ..) => match self.peek(x)? {
                Ty::Struct(s) => self.structs[s].1.iter().find(|f| f.0 == *n).map(|f| f.1.val()),
                _ => None,
            },
            EK::Index(a, _) => match self.peek(a)? {
                Ty::Arr(t) => Some(t.val()),
                Ty::Map(_, v) => Some(v.val()),
                _ => None,
            },
            _ => None,
        }
    }
    /// The file and name of the struct that `e` gives, if it is one of a standard module, before `e` is checked:
    /// a variable, a field or item of one, a call of a function that returns such a struct, or `a ?? b` or `c ? a : b` of one.
    fn peek_struct(&self, e: &Expr) -> Option<(usize, String)> {
        if let EK::Match(m) = &e.k {
            return choice(m)?.iter().find_map(|x| self.peek_struct(x));
        }
        if let EK::Call(n, _, a, Callee::Unresolved) = &e.k {
            if n == "??" && a.len() == 2 {
                return self.peek_struct(&a[1]);
            }
            let n = match (n.contains('.'), a.first()) {
                (false, Some(x)) => self.dispatch(n, x).unwrap_or_else(|| n.clone()),
                _ => n.clone(),
            };
            if let Some(&t) = self.gfuncs.get(&n) {
                let f = &self.gen.funcs[t].1;
                let home = self.files.at(f.sp.s);
                let (TyEx::Gen(s, ..) | TyEx::Name(s, _)) = f.ret.as_ref()? else { return None };
                return (!s.contains('.') && self.files.all[home].std).then(|| (home, s.clone()));
            }
            let Ty::Struct(s) = self.funcs.get(&n)?.2 else { return None };
            return Some((self.homes.0[s], self.structs[s].0.split('[').next()?.to_string()));
        }
        // arithmetic and bit operators of a struct of a standard module with itself or a number give that struct (simd)
        if let EK::Bin(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::BitAnd | Op::BitOr | Op::BitXor, a, b) = &e.k {
            return self.peek_struct(a).or_else(|| self.peek_struct(b));
        }
        if let EK::Neg(x) | EK::Inv(x) = &e.k {
            return self.peek_struct(x);
        }
        let Ty::Struct(s) = self.peek(e)? else { return None };
        Some((self.homes.0[s], self.structs[s].0.split('[').next()?.to_string()))
    }
    /// A built-in (or other) call `f(x, ...)` whose x is a struct of a standard module goes to that module's
    /// function `<struct>_f`: `len(s)` with s a `collections.Set[int]` is `collections.set_len(s)`.
    fn dispatch(&self, f: &str, x: &Expr) -> Option<String> {
        let (home, base) = self.peek_struct(x)?;
        self.dispatch_to(f, home, &base)
    }
    fn dispatch_ty(&self, f: &str, t: &Ty) -> Option<String> {
        let Ty::Struct(s) = *t else { return None };
        self.dispatch_to(f, self.homes.0[s], self.structs[s].0.split('[').next()?)
    }
    fn dispatch_to(&self, f: &str, home: usize, base: &str) -> Option<String> {
        if !self.files.all[home].std {
            return None;
        }
        let mut name = String::new();
        let mut prev_lower = false;
        for c in base.chars() {
            if c.is_ascii_uppercase() && prev_lower {
                name.push('_');
            }
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
            name.push(c.to_ascii_lowercase());
        }
        name = format!("{name}_{f}");
        if self.gfuncs.of(home, &name).is_none() && self.funcs.of(home, &name).is_none() {
            return None;
        }
        if home == self.at {
            return Some(name);
        }
        let m = self.files.all[self.at].uses.iter().find(|u| u.file == Some(home))?;
        Some(format!("{}.{name}", m.name))
    }
    /// Collections in the style of another language: Python's set(xs), deque(), Counter(xs), heapq.heappush(h, x),
    /// Rust's HashSet::new() (the parser makes it HashSet()), JavaScript's new Set(). Gives the name to call
    /// instead when the program can call it (else none: the call has no type); reports the fix in any case.
    fn coll_habit(&mut self, n: &str, args: &[Expr], sp: Span) -> Option<Option<String>> {
        let (pre, base) = match n.split_once('.') {
            Some((m, b)) => (Some(m), b),
            None => (None, n),
        };
        let coll = self.files.all[self.at].uses.iter().find(|u| u.path == "collections").map(|u| u.name.clone());
        match pre {
            None if self.has_fn(n) || self.gfuncs.contains_key(n) || self.is_local(n) => return None,
            Some("heapq") => {}
            Some(m) if Some(m) == coll.as_deref() => {}
            Some(_) => return None,
            None => {}
        }
        let argc = args.len();
        let to = match (base, argc) {
            ("set" | "Set" | "HashSet" | "BTreeSet" | "frozenset", 0) => "set",
            ("set" | "Set" | "HashSet" | "BTreeSet" | "frozenset", 1) => "set_of",
            ("deque" | "Deque" | "VecDeque" | "ArrayDeque", 0) => "deque",
            ("deque" | "Deque" | "VecDeque" | "ArrayDeque", 1) => "deque_of",
            ("Counter", 0) => "counter",
            ("Counter", 1) => "counter_of",
            ("BinaryHeap" | "PriorityQueue" | "MinHeap", 0) => "heap",
            ("BinaryHeap" | "PriorityQueue" | "MinHeap" | "heapify", 1) => "heap_of",
            ("MaxHeap", 0) => "max_heap",
            ("MaxHeap", 1) => "max_heap_of",
            ("BTreeMap" | "TreeMap" | "SortedDict" | "SortedMap", 0) => "sorted_map",
            ("heappush", 2) => "push",
            ("heappop", 1) => "pop",
            ("HashMap", 0) if pre.is_none() => {
                self.errs.push(Diag::new("FDG0003", sp, "a map is built in: {} with a type, as in let m: {str: int} = {}").fix(sp.s, sp.e, "{}"));
                return Some(None);
            }
            _ => return None,
        };
        let builtin = matches!(to, "push" | "pop");
        let m = coll.clone().unwrap_or_else(|| "collections".into());
        let full = if builtin { to.to_string() } else { format!("{m}.{to}") };
        if full == n {
            return None;
        }
        let list: Vec<&str> = args.iter().map(|a| self.text(a.sp)).collect();
        let mut msg = if builtin {
            format!("a heap is {m}.heap(); push(h, x) and pop(h) work on it")
        } else {
            format!("this is {full}(...) of the standard module collections")
        };
        if coll.is_none() && !builtin {
            msg += "; add `use collections` at the top of the file";
        }
        self.errs.push(Diag::new("FDG0003", sp, msg).fix(sp.s, sp.e, format!("{full}({})", list.join(", "))));
        Some((coll.is_some() || builtin).then_some(full))
    }
    /// The built-in that `math.sqrt` is, with `use math` or `use math as m`: the standard module leaves these five to
    /// the built-ins; a file math.fdg of the program does not.
    fn math_builtin<'n>(&self, n: &'n str) -> Option<&'n str> {
        let (m, b) = n.split_once('.').filter(|x| matches!(x.1, "max" | "min" | "abs" | "sqrt" | "floor"))?;
        self.files.all[self.at].uses.iter().any(|u| u.name == m && u.path == "math" && u.file.is_some_and(|f| self.files.all[f].std)).then_some(b)
    }

    /// Arguments of a call to `n` that do not fit (from error `before` on): two or more, such as two swapped, are
    /// one error that names all of them.
    fn one_args_error(&mut self, before: usize, n: &str, ps: &[Ty], args: &[Expr]) {
        let of = format!(" of `{n}` must be ");
        let bad = |d: &Diag| d.code == "FDG0006" && d.fix.is_none() && d.msg.starts_with("argument ") && d.msg.contains(&of);
        let new = &self.errs[before..];
        if new.len() < 2 || ps.len() != args.len() || !new.iter().all(bad) {
            return;
        }
        let want: Vec<String> = ps.iter().map(|t| self.name(t)).collect();
        let got: Vec<String> = args.iter().map(|a| self.name(&a.ty)).collect();
        let sp = args[0].sp.to(args[args.len() - 1].sp);
        self.errs.truncate(before);
        self.err("FDG0006", sp, format!("the arguments of `{n}` must be ({}), found ({})", want.join(", "), got.join(", ")));
    }
    fn err(&mut self, code: &'static str, sp: Span, m: impl Into<String>) {
        self.errs.push(Diag::new(code, sp, m));
    }
    /// Go to the file of this place.
    fn enter(&mut self, sp: Span) {
        self.enter_file(self.files.at(sp.s));
    }
    fn enter_file(&mut self, f: usize) {
        if f != self.at {
            self.at = f;
            self.snames.enter(f);
            self.enames.enter(f);
            self.variants.enter(f);
            self.funcs.enter(f);
            self.consts.enter(f);
            self.gfuncs.enter(f);
            self.gstructs.enter(f);
            self.globals.enter(f);
            self.imethods.enter(f);
        }
    }
    /// Go to the file of an item and report a name that it cannot have.
    fn define(&mut self, n: &str, sp: Span) {
        self.enter(sp);
        self.no_file_name(n, sp);
    }
    /// What the standard modules keep for themselves is not found from other files: `caps::own_function`.
    fn hide_own(&mut self, p: &Prog) {
        let mut own = vec![];
        for f in &p.funcs {
            let k = self.files.at(f.sp.s);
            let file = &self.files.all[k];
            if file.std && !f.is_test {
                let types: Vec<Ty> = f.locals[..f.nparams].iter().cloned().chain([f.ret_ty.clone()]).collect();
                if crate::caps::own_function(&file.path, &f.name, f.ext.is_some(), &types, &|i| self.wrapped(i)) {
                    own.push((k, f.name.clone()));
                }
            }
        }
        let seeing = self.files.all.iter().map(|f| f.std).collect();
        self.funcs.hide(own, seeing);
    }
    /// What an enum that was made for a `T?` or `T!E` holds; nothing for others.
    fn wrapped(&self, en: usize) -> Vec<Ty> {
        self.wraps.get(en).and_then(|w| w.as_ref()).map_or(vec![], |w| std::iter::once(w.val.clone()).chain(w.err.clone()).collect())
    }
    /// Field `k` of struct `s` is only for the standard module that has the struct: an error at `sp`.
    fn own_field(&mut self, s: usize, k: usize, sp: Span) -> bool {
        let home = &self.files.all[self.homes.0[s]];
        let (n, t) = &self.structs[s].1[k];
        if !home.std || self.files.all[self.at].std || !crate::caps::own_field(&home.path, &self.structs[s].0, t, &|i| self.wrapped(i)) {
            return false;
        }
        let m = format!("field `{n}` holds a C pointer and is only for the code of the standard module `{0}`; use the functions of `{0}` (fledge spec {0})", home.path);
        self.err("FDG0029", sp, m);
        true
    }
    /// A function of the program, generic or not, has this name.
    fn has_fn(&self, n: &str) -> bool {
        self.funcs.contains_key(n) || self.gfuncs.contains_key(n) || self.imethods.contains_key(n)
    }
    fn is_file(&self, n: &str) -> bool {
        self.files.all[self.at].uses.iter().any(|u| u.name == n)
    }
    fn no_file_name(&mut self, n: &str, sp: Span) {
        if sp.s == sp.e {
            return; // made by the compiler: the functions of vectors (shader/prelude.rs)
        }
        if let Some(u) = self.files.all[self.at].uses.iter().find(|u| u.name == n) {
            let m = format!("`{n}` is the name of a file here; pick another name, or rename the file: use {} as NAME", u.path.trim_start_matches("./"));
            self.err("FDG0004", sp, m);
        }
    }
    /// Note that `n`, as written in this file, is used here.
    fn used(&mut self, n: &str, sp: Span) {
        if let (Some(u), Some((f, n))) = (&mut self.used, self.funcs.place(n)) {
            u.push((sp, f, n.into()));
        }
    }
    fn used_enum(&mut self, en: usize, sp: Span) {
        if let (Some(u), None) = (&mut self.used, self.wraps.get(en).and_then(|w| w.as_ref())) {
            u.push((sp, self.homes.1[en], self.enums[en].0.clone()));
        }
    }
    /// `n` as the current file calls it, if it is a struct or enum of the file `home`
    fn called(&self, n: &str, home: usize) -> String {
        if home == self.at {
            return n.into();
        }
        let f = &self.files.all[home];
        match self.files.all[self.at].uses.iter().find(|u| u.file == Some(home)) {
            Some(u) => format!("{}.{n}", u.name),
            None => format!("{}.{n}", f.path.rsplit('/').next().unwrap()),
        }
    }
    /// The order in which constants get their values: as written, but those of other files before they are used.
    fn const_order(&self, all: &[Const]) -> Vec<usize> {
        if self.files.all.len() == 1 {
            return (0..all.len()).collect();
        }
        let mut index: Names<usize> = Names::new(&links(self.files));
        for (i, k) in all.iter().enumerate().rev() {
            index.enter(self.files.at(k.sp.s));
            index.insert(k.name.clone(), i);
        }
        fn vars<'e>(e: &'e Expr, out: &mut Vec<&'e str>) {
            match &e.k {
                EK::Var(n, _) => out.push(n),
                EK::Neg(x) | EK::Not(x) | EK::Inv(x) => vars(x, out),
                EK::Bin(_, l, r) => {
                    vars(l, out);
                    vars(r, out);
                }
                _ => {}
            }
        }
        let mut order = vec![];
        let mut state = vec![0u8; all.len()]; // 1 while the constants it needs are visited, 2 when done
        let (mut wrong, mut right) = (vec![], vec![]);
        for (i, k) in all.iter().enumerate() {
            index.enter(self.files.at(k.sp.s));
            let mut need = vec![];
            vars(&k.val, &mut need);
            // one that needs a later one is an error, also if another file needs the later one
            let later = need.iter().any(|n| !n.contains('.') && index.get(n).is_some_and(|k| *k >= i));
            if later { wrong.push(i) } else { right.push(i) }
        }
        for first in wrong.into_iter().chain(right) {
            let mut open = vec![first];
            while let Some(&i) = open.last() {
                if state[i] != 0 {
                    open.pop();
                    if state[i] == 1 {
                        state[i] = 2;
                        order.push(i);
                    }
                    continue;
                }
                state[i] = 1;
                index.enter(self.files.at(all[i].sp.s));
                let mut need = vec![];
                vars(&all[i].val, &mut need);
                for n in need.into_iter().rev() {
                    if let Some(&k) = index.get(n).filter(|k| state[**k] == 0 && (n.contains('.') || **k < i)) {
                        open.push(k);
                    }
                }
            }
        }
        order
    }
    fn text(&self, sp: Span) -> &'a str {
        &self.src[sp.s..sp.e]
    }
    fn name(&self, t: &Ty) -> String {
        match t {
            Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::F32 | Ty::Float | Ty::Bool | Ty::Str | Ty::Ptr | Ty::Obj => {
                type_name(t).into()
            }
            Ty::Void => "nothing".into(),
            Ty::Arr(t) => format!("[{}]", self.name(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.name(k), self.name(v)),
            Ty::Struct(i) => self.called(&self.structs[*i].0, self.homes.0[*i]),
            Ty::Enum(i, _) => match self.wraps.get(*i) {
                Some(Some(w)) => match &w.err {
                    None if matches!(w.val, Ty::Fn(..)) => format!("({})?", self.name(&w.val)),
                    None => format!("{}?", self.name(&w.val)),
                    Some(e) => {
                        let v = match w.val {
                            Ty::Void => String::new(),
                            Ty::Fn(..) => format!("({})", self.name(&w.val)),
                            _ => self.name(&w.val),
                        };
                        format!("{v}!{}", if *e == Ty::Str { String::new() } else { self.name(e) })
                    }
                },
                // names of enums are known before all their types, which errors in between may show
                _ => self.called(self.enums.get(*i).map_or("?", |e| e.0.as_str()), self.homes.1.get(*i).copied().unwrap_or(0)),
            },
            Ty::Fn(ps, r) => {
                let ps: Vec<String> = ps.iter().map(|t| self.name(t)).collect();
                let r = if **r == Ty::Void { String::new() } else { format!(" -> {}", self.name(r)) };
                format!("fn({}){r}", ps.join(", "))
            }
            Ty::Param(i, _) => self.tps.get(*i).map_or("T".into(), |p| p.name.clone()),
            Ty::Handle(ATOMIC, _) => "atomic".into(),
            Ty::Handle(ATOMICS, _) => "atomics".into(),
            Ty::Handle(GRAPH, _) => "graph".into(),
            Ty::Handle(TASK, t) if **t == Ty::Void => "task".into(),
            Ty::Handle(k, t) => format!("{}[{}]", ["task", "chan", "mutex", "atomic", "atomics", "ring", "graph", "shared_ptr"][*k as usize], self.name(t)),
            Ty::Err => "unknown".into(),
        }
    }
    /// The enum of a `T?` or `T!E`, and what it holds.
    fn wrap_of(&self, t: &Ty) -> Option<(usize, Wrap)> {
        match t {
            Ty::Enum(i, 0) => self.wraps.get(*i)?.clone().map(|w| (*i, w)),
            _ => None,
        }
    }
    /// Make the enums of all `T?` and `T!E` in `t`, inner ones first. Errors are reported later.
    fn make_wraps(&mut self, t: &TyEx) {
        let w = match t {
            TyEx::Name(..) => return,
            TyEx::Gen(n, sp, a) => {
                a.iter().for_each(|x| self.make_wraps(x));
                if (n == "chan" || n == "ring") && a.len() == 1 {
                    // receive(c) gives a T?
                    self.make_wraps(&TyEx::Opt(Box::new(a[0].clone()), *sp));
                }
                return;
            }
            TyEx::Arr(x) => return self.make_wraps(x),
            TyEx::Fn(ps, r) => {
                ps.iter().chain(r.iter().map(|r| &**r)).for_each(|x| self.make_wraps(x));
                return;
            }
            TyEx::Map(k, _, v) => {
                self.make_wraps(k);
                return self.make_wraps(v);
            }
            TyEx::Opt(x, _) => {
                self.make_wraps(x);
                let n = self.errs.len();
                let val = self.ty(x);
                self.errs.truncate(n);
                Wrap { val, err: None }
            }
            TyEx::Res(v, e, _) => {
                v.iter().chain(e.iter()).for_each(|x| self.make_wraps(x));
                let n = self.errs.len();
                let val = v.as_ref().map_or(Ty::Void, |v| self.ty(v));
                let err = e.as_ref().map_or(Ty::Str, |e| self.stored(e));
                self.errs.truncate(n);
                Wrap { val, err: Some(err) }
            }
        };
        let bad = |t: &Ty| has_err(t) || self.wrap_of(t).is_some();
        if bad(&w.val) || w.err.as_ref().is_some_and(|e| bad(e) || !matches!(e, Ty::Str | Ty::Enum(..) | Ty::Param(..))) || self.wraps.contains(&Some(w.clone())) {
            return;
        }
        self.new_wrap(w);
    }
    /// A new enum for a `T?` or `T!E`; `check` adds it to the program at the end.
    fn new_wrap(&mut self, w: Wrap) -> usize {
        let i = self.wraps.len();
        let vs = match &w.err {
            None => vec![("some".to_string(), vec![w.val.clone()]), ("none".to_string(), vec![])],
            Some(e) => vec![("ok".to_string(), if w.val == Ty::Void { vec![] } else { vec![w.val.clone()] }), ("err".to_string(), vec![e.clone()])],
        };
        self.wraps.push(Some(w));
        self.enums.push((String::new(), vs));
        self.homes.1.push(0);
        self.enums[i].0 = self.name(&Ty::Enum(i, 0));
        i
    }
    /// The type of a `T?` or `T!E`, after `make_wraps`.
    fn wrap_ty(&mut self, w: Wrap, sp: Span) -> Ty {
        match self.wraps.iter().position(|x| x.as_ref() == Some(&w)) {
            Some(i) => Ty::Enum(i, 0),
            // one in an instance of a generic
            None if self.grow => Ty::Enum(self.new_wrap(w), 0),
            None => {
                self.err("FDG0006", sp, "this type cannot be written here");
                Ty::Err
            }
        }
    }
    /// Whether `e` is a variable of a T? or T! that an error already showed used as a T; else it is noted now.
    fn unwrapped_again(&mut self, e: &Expr) -> bool {
        let EK::Var(_, id) = e.k else { return false };
        if self.unwrapped.contains(&id) {
            return true;
        }
        self.unwrapped.push(id);
        false
    }
    /// What to do with a value of type `t` that may be none or an error, for an error message.
    fn advice(&self, t: &Ty) -> &'static str {
        match self.wrap_of(t) {
            Some((_, w)) if w.err.is_none() => "; it may be none: use `if let x = value { ... } else { ... }`, or `value ?? default`",
            Some(_) => "; it may be an error: `f()?` passes it on, `if let x = f() { ... } else e { ... }` handles it, `f() ?? default` replaces it",
            None => "",
        }
    }
    /// The type of a variable, parameter, result or map key.
    fn ty(&mut self, t: &TyEx) -> Ty {
        let ty = self.stored(t);
        if !ty.small() || matches!(t, TyEx::Name(n, _) if self.tenv.iter().any(|x| x.0 == *n)) {
            return ty.val();
        }
        if let TyEx::Name(n, sp) = t {
            let (val, what) = (self.name(&ty.val()), self.name(&ty));
            let d = Diag::new("FDG0005", *sp, format!("`{what}` is only for stored data: array items, fields, values of enums and maps; here write `{val}`"));
            let at = self.errs.len();
            if at > 0 && self.errs[at - 1].span == *sp {
                self.errs.pop(); // `byte` is one step further from `int` than `u8`
            }
            self.errs.push(Diag { msg: if *n == what { d.msg.clone() } else { format!("unknown type `{n}`; {}", d.msg) }, ..d }.fix(sp.s, sp.e, val));
        }
        ty.val()
    }
    /// A type that C sees in an `extern fn`: numbers, bool, str, ptr, and arrays of numbers or ptr as parameters.
    /// `at`: where to point when the type has no place of its own (a fn type)
    /// Fields of a `value struct`: numbers, bool, enums without values, vectors and other value structs.
    fn value_fields(&mut self, name: &str, fs: &[(String, Ty)], sps: &[Span]) {
        for (k, (n, t)) in fs.iter().enumerate() {
            let ok = match t {
                Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::Err => true,
                t if t.is_plain_enum() => true,
                Ty::Struct(j) => self.structs[*j].2 || crate::values::is_vector(&self.structs[*j].0),
                _ => false,
            };
            if !ok {
                let sp = sps.get(k).copied().unwrap_or_default();
                let m = format!("field `{n}` of value struct `{name}` is {}: a value struct holds numbers, bool, enums without values, vectors and other value structs; drop `value` to share it instead", self.name(t));
                self.err("FDG0022", sp, m);
            }
        }
    }
    /// The struct `t` is a `value struct`.
    fn by_value(&self, t: &Ty) -> bool {
        matches!(t, Ty::Struct(i) if self.structs.get(*i).is_some_and(|s| s.2))
    }
    /// `place` changes part of a value struct: the variable that holds it must be a `var` (spec/values.md).
    fn value_root(&mut self, place: &Expr) {
        // a vector or matrix that no variable, item or field holds: `made().x = 1.0`
        let vector = |c: &Self, t: &Ty| matches!(t, Ty::Struct(i) if c.structs.get(*i).is_some_and(|s| s.2 || crate::values::is_vector(&s.0)));
        let mut at = place;
        while let EK::Field(x, ..) = &at.k {
            if !vector(self, &x.ty) {
                break;
            }
            at = x;
        }
        if vector(self, &at.ty) && !matches!(at.k, EK::Var(..) | EK::Index(..) | EK::Field(..) | EK::Known) {
            let what = self.name(&at.ty);
            self.err("FDG0007", place.sp, format!("{what} here is a value that is not stored anywhere, so changing it changes nothing; store it in a `var` first"));
            return;
        }
        let mut e = place;
        let mut through = false;
        while let EK::Field(x, ..) = &e.k {
            if !self.by_value(&x.ty) {
                break;
            }
            through = true;
            e = x;
        }
        if !through {
            return;
        }
        let what = self.name(&e.ty);
        match &e.k {
            EK::Var(n, _) => {
                let hit = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n).cloned();
                let Some(v) = hit else { return };
                if v.id < self.fence {
                    self.err("FDG0007", place.sp, format!("this function has its own copy of `{n}`, made when the function was made, and cannot change it"));
                } else if !v.mutable {
                    let mut d = Diag::new("FDG0007", place.sp, format!("`{n}` cannot be changed: {what} is a value struct, so `{n}` is a copy of its own; declare it with `var`"));
                    match v.kw {
                        Some(k) => {
                            if !self.errs.iter().any(|e| e.code == "FDG0007" && e.fix.as_ref().is_some_and(|f| f.s == k.s)) {
                                d = d.fix(k.s, k.e, "var");
                            }
                        }
                        None => d.msg = format!("`{n}` is a parameter, loop or pattern variable, and {what} is a value struct: `{n}` is a copy, and changing it would change nothing else. Change the original (`items[i].x = ...`, with `for i in 0..len(items)`), or copy it into a `var` and return it"),
                    }
                    self.errs.push(d);
                }
            }
            _ => {}
        }
    }

    /// Struct `i` can come back from C by value: its fields are numbers, bool, ptr and such structs (spec/interop.md)
    fn c_struct(&self, i: usize, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&i) || self.structs[i].1.is_empty() {
            return false;
        }
        seen.push(i);
        let ok = self.structs[i].1.iter().all(|(_, t)| match t {
            Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Bool | Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 | Ty::Ptr => true,
            Ty::Struct(j) => self.c_struct(*j, seen),
            _ => false,
        });
        seen.pop();
        ok
    }
    fn c_type(&mut self, t: &TyEx, ret: bool, at: Span) -> Ty {
        let ty = self.stored(t);
        let plain = |t: &Ty| matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Float | Ty::F32 | Ty::Ptr | Ty::Obj | Ty::Bool) || t.small();
        // the C code of a standard module knows the runtime: a struct is the address of its fields
        let std = self.files.all[self.at].std;
        let ok = match &ty {
            Ty::Err => true,
            // and so does the host of an embedded program (embed.rs: host structs, laid out as C does)
            Ty::Struct(i) => std || crate::interp::EMBEDDED.load(std::sync::atomic::Ordering::Relaxed) || (ret && self.c_struct(*i, &mut vec![])),
            Ty::Handle(SHARED_PTR, tag) => {
                if !matches!(**tag, Ty::Struct(i) if self.homes.0[i] == self.at) {
                    self.err("FDG0012", at, "declare the C function beside the `shared_ptr` tag and its thread-safe library");
                    return Ty::Err;
                }
                true
            }
            // a callback must not introduce a shared handle outside the declaring library
            Ty::Fn(..) if !self.shared_tags.is_empty() && contains_shared_ptr(self, &ty, &mut vec![]) => {
                self.err("FDG0012", at, "a C callback cannot take or return a shared_ptr");
                return Ty::Err;
            }
            // a function value: C gets its address and calls it as spec/functions.md says
            Ty::Fn(..) => !ret,
            // an object that a region owns comes only from the objc module, which records it (spec/modules/objc.md)
            Ty::Obj => !ret || std,
            Ty::Arr(x) => !ret && (plain(x) || **x == Ty::Err),
            t => plain(t) || *t == Ty::Str,
        };
        if !ok {
            let mut x = t;
            while let TyEx::Arr(i) = x {
                x = i;
            }
            let sp = match x {
                TyEx::Name(_, sp) | TyEx::Map(_, sp, _) | TyEx::Opt(_, sp) | TyEx::Res(_, _, sp) => *sp,
                _ => at,
            };
            let what = if ret && ty == Ty::Obj { "an `extern fn` returns ptr; objc.own(p) or objc.take(p) makes it an objc.id that is released for you, so" } else if ret { "an `extern fn` returns a number, bool, str, ptr, or a struct of numbers, bool and ptr" } else { "C takes numbers, bool, str, ptr, function values, and arrays of numbers or ptr" };
            self.err("FDG0006", sp, format!("{what}, not {}", self.name(&ty)));
            return Ty::Err;
        }
        ty
    }
    /// The same C function must have the same types everywhere (but objc_msgSend), and runtime names are not for programs.
    fn symbol(&mut self, x: &Ext, sp: Span, seen: &mut HashMap<String, (Vec<(&'static str, Option<usize>)>, Span)>) {
        let abi = |t: &Ty| match t {
            Ty::Int | Ty::U32 => "i32",
            Ty::Long | Ty::U64 => "i64",
            Ty::Float => "f64",
            Ty::F32 => "f32",
            Ty::Bool | Ty::I8 | Ty::U8 => "i8",
            Ty::I16 | Ty::U16 => "i16",
            Ty::Void => "void",
            Ty::Struct(_) if x.by_value => "struct",
            _ => "ptr",
        };
        let sig: Vec<_> = x.params.iter().chain([&x.ret]).map(|t| {
            let tag = match t {
                Ty::Handle(SHARED_PTR, tag) => match **tag { Ty::Struct(i) => Some(i), _ => None },
                _ => None,
            };
            (abi(t), tag)
        }).collect();
        let bad = x.sym.is_empty() || !x.sym.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') || x.sym.starts_with(|c: char| c.is_ascii_digit());
        if bad || x.sym.starts_with("tn_") || ["main", "fledge_main"].contains(&x.sym.as_str()) {
            let m = if bad { format!("`{}` is no C function name", x.sym) } else { format!("the C name `{}` belongs to the Fledge runtime; choose another", x.sym) };
            return self.err("FDG0009", sp, m);
        }
        // objc_msgSend and its kin have no signature of their own: each call casts them to the types of the
        // method (spec/modules/objc.md); fdg_objc_block takes any function value
        let any = x.sym.starts_with("objc_msgSend") || x.sym.starts_with("fdg_objc_msg_") || x.sym == "fdg_objc_block";
        if any && sig.iter().any(|t| t.1.is_some()) {
            self.err("FDG0012", sp, "an Objective-C dispatch function cannot use shared_ptr");
        }
        match seen.get(&x.sym) {
            Some((old, _)) if *old != sig && !any => {
                let m = format!("C function `{}` is declared elsewhere with other types; C has one signature per function", x.sym);
                self.err("FDG0006", sp, m)
            }
            _ => {
                seen.insert(x.sym.clone(), (sig, sp));
            }
        }
    }
    /// The type of an array item, a field, or a value of an enum or map.
    fn stored(&mut self, t: &TyEx) -> Ty {
        match t {
            TyEx::Opt(x, sp) => {
                let val = self.ty(x);
                if has_err(&val) {
                    return Ty::Err;
                }
                if self.wrap_of(&val).is_some() {
                    self.err("FDG0006", *sp, format!("{} cannot be wrapped again; use an enum of your own", self.name(&val)));
                    return Ty::Err;
                }
                self.wrap_ty(Wrap { val, err: None }, *sp)
            }
            TyEx::Res(v, e, sp) => {
                let val = v.as_ref().map_or(Ty::Void, |v| self.ty(v));
                let err = match e {
                    None => Ty::Str,
                    Some(e) => {
                        let t = self.stored(e);
                        if !matches!(t, Ty::Enum(..) | Ty::Str | Ty::Param(..) | Ty::Err) || self.wrap_of(&t).is_some() {
                            self.err("FDG0006", *sp, format!("the error after `!` is an enum, found {}; `T!` alone holds a str", self.name(&t)));
                            return Ty::Err;
                        }
                        t
                    }
                };
                if has_err(&val) || has_err(&err) {
                    return Ty::Err;
                }
                if self.wrap_of(&val).is_some() {
                    self.err("FDG0006", *sp, format!("{} cannot be wrapped again; use an enum of your own", self.name(&val)));
                    return Ty::Err;
                }
                self.wrap_ty(Wrap { val, err: Some(err) }, *sp)
            }
            TyEx::Fn(ps, r) => {
                let ps = ps.iter().map(|t| self.ty(t)).collect();
                Ty::Fn(ps, Box::new(r.as_ref().map_or(Ty::Void, |t| self.ty(t))))
            }
            TyEx::Arr(t) => Ty::Arr(Box::new(self.stored(t))),
            TyEx::Map(k, sp, v) => {
                let (k, v) = (self.ty(k), self.stored(v));
                let k = self.map_key(k, *sp);
                Ty::Map(Box::new(k), Box::new(v))
            }
            TyEx::Gen(n, sp, args) => self.generic_type(n, *sp, args),
            TyEx::Name(n, _) if self.tenv.iter().any(|x| x.0 == *n) => self.tenv.iter().rev().find(|x| x.0 == *n).unwrap().1.clone(),
            TyEx::Name(n, _) if matches!(n.as_str(), "atomic" | "task" | "atomics" | "graph") && !self.snames.contains_key(n) && !self.enames.contains_key(n) => {
                Ty::Handle(handle_kind(n).unwrap(), Box::new(Ty::Void))
            }
            TyEx::Name(n, sp) => match type_named(n) {
                Some(t) => t,
                None => {
                    let known = self.snames.get(n).map(|i| Ty::Struct(*i)).or_else(|| self.enames.get(n).cloned());
                    if let Some(t) = known {
                        self.used(n, *sp);
                        return t;
                    }
                    let mut sure = true;
                    let alias = match n.as_str() {
                        "int32" | "int32_t" | "Int" | "Int32" | "integer" | "signed" => Some("int".to_string()),
                        "isize" | "usize" | "int64" | "int64_t" | "Int64" | "Long" | "size_t" | "ssize_t" => Some("long".into()),
                        "Double" | "number" | "float64" => Some("f64".into()),
                        "uint8" | "uint8_t" | "uchar" => Some("u8".into()),
                        "int8" | "int8_t" | "char" => Some("i8".into()),
                        "int16" | "int16_t" => Some("i16".into()),
                        "uint16" | "uint16_t" => Some("u16".into()),
                        "uint32" | "uint32_t" | "unsigned" => Some("u32".into()),
                        "uint64" | "uint64_t" | "UInt64" => Some("u64".into()),
                        "__int128" | "int128" | "Int128" => Some("i128".into()),
                        "uint128" | "UInt128" => Some("u128".into()),
                        "float32" | "single" | "Single" | "Float32" | "Float" => Some("f32".into()),
                        "String" | "string" | "Str" => Some("str".into()),
                        "boolean" | "Bool" => Some("bool".into()),
                        _ => {
                            let x = nearest(n, self.snames.keys().chain(self.enames.keys()).map(|s| s.as_str()).chain(TYPE_NAMES.iter().map(|x| x.0)));
                            sure = x.as_ref().is_some_and(|x| misspelt(n, x));
                            x
                        }
                    };
                    let mut d = Diag::new("FDG0005", *sp, format!("unknown type `{n}`"));
                    let mut ty = Ty::Err;
                    if let Some(a) = alias {
                        if sure && is_type(&a) {
                            ty = self.stored(&TyEx::Name(a.clone(), *sp));
                        }
                        d.msg += &format!("; did you mean `{a}`?");
                        if sure {
                            d = d.fix(sp.s, sp.e, a);
                        }
                    }
                    self.errs.push(d);
                    // otherwise unknown: a wrong guess would give more errors
                    if ty.small() { ty } else { Ty::Err }
                }
            },
        }
    }

    fn map_key(&mut self, k: Ty, sp: Span) -> Ty {
        if matches!(k, Ty::Int | Ty::Long | Ty::U64 | Ty::Str | Ty::Enum(_, 1..) | Ty::Err) {
            return k;
        }
        if let Ty::Param(..) = k {
            return if self.need(&k, "key", "a map key", sp) { k } else { Ty::Err };
        }
        self.err("FDG0006", sp, format!("a map key must be int, long, u64, str or an enum without values, found {}", self.name(&k)));
        Ty::Err
    }

    /// The literal of the struct `n` sets a field that `n` does not have.
    fn no_field<'b>(&mut self, n: &str, i: &Init, fields: impl Iterator<Item = &'b str>) {
        let mut d = Diag::new("FDG0005", i.sp, format!("{n} has no field `{}`", i.name));
        if let Some(x) = nearest(&i.name, fields).filter(|x| misspelt(&i.name, x)) {
            d = d.fix(i.sp.s, i.sp.e, x);
        }
        self.errs.push(d);
    }
    /// Check a constant and reduce it to a literal.
    fn constant(&mut self, k: &mut Const) {
        let n = self.errs.len();
        let ty = k.ty.as_ref().map(|t| self.ty(t));
        if let Some(sp) = not_const(&k.val) {
            self.err("FDG0002", sp, "a constant can use only literals, operators and earlier constants");
        } else if let Some(t) = &ty {
            self.want(&mut k.val, t, &format!("`{}`", k.name));
        } else {
            self.expr(&mut k.val, None);
        }
        let mut v = Expr { k: EK::Int(0), sp: k.val.sp, ty: Ty::Err, paren: false, height: 0, rg: ANY };
        // a constant that uses a wrong one (FDG0005 there, type Err) is not folded again
        if self.errs.len() == n && !uses_err(&k.val) {
            match fold(&k.val, &self.modes) {
                Ok(x) => v = Expr { k: x, sp: k.val.sp, ty: k.val.ty.clone(), paren: false, height: 0, rg: ANY },
                Err(m) => self.err("FDG0002", k.val.sp, m),
            }
        }
        let slot = self.consts.get_mut(&k.name).unwrap();
        if slot.is_none() {
            *slot = Some(v);
        }
    }

    fn declare(&mut self, n: &str, sp: Span, ty: Ty, mutable: bool, kw: Option<Span>) -> usize {
        // `_` names what is not needed: `let _ = f()` may stand twice in a block, `_` twice among parameters
        if n != "_" && self.scopes.last().unwrap().iter().any(|l| l.name == n) {
            self.err("FDG0004", sp, format!("`{n}` is already defined in this block; pick another name"));
        }
        self.no_file_name(n, sp);
        let id = self.locals.len();
        self.ranges.push(ty.rg());
        self.locals.push(ty);
        self.scopes.last_mut().unwrap().push(Local { name: n.into(), id, mutable, kw });
        id
    }

    /// `fn f() = g()` without `-> T`, where `g` gives a value: 1.x may infer the type, so 1.0 does not drop the value.
    /// `sp` is `= g()`.
    fn lost_value(&mut self, sp: Span, ty: &Ty) {
        let t = self.name(ty);
        if self.in_main {
            return self.err("FDG0008", sp, format!("this value of type {t} is dropped; `main` returns nothing: write it in a body, {{ ... }}"));
        }
        let d = Diag::new("FDG0008", sp, format!("`= value` without a result type would drop this value; write `-> {t}` before the `=`, or a body, {{ ... }}, to drop it"));
        // no fix after `requires` and `ensures`, where the place of the type is further to the left, nor in an `impl`,
        // where the interface decides about the type
        let (before, head) = self.src[..sp.s].split_at(self.src[..sp.s].rfind("fn ").unwrap_or(0));
        let plain = (before.is_empty() || before.ends_with('\n')) && !["requires", "ensures"].iter().any(|w| head.contains(w));
        self.errs.push(if plain { d.fix(sp.s, sp.s, format!("-> {t} ")) } else { d });
    }

    fn func(&mut self, f: &mut Func) {
        // the vector functions of the compiler call the built-in functions, not those of the program with their names
        let (old, prelude) = (self.funcs.prelude, f.sp.e == 0 && f.name.starts_with("shader_"));
        (self.funcs.prelude, self.gfuncs.prelude, self.imethods.prelude) = (prelude, prelude, prelude);
        self.func_body(f);
        (self.funcs.prelude, self.gfuncs.prelude, self.imethods.prelude) = (old, old, old);
    }
    fn func_body(&mut self, f: &mut Func) {
        self.locals.clear();
        self.unwrapped.clear();
        self.ranges.clear();
        self.deletes = false;
        self.scopes.clear();
        self.scopes.push(vec![]);
        self.ret = f.ret_ty.clone();
        self.loops = 0;
        self.has = has::KNOWN;
        self.in_main = f.is_test || f.name == "main";
        self.initing = f.name.starts_with("0init");
        self.fence = 0;
        for (i, (n, sp, _)) in f.params.iter().enumerate() {
            self.declare(n, *sp, f.locals[i].clone(), false, None);
        }
        if f.ret_ty != Ty::Void {
            self.return_match(f);
        }
        // `fn f() -> int { x + 1 }`: the Rust habit of leaving out `return`
        if f.ret_ty != Ty::Void {
            let last = match f.body.last() {
                // a call that cannot be the result, such as print(x), is an ordinary statement
                Some(Stmt { k: SK::Expr(e), .. }) if self.no_result(e, &f.ret_ty) => None,
                Some(Stmt { k: SK::Expr(e), .. }) => Some(e.sp),
                _ => None,
            };
            if let Some(sp) = last {
                let d = Diag::new("FDG0008", sp, "the last value is not returned automatically; write `return`");
                self.errs.push(d.fix(sp.s, sp.s, "return "));
                let Some(Stmt { k: SK::Expr(e), sp }) = f.body.pop() else { unreachable!() };
                f.body.push(Stmt { k: SK::Return(Some(e)), sp });
            }
        }
        self.block(&mut f.body);
        sums::overflow(&f.body, &self.modes, &mut self.warns);
        if self.deletes {
            delete::uses(&f.body, &mut self.errs);
        }
        // a function that returns `!` succeeds at its end
        if let (Some((en, Wrap { val: Ty::Void, .. })), false) = (self.wrap_of(&f.ret_ty), returns(&f.body)) {
            let sp = Span { s: f.sp.e, ..f.sp };
            f.body.push(Stmt { k: SK::Return(Some(made(EK::Variant(en, 0, vec![]), sp, f.ret_ty.clone()))), sp });
        }
        if f.ret_ty != Ty::Void && !returns(&f.body) {
            self.err("FDG0008", f.sp, format!("`{}` can end without returning {}", f.name, self.name(&f.ret_ty)));
        }
        f.has = self.has;
        // Move the checked types into the function. Keep the checker's buffer for the next one.
        f.locals.clear();
        f.locals.append(&mut self.locals);
        if f.locals.iter().any(|t| self.by_value(t)) {
            let vars: Vec<bool> = f.locals.iter().map(|t| self.by_value(t)).collect();
            for (sp, n, init) in crate::values::lost(&f.body, &vars) {
                let from = init.map(|i| self.text(i).to_string()).map(|t| format!(", a copy of `{t}`,")).unwrap_or_default();
                let m = format!("this changes `{n}`{from} and nothing reads `{n}` afterwards, so the change is lost: a value struct is copied where it is stored. Change the original in place (`items[i].x = ...`), or store `{n}` back");
                self.errs.push(Diag::new("FDG2004", sp, m));
            }
        }
    }

    fn block(&mut self, b: &mut [Stmt]) {
        self.scopes.push(vec![]);
        self.narrowed.push(vec![]);
        for s in b.iter_mut() {
            self.stmt(s);
        }
        let old = self.narrowed.pop().unwrap();
        self.restore(old);
        self.scopes.pop();
    }

    /// What `c` being `truth` says about the values of locals that never change.
    fn facts(&self, c: &Expr, truth: bool, out: &mut Vec<(usize, Rg)>) {
        match &c.k {
            EK::Not(x) => self.facts(x, !truth, out),
            EK::Bin(Op::And, l, r) if truth => {
                self.facts(l, true, out);
                self.facts(r, true, out);
            }
            EK::Bin(Op::Or, l, r) if !truth => {
                self.facts(l, false, out);
                self.facts(r, false, out);
            }
            EK::Bin(op, l, r) if op.is_cmp() => {
                let flip = |o: Op| match o {
                    Op::Lt => Op::Gt, Op::Le => Op::Ge, Op::Gt => Op::Lt, Op::Ge => Op::Le, o => o,
                };
                let not = |o: Op| match o {
                    Op::Lt => Op::Ge, Op::Le => Op::Gt, Op::Gt => Op::Le, Op::Ge => Op::Lt, Op::Eq => Op::Ne, _ => Op::Eq,
                };
                for (x, y, op) in [(l, r, *op), (r, l, flip(*op))] {
                    let EK::Var(_, id) = x.k else { continue };
                    if !matches!(x.ty, Ty::Int | Ty::Long) || !self.scopes.iter().flatten().any(|v| v.id == id && !v.mutable) {
                        continue;
                    }
                    let (lo, hi) = y.rg;
                    let (min, max) = (i64::MIN, i64::MAX);
                    let rg = match if truth { op } else { not(op) } {
                        Op::Lt => (min, hi.saturating_sub(1)),
                        Op::Le => (min, hi),
                        Op::Gt => (lo.saturating_add(1), max),
                        Op::Ge => (lo, max),
                        Op::Eq => (lo, hi),
                        _ => continue,
                    };
                    out.push((id, rg));
                }
            }
            _ => {}
        }
    }
    /// Narrow the ranges of locals by `facts`; gives the old values.
    fn narrow(&mut self, facts: &[(usize, Rg)]) -> Vec<(usize, Rg)> {
        let mut old = vec![];
        for &(id, (lo, hi)) in facts {
            let r = self.ranges[id];
            let n = (r.0.max(lo), r.1.min(hi));
            if n.0 <= n.1 {
                old.push((id, r));
                self.ranges[id] = n;
            }
        }
        old
    }
    fn restore(&mut self, old: Vec<(usize, Rg)>) {
        for (id, r) in old.into_iter().rev() {
            self.ranges[id] = r;
        }
    }

    /// Check `e` and require type `want`.
    fn want(&mut self, e: &mut Expr, want: &Ty, what: &str) {
        // a value for a `T?` is mostly a T
        let hint = match self.wrap_of(want) {
            Some((_, w)) if w.val != Ty::Void && !is_none(e) && !matches!(e.k, EK::Match(_)) && !(w.err.is_some() && self.gives_error(e)) => w.val,
            _ => want.val(),
        };
        self.expr(e, Some(&hint));
        self.same(e, want, what);
    }
    /// A call of a generic function that returns a `T!E`: what is wanted may tell its E too.
    fn gives_error(&self, e: &Expr) -> bool {
        let EK::Call(n, _, _, Callee::Unresolved) = &e.k else { return false };
        self.gfuncs.get(n.as_str()).is_some_and(|&t| matches!(self.gen.funcs[t].1.ret, Some(TyEx::Res(..))))
    }
    /// Require that `e` can be stored as a `want`, and widen it if needed.
    fn same(&mut self, e: &mut Expr, want: &Ty, what: &str) {
        let val = want.val();
        if e.ty == Ty::Float && (val == Ty::F32 || self.wrap_of(&val).is_some_and(|(_, w)| w.val == Ty::F32)) {
            self.to_f32(e);
        }
        if e.ty == val || has_err(&e.ty) || has_err(want) {
            if let (EK::Int(v), true) = (&e.k, want.small()) {
                let (a, b) = want.rg();
                if *v < a as i128 || *v > b as i128 {
                    self.err("FDG0006", e.sp, format!("{v} does not fit in {}, which holds {a} to {b}", self.name(want)));
                }
            }
            return;
        }
        if e.ty.widens(&val) {
            return self.widen(e, &val);
        }
        if e.ty == Ty::Long && want.small() && val == Ty::Int {
            return; // checked when it is stored, like an int
        }
        // a value of a type that implements an interface becomes a value of the interface
        if let Some((en, v)) = self.iface_variant(&val, &e.ty) {
            return wrap_as(e, en, v, &val);
        }
        // a value becomes a `T?`, or the result of a `T!`
        if let Some((en, w)) = self.wrap_of(&val) {
            if w.val != Ty::Void && (e.ty == w.val || e.ty.widens(&w.val)) {
                self.widen(e, &w.val);
                return wrap(e, en, &val);
            }
            if let Some((ie, v)) = self.iface_variant(&w.val, &e.ty) {
                wrap_as(e, ie, v, &w.val);
                return wrap(e, en, &val);
            }
        }
        let d = Diag::new("FDG0006", e.sp, format!("{what} must be {}, found {}", self.name(want), self.name(&e.ty)));
        let mut d = self.conv(d, e, want);
        if self.wrap_of(&e.ty).is_some_and(|(_, w)| w.val == val || w.val.widens(&val)) {
            if self.unwrapped_again(e) {
                return;
            }
            d.msg += self.advice(&e.ty);
        }
        match (&e.ty, want) {
            (Ty::Arr(_), Ty::Arr(_)) if d.fix.is_none() => d.msg += "; to convert all items, write map(items, x => x)",
            (Ty::Long, Ty::Int) if matches!(e.k, EK::Int(_)) => {
                d.fix = None;
                d.msg += ", because this number is too large for an int";
            }
            (Ty::Long, Ty::Int) if what.starts_with("argument") || what.starts_with("the ") && what.ends_with("size") => {
                d.msg += "; int(x) converts it and stops the program if it does not fit"
            }
            (Ty::Long, Ty::Int) => {
                d.fix = None;
                d.msg += "; make it long too, or write int(x) if it always fits";
            }
            _ => {}
        }
        self.errs.push(d);
    }
    /// Turn a checked `e` into a `to`. Arithmetic is then done as a `to` from the start, so `a * b` does not overflow.
    /// But `checked(x)` and `unchecked(x)` give what x is on its own.
    fn widen(&self, e: &mut Expr, to: &Ty) {
        if !e.ty.widens(to) {
            return;
        }
        let alone = self.modes.bracket(e) && !is_literal(e);
        let whole = match &mut e.k {
            _ if alone => false,
            EK::Int(_) => true,
            EK::Bin(op, l, r) => {
                self.widen(l, to);
                if !matches!(op, Op::Shl | Op::Shr) {
                    self.widen(r, to);
                }
                true
            }
            EK::Neg(x) | EK::Inv(x) => {
                self.widen(x, to);
                true
            }
            EK::Call(_, _, a, Callee::Builtin(b)) if *b == B::Abs || matches!(b, B::Min | B::Max) && a.len() == 2 => {
                a.iter_mut().for_each(|x| self.widen(x, to));
                true
            }
            EK::Match(m) => {
                m.arms.iter_mut().filter_map(|a| a.value.as_mut()).for_each(|x| self.widen(x, to));
                true
            }
            _ => false,
        };
        if whole {
            e.ty = to.clone();
            e.rg = range(e);
            return;
        }
        let x = std::mem::replace(e, Expr { k: EK::Known, sp: e.sp, ty: to.clone(), paren: e.paren, height: e.height, rg: e.rg });
        e.k = EK::Widen(Box::new(x));
    }
    /// Give two values the same type if one of them can widen.
    fn join(&self, l: &mut Expr, r: &mut Expr) {
        if l.ty.widens(&r.ty) {
            self.widen(l, &r.ty);
        } else if r.ty.widens(&l.ty) {
            self.widen(r, &l.ty);
        }
    }
    /// Attach a fix from "a" to 'a'.
    fn as_char(&self, d: Diag, e: &Expr) -> Diag {
        match (&e.k, self.text(e.sp)) {
            (EK::Str(s), t) if s.len() == 1 && t.starts_with('"') => {
                let c = match t {
                    "\"'\"" => "\\'",
                    _ => &t[1..t.len() - 1],
                };
                d.fix(e.sp.s, e.sp.e, format!("'{c}'"))
            }
            _ => d,
        }
    }
    /// Attach a conversion fix when one exists.
    fn conv(&self, d: Diag, e: &Expr, want: &Ty) -> Diag {
        let t = self.text(e.sp);
        let t = if e.paren && t.starts_with('(') { &t[1..t.len() - 1] } else { t };
        // `return(x)` must not become `returnf64(x)`
        let glued = self.src[..e.sp.s].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let sep = if glued { " " } else { "" };
        let wrap = |f: &str| format!("{sep}{f}({t})");
        match (&e.ty, want) {
            (Ty::Int | Ty::Long, Ty::Float | Ty::F32) => {
                // not for 'a' or a constant
                if let (EK::Int(v), true) = (&e.k, t.starts_with(|c: char| c.is_ascii_digit() || c == '-')) {
                    return d.fix(e.sp.s, e.sp.e, format!("{sep}{v}.0"));
                }
                let f = type_name(want);
                if divides(e) {
                    let mut d = d;
                    d.msg += &format!("; `/` on ints drops the fraction: write {f}(a) / {f}(b) to keep it, or {f}(a / b)");
                    return d;
                }
                d.fix(e.sp.s, e.sp.e, wrap(f))
            }
            // int(3.7) would silently be 3
            (Ty::Float | Ty::F32, t) if t.val().is_integer() && matches!(e.k, EK::Float(v) if v.fract() != 0.0) => d,
            (Ty::Float | Ty::F32 | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128, Ty::Int | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16) => d.fix(e.sp.s, e.sp.e, wrap("int")),
            (Ty::Float | Ty::F32 | Ty::U64 | Ty::I128 | Ty::U128, Ty::Long | Ty::U32) => d.fix(e.sp.s, e.sp.e, wrap("long")),
            // the two sizes of floats: never by themselves, as in Rust
            (Ty::Float, Ty::F32) => {
                let mut d = d.fix(e.sp.s, e.sp.e, wrap("f32"));
                d.msg += "; `float` is f32, write f64 (or double) for 64 bits";
                d
            }
            (Ty::F32, Ty::Float) => d.fix(e.sp.s, e.sp.e, wrap("f64")),
            (a, Ty::U64) if a.is_integer() => d.fix(e.sp.s, e.sp.e, wrap("u64")),
            (a, Ty::I128 | Ty::U128) if a.is_integer() => d.fix(e.sp.s, e.sp.e, wrap(&self.name(want))),
            (Ty::U64 | Ty::I128 | Ty::U128, Ty::Float | Ty::F32) if !divides(e) => d.fix(e.sp.s, e.sp.e, wrap(type_name(want))),
            (Ty::Int, Ty::Str) if t.starts_with('\'') && matches!(e.k, EK::Int(_)) => match t {
                "'\"'" => d.fix(e.sp.s, e.sp.e, "\"\\\"\""),
                "'\\''" => d.fix(e.sp.s, e.sp.e, "\"'\""),
                _ => d.fix(e.sp.s, e.sp.e, format!("\"{}\"", &t[1..t.len() - 1])),
            },
            (Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Enum(_, 1..), Ty::Str) => d.fix(e.sp.s, e.sp.e, wrap("str")),
            _ => d,
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let sp = s.sp;
        if let SK::Each(n, nsp, Expr { k: EK::Call(f, _, v, Callee::Unresolved), .. }, body, _) = &mut s.k {
            if f == "range" && v.len() == 2 && !self.has_fn("range") {
                // the same as `for i in a..b`, which needs no array
                let (b, a) = (v.pop().unwrap(), v.pop().unwrap());
                s.k = SK::For(std::mem::take(n), *nsp, a, b, std::mem::take(body), 0);
            }
        }
        // statements that become others
        let user = |c: &Self, n: &str| c.has_fn(n) || c.variants.contains_key(n);
        match &mut s.k {
            SK::Return(Some(e)) if is_call(e, "Err") && !user(self, "Err") => {
                // Rust's `return Err(e)`
                if let EK::Call(n, _, a, _) = &mut e.k {
                    if a.len() == 1 {
                        let t = format!("fail({})", self.text(a[0].sp));
                        self.errs.push(Diag::new("FDG0003", sp, "an error is returned with fail(...)").fix(sp.s, sp.e, t));
                        *n = "fail".into();
                        s.k = SK::Expr(std::mem::replace(e, made(EK::Known, sp, Ty::Err)));
                    }
                }
            }
            SK::Return(None) => {
                if let Some((en, Wrap { val: Ty::Void, err: Some(_) })) = self.wrap_of(&self.ret) {
                    s.k = SK::Return(Some(made(EK::Variant(en, 0, vec![]), sp, self.ret.clone())));
                    return;
                }
            }
            _ => {}
        }
        if let SK::Expr(e) = &mut s.k {
            if is_call(e, "fail") && !self.has_fn("fail") {
                if let Some(k) = self.fail(e, sp) {
                    s.k = k;
                }
                return;
            }
        }
        match &mut s.k {
            SK::Conc(c) => {
                self.has |= has::CONC;
                self.conc_stmt(c, s.sp)
            }
            SK::Let(n, nsp, kw, mutable, t, e, id) => {
                self.top = true;
                let ty = match t {
                    Some(t) => {
                        let ty = self.ty(t);
                        self.top = true;
                        self.f32_at = match t {
                            TyEx::Name(x, sp) if x == "float" || x == "f32" => Some(*sp),
                            _ => None,
                        };
                        self.want(e, &ty, &format!("`{n}`"));
                        self.f32_at = None;
                        ty
                    }
                    None => {
                        self.expr(e, None);
                        if e.ty == Ty::Void {
                            self.err("FDG0006", e.sp, "this call returns nothing, so it cannot be stored");
                        }
                        if e.ty == Ty::Void { Ty::Err } else { e.ty.clone() }
                    }
                };
                *id = self.declare(n, *nsp, ty, *mutable, if *mutable { None } else { Some(*kw) });
                if !*mutable {
                    self.ranges[*id] = e.rg;
                }
            }
            SK::Assign(l, op, r) => {
                if let Some(k) = self.index_store(l, *op, r, sp) {
                    s.k = k;
                    return;
                }
                if let EK::Var(n, _) = &l.k {
                    if self.consts.contains_key(n) && !self.scopes.iter().flatten().any(|l| l.name == *n) {
                        self.err("FDG0007", l.sp, format!("`{n}` is a constant and cannot be changed"));
                        self.expr(r, None);
                        return;
                    }
                }
                if let EK::Var(n, _) = &l.k {
                    if !self.is_local(n) {
                        let n = n.clone();
                        self.global_assign(&n, l.sp);
                    }
                }
                self.expr(l, None);
                // also a global variable, which is a field now
                if !matches!(l.k, EK::Var(..)) {
                    self.has |= has::STORE;
                }
                match &l.k {
                    EK::Var(n, _) => {
                        let hit = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n);
                        if hit.is_some_and(|v| v.id < self.fence) {
                            self.err("FDG0007", l.sp, format!("this function has its own copy of `{n}`, made when the function was made, and cannot change it"));
                        } else if let Some(v) = hit.filter(|v| !v.mutable) {
                            let mut d = Diag::new("FDG0007", l.sp, format!("`{n}` cannot be changed; declare it with `var`"));
                            match v.kw {
                                Some(k) => {
                                    // one error per variable is enough: after the fix all assignments are legal
                                    if self.errs.iter().any(|e| e.code == "FDG0007" && e.fix.as_ref().is_some_and(|f| f.s == k.s)) {
                                        d.fix = None;
                                        self.want_assign(l, op, r);
                                        return;
                                    }
                                    d = d.fix(k.s, k.e, "var");
                                }
                                None => d.msg = format!("`{n}` is a parameter, loop or pattern variable and cannot be changed; copy it into a `var`"),
                            }
                            self.errs.push(d);
                        }
                    }
                    EK::Index(a, _) if a.ty == Ty::Str => self.err("FDG0007", l.sp, "strings cannot be changed; build a new one"),
                    EK::Index(..) => {}
                    EK::Field(..) => self.value_root(l),
                    _ => self.err("FDG0007", l.sp, "only a variable, a field or an array item can be assigned"),
                }
                self.top = true;
                self.want_assign(l, op, r);
            }
            SK::Expr(e) => {
                self.top = true;
                self.expr(e, None);
                // `t.pos.x = 1.0` for a vector field, made a call by shader/lower.rs
                if let EK::Call(n, _, a, _) = &e.k {
                    if ["shader_assign_", "shader_set_", "shader_put_"].iter().any(|p| n.starts_with(p)) && !matches!(a[0].k, EK::Var(..)) {
                        self.has |= has::STORE;
                        let x = a[0].clone();
                        self.value_root(&x);
                    }
                }
                let lost = self.text(s.sp).starts_with('=') && !matches!(e.ty, Ty::Void | Ty::Err);
                if lost && matches!(e.k, EK::Match(_)) {
                    self.lost_value(sp, &e.ty);
                }
                if let EK::Match(m) = &mut e.k {
                    // `f()?` alone: its value is not needed
                    m.arms.iter_mut().for_each(|a| a.value = None);
                    let m = std::mem::replace(m, Box::new(Match { on: made(EK::Known, sp, Ty::Err), arms: vec![] }));
                    s.k = SK::Match(*m);
                    return;
                }
                if !matches!(e.k, EK::Call(..) | EK::CallFn(..)) {
                    let m = if self.text(s.sp).starts_with('=') {
                        // `fn f(x: int) = x*x`: the body of a function without a result type
                        "a function written `= value` returns that value only with its type: fn f(x: int) -> int = x*x"
                    } else if matches!(e.k, EK::Bin(Op::Eq, ..)) {
                        "this comparison is unused; use `=` to assign"
                    } else {
                        "this value is unused; only calls can stand alone"
                    };
                    self.err("FDG0008", e.sp, m);
                } else if matches!(&e.ty, Ty::Handle(TASK, r) if **r != Ty::Void) {
                    let d = Diag::new("FDG0008", e.sp, "the result of this task is unused; keep the task and `wait` for it");
                    self.errs.push(d.fix(e.sp.s, e.sp.s, "let t = "));
                } else if let Some((_, Wrap { err: Some(err), .. })) = self.wrap_of(&e.ty) {
                    let mut d = Diag::new("FDG0008", e.sp, "this call can fail, and its error is not handled; write `f()?` to pass it on, or handle it with `if let x = f() { ... } else e { ... }`");
                    if self.in_main || self.wrap_of(&self.ret).is_some_and(|(_, w)| w.err.as_ref() == Some(&err)) {
                        d = d.fix(e.sp.e, e.sp.e, "?");
                    }
                    self.errs.push(d);
                } else if lost {
                    self.lost_value(sp, &e.ty);
                }
            }
            SK::If(c, a, b) => {
                let fixed = self.fixed(c);
                let errs = self.errs.len();
                self.want(c, &Ty::Bool, "a condition");
                // a condition known before the program runs: the other branch is dropped unchecked (spec/conditional.md)
                if fixed && c.ty == Ty::Bool && self.errs.len() == errs && !uses_err(c) {
                    if let Ok(EK::Bool(v)) = fold(c, &self.modes) {
                        c.k = EK::Bool(v);
                        if v { b.clear() } else { a.clear() }
                    }
                }
                // `if n < 2 { return n }`: n is at least 2 in the else branch and after the if
                let (mut yes, mut no) = (vec![], vec![]);
                self.facts(c, true, &mut yes);
                self.facts(c, false, &mut no);
                let old = self.narrow(&yes);
                self.block(a);
                self.restore(old);
                let old = self.narrow(&no);
                self.block(b);
                self.restore(old);
                let after = if stops(a, true) { no } else if stops(b, true) { yes } else { vec![] };
                let old = self.narrow(&after);
                if let Some(top) = self.narrowed.last_mut() {
                    top.extend(old);
                } else {
                    self.restore(old);
                }
            }
            SK::While(c, b) => {
                self.want(c, &Ty::Bool, "a condition");
                self.loops += 1;
                self.block(b);
                self.loops -= 1;
            }
            SK::For(n, nsp, a, b, body, id) => {
                self.expr(a, None);
                let of = a.ty.clone();
                self.expr(b, Some(&of).filter(|t| t.is_integer()));
                if a.ty == Ty::Int && b.ty == Ty::U64 && is_literal(a) {
                    self.expr(a, Some(&Ty::U64)); // 0..n
                }
                self.join(a, b);
                let mut t = if a.ty.is_integer() { a.ty.clone() } else { Ty::Int };
                self.same(a, &t, "a range start");
                self.same(b, &t, "a range end");
                if t.is_128() {
                    self.err("FDG0006", a.sp.to(b.sp), format!("a range counts in int, long or u64, not in {}", self.name(&t)));
                    t = Ty::Err;
                }
                self.scopes.push(vec![]);
                // never the end itself
                let rg = if t == Ty::U64 { ANY } else { (a.rg.0, b.rg.1.saturating_sub(1).max(a.rg.0)) };
                *id = self.declare(n, *nsp, t, false, None);
                self.ranges[*id] = rg;
                self.loops += 1;
                self.block(body);
                self.loops -= 1;
                self.scopes.pop();
            }
            SK::Each(n, nsp, a, body, id) => {
                // `for x in s` over a struct of a standard module: over its items, `set_items(s)`
                if let Some(f) = self.dispatch("items", a) {
                    let x = std::mem::replace(a, made(EK::Known, a.sp, Ty::Err));
                    *a = Expr { k: EK::Call(f, x.sp, vec![x], Callee::Unresolved), ..made(EK::Known, a.sp, Ty::Err) };
                }
                self.expr(a, None);
                if matches!(a.ty, Ty::Struct(_)) {
                    if let Some(k) = self.stream(n, *nsp, a, body) {
                        s.k = k;
                        return;
                    }
                }
                let t = match &a.ty {
                    Ty::Arr(t) => (**t).clone(),
                    // `stream` gave the error
                    Ty::Struct(_) => Ty::Err,
                    Ty::Handle(CHAN, t) => {
                        self.has |= has::CONC;
                        (**t).clone()
                    }
                    Ty::Str => Ty::Int,
                    Ty::Err => Ty::Err,
                    t => {
                        let mut d = Diag::new("FDG0006", a.sp, format!("`for` loops over an array, a str or a range, found {}", self.name(t)));
                        match t {
                            Ty::Map(..) => {
                                d.msg = "`for` cannot loop over a map; loop over its keys".into();
                                d = d.fix(a.sp.s, a.sp.e, format!("keys({})", self.text(a.sp)));
                            }
                            Ty::Int | Ty::Long => d.msg += "; to count, write 0..n",
                            _ => {}
                        }
                        self.errs.push(d);
                        Ty::Err
                    }
                };
                self.scopes.push(vec![]);
                let rg = if a.ty == Ty::Str { Ty::U8.rg() } else { t.rg() };
                *id = self.declare(n, *nsp, t.val(), false, None);
                self.ranges[*id] = rg;
                self.loops += 1;
                self.block(body);
                self.loops -= 1;
                self.scopes.pop();
            }
            SK::Return(e) => {
                let ret = self.ret.clone();
                match (e, ret) {
                    (None, Ty::Void) => {}
                    (None, t) => self.err("FDG0006", sp, format!("`return` needs a value of type {}", self.name(&t))),
                    (Some(e), Ty::Void) => {
                        self.expr(e, None);
                        self.err("FDG0006", e.sp, "this function returns nothing; add `-> type` to its header or remove the value");
                    }
                    (Some(e), t) => {
                        self.top = true;
                        self.want(e, &t, "the returned value")
                    }
                }
            }
            SK::Break | SK::Continue => {
                if self.loops == 0 {
                    self.err("FDG0008", sp, "`break` and `continue` work only inside a loop");
                }
            }
            SK::Assert(e) => self.want(e, &Ty::Bool, "an assertion"),
            SK::Match(m) => {
                self.matching(m, sp, None, false);
            }
        }
    }

    /// `match` as the last statement of a function that gives a value: Rust returns the values of its arms.
    fn return_match(&mut self, f: &mut Func) {
        let Some(Stmt { k: SK::Match(m), sp }) = f.body.last_mut() else { return };
        let is_value = |c: &Self, b: &[Stmt]| matches!(b.last(), Some(Stmt { k: SK::Expr(e), .. }) if !c.no_result(e, &f.ret_ty));
        let values = m.arms.iter().filter(|a| is_value(self, &a.body)).count();
        if values == 0 {
            return;
        }
        let msg = "the last value is not returned automatically; write `return`";
        if m.arms.iter().all(|a| if is_value(self, &a.body) { a.body.len() == 1 && !self.braced(a) } else { returns(&a.body) }) {
            self.errs.push(Diag::new("FDG0008", Span { e: sp.s + 5, ..*sp }, msg).fix(sp.s, sp.s, "return "));
        } else {
            let at: Vec<Span> = m.arms.iter().filter(|a| is_value(self, &a.body)).map(|a| a.body.last().unwrap().sp).collect();
            for sp in at {
                self.errs.push(Diag::new("FDG0008", sp, msg).fix(sp.s, sp.s, "return "));
            }
        }
        for a in m.arms.iter_mut() {
            if is_value(self, &a.body) {
                let Some(Stmt { k: SK::Expr(e), sp }) = a.body.pop() else { unreachable!() };
                a.body.push(Stmt { k: SK::Return(Some(e)), sp });
            }
        }
    }
    /// Is this a call that does not give `ret`?
    fn no_result(&self, e: &Expr, ret: &Ty) -> bool {
        let EK::Call(n, ..) = &e.k else { return false };
        let void = matches!(n.as_str(), "print" | "push" | "insert" | "write_file" | "exit" | "sort" | "sort_by" | "reverse" | "remove" | "fail" | "?" | "spawn " | "run" | "send" | "close" | "atomic_set");
        self.funcs.get(n).map_or(void, |x| x.2 != *ret)
    }
    /// Is the body of this arm in { }?
    fn braced(&self, a: &Arm) -> bool {
        self.src[..a.body[0].sp.s].trim_end().ends_with('{')
    }

    fn is_local(&self, n: &str) -> bool {
        self.scopes.iter().flatten().any(|l| l.name == n)
    }
    fn enum_name(&self, en: usize) -> String {
        self.name(&Ty::Enum(en, 0))
    }
    /// `Circle(float, int)`, as a variant is declared
    fn show(&self, en: usize, v: usize) -> String {
        let (n, ts) = &self.enums[en].1[v];
        if ts.is_empty() {
            return n.clone();
        }
        format!("{n}({})", ts.iter().map(|t| self.name(t)).collect::<Vec<_>>().join(", "))
    }
    fn no_variant(&mut self, en: usize, n: &str, sp: Span) {
        let vs: Vec<&str> = self.enums[en].1.iter().map(|v| v.0.as_str()).collect();
        let mut d = Diag::new("FDG0005", sp, format!("{} has no variant `{n}`; variants: {}", self.enum_name(en), vs.join(", ")));
        if let Some(x) = nearest(n, vs.into_iter()).filter(|x| misspelt(n, x)) {
            d = d.fix(sp.s, sp.e, x);
        }
        self.errs.push(d);
    }

    /// Turn `Circle(x)`, `Empty`, `Shape.Circle(x)` or `Shape.Empty` into a variant. None when `e` is something else.
    fn variant(&mut self, e: &mut Expr, hint: Option<&Ty>) -> Option<Ty> {
        if self.enums.is_empty() {
            return None;
        }
        let of = |x: &Expr| match &x.k {
            EK::Var(q, _) if !self.is_local(q) && !self.consts.contains_key(q) => self.enames.get(q).cloned(),
            _ => None,
        };
        // where its values start among the arguments
        let (ty, n, nsp, skip) = match &e.k {
            EK::Field(x, n, sp, _) => (Some(of(x)?), n.clone(), *sp, None),
            EK::Call(n, sp, a, Callee::Method) => (Some(of(&a[0])?), n.clone(), *sp, Some(1)),
            EK::Var(n, _) if self.variants.contains_key(n) && !self.is_local(n) && !self.consts.contains_key(n) => (None, n.clone(), e.sp, None),
            EK::Call(n, sp, _, Callee::Unresolved) if !self.has_fn(n) => (None, n.clone(), *sp, Some(0)),
            _ => return None,
        };
        let mut args = vec![];
        let en = match ty {
            Some(Ty::Enum(i, _)) => i,
            _ => {
                let of = self.variants.get(&n)?;
                match hint {
                    Some(Ty::Enum(i, _)) if of.contains(i) => *i,
                    _ if skip.is_some() && BUILTINS.iter().any(|b| b.0 == n) => return None,
                    _ if of.len() == 1 => of[0],
                    _ => {
                        let all: Vec<String> = of.iter().map(|i| format!("{}.{}", self.enum_name(*i), split(&n).1)).collect();
                        self.err("FDG0005", nsp, format!("several enums have a variant `{n}`; write {}", all.join(" or ")));
                        return Some(Ty::Err);
                    }
                }
            }
        };
        if let (EK::Call(_, _, a, _), Some(k)) = (&mut e.k, skip) {
            args = a.split_off(k);
        }
        let n = split(&n).1; // `shapes.Circle`
        self.used_enum(en, e.sp);
        let Some(v) = self.enums[en].1.iter().position(|v| v.0 == n) else {
            self.no_variant(en, n, nsp);
            for a in &mut args {
                self.expr(a, None);
            }
            return Some(Ty::Err);
        };
        let tys = self.enums[en].1[v].1.clone();
        if tys.len() != args.len() || (skip.is_some() && tys.is_empty()) {
            let mut d = Diag::new("FDG0006", e.sp, format!("`{n}` has {} value(s), got {}; write {}", tys.len(), args.len(), self.show(en, v)));
            if tys.is_empty() && args.is_empty() {
                d = d.fix(nsp.e, e.sp.e, "");
            }
            self.errs.push(d);
        }
        for (k, a) in args.iter_mut().enumerate() {
            match tys.get(k) {
                Some(t) => self.want(a, t, &format!("value {} of `{n}`", k + 1)),
                None => self.expr(a, None),
            }
        }
        let ty = self.enames.of(self.homes.1[en], &self.enums[en].0).unwrap().clone();
        e.k = EK::Variant(en, v, args);
        Some(ty)
    }

    /// Check a match and return the type of its value, if it gives one.
    fn matching(&mut self, m: &mut Match, sp: Span, hint: Option<&Ty>, value: bool) -> Ty {
        self.expr(&mut m.on, None);
        let on = m.on.ty.clone();
        let known = on.is_integer() && !on.is_128() || matches!(on, Ty::Str | Ty::Bool | Ty::Enum(..));
        if !known && !has_err(&on) {
            self.err("FDG0006", m.on.sp, format!("`match` works on an enum, int, str or bool, found {}", self.name(&on)));
        }
        let mut seen: HashSet<Key> = HashSet::new();
        // the types of an interface are a closed set in 1.0 only: plugins (1.1) may add more (spec/interfaces.md)
        // (the dispatch functions that src/iface.rs makes bind `__self` and cover the types of this program)
        let made = m.arms.iter().any(|a| a.pats.iter().any(|p| matches!(&p.k, PK::Name(_, _, _, Some(b)) if b.iter().any(|x| x.0 == "__self"))));
        let open = !made && matches!(&on, Ty::Enum(i, 0) if self.ifs.list.iter().any(|f| f.en == Some(*i)));
        let total = match on {
            Ty::Enum(i, _) => self.enums[i].1.len(),
            Ty::Bool => 2,
            _ => usize::MAX,
        };
        // after a wrong pattern, a missing case is no news
        let (mut rest, mut sure) = (false, known);
        let mut out = hint.cloned();
        // `c ? [] : split(s, ",")`, `c ? 0.0 : x`: a value that needs a type takes that of a later arm
        let mut later = match &out {
            // the names of a pattern and of the lines before a value are not known yet
            None if m.arms.iter().all(|a| a.value.is_some()) => {
                let plain = |a: &&Arm| a.body.is_empty() && a.pats.iter().all(|p| matches!(p.k, PK::Lit(_) | PK::Rest | PK::Name(_, _, _, None)));
                match m.arms.first().filter(plain) {
                    Some(_) => self.later_type(m.arms.iter().filter(plain).filter_map(|a| a.value.as_ref())),
                    None => None,
                }
            }
            _ => None,
        };
        for a in m.arms.iter_mut() {
            self.scopes.push(vec![]);
            let many = a.pats.len() > 1;
            for p in &mut a.pats {
                if known && (rest || seen.len() == total && !(open && matches!(p.k, PK::Rest))) {
                    let d = Diag::new("FDG0008", p.sp, "this arm is never reached: the arms above match everything");
                    self.errs.push(if many || !matches!(p.k, PK::Rest) { d } else { d.fix(a.sp.s, a.sp.e, "") });
                    sure = false;
                }
                let n = self.errs.len();
                match self.pattern(p, &on, many, &mut a.binds) {
                    Some(k) => {
                        if !seen.insert(k.clone()) && sure {
                            self.err("FDG0008", p.sp, format!("`{}` is already matched above", self.text(p.sp)));
                        }
                        a.keys.push(k);
                    }
                    None if matches!(p.k, PK::Rest) => {
                        if many {
                            self.err("FDG0008", p.sp, "`_` already matches everything; write it alone");
                        }
                        rest = true;
                        a.rest = true;
                    }
                    None => {}
                }
                sure &= self.errs.len() == n;
            }
            if a.value.as_ref().is_some_and(|v| is_call(v, "fail")) && !self.has_fn("fail") {
                let v = a.value.take().unwrap();
                a.body.push(Stmt { sp: v.sp, k: SK::Expr(v) });
            }
            self.block(&mut a.body);
            if let Some(v) = &mut a.value {
                match out.clone().or_else(|| later.take()) {
                    Some(t) if hint.is_some() => self.want(v, &t, "the value of this arm"),
                    Some(t) => {
                        self.expr(v, Some(&t));
                        if t.widens(&v.ty) {
                            out = Some(v.ty.clone()); // and the arms above, below
                        } else {
                            self.same(v, &t, "the value of this arm");
                        }
                    }
                    None => self.expr(v, None),
                }
                if matches!(v.k, EK::Call(_, _, _, Callee::Builtin(B::Exit))) {
                    let v = a.value.take().unwrap();
                    a.body.push(Stmt { sp: v.sp, k: SK::Expr(v) });
                } else if v.ty == Ty::Void {
                    self.err("FDG0006", v.sp, "this call returns nothing, so it cannot be the value of an arm");
                } else if out.is_none() {
                    out = Some(v.ty.clone());
                }
            } else if value && !stops(&a.body, true) {
                self.err("FDG0008", a.sp, "this arm must be one expression, or end with `return`, `break`, `continue` or `exit`");
                sure = false;
            }
            self.scopes.pop();
        }
        if open && !rest {
            self.err("FDG0008", sp.to(m.on.sp), "a `match` on a value of an interface needs `_ => ...`: more types may implement it later");
        } else if sure && !rest && seen.len() < total {
            let missing: Vec<String> = match on {
                Ty::Enum(i, _) => (0..total).filter(|v| !seen.contains(&Key::Int(*v as i64))).map(|v| self.show(i, v)).collect(),
                Ty::Bool => [0, 1].iter().filter(|v| !seen.contains(&Key::Int(**v))).map(|v| (*v == 1).to_string()).collect(),
                _ => vec!["`_ => ...` for all other values".into()],
            };
            self.err("FDG0008", sp.to(m.on.sp), format!("this `match` does not cover: {}", missing.join(", ")));
        }

        for v in m.arms.iter_mut().filter_map(|a| a.value.as_mut()) {
            if let Some(t) = out.as_ref().filter(|t| v.ty.widens(t)) {
                self.widen(v, t);
            }
        }
        match out {
            Some(t) => t,
            None => {
                if value && !m.arms.is_empty() {
                    self.err("FDG0006", sp.to(m.on.sp), "no arm of this `match` gives a value");
                }
                Ty::Err
            }
        }
    }

    /// What the pattern accepts. None for `_` and after an error.
    fn pattern(&mut self, p: &mut Pat, on: &Ty, many: bool, binds: &mut Vec<(usize, usize)>) -> Option<Key> {
        let sp = p.sp;
        let (of, n, nsp, names) = match &mut p.k {
            PK::Rest => return None,
            PK::Lit(e) => {
                self.expr(e, Some(on));
                if e.ty.widens(on) {
                    self.widen(e, on);
                }
                if e.ty == *on {
                    return Some(match &e.k {
                        EK::Int(v) => Key::Int(*v as i64),
                        EK::Bool(v) => Key::Int(*v as i64),
                        EK::Str(s) => Key::Str(s.clone()),
                        _ => unreachable!(),
                    });
                }
                if !has_err(on) {
                    let d = if self.text(sp) == "?" {
                        // `c ? a : b` is a match on c with the pattern `true` at the `?`
                        Diag::new("FDG0006", sp, format!("the condition before `?` must be bool, found {}", self.name(on)))
                    } else {
                        Diag::new("FDG0006", sp, format!("the pattern must be {}, found {}", self.name(on), self.name(&e.ty)))
                    };
                    let d = match (on, &e.ty) {
                        (Ty::Int, Ty::Str) => self.as_char(d, e),
                        (Ty::Str, Ty::Int) if self.text(sp).starts_with('\'') => self.conv(d, e, &Ty::Str),
                        _ => d,
                    };
                    self.errs.push(d);
                }
                return None;
            }
            PK::Name(of, n, nsp, names) => (of, n, *nsp, names),
        };
        if n.starts_with('?') {
            // the arms of `if let`: name them after the type
            let ok = n == "?ok";
            let Some((_, w)) = self.wrap_of(on) else {
                if ok && !has_err(on) {
                    self.err("FDG0006", sp, format!("`if let` takes a T? or T!, which may be none or an error; this is {}", self.name(on)));
                }
                for (x, xsp) in names.iter().flatten().filter(|x| x.0 != "_") {
                    self.declare(x, *xsp, Ty::Err, false, None);
                }
                return None;
            };
            *n = match (ok, w.err.is_some()) {
                (true, false) => "some",
                (false, false) => "none",
                (true, true) => "ok",
                (false, true) => "err",
            }
            .into();
            if ok && w.val == Ty::Void {
                if names.iter().flatten().any(|x| x.0 != "_") {
                    self.err("FDG0006", sp, "this result has no value to name; write `if let _ = ...`");
                }
                *names = None;
            }
            if !ok && w.err.is_none() && names.is_some() {
                self.err("FDG0006", sp, format!("{} has no error to name, only none; write `else {{`", self.name(on)));
                *names = None;
            }
            if !ok && w.err.is_some() && names.is_none() {
                *names = Some(vec![("_".into(), sp)]);
            }
        }
        let Ty::Enum(en, _) = on else {
            for (x, xsp) in names.iter().flatten().filter(|x| x.0 != "_" && x.0 != "..") {
                self.declare(x, *xsp, Ty::Err, false, None);
            }
            if has_err(on) {
                return None;
            }
            let lit = match self.consts.get(n.as_str()) {
                Some(Some(c)) if of.is_none() && names.is_none() => {
                    let c = c.clone();
                    self.used(n, sp);
                    c
                }
                _ => {
                    let mut d = Diag::new("FDG0005", sp, format!("a pattern for {} is a literal, a constant or `_`, found `{}`", self.name(on), self.text(sp)));
                    if n == "default" && of.is_none() && names.is_none() {
                        d = Diag::new("FDG0003", sp, "the pattern for everything else is `_`").fix(sp.s, sp.e, "_");
                    }
                    self.errs.push(d);
                    return None;
                }
            };
            p.k = PK::Lit(Expr { sp, ..lit });
            return self.pattern(p, on, many, binds);
        };
        let en = *en;
        self.used_enum(en, sp);
        if let Some((q, qsp)) = of {
            match self.enames.get(q) {
                Some(t) if t == on => {}
                _ => {
                    let d = Diag::new("FDG0006", *qsp, format!("this value is of type {}, not `{q}`", self.enum_name(en)));
                    let same = *q == self.enums[en].0 && !self.enames.contains_key(q); // only the file is missing
                    self.errs.push(if same { d.fix(qsp.s, qsp.e, self.enum_name(en)) } else { d });
                    return None;
                }
            }
        } else if n.contains('.') && self.variants.get(n).is_some_and(|v| v.contains(&en)) {
            *n = split(n).1.into(); // `shapes.Circle`
        }
        let Some(v) = self.enums[en].1.iter().position(|v| v.0 == *n) else {
            if n == "default" {
                self.errs.push(Diag::new("FDG0003", sp, "the pattern for everything else is `_`").fix(sp.s, sp.e, "_"));
            } else {
                self.no_variant(en, n, nsp);
            }
            for (x, xsp) in names.iter().flatten().filter(|x| x.0 != "_" && x.0 != "..") {
                self.declare(x, *xsp, Ty::Err, false, None);
            }
            return None;
        };
        let tys = self.enums[en].1[v].1.clone();
        let blanks = format!("({})", vec!["_"; tys.len()].join(", "));
        match names {
            Some(ns) if ns.len() == 1 && ns[0].0 == ".." && !tys.is_empty() => {
                self.errs.push(Diag::new("FDG0003", ns[0].1, "write `_` for each value").fix(nsp.e, sp.e, blanks));
            }
            None if tys.is_empty() => {}
            None => self.errs.push(Diag::new("FDG0006", sp, format!("`{n}` has {} value(s); name them or write `_` for each", tys.len())).fix(nsp.e, nsp.e, blanks)),
            Some(ns) => {
                if ns.len() != tys.len() || tys.is_empty() {
                    let d = Diag::new("FDG0006", sp, format!("`{n}` has {} value(s), but the pattern has {}", tys.len(), ns.len()));
                    self.errs.push(if tys.is_empty() && ns.iter().all(|x| x.0 == "_" || x.0 == "..") { d.fix(nsp.e, sp.e, "") } else { d });
                }
                for (i, (x, xsp)) in ns.iter().enumerate().filter(|x| x.1 .0 != "_" && x.1 .0 != "..") {
                    if many {
                        self.err("FDG0002", *xsp, "alternatives with `|` cannot give names; write `_` or separate arms");
                    }
                    let t = tys.get(i).unwrap_or(&Ty::Err);
                    let id = self.declare(x, *xsp, t.val(), false, None);
                    self.ranges[id] = t.rg();
                    binds.push((i, id));
                }
            }
        }
        Some(Key::Int(v as i64))
    }

    fn want_assign(&mut self, l: &Expr, op: &mut Option<Op>, r: &mut Expr) {
        if let Some(o) = *op {
            // `x += v` of a struct or enum with operators: `x = x + v`
            if let Some(v) = self.compound(l, o, r) {
                *r = v;
                *op = None;
                let t = self.kept(l);
                return self.same(r, &t, "the assigned value");
            }
        }
        if let Some(op) = *op {
            let signs = self.text(r.sp);
            if (signs == "++" || signs == "--") && !l.ty.is_integer() && !l.ty.is_float() && l.ty != Ty::Err {
                // `x++`: its 1 has the place of the two signs
                self.err("FDG0006", r.sp, format!("`{signs}` works on numbers, not on {}", self.name(&l.ty)));
                r.ty = l.ty.clone();
                return;
            }
            if (signs == "++" || signs == "--") && l.ty.is_float() {
                r.k = EK::Float(1.0);
            }
            let ok = l.ty.is_integer() || l.ty.is_float() || l.ty == Ty::Err || (l.ty == Ty::Str && op == Op::Add);
            if let Ty::Param(..) = l.ty {
                if !matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                    self.err("FDG0006", l.sp, format!("this operator works on integers only, and {} may be another type", self.name(&l.ty)));
                } else {
                    let t = l.ty.clone();
                    self.need(&t, "num", "this operator", l.sp);
                }
            } else if !ok {
                self.err("FDG0006", l.sp, format!("this operator does not work on {}", self.name(&l.ty)));
            } else if l.ty.is_float() && matches!(op, Op::Rem | Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr) {
                self.err("FDG0006", l.sp, "this operator works only on integers");
            }
            self.expr(r, Some(&l.ty));
            if matches!(op, Op::Shl | Op::Shr) && l.ty.is_integer() && matches!(r.ty, Ty::Int | Ty::Long) {
                return; // any number of bits
            }
            if self.kept(l).small() && l.ty == Ty::Int && r.ty == Ty::Long {
                return; // computed as long, then checked like every stored value
            }
            return self.same(r, &l.ty, "the assigned value");
        }
        let t = self.kept(l);
        self.want(r, &t, "the assigned value");
    }

    /// How `l`, the left side of an assignment, is stored. Like `Prog::place`.
    fn kept(&self, l: &Expr) -> Ty {
        match &l.k {
            EK::Index(a, _) => match &a.ty {
                Ty::Arr(t) | Ty::Map(_, t) => (**t).clone(),
                _ => l.ty.clone(),
            },
            EK::Field(x, _, _, i) => match &x.ty {
                Ty::Struct(s) => self.structs[*s].1.get(*i).map_or(Ty::Err, |f| f.1.clone()),
                _ => l.ty.clone(),
            },
            _ => l.ty.clone(),
        }
    }

    fn expr(&mut self, e: &mut Expr, hint: Option<&Ty>) {
        e.ty = self.infer(e, hint);
        if !self.found.asked.is_empty() {
            self.tell(e);
        }
        e.rg = match &e.k {
            EK::Var(_, id) if e.ty != Ty::Err => self.ranges[*id],
            EK::Index(a, _) if a.ty == Ty::Str => Ty::U8.rg(),
            EK::Index(..) | EK::Field(..) if matches!(e.ty, Ty::Int | Ty::Long) => self.kept(e).rg(),
            _ => crate::wrap::range_in(&self.modes, e, range(e)),
        };
    }

    /// For src/shader/lower.rs: `e`, if it asked for the type of `e` and lanes can be computed with it.
    fn tell(&mut self, e: &Expr) {
        let g = match &e.ty {
            Ty::Int => G::V(S::I, 1),
            Ty::F32 => G::V(S::F, 1),
            Ty::Bool => G::V(S::B, 1),
            Ty::Struct(i) if crate::shader::is_value_name(&self.structs[*i].0) => G::builtin(&self.structs[*i].0).unwrap(),
            Ty::Struct(i) => match self.found.keys.get(&(self.homes.0[*i], self.structs[*i].0.clone())) {
                Some(k) => G::St(k.clone()),
                None => return,
            },
            _ => return,
        };
        // made by the lowering, with the place of one of its operands
        if matches!(&e.k, EK::Call(n, ..) if n.starts_with("shader_")) {
            return;
        }
        // not in an instance of a generic function: the same place may have other types in other instances
        if (self.tenv.is_empty() || !self.tps.is_empty()) && self.found.asked.contains(&(e.sp.s, e.sp.e)) {
            self.seen.push((e.sp, g));
        }
    }

    fn infer(&mut self, e: &mut Expr, hint: Option<&Ty>) -> Ty {
        // not computed in a wider type than without what is around it
        let alone = matches!(hint, Some(Ty::Long | Ty::I128 | Ty::U128)) && self.modes.bracket(e) && !is_literal(e);
        let hint = hint.filter(|_| !alone);
        let t = self.infer_inner(e, hint);
        // an operator of a user type: a call of its function
        if let Some((n, j)) = self.op_call.take() {
            let args = match &mut e.k {
                EK::Bin(_, l, r) | EK::Index(l, r) => vec![std::mem::replace(&mut **l, made(EK::Known, e.sp, Ty::Err)), std::mem::replace(&mut **r, made(EK::Known, e.sp, Ty::Err))],
                EK::Neg(x) | EK::Inv(x) => vec![std::mem::replace(&mut **x, made(EK::Known, e.sp, Ty::Err))],
                _ => unreachable!("operator call of {:?}", e.k),
            };
            e.k = EK::Call(n, e.sp, args, Callee::User(j));
        }
        t
    }
    fn infer_inner(&mut self, e: &mut Expr, hint: Option<&Ty>) -> Ty {
        let explicit = self.explicit(e);
        let sp = e.sp;
        let top = std::mem::take(&mut self.top);
        if matches!(&e.k, EK::Bin(Op::Eq | Op::Ne, l, r) if is_none(l) != is_none(r)) {
            return self.none_test(e);
        }
        if let EK::Call(n, nsp, a, callee @ (Callee::Unresolved | Callee::Method)) = &mut e.k {
            let method = matches!(callee, Callee::Method);
            let user = self.has_fn(n.as_str()) || !method && self.variants.contains_key(n.as_str());
            if method && matches!(n.as_str(), "heappush" | "heappop" | "heapify") && matches!(&a[0].k, EK::Var(m, _) if m == "heapq" && !self.is_local(m)) {
                // Python's heapq.heappush(h, x): a call of a module that is not there; see coll_habit
                a.remove(0);
                *n = format!("heapq.{n}");
                *callee = Callee::Unresolved;
            }
            match n.as_str() {
                "?" if !method => return self.question(e),
                "?end" if !method => {
                    self.stream_end = true;
                    let t = self.question(e);
                    self.stream_end = false;
                    return t;
                }
                "??" if !method => return self.otherwise(e, hint),
                crate::shader::lower::UNKNOWN => {
                    a.iter_mut().for_each(|x| self.expr(x, None));
                    return Ty::Err;
                }
                "fail" if !user => {
                    self.err("FDG0002", sp, "`fail(...)` is a statement: it returns the error from the function");
                    a.iter_mut().for_each(|x| self.expr(x, None));
                    return Ty::Err;
                }
                // Rust's Some(x) and Ok(x): the value alone becomes a `T?` or `T!`
                "Some" | "Ok" if !user && !method && a.len() == 1 => {
                    let x = a.pop().unwrap();
                    let d = Diag::new("FDG0003", sp, format!("write the value alone; it becomes a {} by itself", if n == "Some" { "T?" } else { "T!" }));
                    self.errs.push(d.fix(sp.s, sp.e, self.text(x.sp).to_string()));
                    *e = x;
                    self.top = top;
                    return self.infer(e, hint);
                }
                "unwrap" | "expect" if !user && method && a.len() <= 2 => {
                    let x = a.swap_remove(0);
                    let recv = self.text(x.sp).to_string();
                    let msg = "there is no unwrap: `x?` passes the error or none on, `if let v = x { ... } else { ... }` handles it, `x ?? default` replaces it";
                    let mut d = Diag::new("FDG0003", *nsp, msg);
                    e.k = EK::Call("?".into(), *nsp, vec![x], Callee::Unresolved);
                    let n = self.errs.len();
                    let t = self.question(e);
                    if self.errs.len() == n {
                        d = d.fix(sp.s, sp.e, format!("{recv}?"));
                    }
                    self.errs.push(d);
                    return t;
                }
                "unwrap_or" if !user && method && a.len() == 2 => {
                    let text = format!("{} ?? {}", self.text(a[0].sp), self.text(a[1].sp));
                    let text = if top { text } else { format!("({text})") };
                    self.errs.push(Diag::new("FDG0003", *nsp, "write `x ?? default`").fix(sp.s, sp.e, text));
                    let a = std::mem::take(a);
                    e.k = EK::Call("??".into(), *nsp, a, Callee::Unresolved);
                    return self.otherwise(e, hint);
                }
                _ => {}
            }
        }
        if let EK::Var(n, _) = &e.k {
            let known = self.is_local(n) || self.consts.contains_key(n) || self.variants.contains_key(n);
            if NONES.contains(&n.as_str()) && !known {
                if n != "none" {
                    self.errs.push(Diag::new("FDG0003", sp, "a missing value is written `none`").fix(sp.s, sp.e, "none"));
                }
                if let Some((en, Wrap { err: None, .. })) = hint.and_then(|h| self.wrap_of(h)) {
                    e.k = EK::Variant(en, 1, vec![]);
                    return hint.unwrap().clone();
                }
                let m = match hint {
                    Some(t) if self.wrap_of(t).is_some() => format!("`none` is a missing T?; here a {} is expected, whose error is given with fail(...)", self.name(t)),
                    Some(t) if !has_err(t) => format!("`none` is a missing T?; here a {} is expected; declare it as {}?", self.name(t), self.name(t)),
                    _ => "`none` needs a known type: let x: int? = none, or `return none` in a function that returns a T?".into(),
                };
                self.err("FDG0006", sp, m);
                return Ty::Err;
            }
        }
        if let EK::Var(n, _) = &e.k {
            if let Some(Some(c)) = self.consts.get(n) {
                if !self.scopes.iter().flatten().any(|l| l.name == *n) {
                    let (k, t) = (c.k.clone(), c.ty.clone());
                    self.used(n, sp);
                    e.k = k;
                    return t;
                }
            }
        }
        if let Some(t) = self.reflected(e) {
            return t;
        }
        if let Some(t) = self.configured(e) {
            return t;
        }
        if let EK::Var(n, _) = &e.k {
            if !self.is_local(n) && self.globals.contains_key(n) {
                let name = n.clone();
                if let Some(t) = self.global_ref(e, &name) {
                    self.used(&name, sp);
                    return t;
                }
            }
        }
        if let Some(t) = self.variant(e, hint) {
            return t;
        }
        if let Some(t) = self.any_items(e) {
            return t;
        }
        if let EK::Fmt(parts) = &mut e.k {
            let parts = std::mem::take(parts);
            return self.interpolate(e, parts);
        }
        if let Some(t) = self.call_value(e) {
            return t;
        }
        match &mut e.k {
            EK::Func(_) | EK::Widen(_) | EK::Generic(..) => unreachable!(),
            EK::Inv(x) => {
                self.expr(x, hint);
                if let Some(t) = self.user_un("~", x) {
                    return t;
                }
                if !x.ty.is_integer() && !has_err(&x.ty) {
                    self.err("FDG0006", sp, format!("`~` needs an integer, found {}", self.name(&x.ty)));
                    return Ty::Err;
                }
                x.ty.clone()
            }
            EK::Known | EK::Variant(..) | EK::Closure(..) | EK::Cap(..) | EK::CallFn(..) => e.ty.clone(),
            EK::Fmt(_) => unreachable!(), // see `interpolate`
            EK::Match(m) => self.matching(m, sp, hint, true),
            EK::Fun(..) => {
                if let Some(Ty::Fn(ps, r)) = hint {
                    return self.lambda(e, ps, Some(r));
                }
                let m = match hint {
                    None => "the parameter types of this function are not known here; write them in a type, as in let f: fn(int) -> int = x => x * 2".to_string(),
                    Some(t) => format!("this is a function, but {} is wanted here (a comparison is written `>=`)", self.name(t)),
                };
                self.err("FDG0006", sp, m);
                Ty::Err
            }
            EK::Huge(v) => {
                let v = *v;
                if hint != Some(&Ty::U128) {
                    self.err("FDG0001", sp, "only a u128 holds this number: let x: u128 = ..., or u128(...)");
                    return Ty::Err;
                }
                e.k = EK::Int(v as i128);
                Ty::U128
            }
            EK::Int(v) => {
                let v = *v;
                let fits = |t: &Ty| match t {
                    Ty::Int => v == v as i32 as i128,
                    Ty::Long => v == v as i64 as i128,
                    Ty::U64 => v == v as u64 as i128,
                    Ty::U128 => v >= 0,
                    _ => true,
                };
                match hint {
                    Some(t @ (Ty::Long | Ty::U64 | Ty::I128 | Ty::U128)) if fits(t) => t.clone(),
                    Some(t) if t.unsigned() && v < 0 => {
                        self.err("FDG0006", sp, format!("{v} does not fit in {}, which holds no negative numbers", self.name(t)));
                        Ty::Err
                    }
                    _ if fits(&Ty::Int) => Ty::Int,
                    _ if fits(&Ty::Long) => Ty::Long,
                    _ => {
                        let m = if fits(&Ty::U64) { "this number is too large for long; only a u64 holds it: let x: u64 = ..., or u64(...)" } else { "this number is too large for long and u64; i128 and u128 hold it: let x: i128 = ..., or i128(...)" };
                        self.err("FDG0001", sp, m);
                        Ty::Err
                    }
                }
            }
            EK::Float(_) if hint == Some(&Ty::F32) => {
                self.to_f32(e);
                Ty::F32
            }
            EK::Float(_) => Ty::Float,
            EK::Bool(_) => Ty::Bool,
            EK::Str(_) => {
                self.plain(sp);
                Ty::Str
            }
            EK::Var(n, id) => {
                if let Some(l) = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n) {
                    *id = l.id;
                    return self.locals[l.id].clone();
                }
                let near = match n.as_str() {
                    "True" => Some("true".to_string()),
                    "False" => Some("false".into()),
                    _ => nearest(n, self.scopes.iter().flatten().map(|l| l.name.as_str()).chain(self.consts.iter().filter(|c| c.1.is_some()).map(|c| c.0.as_str())).chain(self.variants.keys().map(|v| v.as_str()))),
                };
                if let (Some((i, ps, ret)), None | Some(Ty::Fn(..))) = (self.funcs.get(n.as_str()).cloned(), hint) {
                    self.used(n, sp);
                    let name = n.clone();
                    return self.named(e, &name, i, &ps, &ret);
                }
                if self.gfuncs.contains_key(n.as_str()) {
                    let (ps, r) = match hint {
                        Some(Ty::Fn(ps, r)) => (ps.clone(), Some((**r).clone())),
                        _ => (vec![Ty::Err; 99], None),
                    };
                    let name = n.clone();
                    let (i, ps, ret) = self.generic_value(&name, sp, &ps, r.as_ref()).unwrap();
                    if i == usize::MAX {
                        return Ty::Err;
                    }
                    return self.named(e, &name, i, &ps, &ret);
                }
                if n == "args" && !self.funcs.contains_key("args") {
                    // the arguments of the program are a value too: args[0] is args()[0] (spec/short.md)
                    e.k = EK::Call("args".into(), sp, vec![], Callee::Unresolved);
                    return self.infer_inner(e, hint);
                }
                let mut d = Diag::new("FDG0005", sp, format!("unknown name `{n}`"));
                if self.funcs.contains_key(n) {
                    d.msg = format!("`{n}` is a function; call it with ( )");
                } else if self.is_file(n) {
                    d.msg = format!("`{n}` is a file; write `{n}.` and the name of an item");
                } else if self.consts.contains_key(n) {
                    d.msg = format!("constant `{n}` is not defined yet here; move it above this one");
                    if n.contains('.') {
                        d.msg = format!("the value of `{n}` needs this constant, so this one cannot need `{n}`");
                    }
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
                if let Some(t) = self.user_un("-", x) {
                    return t;
                }
                if let Ty::Param(..) = x.ty {
                    return if self.need(&x.ty, "num", "`-`", sp) { x.ty.clone() } else { Ty::Err };
                }
                if !x.ty.is_integer() && !matches!(x.ty, Ty::Float | Ty::F32 | Ty::Err) {
                    self.err("FDG0006", sp, format!("`-` needs a number, found {}", self.name(&x.ty)));
                    return Ty::Err;
                }
                x.ty.clone()
            }
            EK::Not(x) => {
                self.want(x, &Ty::Bool, "the value after `!`");
                Ty::Bool
            }
            EK::Bin(op, l, r) => self.bin(*op, l, r, sp, hint),
            EK::Index(a, i) => {
                self.has |= has::INDEX;
                self.expr(a, None);
                if let Some(t) = self.user_index(a, i) {
                    return t;
                }
                if let Ty::Map(k, v) = a.ty.clone() {
                    self.want(i, &k, "the map key");
                    return v.val();
                }
                self.index(i);
                match &a.ty {
                    Ty::Arr(t) => t.val(),
                    Ty::Str => Ty::Int,
                    Ty::Err => Ty::Err,
                    t => {
                        self.err("FDG0006", a.sp, format!("only arrays, maps and strings can be indexed, found {}", self.name(t)));
                        Ty::Err
                    }
                }
            }
            EK::Field(x, _, _, idx) if matches!(x.k, EK::Call(_, _, _, Callee::Builtin(B::Globals))) => self.gtys[*idx].0.clone(),
            EK::Field(x, n, nsp, idx) => {
                self.expr(x, None);
                match x.ty.clone() {
                    Ty::Struct(s) => {
                        if let Some(i) = self.structs[s].1.iter().position(|f| f.0 == *n) {
                            *idx = i;
                            if self.own_field(s, i, *nsp) {
                                return Ty::Err;
                            }
                            let ty = self.structs[s].1[i].1.val();
                            return ty;
                        }
                        let fs: Vec<&str> = self.structs[s].1.iter().map(|f| f.0.as_str()).collect();
                        let mut d = Diag::new("FDG0005", *nsp, format!("{} has no field `{n}`; fields: {}", self.name(&x.ty), fs.join(", ")));
                        if let Some(x) = nearest(n, fs.into_iter()).filter(|x| misspelt(n, x)) {
                            d = d.fix(nsp.s, nsp.e, x);
                        }
                        // q.err of a stream that has the function err(q)
                        if let Some(call) = self.field_call(s, n) {
                            let call = format!("{call}({})", self.text(x.sp));
                            d.msg = format!("{}.{n} is now {call}", self.text(x.sp));
                            d = d.fix(sp.s, sp.e, call);
                        }
                        self.errs.push(d);
                    }
                    Ty::Err => {}
                    t => {
                        if self.wrap_of(&t).is_some() && self.unwrapped_again(x) {
                            return Ty::Err;
                        }
                        let mut d = Diag::new("FDG0005", *nsp, format!("{} has no fields{}", self.name(&t), self.advice(&t)));
                        if matches!(n.as_str(), "len" | "length" | "size") && matches!(t, Ty::Arr(_) | Ty::Map(..) | Ty::Str) {
                            d.msg = "use len(value)".into();
                            d = d.fix(sp.s, sp.e, format!("len({})", self.text(x.sp)));
                        }
                        // Ruby's s.upcase and n.to_s, Swift's xs.count, C#'s s.Length: properties of other languages
                        let to = match (n.as_str(), &t) {
                            ("count" | "Count" | "Length", Ty::Arr(_) | Ty::Map(..) | Ty::Str) => Some("len"),
                            ("to_i", Ty::Str | Ty::Float) => Some("int"),
                            ("to_f", Ty::Str | Ty::Int | Ty::Long) => Some("f64"),
                            ("to_s", _) => Some("str"),
                            (_, Ty::Str) => alias(n).filter(|a| matches!(*a, "upper" | "lower" | "trim")),
                            _ => None,
                        };
                        if let Some(to) = to {
                            d.code = "FDG0003";
                            d.msg = format!("there are no methods or properties: {to}(value)");
                            d = d.fix(sp.s, sp.e, format!("{to}({})", self.text(x.sp)));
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
                let given = el.is_some();
                if !given {
                    el = self.later_type(v.iter());
                }
                for x in v.iter_mut() {
                    match &el {
                        Some(t) if given => self.want(x, &t.clone(), "an array item"),
                        Some(t) => {
                            let t = t.clone();
                            self.expr(x, Some(&t));
                            if t.widens(&x.ty) {
                                el = Some(x.ty.clone());
                            } else {
                                self.same(x, &t, "an array item");
                            }
                        }
                        None => {
                            self.expr(x, None);
                            if x.ty == Ty::Void {
                                self.err("FDG0006", x.sp, "this call returns nothing");
                                x.ty = Ty::Err;
                            }
                            el = Some(x.ty.clone());
                        }
                    }
                }
                for x in v.iter_mut() {
                    if let Some(t) = el.as_ref().filter(|t| x.ty.widens(t)) {
                        self.widen(x, t);
                    }
                }
                match el {
                    Some(t) => Ty::Arr(Box::new(t)),
                    None => {
                        self.err("FDG0006", sp, "an empty array needs a type: var items: [int] = []");
                        Ty::Err
                    }
                }
            }
            EK::Map(v) => {
                let mut kt = match hint {
                    Some(Ty::Map(k, v)) => Some(((**k).clone(), (**v).clone())),
                    _ => None,
                };
                let given = kt.is_some();
                let later = if given { None } else { self.later_type(v.iter().map(|x| &x.1)) };
                for (k, x) in v.iter_mut() {
                    if let Some((kt, vt)) = &mut kt {
                        for (x, t, what) in [(k, kt, "a map key"), (x, vt, "a map value")] {
                            self.expr(x, Some(&t.val()));
                            if !given && t.widens(&x.ty) {
                                *t = x.ty.clone();
                            } else {
                                self.same(x, t, what);
                            }
                        }
                        continue;
                    }
                    self.expr(k, None);
                    self.expr(x, later.as_ref());
                    if x.ty == Ty::Void {
                        self.err("FDG0006", x.sp, "this call returns nothing");
                        x.ty = Ty::Err;
                    } else if let Some(t) = &later {
                        self.same(x, t, "a map value");
                    }
                    kt = Some((self.map_key(k.ty.clone(), k.sp), x.ty.clone()));
                }
                for (k, x) in v.iter_mut() {
                    if let Some((kt, vt)) = &kt {
                        for (x, t) in [(k, kt), (x, vt)] {
                            if x.ty.widens(t) {
                                self.widen(x, t);
                            }
                        }
                    }
                }
                match kt {
                    Some((k, v)) => Ty::Map(Box::new(k), Box::new(v)),
                    None => {
                        self.err("FDG0006", sp, "an empty map needs a type: let counts: {str: int} = {}");
                        Ty::Err
                    }
                }
            }
            EK::Struct(n, inits) => {
                let mut done = vec![false; inits.len()];
                let generic = self.gstructs.get(n.as_str()).copied();
                let si = match generic {
                    Some(t) => {
                        let n = n.clone();
                        match self.generic_literal(t, &n, sp, inits, explicit, hint, &mut done) {
                            Ty::Struct(si) => Some(si),
                            _ => {
                                for (i, _) in inits.iter_mut().zip(&done).filter(|x| !*x.1) {
                                    self.expr(&mut i.val, None);
                                }
                                return Ty::Err;
                            }
                        }
                    }
                    None => self.snames.get(n.as_str()).copied(),
                };
                let Some(si) = si else {
                    let mut d = Diag::new("FDG0005", sp, format!("unknown struct `{n}`"));
                    if self.variants.contains_key(n) {
                        d.msg = format!("`{n}` is a variant; its values have no names: {n}(...)");
                    } else if let Some(x) = nearest(n, self.snames.keys().map(|s| s.as_str())) {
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
                self.used(n, sp);
                let fields = self.structs[si].1.clone();
                let mut seen = vec![false; fields.len()];
                let mut typo = false;
                for (x, i) in inits.iter_mut().enumerate() {
                    match fields.iter().position(|f| f.0 == i.name) {
                        Some(k) => {
                            i.idx = k;
                            self.own_field(si, k, i.sp);
                            if std::mem::replace(&mut seen[k], true) {
                                self.err("FDG0004", i.sp, format!("field `{}` is set twice", i.name));
                            }
                            if done[x] {
                                self.same(&mut i.val, &fields[k].1, &format!("field `{}`", i.name));
                            } else {
                                self.want(&mut i.val, &fields[k].1, &format!("field `{}`", i.name));
                            }
                        }
                        None => {
                            typo = true;
                            self.no_field(n, i, fields.iter().map(|f| f.0.as_str()));
                            self.expr(&mut i.val, None);
                        }
                    }
                }
                let miss: Vec<String> = fields.iter().zip(&seen).filter(|x| !x.1).map(|x| format!("{}: {}", x.0 .0, self.name(&x.0 .1))).collect();
                if !miss.is_empty() && !typo {
                    self.err("FDG0006", sp, format!("missing fields in {n}: {}", miss.join(", ")));
                }
                Ty::Struct(si)
            }
            EK::Call(n, nsp, args, callee) => {
                if matches!(callee, Callee::Method) {
                    return self.method(n, *nsp, args, sp, hint);
                }
                // made by src/contracts.rs
                if n == "?contract" {
                    self.has |= has::CONTRACT;
                    *callee = Callee::Builtin(B::Contract);
                    let mut a = std::mem::take(args);
                    let mut at = a.remove(1);
                    self.want(&mut at, &Ty::Long, "the line");
                    let m = self.contract_text(a, sp);
                    *args = vec![m, at];
                    return Ty::Void;
                }
                if n == "?contract_msg" {
                    // the message alone, for the readers of json and config
                    *callee = Callee::Builtin(B::Str);
                    *n = "str".into();
                    let m = self.contract_text(std::mem::take(args), sp);
                    *args = vec![m];
                    return Ty::Str;
                }
                if n == "?call_line" {
                    *callee = Callee::Builtin(B::CallLine);
                    return Ty::Long;
                }
                if matches!(callee, Callee::Unresolved) {
                    match self.coll_habit(n, args, sp) {
                        Some(Some(to)) => *n = to,
                        Some(None) => {
                            args.iter_mut().for_each(|a| self.expr(a, None));
                            return Ty::Err;
                        }
                        None => {}
                    }
                }
                if let Some((i, m)) = n.split_once("::") {
                    // a function that dispatches names its interface (src/iface.rs)
                    if let Some(i) = iface::find(self.files, &self.ifs.list, self.at, i) {
                        *n = m.to_string();
                        let (n, nsp) = (n.clone(), *nsp);
                        return self.iface_call(&[i], &n, nsp, args, callee, sp, hint);
                    }
                }
                if matches!(callee, Callee::Unresolved) {
                    if let Some(is) = self.imethods.get(n.as_str()).cloned().filter(|is| !self.keeps_builtin(is, n, args)) {
                        let (n, nsp) = (n.clone(), *nsp);
                        return self.iface_call(&is, &n, nsp, args, callee, sp, hint);
                    }
                }
                if matches!(callee, Callee::Unresolved) && !n.contains('.') && !args.is_empty() {
                    if let Some(f) = self.dispatch(n, &args[0]) {
                        *n = f;
                    }
                }
                // `simd.f64x4(x)`: a constructor of a module given one value for every lane is `f64x4_splat`
                if matches!(callee, Callee::Unresolved) && n.contains('.') && args.len() == 1 {
                    let one = format!("{n}_splat");
                    if self.funcs.get(n.as_str()).is_some_and(|f| f.1.len() > 1) && self.funcs.get(one.as_str()).is_some() {
                        *n = one;
                    }
                }
                if let Some(t) = self.derived(n, args, callee, sp) {
                    return t;
                }
                if let Callee::Builtin(b) = *callee {
                    return self.builtin(b, n, *nsp, args, hint); // written another way, such as a[i..j]
                }
                if let Some(m) = n.strip_suffix('!') {
                    let m = m.to_string();
                    return self.formats(&m, sp, args);
                }
                if let Some(&t) = self.gfuncs.get(n.as_str()).filter(|_| !matches!(callee, Callee::Plain)) {
                    let (n, nsp) = (n.clone(), *nsp);
                    let (i, ty) = self.generic_call(t, &n, nsp, args, explicit, sp, hint);
                    if let Some(i) = i {
                        *callee = Callee::User(i);
                    }
                    if self.gtakes.contains(&t) {
                        line_arg(args, sp);
                    }
                    return ty;
                }
                if let Some((i, ps, ret)) = self.funcs.get(n.as_str()).cloned() {
                    // math.sin(x) of an f32 is math.sinf(x): an extern of f64 with an f32 sibling
                    if ret == Ty::Float && !ps.is_empty() && ps.iter().all(|t| *t == Ty::Float) && self.libm.contains(&i) {
                        let f = format!("{n}f");
                        if let Some((j, qs, r)) = self.funcs.get(f.as_str()).cloned() {
                            if r == Ty::F32 && qs.len() == ps.len() && self.libm.contains(&j) && self.f32_args(args) {
                                *n = f.into();
                                return self.infer(e, hint);
                            }
                        }
                    }
                    *callee = Callee::User(i);
                    self.used(n, *nsp);
                    if ps.len() != args.len() {
                        let sig: Vec<String> = ps.iter().map(|t| self.name(t)).collect();
                        self.err("FDG0006", sp, format!("{n}({}) takes {} argument(s), got {}", sig.join(", "), ps.len(), args.len()));
                    }
                    let before = self.errs.len();
                    for (k, a) in args.iter_mut().enumerate() {
                        match ps.get(k) {
                            Some(t) if n == "shader_u32" => self.want(a, t, "the value of a u32"), // src/shader/lower.rs `keep_u32`
                            Some(t) => self.want(a, t, &format!("argument {} of `{n}`", k + 1)),
                            None => self.expr(a, None),
                        }
                    }
                    self.one_args_error(before, n, &ps, args);
                    if self.takes.contains(&i) {
                        line_arg(args, sp);
                    }
                    if self.regex.contains(&i) {
                        if let Some(Expr { k: EK::Str(pat), sp: psp, .. }) = args.first() {
                            if let Some(e) = regex_error(pat) {
                                self.err("FDG0010", *psp, format!("not a valid pattern: {e}"));
                            }
                        }
                    }
                    return ret;
                }
                let argc = args.len();
                if let Some(t) = self.conc_call(n, args, callee, e.sp, hint) {
                    return t;
                }
                // not looked up again: a name of the program's own, such as `fn max`, is another function
                if let Some(b) = self.math_builtin(n) {
                    *n = b.to_string().into();
                }
                if let Some(&(_, b, cnt)) = BUILTINS.iter().find(|b| b.0 == n) {
                    *callee = Callee::Builtin(b);
                    let other = match b {
                        B::Min | B::Max => 1,
                        B::Sum => 2,
                        _ => cnt,
                    };
                    if b == B::Print && argc >= 2 {
                        // print(a, b) is print($"{a} {b}"), as in Python (spec/short.md)
                        let mut parts = vec![];
                        for (i, a) in std::mem::take(args).into_iter().enumerate() {
                            let at = Span { e: a.sp.s, ..a.sp };
                            parts.push(crate::parser::ex(EK::Str(if i == 0 { String::new() } else { " ".into() }), at));
                            parts.push(a);
                        }
                        let end = Span { s: e.sp.e, ..e.sp };
                        parts.push(crate::parser::ex(EK::Str(String::new()), end));
                        args.push(crate::parser::ex(EK::Fmt(parts), e.sp));
                        return self.infer_inner(e, hint);
                    }
                    if cnt != argc && other != argc {
                        for a in args.iter_mut() {
                            self.expr(a, None);
                        }
                        let many = if other == cnt { cnt.to_string() } else { "1 or 2".into() };
                        let mut d = Diag::new("FDG0006", sp, format!("`{n}` takes {many} argument(s), got {argc}"));
                        if b == B::Range && argc == 1 && matches!(args[0].ty, Ty::Int | Ty::Long) {
                            d = d.fix(args[0].sp.s, args[0].sp.s, "0, ");
                        }
                        if b == B::Count && argc == 1 {
                            d = Diag { code: "FDG0003", ..d }.fix(sp.s, sp.e, format!("len({})", self.text(args[0].sp)));
                        }
                        if b == B::Print && argc != 1 {
                            // Python's print(a, b) and print()
                            let list: Vec<String> = args.iter().map(|a| self.text(a.sp).to_string()).collect();
                            let text = format!("print({})", spaced(&list));
                            d = Diag { code: "FDG0003", ..d }.fix(sp.s, sp.e, text);
                        }
                        self.errs.push(d);
                        return Ty::Err;
                    }
                    if b == B::Snap {
                        return self.snap(args, sp);
                    }
                    let ty = self.builtin(b, n, *nsp, args, hint);
                    if b == B::Abs && matches!(ty, Ty::U64 | Ty::U128) {
                        // never negative: the number itself, so no backend has an `abs` of these
                        *e = args.pop().unwrap();
                        return ty;
                    }
                    if let Some((b, item)) = self.fold.take() {
                        let n = n.to_string();
                        let a = std::mem::take(args);
                        return self.fold(e, b, &n, item, a);
                    }
                    if let (B::Sum | B::Len, [Expr { k: EK::Call(_, _, inner, Callee::Builtin(b2)), .. }]) = (b, &mut args[..]) {
                        // without the array in between: sum(map(a, f)) is sum(a, f), and len(filter(a, f)) is count(a, f)
                        // (a call with the wrong number of arguments is reported and left alone)
                        if ((b, *b2) == (B::Sum, B::Map) || (b, *b2) == (B::Len, B::Filter)) && inner.len() == 2 {
                            *callee = Callee::Builtin(if b == B::Len { B::Count } else { b });
                            *args = std::mem::take(inner);
                            if let (Ty::Long, EK::Fun(_, body)) = (&ty, &mut args[1].k) {
                                if body.ty == Ty::Int {
                                    self.widen(body, &ty);
                                }
                            }
                        }
                    }
                    return ty;
                }
                for a in args.iter_mut() {
                    self.expr(a, None);
                }
                if let Some((to, order)) = php_call(n, argc) {
                    // PHP's explode(",", s), Lua's tostring(n): a built-in with its arguments in another order
                    let list: Vec<&str> = order.iter().map(|&k| self.text(args[k].sp)).collect();
                    let msg = format!("this is the built-in {to}(...)");
                    self.errs.push(Diag::new("FDG0003", *nsp, msg).fix(sp.s, sp.e, format!("{to}({})", list.join(", "))));
                    return Ty::Err;
                }
                if matches!(n.as_str(), "printf" | "sprintf") && matches!(args.first().map(|a| &a.k), Some(EK::Str(_))) {
                    let to = n.clone();
                    return self.printf(&to, *nsp, sp, std::mem::take(args));
                }
                let mut sure = true;
                let near = match alias(n) {
                    Some(x) => Some(x.to_string()),
                    None => {
                        // `hash` is not a misspelt `has`, nor `set` a misspelt `get`
                        let close = |b: &&(&str, B, usize)| b.2 == argc && (!matches!(b.1, B::Abs | B::Min | B::Max | B::Has | B::Get | B::Map | B::Any | B::All | B::Sum) || b.0.eq_ignore_ascii_case(n));
                        // a function of vectors has no name here in the first round (`Found`): one search for all its calls
                        let x = match self.near.get(&(n.clone(), argc)) {
                            Some(x) => x.clone(),
                            None => {
                                let x = nearest(n, self.funcs.keys().chain(self.variants.keys()).map(|s| s.as_str()).chain(BUILTINS.iter().filter(close).map(|b| b.0)));
                                self.near.insert((n.clone(), argc), x.clone());
                                x
                            }
                        };
                        sure = x.as_ref().is_some_and(|x| misspelt(n, x) || x.eq_ignore_ascii_case(n));
                        x
                    }
                };
                if let Some(&si) = self.snames.get(n.as_str()) {
                    // Point(1.0, 2.0) or new Point(1.0, 2.0): a constructor of another language
                    let fs: Vec<String> = self.structs[si].1.iter().map(|f| f.0.clone()).collect();
                    let mut d = Diag::new("FDG0003", sp, format!("a struct is made as {n} {{ {} }}", fs.iter().map(|f| format!("{f}: ...")).collect::<Vec<_>>().join(", ")));
                    if fs.len() == argc && argc > 0 {
                        let vals: Vec<String> = fs.iter().zip(args.iter()).map(|(f, a)| format!("{f}: {}", self.text(a.sp))).collect();
                        d = d.fix(sp.s, sp.e, format!("{n} {{ {} }}", vals.join(", ")));
                    }
                    self.errs.push(d);
                    return Ty::Struct(si);
                }
                let mut d = Diag::new("FDG0005", *nsp, format!("unknown function `{n}`"));
                if n == "Err" {
                    d.msg = "an error is returned with `fail(...)`".into();
                }
                if is_type(n) {
                    d.msg += "; storing an int checks its range; `x & 255` keeps the low 8 bits";
                }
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

    /// The type arguments written for a call or struct literal, `first[int](a)`; `e` becomes the call itself.
    fn explicit(&mut self, e: &mut Expr) -> Option<Vec<TyEx>> {
        if !matches!(e.k, EK::Generic(..)) {
            return None;
        }
        let EK::Generic(targs, inner) = std::mem::replace(&mut e.k, EK::Known) else { unreachable!() };
        let paren = e.paren;
        *e = *inner;
        e.paren = paren;
        let (generic, n, nsp) = match &e.k {
            EK::Call(n, nsp, ..) => (self.gfuncs.contains_key(n) && !self.is_local(n), n.clone(), *nsp),
            EK::Struct(n, _) => (self.gstructs.contains_key(n), n.clone(), Span { e: e.sp.s + n.len(), ..e.sp }),
            _ => unreachable!(),
        };
        if generic {
            return Some(targs);
        }
        let mut d = Diag::new("FDG0016", nsp, format!("`{n}` has no type parameters; leave out the [ ]"));
        // the `[` ... `]` after the name
        let mut open = 0;
        if let Some(end) = self.src[nsp.e..].char_indices().find(|(_, c)| {
            open += match c { '[' => 1, ']' => -1, _ => 0 };
            open == 0
        }) {
            d = d.fix(nsp.e, nsp.e + end.0 + 1, "");
        }
        if self.has_fn(&n) || self.snames.contains_key(&n) {
            self.errs.push(d);
        }
        None
    }
    /// A local variable that the program cannot name.
    fn hidden(&mut self, ty: Ty) -> usize {
        self.ranges.push(ty.rg());
        self.locals.push(ty);
        self.locals.len() - 1
    }
    fn var(&self, id: usize, sp: Span) -> Expr {
        Expr { rg: self.ranges[id], ..made(EK::Var("?".into(), id), sp, self.locals[id].clone()) }
    }
    /// The text of an error for FDG1018: a str as it is, the name of a variant, or "none".
    fn message(&mut self, x: Option<Expr>, sp: Span) -> Expr {
        let Some(x) = x else { return made(EK::Str("none".into()), sp, Ty::Str) };
        match x.ty {
            Ty::Enum(i, 0) => {
                let arms = (0..self.enums[i].1.len()).map(|v| made_arm(v, vec![], vec![], Some(made(EK::Str(self.enums[i].1[v].0.clone()), sp, Ty::Str)), sp)).collect();
                made(EK::Match(Box::new(Match { on: x, arms })), sp, Ty::Str)
            }
            Ty::Enum(..) => made(EK::Call("str".into(), sp, vec![x], Callee::Builtin(B::Str)), sp, Ty::Str),
            _ => x,
        }
    }
    /// `x?`: the value of a `T?` or `T!`, or else the function returns its none or error. Becomes a match.
    fn question(&mut self, e: &mut Expr) -> Ty {
        let EK::Call(_, qsp, a, _) = &mut e.k else { unreachable!() };
        let qsp = *qsp;
        let mut x = a.pop().unwrap();
        self.expr(&mut x, None);
        if has_err(&x.ty) {
            return Ty::Err;
        }
        let Some((en, w)) = self.wrap_of(&x.ty) else {
            self.err("FDG0006", qsp, format!("`?` takes a T! or T?, which may be an error or none; this is {}", self.name(&x.ty)));
            return Ty::Err;
        };
        if self.funs > 0 {
            if self.stream_end {
                // no `?` of the program: the end of a loop over a stream (src/check/stream.rs)
                self.err("FDG0006", qsp, "a stream may end with an error, which an inline function cannot return; read the stream in a function of its own that returns a T!, and call that");
            } else {
                self.err("FDG0006", qsp, "`?` cannot return from an inline function; use `x ?? default`, or a loop");
            }
            return w.val;
        }
        let ret = self.ret.clone();
        let err = w.err.clone().map(|t| self.hidden(t));
        let what = match &w.err {
            None => "none".to_string(),
            Some(t) => format!("error, a {},", self.name(t)),
        };
        let leave = match self.wrap_of(&ret) {
            Some((r, rw)) if rw.err == w.err => {
                let vs = err.map(|id| vec![self.var(id, qsp)]).unwrap_or_default();
                SK::Return(Some(made(EK::Variant(r, 1, vs), qsp, ret.clone())))
            }
            // the error of a `T!E` becomes the text of a `T!`: the name of its variant
            Some((r, Wrap { err: Some(Ty::Str), .. })) if w.err.is_some() => {
                let m = err.map(|id| self.var(id, qsp));
                let m = self.message(m, qsp);
                SK::Return(Some(made(EK::Variant(r, 1, vec![m]), qsp, ret.clone())))
            }
            _ if self.in_main || self.stream_end => {
                let m = err.map(|id| self.var(id, qsp));
                let m = self.message(m, qsp);
                SK::Expr(made(EK::Call("?".into(), qsp, vec![m], Callee::Builtin(B::Unhandled)), qsp, Ty::Void))
            }
            r => {
                let m = match r {
                    Some(_) => format!("`?` returns the {what} from this function, but the function returns {}; handle it here with `if let x = value {{ ... }} else {{ ... }}` or `??`", self.name(&ret)),
                    None => format!("`?` returns the {what} from this function, so it must return a T! or T?, not {}; or handle it here with `if let x = value {{ ... }} else {{ ... }}` or `??`", self.name(&ret)),
                };
                self.err("FDG0006", qsp, m);
                return w.val;
            }
        };
        let ok = (w.val != Ty::Void).then(|| self.hidden(w.val.clone()));
        let arms = vec![
            made_arm(0, ok.map(|id| vec![(0, id)]).unwrap_or_default(), vec![], ok.map(|id| self.var(id, qsp)), qsp),
            made_arm(1, err.map(|id| vec![(0, id)]).unwrap_or_default(), vec![Stmt { k: leave, sp: qsp }], None, qsp),
        ];
        let _ = en;
        e.k = EK::Match(Box::new(Match { on: x, arms }));
        w.val
    }
    /// `x ?? y`: the value of a `T?` or `T!`, or else y. Becomes a match.
    fn otherwise(&mut self, e: &mut Expr, hint: Option<&Ty>) -> Ty {
        let EK::Call(_, osp, a, _) = &mut e.k else { unreachable!() };
        let osp = *osp;
        let (mut y, mut x) = (a.pop().unwrap(), a.pop().unwrap());
        self.expr(&mut x, None);
        let Some((_, w)) = self.wrap_of(&x.ty).filter(|w| w.1.val != Ty::Void) else {
            if !has_err(&x.ty) {
                let m = match self.wrap_of(&x.ty) {
                    Some(_) => "this result has no value, so `??` cannot replace it".to_string(),
                    None => format!("`??` gives the value on its left, or the right side when that is none or an error; the left side must be a T? or T!, found {}", self.name(&x.ty)),
                };
                self.err("FDG0006", osp, m);
            }
            self.expr(&mut y, hint);
            return Ty::Err;
        };
        self.want(&mut y, &w.val, "the value after `??`");
        let id = self.hidden(w.val.clone());
        let arms = vec![made_arm(0, vec![(0, id)], vec![], Some(self.var(id, osp)), osp), made_arm(1, vec![], vec![], Some(y), osp)];
        e.k = EK::Match(Box::new(Match { on: x, arms }));
        w.val
    }
    /// `x == none`, `x != none`, `none == x`: a match on the T? x.
    fn none_test(&mut self, e: &mut Expr) -> Ty {
        let sp = e.sp;
        let EK::Bin(op, l, r) = &mut e.k else { unreachable!() };
        let eq = *op == Op::Eq;
        let x = if is_none(l) { r } else { l };
        let mut x = std::mem::replace(&mut **x, made(EK::Known, sp, Ty::Err));
        self.expr(&mut x, None);
        if self.wrap_of(&x.ty).is_none_or(|w| w.1.err.is_some()) {
            if !has_err(&x.ty) {
                self.err("FDG0006", sp, format!("only a T? can be none, found {}; compare a T! with `if let v = x {{ ... }} else e {{ ... }}`", self.name(&x.ty)));
            }
            return Ty::Err;
        }
        let lit = |b: bool| Some(made(EK::Bool(b), sp, Ty::Bool));
        let arms = vec![made_arm(0, vec![], vec![], lit(!eq), sp), made_arm(1, vec![], vec![], lit(eq), sp)];
        e.k = EK::Match(Box::new(Match { on: x, arms }));
        Ty::Bool
    }
    /// `fail(x)`: returns the error x, or in `main` and tests stops the program with it.
    fn fail(&mut self, e: &mut Expr, sp: Span) -> Option<SK> {
        let EK::Call(_, nsp, a, _) = &mut e.k else { unreachable!() };
        let nsp = *nsp;
        if a.len() != 1 {
            self.err("FDG0006", e.sp, format!("`fail` takes 1 argument, the error, got {}", a.len()));
            a.iter_mut().for_each(|x| self.expr(x, None));
            return None;
        }
        let mut x = a.pop().unwrap();
        let ret = self.ret.clone();
        match self.wrap_of(&ret) {
            Some((en, Wrap { err: Some(t), .. })) => {
                self.want(&mut x, &t, "the error");
                Some(SK::Return(Some(made(EK::Variant(en, 1, vec![x]), e.sp, ret))))
            }
            Some(_) => {
                self.expr(&mut x, None);
                let d = Diag::new("FDG0006", nsp, format!("this function returns {}, which is none or a value; write `return none`", self.name(&ret)));
                self.errs.push(d.fix(sp.s, sp.e, "return none"));
                None
            }
            None if self.in_main => {
                self.expr(&mut x, None);
                if !matches!(x.ty, Ty::Str | Ty::Enum(..) | Ty::Err) || self.wrap_of(&x.ty).is_some() {
                    self.err("FDG0006", x.sp, format!("the error is a str or an enum, found {}", self.name(&x.ty)));
                }
                let m = self.message(Some(x), nsp);
                Some(SK::Expr(made(EK::Call("fail".into(), nsp, vec![m], Callee::Builtin(B::Unhandled)), e.sp, Ty::Void)))
            }
            None => {
                self.expr(&mut x, None);
                let t = if ret == Ty::Void { "!".to_string() } else { format!("{}!", self.name(&ret)) };
                self.err("FDG0006", nsp, format!("`fail` returns an error, so this function must return a result: write `-> {t}` in its header"));
                None
            }
        }
    }
    /// A call of a function value: `f(x)` for a variable f, or `s.f(x)` for a field. Also checks the receiver of
    /// other `x.f(...)`.
    fn call_value(&mut self, e: &mut Expr) -> Option<Ty> {
        let EK::Call(n, nsp, args, callee) = &mut e.k else { return None };
        let g = match callee {
            Callee::Unresolved => {
                let l = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *n)?;
                if !matches!(self.locals[l.id], Ty::Fn(..)) {
                    return None;
                }
                Expr { k: EK::Var(n.clone(), l.id), sp: *nsp, ty: self.locals[l.id].clone(), paren: false, height: 0, rg: ANY }
            }
            Callee::Method if !(n == "format" && matches!(args[0].k, EK::Fmt(_) | EK::Str(_))) => {
                self.expr(&mut args[0], None);
                let Ty::Struct(s) = args[0].ty else { return None };
                let k = self.structs[s].1.iter().position(|f| f.0 == *n && matches!(f.1, Ty::Fn(..)))?;
                let x = args.remove(0);
                let (sp, ty) = (x.sp.to(*nsp), self.structs[s].1[k].1.clone());
                Expr { k: EK::Field(Box::new(x), n.clone(), *nsp, k), sp, ty, paren: false, height: 1, rg: ANY }
            }
            _ => return None,
        };
        let Ty::Fn(ps, r) = g.ty.clone() else { unreachable!() };
        let mut args = std::mem::take(args);
        if ps.len() != args.len() {
            self.err("FDG0006", e.sp, format!("`{n}` is a {} and takes {} argument(s), got {}", self.name(&g.ty), ps.len(), args.len()));
        }
        for (k, a) in args.iter_mut().enumerate() {
            match ps.get(k) {
                Some(t) => self.want(a, t, &format!("argument {} of `{n}`", k + 1)),
                None => self.expr(a, None),
            }
        }
        e.k = EK::CallFn(Box::new(g), args);
        Some(*r)
    }
    /// An inline function as a value, such as `x => x * 2` as an argument of type fn(int) -> int. It becomes a
    /// function of its own in `lift`.
    /// Without `r`, the result type is that of the value.
    pub(super) fn lambda(&mut self, e: &mut Expr, ps: &[Ty], r: Option<&Ty>) -> Ty {
        let EK::Fun(names, body) = &mut e.k else { unreachable!() };
        let r = r.cloned().unwrap_or(Ty::Err);
        let ty = Ty::Fn(ps.to_vec(), Box::new(r.clone()));
        if names.len() != ps.len() {
            self.err("FDG0006", e.sp, format!("a {} takes {} parameter(s), and this function takes {}", self.name(&ty), ps.len(), names.len()));
        }
        let start = self.locals.len();
        self.scopes.push(vec![]);
        for (i, (x, xsp, id)) in names.iter_mut().enumerate() {
            let t = ps.get(i).unwrap_or(&Ty::Err);
            *id = self.declare(x, *xsp, t.clone(), false, None);
        }
        let saved = (std::mem::replace(&mut self.ret, r.clone()), std::mem::take(&mut self.loops), std::mem::replace(&mut self.fence, start));
        // `?` returns from this function
        let saved2 = (std::mem::take(&mut self.funs), std::mem::take(&mut self.in_main), std::mem::take(&mut self.top));
        let mut ty = ty;
        if r == Ty::Err {
            self.expr(body, None);
            ty = Ty::Fn(ps.to_vec(), Box::new(if has_err(&body.ty) { Ty::Err } else { body.ty.clone() }));
        } else if r == Ty::Void {
            self.expr(body, None);
            if !matches!(body.k, EK::Call(..) | EK::CallFn(..)) && !has_err(&body.ty) {
                self.err("FDG0006", body.sp, format!("a {} gives nothing, so this function must be a call, such as print(x)", self.name(&ty)));
            }
        } else {
            self.want(body, &r, "the value of this function");
        }
        (self.ret, self.loops, self.fence) = saved;
        (self.funs, self.in_main, self.top) = saved2;
        self.scopes.pop();
        self.lambda_done(e, start);
        ty
    }
    /// Mark a checked inline function as a value, see EK::Closure
    fn lambda_done(&mut self, e: &mut Expr, start: usize) {
        let int = |v: usize| Expr { k: EK::Int(v as i128), sp: e.sp, ty: Ty::Int, paren: false, height: 0, rg: ANY };
        let fun = Expr { k: std::mem::replace(&mut e.k, EK::Known), ..e.clone() };
        self.has |= has::INLINE;
        e.k = EK::Closure(LAMBDA, vec![fun, int(start), int(self.locals.len())]);
    }
    /// The function `name` as a value: an inline function that calls it.
    fn named(&mut self, e: &mut Expr, name: &str, i: usize, ps: &[Ty], ret: &Ty) -> Ty {
        let (sp, start) = (e.sp, self.locals.len());
        let names: Vec<(String, Span, usize)> = (0..ps.len()).map(|k| (format!("x{k}"), sp, start + k)).collect();
        let vars = names.iter().zip(ps).map(|((n, _, id), t)| Expr { k: EK::Var(n.clone(), *id), sp, ty: t.clone(), paren: false, height: 0, rg: t.rg() }).collect();
        self.ranges.extend(ps.iter().map(|t| t.rg()));
        self.locals.extend(ps.iter().cloned());
        let body = Expr { k: EK::Call(name.into(), sp, vars, Callee::User(i)), sp, rg: ret.rg(), ty: ret.clone(), paren: false, height: 1 };
        e.k = EK::Fun(names, Box::new(body));
        self.lambda_done(e, start);
        Ty::Fn(ps.to_vec(), Box::new(ret.clone()))
    }

    /// A plain "..." with `{name}` in it, where `name` is a variable here: $"..." was surely meant (FDG2002).
    fn plain(&mut self, sp: Span) {
        let t = self.text(sp);
        // f"..." has a fix of its own
        if !t.starts_with('"') || !t.contains('{') || self.src[..sp.s].ends_with(|c: char| c.is_ascii_alphanumeric()) {
            return;
        }
        let path = |x: &str| !x.is_empty() && x.split('.').all(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && w.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
        let known = |n: &str| self.scopes.iter().flatten().any(|l| l.name == n);
        let body = &t[1..t.len() - 1];
        // each `{name}` that names a variable: where it starts and ends in body
        let mut hits = vec![];
        let mut k = 0;
        while k < body.len() {
            let r = &body[k..];
            if r.starts_with('\\') {
                k += 2;
                continue;
            }
            if let Some(z) = r.strip_prefix('{').and_then(|x| x.find('}')) {
                let inner = &r[1..1 + z];
                // {{name}} of a template is text
                let double = body[..k].ends_with('{') || r[z + 2..].starts_with('}');
                if !double && path(inner) && known(inner.split('.').next().unwrap()) {
                    hits.push((k, k + z + 2));
                }
            }
            k += r.chars().next().unwrap().len_utf8();
        }
        let Some(&(first, _)) = hits.first() else { return };
        let mut out = String::from("$\"");
        let mut k = 0;
        while k < body.len() {
            if let Some(&(a, z)) = hits.iter().find(|h| h.0 == k) {
                if (body[..a].ends_with('$') && out.ends_with('$') || body[..a].ends_with('#') && out.ends_with('#')) && out.len() > 2 {
                    out.pop(); // JavaScript's ${x}, Ruby's #{x}
                }
                out += &body[a..z];
                k = z;
                continue;
            }
            let r = &body[k..];
            let n = if r.starts_with('\\') { 2 } else { r.chars().next().unwrap().len_utf8() };
            if matches!(&r[..n], "{" | "}") {
                out += &r[..n];
            }
            out += &r[..n];
            k += n;
        }
        out.push('"');
        let (a, z) = hits[0];
        let name = &body[a + 1..z - 1];
        let m = format!("`{{{name}}}` stays text in a plain string, but `{}` is a variable here; values go in with `$`: $\"... {{{name}}} ...\"", name.split('.').next().unwrap());
        let at = sp.s + 1 + first;
        self.errs.push(Diag::new("FDG2002", Span { s: at, e: at + z - a, ..sp }, m).fix(sp.s, sp.e, out));
    }

    /// The message of a false contract clause (src/contracts.rs): the text in `args[0]`, then `label = value` for
    /// each label and value after it that a string can show; an array or map shows its length.
    fn contract_text(&mut self, args: Vec<Expr>, sp: Span) -> Expr {
        let mut it = args.into_iter();
        let mut parts = vec![it.next().unwrap()];
        let mut first = true;
        let mut shown = HashSet::new();
        while let (Some(label), Some(v)) = (it.next(), it.next()) {
            let EK::Str(mut label) = label.k else { unreachable!() };
            let mut probe = v.clone();
            let errs = self.errs.len();
            self.expr(&mut probe, None);
            self.errs.truncate(errs);
            // `v` is checked again inside the string
            let v = match probe.ty {
                Ty::Arr(_) | Ty::Map(..) => {
                    label = format!("len({label})");
                    let vsp = v.sp;
                    made(EK::Call("len".into(), vsp, vec![v], Callee::Builtin(B::Len)), vsp, Ty::Int)
                }
                Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Str => v,
                Ty::Enum(_, k) if k > 0 => v,
                _ => continue,
            };
            if !shown.insert(label.clone()) {
                continue;
            }
            let quote = if probe.ty == Ty::Str { "\"" } else { "" };
            let lead = if first { ": " } else { ", " };
            first = false;
            parts.push(made(EK::Str(format!("{lead}{label} = {quote}")), sp, Ty::Str));
            parts.push(v);
            if !quote.is_empty() {
                parts.push(made(EK::Str(quote.into()), sp, Ty::Str));
            }
        }
        let mut e = made(EK::Str(String::new()), sp, Ty::Str);
        self.interpolate(&mut e, parts);
        e
    }
    /// A checked `$"a {x} b"`, as `"a " + str(x) + " b"`.
    fn interpolate(&mut self, e: &mut Expr, mut parts: Vec<Expr>) -> Ty {
        let mut ok = true;
        for p in parts.iter_mut() {
            if matches!(&p.k, EK::Fmt(v) if v.is_empty()) {
                let m = "`{}` needs a value inside, as in $\"n = {n}\"; braces in a $\"...\" string are written {{ and }}";
                self.errs.push(Diag::new("FDG0001", p.sp, m).fix(p.sp.s, p.sp.e, "{{}}"));
                ok = false;
                continue;
            }
            if let EK::Str(_) = p.k {
                p.ty = Ty::Str; // a piece of text, not a string of its own
                continue;
            }
            self.expr(p, None);
            if let Ty::Param(..) = p.ty {
                ok &= self.need(&p.ty.clone(), "eq", "a value in a string", p.sp);
                continue;
            }
            if matches!(p.ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0) | Ty::Void | Ty::Fn(..) | Ty::Ptr | Ty::Obj) {
                let mut m = format!("only int, f64, bool, str and enums without values go into a string, found {}", self.name(&p.ty));
                if p.ty == Ty::Arr(Box::new(Ty::Str)) {
                    m += "; join(items, \", \") makes one str";
                }
                self.err("FDG0006", p.sp, m);
                ok = false;
            }
        }
        if !ok {
            return Ty::Str;
        }
        let lone = |k: EK, sp: Span, ty: Ty| Expr { k, sp, ty, paren: false, height: 0, rg: ANY };
        let mut out: Option<Expr> = None;
        for p in parts {
            if matches!(&p.k, EK::Str(s) if s.is_empty()) {
                continue;
            }
            let sp = p.sp;
            let p = if p.ty == Ty::Str { p } else { lone(EK::Call("str".into(), sp, vec![p], Callee::Builtin(B::Str)), sp, Ty::Str) };
            out = Some(match out {
                None => p,
                Some(l) => lone(EK::Bin(Op::Add, Box::new(l), Box::new(p)), e.sp, Ty::Str),
            });
        }
        e.k = out.map_or(EK::Str(String::new()), |x| x.k);
        Ty::Str
    }
    /// Rust's format!("{}", x) and println!, or Python's "{}".format(x): the string with the values in it.
    fn formats(&mut self, m: &str, sp: Span, args: &mut [Expr]) -> Ty {
        let mut fix = None;
        if let Some(f) = args.first().filter(|f| matches!(f.k, EK::Str(_)) && self.text(f.sp).starts_with('"')) {
            let lit = self.text(f.sp);
            let body = &lit[1..lit.len() - 1];
            let mut rest = args[1..].iter();
            let (mut text, mut good, mut k) = (String::new(), true, 0);
            while k < body.len() {
                let r = &body[k..];
                let c = r.chars().next().unwrap();
                let n = if r.starts_with("{{") || r.starts_with("}}") || c == '\\' { 2 } else { c.len_utf8() };
                match r.find('}').filter(|_| c == '{' && n == 1) {
                    Some(z) => {
                        let inner = &r[1..z];
                        if inner.is_empty() || inner.starts_with(':') {
                            match rest.next() {
                                Some(x) => text += &format!("{{{}}}", self.text(x.sp)),
                                None => good = false,
                            }
                        } else {
                            text += &r[..=z]; // Rust's {name}
                        }
                        k += z + 1;
                    }
                    None => {
                        text += &r[..n];
                        k += n;
                    }
                }
            }
            if good && rest.next().is_none() {
                let text = format!("{}\"{text}\"", if text.contains('{') { "$" } else { "" });
                fix = Some(if m == "format" { text } else { format!("print({text})") });
            }
        }
        let d = Diag::new("FDG0003", sp, "values go into a string as $\"n = {n}\"; there are no macros or format functions");
        self.errs.push(match fix {
            Some(t) => d.fix(sp.s, sp.e, t),
            None => d,
        });
        for a in args.iter_mut() {
            if !matches!(a.k, EK::Fmt(_)) {
                self.expr(a, None);
            }
        }
        if m == "format" { Ty::Str } else { Ty::Void }
    }

    /// `console.log(x)`, `Integer.parseInt(s)`, `Math.max(a, b)`, `strings.Split(s, ",")`: a call of a library of
    /// another language, whose receiver is no name of the program. FDG0003 with the built-in to call.
    fn foreign_call(&mut self, n: &str, nsp: Span, args: &mut Vec<Expr>, sp: Span, hint: Option<&Ty>) -> Option<Ty> {
        let rt = self.text(args[0].sp).to_string();
        let first = rt.split('.').next().unwrap_or("");
        if !first.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') || self.is_local(first) || self.consts.contains_key(first) || self.files.all[self.at].uses.iter().any(|u| u.name == first) {
            return None;
        }
        let argc = args.len() - 1;
        let (to, swap) = match (rt.as_str(), n) {
            ("console", "log") | ("System.out", "println") | ("Console", "WriteLine") | ("fmt", "Println") => ("print", false),
            ("Integer", "parseInt" | "valueOf") | ("Int32" | "int", "Parse") | ("strconv", "Atoi") | ("Number", "parseInt") | ("Convert", "ToInt32") => ("int", false),
            ("Long", "parseLong") | ("Int64" | "long", "Parse") | ("Convert", "ToInt64") => ("long", false),
            ("Double", "parseDouble") | ("Double" | "double", "Parse") | ("Number", "parseFloat") | ("Convert", "ToDouble") => ("f64", false),
            ("Float", "parseFloat") | ("Single" | "float", "Parse") => ("f32", false),
            ("String", "valueOf") | ("Integer" | "Long" | "Double", "toString") | ("strconv", "Itoa") | ("Convert", "ToString") => ("str", false),
            ("Math" | "math", "max" | "Max" | "min" | "Min" | "abs" | "Abs" | "sqrt" | "Sqrt" | "floor" | "Floor") => ("", false),
            ("strings", "Split" | "Join" | "Contains" | "HasPrefix" | "HasSuffix" | "ToUpper" | "ToLower" | "TrimSpace" | "ReplaceAll" | "Index") => ("", false),
            ("string" | "String" | "str", "Join" | "join") => ("join", true),
            ("Object", "keys") => ("keys", false),
            ("fmt", "Sprintf") | ("String" | "string", "format" | "Format") => ("sprintf", false),
            ("table", "insert") if argc == 2 => ("push", false),
            ("table", "remove") if argc == 1 => ("pop", false),
            ("table", "concat") => ("join", false),
            ("table", "sort") if argc == 1 => ("sort", false),
            ("string", "upper") => ("upper", false),
            ("string", "lower") => ("lower", false),
            ("string", "len") => ("len", false),
            ("fmt", "Printf") => ("printf", false),
            ("System" | "os" | "process" | "sys" | "Environment", "exit" | "Exit") => ("exit", false),
            ("File", "ReadAllText" | "read") | ("fs", "readFileSync") | ("Files", "readString") => ("read_file", false),
            ("File", "WriteAllText" | "write") | ("fs", "writeFileSync") | ("Files", "writeString") => ("write_file", false),
            _ => return None,
        };
        let to = match (to, n) {
            ("", "HasPrefix") => "starts_with",
            ("", "HasSuffix") => "ends_with",
            ("", "TrimSpace") => "trim",
            ("", "ReplaceAll") => "replace",
            ("", "Index") => "find",
            ("", _) => match n {
                "ToUpper" => "upper",
                "ToLower" => "lower",
                _ => return Some(self.foreign_to(&n.to_ascii_lowercase(), nsp, args, sp, hint, false)),
            },
            (t, _) => t,
        };
        let keep = match to {
            "read_file" if argc >= 1 => 1, // fs.readFileSync(p, "utf8")
            "write_file" if argc >= 2 => 2,
            _ => argc,
        };
        args.truncate(keep + 1);
        Some(self.foreign_to(to, nsp, args, sp, hint, swap))
    }
    fn foreign_to(&mut self, to: &str, nsp: Span, args: &mut Vec<Expr>, sp: Span, hint: Option<&Ty>, swap: bool) -> Ty {
        let r = args[0].sp;
        self.errs.retain(|e| !(e.span.s >= r.s && e.span.e <= r.e));
        if matches!(to, "sprintf" | "printf") {
            let rest: Vec<Expr> = args.drain(1..).collect();
            return self.printf(to, nsp, sp, rest);
        }
        let mut rest: Vec<Expr> = args.drain(1..).collect();
        if swap && rest.len() == 2 {
            rest.swap(0, 1);
        }
        let list: Vec<String> = rest.iter().map(|a| self.text(a.sp).to_string()).collect();
        let fix = match (to, list.len()) {
            ("print", 1) => format!("print({})", list[0]),
            ("print", _) => format!("print({})", spaced(&list)),
            _ => format!("{to}({})", list.join(", ")),
        };
        let msg = format!("this is the built-in {to}(...); see `fledge spec` for the others");
        self.errs.push(Diag::new("FDG0003", nsp, msg).fix(sp.s, sp.e, fix));
        if to == "print" && rest.len() != 1 {
            rest.iter_mut().for_each(|a| self.expr(a, None));
            return Ty::Void;
        }
        let mut call = Expr { k: EK::Call(to.to_string(), nsp, rest, Callee::Unresolved), sp, ty: Ty::Err, paren: false, height: 0, rg: ANY };
        let at = self.errs.len();
        self.expr(&mut call, hint);
        self.errs.truncate(at);
        call.ty
    }

    /// C's printf("%d items\n", n), sprintf, Go's fmt.Sprintf, Java's String.format: a $"..." string.
    fn printf(&mut self, to: &str, nsp: Span, sp: Span, mut args: Vec<Expr>) -> Ty {
        let list: Vec<String> = args.iter().map(|a| self.text(a.sp).to_string()).collect();
        let mut d = Diag::new("FDG0003", nsp, "values go into a string as $\"n = {n}\"; there are no format widths");
        if let Some(text) = list.first().and_then(|f| printf_text(f, &list[1..], to == "printf")) {
            d = d.fix(sp.s, sp.e, if to == "printf" { format!("print({text})") } else { text });
        }
        self.errs.push(d);
        args.iter_mut().for_each(|a| self.expr(a, None));
        if to == "printf" { Ty::Void } else { Ty::Str }
    }

    /// `x.f(a)`: not Fledge, but nearly always f(x, a) is meant.
    fn method(&mut self, n: &str, nsp: Span, args: &mut Vec<Expr>, sp: Span, hint: Option<&Ty>) -> Ty {
        if n == "format" && matches!(args[0].k, EK::Fmt(_) | EK::Str(_)) {
            return self.formats(n, sp, args);
        }
        // client.messages.create(...), openai.ChatCompletion.create(...): SDK calls of language models
        let rt = self.text(args[0].sp);
        if n == "create" && ["messages", "completions", "ChatCompletion", "Completion", "responses"].iter().any(|s| rt.ends_with(s)) {
            let r = args[0].sp;
            self.errs.retain(|e| !(e.span.s >= r.s && e.span.e <= r.e));
            self.err("FDG0003", sp, "language models are called through the module llm: `use llm`, then llm.ask(prompt) or llm.chat(msgs, llm.options()); `fledge spec llm` shows it all");
            return Ty::Err;
        }
        if let Some(t) = self.foreign_call(n, nsp, args, sp, hint) {
            return t;
        }
        let (recv, argc) = (args[0].ty.clone(), args.len());
        // s.isEmpty(), xs.is_empty(); Rust's s.clone() and s.to_owned() of a str
        let empty = matches!(n, "isEmpty" | "is_empty" | "IsEmpty" | "empty") && argc == 1;
        let same = matches!(n, "clone" | "to_owned" | "Clone") && argc == 1 && !matches!(recv, Ty::Arr(_) | Ty::Map(..) | Ty::Err);
        if (empty && matches!(recv, Ty::Arr(_) | Ty::Map(..) | Ty::Str)) || same {
            let r = self.text(args[0].sp).to_string();
            let fix = if same { r } else if self.top { format!("len({r}) == 0") } else { format!("(len({r}) == 0)") };
            let msg = if same { "values are shared or immutable: write the value alone; copy(xs) copies an array or map" } else { "there are no methods: len(x) == 0" };
            self.errs.push(Diag::new("FDG0003", nsp, msg).fix(sp.s, sp.e, fix));
            return if same { recv } else { Ty::Bool };
        }
        if let (Ty::Map(..), "insert" | "put" | "set" | "Add" | "set_item" | "store", 3) = (&recv, n, argc) {
            // m.insert(k, v): an assignment
            let fix = format!("{}[{}] = {}", self.text(args[0].sp), self.text(args[1].sp), self.text(args[2].sp));
            self.errs.push(Diag::new("FDG0003", nsp, "a key is set with m[k] = v").fix(sp.s, sp.e, fix));
            args[1..].iter_mut().for_each(|a| self.expr(a, None));
            return Ty::Void;
        }
        let known = |n: &str| BUILTINS.iter().any(|b| b.0 == n);
        // c.area() for shapes.area(c)
        let elsewhere = nearest(n, self.funcs.keys().map(|s| s.as_str()).filter(|x| x.contains('.'))).unwrap_or_default();
        let to = self.dispatch_ty(n, &recv);
        let f = match (n, &recv) {
            _ if to.is_some() => Some(n),
            _ if self.has_fn(n) => Some(n),
            ("contains" | "includes", Ty::Map(..)) => Some("has"),
            ("some", Ty::Arr(_)) => Some("any"),
            ("every", Ty::Arr(_)) => Some("all"),
            _ if known(n) => Some(n),
            _ if !elsewhere.is_empty() => Some(elsewhere.as_str()),
            _ => alias(n),
        };
        let text = |e: &Expr| {
            let t = self.text(e.sp);
            if e.paren && t.starts_with('(') { t[1..t.len() - 1].trim() } else { t }
        };
        let mut list: Vec<&str> = vec![text(&args[0])];
        if argc > 1 {
            list.push(self.text(args[1].sp.to(args[argc - 1].sp)));
        }
        let mut swap = false;
        if n == "join" && recv == Ty::Str && argc == 2 {
            list.swap(0, 1); // ",".join(parts)
            swap = true;
        }
        let d = Diag::new("FDG0005", nsp, format!("there are no methods; call a function: {}(value, ...)", f.unwrap_or(n)));
        let glued = self.src[..sp.s].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let mut fix = format!("{}{}({})", if glued { " " } else { "" }, f.unwrap_or(n), list.join(", "));
        if f == Some("slice") && argc == 3 {
            fix = format!("{}[{}..{}]", self.text(args[0].sp), text(&args[1]), text(&args[2])); // s.slice(a, b)
        }
        let at = self.errs.len();
        self.errs.push(d);
        let Some(f) = f else {
            for a in &mut args[1..] {
                self.expr(a, None);
            }
            return Ty::Err;
        };
        // check the call that the fix would make, to see whether the types fit
        args[0].k = EK::Known;
        let rsp = args[0].sp;
        let mut list = std::mem::take(args);
        if swap {
            list.swap(0, 1);
        }
        let mut call = Expr { k: EK::Call(to.unwrap_or_else(|| f.to_string()), nsp, list, Callee::Unresolved), sp, ty: Ty::Err, paren: false, height: 0, rg: ANY };
        self.expr(&mut call, hint);
        if !has_err(&recv) && !self.errs[at + 1..].iter().any(|e| e.span == rsp || e.span == sp) {
            let d = &mut self.errs[at];
            d.code = "FDG0003";
            d.fix = Some(crate::diag::Fix { s: sp.s, e: sp.e, text: fix });
        }
        call.ty
    }

    /// Check the function argument of a built-in, whose parameters get the types `ps`, and return the type of
    /// its value. The name of a function becomes an inline function that calls it.
    fn inline(&mut self, n: &str, f: &mut Expr, ps: &[Ty], hint: Option<&Ty>) -> Ty {
        let sp = f.sp;
        let value = match &f.k {
            EK::Fun(..) => false,
            EK::Var(name, _) => self.is_local(name),
            _ => true,
        };
        if value {
            // a function value: call it for each item
            self.expr(f, None);
            let Ty::Fn(want, ret) = f.ty.clone() else {
                if !has_err(&f.ty) {
                    self.err("FDG0006", sp, format!("`{n}` needs a function here: {} => value, or the name of one; found {}", if ps.len() == 1 { "x" } else { "(a, b)" }, self.name(&f.ty)));
                }
                return Ty::Err;
            };
            let vals: Vec<Ty> = ps.iter().map(|t| t.val()).collect();
            if want != vals {
                let show = |c: &Self, v: &[Ty]| v.iter().map(|t| c.name(t)).collect::<Vec<_>>().join(", ");
                self.err("FDG0006", sp, format!("`{n}` needs a function of ({}) here, found {}", show(self, &vals), self.name(&f.ty)));
                return Ty::Err;
            }
            if !matches!(f.k, EK::Var(..)) {
                self.err("FDG0006", sp, format!("`{n}` takes an inline function or a variable here; store this function in a `let` first"));
                return Ty::Err;
            }
            let start = self.locals.len();
            let names: Vec<(String, Span, usize)> = (0..ps.len()).map(|k| (format!("x{k}"), sp, start + k)).collect();
            let vars = names.iter().zip(&vals).map(|((n, _, id), t)| Expr { k: EK::Var(n.clone(), *id), sp, ty: t.clone(), paren: false, height: 0, rg: t.rg() }).collect();
            self.ranges.extend(ps.iter().map(|t| t.rg()));
            self.locals.extend(vals);
            let g = std::mem::replace(f, Expr { k: EK::Known, sp, ty: Ty::Err, paren: false, height: 0, rg: ANY });
            let body = Expr { k: EK::CallFn(Box::new(g), vars), sp, rg: ret.rg(), ty: (*ret).clone(), paren: false, height: 1 };
            f.k = EK::Fun(names, Box::new(body));
            return *ret;
        }
        if let EK::Var(name, _) = &f.k {
            let args: Vec<String> = ["x", "y"][..ps.len()].iter().map(|x| x.to_string()).collect();
            let var = |(i, t): (usize, &Ty)| Expr { k: EK::Var(args[i].clone(), self.locals.len() + i), sp, ty: t.val(), paren: false, height: 0, rg: t.rg() };
            let mut vars: Vec<Expr> = ps.iter().enumerate().map(var).collect();
            let found = match self.funcs.get(name).cloned() {
                None if self.gfuncs.contains_key(name) => {
                    let vals: Vec<Ty> = ps.iter().map(|t| t.val()).collect();
                    match self.generic_value(&name.clone(), sp, &vals, hint) {
                        Some((usize::MAX, ..)) | None => return Ty::Err,
                        x => x,
                    }
                }
                x => x,
            };
            let Some((i, want, ret)) = found else {
                let mut d = Diag::new("FDG0005", sp, format!("unknown function `{name}`"));
                let name = self.math_builtin(name).unwrap_or(name);
                if BUILTINS.iter().any(|b| b.0 == name && b.2 == ps.len()) {
                    let x = args.join(", ");
                    d.msg = format!("`{name}` is a built-in and cannot be passed by name; call it in an inline function");
                    d = d.fix(sp.s, sp.e, if args.len() == 1 { format!("{x} => {name}({x})") } else { format!("({x}) => {name}({x})") });
                } else if self.variants.contains_key(name) {
                    let x = args.join(", ");
                    d.msg = format!("`{name}` is a variant; create it in an inline function");
                    d = d.fix(sp.s, sp.e, if args.len() == 1 { format!("{x} => {name}({x})") } else { format!("({x}) => {name}({x})") });
                } else if let Some(x) = nearest(name, self.funcs.keys().map(|s| s.as_str())) {
                    d.msg += &format!("; did you mean `{x}`?");
                    if misspelt(name, &x) {
                        d = d.fix(sp.s, sp.e, x);
                    }
                }
                self.errs.push(d);
                return Ty::Err;
            };
            self.used(name, sp);
            if want.iter().chain(ps).any(has_err) {
                return Ty::Err;
            }
            vars.iter_mut().zip(&want).for_each(|(v, t)| self.widen(v, t));
            let vals: Vec<Ty> = ps.iter().map(|t| t.val()).collect();
            if want.iter().zip(&vars).any(|(t, v)| *t != v.ty) || want.len() != ps.len() {
                let show = |c: &Self, v: &[Ty]| v.iter().map(|t| c.name(t)).collect::<Vec<_>>().join(", ");
                self.err("FDG0006", sp, format!("`{n}` needs a function of ({}) here, but `{name}` takes ({})", show(self, &vals), show(self, &want)));
                return Ty::Err;
            }
            let body = Expr { k: EK::Call(name.clone(), sp, vars, Callee::User(i)), sp, rg: ret.rg(), ty: ret.clone(), paren: false, height: 1 };
            let names = args.into_iter().enumerate().map(|(i, a)| (a, sp, self.locals.len() + i)).collect();
            f.k = EK::Fun(names, Box::new(body));
            self.ranges.extend(ps.iter().map(|t| t.rg()));
            self.locals.extend(vals);
            return ret;
        }
        let EK::Fun(names, body) = &mut f.k else {
            self.err("FDG0006", sp, format!("`{n}` needs a function here: {} => value, or the name of one", if ps.len() == 1 { "x" } else { "(a, b)" }));
            return Ty::Err;
        };
        if names.len() != ps.len() {
            self.err("FDG0006", sp, format!("`{n}` needs a function with {} parameter(s), got {}", ps.len(), names.len()));
        }
        self.scopes.push(vec![]);
        for (i, (x, xsp, id)) in names.iter_mut().enumerate() {
            let t = ps.get(i).unwrap_or(&Ty::Err);
            *id = self.declare(x, *xsp, t.val(), false, None);
            self.ranges[*id] = t.rg();
        }
        self.funs += 1;
        self.expr(body, hint);
        self.funs -= 1;
        self.scopes.pop();
        body.ty.clone()
    }

    /// Check an index of an array or str: an int or a long.
    fn index(&mut self, i: &mut Expr) {
        self.expr(i, None);
        if i.ty != Ty::Long {
            self.same(i, &Ty::Int, "an index");
        }
    }

    /// The item type of the array in a[0].
    /// `random.shuffle(a)` and `random.pick(a)` take an array of any type. Shuffle becomes a call of the C function
    /// `_shuffle(items: ptr, size: long)`, which gets the array itself; pick becomes `a[_index(a)]`, so `a` must be
    /// free of calls, as it is read twice.
    fn any_items(&mut self, e: &mut Expr) -> Option<Ty> {
        let EK::Call(n, nsp, args, Callee::Unresolved) = &mut e.k else { return None };
        let (file, f) = self.funcs.place(n)?;
        let home = &self.files.all[file];
        if !home.std || home.path != "random" || !matches!(f, "pick" | "shuffle") || args.len() != 1 {
            return None;
        }
        let (n, nsp, shuffle) = (n.clone(), *nsp, f == "shuffle");
        self.used(&n, nsp);
        let t = self.items(&n, args);
        if has_err(&t) {
            return Some(Ty::Err);
        }
        let mut a = args.pop().unwrap();
        // they are in std/random/internal/core.fdg
        let own = self.files.all.iter().position(|f| f.std && f.path == "random/internal/core");
        let helper = |c: &Self, name: &str| own.map_or_else(|| c.funcs.of(file, name), |o| c.funcs.of(o, &name[1..])).map(|x| x.0).expect("helpers of std/random.fdg");
        let item = |c: &Self, x: Expr, name: &str, ty: Ty| Expr { k: EK::Call(n.clone(), nsp, vec![x], Callee::User(helper(c, name))), sp: e.sp, ty, paren: false, height: 1, rg: ANY };
        if shuffle {
            let size = Expr { k: EK::Int(t.size() as i128), sp: e.sp, ty: Ty::Long, paren: false, height: 0, rg: (t.size(), t.size()) };
            let EK::Call(_, _, v, c) = &mut e.k else { unreachable!() };
            *v = vec![a, size];
            *c = Callee::User(helper(self, "_shuffle"));
            return Some(Ty::Void);
        }
        fn plain(e: &Expr) -> bool {
            match &e.k {
                EK::Var(..) | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) => true,
                EK::Field(x, ..) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) => plain(x),
                EK::Index(x, i) | EK::Bin(_, x, i) => plain(x) && plain(i),
                EK::Array(v) => v.iter().all(plain),
                _ => false,
            }
        }
        if !plain(&a) {
            self.err("FDG0006", a.sp, format!("`{n}` reads the array twice, so it takes a name: `let items = ...` first, then `{n}(items)`"));
            return Some(Ty::Err);
        }
        let at = item(self, a.clone(), "_index", Ty::Int);
        a.height = a.height.max(at.height) + 1;
        self.has |= has::INDEX;
        e.k = EK::Index(Box::new(a), Box::new(at));
        Some(t.val())
    }

    fn items(&mut self, n: &str, a: &mut [Expr]) -> Ty {
        self.expr(&mut a[0], None);
        self.items_checked(n, a)
    }
    fn items_checked(&mut self, n: &str, a: &mut [Expr]) -> Ty {
        match &a[0].ty {
            Ty::Arr(t) => (**t).clone(),
            t => {
                if !has_err(t) {
                    self.err("FDG0006", a[0].sp, format!("`{n}` needs an array, found {}", self.name(t)));
                }
                Ty::Err
            }
        }
    }

    fn bin(&mut self, op: Op, l: &mut Expr, r: &mut Expr, sp: Span, hint: Option<&Ty>) -> Ty {
        if matches!(op, Op::And | Op::Or) {
            self.want(l, &Ty::Bool, "the left side");
            self.want(r, &Ty::Bool, "the right side");
            return Ty::Bool;
        }
        let wide = |t: &&Ty| t.is_integer() && **t != Ty::Int;
        let shift = matches!(op, Op::Shl | Op::Shr);
        let f32_hint = hint.filter(|t| **t == Ty::F32 && !op.is_cmp() && !shift);
        let hint = hint.filter(|_| !op.is_cmp()).filter(wide).or(f32_hint);
        // a number takes the type of the other side
        let rest = hint.filter(|t| matches!(t, Ty::Long | Ty::I128)); // an int beside it can become a long, but not a u64
        let up = |t: &Ty| hint.filter(|h| t.widens(h) && wide(h)).cloned().unwrap_or(t.clone());
        if !shift && is_number(l) && !is_number(r) {
            self.expr(r, hint);
            let of = up(&r.ty);
            self.expr(l, Some(&of).filter(|t| wide(t) || **t == Ty::F32).or(rest));
        } else {
            self.expr(l, hint);
            let of = up(&l.ty);
            let of = Some(&of).filter(|t| wide(t) || matches!(t, Ty::Enum(..) | Ty::F32));
            self.expr(r, if shift { None } else { of.or(if is_literal(l) { hint } else { rest }) });
        }
        if shift && wide(&&l.ty) && matches!(r.ty, Ty::Int | Ty::Long) {
            return l.ty.clone();
        }
        self.join(l, r);
        self.same_float(l, r);
        let out = |t: &Ty| if op.is_cmp() { Ty::Bool } else { t.clone() };
        if has_err(&l.ty) || has_err(&r.ty) {
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        if let Some(t) = self.user_bin(op, l, r, sp) {
            return t;
        }
        if l.ty != r.ty {
            let mut d = Diag::new("FDG0006", sp, format!("both sides must have the same type, found {} and {}", self.name(&l.ty), self.name(&r.ty)));
            d.msg += if self.wrap_of(&l.ty).is_some() { self.advice(&l.ty) } else { self.advice(&r.ty) };
            // convert towards float, or towards str for `+`
            let d = match (&l.ty, &r.ty) {
                (a, b) if a.is_integer() && b.is_integer() => {
                    let mut d = d;
                    d.msg += "; convert one of them: u64(x), long(x) or int(x)";
                    d
                }
                _ if matches!(op, Op::Rem | Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr) => d, // integers only
                (Ty::Int | Ty::Long, Ty::Float | Ty::F32) => self.conv(d, l, &r.ty),
                (Ty::Float | Ty::F32, Ty::Int | Ty::Long) => self.conv(d, r, &l.ty),
                // the place wants an f32: f32(...) around the f64 side is all it takes, f64(...) would only move the error
                (Ty::F32, Ty::Float) if f32_hint.is_some() => self.conv(d, r, &Ty::F32),
                (Ty::Float, Ty::F32) if f32_hint.is_some() => self.conv(d, l, &Ty::F32),
                // without loss: the f32 side as an f64
                (Ty::F32, Ty::Float) => self.conv(d, l, &Ty::Float),
                (Ty::Float, Ty::F32) => self.conv(d, r, &Ty::Float),
                (Ty::Str, Ty::Int) if op.is_cmp() && self.text(r.sp).starts_with('\'') => self.conv(d, r, &Ty::Str),
                (Ty::Int, Ty::Str) if op.is_cmp() && self.text(l.sp).starts_with('\'') => self.conv(d, l, &Ty::Str),
                // s[i] == "a"
                (Ty::Int, Ty::Str) if op.is_cmp() && is_byte(l) => self.as_char(d, r),
                (Ty::Str, Ty::Int) if op.is_cmp() && is_byte(r) => self.as_char(d, l),
                (Ty::Str, Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Enum(_, 1..)) if op == Op::Add => self.conv(d, r, &Ty::Str),
                (Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Enum(_, 1..), Ty::Str) if op == Op::Add => self.conv(d, l, &Ty::Str),
                _ => d,
            };
            self.errs.push(d);
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        if let Ty::Param(..) = l.ty {
            let text = &self.src[l.sp.e..r.sp.s];
            let text = format!("`{}`", text.trim().trim_matches(|c| c == '(' || c == ')').trim());
            let ok = match op {
                Op::Eq | Op::Ne => self.need(&l.ty, "eq", &text, sp),
                Op::Lt | Op::Le | Op::Gt | Op::Ge => self.need(&l.ty, "ord", &text, sp),
                Op::Add | Op::Sub | Op::Mul | Op::Div => self.need(&l.ty, "num", &text, sp),
                _ => {
                    self.err("FDG0006", sp, format!("{text} works on integers only, and {} may be another type", self.name(&l.ty)));
                    false
                }
            };
            return if op.is_cmp() { Ty::Bool } else if ok { l.ty.clone() } else { Ty::Err };
        }
        let ok = match op {
            _ if l.ty.is_integer() => true,
            Op::Add => matches!(l.ty, Ty::Float | Ty::F32 | Ty::Str),
            Op::Lt | Op::Le | Op::Gt | Op::Ge if l.ty == Ty::Str => true,
            Op::Sub | Op::Mul | Op::Div | Op::Lt | Op::Le | Op::Gt | Op::Ge => l.ty.is_float(),
            Op::Eq | Op::Ne => matches!(l.ty, Ty::Float | Ty::F32 | Ty::Str | Ty::Bool | Ty::Enum(_, 1..)),
            _ => false,
        };
        if !ok && matches!(l.ty, Ty::Handle(..)) {
            let m = format!("`{}` does not work on {}: tasks, channels, mutexes, atomics, rings and graphs are not compared", ["==", "!="][(op == Op::Ne) as usize], self.name(&l.ty));
            self.err(if op.is_cmp() { "FDG0012" } else { "FDG0006" }, sp, m);
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        if !ok {
            let mut m = format!("this operator does not work on {}", self.name(&l.ty));
            if self.user_ty(&l.ty) && !matches!((op, &l.ty), (Op::And | Op::Or, _) | (Op::Eq | Op::Ne, Ty::Enum(..))) {
                let t = self.name(&l.ty);
                let (d, ret) = match op {
                    Op::Ne => ("==", "bool".to_string()),
                    Op::Lt | Op::Gt | Op::Le | Op::Ge => ("<", "bool".to_string()),
                    _ => (iface::op_name(op), t.clone()),
                };
                m = format!("there is no operator `{}` for {t}; define it: fn {d}(a: {t}, b: {t}) -> {ret}", iface::op_name(op));
                if d != iface::op_name(op) {
                    m += &format!(" (`{}` comes from `{d}`)", iface::op_name(op));
                }
            } else if self.wrap_of(&l.ty).is_some() {
                m += self.advice(&l.ty);
            } else if matches!((op, &l.ty), (Op::Eq | Op::Ne, Ty::Enum(..))) {
                m += ", which has variants with values; use `match`";
            }
            self.err("FDG0006", sp, m);
            return if op.is_cmp() { Ty::Bool } else { Ty::Err };
        }
        out(&l.ty)
    }

    /// FDG0032: `array(n, x)` would put one array, map or struct into all places, and the text does not show it: x is
    /// a name, or a call gives it. `top`: e is x itself; further in, a name is meant to be shared (spec/values.md).
    /// What is written new, src/anew.rs makes for each place.
    fn one_for_all(&mut self, n: &Expr, e: &Expr, top: bool) {
        if let Some(lit) = crate::anew::checked_literal(e) {
            return self.one_for_all(n, lit, top);
        }
        match &e.k {
            EK::Array(v) => return v.iter().for_each(|x| self.one_for_all(n, x, false)),
            // a `T?` around the value is not written
            EK::Variant(i, _, v) => return v.iter().for_each(|x| self.one_for_all(n, x, top && self.wraps.get(*i).is_some_and(Option::is_some))),
            EK::Struct(_, v) => return v.iter().for_each(|i| self.one_for_all(n, &i.val, false)),
            EK::Map(v) => return v.iter().for_each(|(_, x)| self.one_for_all(n, x, false)),
            EK::Call(_, _, a, Callee::Builtin(B::Map)) => {
                if let Some(Expr { k: EK::Fun(_, x), .. }) = a.get(1) {
                    self.one_for_all(n, x, false);
                }
                return;
            }
            // new arrays and maps; what was written in an inner `array` is checked there
            EK::Call(_, _, _, Callee::Builtin(B::Array | B::Copy | B::Filter | B::Slice | B::Range | B::Keys | B::Split | B::Unique)) => return,
            _ => {}
        }
        let call = matches!(e.k, EK::Call(..) | EK::CallFn(..) | EK::Match(_));
        if !(call || top) || !self.one_thing(&e.ty, &mut vec![]) {
            return;
        }
        let (n, mut x) = (self.text(n.sp).to_string(), self.text(e.sp).to_string());
        while let (true, Some(y)) = (e.paren, x.strip_prefix('(').and_then(|y| y.strip_suffix(')'))) {
            x = y.trim().to_string();
        }
        let m = match (call, &e.ty) {
            (true, _) if top => format!("`{x}` runs once, so all places would hold the same {0}; for one each write `map(range(0, {n}), i => {x})`, to share one `let one = {x}` and `map(range(0, {n}), i => one)`", self.kind_word(&e.ty)),
            (true, _) => format!("`{x}` runs once, so all places would share the {0} that it gives; for one each write `map(range(0, {n}), i => ...)` instead of `array({n}, ...)`, to share one give it a name first: `let one = {x}`", self.kind_word(&e.ty)),
            // `copy` takes no struct
            (_, Ty::Struct(i)) => {
                let fs: Vec<String> = self.structs[*i].1.iter().map(|f| format!("{0}: {x}.{0}", f.0)).collect();
                format!("all places would hold the same struct `{x}`; for one each write `array({n}, {} {{ {} }})`, to share it `map(range(0, {n}), i => {x})`", self.name(&e.ty), fs.join(", "))
            }
            (_, Ty::Arr(_) | Ty::Map(..)) => format!("all places would hold the same {0} `{x}`; for a copy each (one level deep) write `array({n}, copy({x}))`, to share it `map(range(0, {n}), i => {x})`", self.kind_word(&e.ty)),
            _ => format!("all places would hold the same data of `{x}`; to share it write `map(range(0, {n}), i => {x})`, or write the new value here"),
        };
        self.err("FDG0032", e.sp, m);
    }
    fn kind_word(&self, t: &Ty) -> &'static str {
        match t {
            Ty::Arr(_) => "array",
            Ty::Map(..) => "map",
            Ty::Struct(_) => "struct",
            _ => "data",
        }
    }
    /// Whether a second name for a value of type `t` shows changes made through the first: arrays, maps, structs, and
    /// enums that hold one. Not for a `value struct`, which is copied, nor for channels, locks, functions and the like,
    /// which are there to be shared.
    fn one_thing(&self, t: &Ty, seen: &mut Vec<usize>) -> bool {
        match t {
            Ty::Arr(_) | Ty::Map(..) => true,
            Ty::Struct(i) => !self.structs[*i].2 && !crate::values::is_vector(&self.structs[*i].0) && !self.shared_types.contains(i),
            Ty::Enum(i, 0) if !seen.contains(i) => {
                seen.push(*i);
                self.enums[*i].1.iter().any(|v| v.1.iter().any(|t| self.one_thing(t, seen)))
            }
            _ => false,
        }
    }

    fn builtin(&mut self, b: B, n: &str, nsp: Span, a: &mut [Expr], hint: Option<&Ty>) -> Ty {
        let arg = |k: usize| format!("argument {k} of `{n}`");
        match b {
            B::Unhandled | B::Contract | B::Line | B::CallLine | B::Wrap | B::Checked => unreachable!("made by the checker"),
            B::Snap => unreachable!("see snap"),
            B::Globals => Ty::Struct(self.gstruct.unwrap()),
            B::Conc => self.conc_builtin(a, hint),
            B::Delete => {
                self.expr(&mut a[0], None);
                self.delete(&a[0]);
                Ty::Void
            }
            B::Print | B::Str => {
                self.expr(&mut a[0], None);
                if let Ty::Param(..) = a[0].ty {
                    self.need(&a[0].ty.clone(), "eq", &format!("`{n}`"), a[0].sp);
                }
                if let Ty::Handle(..) = a[0].ty {
                    let m = format!("`{n}` does not work on {}: tasks, channels, mutexes, atomics, rings and graphs have no text", self.name(&a[0].ty));
                    self.err("FDG0012", a[0].sp, m);
                    return if b == B::Print { Ty::Void } else { Ty::Str };
                }
                let bytes = b == B::Str && matches!(&a[0].ty, Ty::Arr(t) if **t == Ty::U8);
                if !bytes && matches!(a[0].ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0) | Ty::Void | Ty::Ptr | Ty::Obj | Ty::Fn(..)) {
                    let also = if b == B::Str { " (or [u8], for its bytes)" } else { "" };
                    let hint = if a[0].ty == Ty::Ptr { "; `c.text(p)` reads a C text, `c.is_null(p)` checks for null".to_string() } else { self.advice(&a[0].ty).to_string() };
                    let m = format!("`{n}` takes int, f64, bool or str{also}, found {}{hint}", self.name(&a[0].ty));
                    self.err("FDG0006", a[0].sp, m);
                }
                if b == B::Print { Ty::Void } else { Ty::Str }
            }
            B::Len => {
                self.expr(&mut a[0], None);
                if !matches!(a[0].ty, Ty::Arr(_) | Ty::Map(..) | Ty::Str | Ty::Err | Ty::Handle(ATOMICS | RING, _)) {
                    self.err("FDG0006", a[0].sp, format!("`len` takes an array, map or str, found {}", self.name(&a[0].ty)));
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
                            self.err("FDG0006", a[0].sp, format!("`push` needs an array, found {}", self.name(&t)));
                        }
                    }
                }
                Ty::Void
            }
            B::Pop => {
                self.expr(&mut a[0], None);
                match a[0].ty.clone() {
                    Ty::Arr(t) => t.val(),
                    Ty::Err => Ty::Err,
                    t => {
                        self.err("FDG0006", a[0].sp, format!("`pop` needs an array, found {}", self.name(&t)));
                        Ty::Err
                    }
                }
            }
            B::Array => {
                self.want(&mut a[0], &Ty::Int, "the array size");
                match hint {
                    Some(Ty::Arr(t)) => {
                        self.want(&mut a[1], t, "the array value");
                        self.one_for_all(&a[0], &a[1], true);
                        return Ty::Arr(t.clone());
                    }
                    _ => self.expr(&mut a[1], None),
                }
                self.one_for_all(&a[0], &a[1], true);
                if a[1].ty == Ty::Void {
                    self.err("FDG0006", a[1].sp, "this call returns nothing");
                    return Ty::Err;
                }
                Ty::Arr(Box::new(a[1].ty.clone()))
            }
            B::I128 | B::U128 => {
                let t = if b == B::I128 { Ty::I128 } else { Ty::U128 };
                let number = matches!(a[0].k, EK::Int(0..) | EK::Huge(_));
                let hint = Some(if number { &t } else { &Ty::I128 }).filter(|_| !self.chooses_float(&a[0]));
                self.expr(&mut a[0], hint);
                if let Ty::Param(..) = a[0].ty {
                    self.need(&a[0].ty.clone(), "num", &format!("`{n}`"), a[0].sp);
                    return t;
                }
                if matches!(a[0].ty, Ty::Str | Ty::Float | Ty::F32 | Ty::Bool) {
                    return t;
                }
                // u128(x) of a negative number keeps the bits
                let to = if a[0].ty == Ty::U64 { &t } else { &Ty::I128 };
                self.widen(&mut a[0], to);
                if !a[0].ty.is_integer() && !has_err(&a[0].ty) {
                    self.err("FDG0006", a[0].sp, format!("`{n}` takes a number, bool or str, found {}", self.name(&a[0].ty)));
                }
                t
            }
            B::Int | B::Long | B::U64 | B::Float | B::F32 => {
                // u64(-1) keeps the bits, like u64(x)
                let t = match (b, &a[0].k) {
                    (B::U64, EK::Int(0..)) => Some(Ty::U64),
                    // all of it is then computed as a long; the arms of a choice may be floats
                    (B::U64 | B::Long, _) if !self.chooses_float(&a[0]) => Some(Ty::Long),
                    _ => None,
                };
                self.expr(&mut a[0], t.as_ref());
                if let Ty::Param(..) = a[0].ty {
                    self.need(&a[0].ty.clone(), "num", &format!("`{n}`"), a[0].sp);
                    return match b {
                        B::Int => Ty::Int,
                        B::Long => Ty::Long,
                        B::U64 => Ty::U64,
                        B::F32 => Ty::F32,
                        _ => Ty::Float,
                    };
                }
                if matches!(b, B::Long | B::U64) {
                    self.widen(&mut a[0], &Ty::Long);
                }
                if !a[0].ty.is_integer() && !matches!(a[0].ty, Ty::Float | Ty::F32 | Ty::Str | Ty::Bool | Ty::Err) {
                    self.err("FDG0006", a[0].sp, format!("`{n}` takes a number, bool or str, found {}", self.name(&a[0].ty)));
                }
                match b {
                    B::Int => Ty::Int,
                    B::Long => Ty::Long,
                    B::U64 => Ty::U64,
                    B::F32 => {
                        // f32(1.5) is a literal of its own
                        self.to_f32(&mut a[0]);
                        Ty::F32
                    }
                    _ => Ty::Float,
                }
            }
            B::Sqrt | B::Floor => {
                self.expr(&mut a[0], hint.filter(|t| **t == Ty::F32));
                let t = if a[0].ty == Ty::F32 { Ty::F32 } else { Ty::Float };
                self.same(&mut a[0], &t, &arg(1));
                t
            }
            B::Slice => {
                self.has |= has::INDEX;
                self.expr(&mut a[0], None);
                for x in a[1..].iter_mut() {
                    self.index(x);
                }
                match &a[0].ty {
                    Ty::Str | Ty::Arr(_) | Ty::Err => a[0].ty.clone(),
                    t => {
                        self.err("FDG0006", a[0].sp, format!("only a str or an array can be sliced, found {}", self.name(t)));
                        Ty::Err
                    }
                }
            }
            B::Insert => {
                let t = self.items(n, a);
                self.index(&mut a[1]);
                self.want(&mut a[2], &t, "the inserted value");
                Ty::Void
            }
            B::Chr => {
                self.want(&mut a[0], &Ty::Int, &arg(1));
                Ty::Str
            }
            B::Args => Ty::Arr(Box::new(Ty::Str)),
            B::ReadInput => Ty::Str,
            B::ReadFile | B::FileExists | B::IsInt | B::IsLong | B::IsFloat => {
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
            B::Abs => {
                self.expr(&mut a[0], hint.filter(|t| **t == Ty::F32));
                if let Ty::Param(..) = a[0].ty {
                    let t = a[0].ty.clone();
                    return if self.need(&t, "num", "`abs`", a[0].sp) { t } else { Ty::Err };
                }
                if !a[0].ty.is_integer() && !a[0].ty.is_float() && a[0].ty != Ty::Err {
                    self.err("FDG0006", a[0].sp, format!("`abs` takes a number, found {}", self.name(&a[0].ty)));
                    return Ty::Err;
                }
                a[0].ty.clone()
            }
            B::Min | B::Max | B::Sum if a.len() == 1 => {
                // sum(map(a, x => 0.5)) where an f32 is wanted: the function gives f32
                let t = if hint == Some(&Ty::F32) && matches!(a[0].k, EK::Call(_, _, _, Callee::Unresolved)) {
                    self.expr(&mut a[0], Some(&Ty::Arr(Box::new(Ty::F32))));
                    match &a[0].ty {
                        Ty::Arr(t) => (**t).clone(),
                        t => {
                            if !has_err(t) {
                                self.err("FDG0006", a[0].sp, format!("`{n}` needs an array, found {}", self.name(t)));
                            }
                            Ty::Err
                        }
                    }
                } else {
                    self.items(n, a)
                };
                let t = t.val();
                if let Ty::Param(..) = t {
                    if b == B::Sum {
                        self.err("FDG0006", a[0].sp, format!("`sum` of [{}] can be another type than {0} (ints add up to a long); add the items in a loop", self.name(&t)));
                        return Ty::Err;
                    }
                    return if self.need(&t, "ord", &format!("`{n}`"), a[0].sp) { t } else { Ty::Err };
                }
                if !t.is_integer() && !matches!(t, Ty::Float | Ty::F32 | Ty::Err) {
                    self.err("FDG0006", a[0].sp, format!("`{n}` takes [int] or [f64], found {}", self.name(&a[0].ty)));
                    return Ty::Err;
                }
                if b == B::Sum && t == Ty::Int { Ty::Long } else { t }
            }
            B::Min | B::Max => {
                let (x, y) = a.split_at_mut(1);
                let (x, y) = (&mut x[0], &mut y[0]);
                if is_literal(x) && !is_literal(y) {
                    self.expr(y, None);
                    self.expr(x, Some(&y.ty.clone()));
                } else if float_literal(x) && chooses(y) && !float_literal(y) {
                    // max(0.5, c ? a : b): an f64 would be a rule for each arm
                    self.expr(y, hint.filter(|t| **t == Ty::F32));
                    self.expr(x, Some(&y.ty.clone()));
                } else {
                    self.expr(x, hint.filter(|t| **t == Ty::F32));
                    self.expr(y, Some(&x.ty.clone()));
                }
                self.join(x, y);
                self.same_float(x, y);
                if let (Ty::Param(..), true) = (&x.ty, x.ty == y.ty) {
                    let t = x.ty.clone();
                    return if self.need(&t, "ord", &format!("`{n}`"), x.sp) { t } else { Ty::Err };
                }
                let d = |e: &Expr, m: String| Diag::new("FDG0006", e.sp, format!("`{n}` takes two values of the same number type, found {m}"));
                match (&x.ty, &y.ty) {
                    (a, b) if a == b && (a.is_integer() || a.is_float()) => return a.clone(),
                    (Ty::Int | Ty::Long, t @ (Ty::Float | Ty::F32)) => self.errs.push(self.conv(d(x, format!("int and {}", self.name(t))), x, t)),
                    (t @ (Ty::Float | Ty::F32), Ty::Int | Ty::Long) => self.errs.push(self.conv(d(y, format!("{} and int", self.name(t))), y, t)),
                    (Ty::F32, Ty::Float) => self.errs.push(self.conv(d(x, "f32 and f64".into()), x, &Ty::Float)),
                    (Ty::Float, Ty::F32) => self.errs.push(self.conv(d(y, "f64 and f32".into()), y, &Ty::Float)),
                    (a, b) if has_err(a) || has_err(b) => {}
                    (a, b) if a.is_integer() && b.is_integer() => self.errs.push(d(y, format!("{} and {}", self.name(a), self.name(b)))),
                    (Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32, t) => self.errs.push(d(y, self.name(t))),
                    (t, _) => self.errs.push(d(x, self.name(t))),
                }
                Ty::Err
            }
            B::Sort => {
                self.expr(&mut a[0], None);
                if let Ty::Arr(t) = &a[0].ty {
                    if let Ty::Param(..) = **t {
                        self.need(&t.clone(), "ord", "`sort`", a[0].sp);
                        return Ty::Void;
                    }
                }
                if !matches!(&a[0].ty, Ty::Arr(t) if t.val().is_integer() || matches!(t.val(), Ty::Float | Ty::F32 | Ty::Str)) && !has_err(&a[0].ty) {
                    self.err("FDG0006", a[0].sp, format!("`sort` takes [int], [f64] or [str], found {}; for other arrays use sort_by(items, x => key)", self.name(&a[0].ty)));
                }
                Ty::Void
            }
            B::SortBy => {
                let t = self.items(n, a);
                let f = &mut a[1];
                let (two, user) = match &f.k {
                    EK::Fun(ps, _) => (ps.len() == 2, None),
                    EK::Var(g, _) if self.is_local(g) => {
                        let l = self.scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|l| l.name == *g).unwrap();
                        (matches!(&self.locals[l.id], Ty::Fn(ps, _) if ps.len() == 2), None)
                    }
                    EK::Var(g, _) => match (self.funcs.get(g), self.gfuncs.get(g)) {
                        (Some(g), _) => (g.1.len() == 2, Some(g.0)),
                        (None, Some(&t)) => (self.gen.funcs[t].1.params.len() == 2, None),
                        _ => (false, None),
                    },
                    _ => (false, None),
                };
                let direct = !t.small() && !t.is_float() && t.size() >= 4;
                let ps = if two { vec![t.clone(), t] } else { vec![t] };
                let r = self.inline(n, f, &ps, None);
                let ok = if two { r == Ty::Bool } else { r.is_integer() && !r.is_128() || matches!(r, Ty::Float | Ty::F32 | Ty::Str) || matches!(r, Ty::Param(..)) && self.need(&r, "ord", "a key of `sort_by`", f.sp) };
                if !ok && !has_err(&r) {
                    let what = if two { "(a, b) => bool, true when a comes before b" } else { "x => key, where the key is int, f64 or str" };
                    self.err("FDG0006", f.sp, format!("`sort_by` needs {what}; this function gives {}", self.name(&r)));
                }
                if let (true, Some(i), true) = (two, user, direct) {
                    if matches!(&f.k, EK::Fun(_, b) if matches!(&b.k, EK::Call(_, _, a, _) if a.iter().all(|x| matches!(x.k, EK::Var(..))))) {
                        f.k = EK::Func(i); // the runtime can call this one itself
                    }
                }
                Ty::Void
            }
            B::Filter | B::Any | B::All | B::Count | B::Map | B::Sum => {
                if matches!(a[0].k, EK::Fun(..)) && !matches!(a[1].k, EK::Fun(..)) {
                    // Python's order
                    let sp = a[0].sp.to(a[1].sp);
                    let fix = format!("{}, {}", self.text(a[1].sp), self.text(a[0].sp));
                    self.errs.push(Diag::new("FDG0003", sp, format!("`{n}` takes the array first: {n}(items, x => ...)")).fix(sp.s, sp.e, fix));
                    a.swap(0, 1);
                }
                self.expr(&mut a[0], None);
                if matches!(&a[1].k, EK::Fun(ps, _) if ps.len() == 1) {
                    if let Some(item) = self.stream_item(&a[0].ty) {
                        // one pass over a stream instead of an array: `fold` in src/check/stream.rs
                        self.fold = Some((b, item));
                        return Ty::Err;
                    }
                }
                let t = self.items_checked(n, a);
                let hint = match hint {
                    Some(Ty::Arr(h)) if b == B::Map => Some(&**h),
                    Some(h @ Ty::F32) if b == B::Sum => Some(h), // sum(a, x => 0.5) of f32
                    _ => None,
                };
                let mut r = self.inline(n, &mut a[1], &[t], hint.map(|t| t.val()).as_ref());
                if let EK::Fun(_, body) = &mut a[1].k {
                    match (b, hint) {
                        (B::Map, Some(t)) if r != Ty::Void && !has_err(&r) => {
                            self.same(body, t, "the value of this function");
                            return Ty::Arr(Box::new(t.clone()));
                        }
                        (B::Sum, Some(t)) if r == Ty::Float => {
                            self.same(body, t, "the value of this function");
                            r = body.ty.clone();
                        }
                        (B::Sum, _) if r == Ty::Int => {
                            self.widen(body, &Ty::Long);
                            r = Ty::Long;
                        }
                        _ => {}
                    }
                }
                let at = match &a[1].k {
                    EK::Fun(_, body) => body.sp,
                    _ => a[1].sp,
                };
                match b {
                    B::Map => {
                        if r == Ty::Void {
                            self.err("FDG0006", at, "this call returns nothing; use a `for` loop");
                            return Ty::Err;
                        }
                        return if r == Ty::Err { Ty::Err } else { Ty::Arr(Box::new(r)) };
                    }
                    B::Sum => {
                        if !r.is_integer() && !r.is_float() && !has_err(&r) {
                            self.err("FDG0006", at, format!("`sum` adds int or f64 values, found {}", self.name(&r)));
                            return Ty::Err;
                        }
                        return r;
                    }
                    _ => {}
                }
                if r != Ty::Bool && !has_err(&r) {
                    self.err("FDG0006", at, format!("`{n}` needs a function that gives bool, found {}", self.name(&r)));
                }
                match b {
                    B::Filter => a[0].ty.clone(),
                    B::Count => Ty::Int,
                    _ => Ty::Bool,
                }
            }
            B::Range => {
                self.want(&mut a[0], &Ty::Int, &arg(1));
                self.want(&mut a[1], &Ty::Int, &arg(2));
                Ty::Arr(Box::new(Ty::Int))
            }
            B::Reverse => {
                self.items(n, a);
                Ty::Void
            }
            B::Hash => {
                self.expr(&mut a[0], None);
                let t = a[0].ty.clone();
                if let Ty::Param(..) = t {
                    self.need(&t, "key", "`hash`", a[0].sp);
                } else if !matches!(t, Ty::Int | Ty::Long | Ty::U64 | Ty::Str | Ty::Enum(_, 1..) | Ty::Err) {
                    self.err("FDG0006", a[0].sp, format!("`hash` takes an int, long, u64, str or an enum without values, found {}", self.name(&t)));
                }
                Ty::Long
            }
            B::Unique => {
                let t = self.items(n, a);
                if let Ty::Param(..) = t {
                    self.need(&t, "key", "`unique`", a[0].sp);
                    return a[0].ty.clone();
                }
                if (!t.val().is_integer() || t.is_128()) && !matches!(t, Ty::Str | Ty::Enum(_, 1..)) && !has_err(&t) {
                    self.err("FDG0006", a[0].sp, format!("`unique` takes [int] or [str], found {}", self.name(&a[0].ty)));
                    return Ty::Err;
                }
                a[0].ty.clone()
            }
            B::Contains | B::Find => {
                self.expr(&mut a[0], None);
                match a[0].ty.clone() {
                    Ty::Str => self.want(&mut a[1], &Ty::Str, &arg(2)),
                    Ty::Arr(t) if matches!(*t, Ty::Param(..)) => {
                        self.need(&t, "eq", &format!("`{n}`"), a[0].sp);
                        self.want(&mut a[1], &t, &arg(2));
                    }
                    Ty::Arr(t) if matches!(t.val(), Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Str | Ty::Enum(_, 1..) | Ty::Err) => {
                        let t = t.val();
                        self.want(&mut a[1], if t == Ty::Int { &Ty::Long } else { &t }, &arg(2)); // looks for any integer
                    }
                    t => {
                        self.expr(&mut a[1], None);
                        if !has_err(&t) {
                            let mut d = Diag::new("FDG0006", a[0].sp, format!("`{n}` takes a str or an array of int, f64, bool or str, found {}", self.name(&t)));
                            match t {
                                Ty::Map(..) if b == B::Contains => {
                                    d.msg = "`contains` does not take a map; use has(m, key)".into();
                                    let sp = a[0].sp.to(a[1].sp);
                                    d = d.fix(nsp.s, sp.e, format!("has({}", self.text(sp)));
                                }
                                Ty::Arr(_) if b == B::Contains => d.msg += "; use any(items, x => ...)",
                                _ => {}
                            }
                            self.errs.push(d);
                        }
                    }
                }
                if b == B::Find { Ty::Int } else { Ty::Bool }
            }
            B::Replace | B::Trim | B::Upper | B::Lower | B::StartsWith | B::EndsWith => {
                for (k, x) in a.iter_mut().enumerate() {
                    self.want(x, &Ty::Str, &arg(k + 1));
                }
                if matches!(b, B::StartsWith | B::EndsWith) { Ty::Bool } else { Ty::Str }
            }
            B::Copy => {
                self.expr(&mut a[0], None);
                if !matches!(a[0].ty, Ty::Arr(_) | Ty::Map(..) | Ty::Err) {
                    self.err("FDG0006", a[0].sp, format!("`copy` takes an array or a map, found {}", self.name(&a[0].ty)));
                    return Ty::Err;
                }
                a[0].ty.clone()
            }
            B::Split => {
                self.want(&mut a[0], &Ty::Str, &arg(1));
                self.want(&mut a[1], &Ty::Str, &arg(2));
                Ty::Arr(Box::new(Ty::Str))
            }
            B::Join => {
                self.want(&mut a[0], &Ty::Arr(Box::new(Ty::Str)), &arg(1));
                self.want(&mut a[1], &Ty::Str, &arg(2));
                Ty::Str
            }
            B::Has | B::Get | B::Remove | B::Keys => {
                self.expr(&mut a[0], None);
                if let (B::Remove, Ty::Arr(t)) = (b, &a[0].ty) {
                    let t = t.val();
                    self.index(&mut a[1]);
                    return t;
                }
                let Ty::Map(k, v) = a[0].ty.clone() else {
                    if !has_err(&a[0].ty) {
                        let what = if b == B::Remove { "a map or an array" } else { "a map" };
                        self.err("FDG0006", a[0].sp, format!("`{n}` needs {what}, found {}", self.name(&a[0].ty)));
                    }
                    for x in &mut a[1..] {
                        self.expr(x, None);
                    }
                    return if b == B::Has { Ty::Bool } else if b == B::Remove { Ty::Void } else { Ty::Err };
                };
                if b != B::Keys {
                    self.want(&mut a[1], &k, "the map key");
                }
                if b == B::Get {
                    self.want(&mut a[2], &v.val(), "the default value");
                }
                match b {
                    B::Has => Ty::Bool,
                    B::Get => v.val(),
                    B::Remove => Ty::Void,
                    _ => Ty::Arr(k),
                }
            }
        }
    }
}

/// A type written where a value stands: `User`, `[User]`, `{str: User}`, `Box[User]`.
fn type_of(e: &Expr) -> Option<TyEx> {
    match &e.k {
        EK::Var(n, _) => Some(TyEx::Name(n.clone(), e.sp)),
        // a type of another file: shapes.Circle
        EK::Field(x, n, _, _) if matches!(&x.k, EK::Var(..)) => {
            let EK::Var(m, _) = &x.k else { return None };
            Some(TyEx::Name(format!("{m}.{n}"), e.sp))
        }
        EK::Call(n, _, a, Callee::Unresolved) if n == "?" && a.len() == 1 => Some(TyEx::Opt(Box::new(type_of(&a[0])?), e.sp)),
        // an instance of a generic struct; types are written with a capital
        EK::Index(g, a) => match type_of(g)? {
            TyEx::Name(n, sp) if n.rsplit('.').next().is_some_and(|n| n.starts_with(|c: char| c.is_ascii_uppercase())) => Some(TyEx::Gen(n, sp, vec![type_of(a)?])),
            _ => None,
        },
        EK::Array(a) if a.len() == 1 => Some(TyEx::Arr(Box::new(type_of(&a[0])?))),
        EK::Map(m) if m.len() == 1 => Some(TyEx::Map(Box::new(type_of(&m[0].0)?), m[0].0.sp, Box::new(type_of(&m[0].1)?))),
        _ => None,
    }
}

/// The words for a missing value: `none`, and those of other languages.
const NONES: &[&str] = &["none", "null", "nil", "None", "NULL", "nullptr", "undefined"];
fn is_none(e: &Expr) -> bool {
    matches!(&e.k, EK::Var(n, _) if NONES.contains(&n.as_str()))
}
/// A call of the name `n` that the checker turns into something else.
fn is_call(e: &Expr, n: &str) -> bool {
    matches!(&e.k, EK::Call(m, _, _, Callee::Unresolved) if m == n)
}

/// The kind of handle a generic type name stands for: task[T], chan[T], mutex[T] (spec/concurrency.md).
pub(crate) fn handle_kind(n: &str) -> Option<u8> {
    match n {
        "task" => Some(TASK),
        "chan" => Some(CHAN),
        "mutex" => Some(MUTEX),
        "atomic" => Some(ATOMIC),
        "atomics" => Some(ATOMICS),
        "ring" => Some(RING),
        "graph" => Some(GRAPH),
        "shared_ptr" => Some(SHARED_PTR),
        _ => None,
    }
}
fn contains_shared_ptr(c: &Checker, t: &Ty, seen: &mut Vec<Ty>) -> bool {
    if seen.contains(t) { return false; }
    seen.push(t.clone());
    let mut has = |t: &Ty| contains_shared_ptr(c, t, seen);
    match t {
        Ty::Handle(SHARED_PTR, _) => true,
        Ty::Arr(x) | Ty::Handle(_, x) => has(x),
        Ty::Map(k, v) => has(k) || has(v),
        Ty::Fn(args, ret) => args.iter().any(&mut has) || has(ret),
        Ty::Struct(i) => c.structs.get(*i).is_some_and(|s| s.1.iter().any(|f| has(&f.1))),
        Ty::Enum(i, 0) => c.enums.get(*i).is_some_and(|e| e.1.iter().any(|v| v.1.iter().any(&mut has))),
        _ => false,
    }
}
fn has_err(t: &Ty) -> bool {
    match t {
        Ty::Err => true,
        Ty::Arr(t) => has_err(t),
        Ty::Fn(ps, r) => ps.iter().any(has_err) || has_err(r),
        Ty::Map(k, v) => has_err(k) || has_err(v),
        Ty::Handle(_, t) => has_err(t),
        _ => false,
    }
}
/// `s[i]` of a str
fn is_byte(e: &Expr) -> bool {
    matches!(&e.k, EK::Index(a, _) if a.ty == Ty::Str)
}
/// The first part of an expression that a constant cannot contain.
fn not_const(e: &Expr) -> Option<Span> {
    match &e.k {
        EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => None,
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) => not_const(x),
        EK::Bin(_, l, r) => not_const(l).or_else(|| not_const(r)),
        EK::Field(x, ..) if matches!(x.k, EK::Var(..)) => None, // Shape.Empty, target.os
        _ if crate::cfg::feature_call(e).is_some() => None,
        _ => Some(e.sp),
    }
}
/// `v` as a `ty`: a long and u64 wrap.
fn fit(v: i128, ty: &Ty) -> Result<i128, &'static str> {
    match ty {
        Ty::Int if v != v as i32 as i128 => Err("this constant does not fit in int; give it a type: const NAME: long = ..."),
        Ty::U64 => Ok(v as u64 as i128),
        Ty::Long => Ok(v as i64 as i128),
        _ => Ok(v), // an i128 or the bits of a u128
    }
}
/// Does the constant expression use a value whose check failed?
fn uses_err(e: &Expr) -> bool {
    has_err(&e.ty)
        || match &e.k {
            EK::Bin(_, l, r) => uses_err(l) || uses_err(r),
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) => uses_err(x),
            _ => false,
        }
}

/// The value of a checked constant, computed exactly as at run time: an f32 is rounded after each operation. (f64 has
/// more than twice the digits of f32, so rounding the f64 result gives the f32 result.)
fn fold(e: &Expr, m: &Modes) -> Result<EK, &'static str> {
    Ok(match fold_wide(e, m)? {
        EK::Float(v) if e.ty == Ty::F32 => EK::Float(v as f32 as f64),
        k => k,
    })
}
fn fold_wide(e: &Expr, m: &Modes) -> Result<EK, &'static str> {
    let (op, l, r) = match &e.k {
        EK::Widen(x) => return fold(x, m),
        EK::Inv(x) => {
            let EK::Int(v) = fold(x, m)? else { unreachable!() };
            return Ok(EK::Int(fit(!v, &e.ty)?));
        }
        EK::Neg(x) => {
            return Ok(match fold(x, m)? {
                EK::Int(v) => EK::Int(match crate::wrap::constant(m, e, Op::Sub, 0, v)? {
                    Some(v) => v,
                    None => fit(v.wrapping_neg(), &e.ty)?,
                }),
                EK::Float(v) => EK::Float(-v),
                k => k,
            })
        }
        EK::Not(x) => return Ok(if let EK::Bool(v) = fold(x, m)? { EK::Bool(!v) } else { unreachable!() }),
        EK::Bin(op, l, r) => (*op, l, r),
        k => return Ok(k.clone()),
    };
    let l0 = l;
    let l = fold(l, m)?;
    match (op, &l) {
        (Op::And, EK::Bool(false)) | (Op::Or, EK::Bool(true)) => return Ok(l),
        (Op::And | Op::Or, _) => return fold(r, m),
        _ => {}
    }
    fn cmp<T: PartialOrd>(op: Op, a: T, b: T) -> EK {
        EK::Bool(match op {
            Op::Eq => a == b,
            Op::Ne => a != b,
            Op::Lt => a < b,
            Op::Le => a <= b,
            Op::Gt => a > b,
            _ => a >= b,
        })
    }
    Ok(match (l, fold(r, m)?) {
        (EK::Int(a), EK::Int(b)) if op.is_cmp() && l0.ty == Ty::U128 => cmp(op, a as u128, b as u128),
        (EK::Int(a), EK::Int(b)) if op.is_cmp() => cmp(op, a, b),
        (EK::Float(a), EK::Float(b)) if op.is_cmp() => cmp(op, a, b),
        (EK::Variant(_, a, _), EK::Variant(_, b, _)) => cmp(op, a, b),
        (EK::Str(a), EK::Str(b)) if op.is_cmp() => cmp(op, a, b),
        (EK::Bool(a), EK::Bool(b)) => cmp(op, a, b),
        (EK::Str(a), EK::Str(b)) => EK::Str(a + &b),
        (EK::Float(a), EK::Float(b)) => EK::Float(match op {
            Op::Add => a + b,
            Op::Sub => a - b,
            Op::Mul => a * b,
            _ => a / b,
        }),
        (EK::Int(a), EK::Int(b)) => {
            let bits = if e.ty == Ty::Int { 31 } else if e.ty.is_128() { 127 } else { 63 };
            let least = if e.ty == Ty::I128 { i128::MIN } else { e.ty.rg().0 as i128 };
            let big = e.ty == Ty::U128;
            if let Some(v) = crate::wrap::constant(m, e, op, a, b)? {
                return Ok(EK::Int(v));
            }
            let v = match op {
                Op::Add => a.wrapping_add(b),
                Op::Sub => a.wrapping_sub(b),
                Op::Mul => a.wrapping_mul(b),
                Op::Div | Op::Rem if b == 0 || b == -1 && a == least && !big => return Err("this constant divides by zero or overflows"),
                Op::Div if big => (a as u128 / b as u128) as i128,
                Op::Rem if big => (a as u128 % b as u128) as i128,
                Op::Shr if big => (a as u128 >> (b & bits)) as i128,
                Op::Div => a / b,
                Op::Rem => a % b,
                Op::BitAnd => a & b,
                Op::BitOr => a | b,
                Op::BitXor => a ^ b,
                Op::Shl if e.ty == Ty::Int => ((a as i32) << (b & bits)) as i128,
                Op::Shl => a << (b & bits),
                _ => a >> (b & bits),
            };
            EK::Int(fit(v, &e.ty)?)
        }
        _ => unreachable!(),
    })
}

/// What is wrong with a regex pattern, by the engine of the module (std/regex.c), or None.
fn regex_error(p: &str) -> Option<String> {
    type F = unsafe extern "C" fn(*const std::os::raw::c_char, i64) -> *const std::os::raw::c_char;
    let f = crate::stdlib::STD_SYMS.iter().find(|s| s.0 == "fdg_regex_error")?.1;
    let c = std::ffi::CString::new(p).ok()?;
    // SAFETY: f is `const char *fdg_regex_error(const char *, int64_t)`; c ends in a zero byte, and so does the
    // static or thread-local text that it returns.
    let e = unsafe { std::ffi::CStr::from_ptr(std::mem::transmute::<unsafe extern "C" fn(), F>(f)(c.as_ptr(), p.len() as i64)) };
    let e = e.to_string_lossy();
    (!e.is_empty()).then(|| e.into_owned())
}
