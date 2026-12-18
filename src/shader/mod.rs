//! Shaders: a GPU subset of Fledge, spec/shaders.md.
//!
//! The vector, matrix and texture types are structs of a small prelude, and their operators, swizzles and
//! built-in functions become calls of prelude functions named `shader_...` (lower.rs). So the ordinary checker
//! and every CPU backend run shader code unchanged. The GPU backends (msl.rs, wgsl.rs, and SPIR-V and HLSL
//! through naga) read the checked program and turn those calls back into operators.
pub mod emit;
pub mod layout;
pub mod lower;
pub mod prelude;

use crate::ast::*;

/// Kind of a scalar or of the lanes of a vector.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum S {
    F,
    I,
    U,
    B,
}

/// Type as the shader part sees it.
#[derive(Clone, PartialEq, Debug)]
pub enum G {
    /// scalar (1 lane) or vector of 2 to 4 lanes
    V(S, u8),
    /// square float matrix of 2 to 4 columns
    M(u8),
    St(String),
    /// an array: a storage buffer in an entry point
    Buf(Box<G>),
    Tex,
    /// a cube texture: six square faces, with mip levels
    Cube,
    Img,
    Smp,
    Void,
    /// not a GPU type, or not known
    Other,
}

pub const F1: G = G::V(S::F, 1);
pub const I1: G = G::V(S::I, 1);
pub const U1: G = G::V(S::U, 1);
pub const B1: G = G::V(S::B, 1);

impl S {
    pub fn scalar(self) -> &'static str {
        match self {
            S::F => "float",
            S::I => "int",
            S::U => "u32",
            S::B => "bool",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            S::F => "",
            S::I => "i",
            S::U => "u",
            S::B => "b",
        }
    }
}

impl G {
    /// The name in Fledge source: float, ivec3, mat4, a struct name...
    pub fn name(&self) -> String {
        match self {
            G::V(s, 1) => s.scalar().into(),
            G::V(s, n) => format!("{}vec{n}", s.prefix()),
            G::M(n) => format!("mat{n}"),
            G::St(n) => n.clone(),
            G::Buf(t) => format!("[{}]", t.name()),
            G::Tex => "texture2d".into(),
            G::Cube => "texturecube".into(),
            G::Img => "image2d".into(),
            G::Smp => "sampler".into(),
            G::Void => "nothing".into(),
            G::Other => "?".into(),
        }
    }
    /// The built-in type of this name.
    pub fn builtin(n: &str) -> Option<G> {
        Some(match n {
            "float" | "f32" => F1,
            "int" => I1,
            "u32" => U1,
            "bool" => B1,
            "texture2d" => G::Tex,
            "texturecube" => G::Cube,
            "image2d" => G::Img,
            "sampler" => G::Smp,
            _ => {
                let (s, rest) = match n.as_bytes().first()? {
                    b'v' => (S::F, n),
                    b'i' => (S::I, &n[1..]),
                    b'u' => (S::U, &n[1..]),
                    b'b' => (S::B, &n[1..]),
                    b'm' => {
                        let k = n.strip_prefix("mat")?.parse::<u8>().ok().filter(|k| (2..=4).contains(k))?;
                        return Some(G::M(k));
                    }
                    _ => return None,
                };
                let k = rest.strip_prefix("vec")?.parse::<u8>().ok().filter(|k| (2..=4).contains(k))?;
                G::V(s, k)
            }
        })
    }
    pub fn lanes(&self) -> u8 {
        match self {
            G::V(_, n) | G::M(n) => *n,
            _ => 0,
        }
    }
    pub fn is_vec(&self) -> bool {
        matches!(self, G::V(_, 2..))
    }
    pub fn is_scalar(&self) -> bool {
        matches!(self, G::V(_, 1))
    }
    /// A vector or matrix: a value of the prelude that is copied, not shared.
    pub fn is_value(&self) -> bool {
        matches!(self, G::V(_, 2..) | G::M(_))
    }
    pub fn kind(&self) -> Option<S> {
        match self {
            G::V(s, _) => Some(*s),
            G::M(_) => Some(S::F),
            _ => None,
        }
    }
    /// The same shape with lanes of kind `s`.
    pub fn with(&self, s: S) -> G {
        match self {
            G::V(_, n) => G::V(s, *n),
            t => t.clone(),
        }
    }
}

pub const VEC_NAMES: &[&str] = &[
    "vec2", "vec3", "vec4", "ivec2", "ivec3", "ivec4", "uvec2", "uvec3", "uvec4", "bvec2", "bvec3", "bvec4", "mat2", "mat3", "mat4", "texture2d", "texturecube", "image2d", "sampler",
];

/// A name of the prelude, which every file sees.
pub fn everywhere(n: &str) -> bool {
    n.starts_with("shader_") || VEC_NAMES.contains(&n)
}

/// Does this program use shaders or vector types, so that it needs `lower::lower`? Looks at the types written
/// and at the names called, which is cheap.
pub fn wanted(p: &Prog) -> bool {
    if !p.attrs.is_empty() {
        return true;
    }
    fn ty(t: &TyEx) -> bool {
        match t {
            TyEx::Name(n, _) => VEC_NAMES.contains(&n.as_str()),
            TyEx::Arr(t) | TyEx::Opt(t, _) => ty(t),
            TyEx::Map(k, _, v) => ty(k) || ty(v),
            TyEx::Res(v, e, _) => v.as_deref().is_some_and(ty) || e.as_deref().is_some_and(ty),
            TyEx::Fn(a, r) => a.iter().any(ty) || r.as_deref().is_some_and(ty),
            TyEx::Gen(_, _, a) => a.iter().any(ty),
        }
    }
    p.structs.iter().any(|s| s.fields.iter().any(|f| ty(&f.2)))
        || p.funcs.iter().any(|f| f.params.iter().any(|x| ty(&x.2)) || f.ret.as_ref().is_some_and(ty) || f.body.iter().any(stmt_uses))
}
fn stmt_uses(s: &Stmt) -> bool {
    let (mut a, mut b) = (false, false);
    lower::walk_stmt(s, &mut |e| {
        if let EK::Call(n, ..) = &e.k {
            a |= VEC_NAMES.contains(&n.as_str());
        }
    }, &mut |t| {
        if let TyEx::Name(n, _) = t {
            b |= VEC_NAMES.contains(&n.as_str());
        }
    });
    a || b
}

/// The shader languages `fledge shader` writes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Msl,
    Wgsl,
    Spirv,
    Hlsl,
}
impl Target {
    pub fn parse(s: &str) -> Option<Target> {
        Some(match s {
            "msl" | "metal" => Target::Msl,
            "wgsl" => Target::Wgsl,
            "spirv" | "spv" => Target::Spirv,
            "hlsl" => Target::Hlsl,
            _ => return None,
        })
    }
}

/// Shader code of the checked program `p` for `t`: text, or the bytes of SPIR-V.
pub fn compile(p: &Prog, t: Target) -> Result<Vec<u8>, String> {
    match t {
        Target::Msl => Ok(emit::emit(p, Target::Msl)?.into_bytes()),
        Target::Wgsl => {
            let w = emit::emit(p, Target::Wgsl)?;
            naga_out::validate(&w)?;
            Ok(w.into_bytes())
        }
        Target::Spirv => naga_out::spirv(&emit::emit(p, Target::Wgsl)?),
        Target::Hlsl => naga_out::hlsl(&emit::emit(p, Target::Wgsl)?).map(String::into_bytes),
    }
}

pub mod naga_out;
