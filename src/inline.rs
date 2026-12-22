//! Calls into standard modules as cheap as calls in C (release builds).
//! - A release build cuts the program's C into units (cgen.rs). The C of the standard modules, std/*.c, is a
//!   unit of its own, whose functions other units can only call. A module whose C has the line `// fdg: inline`
//!   is also copied into every unit, with its `fdg_` functions `static inline`: clang drops what a unit does not
//!   use and inlines the rest, as within one C program. Such a module keeps its state in variables declared
//!   `FDG_SHARED`: defined in the module's own unit (FDG_HOME), `extern` in the copies, `static` elsewhere.
//!   Big modules (unicode's tables, regex) are not copied: every unit would compile them again.
//! - With one file (`--emit-c`) all module C is in it, `static inline` as well.
//! - `fledge run` and `fledge build` (Cranelift) inline calls of `leaf` functions of standard modules, such as
//!   random.int, which checks its arguments and calls C: see `inline` in clif.rs. random's generator step itself
//!   is code there (`random` in clif.rs), on the state of std/random.c.
//! - Module C that takes a str and its length gets the bytes in place (`in_place`): no copy, nothing to free.
//! - An `extern fn` of a function of C's libm (sin, pow, ceil, ...) with the types of <math.h> calls it by its
//!   own name, so clang knows it: it computes `exp(x)` once for two calls, and `ceil` or `trunc` in one
//!   instruction. Not sin and cos: clang would join them into one sincos call, whose last bit differs on macOS
//!   (__sincosf_stret), and every mode must give the same bits (spec/numbers.md).
use crate::ast::{Callee, Expr, Ext, Prog, Stmt, Ty, EK, SK};

/// Functions of <math.h> on doubles, and their float versions with `f` at the end.
const LIBM: &[(&str, usize)] = &[
    ("tan", 1), ("asin", 1), ("acos", 1), ("atan", 1), ("atan2", 2),
    ("sinh", 1), ("cosh", 1), ("tanh", 1), ("asinh", 1), ("acosh", 1), ("atanh", 1),
    ("exp", 1), ("exp2", 1), ("expm1", 1), ("log", 1), ("log2", 1), ("log10", 1), ("log1p", 1),
    ("pow", 2), ("sqrt", 1), ("cbrt", 1), ("hypot", 2), ("fabs", 1), ("fmod", 2), ("fmin", 2), ("fmax", 2),
    ("ceil", 1), ("floor", 1), ("trunc", 1), ("round", 1), ("rint", 1), ("nearbyint", 1), ("copysign", 2),
    ("erf", 1), ("erfc", 1), ("tgamma", 1), ("lgamma", 1),
];

/// Is this the libm function of the same name, with the same types? Then C code may call it as declared by <math.h>.
pub fn libm(x: &Ext) -> bool {
    let (name, t) = match x.sym.strip_suffix('f') {
        Some(n) if LIBM.iter().any(|m| m.0 == n) => (n, Ty::F32),
        _ => (x.sym.as_str(), Ty::Float),
    };
    LIBM.iter().any(|m| m.0 == name && m.1 == x.params.len()) && x.ret == t && x.params.iter().all(|p| *p == t)
}

/// sin and cos of libm under names of their own (see `libm`), and those of std/math.c (see `sincos`), but without
/// side effects all the same: C may compute sin(x) once for two calls, and move it out of a loop.
pub fn pure(x: &Ext) -> bool {
    let t = if x.sym.ends_with('f') { Ty::F32 } else { Ty::Float };
    ["sin", "cos", "sinf", "cosf", "fdg_math_sin2", "fdg_math_cos2", "fdg_math_sin2f", "fdg_math_cos2f"].contains(&x.sym.as_str())
        && x.params.len() == 1 && x.params[0] == t && x.ret == t
}

/// `math.sin(x)` and `math.cos(x)` of the same `x` in one function both call std/math.c, which gets the two from one
/// call of the system where it has one (macOS): a release build makes that call once. Done before all backends, so
/// every mode gives the same bits (spec/modules/math.md).
pub fn sincos(p: &mut Prog) {
    let find = |p: &Prog, sym: &str| {
        p.funcs.iter().position(|f| f.ext.as_ref().is_some_and(|x| x.sym == sym) && p.std_at(f.sp) == Some("math"))
    };
    let names = [("sin", "cos", "fdg_math_sin2", "fdg_math_cos2"), ("sinf", "cosf", "fdg_math_sin2f", "fdg_math_cos2f")];
    let pairs: Vec<[usize; 4]> = names.iter().filter_map(|n| Some([find(p, n.0)?, find(p, n.1)?, find(p, n.2)?, find(p, n.3)?])).collect();
    let new_names: Vec<[String; 2]> = pairs.iter().map(|q| [p.funcs[q[2]].name.clone(), p.funcs[q[3]].name.clone()]).collect();
    for f in p.funcs.iter_mut().filter(|f| f.ext.is_none()) {
        for (q, nn) in pairs.iter().zip(&new_names) {
            let (mut sins, mut coss) = (std::collections::HashSet::new(), std::collections::HashSet::new());
            crate::conc::each_expr_mut(&mut f.body, &mut |e| {
                if let EK::Call(_, _, a, Callee::User(g)) = &e.k {
                    if let (true, Some(k)) = (a.len() == 1, a.first().and_then(key)) {
                        if *g == q[0] { sins.insert(k); } else if *g == q[1] { coss.insert(k); }
                    }
                }
            });
            if sins.is_disjoint(&coss) {
                continue;
            }
            crate::conc::each_expr_mut(&mut f.body, &mut |e| {
                if let EK::Call(name, _, a, Callee::User(g)) = &mut e.k {
                    if (*g == q[0] || *g == q[1]) && a.len() == 1 && a.first().and_then(key).is_some_and(|k| sins.contains(&k) && coss.contains(&k)) {
                        let i = (*g == q[1]) as usize;
                        *g = q[2 + i];
                        *name = nn[i].clone();
                    }
                }
            });
        }
    }
}
/// The same text for the same value: locals, numbers and arithmetic on them; None for anything else.
fn key(e: &Expr) -> Option<String> {
    Some(match &e.k {
        EK::Var(_, i) => format!("v{i}"),
        EK::Float(v) => format!("f{}", v.to_bits()),
        EK::Int(v) => format!("i{v}"),
        EK::Neg(x) => format!("-({})", key(x)?),
        EK::Widen(x) => format!("w({})", key(x)?),
        EK::Field(x, _, _, i) => format!("({}).{i}", key(x)?),
        EK::Bin(op, a, b) => format!("({}{op:?}{})", key(a)?, key(b)?),
        _ => return None,
    })
}

/// The C of a standard module for the program's C file: every `fdg_` function (found as build.rs finds them:
/// a line that starts with its return type) becomes `static inline`.
pub fn private(code: &str) -> String {
    let mut o = String::with_capacity(code.len() + 1024);
    for l in code.lines() {
        if names_fdg(l) {
            o.push_str("static inline ");
        }
        o.push_str(l);
        o.push('\n');
    }
    o
}

/// The C for the front of each unit: copies of the modules of the program marked `// fdg: inline`.
pub fn copies(p: &Prog) -> String {
    let mut o = String::new();
    for (name, code) in crate::stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        if code.lines().any(|l| l.trim_end() == "// fdg: inline") {
            o += &format!("// std/{name}.c, a copy\n{}", private(code));
        }
    }
    o
}

/// Does each unit that calls function `i` of the program get a copy of it, so that clang can inline it?
/// Small functions of standard modules do, and those of the shader prelude: they wrap C or do a little work, so a
/// call costs as much.
/// `starts` are the lines before each file, as in `Prog::files`; `size` is the length of its C.
pub fn copied(p: &Prog, std: &[bool], i: usize, size: usize) -> bool {
    let f = &p.funcs[i];
    // also the vector operators of the shader prelude (shader/prelude.rs), which belongs to the main file
    (std[i] || f.name.starts_with("shader_")) && size < 2000 && f.name != "main" && !f.is_test
}

/// For each function: is it in a standard module? From the table of files in `Prog::files`.
pub fn in_std(p: &Prog) -> Vec<bool> {
    let files: Vec<(usize, bool)> = p.files.lines().filter_map(|l| Some((l.split(' ').next()?.parse().ok()?, l.contains(" \"<std>/")))).collect();
    p.funcs
        .iter()
        .map(|f| {
            let k = files.partition_point(|x| x.0 < f.sp.line);
            k > 0 && files[k - 1].1
        })
        .collect()
}

/// Is function `i` a small function of a standard module or the shader prelude without loops, which calls only C
/// (`extern fn`) and the prelude?
/// `std` as made by `in_std`.
pub fn leaf(p: &Prog, std: &[bool], i: usize) -> bool {
    let f = &p.funcs[i];
    let mut size = 0;
    f.ext.is_none() && !f.is_test && (std[i] || f.name.starts_with("shader_")) && stmts(p, &f.body, &mut size) && size <= 200
}
fn stmts(p: &Prog, b: &[Stmt], size: &mut usize) -> bool {
    b.iter().all(|s| {
        *size += 1;
        match &s.k {
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => expr(p, e, size),
            SK::Assign(l, _, r) => expr(p, l, size) && expr(p, r, size),
            SK::If(c, x, y) => expr(p, c, size) && stmts(p, x, size) && stmts(p, y, size),
            SK::Return(None) => true,
            _ => false,
        }
    })
}
fn expr(p: &Prog, e: &Expr, size: &mut usize) -> bool {
    *size += 1;
    let ok = match &e.k {
        // the vector operators of the shader prelude call each other, never in a circle
        EK::Call(_, _, _, Callee::User(f)) => p.funcs[*f].ext.is_some() || p.funcs[*f].name.starts_with("shader_"),
        EK::Call(_, _, _, Callee::Builtin(_)) | EK::Func(_) | EK::Match(_) | EK::Fun(..) | EK::Str(_) => false,
        _ => true,
    };
    let mut all = ok;
    crate::fast::parts(e, &mut |x| all = all && expr(p, x, size));
    all
}

/// Does parameter `k` of this C function get the bytes of a str in place, without a copy and a zero byte?
/// Only for C functions declared in a standard module, where a str is followed by its length: a long or u64 named
/// n, len, key_n and so on (tests/std_private.sh checks the names). That C reads n bytes and keeps no pointer.
/// Elsewhere, so in every program, C gets a copy that ends in a zero byte, whatever the parameters are called.
pub fn in_place(x: &Ext, k: usize) -> bool {
    x.sized.get(k) == Some(&true) && x.params[k] == Ty::Str && matches!(x.params.get(k + 1), Some(Ty::Long | Ty::U64))
}

/// Is C function `sym` defined in this C text by `private`, so that callers may use it by its name?
pub fn defines(c: &str, sym: &str) -> bool {
    c.contains(&format!(" {sym}(")) || c.contains(&format!("*{sym}("))
}

/// Does the line declare or define a function whose name starts with `fdg_`?
fn names_fdg(l: &str) -> bool {
    if l.starts_with(|c: char| c.is_whitespace() || "#/*}".contains(c)) || l.starts_with("static") || l.starts_with("typedef") || l.starts_with("extern") {
        return false;
    }
    let Some(open) = l.find('(') else { return false };
    let head = l[..open].trim_end();
    let name = &head[head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i + 1)..];
    // a return type before the name: not a call such as `fdg_x(1);` at the start of a line
    name.starts_with("fdg_") && head.len() > name.len() && !head.contains('=')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_functions() {
        let c = "int64_t fdg_a_b(int x) {\nstatic int rn(void) { return 0; }\nvoid fdg_a_c(void);\n    fdg_a_c();\nconst char *fdg_a_d(void) {\n";
        assert_eq!(private(c), "static inline int64_t fdg_a_b(int x) {\nstatic int rn(void) { return 0; }\nstatic inline void fdg_a_c(void);\n    fdg_a_c();\nstatic inline const char *fdg_a_d(void) {\n");
    }
    #[test]
    fn knows_libm() {
        let x = |s: &str, p: Vec<Ty>, r: Ty| Ext { sym: s.into(), params: p, ret: r, sized: vec![], by_value: false };
        assert!(libm(&x("tan", vec![Ty::Float], Ty::Float)));
        assert!(!libm(&x("sin", vec![Ty::Float], Ty::Float)));
        assert!(!libm(&x("cosf", vec![Ty::F32], Ty::F32)));
        assert!(libm(&x("atan2", vec![Ty::Float, Ty::Float], Ty::Float)));
        assert!(libm(&x("tanf", vec![Ty::F32], Ty::F32)));
        assert!(!libm(&x("tan", vec![Ty::Long], Ty::Float)));
        assert!(!libm(&x("pow", vec![Ty::Float], Ty::Float)));
        assert!(!libm(&x("fdg_random_int", vec![], Ty::Int)));
    }
}
