//! Conditional compilation (spec/conditional.md): the target and the features of a build, `target.os`,
//! `target.arch` and `feature("name")` in conditions, and the top-level `if` that keeps only the items of the
//! branch that holds. The command line sets them once (`--feature gpu`), before any file is read.
use crate::ast::*;
use crate::diag::Span;
use std::sync::RwLock;

#[derive(Clone, Default)]
struct Cfg {
    os: Option<String>,
    arch: Option<String>,
    features: Vec<String>,
}
static CFG: RwLock<Cfg> = RwLock::new(Cfg { os: None, arch: None, features: vec![] });

/// The names that `target.` takes.
pub const KEYS: &[&str] = &["os", "arch"];

/// Set the features of this build, and the target when it is not this machine.
pub fn set(features: Vec<String>, os: Option<String>, arch: Option<String>) {
    *CFG.write().unwrap() = Cfg { os, arch, features };
}
/// The operating system of the target: macos, linux, windows (later ios, android, wasm).
pub fn os() -> String {
    CFG.read().unwrap().os.clone().unwrap_or_else(|| std::env::consts::OS.to_string())
}
/// The processor of the target: arm64 or x86_64.
pub fn arch() -> String {
    CFG.read().unwrap().arch.clone().unwrap_or_else(|| match std::env::consts::ARCH {
        "aarch64" => "arm64".into(),
        a => a.into(),
    })
}
pub fn feature(n: &str) -> bool {
    CFG.read().unwrap().features.iter().any(|f| f == n)
}
/// The value of `target.k`.
pub fn key(k: &str) -> Option<String> {
    match k {
        "os" => Some(os()),
        "arch" => Some(arch()),
        _ => None,
    }
}

/// `target.k` as written: the key, if `e` is one.
pub fn target_key(e: &Expr) -> Option<&str> {
    match &e.k {
        EK::Field(x, k, ..) if matches!(&x.k, EK::Var(t, _) if t == "target") => Some(k),
        EK::Var(n, _) => n.strip_prefix("target."),
        _ => None,
    }
}
/// `feature("name")` as written: the name, or an error when the argument is no literal.
pub fn feature_call(e: &Expr) -> Option<Result<&str, Span>> {
    match &e.k {
        EK::Call(n, _, a, Callee::Unresolved) if n == "feature" => Some(match a.as_slice() {
            [Expr { k: EK::Str(s), .. }] => Ok(s),
            _ => Err(e.sp),
        }),
        _ => None,
    }
}

enum V {
    B(bool),
    S(String),
}
/// The value of the condition of a top-level `if`, which may use only `target.os`, `target.arch`, `feature("x")`,
/// literals, `==`, `!=`, `!`, `&&` and `||`.
pub fn eval(e: &Expr) -> Result<bool, (Span, String)> {
    match val(e)? {
        V::B(b) => Ok(b),
        V::S(_) => Err((e.sp, "the condition of `if` is a bool: target.os == \"macos\"".into())),
    }
}
fn val(e: &Expr) -> Result<V, (Span, String)> {
    if let Some(k) = target_key(e) {
        return key(k).map(V::S).ok_or_else(|| (e.sp, format!("there is no `target.{k}`; there are target.{}", KEYS.join(", target."))));
    }
    if let Some(f) = feature_call(e) {
        return f.map(|n| V::B(feature(n))).map_err(|sp| (sp, "feature takes a name in quotes: feature(\"gpu\")".into()));
    }
    match &e.k {
        EK::Bool(b) => Ok(V::B(*b)),
        EK::Str(s) => Ok(V::S(s.clone())),
        EK::Not(x) => match val(x)? {
            V::B(b) => Ok(V::B(!b)),
            V::S(_) => Err((x.sp, "`!` needs a bool".into())),
        },
        EK::Bin(op @ (Op::And | Op::Or | Op::Eq | Op::Ne), l, r) => match (val(l)?, val(r)?, op) {
            (V::B(a), V::B(b), Op::And) => Ok(V::B(a && b)),
            (V::B(a), V::B(b), Op::Or) => Ok(V::B(a || b)),
            (V::B(a), V::B(b), Op::Eq) => Ok(V::B(a == b)),
            (V::B(a), V::B(b), _) => Ok(V::B(a != b)),
            (V::S(a), V::S(b), Op::Eq) => Ok(V::B(a == b)),
            (V::S(a), V::S(b), Op::Ne) => Ok(V::B(a != b)),
            _ => Err((e.sp, "compare a str with a str and a bool with a bool".into())),
        },
        _ => Err((e.sp, "a top-level `if` can use only target.os, target.arch, feature(\"name\"), literals, ==, !=, !, && and ||".into())),
    }
}
