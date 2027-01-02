//! Turns vector types, operators, swizzles and the shader built-ins into structs and calls of the prelude
//! (prelude.rs), so that the ordinary checker and backends run them. Checks on the way that functions which
//! run on the GPU use only what a GPU has.
use super::*;
use crate::diag::{Diag, Span};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Calls `fe` on every expression and `ft` on every type written in `s`.
pub fn walk_stmt(s: &Stmt, fe: &mut dyn FnMut(&Expr), ft: &mut dyn FnMut(&TyEx)) {
    let block = |b: &Vec<Stmt>, fe: &mut dyn FnMut(&Expr), ft: &mut dyn FnMut(&TyEx)| b.iter().for_each(|s| walk_stmt(s, fe, ft));
    match &s.k {
        SK::Let(_, _, _, _, t, v, _) => {
            if let Some(t) = t {
                ft(t);
            }
            walk_expr(v, fe);
        }
        SK::Assign(a, _, b) => {
            walk_expr(a, fe);
            walk_expr(b, fe);
        }
        SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => walk_expr(e, fe),
        SK::If(c, a, b) => {
            walk_expr(c, fe);
            block(a, fe, ft);
            block(b, fe, ft);
        }
        SK::While(c, b) | SK::Each(_, _, c, b, _) => {
            walk_expr(c, fe);
            block(b, fe, ft);
        }
        SK::For(_, _, a, b, body, _) => {
            walk_expr(a, fe);
            walk_expr(b, fe);
            block(body, fe, ft);
        }
        SK::Match(m) => {
            walk_expr(&m.on, fe);
            for a in &m.arms {
                block(&a.body, fe, ft);
                if let Some(v) = &a.value {
                    walk_expr(v, fe);
                }
            }
        }
        SK::Return(None) | SK::Break | SK::Continue => {}
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                walk_expr(a, fe);
                walk_expr(b, fe);
                block(body, fe, ft);
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| walk_expr(&l.e, fe)),
            Conc::Lock { m, body, .. } => {
                walk_expr(m, fe);
                block(body, fe, ft);
            }
        },
    }
}
pub fn walk_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.k {
        EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Field(x, ..) | EK::Fun(_, x) => walk_expr(x, f),
        EK::Bin(_, a, b) | EK::Index(a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        EK::Call(_, _, v, _) | EK::Array(v) | EK::Variant(_, _, v) | EK::Fmt(v) => v.iter().for_each(|x| walk_expr(x, f)),
        EK::CallFn(x, v) => {
            walk_expr(x, f);
            v.iter().for_each(|x| walk_expr(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|x| walk_expr(&x.val, f)),
        EK::Map(v) => v.iter().for_each(|(a, b)| {
            walk_expr(a, f);
            walk_expr(b, f)
        }),
        EK::Match(m) => {
            walk_expr(&m.on, f);
            for a in &m.arms {
                for s in &a.body {
                    walk_stmt(s, f, &mut |_| {});
                }
                if let Some(v) = &a.value {
                    walk_expr(v, f);
                }
            }
        }
        _ => {}
    }
}

/// Shader attributes and where they may stand.
pub const STAGES: &[&str] = &["vertex", "fragment", "compute", "mesh"];
pub const BUILTINS_IN: &[(&str, &str)] = &[
    ("vertex_index", "vertex"),
    ("instance_index", "vertex"),
    ("position", "fragment"),
    ("front_facing", "fragment"),
    ("global_invocation_id", "compute"),
    ("local_invocation_id", "compute"),
    ("workgroup_id", "compute"),
    ("num_workgroups", "compute"),
    ("local_invocation_index", "compute"),
    ("subgroup_invocation_id", "compute"),
    ("subgroup_size", "compute"),
];

/// Functions of draw_commands: name, the name in the helper, arguments.
pub const DRAWS: &[(&str, &str, &[&str])] = &[
    ("reset_draw", "reset", &["commands", "i"]),
    ("set_vertex_buffer", "vertex", &["commands", "i", "buffer", "offset", "slot"]),
    ("set_fragment_buffer", "fragment", &["commands", "i", "buffer", "offset", "slot"]),
    ("draw_indexed", "indexed", &["commands", "i", "indices", "index_count", "instance_count", "first_index", "base_vertex", "first_instance"]),
];

/// Built-in functions of shaders: name, and how they treat their arguments.
#[derive(Clone, Copy, PartialEq)]
pub enum Fk {
    /// lane by lane, floats only; scalars are spread over the lanes of a vector argument
    Float,
    /// lane by lane, float, int or u32
    Num,
    /// gives a float: dot, length, distance
    Reduce,
    /// gives the vector type: normalize, cross, reflect, refract, faceforward
    Geo,
    /// transpose, determinant
    Mat,
    Select,
}
pub const FUNCS: &[(&str, usize, Fk)] = &[
    ("sin", 1, Fk::Float), ("cos", 1, Fk::Float), ("tan", 1, Fk::Float), ("asin", 1, Fk::Float), ("acos", 1, Fk::Float),
    ("atan", 1, Fk::Float), ("sinh", 1, Fk::Float), ("cosh", 1, Fk::Float), ("tanh", 1, Fk::Float), ("exp", 1, Fk::Float),
    ("exp2", 1, Fk::Float), ("log", 1, Fk::Float), ("log2", 1, Fk::Float), ("sqrt", 1, Fk::Float), ("inversesqrt", 1, Fk::Float),
    ("floor", 1, Fk::Float), ("ceil", 1, Fk::Float), ("fract", 1, Fk::Float), ("round", 1, Fk::Float), ("trunc", 1, Fk::Float),
    ("radians", 1, Fk::Float), ("degrees", 1, Fk::Float), ("saturate", 1, Fk::Float), ("pow", 2, Fk::Float), ("atan2", 2, Fk::Float),
    ("step", 2, Fk::Float), ("mix", 3, Fk::Float), ("smoothstep", 3, Fk::Float), ("fma", 3, Fk::Float),
    ("abs", 1, Fk::Num), ("sign", 1, Fk::Num), ("min", 2, Fk::Num), ("max", 2, Fk::Num), ("clamp", 3, Fk::Num),
    ("dot", 2, Fk::Reduce), ("length", 1, Fk::Reduce), ("distance", 2, Fk::Reduce),
    ("normalize", 1, Fk::Geo), ("cross", 2, Fk::Geo), ("reflect", 2, Fk::Geo), ("refract", 3, Fk::Geo), ("faceforward", 3, Fk::Geo),
    ("transpose", 1, Fk::Mat), ("determinant", 1, Fk::Mat), ("select", 3, Fk::Select),
];
/// Texture functions: sample(t, s, uv), load(t, xy), store(img, xy, color), size(t); arrays take a layer
/// after the coordinates.
pub const TEX: &[(&str, usize)] = &[("sample", 3), ("load", 2), ("store", 3), ("size", 1), ("layers", 1), ("sample_compare", 4), ("sample_level", 4), ("sample_bias", 4), ("sample_grad", 5)];

/// Arguments after the texture, and result, of `f` on a texture of type `t`; `fmt`: the format of an image2d.
pub fn tex_sig(f: &str, t: &G, fmt: &str) -> Option<(Vec<G>, G)> {
    let (v2, v3, v4, i2, i3) = (G::V(S::F, 2), G::V(S::F, 3), G::V(S::F, 4), G::V(S::I, 2), G::V(S::I, 3));
    let px = G::V(FORMATS.iter().find(|x| x.0 == fmt).map_or(S::F, |x| x.1), 4);
    Some(match (f, t) {
        ("sample", G::Tex) => (vec![G::Smp, v2], v4),
        ("sample", G::Cube) => (vec![G::Smp, v3], v4),
        ("sample", G::TexArr) => (vec![G::Smp, v2, I1], v4),
        ("sample", G::Tex3) => (vec![G::Smp, v3], v4),
        ("sample_level", G::Tex) => (vec![G::Smp, v2, F1], v4),
        ("sample_level", G::Cube) => (vec![G::Smp, v3, F1], v4),
        ("sample_level", G::TexArr) => (vec![G::Smp, v2, I1, F1], v4),
        ("sample_level", G::Tex3) => (vec![G::Smp, v3, F1], v4),
        ("sample_bias", t) => {
            let (mut a, r) = tex_sig("sample", t, fmt)?;
            a.push(F1);
            (a, r)
        }
        ("sample_grad", G::Tex) => (vec![G::Smp, v2.clone(), v2.clone(), v2], v4),
        ("sample_grad", G::TexArr) => (vec![G::Smp, v2.clone(), I1, v2.clone(), v2], v4),
        ("sample_grad", G::Tex3) => (vec![G::Smp, v3.clone(), v3.clone(), v3], v4),
        ("sample_compare", G::Depth) => (vec![G::SmpCmp, v2, F1], F1),
        ("sample_compare", G::DepthArr) => (vec![G::SmpCmp, v2, I1, F1], F1),
        ("load", G::Tex) => (vec![i2], v4),
        ("load", G::Img) => (vec![i2], px),
        ("load", G::TexArr) => (vec![i2, I1], v4),
        ("load", G::Tex3) => (vec![i3], v4),
        ("load", G::Depth) => (vec![i2], F1),
        ("load", G::DepthArr) => (vec![i2, I1], F1),
        ("store", G::Img) => (vec![i2, px], G::Void),
        ("size", G::Tex | G::Img | G::TexArr | G::Depth | G::DepthArr) => (vec![], i2),
        ("size", G::Tex3) => (vec![], i3),
        ("layers", G::TexArr | G::DepthArr) => (vec![], I1),
        _ => return None,
    })
}
/// The forms of `f` for messages.
fn tex_forms(f: &str) -> String {
    let all = [G::Tex, G::Cube, G::TexArr, G::Tex3, G::Depth, G::DepthArr, G::Img];
    let v: Vec<String> = all
        .iter()
        .filter_map(|t| tex_sig(f, t, "rgba32float").map(|(a, _)| format!("{f}({})", std::iter::once(t.name()).chain(a.iter().map(|g| g.name())).collect::<Vec<_>>().join(", "))))
        .collect();
    v.join(", ")
}
/// Functions of the GPU itself: Fledge name, short name in the prelude (`shader_x_SHORT_types`), arguments.
/// On the CPU an invocation is alone: barriers do nothing, a subgroup has one lane.
pub const INTR: &[(&str, &str, usize)] = &[
    ("barrier", "barrier", 0), ("storage_barrier", "sbarrier", 0),
    ("subgroup_add", "sgadd", 1), ("subgroup_inclusive_add", "sgincl", 1), ("subgroup_exclusive_add", "sgexcl", 1),
    ("subgroup_min", "sgmin", 1), ("subgroup_max", "sgmax", 1), ("subgroup_shuffle", "sgshuffle", 2), ("subgroup_broadcast", "sgbcast", 2),
    ("bitcast_float", "bcf", 1), ("bitcast_u32", "bcu", 1), ("bitcast_int", "bci", 1),
    ("count_ones", "popc", 1), ("count_leading_zeros", "clz", 1), ("count_trailing_zeros", "ctz", 1), ("reverse_bits", "rev", 1),
    ("gather", "gather", 4),
    ("dpdx", "ddx", 1), ("dpdy", "ddy", 1), ("fwidth", "fw", 1), ("dpdx_fine", "ddxf", 1), ("dpdy_fine", "ddyf", 1),
    ("dpdx_coarse", "ddxc", 1), ("dpdy_coarse", "ddyc", 1), ("fwidth_fine", "fwf", 1), ("fwidth_coarse", "fwc", 1),
];
/// Atomic operations on an item of a buffer or workgroup array of int or u32: Fledge name, short name, arguments.
/// The names and results are those of the atomics of threads (spec/concurrency.md): add, sub, min, max, and,
/// or, xor give the new value, exchange the old one, cas whether it set the value.
pub const ATOMICS: &[(&str, &str, usize)] = &[
    ("atomic_add", "atadd", 2), ("atomic_sub", "atsub", 2), ("atomic_min", "atmin", 2), ("atomic_max", "atmax", 2),
    ("atomic_and", "atand", 2), ("atomic_or", "ator", 2), ("atomic_xor", "atxor", 2), ("atomic_exchange", "atxchg", 2),
    ("atomic_cas", "atcas", 3), ("atomic_get", "atget", 1), ("atomic_set", "atset", 2),
];
/// Formats of an image2d (`@format(name)` on its parameter), and the kind of its lanes.
pub const FORMATS: &[(&str, S)] = &[
    ("rgba32float", S::F), ("rgba16float", S::F), ("rgba8unorm", S::F), ("rgba8snorm", S::F), ("r32float", S::F),
    ("rg32float", S::F), ("r32uint", S::U), ("r32sint", S::I), ("rgba32uint", S::U), ("rgba32sint", S::I),
];
/// Functions of a ray query: Fledge name, short name in the prelude (`shader_rq_SHORT`), and result.
pub const RAYQ: &[(&str, &str)] = &[("ray_proceed", "next"), ("ray_candidate", "cand"), ("ray_committed", "hit"), ("ray_confirm", "ok"), ("ray_terminate", "end")];
/// Derivatives: only in fragment shaders.
pub const DERIV: &[&str] = &["ddx", "ddy", "fw", "ddxf", "ddyf", "ddxc", "ddyc", "fwf", "fwc"];
/// Fledge built-ins that also run on the GPU.
const GPU_BUILTINS: &[&str] = &["int", "float", "f32", "sqrt", "floor", "abs", "min", "max"];

fn op_name(op: Op) -> Option<&'static str> {
    Some(match op {
        Op::Add => "add",
        Op::Sub => "sub",
        Op::Mul => "mul",
        Op::Div => "div",
        Op::Rem => "rem",
        _ => return None,
    })
}

/// The type of `a op b` for vectors and matrices.
pub fn vec_op(op: Op, a: &G, b: &G) -> Result<G, String> {
    let bad = || Err(format!("`{}` does not work on {} and {}", op_sym(op), a.name(), b.name()));
    if op == Op::Rem && (a.kind().is_some_and(S::float) || b.kind().is_some_and(S::float)) {
        return Err("`%` works on integers only; for floats write x - y * floor(x / y)".into());
    }
    match (a, b) {
        (G::V(S::B, _), _) | (_, G::V(S::B, _)) => bad(),
        (G::V(s, n), G::V(t, m)) if s == t && (n == m || *n == 1 || *m == 1) => Ok(G::V(*s, *n.max(m))),
        (G::M(n), G::V(S::F, m)) if n == m && op == Op::Mul => Ok(b.clone()),
        (G::V(S::F, m), G::M(n)) if n == m && op == Op::Mul => Ok(a.clone()),
        (G::M(n), G::M(m)) if n == m && matches!(op, Op::Mul | Op::Add | Op::Sub) => Ok(a.clone()),
        (G::M(_), G::V(S::F, 1)) | (G::V(S::F, 1), G::M(_)) if op == Op::Mul => Ok(if a.is_scalar() { b.clone() } else { a.clone() }),
        _ => bad(),
    }
}
pub fn op_sym(op: Op) -> &'static str {
    match op {
        Op::Or => "||",
        Op::And => "&&",
        Op::Eq => "==",
        Op::Ne => "!=",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::BitAnd => "&",
        Op::Shl => "<<",
        Op::Shr => ">>",
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
    }
}

/// Lane names of a swizzle as x, y, z, w; None if `s` is none.
pub fn swizzle(s: &str, n: u8) -> Option<String> {
    let sets = ["xyzw", "rgba"];
    let set = sets.iter().find(|set| s.chars().all(|c| set.contains(c)))?;
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    s.chars()
        .map(|c| {
            let i = set.find(c).unwrap();
            (i < n as usize).then(|| "xyzw".as_bytes()[i] as char)
        })
        .collect()
}

fn mk(k: EK, sp: Span) -> Expr {
    let height = match &k {
        EK::Call(_, _, v, _) => 1 + v.iter().map(|x| x.height).max().unwrap_or(0),
        _ => 1,
    };
    Expr { k, sp, ty: Ty::Err, paren: false, height, rg: ANY }
}
/// `int(shader_low_63_u32(x))`: the amount of a shift that has its low bits only already.
fn low_63(e: &Expr) -> bool {
    matches!(&e.k, EK::Call(n, _, a, _) if n == "int" && matches!(&a[0].k, EK::Call(n, ..) if n.starts_with("shader_low_")))
}
fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, mk(EK::Bool(false), e.sp))
}
fn is_place(e: &Expr) -> bool {
    matches!(e.k, EK::Var(..) | EK::Field(..) | EK::Index(..))
}
pub(super) fn root(e: &Expr) -> Option<&str> {
    match &e.k {
        EK::Var(n, _) => Some(n),
        EK::Field(x, ..) | EK::Index(x, _) => root(x),
        _ => None,
    }
}

enum Place {
    Plain(G),
    /// a swizzle of more than one lane: base type, lanes as xyzw
    Swz(G, String),
    /// an item of a vector or column of a matrix: base type
    At(G),
}

/// A call with an error that this pass has reported: the checker only looks at its arguments, for `Found`.
pub const UNKNOWN: &str = "?args";
/// Expressions whose type this pass does not know, by place. It follows only the types it needs most: after
/// `if let v = o`, `m[k]` or `pop(xs)` it knows none. The checker, which knows them all, runs later and says what they
/// are; `Files::join` then makes the program again.
#[derive(Default)]
pub struct Found {
    pub asked: HashSet<(usize, usize)>,
    /// those that are written, or a lane or field of them: other rules hold there for a vector
    written: HashSet<(usize, usize)>,
    /// what the checker saw, None for two types, and how often that changed
    known: HashMap<(usize, usize), (Option<G>, u8)>,
    /// the keys of the structs by file and name (`Lower::skeys`), and those with an f16 field, which is
    /// rounded; a u32 field is a long outside GPU code
    pub keys: HashMap<(usize, String), String>,
    half: HashSet<String>,
    /// a u32 or f16 met a number of a type this pass did not know: whether the result is rounded depends on that type
    mixed: bool,
}
impl Found {
    /// Before the program is made: what is known stays.
    pub fn start(&mut self) {
        *self = Found { known: std::mem::take(&mut self.known), ..Found::default() };
    }
    /// Adds what the checker saw, if the program has to be made again with that: it has errors that this may explain, or
    /// it was made without knowing what is rounded, or a vector that is written. Otherwise nothing is kept, so that the
    /// result does not depend on whether another part of the program needs the types.
    pub fn add(&mut self, seen: Vec<(Span, G)>, errors: bool) -> bool {
        // the types of this round; one place with two types (code that is checked twice) has none
        let mut round: HashMap<(usize, usize), Option<G>> = HashMap::new();
        for (sp, g) in seen {
            round.entry((sp.s, sp.e)).and_modify(|o| if o.as_ref() != Some(&g) { *o = None }).or_insert(Some(g));
        }
        // a later round knows more: what is around an error may have had a wrong type before. The limit only makes
        // sure that this ends
        round.retain(|at, g| self.known.get(at).map_or(g.is_some(), |(old, changes)| old != g && *changes < 8));
        let own = |at: &(usize, usize), g: &G| match g {
            G::St(k) => self.half.contains(k),
            _ => g.is_value() && (self.written.contains(at) || matches!(g.kind(), Some(S::U | S::H))),
        };
        if round.is_empty() || !(errors || self.mixed || round.iter().any(|(at, g)| g.as_ref().is_some_and(|g| own(at, g)))) {
            return false;
        }
        for (at, g) in round {
            let known = self.known.entry(at).or_insert((None, 0));
            *known = (g, known.1 + 1);
        }
        true
    }
    /// Forgets what is known from the place `s` on: another text stands there now.
    pub fn cut(&mut self, s: usize) {
        self.known.retain(|at, _| at.0 < s);
    }
    /// Of the expression at `sp`, if it was asked for before.
    fn get(&self, sp: Span) -> G {
        self.known.get(&(sp.s, sp.e)).and_then(|k| k.0.clone()).unwrap_or(G::Other)
    }
}

/// What a parameter of a generic function or of one of an interface takes, as far as it is known here
#[derive(Clone)]
enum Take {
    Any,
    /// `T: num` and the like: numbers, no vectors
    Number,
    /// types that implement an interface; f64 has the kind of f16 here
    One(Vec<G>),
    Only(G),
    /// a type that is no number, vector, struct or array: a str, an enum, a function
    Other,
}
impl Take {
    fn of(ty: &TyEx, g: G) -> Take {
        match ty {
            _ if g != G::Other => Take::Only(g),
            TyEx::Name(..) | TyEx::Gen(..) | TyEx::Map(..) | TyEx::Fn(..) => Take::Other,
            _ => Take::Any,
        }
    }
    /// `Self` for a type that implements an interface
    fn own(ty: &TyEx, g: G) -> Take {
        match (ty, Take::of(ty, g)) {
            (TyEx::Name(n, _), _) if n == "f64" => Take::One(vec![H1]),
            (_, Take::Only(g)) => Take::One(vec![g]),
            (_, x) => x,
        }
    }
    /// Does it take the argument `e` of the type `t`? What is not known counts as yes. The first argument decides
    /// which implementation it is: `1.5` is an f64 there, and a number of the other type after it.
    fn takes(&self, t: &G, e: &Expr, first: bool) -> bool {
        let float = |g: &G| matches!(g, G::V(S::F | S::H, 1));
        match self {
            _ if *t == G::Other => true,
            Take::Any => true,
            Take::Number => t.is_scalar(),
            Take::One(all) if first => all.contains(if *t == F1 && is_float(e) { &H1 } else { t }),
            Take::One(all) => all.contains(t) || (all.iter().any(float) && (float(t) || is_int(e))),
            Take::Only(G::Buf(_)) => matches!(t, G::Buf(_)),
            Take::Only(g) if g.is_scalar() && t.is_scalar() => match (g.kind(), t.kind()) {
                (Some(S::B), k) | (k, Some(S::B)) => g.kind() == k && t.kind() == k,
                (Some(S::F | S::H), Some(S::F | S::H)) => true,
                (Some(S::F | S::H), _) => is_int(e),
                (_, Some(S::F | S::H)) => false,
                _ => true,
            },
            Take::Only(g) => g == t,
            Take::Other => false,
        }
    }
}

pub struct Lower<'a> {
    found: &'a mut Found,
    /// fields of each struct by its key: its name, or `file.Name` when another file has a struct of that name
    pub structs: HashMap<String, Vec<(String, G)>>,
    /// key in `structs` of each struct: by file and name
    skeys: HashMap<(usize, String), String>,
    /// the keys of the structs written `value struct`
    by_value: HashSet<String>,
    /// the operators of the program's structs: name, operands and result
    ops: Vec<(String, Vec<G>, G, usize)>,
    /// the operators of structs that the functions of the GPU lowered so far use, as places in `p.funcs`
    gpu_ops: Vec<usize>,
    /// the file that a file calls `name` in its `use` lines
    uses: &'a dyn Fn(usize, &str) -> Option<usize>,
    /// by file and name
    funcs: HashMap<(usize, String), (Vec<G>, G, bool)>,
    /// file of each function
    file: usize,
    /// by file and name
    consts: HashMap<(usize, String), G>,
    /// the same for module-level variables, which GPU code cannot read
    globals: HashMap<(usize, String), G>,
    /// the type parameters of the generic function, which hide structs of their names
    hidden: Vec<String>,
    /// the variables and parameters of this function that are functions: a call of one is no built-in, `mix` too
    closures: HashSet<String>,
    /// what generic functions and those of interfaces take, by file and name: see `takes`
    open: HashMap<(usize, String), Vec<Vec<Take>>>,
    /// the generic functions, by file and name
    generic: HashSet<(usize, String)>,
    /// functions of `funcs` that shaders cannot call: generic ones, and those of interfaces and impls
    no_shader: HashSet<(usize, String)>,
    /// the arguments of the call lowered last, if it may give an error
    kept: Vec<Expr>,
    /// the other variables outside functions, which a shader cannot read
    lets: HashSet<(usize, String)>,
    /// constants with a number, and if it is a long
    nums: HashMap<(usize, String), (i128, bool)>,
    /// the places of numbers that are longs, small ones too: `DAY/1000`
    longs: HashSet<(usize, usize, usize)>,
    scopes: Vec<HashMap<String, G>>,
    params: HashSet<String>,
    gpu: bool,
    /// depth of inline functions, whose parameters have no types before checking
    in_fun: usize,
    /// the type of the items an inline function about to be lowered gets (the array of map, sum, ...), and the
    /// type of the value of the last one lowered
    fun_item: G,
    fun_value: G,
    /// the array that the built-in map being lowered gives
    mapped: Option<G>,
    /// where the entry points start
    entries: HashSet<usize>,
    /// stage of each entry point, by where it starts
    stages: HashMap<usize, &'static str>,
    /// stage of the function being lowered, if it is an entry point
    stage: Option<&'static str>,
    /// `@format(...)` of image2d parameters, by the place of the parameter
    formats: HashMap<(usize, usize), String>,
    /// format of each image2d parameter of the function being lowered, by name
    img_fmt: HashMap<String, String>,
    /// `@vertices(n)` and `@triangles(n)` parameters of entry points, by the place of the parameter
    mesh_attrs: HashSet<(usize, usize)>,
    /// the outputs of the mesh shader being lowered, which it writes item by item and never reads
    mesh_out: HashSet<String>,
    /// the n of `@uniform(n)` parameters, by the place of the parameter
    uniform_attrs: HashMap<(usize, usize), u32>,
    /// the `@uniform(n)` arrays of the entry point being lowered, which it only reads
    uniform_arr: HashSet<String>,
    /// the lengths of the tables of textures, `[texture2d; N]`, by the span of the parameter
    table_len: HashMap<(usize, usize), u32>,
    /// items of tables that the function being lowered reads, and those that are the texture of a built-in
    table_seen: Vec<Span>,
    table_used: HashSet<(usize, usize)>,
    /// type of the index of the `a[i]` lowered last: an atomic's helper takes an int
    index_ty: G,
    /// the places of `checked`, which a GPU does not have
    checked: Vec<Span>,
    ret: G,
    /// goes before the statement being lowered, see `once`
    pre: Vec<Stmt>,
    pub need: BTreeSet<String>,
    pub errs: Vec<Diag>,
}

/// The same after `lower`, which writes u32 variables as long: in GPU code a long is a u32.
pub fn g_in(t: &TyEx, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool) -> G {
    if let (TyEx::Name(n, _), true) = (t, lowered) {
        match n.as_str() {
            "long" => return U1,
            "i128" => return G::V(S::L, 1),
            "f64" => return H1,
            _ => {}
        }
    }
    match t {
        TyEx::Name(n, _) => {
            // a struct of another file: shapes.Circle
            // (`lower` writes the key of a struct whose name several files have)
            let n = if structs.contains_key(n) { n } else { n.rsplit('.').next().unwrap() };
            G::builtin(n).or_else(|| structs.contains_key(n).then(|| G::St(n.to_string()))).unwrap_or(G::Other)
        }
        TyEx::Arr(t) => G::Buf(Box::new(g_store(t, structs))),
        _ => G::Other,
    }
}
/// A scope with the items that a loop or an inline function of CPU code goes through. Those of a [u32] have a mark (`is_item`).
fn items<'a>(vars: impl Iterator<Item = (&'a String, &'a G)>) -> HashMap<String, G> {
    vars.flat_map(|(n, t)| [Some((n.clone(), t.clone())), (*t == U1).then(|| (item_mark(n), U1))]).flatten().collect()
}
fn item_mark(n: &str) -> String {
    format!("{n} ") // no name has a space
}
/// Is this `[texture2d]`, the type of a table of textures without its length?
pub fn is_table(t: &TyEx) -> bool {
    matches!(t, TyEx::Arr(t) if matches!(&**t, TyEx::Name(n, _) if n == "texture2d"))
}
/// The type of an item of an array or a field of a struct: lowering does not rename those.
pub fn g_store(t: &TyEx, structs: &HashMap<String, Vec<(String, G)>>) -> G {
    match t {
        // f16 is an f64 on the CPU, also in fields and arrays
        TyEx::Name(n, _) if n == "f64" => H1,
        TyEx::Arr(x) if matches!(&**x, TyEx::Name(n, _) if n == "f64") => G::Buf(Box::new(H1)),
        _ => g_in(t, structs, false),
    }
}
/// f16 is an f64 on the CPU: renames it in a written type, also in arrays.
pub fn rename_half(t: &mut TyEx) {
    match t {
        TyEx::Name(n, _) if n == "f16" => *n = "f64".into(),
        TyEx::Arr(x) | TyEx::Opt(x, _) => rename_half(x),
        _ => {}
    }
}
/// Renames the types that the CPU keeps in another type: u32 as long, and in GPU code long (i64) as i128,
/// so that a long of the CPU stays a u32 of the GPU.
pub fn rename_ty(t: &mut TyEx, gpu: bool) {
    rename_half(t);
    if let TyEx::Name(n, sp) = t {
        let to = match n.as_str() {
            "u32" => "long",
            "long" | "i64" if gpu => "i128",
            _ => return,
        };
        *t = TyEx::Name(to.into(), *sp);
    }
}

/// `if len(xs) != n { stop }`: on the CPU the array of a `@uniform(n)` parameter or of a field `[T; n]` has n items, as the buffer of the
/// GPU must have. The first statements of the entry point; the GPU code leaves them out (emit.rs `entry`).
fn length_check(of: Expr, shown: &str, n: u32, what: &str, sp: Span) -> Stmt {
    let ex = |k| crate::parser::ex(k, sp);
    // the built-in `len`, also if the program has one of its own
    let len = || ex(EK::Call("len".into(), sp, vec![of.clone()], Callee::Builtin(B::Len)));
    let msg = format!("{what} needs an array of exactly {n} items");
    let stop = ex(EK::Call("?contract".into(), sp, vec![ex(EK::Str(msg)), ex(EK::Int(0)), ex(EK::Str(format!("len({shown})"))), len()], Callee::Unresolved));
    let cond = ex(EK::Bin(Op::Ne, Box::new(len()), Box::new(ex(EK::Int(n as i128)))));
    Stmt { k: SK::If(cond, vec![Stmt { k: SK::Expr(stop), sp }], vec![]), sp }
}

/// Lowers `p` in place. Gives the errors found. `uses(file, name)`: the file that `file` calls `name`;
/// `label(file)`: a short name of a file, for the keys of structs whose name is in more than one file.
pub fn lower(p: &mut Prog, file_of: &dyn Fn(usize) -> usize, uses: &dyn Fn(usize, &str) -> Option<usize>, label: &dyn Fn(usize) -> String, bodies: bool, found: &mut Found) -> Vec<Diag> {
    let mut l = Lower {
        found,
        structs: HashMap::new(),
        skeys: HashMap::new(),
        by_value: HashSet::new(),
        ops: vec![],
        gpu_ops: vec![],
        uses,
        funcs: HashMap::new(),
        file: 0,
        in_fun: 0,
        fun_item: G::Other,
        fun_value: G::Other,
        mapped: None,
        consts: HashMap::new(),
        globals: HashMap::new(),
        hidden: vec![],
        closures: HashSet::new(),
        open: HashMap::new(),
        generic: HashSet::new(),
        no_shader: HashSet::new(),
        kept: vec![],
        lets: HashSet::new(),
        nums: HashMap::new(),
        longs: HashSet::new(),
        scopes: vec![],
        params: HashSet::new(),
        gpu: false,
        entries: p.funcs.iter().filter(|f| p.attrs.iter().any(|a| a.on == f.sp && STAGES.contains(&a.name.as_str()))).map(|f| f.sp.s).collect(),
        stages: p.attrs.iter().filter_map(|a| STAGES.iter().find(|s| **s == a.name).map(|s| (a.on.s, *s))).collect(),
        stage: None,
        formats: p.attrs.iter().filter(|a| a.name == "format").map(|a| ((a.on.s, a.on.e), a.args.first().cloned().unwrap_or_default())).collect(),
        img_fmt: HashMap::new(),
        mesh_attrs: p.attrs.iter().filter(|a| a.name == "vertices" || a.name == "triangles").map(|a| (a.on.s, a.on.e)).collect(),
        mesh_out: HashSet::new(),
        uniform_attrs: p.attrs.iter().filter(|a| a.name == "uniform").filter_map(|a| emit::uniform_len(a).map(|n| ((a.on.s, a.on.e), n))).collect(),
        uniform_arr: HashSet::new(),
        table_len: HashMap::new(),
        table_seen: vec![],
        table_used: HashSet::new(),
        index_ty: G::Other,
        checked: p.modes.iter().filter(|m| m.checked).map(|m| m.sp).collect(),
        ret: G::Void,
        pre: vec![],
        need: BTreeSet::new(),
        errs: vec![],
    };
    for s in &p.structs {
        if VEC_NAMES.contains(&s.name.as_str()) {
            l.errs.push(Diag::new("FDG0004", s.sp, format!("`{}` is a built-in type of shaders; choose another name", s.name)));
        }
    }
    // a struct is known by its file and name: two files may each have a `Body`
    let mut files_of: HashMap<&str, HashSet<usize>> = HashMap::new();
    for s in &p.structs {
        files_of.entry(s.name.as_str()).or_default().insert(file_of(s.sp.s));
    }
    for s in &p.structs {
        let f = file_of(s.sp.s);
        let mut key = if files_of[s.name.as_str()].len() == 1 { s.name.clone() } else { format!("{}.{}", label(f), s.name) };
        // a/x.fdg and b/x.fdg
        while l.structs.contains_key(&key) && l.skeys.get(&(f, s.name.clone())) != Some(&key) {
            key = format!("{key}_");
        }
        l.skeys.insert((f, s.name.clone()), key.clone());
        if s.by_value {
            l.by_value.insert(key.clone());
        }
        l.structs.insert(key, vec![]);
    }
    l.errs.extend(super::layout::resolve_lengths(p, file_of));
    for s in &p.structs {
        l.file = file_of(s.sp.s);
        let fs: Vec<(String, G)> = s.fields.iter().map(|f| (f.0.clone(), super::layout::fixed(p, f.1, l.g(&f.2)))).collect();
        let key = l.skeys[&(l.file, s.name.clone())].clone();
        l.structs.insert(key, fs);
    }
    let loops = super::layout::no_loops(&mut l.structs);
    // the structs of indirect arguments, from the prelude
    for (n, fs) in INDIRECT {
        if !l.structs.contains_key(*n) {
            l.structs.insert(n.to_string(), fs.iter().map(|(f, t)| (f.to_string(), G::builtin(t).unwrap())).collect());
        }
    }
    for (i, f) in p.funcs.iter().enumerate().filter(|(_, f)| !f.is_test) {
        l.file = file_of(f.sp.s);
        let ps: Vec<G> = f.params.iter().map(|x| l.g(&x.2)).collect();
        let r = f.ret.as_ref().map_or(G::Void, |t| l.g(t));
        if !f.name.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            l.ops.push((f.name.clone(), ps.clone(), r.clone(), i));
        }
        l.funcs.entry((l.file, f.name.clone())).or_insert((ps, r, f.ext.is_some()));
    }
    let implement = |l: &mut Lower, iface: &str| {
        let (file, of) = (l.file, l.item(iface));
        let all = p.impls.iter().filter_map(|x| {
            l.file = file_of(x.sp.s);
            (l.item(&x.iface) == of).then(|| if matches!(&x.ty, TyEx::Name(n, _) if n == "f64") { H1 } else { l.g(&x.ty) })
        }).collect();
        l.file = file;
        Take::One(all)
    };
    // generic functions and those of interfaces: their names go before the built-in ones here too
    let members = p.ifaces.iter().flat_map(|i| i.members.iter().map(|m| (&[][..], &m.f)));
    for (tps, f) in p.gfuncs.iter().map(|g| (&g.0[..], &g.1)).chain(members) {
        l.file = file_of(f.sp.s);
        l.hidden = tps.iter().map(|x| x.name.clone()).collect();
        let ps: Vec<G> = f.params.iter().map(|x| l.g(&x.2)).collect();
        let r = f.ret.as_ref().map_or(G::Void, |t| l.g(t));
        let takes = f.params.iter().zip(&ps).map(|(x, g)| match tps.iter().find(|t| matches!(&x.2, TyEx::Name(n, _) if *n == t.name)) {
            Some(t) => match t.cons.iter().map(|c| &c.0).find(|c| !CONS.iter().any(|k| k.0 == **c)) {
                Some(iface) => implement(&mut l, iface),
                None if t.cons.is_empty() => Take::Any,
                None => Take::Number,
            },
            None => Take::of(&x.2, g.clone()),
        }).collect();
        if !tps.is_empty() {
            l.open.entry((l.file, f.name.clone())).or_default().push(takes);
            l.generic.insert((l.file, f.name.clone()));
        }
        let key = (l.file, f.name.clone());
        if !l.funcs.contains_key(&key) {
            l.funcs.insert(key.clone(), (ps, r, false));
            l.no_shader.insert(key);
        }
    }
    l.hidden.clear();
    // a member of an interface takes the types that implement it
    for (i, m) in p.ifaces.iter().flat_map(|i| i.members.iter().map(move |m| (i, m))) {
        let file = file_of(i.sp.s);
        let mut all = vec![];
        for x in &p.impls {
            l.file = file_of(x.sp.s);
            if l.item(&x.iface) != Some((file, i.name.clone())) {
                continue;
            }
            let own = Take::own(&x.ty, l.g(&x.ty));
            l.file = file;
            all.push(m.f.params.iter().map(|p| if matches!(&p.2, TyEx::Name(n, _) if n == "Self") { own.clone() } else { Take::of(&p.2, l.g(&p.2)) }).collect());
        }
        l.open.entry((file, m.f.name.clone())).or_default().extend(all);
    }
    // in the file of the interface: from another one they are called as `lib.length(x)`
    for (i, f) in p.impls.iter().flat_map(|i| i.funcs.iter().map(move |f| (i, f))) {
        l.file = file_of(f.sp.s);
        if l.item(&i.iface).is_none_or(|x| x.0 != l.file) {
            continue;
        }
        let key = (file_of(f.sp.s), f.name.clone());
        if !l.funcs.contains_key(&key) {
            l.funcs.insert(key.clone(), (vec![], G::Other, false));
            l.no_shader.insert(key);
        }
    }
    l.found.half = l.structs.iter().filter(|s| s.1.iter().any(|f| f.1.kind() == Some(S::H))).map(|s| s.0.clone()).collect();
    l.found.keys = l.skeys.clone();
    l.file = 0;
    for c in &p.consts {
        let g = match (&c.ty, &c.val.k) {
            (Some(t), _) => {
                l.file = file_of(c.sp.s);
                l.g(t)
            }
            (None, EK::Float(_)) => F1,
            (None, EK::Int(_)) => I1,
            (None, EK::Bool(_)) => B1,
            _ => G::Other,
        };
        l.consts.insert((file_of(c.sp.s), c.name.clone()), g);
    }
    // `const DISK = [vec2(0.0, 1.0), ...]`
    for c in p.globals.iter_mut() {
        l.file = file_of(c.sp.s);
        if !c.table {
            l.lets.insert((l.file, c.name.clone()));
            continue;
        }
        let EK::Array(items) = &mut c.val.k else { unreachable!() };
        let n = items.len() as u32;
        let ts: Vec<G> = items.iter_mut().map(|x| l.ex(x)).collect();
        let g = match &c.ty {
            Some(TyEx::Arr(t)) => l.g(t),
            _ => ts.first().cloned().unwrap_or(G::Other),
        };
        // a table of the CPU: of texts, or of numbers of 64 bits
        let wide = g == I1 && items.iter().any(|x| l.exact(x).is_some_and(|(v, _)| !is_i32(v)));
        if wide || !matches!(g, G::V(..) | G::M(_)) || g.kind().is_some_and(S::wide) {
            l.lets.insert((l.file, c.name.clone()));
            l.globals.insert((l.file, c.name.clone()), G::Buf(Box::new(if wide { G::Other } else { g })));
            continue;
        }
        // in a file with shaders its floats have 32 bits, as those of the buffers
        if c.ty.is_none() {
            c.ty = Some(TyEx::Arr(Box::new(TyEx::Name(g.name(), c.sp))));
        }
        if let Some(t) = &mut c.ty {
            rename_half(t);
        }
        l.consts.insert((l.file, c.name.clone()), G::Arr(Box::new(g), n));
    }
    // a constant may name those above it
    l.gpu = true;
    for c in &p.consts {
        l.file = file_of(c.sp.s);
        let ty = c.ty.as_ref().map(|t| l.g(t));
        if let Some((v, long)) = l.exact(&c.val).filter(|_| matches!(ty, None | Some(I1 | G::V(S::L, 1)))) {
            let at = (l.file, c.name.clone());
            l.nums.insert(at.clone(), (v, long || ty.is_some_and(|t| t != I1)));
        }
    }
    l.gpu = false;
    let entries: Vec<usize> = p.funcs.iter().enumerate().filter(|(_, f)| p.attrs.iter().any(|a| a.on == f.sp && STAGES.contains(&a.name.as_str()))).map(|x| x.0).collect();
    let mut gpu = BTreeSet::new();
    l.reachable(p, file_of, &entries, &mut gpu);
    if !loops.is_empty() {
        let mut used = HashSet::new();
        for &i in &entries {
            l.file = file_of(p.funcs[i].sp.s);
            for t in p.funcs[i].params.iter().map(|x| &x.2).chain(&p.funcs[i].ret) {
                used.extend(super::layout::inside(&l.g(t), &l.structs));
            }
        }
        for s in &p.structs {
            let key = &l.skeys[&(file_of(s.sp.s), s.name.clone())];
            for (_, k) in loops.iter().filter(|(n, _)| n == key && used.contains(key)) {
                l.errs.push(Diag::new("FDG0013", s.fields[*k].1, format!("struct `{}` holds itself through field `{}`, so it has no size on the GPU; use an index into an array", s.name, s.fields[*k].0)));
            }
        }
    }
    // the checks of entry points and layouts know a struct by its key: for them it is the name
    let keyed = l.key_names(p, file_of);
    let mut entries = vec![];
    for e in crate::shader::emit::entries(p, &l.structs, false) {
        match e {
            Ok(e) => entries.push(e),
            Err(d) => l.errs.push(d),
        }
    }
    l.errs.extend(super::uniformity::check(p, &entries, file_of, uses));
    l.errs.extend(super::layout::check(p, &l.structs));
    // a length means nothing in a struct that no shader of the program reads; a file without shaders may be checked alone
    if !entries.is_empty() {
        let used = super::layout::buffer_structs(p, &l.structs, false);
        for a in p.attrs.iter().filter(|a| a.name == FIXED) {
            let table = p.funcs.iter().any(|f| f.params.iter().any(|x| x.1 == a.on));
            if !table && !p.structs.iter().any(|s| used.contains(&s.name) && s.fields.iter().any(|f| f.1 == a.on)) {
                l.err("FDG0014", a.sp, "[T; N] is for a struct in a buffer of a shader, and no entry point takes this one; write [T]");
            }
        }
    }
    // `[T; N]` of a parameter is a table of textures of an entry point
    for f in &p.funcs {
        for x in &f.params {
            if let Some(a) = p.attrs.iter().find(|a| a.name == FIXED && a.on == x.1) {
                // a wrong length is reported already
                let Ok(n) = a.args[0].parse() else { continue };
                if !l.entries.contains(&f.sp.s) {
                    l.err("FDG0014", a.sp, "a table of textures, [texture2d; N], is a parameter of an entry point only; read the texture there, or write [texture2d] for code of the CPU");
                } else if n > 4096 {
                    l.err("FDG0014", a.sp, "a table of textures has at most 4096 of them");
                } else {
                    l.table_len.insert((x.1.s, x.1.e), n);
                }
            }
        }
    }
    // in the order they are set (`Checker::global_types`), so that a value may use those before it
    let mut order: Vec<usize> = (0..p.globals.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(file_of(p.globals[*i].sp.s)));
    for i in order {
        let g = &mut p.globals[i];
        // a constant table is done above
        if g.table {
            continue;
        }
        l.file = file_of(g.sp.s);
        l.gpu = false;
        l.scopes = vec![HashMap::new()];
        l.params.clear();
        // as a local: rounded to its type, and copied
        let val = std::mem::replace(&mut g.val, mk(EK::Known, g.sp));
        let mut s = Stmt { k: SK::Let(g.name.clone(), g.sp, g.sp, g.mutable, g.ty.take(), val, 0), sp: g.sp };
        l.stmt(&mut s);
        let SK::Let(_, _, _, _, t, v, _) = s.k else { unreachable!() };
        (g.ty, g.val) = (t, v);
        let t = l.scopes[0].remove(&g.name).unwrap_or(G::Other);
        let mut inner = &t;
        while let G::Buf(x) = inner {
            inner = x;
        }
        let unsure = g.ty.is_none() && *inner == I1 && l.has_far(&g.val);
        let t = if unsure { G::Other } else { t };
        l.globals.insert((l.file, g.name.clone()), t);
    }
    let (names, types) = keyed;
    for (i, n) in names {
        p.structs[i].name = n;
    }
    for (i, k, t) in types {
        *(if k == usize::MAX { p.funcs[i].ret.as_mut().unwrap() } else { &mut p.funcs[i].params[k].2 }) = t;
    }
    // the operator of a struct is no call: which function it is, the lowering of its operands tells
    let mut done = vec![false; p.funcs.len()];
    while let Some(i) = gpu.iter().copied().find(|i| !done[*i]) {
        l.file = file_of(p.funcs[i].sp.s);
        l.func(&mut p.funcs[i], true);
        done[i] = true;
        let used = std::mem::take(&mut l.gpu_ops);
        l.reachable(p, file_of, &used, &mut gpu);
    }
    for (_, f) in p.funcs.iter_mut().enumerate().filter(|(i, _)| !done[*i]) {
        l.file = file_of(f.sp.s);
        l.func(f, false);
    }
    for f in p.impls.iter_mut().flat_map(|i| &mut i.funcs).chain(p.ifaces.iter_mut().flat_map(|i| i.members.iter_mut().map(|m| &mut m.f))) {
        l.file = file_of(f.sp.s);
        l.func(f, false);
    }
    // in a generic function a type parameter hides a struct of its name
    for (ps, f) in &mut p.gfuncs {
        l.file = file_of(f.sp.s);
        l.hidden = ps.iter().map(|x| x.name.clone()).collect();
        l.func(f, false);
    }
    for s in p.structs.iter_mut().chain(p.gstructs.iter_mut().map(|s| &mut s.1)) {
        for f in &mut s.fields {
            rename_half(&mut f.2);
        }
    }
    for c in &mut p.consts {
        if let Some(t) = &mut c.ty {
            rename_half(t);
        }
    }
    // the copies of a struct stand in its file, where its name and those of its fields are known; the rest of the
    // prelude belongs to the main file, which starts at 0 (names.rs lets all files see both)
    let homes: HashMap<String, (String, Span)> = p.structs.iter().filter_map(|s| Some((l.skeys.get(&(file_of(s.sp.s), s.name.clone()))?.clone(), (s.name.clone(), s.sp)))).collect();
    let main = Span { s: 0, e: 0, line: 1 };
    for (sp, src) in super::prelude::source(&l.need, &l.structs, &homes, bodies) {
        let sp = sp.unwrap_or(main);
        match crate::lexer::lex_from(&src, 0, 1) {
            Ok(mut t) => {
                t.iter_mut().for_each(|x| x.sp = sp);
                let mut ps = crate::parser::Parser::new(t);
                let pre = ps.program();
                if let Some(d) = ps.errs.first() {
                    panic!("shader prelude: {}\n{src}", d.msg);
                }
                p.structs.extend(pre.structs);
                p.funcs.extend(pre.funcs);
                p.gfuncs.extend(pre.gfuncs);
            }
            Err(d) => panic!("shader prelude: {}", d.msg),
        }
    }
    l.errs
}

/// Functions by file and name.
pub type Index<'a> = HashMap<(usize, &'a str), usize>;
pub fn index<'a>(p: &'a Prog, file_of: &dyn Fn(usize) -> usize) -> Index<'a> {
    p.funcs.iter().enumerate().filter(|f| !f.1.is_test).map(|(i, f)| ((file_of(f.sp.s), f.name.as_str()), i)).collect()
}
/// The function that `file` calls `n`: `area`, or `shapes.area` of a file it uses.
pub fn find(idx: &Index, uses: &dyn Fn(usize, &str) -> Option<usize>, file: usize, n: &str) -> Option<usize> {
    match n.split_once('.') {
        Some((m, x)) => idx.get(&(uses(file, m)?, x)).copied(),
        None => idx.get(&(file, n)).copied(),
    }
}

impl Lower<'_> {
    /// Gives the structs whose name several files have their key as the name, also in the types of entry points.
    /// Returns the old names and types: struct and name; function, parameter (or usize::MAX for the result) and type.
    #[allow(clippy::type_complexity)]
    fn key_names(&mut self, p: &mut Prog, file_of: &dyn Fn(usize) -> usize) -> (Vec<(usize, String)>, Vec<(usize, usize, TyEx)>) {
        let (mut names, mut types) = (vec![], vec![]);
        for (i, s) in p.structs.iter_mut().enumerate() {
            let key = &self.skeys[&(file_of(s.sp.s), s.name.clone())];
            if *key != s.name {
                names.push((i, std::mem::replace(&mut s.name, key.clone())));
            }
        }
        if names.is_empty() {
            return (names, types);
        }
        for (i, f) in p.funcs.iter_mut().enumerate().filter(|(_, f)| self.entries.contains(&f.sp.s)) {
            self.file = file_of(f.sp.s);
            let ret = f.ret.as_mut().map(|t| (usize::MAX, t));
            for (k, t) in f.params.iter_mut().map(|x| &mut x.2).enumerate().chain(ret) {
                let old = t.clone();
                let mut at = &mut *t;
                while let TyEx::Arr(x) = at {
                    at = x;
                }
                if let TyEx::Name(n, _) = at {
                    if let Some(key) = self.skey(n).filter(|k| k != n) {
                        *n = key;
                        types.push((i, k, old));
                    }
                }
            }
        }
        (names, types)
    }
    /// The key in `structs` of the struct `n` as the current file writes it: `Body`, or `shapes.Body` of a
    /// file it uses.
    fn skey(&self, n: &str) -> Option<String> {
        let (file, name) = match n.split_once('.') {
            Some((m, x)) => ((self.uses)(self.file, m)?, x),
            None => (self.file, n),
        };
        if let Some(k) = self.skeys.get(&(file, name.to_string())) {
            return Some(k.clone());
        }
        // a struct of the prelude, or of a file whose `use` is missing (the checker reports it)
        self.structs.contains_key(name).then(|| name.to_string())
    }
    /// The type a written type stands for in the current file.
    fn g(&self, t: &TyEx) -> G {
        match t {
            TyEx::Name(n, _) if self.hidden.contains(n) => G::Other,
            TyEx::Name(n, _) => G::builtin(n.rsplit('.').next().unwrap()).or_else(|| self.skey(n).map(G::St)).unwrap_or(G::Other),
            TyEx::Arr(t) => G::Buf(Box::new(self.g(t))),
            _ => G::Other,
        }
    }
    fn err(&mut self, code: &'static str, sp: Span, m: impl Into<String>) {
        self.errs.push(Diag::new(code, sp, m));
    }
    /// `xs[0][3]` of a vec3 is always wrong. For a variable the checker says it (src/bounds.rs), with more to go by.
    fn lane_there(&mut self, a: &Expr, i: &Expr, t: &G) {
        let k = match &i.k {
            EK::Int(k) => *k,
            EK::Neg(x) => match x.k {
                EK::Int(k) => -k,
                _ => return,
            },
            _ => return,
        };
        let n = t.lanes() as i128;
        if matches!(t, G::V(_, 2..) | G::M(_)) && !(0..n).contains(&k) && !matches!(a.k, EK::Var(..)) {
            self.err("FDG0030", i.sp, format!("always out of range: the index is {k} here, but the {} has {n} {}, 0 to {}", if matches!(t, G::M(_)) { "matrix" } else { "vector" }, if matches!(t, G::M(_)) { "columns" } else { "lanes" }, n - 1));
        }
    }
    /// `e` of type `have` where a `want` goes: a float literal where an f16 goes is rounded as the GPU keeps it;
    /// an f32 for an f16, or the other way round, is an error (FDG0006). Gives the type `e` has then.
    fn fit_half(&mut self, e: &mut Expr, have: &G, want: &G) -> G {
        fn round(e: &mut Expr) {
            match &mut e.k {
                EK::Float(v) => *v = round_f16(*v),
                EK::Neg(x) => round(x),
                EK::Match(m) => m.arms.iter_mut().filter_map(|a| a.value.as_mut()).for_each(round),
                _ => {}
            }
        }
        match (have, want) {
            (h, w) if *h == F1 && *w == H1 => {
                if is_float(e) {
                    round(e);
                    return H1;
                }
                self.err("FDG0006", e.sp, "this is a float (f32), not an f16; convert it: f16(x)");
                G::Other
            }
            (h, w) if *h == H1 && *w == F1 => {
                self.err("FDG0006", e.sp, "this is an f16, not a float (f32); convert it: float(x)");
                G::Other
            }
            _ => have.clone(),
        }
    }
    /// The type of a value read from an array or a field. Outside GPU code a u32 there is read as a long, as in all Fledge
    /// code (SPEC.md): `x*2` does not wrap.
    fn read(&self, t: G) -> G {
        if t == U1 && !self.gpu { G::Other } else { t }
    }
    /// Is `e` the item of a [u32] that a loop or an inline function goes through, or one that is chosen from such items, as in
    /// `c ? x : y` and `max(x, 1)`? Those are longs too: `x*2` does not wrap.
    fn is_item(&self, e: &Expr) -> bool {
        let n = match &e.k {
            EK::Var(n, _) => n,
            EK::Match(m) => return m.arms.iter().any(|a| a.value.as_ref().is_some_and(|v| self.is_item(v))),
            EK::Call(n, _, a, _) => return matches!(n.as_str(), "abs" | "min" | "max") && self.params_of(n).is_none() && a.iter().any(|x| self.is_item(x)),
            _ => return false,
        };
        self.scopes.iter().rev().find(|s| s.contains_key(n)).is_some_and(|s| s.contains_key(&item_mark(n)))
    }
    /// `e` goes into a variable, a parameter or a result of type u32: on the CPU that is a long kept below 2^32. An int may be
    /// negative (a GPU keeps its bits), and the value of CPU code any long, such as a sum with a u32 field.
    fn keep_u32(&mut self, e: &mut Expr, have: &G, want: &G) {
        // an i64 of GPU code is an i128 on the CPU: an int expression that becomes one wraps too, and a u32 one is done
        // before it does
        if self.gpu && *want == G::V(S::L, 1) && !is_int(e) && !matches!(e.k, EK::Var(..)) {
            match have {
                G::V(S::I, 1) if self.has_const(e) => self.ints_long(e),
                G::V(S::I, 1) => self.wrap_wide(e),
                G::V(S::U, 1) if self.soft_long(e) => {}
                G::V(S::U, 1) => {
                    let x = take(e);
                    *e = self.call("shader_cvt_i64_u32".into(), x.sp, vec![x]);
                }
                _ => {}
            }
            return;
        }
        // a constant of type long
        if let Some(v) = number(e).filter(|v| *want == U1 && *have == G::V(S::L, 1) && (0..=u32::MAX as i128).contains(v)) {
            e.k = EK::Int(v);
        }
        if *want != U1 || matches!(e.k, EK::Int(v) if (0..=u32::MAX as i128).contains(&v)) {
            return;
        }
        let helper = match have {
            G::V(S::I, 1) => "shader_cvt_u32_int",
            G::V(S::L, 1) | G::Other if !self.gpu => "shader_u32",
            _ => return,
        };
        let x = take(e);
        *e = self.call(helper.into(), x.sp, vec![x]);
    }
    /// Makes a literal of GPU code, or a choice of some, a long.
    fn long_lit(&mut self, e: &mut Expr) {
        let x = take(e);
        *e = self.call("shader_cvt_i64_i64".into(), x.sp, vec![x]);
    }
    /// `k*3000000000` goes into a long (`soft`): it is done with longs, so the value is exact. false: it is another value
    fn soft_long(&mut self, e: &mut Expr) -> bool {
        let x = soft(e);
        if !x.yes() && !x.far {
            return false;
        }
        if x.real || x.other {
            self.err("FDG0006", e.sp, "a number from 2^31 on makes this a u32, which goes into a long here: write long(k) for one of its parts, or u32(..) around it for the low 32 bits");
        } else {
            self.harden(e);
        }
        true
    }
    fn harden(&mut self, e: &mut Expr) {
        if exact_shift(e) {
            let x = take(e);
            *e = self.call("shader_cvt_i64_u32".into(), x.sp, vec![x]);
            return;
        }
        match &mut e.k {
            EK::Int(_) => self.long_lit(e),
            EK::Bin(op, a, b) => {
                let wraps = matches!(op, Op::Add | Op::Sub | Op::Mul);
                self.harden(a);
                self.harden(b);
                if wraps {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), x.sp, vec![x]);
                }
            }
            EK::Neg(a) => {
                self.harden(a);
                let x = take(e);
                *e = self.call("shader_i64".into(), x.sp, vec![x]);
            }
            EK::Inv(a) => self.harden(a),
            EK::Call(n, _, a, _) if n == "shader_u32" => {
                let mut x = a.remove(0);
                self.harden(&mut x);
                *e = x;
            }
            // of an int
            EK::Call(_, _, a, _) => {
                *e = a.remove(0);
                self.ints_long(e);
            }
            _ => {}
        }
    }
    /// The steps of an int expression are done with longs too: `k*1000000+3000000000`.
    /// An int next to a u32 of such a number: + - * of ints are steps of a u32 too, as in `k*3266489917+j*668265263`
    fn ints_u32(&mut self, e: &mut Expr) {
        match &mut e.k {
            EK::Int(_) => self.u32_lit(e),
            EK::Bin(Op::Add | Op::Sub | Op::Mul, a, b) if !is_int(a) || !is_int(b) => {
                self.ints_u32(a);
                self.ints_u32(b);
                let x = take(e);
                *e = self.call("shader_u32".into(), x.sp, vec![x]);
            }
            _ => self.keep_u32(e, &I1, &U1),
        }
    }
    fn ints_long(&mut self, e: &mut Expr) {
        match &mut e.k {
            EK::Int(_) => {}
            EK::Bin(op @ (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem), a, b) if !is_int(a) || !is_int(b) => {
                let wraps = !matches!(op, Op::Div | Op::Rem);
                self.ints_long(a);
                self.ints_long(b);
                if wraps {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), x.sp, vec![x]);
                }
            }
            EK::Bin(op @ (Op::Shl | Op::Shr), a, _) => {
                let wraps = *op == Op::Shl;
                self.long_item(a);
                if wraps {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), x.sp, vec![x]);
                }
            }
            EK::Bin(Op::BitAnd | Op::BitOr | Op::BitXor, a, b) => {
                self.long_item(a);
                self.long_item(b);
            }
            EK::Inv(a) => self.long_item(a),
            EK::Call(n, _, a, _) if matches!(n.as_str(), "min" | "max" | "abs") => {
                let wraps = n == "abs";
                a.iter_mut().for_each(|x| self.long_item(x));
                if wraps {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), x.sp, vec![x]);
                }
            }
            EK::Neg(a) => {
                self.ints_long(a);
                let x = take(e);
                *e = self.call("shader_i64".into(), x.sp, vec![x]);
            }
            _ => {
                let x = take(e);
                *e = self.call("shader_cvt_i64_int".into(), x.sp, vec![x]);
            }
        }
    }
    /// A negative literal next to a u32 of GPU code has the bits of one on the CPU too: `-100/u`.
    fn u32_lit(&mut self, e: &mut Expr) {
        if is_int(e) && !chosen(e, &|e| matches!(e.k, EK::Int(v) if v >= 0)) {
            let x = take(e);
            *e = self.call("shader_cvt_u32_int".into(), x.sp, vec![x]);
        }
    }
    /// The checker does an int expression that becomes a long in the long type, each step of it (`Checker::widen`): so
    /// each step wraps.
    fn wrap_wide(&mut self, e: &mut Expr) {
        let sp = e.sp;
        let wraps = match &mut e.k {
            EK::Bin(op, a, b) if !op.is_cmp() && !matches!(op, Op::And | Op::Or) => {
                self.wrap_wide(a);
                if !matches!(op, Op::Shl | Op::Shr) {
                    self.wrap_wide(b);
                }
                matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Shl)
            }
            EK::Neg(a) if !is_int(a) => {
                self.wrap_wide(a);
                true
            }
            EK::Inv(a) => {
                self.wrap_wide(a);
                false
            }
            EK::Call(n, _, a, _) if matches!(n.as_str(), "min" | "max" | "abs") => {
                a.iter_mut().for_each(|x| self.wrap_wide(x));
                n == "abs"
            }
            _ => false,
        };
        if wraps && !is_int(e) {
            let x = take(e);
            *e = self.call("shader_i64".into(), sp, vec![x]);
        }
    }
    /// Something a GPU cannot do, in a function that runs there.
    fn no_gpu(&mut self, sp: Span, what: &str) {
        if self.gpu {
            self.err("FDG0013", sp, format!("{what} cannot run on the GPU, and this function runs there (spec/shaders.md)"));
        }
    }

    /// Functions that run on the GPU: the entry points and all they call. Reports recursion.
    /// Adds `from` and the functions that they call to `out`.
    fn reachable(&mut self, p: &Prog, file_of: &dyn Fn(usize) -> usize, from: &[usize], out: &mut BTreeSet<usize>) {
        if from.iter().all(|i| out.contains(i)) {
            return;
        }
        let idx = index(p, file_of);
        let uses = self.uses;
        #[allow(clippy::too_many_arguments)]
        fn visit(p: &Prog, i: usize, idx: &Index, uses: &dyn Fn(usize, &str) -> Option<usize>, file_of: &dyn Fn(usize) -> usize, stack: &mut Vec<usize>, out: &mut BTreeSet<usize>, errs: &mut Vec<Diag>) {
            stack.push(i);
            out.insert(i);
            let mut calls = vec![];
            let file = file_of(p.funcs[i].sp.s);
            for s in &p.funcs[i].body {
                walk_stmt(s, &mut |e| {
                    if let EK::Call(n, sp, ..) = &e.k {
                        if let Some(j) = find(idx, uses, file, n) {
                            calls.push((j, *sp));
                        }
                    }
                }, &mut |_| {});
            }
            for (j, sp) in calls {
                if stack.contains(&j) {
                    errs.push(Diag::new("FDG0013", sp, format!("`{}` calls itself through this call; a GPU has no recursion: use a loop", p.funcs[j].name)));
                } else if !out.contains(&j) {
                    visit(p, j, idx, uses, file_of, stack, out, errs);
                }
            }
            stack.pop();
        }
        for &i in from {
            if !out.contains(&i) {
                visit(p, i, &idx, uses, file_of, &mut vec![], out, &mut self.errs);
            }
        }
    }

    fn func(&mut self, f: &mut Func, gpu: bool) {
        self.gpu = gpu;
        self.scopes = vec![HashMap::new()];
        self.params.clear();
        self.closures = f.params.iter().filter(|p| matches!(p.2, TyEx::Fn(..))).map(|p| p.0.clone()).collect();
        if gpu && f.ext.is_some() {
            self.err("FDG0013", f.sp, "a C function cannot run on the GPU");
        }
        // Entry buffers can be forwarded to helpers.
        let entry = gpu && self.entries.contains(&f.sp.s);
        self.stage = if entry { self.stages.get(&f.sp.s).copied() } else { None };
        self.img_fmt.clear();
        self.mesh_out.clear();
        self.uniform_arr.clear();
        let mut checks = vec![];
        for i in 0..f.params.len() {
            if entry && self.mesh_attrs.contains(&(f.params[i].1.s, f.params[i].1.e)) {
                self.mesh_out.insert(f.params[i].0.clone());
            }
            if let (true, Some(n)) = (entry && matches!(f.params[i].2, TyEx::Arr(_)), self.uniform_attrs.get(&(f.params[i].1.s, f.params[i].1.e)).copied()) {
                let name = f.params[i].0.clone();
                let sp = f.params[i].1;
                checks.push(length_check(mk(EK::Var(name.clone(), 0), sp), &name, n, &format!("@uniform({n}) {name}"), sp));
                self.uniform_arr.insert(name);
            }
            if gpu && matches!(&f.params[i].2, TyEx::Name(n, _) if n == "ray_query") {
                self.err("FDG0013", f.params[i].1, "a ray_query stays in the function that makes it; pass the acceleration_structure and make the query there");
            }
            let table = self.table_len.get(&(f.params[i].1.s, f.params[i].1.e)).copied().filter(|_| entry);
            let g = match table {
                Some(n) => {
                    let (name, sp) = (f.params[i].0.clone(), f.params[i].1);
                    checks.push(length_check(mk(EK::Var(name.clone(), 0), sp), &name, n, &format!("{name}, a table of {n} textures,"), sp));
                    G::Arr(Box::new(G::Tex), n)
                }
                None => {
                    let array = matches!(f.params[i].2, TyEx::Arr(_));
                    self.ty(&mut f.params[i].2, entry || array)
                },
            };
            // the arrays of fixed length in a uniform; in a storage buffer, those of the first item
            if entry {
                let name = &f.params[i].0;
                let sp = f.params[i].1;
                let path = |of: Expr, path: &[String]| path.iter().fold(of, |e, f| mk(EK::Field(Box::new(e), f.clone(), sp, 0), sp));
                let var = mk(EK::Var(name.clone(), 0), sp);
                let (st, first) = match &g {
                    G::St(_) => (&g, None),
                    G::Buf(t) => (&**t, Some(mk(EK::Index(Box::new(var.clone()), Box::new(mk(EK::Int(0), sp))), sp))),
                    _ => (&g, None),
                };
                for (p, n) in super::layout::lengths(st, &self.structs) {
                    let (of, shown) = match &first {
                        Some(x) => (path(x.clone(), &p), format!("{name}[0].{}", p.join("."))),
                        None => (path(var.clone(), &p), format!("{name}.{}", p.join("."))),
                    };
                    let c = length_check(of, &shown, n, &format!("{shown}, a field of {n} items,"), sp);
                    checks.push(match &first {
                        // an empty buffer has no item
                        Some(_) => {
                            let len = mk(EK::Call("len".into(), sp, vec![var.clone()], Callee::Builtin(B::Len)), sp);
                            Stmt { k: SK::If(mk(EK::Bin(Op::Gt, Box::new(len), Box::new(mk(EK::Int(0), sp))), sp), vec![c], vec![]), sp }
                        }
                        None => c,
                    });
                }
            }
            if let Some(fm) = self.formats.get(&(f.params[i].1.s, f.params[i].1.e)) {
                self.img_fmt.insert(f.params[i].0.clone(), fm.clone());
            }
            if gpu && !entry && g == G::Img {
                self.err("FDG0013", f.params[i].1, "an image2d is a parameter of an entry point only (WGSL passes no storage texture to a function); return the color and store it there");
            }
            self.params.insert(f.params[i].0.clone());
            self.scopes[0].insert(f.params[i].0.clone(), g);
        }
        self.ret = match &mut f.ret {
            Some(t) => self.ty(t, false),
            None => G::Void,
        };
        if gpu && self.ret == G::RayQ {
            self.err("FDG0013", f.sp, "a ray_query stays in the function that makes it; return its hit, ray_committed(q)");
        }
        if let (true, Some(a), Some(b)) = (gpu, f.body.first(), f.body.last()) {
            let (s, e) = (a.sp.s, b.sp.e);
            for sp in self.checked.clone().into_iter().filter(|c| s <= c.s && c.e <= e) {
                self.no_gpu(Span { e: sp.s + "checked".len(), ..sp }, "`checked`");
            }
        }
        let mut body = std::mem::take(&mut f.body);
        self.table_seen.clear();
        self.table_used.clear();
        self.block(&mut body);
        for sp in std::mem::take(&mut self.table_seen) {
            if !self.table_used.contains(&(sp.s, sp.e)) {
                self.err("FDG0013", sp, "a texture of a table is read where it is taken: sample(textures[i], s, uv), load(textures[i], p) or size(textures[i]); keep the index, not the texture");
            }
        }
        checks.append(&mut body);
        f.body = checks;
    }

    /// The type of a written type; makes a u32 variable a long, and reports types the GPU lacks.
    fn ty(&mut self, t: &mut TyEx, buf: bool) -> G {
        let g = self.g(t);
        if self.gpu {
            let bad = match (&g, &*t) {
                (G::Other, _) => Some("this type"),
                (G::Buf(i), _) if !buf || !matches!(**i, G::V(..) | G::M(_) | G::St(_) | G::Addr) => Some("an array, except a parameter bound to an entry buffer (pass an item, as f(xs[i])),"),
                (G::St(_), _) if !buf && !super::layout::lengths(&g, &self.structs).is_empty() => Some("a struct with an array of fixed length, except as a parameter of an entry point (use its fields there, as p.items[i]),"),
                _ => None,
            };
            if let Some(m) = bad {
                let sp = match &*t {
                    TyEx::Name(_, sp) | TyEx::Map(_, sp, _) | TyEx::Opt(_, sp) | TyEx::Res(_, _, sp) => *sp,
                    TyEx::Arr(x) => match &**x {
                        TyEx::Name(_, sp) => *sp,
                        _ => Span::default(),
                    },
                    TyEx::Fn(..) => Span::default(),
                    TyEx::Gen(_, sp, _) => *sp,
                };
                self.no_gpu(sp, &format!("{m} `{}`", crate::parser::show_ty(t)));
            }
        }
        rename_ty(t, self.gpu);
        g
    }

    /// Return type of the function `n` seen from the current file, and whether it is C. A function of another
    /// file (shapes.area) is that of the module; where the module is not known, all functions of that name in other files must agree.
    fn func_of(&self, n: &str) -> Option<(G, bool)> {
        if let Some(f) = self.known((self.file, n.to_string())) {
            return Some((f.1.clone(), f.2));
        }
        let (m, short) = n.split_once('.')?;
        // a generic function of that file is in no table: another file's function of the same name says nothing about it
        if let Some(file) = (self.uses)(self.file, m) {
            return self.known((file, short.to_string())).map(|f| (f.1.clone(), f.2));
        }
        let all: Vec<_> = self.funcs.iter().filter(|((f, x), _)| *f != self.file && x == short && !(self.gpu && self.no_shader.contains(&(*f, x.clone())))).map(|(_, v)| v).collect();
        let first = all.first()?;
        all.iter().all(|v| v.1 == first.1).then(|| (first.1.clone(), first.2))
    }

    /// Does `e` have a number that no int holds, or a constant with one? Then only the checker knows what is a long in it.
    fn has_far(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Int(v) => !is_i32(*v),
            EK::Bin(op, ..) if op.is_cmp() => false,
            EK::Var(n, _) => self.item(n).and_then(|x| self.nums.get(&x)).is_some_and(|(v, long)| *long || !is_i32(*v)),
            _ => {
                let mut far = false;
                crate::fast::parts(e, &mut |x| far |= self.has_far(x));
                far
            }
        }
    }
    /// The file and the name of an item, for `Name` and `module.Name` in this file
    fn item(&self, n: &str) -> Option<(usize, String)> {
        match n.split_once('.') {
            Some((m, x)) => (self.uses)(self.file, m).map(|f| (f, x.to_string())),
            None => Some((self.file, n.to_string())),
        }
    }
    /// The function that a call of `n` means: not one that shaders cannot call, in a shader
    fn known(&self, at: (usize, String)) -> Option<&(Vec<G>, G, bool)> {
        self.funcs.get(&at).filter(|_| !self.gpu || !self.no_shader.contains(&at))
    }

    /// Is `n(args)` a call of the built-in function, though a generic function of the program or one of an interface has its
    /// name? Only when that one does not take such arguments.
    fn passes_by(&self, n: &str, ts: &[G], args: &[Expr]) -> bool {
        let Some(all) = self.open.get(&(self.file, n.to_string())) else { return false };
        if !(G::builtin(n).is_some() || INTR.iter().any(|f| f.0 == n) || FUNCS.iter().any(|f| f.0 == n)) {
            return false;
        }
        let ts: Vec<G> = ts.iter().zip(args).map(|(t, a)| self.beside(t.clone(), a.sp)).collect();
        !all.iter().any(|ps| ps.len() == ts.len() && ps.iter().zip(ts.iter().zip(args)).enumerate().all(|(i, (p, (t, a)))| p.takes(t, a, i == 0)))
    }

    /// The types of the parameters of the function `n`, also of `shapes.area`.
    fn params_of(&self, n: &str) -> Option<Vec<G>> {
        let here = self.known((self.file, n.to_string()));
        let there = || n.split_once('.').and_then(|(m, short)| self.known(((self.uses)(self.file, m)?, short.to_string())));
        here.or_else(there).map(|f| f.0.clone())
    }

    /// The number that a constant is in GPU code, and if it is a long
    fn num_of(&self, n: &str) -> Option<(i128, bool)> {
        if !self.gpu || self.scopes.iter().any(|s| s.contains_key(n)) {
            return None;
        }
        let (f, x) = match n.split_once('.') {
            Some((m, x)) => ((self.uses)(self.file, m)?, x),
            None => (self.file, n),
        };
        self.nums.get(&(f, x.to_string())).copied()
    }
    /// The value of an expression of numbers alone, as the CPU has it, and if it is a long: then all its steps are longs
    fn exact(&self, e: &Expr) -> Option<(i128, bool)> {
        fn long(l: &Lower, e: &Expr) -> bool {
            match &e.k {
                EK::Int(v) => !is_i32(*v) || l.longs.contains(&(l.file, e.sp.s, e.sp.e)),
                EK::Var(n, _) => l.num_of(n).is_some_and(|x| x.1),
                EK::Neg(x) | EK::Inv(x) | EK::Bin(Op::Shl | Op::Shr, x, _) => long(l, x),
                EK::Bin(_, a, b) => long(l, a) || long(l, b),
                EK::Call(n, ..) => n == "shader_cvt_i64_i64" || far(e).is_some(),
                _ => false,
            }
        }
        fn value(l: &Lower, e: &Expr, wide: bool) -> Option<i128> {
            let v = match &e.k {
                EK::Int(v) => *v,
                EK::Var(n, _) => l.num_of(n)?.0,
                EK::Neg(x) => -value(l, x, wide)?,
                EK::Inv(x) => !value(l, x, wide)?,
                EK::Bin(op, a, b) => match compute(*op, value(l, a, wide)?, value(l, b, wide)?, wide)? {
                    EK::Int(v) => v,
                    _ => return None,
                },
                EK::Call(n, _, a, _) if n == "shader_cvt_i64_i64" || far(e).is_some() => value(l, &a[0], wide)?,
                _ => return None,
            };
            (if wide { i64::try_from(v).is_ok() } else { is_i32(v) }).then_some(v)
        }
        let wide = long(self, e);
        value(self, e, wide).map(|v| (v, wide)).or_else(|| value(self, e, true).filter(|_| self.has_const(e)).map(|v| (v, true)))
    }

    /// The same for a part of it that must be a long by its type, a number too
    fn long_item(&mut self, e: &mut Expr) {
        if is_int(e) { self.long_lit(e) } else { self.ints_long(e) }
    }
    /// Is there a computed constant in this int expression, `const GB = 1024*1024*1024`? What goes into a long is then done with longs.
    fn has_const(&self, e: &Expr) -> bool {
        match &e.k {
            EK::Int(_) => self.longs.contains(&(self.file, e.sp.s, e.sp.e)),
            EK::Var(n, _) => self.num_of(n).is_some() && self.const_ty(n) == G::Other,
            EK::Neg(x) | EK::Inv(x) | EK::Bin(Op::Shl | Op::Shr, x, _) => self.has_const(x),
            EK::Bin(_, a, b) => self.has_const(a) || self.has_const(b),
            EK::Call(n, _, a, _) if matches!(n.as_str(), "min" | "max" | "abs") => a.iter().any(|x| self.has_const(x)),
            _ => false,
        }
    }
    /// `NONE+1` of u32 numbers, `-NONE` and `~NONE`: its low 32 bits in a u32, but its value where that counts (`far`)
    fn low_bits(&mut self, v: i128, sp: Span) -> Expr {
        let x = mk(EK::Int(v), sp);
        self.call("shader_u32".into(), sp, vec![x])
    }
    /// `a op b` of numbers alone, if it is one of longs
    fn computed(&self, e: &Expr) -> Option<EK> {
        let EK::Bin(op, a, b) = &e.k else { return None };
        if op.is_cmp() {
            let (x, y) = (self.exact(a)?, self.exact(b)?);
            return if x.1 || y.1 { compute(*op, x.0, y.0, true) } else { None };
        }
        self.exact(e).filter(|x| x.1).map(|x| EK::Int(x.0))
    }

    fn look(&self, n: &str) -> G {
        for s in self.scopes.iter().rev() {
            if let Some(g) = s.get(n) {
                return g.clone();
            }
        }
        // `const N = 8*8`
        match self.const_ty(n) {
            G::Other if self.num_of(n).is_some() => I1,
            g => g,
        }
    }
    /// The type that a constant has by its literal or the type written there
    fn const_ty(&self, n: &str) -> G {
        let at = match n.split_once('.') {
            Some((m, x)) => (self.uses)(self.file, m).map(|f| (f, x)),
            None => Some((self.file, n)),
        };
        let at = at.map(|(f, x)| (f, x.to_string()));
        match at.and_then(|x| self.consts.get(&x).or_else(|| self.globals.get(&x).filter(|_| !self.gpu))) {
            // outside GPU code an ordinary array
            Some(G::Arr(t, _)) if !self.gpu => G::Buf(t.clone()),
            g => g.cloned().unwrap_or(G::Other),
        }
    }

    /// A write to lanes of a column whose number is not a literal, `m[i].y = v`: m[i] is a call that gives a copy, so
    /// shader_put_lane writes to the matrix itself. True: `val` is the call to make instead.
    fn column_write(&mut self, place: &mut Expr, at: &Place, op: Option<Op>, val: &mut Expr, tv: &G, sp: Span) -> bool {
        if !in_column(place) {
            return false;
        }
        let lanes = match (at, &place.k) {
            (Place::Swz(_, l), _) => l.clone(),
            (_, EK::Field(_, f, ..)) if f.len() > 1 => return false, // no lanes: `place` has reported it
            (_, EK::Field(_, f, ..)) => f.clone(),
            _ => String::new(),
        };
        if op.is_some() || lanes.len() > 1 {
            self.once(place);
        }
        let (EK::Field(col, ..) | EK::Index(col, _)) = &mut place.k else { unreachable!() };
        let EK::Call(name, _, a, _) = &mut col.k else { unreachable!() };
        let mat = name.rsplit('_').next().unwrap_or("").to_string();
        if lanes.len() > 1 && !matches!(a[1].k, EK::Var(..)) {
            self.before(&mut a[1]);
        }
        let (m, i, col) = (a[0].clone(), a[1].clone(), (**col).clone());
        let vec = mat.replace("mat", "vec");
        let t = G::V(S::F, lanes.len().max(1) as u8);
        let j = match &place.k {
            EK::Index(_, j) => Some(in_lanes((**j).clone(), G::builtin(&mat).map_or(4, |g| g.lanes()), sp)),
            _ => None,
        };
        let mut v = take(val);
        if let Some(o) = op {
            let cur = match &j {
                Some(j) => self.call(format!("shader_at_{vec}"), sp, vec![col, j.clone()]),
                None if lanes.len() > 1 => self.call(format!("shader_swz_{vec}_{lanes}"), sp, vec![col]),
                None => place.clone(),
            };
            v = self.bin(o, cur, t, v, tv.clone(), sp).0;
        } else if (t.is_value() || tv.is_value()) && t != *tv && *tv != G::Other {
            self.err("FDG0006", v.sp, format!("this is a {}, not a {}", tv.name(), t.name()));
        }
        let put = |l: &mut Self, j: Expr, v: Expr| l.call(format!("shader_put_lane_{mat}"), sp, vec![m.clone(), i.clone(), j, v]);
        let lane = |c: char| mk(EK::Int("xyzw".find(c).unwrap_or(0) as i128), sp);
        if let Some(j) = j {
            *val = put(self, j, v);
        } else if lanes.len() == 1 {
            *val = put(self, lane(lanes.chars().next().unwrap_or('x')), v);
        } else {
            self.before(&mut v);
            let last = lanes.len() - 1;
            for (k, c) in lanes.chars().enumerate() {
                let x = mk(EK::Field(Box::new(v.clone()), LANES[k].into(), sp, 0), sp);
                let c = put(self, lane(c), x);
                if k == last {
                    *val = c;
                } else {
                    self.pre.push(Stmt { k: SK::Expr(c), sp });
                }
            }
        }
        true
    }

    fn block(&mut self, b: &mut Vec<Stmt>) {
        self.scopes.push(HashMap::new());
        let mut i = 0;
        while i < b.len() {
            self.stmt(&mut b[i]);
            let pre = std::mem::take(&mut self.pre);
            let n = pre.len();
            b.splice(i..i, pre);
            i += n + 1;
        }
        self.scopes.pop();
    }
    /// `place op= x` becomes `place = place op x`: calls in the indexes of the place run only once, before it.
    fn once(&mut self, place: &mut Expr) {
        fn calls(e: &Expr) -> bool {
            let mut yes = match &e.k {
                EK::Call(n, ..) => !n.starts_with("shader_"),
                EK::CallFn(..) | EK::Match(_) => true,
                _ => false,
            };
            crate::fast::parts(e, &mut |x| yes = yes || calls(x));
            yes
        }
        match &mut place.k {
            EK::Field(x, ..) => return self.once(x),
            EK::Index(a, i) => {
                self.once(a);
                if calls(i) {
                    self.before(i);
                }
            }
            // a column of a matrix: a copy of it would take the write
            EK::Call(n, _, a, _) if n.starts_with("shader_at_") => {
                self.once(&mut a[0]);
                if calls(&a[1]) {
                    self.before(&mut a[1]);
                }
            }
            EK::Call(..) | EK::CallFn(..) => self.before(place),
            _ => {}
        }
    }
    fn before(&mut self, e: &mut Expr) {
        let (n, sp) = (format!("once_{}_{}", e.sp.s, self.pre.len()), e.sp);
        let x = std::mem::replace(e, mk(EK::Var(n.clone(), 0), sp));
        self.pre.push(Stmt { k: SK::Let(n, sp, sp, false, None, x, 0), sp });
    }

    fn call(&mut self, name: String, sp: Span, args: Vec<Expr>) -> Expr {
        if name != UNKNOWN {
            self.need.insert(name.clone());
        }
        mk(EK::Call(name, sp, args, Callee::Unresolved), sp)
    }

    /// Copies a vector, matrix, or in GPU code a struct, that is read from a variable, field or item, since
    /// these are values on a GPU but shared on the CPU.
    fn copy(&mut self, e: &mut Expr, t: &G) {
        // a struct that is not known, or has a mistake in it, is an error of the checker, at its place
        if is_place(e) && (t.is_value() || (self.gpu && matches!(t, G::St(n) if self.structs.contains_key(n)))) {
            let x = take(e);
            *e = self.call(super::prelude::copy_name(t), x.sp, vec![x]);
        }
    }

    /// A zero of the type `g`, lowered; None for nothing.
    fn zero_of(&mut self, g: &G, sp: Span) -> Option<Expr> {
        let mut e = self.zero_raw(g, sp)?;
        self.ex(&mut e);
        Some(e)
    }
    /// The same, not lowered yet.
    fn zero_raw(&self, g: &G, sp: Span) -> Option<Expr> {
        let num = |s: S| if s.float() { mk(EK::Float(0.0), sp) } else { mk(EK::Int(0), sp) };
        Some(match g {
            G::V(S::B, 1) => mk(EK::Bool(false), sp),
            G::V(s, 1) => num(*s),
            G::V(k, _) if *k != S::B => {
                mk(EK::Call(g.name(), sp, vec![num(*k)], Callee::Unresolved), sp)
            }
            G::M(_) => {
                let k = g.kind().unwrap();
                mk(EK::Call(g.name(), sp, vec![num(k)], Callee::Unresolved), sp)
            }
            G::St(k) => {
                let fs = self.structs.get(k).cloned().unwrap_or_default();
                let mut inits = vec![];
                for (i, (f, t)) in fs.iter().enumerate() {
                    inits.push(Init { name: f.clone(), sp, idx: i, val: self.zero_raw(t, sp)? });
                }
                mk(EK::Struct(k.rsplit('.').next().unwrap().to_string(), inits), sp)
            }
            _ => return None,
        })
    }

    fn stmt(&mut self, s: &mut Stmt) {
        // discard(): drops the pixel. On the CPU the fragment shader returns zeros there.
        if let SK::Expr(Expr { k: EK::Call(n, nsp, a, _), .. }) = &s.k {
            if n == "discard" && a.is_empty() {
                let sp = *nsp;
                if self.stage != Some("fragment") {
                    self.err("FDG0013", sp, "`discard()` stands in the body of a fragment shader only (a @fragment function)");
                    s.k = SK::Expr(mk(EK::Known, sp));
                    return;
                }
                let call = self.call("shader_x_discard".into(), sp, vec![]);
                let r = self.ret.clone();
                let ret = self.zero_of(&r, sp);
                s.k = SK::If(mk(EK::Bool(true), sp), vec![Stmt { k: SK::Expr(call), sp }, Stmt { k: SK::Return(ret), sp }], vec![]);
                return;
            }
        }
        match &mut s.k {
            SK::Let(name, _, _, _, t, v, _) => {
                let fun = matches!(t, Some(TyEx::Fn(..))) || match &v.k {
                    EK::Fun(..) => true,
                    EK::Var(f, _) => if self.scopes.iter().any(|s| s.contains_key(f)) { self.closures.contains(f) } else { self.func_of(f).is_some() },
                    _ => false,
                };
                let mut tv = self.ex(v);
                if fun {
                    self.closures.insert(name.clone());
                }
                let g = match t {
                    Some(t) => {
                        let g = self.ty(t, false);
                        tv = self.fit_half(v, &tv, &g);
                        if (g.is_value() || tv.is_value()) && tv != G::Other && g != G::Other && g != tv && !(tv == I1 && g == U1) {
                            self.err("FDG0006", v.sp, format!("this is a {}, not a {}", tv.name(), g.name()));
                        }
                        self.keep_u32(v, &tv, &g);
                        g
                    }
                    None => {
                        // a float of GPU code is an f32, also `var total = 0.0`, as on the GPU
                        if self.gpu && tv == F1 {
                            *t = Some(TyEx::Name("f32".into(), v.sp));
                        }
                        // `let far = 9000000000` is a long
                        if let Some(x) = far(v) {
                            (v.k, tv) = (EK::Int(x), I1);
                        }
                        if self.gpu && tv == I1 && matches!(v.k, EK::Int(x) if !fits_32(x) && i64::try_from(x).is_ok()) {
                            self.long_lit(v);
                            tv = G::V(S::L, 1);
                        }
                        if self.is_item(v) { G::Other } else { tv }
                    }
                };
                if g == G::RayQ && !matches!(&v.k, EK::Call(n, ..) if n == "shader_rq_new") {
                    self.err("FDG0013", v.sp, "a ray_query is made in a let or var of its own: var q = ray_query(scene, origin, dir, tmin, tmax, flags, mask)");
                }
                if self.gpu && (matches!(g, G::Arr(..)) || !super::layout::lengths(&g, &self.structs).is_empty()) {
                    self.err("FDG0013", v.sp, "on the GPU an array of fixed length stays in its buffer: use it there, as p.items[i]");
                }
                if self.gpu && (matches!(g, G::Buf(_)) || g.is_res()) && !private_array(v) {
                    self.err("FDG0013", v.sp, "on the GPU, a buffer or texture is used by the name of its parameter only");
                }
                self.copy(v, &g);
                let n = name.clone();
                self.scopes.last_mut().unwrap().insert(n, g);
            }
            SK::Assign(place, op, val) => {
                self.found.written.insert((place.sp.s, place.sp.e));
                let tv = self.ex(val);
                if let Some(r) = root(place) {
                    if self.uniform_arr.contains(r) && !matches!(place.k, EK::Var(..)) {
                        self.err("FDG0007", place.sp, format!("`{r}` is a @uniform(n) array, which a shader only reads; without @uniform it is a storage buffer, which it can write"));
                    }
                    if self.mesh_out.contains(r) {
                        let whole = matches!(&place.k, EK::Index(a, _) if matches!(a.k, EK::Var(..)));
                        if !whole || op.is_some() {
                            self.err("FDG0013", place.sp, format!("an output of a mesh shader is written item by item: {r}[i] = value, all of it at once"));
                        }
                    }
                    if self.look(r) == G::RayQ {
                        self.err("FDG0013", place.sp, "a ray_query cannot be assigned; make a new one with ray_query(...)");
                    }
                }
                if !matches!(place.k, EK::Var(..)) {
                    if let Some(r) = root(place) {
                        let t = self.look(r);
                        if self.params.contains(r) && ((self.gpu && !matches!(t, G::Buf(_))) || t.is_value()) {
                            let m = if t.is_value() { "a vector or matrix" } else { "read-only, also its parts, in GPU code" };
                            self.err("FDG0007", place.sp, format!("`{r}` is a parameter: {m}; copy it into a var"));
                        }
                    }
                }
                let at = self.place(place);
                if self.column_write(place, &at, op.take_if(|_| in_column(place)), val, &tv, s.sp) {
                    s.k = SK::Expr(take(val));
                    return;
                }
                match at {
                    Place::Plain(t) => {
                        if let Some(o) = *op {
                            if t.is_value() || tv.is_value() || t == U1 || t == H1 || (self.gpu && t == G::V(S::L, 1)) {
                                self.once(place);
                                let (e, tv) = self.bin(o, place.clone(), t.clone(), take(val), tv, val.sp);
                                *val = e;
                                self.keep_u32(val, &tv, &t);
                                *op = None;
                            }
                        } else {
                            let tv = self.fit_half(val, &tv, &t);
                            self.keep_u32(val, &tv, &t);
                            if (t.is_value() || tv.is_value()) && t != tv && t != G::Other && tv != G::Other {
                                self.err("FDG0006", val.sp, format!("this is a {}, not a {}", tv.name(), t.name()));
                            }
                            // a vector is copied into the one there, which belongs to this place only
                            let into = match &place.k {
                                EK::Var(..) | EK::Field(..) => true,
                                EK::Index(a, _) => matches!(root(a).map(|r| self.look(r)), Some(G::Buf(_))) && matches!(a.k, EK::Var(..)),
                                _ => false,
                            };
                            if t.is_value() && t == tv && into {
                                let (pl, v) = (take(place), take(val));
                                let c = self.call(format!("shader_assign_{}", t.name()), s.sp, vec![pl, v]);
                                s.k = SK::Expr(c);
                                return;
                            }
                            self.copy(val, &t);
                        }
                        // an i64 item or field is a long on the CPU
                        if self.gpu && t == G::V(S::L, 1) && !matches!(place.k, EK::Var(..)) {
                            let v = take(val);
                            *val = self.call("shader_wr_i64".into(), v.sp, vec![v]);
                        }
                    }
                    Place::Swz(bt, lanes) => {
                        if op.is_some() {
                            self.once(place);
                        }
                        let EK::Field(base, ..) = take(place).k else { unreachable!() };
                        let lt = bt.with(bt.kind().unwrap());
                        let lt = G::V(lt.kind().unwrap(), lanes.len() as u8);
                        let mut v = take(val);
                        if let Some(o) = *op {
                            let cur = self.call(format!("shader_swz_{}_{lanes}", bt.name()), base.sp, vec![(*base).clone()]);
                            v = self.bin(o, cur, lt.clone(), v, tv.clone(), s.sp).0;
                        } else if tv != lt && tv != G::Other {
                            self.err("FDG0006", v.sp, format!("this is a {}, not a {}", tv.name(), lt.name()));
                        }
                        let c = self.call(format!("shader_set_{}_{lanes}", bt.name()), s.sp, vec![*base, v]);
                        s.k = SK::Expr(c);
                    }
                    Place::At(bt) => {
                        if op.is_some() {
                            self.once(place);
                        }
                        let EK::Index(base, i) = take(place).k else { unreachable!() };
                        let i = Box::new(in_lanes(*i, bt.lanes(), s.sp));
                        let it = match &bt {
                            G::M(n) => G::V(S::F, *n),
                            t => G::V(t.kind().unwrap(), 1),
                        };
                        let mut v = take(val);
                        if let Some(o) = *op {
                            let cur = self.call(format!("shader_at_{}", bt.name()), base.sp, vec![(*base).clone(), (*i).clone()]);
                            v = self.bin(o, cur, it.clone(), v, tv, s.sp).0;
                        } else {
                            self.keep_u32(&mut v, &tv, &it);
                        }
                        let c = self.call(format!("shader_put_{}", bt.name()), s.sp, vec![*base, *i, v]);
                        s.k = SK::Expr(c);
                    }
                }
            }
            SK::Expr(e) => {
                self.ex(e);
            }
            SK::If(c, a, b) => {
                self.ex(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => {
                self.ex(c);
                self.block(b);
            }
            SK::For(n, _, a, b, body, _) => {
                let (ta, tb) = (self.ex(a), self.ex(b));
                for (e, t) in [(&*a, &ta), (&*b, &tb)] {
                    if self.gpu && matches!(*t, I1 | G::V(S::L, 1)) && number(e).is_some_and(|v| !fits_32(v)) && ta != G::V(S::Q, 1) && tb != G::V(S::Q, 1) {
                        self.err("FDG0006", e.sp, "a range of GPU code counts in int, u32 or u64: write u64(x) for a number beyond 32 bits");
                        break;
                    }
                }
                let t = if ta == U1 || tb == U1 { U1 } else if ta == I1 || tb == I1 { I1 } else { G::Other };
                if self.gpu && t == U1 {
                    self.keep_u32(a, &ta, &t);
                    self.keep_u32(b, &tb, &t);
                }
                self.scopes.push(HashMap::from([(n.clone(), t)]));
                self.block(body);
                self.scopes.pop();
            }
            SK::Each(n, _, it, body, _) => {
                let t = match self.ex(it) {
                    G::Buf(t) => *t,
                    _ => G::Other,
                };
                self.no_gpu(s.sp, "`for x in items`");
                self.scopes.push(items(std::iter::once((&*n, &t))));
                self.block(body);
                self.scopes.pop();
            }
            SK::Return(Some(e)) => {
                let t = self.ex(e);
                let r = self.ret.clone();
                let t = self.fit_half(e, &t, &r);
                self.keep_u32(e, &t, &r);
                if (t.is_value() || r.is_value()) && t != r && t != G::Other && r != G::Other {
                    self.err("FDG0006", e.sp, format!("this is a {}, but the function returns {}", t.name(), r.name()));
                }
                self.copy(e, &t);
            }
            SK::Return(None) | SK::Break | SK::Continue => {}
            SK::Assert(e) => {
                self.no_gpu(s.sp, "`assert`");
                self.ex(e);
            }
            SK::Match(m) => {
                self.no_gpu(s.sp, "`match` and `if let`");
                self.matching(m);
            }
            SK::Conc(c) => {
                self.no_gpu(s.sp, "`parallel` and `lock`");
                match &mut **c {
                    Conc::For { name, a, b, body, .. } => {
                        self.ex(a);
                        self.ex(b);
                        self.scopes.push(HashMap::from([(name.clone(), G::Other)]));
                        self.block(body);
                        self.scopes.pop();
                    }
                    Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| {
                        self.ex(&mut l.e);
                    }),
                    Conc::Lock { m, name, body, .. } => {
                        self.ex(m);
                        self.scopes.push(HashMap::from([(name.clone(), G::Other)]));
                        self.block(body);
                        self.scopes.pop();
                    }
                }
            }
        }
    }

    /// Gives the type of the arms if all have the same.
    fn matching(&mut self, m: &mut Match) -> G {
        self.ex(&mut m.on);
        let mut all = None;
        for a in &mut m.arms {
            let mut sc = HashMap::new();
            for p in &a.pats {
                if let PK::Name(_, _, _, Some(ns)) = &p.k {
                    for (n, _) in ns {
                        sc.insert(n.clone(), G::Other);
                    }
                }
            }
            self.scopes.push(sc);
            self.block(&mut a.body);
            if let Some(v) = &mut a.value {
                let t = self.ex(v);
                all = if all.is_none_or(|x| x == t) && !matches!(t, G::Buf(_)) { Some(t) } else { Some(G::Other) };
            }
            self.scopes.pop();
        }
        all.unwrap_or(G::Other)
    }

    /// The left side of an assignment.
    fn place(&mut self, e: &mut Expr) -> Place {
        let sp = e.sp;
        match self.place_seen(e) {
            Place::Plain(g) => Place::Plain(self.found(g, sp)),
            p => p,
        }
    }
    fn place_seen(&mut self, e: &mut Expr) -> Place {
        match &mut e.k {
            EK::Field(x, name, nsp, _) => {
                self.found.written.insert((x.sp.s, x.sp.e));
                let t = self.ex(x);
                match &t {
                    G::V(_, n @ 2..) => match swizzle(name, *n) {
                        Some(l) if l.len() == 1 => {
                            *name = l;
                            Place::Plain(G::V(t.kind().unwrap(), 1))
                        }
                        Some(l) => {
                            if has_repeats(&l) {
                                self.err("FDG0007", *nsp, "a swizzle with a repeated lane cannot be assigned");
                            }
                            Place::Swz(t, l)
                        }
                        None => {
                            self.bad_lane(&t, name, *nsp);
                            Place::Plain(G::Other)
                        }
                    },
                    // outside GPU code a u32 field or item takes a long that must fit, as everywhere (SPEC.md)
                    G::St(s) => Place::Plain(self.read(self.field_ty(s, name))),
                    _ => Place::Plain(G::Other),
                }
            }
            EK::Index(a, i) => {
                self.found.written.insert((a.sp.s, a.sp.e));
                let t = self.ex(a);
                let ti = self.ex(i);
                lane_index(i, &ti, &t);
                self.lane_there(a, i, &t);
                match t {
                    G::Buf(t) | G::Arr(t, _) => Place::Plain(self.read(*t)),
                    t @ (G::V(_, 2..) | G::M(_)) if lit_index(i, t.lanes()).is_some() => {
                        let k = lit_index(i, t.lanes()).unwrap();
                        let EK::Index(a, _) = take(e).k else { unreachable!() };
                        let sp = e.sp;
                        *e = mk(EK::Field(a, LANES[k].into(), sp, 0), sp);
                        Place::Plain(item(&t))
                    }
                    t @ (G::V(_, 2..) | G::M(_)) => Place::At(t),
                    _ => Place::Plain(G::Other),
                }
            }
            // a constant is no place: the checker says so
            EK::Var(n, _) if self.num_of(n).is_some() => Place::Plain(self.look(n)),
            _ => Place::Plain(self.ex(e)),
        }
    }

    fn field_ty(&self, s: &str, f: &str) -> G {
        match self.structs.get(s).and_then(|fs| fs.iter().find(|x| x.0 == f)) {
            // outside GPU code [T; N] is an ordinary array
            Some((_, G::Arr(t, _))) if !self.gpu => G::Buf(t.clone()),
            x => x.map_or(G::Other, |x| x.1.clone()),
        }
    }
    fn bad_lane(&mut self, t: &G, name: &str, sp: Span) {
        let lanes = &"xyzw"[..t.lanes() as usize];
        self.err("FDG0005", sp, format!("a {} has no `{name}`; its lanes are {}, read together as in v.{}", t.name(), lanes.chars().map(String::from).collect::<Vec<_>>().join(", "), &lanes[..2]));
    }

    /// The type of an operator of a struct. A number may be a literal that fits another type of number.
    fn op_ty(&mut self, name: &str, ts: &[G]) -> G {
        // `>` is made from `<`, `!=` from `==`
        let name = match name {
            ">" | "<=" | ">=" => "<",
            "!=" => "==",
            n => n,
        };
        let fits = |p: &G, t: &G| p == t || (*t == G::Other || t.is_scalar()) && (*p == G::Other || p.is_scalar());
        let same = |o: &&(String, Vec<G>, G, usize)| o.0 == name && o.1 == ts;
        let near = |o: &&(String, Vec<G>, G, usize)| o.0 == name && o.1.len() == ts.len() && o.1.iter().zip(ts).all(|(p, t)| fits(p, t));
        let mut found: Vec<_> = self.ops.iter().filter(same).take(1).collect();
        if found.is_empty() {
            found = self.ops.iter().filter(near).collect();
        }
        if self.gpu {
            self.gpu_ops.extend(found.iter().map(|o| o.3));
        }
        found.first().filter(|o| found.iter().all(|x| x.2 == o.2)).map_or(G::Other, |o| o.2.clone())
    }

    /// `a op b` for typed, lowered operands.
    fn bin(&mut self, op: Op, a: Expr, ta: G, b: Expr, tb: G, sp: Span) -> (Expr, G) {
        let (lit, flit) = (is_int, is_float);
        let (mut a, mut b) = (a, b);
        let (ta, tb) = if ta.is_value() { let t = self.beside(tb, b.sp); (ta, t) } else if tb.is_value() { (self.beside(ta, a.sp), tb) } else { (ta, tb) };
        if (ta == G::Other && matches!(tb, U1 | H1)) || (tb == G::Other && matches!(ta, U1 | H1)) {
            self.found.mixed = true;
        }
        // a float literal next to an f16 or halfN is an f16; else f16 and f32 do not mix
        let (ta, tb) = match (ta.kind(), tb.kind()) {
            (Some(S::H), Some(S::F)) if flit(&b) && tb.is_scalar() => {
                let t = self.fit_half(&mut b, &F1, &H1);
                (ta, t)
            }
            (Some(S::F), Some(S::H)) if flit(&a) && ta.is_scalar() => {
                let t = self.fit_half(&mut a, &F1, &H1);
                (t, tb)
            }
            (Some(S::H), Some(S::F)) | (Some(S::F), Some(S::H)) if !matches!(op, Op::And | Op::Or) => {
                self.err("FDG0006", sp, format!("`{}` mixes {} and {}; convert one, as float(x), vec3(v), f16(x) or half3(v)", op_sym(op), ta.name(), tb.name()));
                return (mk(EK::Known, sp), G::Other);
            }
            _ => (ta, tb),
        };
        let shift = matches!(op, Op::Shl | Op::Shr);
        let cut = matches!(op, Op::Add | Op::Sub | Op::Mul | Op::BitAnd);
        if self.gpu {
            // numbers alone are done here, as the CPU does them: 3000000000*2
            let mut e = mk(EK::Bin(op, Box::new(a), Box::new(b)), sp);
            if let Some(k) = self.computed(&e) {
                if let (EK::Int(v), EK::Bin(Op::Add | Op::Sub | Op::Mul | Op::Shl | Op::BitAnd | Op::BitOr | Op::BitXor, a, b)) = (&k, &e.k) {
                    if !fits_32(*v) && [a, b].iter().all(|x| far(x).is_some() || self.exact(x).is_some_and(|x| fits_32(x.0))) && ta != G::V(S::L, 1) && tb != G::V(S::L, 1) {
                        return (self.low_bits(*v, sp), U1);
                    }
                }
                e.k = k;
                self.longs.insert((self.file, sp.s, sp.e));
                if !op.is_cmp() && [&ta, &tb].contains(&&G::V(S::L, 1)) {
                    self.long_lit(&mut e);
                    return (e, G::V(S::L, 1));
                }
                let t = self.ex(&mut e);
                return (e, t);
            }
            let EK::Bin(_, x, y) = e.k else { unreachable!() };
            (a, b) = (*x, *y);
        }
        // the low 32 bits of a mask are all that `u&~NONE` needs
        let (mut ta, mut tb) = (ta, tb);
        if self.gpu && op == Op::BitAnd {
            let (ta0, soft_a) = (ta.clone(), soft(&a).yes());
            for (e, t, other) in [(&mut a, &mut ta, tb == U1 && !soft(&b).yes()), (&mut b, &mut tb, ta0 == U1 && !soft_a)] {
                if let Some(v) = number(e).filter(|v| other && matches!(*t, U1 | I1) && !fits_32(*v)) {
                    (e.k, *t) = (EK::Int(v & u32::MAX as i128), U1);
                }
            }
        }
        // where the value of `NONE+1` counts
        let counts = op.is_cmp() || matches!(op, Op::Div | Op::Rem | Op::Shr);
        let wide = |t: &G| matches!(t, G::V(S::L | S::Q, 1));
        let ta = match far(&a).filter(|_| counts || wide(&tb)) {
            Some(v) => {
                a.k = EK::Int(v);
                I1
            }
            _ => ta,
        };
        let tb = match far(&b).filter(|_| counts || shift || wide(&ta)) {
            Some(v) => {
                b.k = EK::Int(v);
                I1
            }
            _ => tb,
        };
        // the amount of a shift: its low 6 bits (a u32 uses 5 of them)
        let tb = match &mut b.k {
            EK::Int(v) if self.gpu && shift && !is_i32(*v) => {
                *v &= 63;
                I1
            }
            _ => tb,
        };
        // GPU code: 9000000000 is a long, and next to an int so is the result. From 2^31 to 2^32 a number is a u32, but a long
        // where its value counts: `k<3000000000`
        let num = |l: &mut Self, e: &mut Expr, t: G, other: &G, bare: bool| {
            let EK::Int(v) = e.k else { return t };
            let long = match other {
                G::V(S::L | S::Q, 1) if t == U1 => return I1,
                G::V(S::U, 1) => !fits_32(v),
                G::V(S::I, 1) if !bare => !fits_32(v) || op.is_cmp() && !is_i32(v),
                G::V(S::I, 1) => !fits_32(v),
                _ => false,
            };
            if !l.gpu || !long {
                return t;
            }
            l.long_lit(e);
            G::V(S::L, 1)
        };
        // `PART*2+k<j`: only a u32 for its low bits, but here its value counts
        let (mut ta, mut tb) = (ta, tb);
        if self.gpu && op.is_cmp() {
            let (sa, sb) = (soft(&a), soft(&b));
            let int = |t: &G, x: &Soft| *t == I1 || *t == U1 && !x.real;
            if ta == U1 && sa.far && !sa.real && int(&tb, &sb) && self.soft_long(&mut a) {
                ta = G::V(S::L, 1);
            }
            if tb == U1 && sb.far && !sb.real && int(&ta, &sa) && self.soft_long(&mut b) {
                tb = G::V(S::L, 1);
            }
        }
        let bare = (lit(&a), lit(&b));
        let ta = num(self, &mut a, ta, if shift { &I1 } else { &tb }, bare.1);
        let tb = if shift { tb } else { num(self, &mut b, tb, &ta, bare.0) };
        // -1>>u is the shift of an int, and so is that of `const D = LIMIT/9`
        let minus = shift && lit(&a) && (self.has_const(&a) || !chosen(&a, &|e| matches!(e.k, EK::Int(v) if v >= 0)));
        // an int next to a u32 is one, so the bits of a negative int count: not in + - * &, where the result is cut. The
        // whole int expression is done before it is one: in `u+(k>>1)` the shift is that of an int
        if self.gpu && !shift {
            let number = [&a, &b].iter().any(|e| soft(e).yes()) && !op.is_cmp(); // see `soft`
            for (e, t, other) in [(&mut a, &ta, &tb), (&mut b, &tb, &ta)] {
                if (t, other) == (&I1, &U1) {
                    if lit(e) {
                        self.u32_lit(e);
                    } else if number {
                        self.ints_u32(e);
                    } else if !cut || by_sign(e) {
                        self.keep_u32(e, t, other);
                    }
                }
            }
        }
        // an integer literal takes the integer kind of the other side
        let (ta, tb) = match (&ta, &tb) {
            (G::V(k @ (S::U | S::L | S::Q), _), G::V(S::I, 1)) if lit(&b) => (ta.clone(), G::V(*k, 1)),
            (G::V(S::I, 1), G::V(k @ (S::U | S::L | S::Q), _)) if lit(&a) && !(minus && *k != S::L) => (G::V(*k, 1), tb.clone()),
            _ => (ta, tb),
        };
        // in GPU code an int or u32 next to a 64-bit integer becomes one; the amount of a shift stays
        let (ta, tb) = match (&ta, &tb) {
            (G::V(k @ (S::L | S::Q), 1), G::V(n @ (S::I | S::U), 1)) if self.gpu && !matches!(op, Op::Shl | Op::Shr) => {
                let to = G::V(*k, 1);
                if *k == S::L && *n == S::U && self.soft_long(&mut b) {
                    return self.bin(op, a, ta, b, to, sp);
                }
                // `k*65536+9000000000` is one calculation with longs
                if *k == S::L && *n == S::I && (of_ints(&a) || self.has_const(&b)) && !is_int(&b) {
                    self.ints_long(&mut b);
                    return self.bin(op, a, ta, b, to, sp);
                }
                let x = take(&mut b);
                b = self.call(format!("shader_cvt_{}_{}", to.name(), G::V(*n, 1).name()), x.sp, vec![x]);
                (ta.clone(), to)
            }
            (G::V(n @ (S::I | S::U), 1), G::V(k @ (S::L | S::Q), 1)) if self.gpu && !matches!(op, Op::Shl | Op::Shr) => {
                let to = G::V(*k, 1);
                if *k == S::L && *n == S::I && (of_ints(&b) || self.has_const(&a)) && !is_int(&a) {
                    self.ints_long(&mut a);
                    return self.bin(op, a, to, b, tb, sp);
                }
                if *k == S::L && *n == S::U && self.soft_long(&mut a) {
                    return self.bin(op, a, to, b, tb, sp);
                }
                let x = take(&mut a);
                a = self.call(format!("shader_cvt_{}_{}", to.name(), G::V(*n, 1).name()), x.sp, vec![x]);
                (to, tb.clone())
            }
            // the shift of an int stays one, so its sign too, whatever the kind of the amount
            (G::V(S::I, 1), G::V(S::U, 1)) if matches!(op, Op::Shl | Op::Shr) => {
                // int(x) of the CPU stops where a u32 is too large for an int. 6 bits: the int may become a long
                let mut x = take(&mut b);
                if let EK::Int(v) = &mut x.k {
                    *v &= 63;
                } else if !is_int(&x) {
                    x = self.call("shader_low_63_u32".into(), x.sp, vec![x]);
                }
                b = mk(EK::Call("int".into(), x.sp, vec![x], Callee::Builtin(B::Int)), sp);
                (ta, I1)
            }
            _ => (ta, tb),
        };
        let vector = |t: &G| matches!(t, G::V(_, 2..) | G::M(_));
        // an operator of a struct (spec/interfaces.md) is a function that the checker finds
        if matches!(ta, G::St(_)) || matches!(tb, G::St(_)) {
            let t = self.op_ty(op_sym(op), &[ta, tb]);
            let t = if op.is_cmp() { B1 } else { t };
            return (mk(EK::Bin(op, Box::new(a), Box::new(b)), sp), t);
        }
        if self.in_fun > 0 && !matches!(op, Op::And | Op::Or) && ((ta == G::Other && vector(&tb)) || (tb == G::Other && vector(&ta))) {
            let t = if vector(&ta) { &ta } else { &tb };
            self.err("FDG0006", sp, format!("an operator on a {} with a parameter of an inline function: its type is not known here; call a function with typed parameters, as in fn plus(v: {}) -> {}", t.name(), t.name(), t.name()));
            return (self.call(UNKNOWN.into(), sp, vec![a, b]), G::Other);
        }
        if ta == G::Other || tb == G::Other || matches!(op, Op::And | Op::Or) || (ta.is_scalar() && tb.is_scalar()) {
            let t = if op.is_cmp() || matches!(op, Op::And | Op::Or) {
                B1
            } else if ta == G::Other || tb == G::Other {
                G::Other
            } else if !shift && wide(&tb) {
                tb.clone() // `u+far` outside of GPU code: a long, as in the shader
            } else if !shift && (ta == U1 || tb == U1) && !wide(&ta) {
                U1
            } else {
                ta.clone()
            };
            // a u32 is a long on the CPU and an i64 an i128: a shift uses only as many bits of the amount as the GPU does
            // (6 bits for an int: it may become a long, `let a: long = k<<n`)
            if self.gpu && matches!(op, Op::Shl | Op::Shr) && matches!(ta, G::V(S::U | S::L | S::I, 1)) && tb.is_scalar() && !low_63(&b) {
                let bits = if ta == U1 { 31 } else { 63 };
                if let EK::Int(v) = &mut b.k {
                    *v &= bits;
                } else {
                    let x = take(&mut b);
                    b = self.call(format!("shader_low_{bits}_{}", tb.name()), x.sp, vec![x]);
                    if tb.kind().is_some_and(S::wide) && !ta.kind().is_some_and(S::wide) {
                        b = self.call(format!("shader_cvt_int_{}", tb.name()), b.sp, vec![b]);
                    }
                }
            }
            let item = t == U1 && (self.is_item(&a) || self.is_item(&b));
            let e = mk(EK::Bin(op, Box::new(a), Box::new(b)), sp);
            if item {
                return (e, G::Other);
            }
            if t == U1 && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Shl) {
                return (self.call("shader_u32".into(), sp, vec![e]), t);
            }
            // an f16 is an f64 on the CPU: rounded after each operation, as the GPU does
            if t == H1 && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem) {
                return (self.call("shader_hr".into(), sp, vec![e]), t);
            }
            // an i64 of GPU code is an i128 on the CPU: it stops where a long would overflow
            if t == G::V(S::L, 1) && self.gpu && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Shl) {
                return (self.call("shader_i64".into(), sp, vec![e]), t);
            }
            return (e, t);
        }
        if op.is_cmp() {
            self.err("FDG0006", sp, format!("`{}` does not compare vectors; compare their lanes: a.x {} b.x", op_sym(op), op_sym(op)));
            return (mk(EK::Known, sp), G::Other);
        }
        let r = match vec_op(op, &ta, &tb) {
            Ok(r) => r,
            Err(m) => {
                let mut d = Diag::new("FDG0006", sp, m);
                // `v * 2` for `v * 2.0`
                for (e, t, o) in [(&a, &ta, &tb), (&b, &tb, &ta)] {
                    if let (EK::Int(v), true, Some(S::F)) = (&e.k, matches!(*t, I1 | U1), o.kind()) {
                        d = d.fix(e.sp.s, e.sp.e, format!("{v}.0"));
                    }
                }
                self.errs.push(d);
                return (mk(EK::Known, sp), G::Other);
            }
        };
        let Some(name) = op_name(op) else {
            self.err("FDG0006", sp, format!("`{}` does not work on {} and {}", op_sym(op), ta.name(), tb.name()));
            return (mk(EK::Known, sp), G::Other);
        };
        (self.call(format!("shader_{name}_{}_{}", ta.name(), tb.name()), sp, vec![a, b]), r)
    }

    /// The type `g` of the expression at `sp`, or what the checker found there (`Found`).
    fn found(&mut self, g: G, sp: Span) -> G {
        if g != G::Other || self.gpu {
            return g;
        }
        self.found.asked.insert((sp.s, sp.e));
        // a number only matters beside a vector (`number`): alone it is the checker's
        Some(self.found.get(sp)).filter(|g| !g.is_scalar()).unwrap_or(G::Other)
    }
    /// The same for an operand beside a vector, or an argument of a function of vectors.
    fn beside(&self, g: G, sp: Span) -> G {
        if g != G::Other || self.gpu { g } else { self.found.get(sp) }
    }

    /// Types and lowers `e`; gives its type.
    pub fn ex(&mut self, e: &mut Expr) -> G {
        let sp = e.sp;
        let g = self.ex_seen(e);
        self.found(g, sp)
    }
    fn ex_seen(&mut self, e: &mut Expr) -> G {
        let sp = e.sp;
        match &mut e.k {
            // a number from 2^31 on is a long on the CPU, as a u32 is, and has the bits of one on the GPU
            EK::Int(v) if self.gpu && u32_only(*v) => U1,
            EK::Int(_) | EK::Huge(_) => I1,
            EK::Float(_) => F1,
            EK::Bool(_) => B1,
            EK::Str(_) => {
                self.no_gpu(sp, "a str");
                G::Other
            }
            EK::Var(n, _) => {
                let g = self.look(n);
                // the shader has the number in place of the name
                if let Some((v, true)) = self.num_of(n) {
                    if g == I1 {
                        e.k = EK::Int(v);
                        self.longs.insert((self.file, sp.s, sp.e));
                        return self.ex(e);
                    }
                    if !is_i32(v) {
                        e.k = EK::Int(v);
                        self.long_lit(e);
                        return G::V(S::L, 1);
                    }
                }
                if self.gpu && g == G::Other {
                    if !self.scopes.iter().any(|s| s.contains_key(n)) && self.item(n).is_some_and(|x| self.lets.contains(&x)) {
                        self.err("FDG0013", sp, format!("the GPU does not see `{n}`: a shader reads a `const` of numbers of 32 bits, bool, vectors or matrices, one or a table of them; pass anything else in a buffer"));
                        e.k = EK::Known;
                    } else if self.func_of(n).is_some() {
                        self.no_gpu(sp, "a function as a value");
                    }
                }
                g
            }
            EK::Bin(..) => {
                let paren = e.paren; // a whole `checked(..)` or `unchecked(..)` too, see Modes::bracket
                let EK::Bin(op, mut a, mut b) = take(e).k else { unreachable!() };
                let (ta, tb) = (self.ex(&mut a), self.ex(&mut b));
                let (x, t) = self.bin(op, *a, ta, *b, tb, sp);
                *e = x;
                e.paren = paren;
                t
            }
            EK::Neg(a) => {
                let t = self.ex(a);
                // -LIMIT of a constant is the number too
                if let Some((v, _)) = self.exact(a).filter(|(v, _)| self.gpu && !(is_i32(*v) && is_i32(-v)) && i64::try_from(-v).is_ok()) {
                    if fits_32(v) && !fits_32(-v) && t != G::V(S::L, 1) {
                        *e = self.low_bits(-v, sp);
                        return U1;
                    }
                    e.k = EK::Int(-v);
                    self.longs.insert((self.file, sp.s, sp.e));
                    if t == G::V(S::L, 1) {
                        self.long_lit(e);
                        return t;
                    }
                    return self.ex(e);
                }
                if matches!(t, G::St(_)) {
                    return self.op_ty("-", &[t]);
                }
                if t.is_value() {
                    let x = take(a);
                    *e = self.call(format!("shader_neg_{}", t.name()), sp, vec![x]);
                } else if self.is_item(a) {
                    return G::Other;
                } else if t == U1 {
                    let x = take(e);
                    *e = self.call("shader_u32".into(), sp, vec![x]);
                } else if self.gpu && t == G::V(S::L, 1) && !is_int(a) {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), sp, vec![x]);
                }
                t
            }
            EK::Not(a) => {
                self.ex(a);
                B1
            }
            // a u32 is a long on the CPU: without this ~x is negative
            EK::Inv(a) => {
                let t = self.ex(a);
                if self.is_item(a) {
                    return G::Other;
                }
                if let Some((v, _)) = self.exact(a).filter(|(v, _)| self.gpu && !is_i32(*v)) {
                    if fits_32(v) && !fits_32(!v) {
                        *e = self.low_bits(!v, sp);
                        return U1;
                    }
                    e.k = EK::Int(!v);
                    return self.ex(e);
                }
                if t == U1 {
                    let x = take(e);
                    *e = self.call("shader_u32".into(), sp, vec![x]);
                }
                t
            }
            EK::Widen(a) => self.ex(a),
            EK::Call(..) => self.call_ex(e),
            EK::Index(a, i) => {
                if let EK::Var(n, _) = &a.k {
                    if self.mesh_out.contains(n) {
                        let n = n.clone();
                        self.err("FDG0013", sp, format!("`{n}` is an output of a mesh shader: it is written, not read"));
                    }
                }
                let t = self.ex(a);
                let ti = self.ex(i);
                lane_index(i, &ti, &t);
                self.lane_there(a, i, &t);
                self.index_ty = ti;
                if let (true, EK::Var(n, _), G::Arr(_, len), Some((k, _))) = (self.gpu, &a.k, &t, self.exact(i)) {
                    if !(0..*len as i128).contains(&k) {
                        self.err("FDG0030", i.sp, format!("always out of range: the index is {k} here, and `{n}` has {len} items"));
                    }
                }
                match t {
                    G::Arr(t, _) if self.gpu && *t == G::Tex => {
                        if !matches!(self.index_ty, I1 | U1) {
                            self.err("FDG0006", sp, "the index of a table of textures is an int or a u32");
                        }
                        self.table_seen.push(sp);
                        *t
                    }
                    // an i64 item is a long on the CPU: read it as the i128 of GPU code
                    G::Buf(t) | G::Arr(t, _) if self.gpu && *t == G::V(S::L, 1) => {
                        let x = take(e);
                        *e = self.call("shader_rd_i64".into(), sp, vec![x]);
                        *t
                    }
                    G::Buf(t) | G::Arr(t, _) => self.read(*t), // tests/ok/sizes.fdg
                    // v[1] is v.y, m[3] the field of the column
                    G::V(_, 2..) | G::M(_) if lit_index(i, t.lanes()).is_some() => {
                        let k = lit_index(i, t.lanes()).unwrap();
                        let EK::Index(a, _) = take(e).k else { unreachable!() };
                        *e = mk(EK::Field(a, LANES[k].into(), sp, 0), sp);
                        item(&t)
                    }
                    G::V(_, 2..) | G::M(_) => {
                        let EK::Index(a, i) = take(e).k else { unreachable!() };
                        *e = self.call(format!("shader_at_{}", t.name()), sp, vec![*a, in_lanes(*i, t.lanes(), sp)]);
                        if let G::M(n) = t {
                            G::V(S::F, n)
                        } else {
                            G::V(t.kind().unwrap(), 1)
                        }
                    }
                    // reported
                    _ if matches!(a.k, EK::Known) => {
                        e.k = EK::Known;
                        G::Other
                    }
                    _ => {
                        self.no_gpu(sp, "this index");
                        G::Other
                    }
                }
            }
            EK::Field(x, name, nsp, _) => {
                let t = self.ex(x);
                match &t {
                    G::V(s, n @ 2..) => match swizzle(name, *n) {
                        Some(l) if l.len() == 1 => {
                            *name = l;
                            G::V(*s, 1)
                        }
                        Some(l) => {
                            let s = *s;
                            let EK::Field(x, ..) = take(e).k else { unreachable!() };
                            let k = l.len() as u8;
                            *e = self.call(format!("shader_swz_{}_{l}", t.name()), sp, vec![*x]);
                            G::V(s, k)
                        }
                        None => {
                            let (name, nsp) = (name.clone(), *nsp);
                            self.bad_lane(&t, &name, nsp);
                            *e = mk(EK::Known, sp);
                            G::Other
                        }
                    },
                    G::M(_) => {
                        let nsp = *nsp;
                        self.err("FDG0005", nsp, "a matrix has no fields; m[0] is its first column");
                        G::Other
                    }
                    G::St(s) => {
                        let s = s.clone();
                        let f = self.field_ty(&s, name);
                        if self.gpu && f == G::V(S::L, 1) {
                            let x = take(e);
                            *e = self.call("shader_rd_i64".into(), sp, vec![x]);
                        }
                        self.read(f)
                    }
                    _ => G::Other,
                }
            }
            EK::Array(v) => {
                self.no_gpu(sp, "an array");
                let mut first = G::Other;
                for (k, x) in v.iter_mut().enumerate() {
                    let t = self.ex(x);
                    self.copy(x, &t);
                    if k == 0 {
                        first = t;
                    } else if first == I1 && t != I1 {
                        first = G::Other; // `[1, far]` holds longs: the checker tells
                    }
                }
                G::Buf(Box::new(first))
            }
            EK::Struct(n, inits) => {
                let n = n.clone();
                let g = G::builtin(&n).unwrap_or_else(|| G::St(self.skey(&n).unwrap_or(n.clone())));
                let fields = if let G::St(k) = &g { self.structs.get(k).cloned().unwrap_or_default() } else { vec![] };
                for x in inits.iter_mut() {
                    let t = self.ex(&mut x.val);
                    // a float literal for an f16 field
                    let t = match fields.iter().find(|f| f.0 == x.name) {
                        Some(f) if f.1 == H1 || t == H1 => self.fit_half(&mut x.val, &t, &f.1.clone()),
                        _ => t,
                    };
                    self.copy(&mut x.val, &t);
                    if self.gpu && matches!(t, I1 | G::V(S::L, 1)) && fields.iter().any(|f| f.0 == x.name && f.1 == U1) {
                        self.keep_u32(&mut x.val, &t, &U1);
                    }
                    // an i64 field is a long on the CPU; an int or u32 becomes one first
                    if self.gpu && matches!(t, G::V(S::L | S::I | S::U, 1)) && fields.iter().any(|f| f.0 == x.name && f.1 == G::V(S::L, 1)) {
                        self.keep_u32(&mut x.val, &t, &G::V(S::L, 1));
                        let v = take(&mut x.val);
                        x.val = self.call("shader_wr_i64".into(), v.sp, vec![v]);
                    }
                }
                if let G::V(_, k) = g {
                    // vec3 { x: 1.0, ... }: same as vec3(1.0, ...)
                    let mut args = vec![];
                    for lane in "xyzw".chars().take(k as usize) {
                        match inits.iter().position(|i| i.name == lane.to_string()) {
                            Some(i) => args.push(inits.remove(i).val),
                            None => {
                                self.err("FDG0005", sp, format!("write {}(...) with {k} lanes", g.name()));
                                return g;
                            }
                        }
                    }
                    let names: Vec<String> = (0..k).map(|_| G::V(g.kind().unwrap(), 1).name()).collect();
                    *e = self.call(format!("shader_new_{}_{}", g.name(), names.join("_")), sp, args);
                }
                g
            }
            EK::Map(v) => {
                self.no_gpu(sp, "a map");
                for (a, b) in v.iter_mut() {
                    self.ex(a);
                    self.ex(b);
                }
                G::Other
            }
            EK::Fun(ps, body) => {
                self.no_gpu(sp, "an inline function");
                let item = std::mem::replace(&mut self.fun_item, G::Other);
                self.scopes.push(items(ps.iter().map(|p| (&p.0, &item))));
                self.in_fun += 1;
                let v = self.ex(body);
                self.in_fun -= 1;
                self.scopes.pop();
                self.fun_value = v;
                G::Other
            }
            EK::Match(m) => {
                if self.gpu {
                    self.err("FDG0013", sp, "`match` cannot run on the GPU, and this function runs there (spec/shaders.md); write select(if_false, if_true, condition), which computes both values, or set a `var` in an `if`");
                }
                self.matching(m)
            }
            EK::CallFn(f, args) => {
                self.no_gpu(sp, "a call of a function value");
                self.ex(f);
                for a in args.iter_mut() {
                    self.ex(a);
                }
                G::Other
            }
            EK::Fmt(v) => {
                // its texts are strings, which say that they cannot run on the GPU
                for x in v.iter_mut() {
                    self.ex(x);
                }
                G::Other
            }
            _ => G::Other,
        }
    }

    fn call_ex(&mut self, e: &mut Expr) -> G {
        let before = self.errs.len();
        let had = matches!(&e.k, EK::Call(_, _, a, _) if !a.is_empty());
        let g = self.call_inner(e);
        let g = self.mapped.take().unwrap_or(g);
        // after an error, the checker should not report the same call again
        let kept = std::mem::take(&mut self.kept);
        if self.errs.len() > before && had && matches!(&e.k, EK::Call(_, _, a, _) if a.is_empty()) {
            *e = if kept.is_empty() { mk(EK::Known, e.sp) } else { self.call(UNKNOWN.into(), e.sp, kept) };
        }
        g
    }

    fn call_inner(&mut self, e: &mut Expr) -> G {
        let sp = e.sp;
        let EK::Call(name, nsp, args, callee) = &mut e.k else { unreachable!() };
        let (name, nsp) = (name.clone(), *nsp);
        let mut at = G::Other;
        let mut ts: Vec<G> = Vec::with_capacity(args.len());
        // the items of the array are what an inline function of map, sum, sort_by, ... gets, and map gives an array
        // of its values
        let each = matches!(name.as_str(), "map" | "filter" | "any" | "all" | "count" | "sum" | "sort_by");
        let mut made = None;
        for a in args.iter_mut() {
            let fun = matches!(a.k, EK::Fun(..));
            if each && fun && ts.len() == 1 {
                if let G::Buf(t) = &ts[0] {
                    self.fun_item = (**t).clone();
                }
                self.fun_value = G::Other;
            }
            ts.push(self.ex(a));
            if name == "map" && ts.len() == 2 {
                let t = match &a.k {
                    EK::Fun(..) => std::mem::replace(&mut self.fun_value, G::Other),
                    EK::Var(f, _) if !self.scopes.iter().any(|s| s.contains_key(f)) => self.func_of(f).map_or(G::Other, |f| f.0),
                    _ => G::Other,
                };
                let mut item = &t;
                while let G::Buf(x) = item {
                    item = x;
                }
                if item.is_value() || matches!(item, G::St(_)) {
                    made = Some(G::Buf(Box::new(t)));
                }
            }
            if ts.len() == 1 {
                at = std::mem::replace(&mut self.index_ty, G::Other);
            }
        }
        if self.closures.contains(&name) && self.scopes.iter().any(|s| s.contains_key(&name)) && self.look(&name) == G::Other {
            return G::Other;
        }
        // `sign(v)` of a vector beside `fn sign[T: num](x: T)`, which takes none
        let built_in = !name.contains('.') && self.passes_by(&name, &ts, args);
        if let Some((r, ext)) = self.func_of(&name).filter(|_| !built_in) {
            if ext {
                self.no_gpu(nsp, "a C function");
            }
            // A local array can hide a buffer parameter of the same name.
            // Specializing that argument would silently bind the outer buffer.
            if self.gpu {
                for (a, ty) in args.iter().zip(&ts) {
                    if let (EK::Var(n, _), G::Buf(_)) = (&a.k, ty) {
                        if self.params.contains(n) && self.scopes[1..].iter().any(|scope| scope.contains_key(n)) {
                            self.err("FDG0013", a.sp, format!("local array `{n}` hides a parameter; a GPU helper takes the buffer, or an item of a local array"));
                        }
                    }
                }
            }
            // f16 parameters take float literals, rounded; not f32 values
            if let Some(ps) = self.params_of(&name) {
                for (k, a) in args.iter_mut().enumerate() {
                    if let (Some(t), Some(w)) = (ts.get(k), ps.get(k)) {
                        let t = t.clone();
                        self.fit_half(a, &t, w);
                        self.keep_u32(a, &t, w);
                    }
                }
            }
            return r;
        }
        self.mapped = made;
        // also beside a generic `min` of the program, which a shader does not call
        if self.gpu && matches!(callee, Callee::Unresolved) && self.generic.contains(&(self.file, name.clone())) && GPU_BUILTINS.contains(&name.as_str()) {
            *callee = Callee::Plain;
        }
        if !self.gpu && ts.contains(&G::Other) {
            // min, max and the like of numbers are the checker's
            let numbers = matches!(name.as_str(), "abs" | "min" | "max" | "sqrt" | "floor") && !ts.iter().any(G::is_value);
            if !numbers && (G::builtin(&name).is_some() || INTR.iter().any(|f| f.0 == name) || FUNCS.iter().any(|f| f.0 == name)) {
                for (t, a) in ts.iter_mut().zip(args.iter()) {
                    *t = self.beside(std::mem::replace(t, G::Other), a.sp);
                }
                self.kept = args.clone();
            }
        }
        let lit = |e: &Expr| matches!(e.k, EK::Int(_));
        let mut args = std::mem::take(args);
        let mut rewrite = |l: &mut Self, helper: String, args: Vec<Expr>| {
            *e = l.call(helper, sp, args);
        };
        // ray queries: ray_query(scene, origin, dir, tmin, tmax, flags, mask), then the functions of RAYQ
        if name == "ray_query" {
            let want = [G::Accel, G::V(S::F, 3), G::V(S::F, 3), F1, F1, U1, U1];
            for (k, a) in args.iter().enumerate() {
                if k >= 5 && lit(a) && k < ts.len() {
                    ts[k] = U1;
                }
            }
            if ts[..] != want[..] {
                self.err("FDG0006", sp, format!("ray_query takes (acceleration_structure, origin: vec3, dir: vec3, tmin: float, tmax: float, flags: u32, mask: u32), not ({})", ts.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ")));
                return G::Other;
            }
            rewrite(self, "shader_rq_new".into(), args);
            return G::RayQ;
        }
        if let Some(&(_, short)) = RAYQ.iter().find(|f| f.0 == name) {
            if args.len() != 1 || ts[0] != G::RayQ || !matches!(args[0].k, EK::Var(..)) {
                self.err("FDG0006", sp, format!("{name}(q) takes a ray_query variable"));
                return G::Other;
            }
            rewrite(self, format!("shader_rq_{short}"), args);
            return match short {
                "next" => B1,
                "cand" | "hit" => G::St("ray_hit".into()),
                _ => G::Void,
            };
        }
        if name == "acceleration_structure" {
            self.no_gpu(nsp, "making an acceleration_structure");
            if args.len() != 1 || ts[0] != G::Buf(Box::new(G::V(S::F, 3))) {
                self.err("FDG0006", sp, "acceleration_structure(vertices) takes a [vec3], three corners per triangle (on the CPU)");
                return G::Other;
            }
            rewrite(self, "shader_mk_acceleration_structure".into(), args);
            return G::Accel;
        }
        // addresses of buffers: made on the CPU from the array that a test puts there, read in shaders
        if name == "buffer_address" {
            self.no_gpu(nsp, "making a buffer_address");
            let k = match &ts[..] {
                [] => "none",
                [G::Buf(t)] if **t == U1 => "u32",
                [G::Buf(t)] if **t == F1 => "float",
                _ => {
                    self.err("FDG0006", sp, "buffer_address(words) takes a [u32] or [float] (on the CPU); buffer_address() is the null address");
                    return G::Other;
                }
            };
            rewrite(self, format!("shader_addr_new_{k}"), args);
            return G::Addr;
        }
        if ts.first() == Some(&G::Addr) && matches!(name.as_str(), "load_u32" | "load_float" | "is_null") {
            if name == "is_null" && ts.len() == 1 {
                rewrite(self, "shader_addr_null".into(), args);
                return B1;
            }
            let i = match &ts[1..] {
                [t] if *t == I1 || *t == U1 => t.name(),
                _ => {
                    self.err("FDG0006", sp, if name == "is_null" { "is_null(a) takes one buffer_address".into() } else { format!("{name}(a, i) takes a buffer_address and the index of the item, an int or u32") });
                    return G::Other;
                }
            };
            let t = if name == "load_u32" { U1 } else { F1 };
            rewrite(self, format!("shader_addr_{}_{i}", t.name()), args);
            return t;
        }
        // draws encoded by a compute shader
        if name == "draw_commands" {
            self.no_gpu(nsp, "making draw_commands");
            if ts[..] != [I1] {
                self.err("FDG0006", sp, "draw_commands(n) takes the number of commands, an int (on the CPU)");
                return G::Other;
            }
            rewrite(self, "shader_draw_new".into(), args);
            return G::Draws;
        }
        if ts.first() == Some(&G::Draws) && DRAWS.iter().any(|d| d.0 == name) {
            let &(_, short, want) = DRAWS.iter().find(|d| d.0 == name).unwrap();
            let ok = ts.len() == want.len() && ts.iter().zip(want).all(|(t, w)| match *w {
                "buffer" => matches!(t, G::Buf(_)),
                "indices" => *t == G::Buf(Box::new(U1)),
                "commands" => true,
                _ => *t == I1 || *t == U1,
            });
            if !ok {
                self.err("FDG0006", sp, format!("{name}({}) takes the parameters of the entry point for commands and {}, and an int or u32 for each other argument", want.join(", "), if short == "indexed" { "indices, a [u32]," } else { "buffer" }));
                return G::Other;
            }
            rewrite(self, format!("shader_draw_{short}"), args);
            return G::Void;
        }
        if name == "mesh_counts" {
            if self.stage != Some("mesh") {
                self.err("FDG0013", sp, "mesh_counts(vertices, triangles) stands in the body of a mesh shader only (a @mesh function)");
                return G::Other;
            }
            if args.len() != 2 || !ts.iter().all(|t| matches!(t, G::V(S::I | S::U, 1))) {
                self.err("FDG0006", sp, "mesh_counts(vertices, triangles) takes two numbers (int or u32): how many vertices and triangles the workgroup writes");
                return G::Other;
            }
            let names: Vec<String> = ts.iter().zip(&args).map(|(t, a)| if lit(a) { "u32".to_string() } else { t.name() }).collect();
            rewrite(self, format!("shader_x_meshn_{}", names.join("_")), args);
            return G::Void;
        }
        // float(9000000000) needs no long of the GPU
        if let (true, "float" | "f32", [Some(v)]) = (self.gpu, name.as_str(), &args.iter().map(number).collect::<Vec<_>>()[..]) {
            if !fits_32(*v) {
                *e = mk(EK::Float(*v as f32 as f64), sp);
                return F1;
            }
        }
        // nor does `float(PART*2+k)` want its low 32 bits only
        if self.gpu && ts.len() == 1 && ts[0] == U1 && matches!(name.as_str(), "int" | "float" | "f32") {
            let x = soft(&args[0]);
            if x.far && !x.real && self.soft_long(&mut args[0]) {
                ts[0] = G::V(S::L, 1);
            }
        }
        let wide_arg = ts.len() == 1 && ts[0].kind().is_some_and(S::wide) && ts[0].is_scalar();
        let half_arg = ts.len() == 1 && ts[0] == H1;
        // int(x) of a u32 keeps the bits, as on every GPU; other code of the CPU stops where it does not fit
        let bits_arg = ts.len() == 1 && ts[0] == U1;
        let conv = name == "u32"
            || name == "f16"
            || (half_arg && matches!(name.as_str(), "int" | "float" | "f32" | "long" | "i64" | "u64"))
            || (self.gpu && name == "int" && bits_arg)
            || (self.gpu && (matches!(name.as_str(), "long" | "i64" | "u64") || (wide_arg && matches!(name.as_str(), "int" | "float"))));
        if let Some(g) = G::builtin(&name).filter(|g| !g.is_scalar() || conv) {
            match &g {
                // f16(x): the nearest f16; float(h), int(h) of an f16
                G::V(S::H, 1) => {
                    if args.len() != 1 || !matches!(ts[0], G::V(S::F | S::I | S::U | S::L | S::Q | S::H, 1)) {
                        self.err("FDG0006", sp, "f16(x) takes one number");
                        return H1;
                    }
                    if let EK::Float(v) = args[0].k {
                        let lit = mk(EK::Float(round_f16(v)), args[0].sp);
                        rewrite(self, "shader_hr".into(), vec![lit]);
                        return H1;
                    }
                    rewrite(self, format!("shader_cvt_f16_{}", ts[0].name()), args);
                    return H1;
                }
                G::V(S::I | S::F | S::L | S::Q, 1) if half_arg => {
                    let g = g.clone();
                    rewrite(self, format!("shader_cvt_{}_f16", g.name()), args);
                    return g;
                }
                // int(x) and float(x) of a 64-bit integer: the low 32 bits, or the nearest float; int(x) of a u32
                G::V(S::I | S::F, 1) if wide_arg || bits_arg => {
                    let g = g.clone();
                    rewrite(self, format!("shader_cvt_{}_{}", g.name(), ts[0].name()), args);
                    return g;
                }
                G::V(S::L | S::Q, 1) => {
                    if args.len() != 1 || !matches!(ts[0], G::V(S::F | S::I | S::U | S::L | S::Q | S::H, 1)) {
                        self.err("FDG0006", sp, format!("{name}(x) takes one number"));
                        return g.clone();
                    }
                    let g = g.clone();
                    // a literal beyond an int is an i64 here
                    let mut args = args;
                    if let Some(v) = number(&args[0]) {
                        args[0].k = EK::Int(v);
                    } else if g == G::V(S::L, 1) && ts[0] == U1 && self.soft_long(&mut args[0]) {
                        *e = args.remove(0);
                        return g;
                    }
                    let from = match args[0].k {
                        EK::Int(v) if v > i32::MAX as i128 || v < i32::MIN as i128 => G::V(S::L, 1),
                        _ => ts[0].clone(),
                    };
                    rewrite(self, format!("shader_cvt_{}_{}", g.name(), from.name()), args);
                    return g;
                }
                g if g.is_res() => {
                    self.no_gpu(nsp, "making a texture or sampler");
                    let n = match g {
                        G::Tex | G::Cube | G::Depth => 3,
                        G::TexArr | G::Tex3 | G::DepthArr => 4,
                        G::Img => 2,
                        G::Smp => 2,
                        _ => 1,
                    };
                    let mut args = args;
                    // sampler(linear) is sampler(linear, false): clamp to the edge
                    if *g == G::Smp && args.len() == 1 {
                        args.push(mk(EK::Bool(false), sp));
                    }
                    if *g == G::Tex && args.len() == 4 {
                        rewrite(self, "shader_mk_texture2dmip".into(), args);
                        return G::Tex;
                    }
                    if args.len() != n {
                        self.err("FDG0006", sp, match g {
                            G::Tex => "texture2d(width, height, rgba) takes the size and 4 floats per pixel, row by row; texture2d(width, height, levels, rgba) also the mip levels, one after the other, each half the size",
                            G::Cube => "texturecube(size, levels, rgba) takes the size of a face, the number of mip levels, and 4 floats per pixel: for each level the faces +x, -x, +y, -y, +z, -z, row by row",
                            G::TexArr => "texture2d_array(width, height, layers, rgba) takes the size, the number of layers and 4 floats per pixel: layer by layer, row by row",
                            G::Tex3 => "texture3d(width, height, depth, rgba) takes the size and 4 floats per pixel: slice by slice, row by row",
                            G::Depth => "depth2d(width, height, depths) takes the size and one float per pixel, row by row",
                            G::DepthArr => "depth2d_array(width, height, layers, depths) takes the size, the number of layers and one float per pixel",
                            G::Img => "image2d(width, height) takes the size",
                            G::SmpCmp => "sampler_cmp(linear) takes a bool: true mixes the results of the 4 nearest pixels",
                            _ => "sampler(linear) takes a bool: true for linear filtering, false for the nearest pixel; sampler(linear, true) repeats the texture",
                        });
                        return g.clone();
                    }
                    let g = g.clone();
                    rewrite(self, format!("shader_mk_{}", g.name()), args);
                    return g;
                }
                G::V(S::U, 1) => {
                    if args.len() != 1 || !(matches!(ts[0], G::V(_, 1)) || ts[0] == G::Other && !self.gpu) {
                        self.err("FDG0006", sp, "u32(x) takes one number");
                        return U1;
                    }
                    // a long of CPU code, such as `p.n+1` with a u32 field
                    if ts[0] == G::Other {
                        rewrite(self, "shader_u32".into(), args);
                        return U1;
                    }
                    // a literal beyond an int (u32(3000000000)) is a long on the CPU, as a u32 is
                    let t = match args[0].k {
                        EK::Int(v) if v > i32::MAX as i128 => U1,
                        EK::Int(_) => I1,
                        _ => ts[0].clone(),
                    };
                    rewrite(self, format!("shader_cvt_u32_{}", t.name()), args);
                    return U1;
                }
                G::V(s, n) => {
                    let total: u32 = ts.iter().map(|t| t.lanes() as u32).sum();
                    let ok = ts.iter().all(|t| matches!(t, G::V(..))) && (total == *n as u32 || (ts.len() == 1 && (ts[0].is_scalar() || ts[0].lanes() == *n)));
                    if !ok {
                        let m = if ts.iter().any(|t| *t == G::Other) { "arguments of a vector are numbers and vectors".to_string() } else { format!("{name} needs {n} numbers in all, or one for every lane; these give {total}") };
                        self.err("FDG0006", sp, m);
                        return g;
                    }
                    let mut args = args;
                    for (t, a) in ts.iter_mut().zip(args.iter_mut()) {
                        if *s == S::U && *t == I1 && (is_int(a) || self.gpu) {
                            if self.gpu {
                                self.keep_u32(a, t, &U1); // uvec2(u, -1): the bits, as in `let all: u32 = -1`
                            }
                            *t = U1;
                        }
                        // half3(0.5, 1.0, 0.0): f16 literals
                        if *s == S::H && *t == F1 && is_float(a) {
                            *t = self.fit_half(a, &F1, &H1);
                        }
                    }
                    let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    rewrite(self, format!("shader_new_{name}_{}", names.join("_")), args);
                    return g;
                }
                G::M(n) => {
                    let n = *n;
                    let cols = ts.len() == n as usize && ts.iter().all(|t| *t == G::V(S::F, n));
                    let diag = ts.len() == 1 && ts[0] == F1;
                    let all = ts.len() == (n * n) as usize && ts.iter().all(|t| *t == F1);
                    if !(cols || diag || all) {
                        self.err("FDG0006", sp, format!("{name} takes {n} columns of vec{n}, {} floats column by column, or one float for the diagonal", n * n));
                        return g;
                    }
                    let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    rewrite(self, format!("shader_new_{name}_{}", names.join("_")), args);
                    return g;
                }
                _ => {}
            }
        }
        // atomics on an item of a buffer or workgroup array; else the atomics of threads
        if let Some(&(_, short, n)) = ATOMICS.iter().find(|f| f.0 == name) {
            let item = match args.first().map(|a| &a.k) {
                Some(EK::Index(b, _)) => match &b.k {
                    // an array of atomics of threads keeps their functions
                    EK::Var(v, _) => match self.look(v) {
                        G::Buf(t) if matches!(*t, G::V(S::I | S::U, 1)) => Some(*t),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            if let Some(t) = item {
                if args.len() != n {
                    self.err("FDG0006", sp, format!("{name} takes {n} argument{}: the item, as buf[i], then the value{}", if n == 1 { "" } else { "s" }, if name == "atomic_cas" { "s old and new" } else { "" }));
                    return G::Other;
                }
                for (k, a) in args.iter().enumerate().skip(1) {
                    if ts[k] != t && !is_int(a) {
                        self.err("FDG0006", a.sp, format!("this is a {}, but the item is a {}", ts[k].name(), t.name()));
                        return G::Other;
                    }
                    if self.gpu && matches!(a.k, EK::Int(v) if !fits_32(v)) {
                        self.err("FDG0006", a.sp, format!("the item is a {}: 32 bits do not hold this number", t.name()));
                        return G::Other;
                    }
                }
                let mut args = args;
                let EK::Index(b, i) = args.remove(0).k else { unreachable!() };
                if matches!(&b.k, EK::Var(r, _) if self.uniform_arr.contains(r)) {
                    self.err("FDG0007", b.sp, "atomics need a storage buffer: drop the @uniform(n) of this array");
                }
                let mut i = *i;
                if at == U1 {
                    u32_to_int(&mut i);
                }
                args.insert(0, i);
                args.insert(0, *b);
                rewrite(self, format!("shader_x_{short}_{}", t.name()), args);
                return match name.as_str() {
                    "atomic_set" => G::Void,
                    "atomic_cas" => B1,
                    _ => t,
                };
            }
            if self.gpu {
                self.err("FDG0006", sp, format!("on the GPU, {name} takes an item of an array of int or u32: {name}(counts[i]{})", if n > 1 { ", x" } else { "" }));
                return G::Other;
            }
        }
        if name == "discard" {
            self.err("FDG0013", sp, "`discard()` is a statement of a fragment shader, in its own function: it drops the pixel");
            return G::Other;
        }
        if let Some(&(_, short, n)) = INTR.iter().find(|f| f.0 == name) {
            if args.len() != n {
                self.err("FDG0006", sp, format!("{name} takes {n} argument{}", if n == 1 { "" } else { "s" }));
                return G::Other;
            }
            let Some(r) = self.intr_ty(&name, &mut ts, &args, sp) else { return G::Other };
            let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
            let helper = if names.is_empty() { format!("shader_x_{short}") } else { format!("shader_x_{short}_{}", names.join("_")) };
            rewrite(self, helper, args);
            return r;
        }
        if let Some(&(_, n, k)) = FUNCS.iter().find(|f| f.0 == name) {
            let mut args = args;
            for (a, t) in args.iter_mut().zip(ts.iter_mut()) {
                if let Some(v) = far(a) {
                    (a.k, *t) = (EK::Int(v), I1);
                }
            }
            // `const N: long = 5` next to an int: the number, or the int would become a u32 (a long of the CPU)
            if self.gpu && !ts.contains(&U1) && matches!(name.as_str(), "min" | "max") {
                for (a, _) in args.iter_mut().zip(&ts).filter(|(a, t)| **t == G::V(S::L, 1) && matches!(a.k, EK::Var(..))) {
                    if let Some((v, _)) = self.exact(a) {
                        a.k = EK::Int(v);
                        self.long_lit(a);
                    }
                }
            }
            // `const N = 8*8` next to a u32 is one, as 64 is
            if self.gpu && ts.contains(&U1) && matches!(name.as_str(), "min" | "max" | "clamp" | "select") {
                for (a, t) in args.iter_mut().zip(&ts) {
                    if let Some((v, _)) = self.exact(a).filter(|x| *t == I1 && (0..=u32::MAX as i128).contains(&x.0)) {
                        a.k = EK::Int(v);
                    }
                }
            }
            if let (true, "min" | "max", [Some(x), Some(y)]) = (self.gpu, name.as_str(), &args.iter().map(|e| self.exact(e).map(|v| v.0)).collect::<Vec<_>>()[..]) {
                if !is_i32(*x) || !is_i32(*y) {
                    self.longs.insert((self.file, sp.s, sp.e));
                    *e = mk(EK::Int(if name == "min" { *x.min(y) } else { *x.max(y) }), sp);
                    return self.ex(e);
                }
            }
            if let (true, "abs", Some(v)) = (self.gpu, name.as_str(), args.first().and_then(|e| self.exact(e)).map(|v| v.0).filter(|v| args.len() == 1 && !is_i32(*v) && *v != i64::MIN as i128)) {
                *e = mk(EK::Int(v.abs()), sp);
                return self.ex(e);
            }
            if self.gpu && name == "select" && !ts.contains(&G::V(S::Q, 1)) {
                for (a, t) in args.iter_mut().zip(ts.iter_mut()) {
                    if *t == I1 && matches!(a.k, EK::Int(v) if !fits_32(v)) {
                        self.long_lit(a);
                        *t = G::V(S::L, 1);
                    }
                }
            }
            if self.gpu && matches!(name.as_str(), "min" | "max") && ts.iter().all(|t| matches!(t, G::V(S::I | S::U | S::L, 1))) {
                // next to an int the value of a number counts, as in `k<3000000000`
                let int = args.iter().zip(&ts).any(|(a, t)| *t == I1 && !is_int(a));
                for (a, t) in args.iter_mut().zip(ts.iter_mut()) {
                    if !is_int(a) && *t == U1 && int && self.soft_long(a) {
                        *t = G::V(S::L, 1);
                    }
                    if is_int(a) && (*t == U1 && int || *t == I1 && !chosen(a, &|e| matches!(e.k, EK::Int(v) if fits_32(v)))) {
                        self.long_lit(a);
                        *t = G::V(S::L, 1);
                    }
                }
            }
            // 64-bit integers: Fledge's own min, max and abs, also in GPU code
            if ts.is_empty() || ts.iter().any(|t| !matches!(t, G::V(..) | G::M(_)) || t.kind().is_some_and(S::wide) && !(name == "select" && self.gpu)) {
                // not shader types, as max(array): Fledge's built-in, or the checker reports it
                let mut args = args;
                if self.gpu && ts.iter().all(|t| matches!(t, G::V(S::L | S::I | S::U, 1))) {
                    for (a, t) in args.iter_mut().zip(&ts) {
                        self.keep_u32(a, t, &G::V(S::L, 1));
                    }
                }
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
                let wide = ts.iter().find(|t| t.kind().is_some_and(S::wide));
                // abs of the smallest long is itself
                if self.gpu && name == "abs" && ts == [G::V(S::L, 1)] {
                    let x = take(e);
                    *e = self.call("shader_i64".into(), sp, vec![x]);
                }
                return if ts.iter().all(|t| t.is_scalar()) && !ts.is_empty() { wide.unwrap_or(&ts[0]).clone() } else { G::Other };
            }
            if args.len() != n {
                self.err("FDG0006", sp, format!("{name} takes {n} argument{}", if n == 1 { "" } else { "s" }));
                return G::Other;
            }
            if ts.iter().any(|t| *t == G::Other) {
                // not a shader type: leave it to the checker
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
                return G::Other;
            }
            let r = match self.func_ty(&name, k, &mut ts, &args, sp) {
                Some(r) => r,
                None => return G::Other,
            };
            let mut args = args;
            for (t, a) in ts.iter().zip(args.iter_mut()) {
                if *t == H1 && is_float(a) {
                    self.fit_half(a, &F1, &H1);
                }
                if self.gpu && *t == U1 {
                    self.u32_lit(a);
                }
            }
            // Fledge's own built-ins do these
            let plain = ts.iter().all(|t| t.is_scalar()) && matches!(name.as_str(), "abs" | "min" | "max" | "sqrt" | "floor") && !(name == "sqrt" && ts[0] == H1);
            if plain {
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
            } else {
                let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
                rewrite(self, format!("shader_fn_{name}_{}", names.join("_")), args);
            }
            return r;
        }
        if ts.first() == Some(&G::Tex) && (name == "sample" || TEX.iter().any(|f| f.0 == name)) {
            self.table_used.insert((args[0].sp.s, args[0].sp.e));
        }
        // sample(t, s, uv, ivec2(dx, dy)): a constant offset in texels, as MSL and WGSL take it
        if name == "sample" && args.len() == 4 && ts.first() == Some(&G::Tex) {
            if ts[1..3] != [G::Smp, G::V(S::F, 2)] || ts[3] != G::V(S::I, 2) || const_offset(&args[3]).is_none() {
                self.err("FDG0006", sp, "sample(texture2d, sampler, vec2, offset): the offset is ivec2(dx, dy) of integer literals from -8 to 7");
                return G::Other;
            }
            rewrite(self, "shader_tex_sampleoff_texture2d".into(), args);
            return G::V(S::F, 4);
        }
        // the length of [T; N] is known
        if let ("len", true, [G::Arr(_, n)]) = (name.as_str(), self.gpu, &ts[..]) {
            *e = mk(EK::Int(*n as i128), sp);
            return I1;
        }
        if TEX.iter().any(|f| f.0 == name) && ts.first().is_some_and(|t| t.is_tex() || *t == G::Img) {
            let fmt = match (&ts[0], &args[0].k) {
                (G::Img, EK::Var(v, _)) => self.img_fmt.get(v).cloned().unwrap_or_else(|| "rgba32float".into()),
                _ => "rgba32float".into(),
            };
            let Some((want, r)) = tex_sig(&name, &ts[0], &fmt) else {
                self.err("FDG0006", sp, format!("{name} does not take a {}; it takes {}", ts[0].name(), tex_forms(&name)));
                return G::Other;
            };
            // literals: a level is a float, a layer an int
            for (k, w) in want.iter().enumerate() {
                if let (Some(a), &F1) = (args.get(k + 1), w) {
                    if let EK::Int(v) = a.k {
                        let d = Diag::new("FDG0006", a.sp, format!("the level or depth reference is a float: write {v}.0")).fix(a.sp.s, a.sp.e, format!("{v}.0"));
                        self.errs.push(d);
                        return G::Other;
                    }
                }
            }
            if args.len() != want.len() + 1 || ts[1..] != want[..] {
                let got: Vec<String> = ts.iter().map(|t| t.name()).collect();
                let w: Vec<String> = std::iter::once(ts[0].name()).chain(want.iter().map(|t| t.name())).collect();
                self.err("FDG0006", sp, format!("{name} takes ({}), not ({})", w.join(", "), got.join(", ")));
                return G::Other;
            }
            if ts[0] == G::Img && !matches!(args[0].k, EK::Var(..)) {
                self.err("FDG0013", sp, "an image2d is used by the name of its parameter");
            }
            let helper = match name.as_str() {
                "sample_level" => format!("shader_x_lod_{}", ts.iter().map(|t| t.name()).collect::<Vec<_>>().join("_")),
                "sample_compare" => format!("shader_tex_cmp_{}", ts[0].name()),
                "sample_bias" => format!("shader_tex_bias_{}", ts[0].name()),
                "sample_grad" => format!("shader_tex_grad_{}", ts[0].name()),
                _ if ts[0] == G::Img && fmt != "rgba32float" => format!("shader_tex_{name}_image2d_{fmt}"),
                _ => format!("shader_tex_{name}_{}", ts[0].name()),
            };
            rewrite(self, helper, args);
            return r;
        }
        // in GPU code, array(N, v) with a literal N is an array of the invocation: a local of N items. A struct is a value
        if self.gpu && name == "array" && args.len() == 2 && (ts[1] == G::V(S::L, 1) || matches!(args[1].k, EK::Int(v) if !fits_32(v))) {
            self.err("FDG0013", args[1].sp, "an array that GPU code makes has items of 32 bits, not longs");
            return G::Other;
        }
        // on the CPU only as a `value struct`: the items of others would be one
        let local = |t: &G| match t {
            G::V(S::F | S::I | S::U | S::H, _) => true,
            G::St(k) => self.by_value.contains(k) && super::layout::lengths(t, &self.structs).is_empty(),
            _ => false,
        };
        if self.gpu && name == "array" && args.len() == 2 && matches!(args[0].k, EK::Int(n) if (1..=4096).contains(&n)) && local(&ts[1]) {
            let t = ts[1].clone();
            let mut args = args;
            if t.is_value() {
                rewrite(self, format!("shader_fill_{}", t.name()), args);
            } else if let EK::Call(_, _, a, _) = &mut e.k {
                // a float of GPU code is an f32, also in array(48, 0.0)
                if t == F1 && matches!(args[1].k, EK::Float(_)) {
                    let sp = args[1].sp;
                    let x = take(&mut args[1]);
                    args[1] = mk(EK::Call("f32".into(), sp, vec![x], Callee::Builtin(B::F32)), sp);
                }
                *a = args;
            }
            return G::Buf(Box::new(t));
        }
        // copies of a vector for each item
        if name == "array" && args.len() == 2 && ts[1].is_value() {
            let t = ts[1].clone();
            rewrite(self, format!("shader_fill_{}", t.name()), args);
            self.no_gpu(nsp, "`array`");
            return G::Buf(Box::new(t));
        }
        let mut args = args;
        if name == "push" && args.len() == 2 {
            let t = ts[1].clone();
            self.copy(&mut args[1], &t);
        }
        // Fledge's own built-ins
        if self.gpu && !GPU_BUILTINS.contains(&name.as_str()) {
            let m = match name.as_str() {
                "?" | "??" => "`?` and `??`".to_string(),
                "print" => "`print`".into(),
                "len" => "`len` of a buffer; pass its size in a uniform".into(),
                n if crate::ast::BUILTINS.iter().any(|b| b.0 == n) => format!("`{n}`"),
                n => format!("`{n}`, which is not a function of this file,"),
            };
            self.no_gpu(nsp, &m);
        }
        if let EK::Call(_, _, a, _) = &mut e.k {
            *a = args;
        }
        match name.as_str() {
            "int" | "len" => I1,
            // on the CPU too, array(4, 3) without a written type has int items
            "array" if ts.len() == 2 && (ts[1] == I1 || matches!(ts[1], G::St(_))) => G::Buf(Box::new(ts[1].clone())),
            "filter" | "slice" | "copy" | "unique" if matches!(ts.first(), Some(G::Buf(_))) => ts[0].clone(),
            "float" | "f32" | "sqrt" | "floor" => F1,
            "abs" | "min" | "max" => ts.first().cloned().unwrap_or(G::Other),
            _ => G::Other,
        }
    }

    /// Checks the arguments of a function of the GPU (INTR) and gives its type. Integer literals become the
    /// type the function needs.
    fn intr_ty(&mut self, name: &str, ts: &mut [G], args: &[Expr], sp: Span) -> Option<G> {
        let lit = |i: usize| matches!(args[i].k, EK::Int(_));
        let fail = |l: &mut Self, m: String| {
            l.err("FDG0006", sp, m);
            None
        };
        let int_like = |t: &G| matches!(t, G::V(S::I | S::U, _));
        match name {
            "barrier" | "storage_barrier" => Some(G::Void),
            "subgroup_shuffle" | "subgroup_broadcast" => {
                if !matches!(ts[0], G::V(S::F | S::I | S::U | S::H, _)) || !matches!(ts[1], G::V(S::I | S::U, 1)) {
                    return fail(self, format!("{name}(value, lane): a number or vector, and the lane as an int or u32"));
                }
                if matches!(args[1].k, EK::Int(..0)) {
                    self.err("FDG0030", args[1].sp, format!("always out of range: {name} takes the lane of an invocation, and lanes start at 0"));
                    return Some(ts[0].clone());
                }
                if lit(1) {
                    ts[1] = U1;
                }
                Some(ts[0].clone())
            }
            n if n.starts_with("subgroup_") => {
                if !matches!(ts[0], G::V(S::F | S::I | S::U | S::H, _)) {
                    return fail(self, format!("{name} takes a number or a vector of numbers"));
                }
                Some(ts[0].clone())
            }
            "bitcast_float" | "bitcast_u32" | "bitcast_int" => {
                let to = match name {
                    "bitcast_float" => S::F,
                    "bitcast_u32" => S::U,
                    _ => S::I,
                };
                if lit(0) || !matches!(ts[0], G::V(S::F | S::I | S::U, _)) {
                    return fail(self, format!("{name} takes a variable or expression of 32 bits: a float, int or u32, or a vector of them"));
                }
                Some(ts[0].with(to))
            }
            "count_ones" | "count_leading_zeros" | "count_trailing_zeros" | "reverse_bits" => {
                if !int_like(&ts[0]) || lit(0) {
                    return fail(self, format!("{name} takes an int or u32 that is not a literal, or a vector of them"));
                }
                Some(ts[0].clone())
            }
            n if n.starts_with("dpdx") || n.starts_with("dpdy") || n.starts_with("fwidth") => {
                if !matches!(ts[0], G::V(S::F, _)) {
                    return fail(self, format!("{name} takes a float or a float vector"));
                }
                Some(ts[0].clone())
            }
            "gather" => {
                let c = match args[3].k {
                    EK::Int(c) if (0..4).contains(&c) => c,
                    _ => -1,
                };
                if ts[..3] != [G::Tex, G::Smp, G::V(S::F, 2)] || c < 0 {
                    return fail(self, "gather(t, s, uv, c) takes a texture2d, a sampler, a vec2 and the lane 0 to 3 as a literal; it gives that lane of the 4 pixels a linear sample would mix".into());
                }
                Some(G::V(S::F, 4))
            }
            _ => {
                let want = match ts[0] {
                    G::Cube => [G::Cube, G::Smp, G::V(S::F, 3), F1],
                    _ => [G::Tex, G::Smp, G::V(S::F, 2), F1],
                };
                if let EK::Int(v) = args[3].k {
                    let d = Diag::new("FDG0006", args[3].sp, format!("the level is a float: write {v}.0")).fix(args[3].sp.s, args[3].sp.e, format!("{v}.0"));
                    self.errs.push(d);
                    return None;
                }
                if ts[..] != want[..] {
                    return fail(self, "sample_level(t, s, uv, level) takes a texture2d, a sampler, a vec2 and a float, or a texturecube, a sampler, a vec3 direction and a float".into());
                }
                Some(G::V(S::F, 4))
            }
        }
    }

    /// Checks the arguments of a built-in function of kind `k` and gives its type. May change the types of
    /// integer literals to u32 or report them as floats.
    fn func_ty(&mut self, name: &str, k: Fk, ts: &mut [G], args: &[Expr], sp: Span) -> Option<G> {
        let wide = ts.iter().max_by_key(|t| t.lanes()).cloned().unwrap();
        // that of the first argument that is not a literal: min(0.1, h) as min(h, 0.1)
        let kind = ts.iter().zip(args).find(|(_, a)| !is_int(a) && !is_float(a)).or_else(|| ts.iter().zip(args).find(|(_, a)| is_float(a))).and_then(|(t, _)| t.kind());
        // or that of all literals: max(3000000000, 5) is a u32
        let kind = kind.unwrap_or(if ts.contains(&U1) { S::U } else { S::I });
        let fail = |l: &mut Self, m: String| {
            l.err("FDG0006", sp, m);
            None
        };
        match k {
            Fk::Float | Fk::Num => {
                for (t, a) in ts.iter_mut().zip(args) {
                    if !matches!(t, G::V(..)) || (t.lanes() != 1 && t.lanes() != wide.lanes()) {
                        return fail(self, format!("{name} takes numbers or vectors of one size"));
                    }
                    // a float literal next to an f16: an f16 (call_inner rounds it)
                    if kind == S::H && *t == F1 && is_float(a) {
                        *t = H1;
                    }
                    if let EK::Int(v) = a.k {
                        if kind.float() || k == Fk::Float {
                            let d = Diag::new("FDG0006", a.sp, format!("{name} takes floats: write {v}.0")).fix(a.sp.s, a.sp.e, format!("{v}.0"));
                            self.errs.push(d);
                            return None;
                        }
                        if self.gpu && !fits_32(v) {
                            return fail(self, format!("{name} takes numbers of 32 bits, which do not hold {v}"));
                        }
                    }
                    if kind == S::U && is_int(a) {
                        *t = U1;
                    }
                }
                let s = ts[0].kind().unwrap();
                if ts.iter().any(|t| t.kind() != Some(s)) || s == S::B || (k == Fk::Float && !s.float()) {
                    let all: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    return fail(self, format!("{name} does not take ({})", all.join(", ")));
                }
                if name == "step" && ts[1].lanes() < ts[0].lanes() {
                    return fail(self, "step(edge, x): the edge may be one float for a vector x, not the other way round".into());
                }
                Some(G::V(s, wide.lanes()))
            }
            Fk::Reduce | Fk::Geo => {
                let v = ts[0].clone();
                let kind = v.kind().unwrap_or(S::B);
                if kind == S::H {
                    for (t, a) in ts.iter_mut().zip(args) {
                        if *t == F1 && is_float(a) {
                            *t = H1;
                        }
                    }
                }
                let one = G::V(kind, 1);
                let ok = match name {
                    "length" | "normalize" => matches!(v, G::V(S::F | S::H, _)),
                    "cross" => v.lanes() == 3 && kind.float() && ts[1] == v,
                    "refract" => v.is_vec() && kind.float() && ts[1] == v && ts[2] == one,
                    _ => kind.float() && ts.iter().all(|t| *t == v),
                };
                if !ok {
                    let all: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    return fail(self, format!("{name} does not take ({})", all.join(", ")));
                }
                Some(if k == Fk::Reduce { one } else { v })
            }
            Fk::Mat => match &ts[0] {
                G::M(_) if name == "transpose" => Some(ts[0].clone()),
                G::M(_) => Some(F1),
                t => fail(self, format!("{name} takes a matrix, not a {}", t.name())),
            },
            Fk::Select => {
                let c = ts[2].clone();
                // a literal next to a 64-bit integer or a u32 is one
                for (i, j) in [(0, 1), (1, 0)] {
                    if is_int(&args[i]) && (self.gpu && ts[j] == U1 || ts[j].kind().is_some_and(S::wide)) {
                        ts[i] = ts[j].clone();
                    }
                }
                if ts[0] != ts[1] || !matches!(ts[0], G::V(..)) || c.kind() != Some(S::B) || (c.lanes() != 1 && c.lanes() != ts[0].lanes()) {
                    return fail(self, "select(if_false, if_true, condition): two values of one type, and a bool or a bvec of their size".into());
                }
                Some(ts[0].clone())
            }
        }
    }
}

/// Whether `e` is a lane, or lanes, of a column of a matrix whose number is not a literal.
fn in_column(e: &Expr) -> bool {
    matches!(&e.k, EK::Field(c, ..) | EK::Index(c, _) if matches!(&c.k, EK::Call(n, ..) if n.starts_with("shader_at_mat")))
}
const LANES: [&str; 4] = ["x", "y", "z", "w"];

/// The index `i` if it is a literal below `n`.
/// The index `i` of a vector or matrix with n lanes, checked as that of an array (FDG1001): byte i of "\0\1\2\3" is
/// i. GPU code has no check, see EK::Index in emit.rs.
fn in_lanes(i: Expr, n: u8, sp: Span) -> Expr {
    let all = mk(EK::Str((0..n).map(char::from).collect()), sp);
    mk(EK::Index(Box::new(all), Box::new(i)), sp)
}
fn lit_index(i: &Expr, n: u8) -> Option<usize> {
    match i.k {
        EK::Int(k) if (0..n as i128).contains(&k) => Some(k as usize),
        _ => None,
    }
}
/// Is `e` a literal that `f` takes, or `c ? a : b` of such ones?
fn chosen(e: &Expr, f: &dyn Fn(&Expr) -> bool) -> bool {
    match &e.k {
        EK::Match(m) => m.arms.iter().all(|a| a.value.as_ref().is_some_and(|v| chosen(v, f))),
        _ => f(e),
    }
}
/// Whether an int expression gives other bits when a u32 does its steps.
fn by_sign(e: &Expr) -> bool {
    match &e.k {
        EK::Bin(Op::Shl, a, n) => by_sign(a) || !matches!(n.k, EK::Int(0..=31)),
        EK::Bin(op, a, b) => matches!(op, Op::Shr | Op::Div | Op::Rem) || by_sign(a) || by_sign(b),
        EK::Neg(x) | EK::Inv(x) => by_sign(x),
        EK::Call(n, ..) => matches!(n.as_str(), "abs" | "min" | "max"),
        EK::Match(m) => m.arms.iter().any(|a| a.value.as_ref().is_some_and(by_sign)),
        _ => false,
    }
}
fn is_i32(v: i128) -> bool {
    i32::try_from(v).is_ok()
}
/// Is this a number that a u32 holds and an int does not?
fn u32_only(v: i128) -> bool {
    !is_i32(v) && u32::try_from(v).is_ok()
}
/// Has this number the bits of an int or a u32?
fn fits_32(v: i128) -> bool {
    is_i32(v) || u32_only(v)
}
/// `x op y` of two numbers as the CPU has it, with longs or ints; None if it stops there
fn compute(op: Op, x: i128, y: i128, long: bool) -> Option<EK> {
    let v = match op {
        Op::Add => x + y,
        Op::Sub => x - y,
        Op::Mul => x.checked_mul(y)?,
        Op::Div => x.checked_div(y)?,
        Op::Rem => x.checked_rem(y)?,
        Op::BitAnd => x & y,
        Op::BitOr => x | y,
        Op::BitXor => x ^ y,
        Op::Shl | Op::Shr if !(0..if long { 64 } else { 32 }).contains(&y) => return None,
        Op::Shl if long => (x << y) as i64 as i128,
        Op::Shl => x << y,
        Op::Shr => x >> y,
        Op::Lt => return Some(EK::Bool(x < y)),
        Op::Le => return Some(EK::Bool(x <= y)),
        Op::Gt => return Some(EK::Bool(x > y)),
        Op::Ge => return Some(EK::Bool(x >= y)),
        Op::Eq => return Some(EK::Bool(x == y)),
        Op::Ne => return Some(EK::Bool(x != y)),
        _ => return None,
    };
    Some(EK::Int(v))
}
/// A u32 made of numbers from 2^31 on, as `k*3000000000+1`: where it goes into a long, its value counts. The ints in it were
/// made a u32 here: such a call has the place of its argument, and `u32(k)` of the program more.
#[derive(Clone, Copy, Default)]
struct Soft {
    /// it has such a number
    number: bool,
    /// it has a real u32
    real: bool,
    /// it has a number that no u32 holds
    far: bool,
    /// it has a step that `harden` does not do as a long
    other: bool,
}
impl Soft {
    fn yes(self) -> bool {
        self.number && !self.real
    }
    fn and(self, x: Soft) -> Soft {
        Soft { number: self.number || x.number, real: self.real || x.real, far: self.far || x.far, other: self.other || x.other }
    }
}
fn soft(e: &Expr) -> Soft {
    let real = Soft { real: true, ..Soft::default() };
    match &e.k {
        EK::Int(v) => Soft { number: u32_only(*v), ..Soft::default() },
        EK::Neg(a) | EK::Inv(a) => soft(a),
        EK::Bin(Op::Shl | Op::Shr, a, _) => match soft(a) {
            x if !x.real && exact_shift(e) => Soft { number: true, ..Soft::default() },
            x => Soft { other: true, ..x },
        },
        EK::Bin(op, a, b) if !op.is_cmp() && !matches!(op, Op::And | Op::Or) => soft(a).and(soft(b)),
        EK::Call(n, _, a, _) => match n.as_str() {
            "shader_u32" if far(e).is_some() => Soft { number: true, far: true, ..Soft::default() },
            "shader_u32" => soft(&a[0]),
            "shader_cvt_u32_int" if a[0].sp == e.sp => Soft::default(),
            "abs" | "min" | "max" => Soft { other: true, ..a.iter().map(soft).fold(Soft::default(), Soft::and) },
            _ if n.starts_with("shader_fn_clamp_") || n.starts_with("shader_fn_sign_") => Soft { other: true, ..a.iter().map(soft).fold(Soft::default(), Soft::and) },
            _ if n.starts_with("shader_fn_select_") => Soft { other: true, ..soft(&a[0]).and(soft(&a[1])) },
            _ => real,
        },
        _ => real,
    }
}
/// The number and what is left of `k&NONE` fit a u32, so a shift of them gives what a long would
fn exact_shift(e: &Expr) -> bool {
    let EK::Bin(Op::Shr, a, n) = &e.k else { return false };
    below_32(n) && match &a.k {
        EK::Bin(Op::BitAnd, a, b) => [a, b].iter().any(|x| matches!(x.k, EK::Int(v) if v >= 0)),
        k => matches!(k, EK::Int(_)),
    }
}
/// Is this amount of a shift 0 to 31 for sure?
fn below_32(n: &Expr) -> bool {
    match &n.k {
        EK::Int(v) => (0..32).contains(v),
        EK::Bin(Op::BitAnd, a, b) => below_32(a) || below_32(b),
        EK::Call(n, _, a, _) => (n == "int" || n.starts_with("shader_low_")) && below_32(&a[0]),
        _ => false,
    }
}
/// The value of `NONE+1` (`low_bits`)
fn far(e: &Expr) -> Option<i128> {
    match &e.k {
        EK::Call(n, _, a, _) if n == "shader_u32" && a[0].sp == e.sp => if let EK::Int(v) = a[0].k { Some(v).filter(|v| !fits_32(*v)) } else { None },
        _ => None,
    }
}
/// The number that `e` is, also as a long of GPU code
fn number(e: &Expr) -> Option<i128> {
    match &e.k {
        EK::Int(v) => Some(*v),
        EK::Call(n, _, a, _) if n == "shader_cvt_i64_i64" || far(e).is_some() => number(&a[0]),
        _ => None,
    }
}
/// Is this long made of ints and such numbers alone, as `LIMIT+k*1000`?
fn of_ints(e: &Expr) -> bool {
    match &e.k {
        EK::Bin(op, a, b) => !op.is_cmp() && of_ints(a) && of_ints(b),
        EK::Call(n, _, a, _) => n == "shader_cvt_i64_int" || matches!(n.as_str(), "shader_cvt_i64_i64" | "shader_i64") && of_ints(&a[0]),
        _ => number(e).is_some(),
    }
}
fn is_int(e: &Expr) -> bool {
    chosen(e, &|e| matches!(e.k, EK::Int(_)))
}
fn is_float(e: &Expr) -> bool {
    chosen(e, &|e| matches!(&e.k, EK::Float(_)) || matches!(&e.k, EK::Neg(x) if matches!(x.k, EK::Float(_))))
}
/// The offset of `sample`, after lowering: ivec2(dx, dy) of integer literals from -8 to 7.
fn const_offset(e: &Expr) -> Option<(i128, i128)> {
    let lit = |e: &Expr| match &e.k {
        EK::Int(k) => Some(*k),
        EK::Neg(x) => match x.k {
            EK::Int(k) => Some(-k),
            _ => None,
        },
        _ => None,
    };
    let EK::Call(n, _, a, _) = &e.k else { return None };
    let (x, y) = match a.len() {
        2 if n == "shader_new_ivec2_int_int" => (lit(&a[0])?, lit(&a[1])?),
        1 if n == "shader_new_ivec2_int" => (lit(&a[0])?, lit(&a[0])?),
        _ => return None,
    };
    ((-8..=7).contains(&x) && (-8..=7).contains(&y)).then_some((x, y))
}

/// The type of an item of a vector, or of a column of a matrix.
fn item(t: &G) -> G {
    match t {
        G::M(n) => G::V(S::F, *n),
        t => G::V(t.kind().unwrap(), 1),
    }
}

/// `array(N, v)` with a literal N, after lowering: an array of one invocation in GPU code.
/// A u32 index of a lane, or of a column, as an int: buffers take both, the functions behind v[i] an int.
fn lane_index(i: &mut Expr, ti: &G, of: &G) {
    if *ti == U1 && matches!(of, G::V(_, 2..) | G::M(_)) {
        u32_to_int(i);
    }
}

fn u32_to_int(i: &mut Expr) {
    let sp = i.sp;
    let x = take(i);
    *i = mk(EK::Call("int".into(), sp, vec![x], Callee::Builtin(B::Int)), sp);
}

pub fn private_array(v: &Expr) -> bool {
    match &v.k {
        EK::Call(n, _, a, _) if n == "array" || n.starts_with("shader_fill_") => a.len() == 2 && matches!(a[0].k, EK::Int(_)),
        _ => false,
    }
}

fn has_repeats(l: &str) -> bool {
    let b = l.as_bytes();
    (0..b.len()).any(|i| b[i + 1..].contains(&b[i]))
}
