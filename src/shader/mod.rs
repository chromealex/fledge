//! Shaders: a GPU subset of Fledge, spec/shaders.md.
//!
//! The vector, matrix and texture types are structs of a small prelude, and their operators, swizzles and
//! built-in functions become calls of prelude functions named `shader_...` (lower.rs). So the ordinary checker
//! and every CPU backend run shader code unchanged. The GPU backends (msl.rs, wgsl.rs, and SPIR-V and HLSL
//! through naga) read the checked program and turn those calls back into operators.
mod buffers;
pub mod capi;
pub mod emit;
#[cfg(not(no_hlsl))]
mod hlsl3;
pub mod layout;
pub mod lower;
pub mod prelude;
pub mod uniformity;

use crate::ast::*;

/// Kind of a scalar or of the lanes of a vector.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum S {
    F,
    I,
    U,
    B,
    /// i64 (long in GPU code): i128 on the CPU; scalars only
    L,
    /// u64: u64 on the CPU too; scalars only
    Q,
    /// f16 (and half2..4): an f64 on the CPU, rounded to f16 after each operation
    H,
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
    /// `[T; N]`, a field of a struct in a buffer
    Arr(Box<G>, u32),
    Tex,
    /// a cube texture: six square faces, with mip levels
    Cube,
    /// layers of 2D textures, and a 3D texture
    TexArr,
    Tex3,
    /// depth textures, read with a comparison sampler
    Depth,
    DepthArr,
    Img,
    Smp,
    /// a comparison sampler (less-equal)
    SmpCmp,
    /// an acceleration structure of ray tracing: a resource of an entry point
    Accel,
    /// a ray query: a local of the function that makes it
    RayQ,
    /// a 64-bit address of a buffer of u32 or float, read by index
    Addr,
    /// commands of draws that a compute shader encodes: a resource of an entry point
    Draws,
    Void,
    /// not a GPU type, or not known
    Other,
}

pub const F1: G = G::V(S::F, 1);
pub const I1: G = G::V(S::I, 1);
pub const U1: G = G::V(S::U, 1);
pub const B1: G = G::V(S::B, 1);
pub const H1: G = G::V(S::H, 1);

impl S {
    pub fn scalar(self) -> &'static str {
        match self {
            S::F => "float",
            S::I => "int",
            S::U => "u32",
            S::B => "bool",
            S::L => "i64",
            S::Q => "u64",
            S::H => "f16",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            S::F => "",
            S::I => "i",
            S::U => "u",
            S::B => "b",
            S::L => "l",
            S::Q => "q",
            S::H => "h",
        }
    }
    /// 64 bits: i64 or u64
    pub fn wide(self) -> bool {
        matches!(self, S::L | S::Q)
    }
    /// a float: f32 or f16
    pub fn float(self) -> bool {
        matches!(self, S::F | S::H)
    }
}

impl G {
    /// The name in Fledge source: float, ivec3, mat4, a struct name...
    pub fn name(&self) -> String {
        match self {
            G::V(s, 1) => s.scalar().into(),
            G::V(S::H, n) => format!("half{n}"),
            G::V(s, n) => format!("{}vec{n}", s.prefix()),
            G::M(n) => format!("mat{n}"),
            G::St(n) => n.clone(),
            G::Buf(t) => format!("[{}]", t.name()),
            G::Arr(t, n) => format!("[{}; {n}]", t.name()),
            G::Tex => "texture2d".into(),
            G::Cube => "texturecube".into(),
            G::TexArr => "texture2d_array".into(),
            G::Tex3 => "texture3d".into(),
            G::Depth => "depth2d".into(),
            G::DepthArr => "depth2d_array".into(),
            G::Img => "image2d".into(),
            G::Smp => "sampler".into(),
            G::SmpCmp => "sampler_cmp".into(),
            G::Accel => "acceleration_structure".into(),
            G::RayQ => "ray_query".into(),
            G::Addr => "buffer_address".into(),
            G::Draws => "draw_commands".into(),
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
            "long" | "i64" => G::V(S::L, 1),
            "u64" => G::V(S::Q, 1),
            "f16" => G::V(S::H, 1),
            "half2" => G::V(S::H, 2),
            "half3" => G::V(S::H, 3),
            "half4" => G::V(S::H, 4),
            "texture2d" => G::Tex,
            "texturecube" => G::Cube,
            "texture2d_array" => G::TexArr,
            "texture3d" => G::Tex3,
            "depth2d" => G::Depth,
            "depth2d_array" => G::DepthArr,
            "image2d" => G::Img,
            "sampler" => G::Smp,
            "sampler_cmp" => G::SmpCmp,
            "acceleration_structure" => G::Accel,
            "ray_query" => G::RayQ,
            "buffer_address" => G::Addr,
            "draw_commands" => G::Draws,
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
    /// A texture that `sample`, `load` and `size` read.
    pub fn is_tex(&self) -> bool {
        matches!(self, G::Tex | G::Cube | G::TexArr | G::Tex3 | G::Depth | G::DepthArr)
    }
    /// A texture, image or sampler: a resource of an entry point.
    pub fn is_res(&self) -> bool {
        self.is_tex() || matches!(self, G::Img | G::Smp | G::SmpCmp | G::Accel | G::Draws)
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
    "texture2d_array", "texture3d", "depth2d", "depth2d_array", "sampler_cmp", "f16", "half2", "half3", "half4",
    "acceleration_structure", "ray_query", "buffer_address", "draw_commands",
];
/// Whether `n` is a vector or matrix: a value with lanes.
pub fn is_value_name(n: &str) -> bool {
    VEC_NAMES[..15].contains(&n) || matches!(n, "half2" | "half3" | "half4")
}
/// Structs of the prelude: the arguments of indirect dispatches and draws, in the layout that Metal, Vulkan,
/// Direct3D 12 and WebGPU share, and a hit of a ray query.
pub const INDIRECT: &[(&str, &[(&str, &str)])] = &[
    ("dispatch_args", &[("x", "u32"), ("y", "u32"), ("z", "u32")]),
    ("draw_args", &[("vertex_count", "u32"), ("instance_count", "u32"), ("first_vertex", "u32"), ("first_instance", "u32")]),
    ("draw_indexed_args", &[("index_count", "u32"), ("instance_count", "u32"), ("first_index", "u32"), ("base_vertex", "int"), ("first_instance", "u32")]),
    (
        "ray_hit",
        &[
            ("kind", "u32"), ("t", "float"), ("instance_custom_index", "u32"), ("instance_index", "u32"), ("geometry_index", "u32"),
            ("primitive_index", "u32"), ("barycentrics", "vec2"), ("front_face", "bool"),
        ],
    ),
];

/// A name of the prelude, which every file sees.
pub fn everywhere(n: &str) -> bool {
    n.starts_with("shader_") || VEC_NAMES.contains(&n) || INDIRECT.iter().any(|x| x.0 == n)
}

/// Does this program use shaders or vector types, so that it needs `lower::lower`? Looks at the types written
/// and at the names called, which is cheap. A call of a function of the same file is that function, as in
/// lower.rs, also when it is named like a type of the prelude (`fn f16`).
pub fn wanted(p: &Prog, file_of: &dyn Fn(usize) -> usize) -> bool {
    if p.attrs.iter().any(|a| a.name != "export") {
        return true;
    }
    fn ty(t: &TyEx) -> bool {
        match t {
            TyEx::Name(n, _) => VEC_NAMES.contains(&n.as_str()) || INDIRECT.iter().any(|x| x.0 == n),
            TyEx::Arr(t) | TyEx::Opt(t, _) => ty(t),
            TyEx::Map(k, _, v) => ty(k) || ty(v),
            TyEx::Res(v, e, _) => v.as_deref().is_some_and(ty) || e.as_deref().is_some_and(ty),
            TyEx::Fn(a, r) => a.iter().any(ty) || r.as_deref().is_some_and(ty),
            TyEx::Gen(_, _, a) => a.iter().any(ty),
        }
    }
    let members = || p.ifaces.iter().flat_map(|i| i.members.iter().map(|m| &m.f)).chain(p.impls.iter().flat_map(|i| &i.funcs));
    let all = || p.funcs.iter().chain(p.gfuncs.iter().map(|f| &f.1)).chain(members());
    let func = |f: &Func| {
        f.params.iter().any(|x| ty(&x.2)) || f.ret.as_ref().is_some_and(ty) || {
            let own = |n: &str| all().any(|g| g.name == n && file_of(g.sp.s) == file_of(f.sp.s));
            f.body.iter().any(|s| stmt_uses(s, &own))
        }
    };
    p.structs.iter().chain(p.gstructs.iter().map(|s| &s.1)).any(|s| s.fields.iter().any(|f| ty(&f.2)))
        || p.enums.iter().any(|e| e.variants.iter().any(|v| v.args.iter().any(ty)))
        || all().any(func)
        || p.globals.iter().any(|g| {
            let own = |n: &str| all().any(|f| f.name == n && file_of(f.sp.s) == file_of(g.sp.s));
            g.ty.as_ref().is_some_and(ty) || stmt_uses(&Stmt { k: SK::Expr(g.val.clone()), sp: g.sp }, &own)
        })
}
fn stmt_uses(s: &Stmt, own: &dyn Fn(&str) -> bool) -> bool {
    let (mut a, mut b) = (false, false);
    lower::walk_stmt(s, &mut |e| {
        if let EK::Call(n, ..) = &e.k {
            a |= VEC_NAMES.contains(&n.as_str()) && !own(n);
        }
    }, &mut |t| {
        if let TyEx::Name(n, _) = t {
            b |= VEC_NAMES.contains(&n.as_str());
        }
    });
    a || b
}

/// What `Target::parse` takes, for errors.
pub const TARGETS: &str = "msl, wgsl, spirv, hlsl (for DXC), hlsl50 (Direct3D 11), hlsl30 (Direct3D 9), glsl (GLSL ES 3.00 where it can, else 3.10), webgl2 (GLSL ES 3.00) and gles310";
/// The shader languages `fledge shader` writes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Msl,
    Wgsl,
    Spirv,
    /// shader model 6, for DXC
    Hlsl,
    /// for FXC (D3DCompile): 50 (Direct3D 11) or 30 (Direct3D 9)
    HlslFxc(u8),
    /// GLSL ES: 300 (WebGL2, GLES 3.0), 310 (GLES 3.1, with compute), or 0 for the lowest that works
    Glsl(u16),
}
impl Target {
    pub fn parse(s: &str) -> Option<Target> {
        Some(match s {
            "msl" | "metal" => Target::Msl,
            "wgsl" => Target::Wgsl,
            "spirv" | "spv" => Target::Spirv,
            "hlsl" => Target::Hlsl,
            "hlsl50" | "d3d11" => Target::HlslFxc(50),
            "hlsl30" | "d3d9" => Target::HlslFxc(30),
            "glsl" | "gles" | "glsl-es" => Target::Glsl(0),
            "webgl2" | "gles300" | "glsl300" => Target::Glsl(300),
            "gles310" | "glsl310" => Target::Glsl(310),
            _ => return None,
        })
    }
}

/// A single entry for hosts that always load SPIR-V under the name main.
pub fn spirv_main(p: &Prog, entry: &str) -> Result<Vec<u8>, String> {
    naga_out::spirv(&emit::selected(p, Target::Spirv, Some(entry))?, true)
}

/// Shader code of the checked program `p` for `t`: text, or the bytes of SPIR-V. `entry`: only this entry
/// point (GLSL has one per text; without it, the texts of all follow each other).
/// An error of FDG0023 starts with `FDG0023: `.
pub fn compile(p: &Prog, t: Target, entry: Option<&str>) -> Result<Vec<u8>, String> {
    match t {
        Target::Glsl(v) => {
            // the WGSL for GLSL ES: an f16 is a float there
            let (w, made) = emit::coded(p, Target::Glsl(v), None)?;
            let slots = made.iter().flat_map(|e| &e.resources).filter_map(|r| Some((r.code.clone(), r.slot?))).collect();
            lacks(&w, "GLSL ES", "--target msl, spirv or hlsl")?;
            one_lane(&w, "GLSL ES")?;
            let structs = emit::struct_map(p, true);
            let mut es = vec![];
            let all: Vec<_> = emit::entries(p, &structs, true).into_iter().flatten().collect();
            let names = emit::entry_names(p, &all);
            // the name in the target says which one; a name that it cannot have, the one in the program
            let exact = all.iter().any(|e| entry == Some(&names[&e.func]));
            for e in &all {
                let name = &names[&e.func];
                if entry.is_none_or(|n| if exact { n == name } else { n == p.funcs[e.func].name }) {
                    es.push((name.clone(), e.stage));
                }
            }
            if es.is_empty() {
                return Err(format!("there is no entry point `{}`", entry.unwrap_or("")));
            }
            naga_out::glsl(&w, &es, v, &slots).map(String::into_bytes)
        }
        Target::Msl => Ok(emit::selected(p, Target::Msl, entry)?.into_bytes()),
        Target::Wgsl => {
            let w = emit::selected(p, Target::Wgsl, entry)?;
            lacks(&w, "WGSL (WebGPU)", "--target msl, spirv or hlsl")?;
            naga_out::validate(&w)?;
            Ok(w.into_bytes())
        }
        Target::Spirv => naga_out::spirv(&emit::selected(p, Target::Spirv, entry)?, false),
        Target::Hlsl => {
            let w = emit::selected(p, Target::Hlsl, entry)?;
            if w.contains(emit::WGSL_ADDR) {
                return Err(no_addresses("HLSL"));
            }
            naga_out::hlsl(&w).map(String::into_bytes)
        }
        Target::HlslFxc(sm) => {
            // an f16 is a float there, as in GLSL ES
            let (w, made) = emit::coded(p, t, entry)?;
            let name = if sm == 50 { "HLSL of shader model 5.0 (Direct3D 11)" } else { "HLSL of shader model 3.0 (Direct3D 9)" };
            lacks(&w, name, "--target hlsl")?;
            one_lane(&w, name)?;
            if naga_out::wide(&w) {
                return Err(format!("FDG0023: {name} has no 64-bit integers (long, u64); use --target hlsl"));
            }
            if w.contains("subgroup") {
                return Err(format!("FDG0023: {name} has no subgroups; use --target hlsl"));
            }
            if sm == 50 { naga_out::hlsl50(&w, &made) } else { naga_out::hlsl30(&w, &made) }.map(String::into_bytes)
        }
    }
}

/// The entry points of the code for `t` and their resources, as JSON: what a host binds, and where. spec/shaders.md
/// has the fields.
pub fn resources(p: &Prog, t: Target, entry: Option<&str>) -> Result<String, String> {
    use crate::diag::esc;
    use emit::{PKind, Stage};
    let code = compile(p, t, entry)?;
    // SPIR-V has the names of the WGSL
    let text = String::from_utf8(code).unwrap_or_default();
    let from = if t == Target::Spirv { Target::Wgsl } else { t };
    // a GLSL text is one entry point, but the names of all of them decide those of each
    let mut made = emit::coded(p, from, if matches!(t, Target::Glsl(_)) { None } else { entry })?.1;
    if let Target::Glsl(_) = t {
        made.retain(|e| text.lines().any(|l| l.strip_prefix("// fledge entry ").is_some_and(|l| l.split(' ').next() == Some(&e.name))));
    }
    let mut out = vec![];
    for e in &made {
        let stage = match e.stage {
            Stage::Vertex => "vertex",
            Stage::Fragment => "fragment",
            Stage::Compute => "compute",
            Stage::Mesh => "mesh",
        };
        // GLSL and Direct3D 9 name their variables in comments: `// texture binding 1 (NAME) + sampler binding 2 (S): CODE`
        // and `// ENTRY: NAME with S is s0`
        let mut named: Vec<(&str, Option<&str>, &str)> = vec![];
        if let Target::Glsl(_) = t {
            let part = text.split("#version ").find(|x| x.lines().nth(1).and_then(|l| l.strip_prefix("// fledge entry ")).is_some_and(|l| l.split(' ').next() == Some(&e.name))).unwrap_or("");
            for l in part.lines().filter(|l| l.starts_with("// texture ") || l.starts_with("// buffer ")) {
                let names: Vec<&str> = l.split('(').skip(1).filter_map(|x| x.split(')').next()).collect();
                if let (Some(n), Some((_, code))) = (names.first(), l.rsplit_once(": ")) {
                    named.push((n, names.get(1).copied(), code));
                }
            }
        }
        let d3d9 = format!("// {}: ", e.name);
        for l in text.lines().filter(|_| t == Target::HlslFxc(30)).filter_map(|l| l.strip_prefix(&d3d9[..])) {
            if let Some((n, at)) = l.split_once(" is ") {
                let (n, sampler) = n.split_once(" with ").map_or((n, None), |(n, s)| (n, Some(s)));
                named.push((n, sampler, at));
            }
        }
        let regs = naga_out::registers(e);
        let mut rs = vec![];
        for (k, r) in e.resources.iter().enumerate() {
            let kind = match r.kind {
                PKind::Uniform | PKind::UniformArr(_) => "uniform",
                PKind::Storage => "storage",
                PKind::Texture => "texture",
                PKind::Table(_) => "table",
                PKind::Image => "image",
                PKind::Sampler => "sampler",
                PKind::Accel => "acceleration_structure",
                _ => "draw_commands",
            };
            let all = r.slot.unwrap_or(r.place);
            let (number, register) = match t {
                Target::Msl => (r.metal, None),
                Target::HlslFxc(_) => (regs[k].1, Some(regs[k].0)),
                Target::Hlsl => (all, Some(regs[k].0).filter(|_| r.kind != PKind::Sampler)),
                _ => (all, None),
            };
            let mut s = format!("{{\"name\":{},\"kind\":\"{kind}\"", esc(&r.name));
            if matches!(r.kind, PKind::Storage | PKind::Image) {
                s.push_str(&format!(",\"access\":\"{}\"", r.access));
            }
            if let PKind::Table(_) = r.kind {
                s.push_str(",\"group\":1");
            }
            if let Some(n) = r.size {
                s.push_str(&format!(",\"size\":{n}"));
            }
            let source = |code: &str| made.iter().flat_map(|e| &e.resources).find(|x| x.code == code).map_or(code.to_string(), |x| x.name.clone());
            // one that the shader does not use has no variable there
            let uses: Vec<_> = named.iter().filter(|x| x.0 == r.code).collect();
            match t {
                Target::HlslFxc(30) => {
                    let Some((_, with, at)) = uses.first().filter(|_| r.kind != PKind::Sampler) else { continue };
                    let at = at.split(' ').next().unwrap_or("");
                    s.push_str(&format!(",\"number\":{},\"register\":\"{at}\"", &at[1..]));
                    if let Some(with) = with {
                        s.push_str(&format!(",\"sampler\":{}", esc(&source(with))));
                    }
                }
                Target::Glsl(_) => {
                    if r.kind == PKind::Sampler {
                        continue;
                    }
                    for (_, with, code) in uses {
                        let with = with.map_or(String::new(), |w| format!(",\"sampler\":{}", esc(&source(w))));
                        rs.push(format!("{s},\"number\":{number},\"code\":{}{with}}}", esc(code)));
                    }
                    continue;
                }
                _ => {
                    s.push_str(&format!(",\"number\":{number}"));
                    if let Some(l) = register {
                        s.push_str(&format!(",\"register\":\"{l}{number}\""));
                    }
                    // naga adds a `_` to some names
                    let code = if matches!(t, Target::Hlsl | Target::HlslFxc(_)) && !text.contains(&format!(" {} : register(", r.code)) && text.contains(&format!(" {}_ : register(", r.code)) { format!("{}_", r.code) } else { r.code.clone() };
                    s.push_str(&format!(",\"code\":{}", esc(&code)));
                }
            }
            rs.push(s + "}");
        }
        let wg = if matches!(e.stage, Stage::Compute | Stage::Mesh) { format!(",\"workgroup\":[{},{},{}]", e.wg[0], e.wg[1], e.wg[2]) } else { String::new() };
        out.push(format!("{{\"name\":{},\"stage\":\"{stage}\"{wg},\"resources\":[{}]}}", esc(&e.name), rs.join(",")));
    }
    Ok(format!("{{\"ok\":true,\"entries\":[{}]}}\n", out.join(",")))
}

fn no_addresses(name: &str) -> String {
    format!("FDG0023: {name} has no buffer addresses (load_u32 and load_float of a buffer_address); use --target msl or spirv, or put the arrays into one buffer and keep offsets into it")
}
/// What to say when naga refuses an index that `check` lets pass, as in `atomic_add(xs[-1], 1)`.
pub fn bad_index(e: &str) -> Option<String> {
    if !["via a negative index", "Accessing index ", " is out of bounds for expression"].iter().any(|x| e.contains(x)) {
        return None;
    }
    // the line of the WGSL, in naga's picture of it: `6 │     cs_out[4] = 1;`
    let line = e.lines().filter_map(|l| l.split_once('│')).find(|(n, _)| n.trim().parse::<u32>().is_ok())?.1;
    Some(format!("an index in `{}` is always out of range, and WGSL, from which SPIR-V, HLSL and GLSL are made too, has no such code, also where it never runs", line.trim().trim_start_matches("╭ ").trim_end_matches(';')))
}
/// FDG0023 if a shader of the WGSL `w` loads and stores one image of a format that the target `name` can only do one of with.
fn one_lane(w: &str, name: &str) -> Result<(), String> {
    for x in w.split("texture_storage_2d<").skip(1) {
        let f = x.split_once(", read_write>").map_or("", |x| x.0);
        if !f.contains(['>', '\n']) && !matches!(f, "" | "r32float" | "r32uint" | "r32sint") {
            return Err(format!("FDG0023: {name} loads and stores one image only with the formats r32float, r32uint and r32sint, and this one is {f}; load from one image and store to another, or use --target msl, spirv or hlsl"));
        }
    }
    Ok(())
}
/// FDG0023 if the WGSL `w` written for the target `name` uses what that target lacks: ray queries, mesh shaders.
fn lacks(w: &str, name: &str, other: &str) -> Result<(), String> {
    if w.contains("enable wgpu_ray_query;") {
        return Err(format!("FDG0023: {name} has no ray queries (acceleration_structure, ray_query); use {other}"));
    }
    if w.contains("enable wgpu_mesh_shader;") {
        return Err(format!("FDG0023: {name} has no mesh shaders (@mesh); use {other}"));
    }
    if w.contains(emit::WGSL_ADDR) {
        return Err(no_addresses(name));
    }
    if w.contains("enable wgpu_binding_array;") {
        return Err(format!("FDG0023: {name} has no tables of textures ([texture2d; N]); use {other}, or a texture2d_array"));
    }
    Ok(())
}

pub mod naga_out;

/// `v` rounded to the nearest f16 (ties to even), as an f64: what the GPU keeps of an f16 literal, and what the
/// prelude's `shader_hr` does on the CPU.
pub fn round_f16(v: f64) -> f64 {
    let m = v.abs();
    if m.is_nan() {
        return v;
    }
    if m >= 65520.0 {
        return v.signum() * f64::INFINITY;
    }
    let q = if m < 6.103515625e-05 { 5.960464477539063e-08 } else { 2f64.powi(m.log2().floor() as i32 - 10) };
    // log2 may be off by one next to a power of two
    let q = if m >= q * 2048.0 { q * 2.0 } else if m < q * 1024.0 && m >= 6.103515625e-05 { q * 0.5 } else { q };
    let x = v / q;
    let mut r = (x + 0.5).floor();
    if r - x == 0.5 && (r * 0.5).floor() * 2.0 != r {
        r -= 1.0;
    }
    r * q
}
