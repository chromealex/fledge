//! HLSL of shader model 3.0, for Direct3D 9, from the module that naga reads from the WGSL of emit.rs. naga's own
//! HLSL starts at shader model 5.0. Here a uniform block is an array of float4 registers, a texture and its
//! sampler are one sampler, and integers are floats. What shader model 3.0 lacks is FDG0023.
use naga::{AddressSpace, Binding, BuiltIn, Expression as Ex, Function, Handle, Literal, MathFunction, Module, ScalarKind, ShaderStage, Statement, Type, TypeInner, VectorSize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

type R<T> = Result<T, String>;
type H = Handle<Ex>;

/// The largest integer below which every one is a float.
const EXACT: u32 = 1 << 24;

fn no<T>(what: &str) -> R<T> {
    Err(format!("FDG0023: HLSL of shader model 3.0 (Direct3D 9) has no {what}; use --target hlsl50 or hlsl"))
}

/// By the name of a global variable: the entry point that has it as a parameter, counted from 0, and its number
/// among the textures of that entry point.
pub type Slots = HashMap<String, (usize, u32)>;

/// Direct3D 9 has the centers of the pixels at whole numbers, half a pixel from where the other APIs have them: a
/// vertex shader moves the position by this register, (-1/width, 1/height) of the target, or 0 if nobody sets it.
const HALF_PIXEL: &str = "fledge_half_pixel";

/// What a pointer or a resource expression stands for.
#[derive(Clone)]
enum Place {
    /// a local variable or a part of it, as HLSL
    Local(String),
    /// `at` bytes into the registers of the uniform `name`; `index`: numbers of registers to add
    Uniform { name: String, at: u32, index: Vec<String> },
    /// lane `lane` of the vector at the place
    Lane(Box<Place>, Handle<Type>, String),
}

/// A function being written.
struct Fun<'a> {
    f: &'a Function,
    info: &'a naga::valid::FunctionInfo,
    /// the arguments, as HLSL; a texture or sampler is the global that it stands for
    args: Vec<String>,
    globals: Vec<Option<Handle<naga::GlobalVariable>>>,
    locals: HashMap<Handle<naga::LocalVariable>, String>,
    /// expressions that have a name
    named: HashMap<H, String>,
    names: HashSet<String>,
    /// the stage output of an entry point
    ret: Option<String>,
    /// the `continuing` blocks of the loops around, None where the `for` itself has it
    loops: Vec<Option<&'a naga::Block>>,
}

struct W<'a> {
    m: &'a Module,
    info: &'a naga::valid::ModuleInfo,
    out: String,
    /// names of the whole text
    names: HashSet<String>,
    types: HashMap<Handle<Type>, (String, Vec<String>)>,
    constants: HashMap<Handle<naga::Constant>, String>,
    /// helpers written, for each set of textures and samplers they are called with
    funcs: HashMap<(Handle<Function>, Vec<Option<Handle<naga::GlobalVariable>>>), String>,
    /// the uniforms of the entry point: name and first register
    uniforms: HashMap<Handle<naga::GlobalVariable>, String>,
    /// textures of the entry point: sampler, name, dimension
    samplers: HashMap<Handle<naga::GlobalVariable>, (Handle<naga::GlobalVariable>, String)>,
    slots: &'a Slots,
    decls: String,
    stage: ShaderStage,
}

/// Names that a Fledge name must not take: words and functions of HLSL, in any case of the letters as FXC takes
/// some of them.
fn reserved(n: &str) -> bool {
    const WORDS: &[&str] = &[
        "abs", "acos", "all", "any", "asfloat", "asin", "asint", "asm", "asuint", "atan", "atan2", "blendstate", "bool", "break", "buffer", "case", "cbuffer", "ceil", "centroid", "clamp", "class", "clip",
        "column_major", "compile", "compile_fragment", "const", "continue", "cos", "cosh", "cross", "ddx", "ddy", "decl", "default", "degrees", "determinant", "discard", "distance", "do", "dot", "double",
        "dword", "else", "exp", "exp2", "export", "extern", "faceforward", "false", "fixed", "float", "floor", "fmod", "for", "frac", "frexp", "fwidth", "groupshared", "half", "if", "in", "inline", "inout",
        "int", "interface", "isfinite", "isinf", "isnan", "ldexp", "length", "lerp", "line", "lit", "linear", "log", "log10", "log2", "mad", "main", "matrix", "max", "min", "modf", "mul", "namespace", "noise",
        "nointerpolation", "noperspective", "normalize", "null", "out", "packoffset", "pass", "pixelfragment", "pixelshader", "point", "pow", "precise", "radians", "reflect", "refract", "register", "return",
        "round", "row_major", "sample", "sampler", "sampler1d", "sampler2d", "sampler3d", "samplercube", "sampler_state", "samplerstate", "saturate", "shared", "sign", "sin", "sincos", "sinh", "smoothstep",
        "snorm", "sqrt", "stateblock", "stateblock_state", "static", "step", "string", "struct", "switch", "tan", "tanh", "tbuffer", "technique", "tex1d", "tex2d", "tex2dbias", "tex2dgrad", "tex2dlod",
        "tex2dproj", "tex3d", "tex3dbias", "tex3dgrad", "tex3dlod", "texcube", "texcubebias", "texcubegrad", "texcubelod", "texture", "texture1d", "texture2d", "texture3d", "texturecube", "transpose",
        "triangle", "true", "trunc", "typedef", "uint", "uniform", "unorm", "unsigned", "vector", "vertexfragment", "vertexshader", "void", "volatile", "while", "auto", "catch", "char", "const_cast",
        "delete", "dynamic_cast", "enum", "explicit", "friend", "goto", "long", "mutable", "new", "operator", "private", "protected", "public", "reinterpret_cast", "short", "signed", "sizeof", "static_cast",
        "template", "this", "throw", "try", "typename", "union", "using", "virtual",
    ];
    let l = n.to_ascii_lowercase();
    // float4, float3x3, half2, min16float: a type with its size
    let base = l.trim_end_matches(|c: char| c.is_ascii_digit() || c == 'x');
    WORDS.contains(&l.as_str()) || (base != l && ["float", "int", "uint", "bool", "half", "double", "technique", "dword"].contains(&base)) || l.starts_with("min1") || l.starts_with("__")
}

/// `n` as a name that none of `taken` is.
fn fresh(n: &str, taken: &[&HashSet<String>]) -> String {
    let n = if reserved(n) { format!("{n}_") } else { n.to_string() };
    let is = |s: &str| taken.iter().any(|t| t.contains(s));
    if !is(&n) {
        return n;
    }
    let base = n.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    (1..).map(|k| format!("{base}_{k}")).find(|s| !is(s) && !reserved(s)).unwrap()
}

fn lanes(s: VectorSize) -> usize {
    s as usize
}

fn float(v: f32) -> R<String> {
    if !v.is_finite() {
        return no("infinity or NaN");
    }
    let s = format!("{v:?}");
    Ok(if v < 0.0 { format!("({s})") } else { s })
}

/// The HLSL of the entry points of `m`.
pub fn write(m: &Module, info: &naga::valid::ModuleInfo, slots: &Slots) -> R<String> {
    let mut w = W { m, info, out: String::new(), names: HashSet::new(), types: HashMap::new(), constants: HashMap::new(), funcs: HashMap::new(), uniforms: HashMap::new(), samplers: HashMap::new(), slots, decls: String::new(), stage: ShaderStage::Vertex };
    let mut head = String::new();
    let entries: Vec<String> = m.entry_points.iter().map(|e| fresh(&e.name, &[])).collect();
    w.names.extend(entries.iter().cloned());
    w.names.insert(HALF_PIXEL.into());
    if m.entry_points.iter().any(|e| e.stage == ShaderStage::Vertex) {
        let _ = writeln!(w.out, "uniform float4 {HALF_PIXEL} : register(c255);\n");
    }
    for (i, e) in m.entry_points.iter().enumerate() {
        let stage = match e.stage {
            ShaderStage::Vertex => "vs",
            ShaderStage::Fragment => "ps",
            _ => return no(&format!("compute or mesh shaders (`{}`)", e.name)),
        };
        let _ = writeln!(head, "// {}: fxc /T {stage}_3_0 /E {}", e.name, entries[i]);
        if stage == "vs" {
            let _ = writeln!(head, "// {}: {HALF_PIXEL} is c255: (-1/width, 1/height, 0, 0) of the target", e.name);
        }
        head.push_str(&w.entry(i, &entries[i]).map_err(|x| match x.strip_prefix("FDG0023: ") {
            Some(x) => format!("FDG0023: entry point `{}`: {x}", e.name),
            None => x,
        })?);
    }
    Ok(format!("{head}\n{}", w.out))
}

impl<'a> W<'a> {
    fn inner(&self, t: Handle<Type>) -> &'a TypeInner {
        &self.m.types[t].inner
    }

    /// An entry point: its resources, its input and output structs, and the function. Returns lines for the head.
    fn entry(&mut self, i: usize, name: &str) -> R<String> {
        let (e, info) = (&self.m.entry_points[i], self.info.get_entry_point(i));
        self.stage = e.stage;
        self.uniforms.clear();
        self.samplers.clear();
        // a helper names the uniforms and textures of its entry point
        self.funcs.clear();
        let mut head = String::new();
        let mut reg = 0;
        let mut gs: Vec<_> = self.m.global_variables.iter().filter(|(_, g)| g.name.as_ref().and_then(|n| self.slots.get(n)).is_some_and(|s| s.0 == i)).collect();
        gs.sort_by_key(|g| g.1.binding.as_ref().map(|b| b.binding));
        for (h, g) in gs {
            let gname = g.name.clone().unwrap_or_default();
            match g.space {
                AddressSpace::Uniform => {
                    let size = self.inner(g.ty).size(self.m.to_ctx()).div_ceil(16);
                    let n = fresh(&gname, &[&self.names]);
                    self.names.insert(n.clone());
                    let _ = writeln!(self.decls, "uniform float4 {n}[{size}] : register(c{reg});");
                    let _ = writeln!(head, "// {}: {} is c{reg} to c{}", e.name, gname, reg + size - 1);
                    self.uniforms.insert(h, n);
                    reg += size;
                }
                AddressSpace::Handle => match self.inner(g.ty) {
                    TypeInner::Image { arrayed: true, .. } => return no("arrays of textures"),
                    TypeInner::Image { class: naga::ImageClass::Depth { .. }, .. } => return no("depth textures"),
                    TypeInner::Image { class: naga::ImageClass::Sampled { .. }, .. } | TypeInner::Sampler { .. } => {}
                    _ => return no("images, texture tables or acceleration structures"),
                },
                AddressSpace::Storage { .. } => return no("storage buffers"),
                _ => return no("workgroup arrays"),
            }
        }
        // c255 of a vertex shader is HALF_PIXEL
        let most = if e.stage == ShaderStage::Vertex { 255 } else { 224 };
        if reg > most {
            return no(&format!("room for its uniforms: they take {reg} registers of 16 bytes, and there are {most}"));
        }

        let mut fun = Fun { f: &e.function, info, args: vec![], globals: vec![], locals: HashMap::new(), named: HashMap::new(), names: HashSet::new(), ret: None, loops: vec![] };
        let (mut ins, mut set) = (String::new(), String::new());
        let mut in_names = HashSet::new();
        let mut parts = vec![];
        for a in &e.function.arguments {
            let an = fresh(a.name.as_deref().unwrap_or("arg"), &[&self.names, &fun.names]);
            fun.names.insert(an.clone());
            fun.args.push(an.clone());
            fun.globals.push(None);
            match (&a.binding, self.inner(a.ty)) {
                (Some(b), _) => {
                    let ty = self.ty(a.ty)?;
                    parts.push((format!("{ty} {an}"), a.name.clone(), b, a.ty, true));
                }
                (None, TypeInner::Struct { members, .. }) => {
                    let (sn, fields) = self.strukt(a.ty)?;
                    let _ = writeln!(set, "    {sn} {an};");
                    for (k, x) in members.iter().enumerate() {
                        let b = x.binding.as_ref().ok_or("internal error: a stage input without a binding")?;
                        let used = !matches!(b, Binding::BuiltIn(BuiltIn::Position { .. })) || self.position(a.ty, k as u32)?;
                        parts.push((format!("{an}.{}", fields[k]), x.name.clone(), b, x.ty, used));
                    }
                }
                _ => return Err("internal error: a stage input without a binding".into()),
            }
        }
        for (to, field, b, ty, used) in parts {
            let field = fresh(field.as_deref().unwrap_or("x"), &[&in_names]);
            in_names.insert(field.clone());
            let from = format!("in_.{field}");
            let value = match b {
                Binding::Location { location, .. } => {
                    let (n, kind) = match self.inner(ty) {
                        TypeInner::Scalar(s) => (1, s.kind),
                        TypeInner::Vector { size, scalar } => (lanes(*size), scalar.kind),
                        _ => return no("matrices in a stage input"),
                    };
                    let _ = writeln!(ins, "    {} {field} : TEXCOORD{location};", vec_ty("float", n));
                    match (kind, e.stage) {
                        (ScalarKind::Float, _) => from,
                        // the vertex declaration turns UBYTE4 and SHORT4 into floats
                        (ScalarKind::Sint | ScalarKind::Uint, ShaderStage::Vertex) => format!("{}({from})", vec_ty("int", n)),
                        _ => return no("integers from the vertex to the fragment shader (pass a float)"),
                    }
                }
                Binding::BuiltIn(BuiltIn::Position { .. }) if used => {
                    self.only_xy(&e.function, info)?;
                    let _ = writeln!(ins, "    float2 {field} : VPOS;");
                    format!("float4({from} + 0.5, 0.0, 1.0)")
                }
                Binding::BuiltIn(BuiltIn::Position { .. }) => "0.0".into(),
                Binding::BuiltIn(BuiltIn::FrontFacing) => {
                    let _ = writeln!(ins, "    float {field} : VFACE;");
                    format!("({from} > 0.0)")
                }
                Binding::BuiltIn(BuiltIn::VertexIndex) => return no("vertex_index (give the number as a vertex attribute)"),
                Binding::BuiltIn(BuiltIn::InstanceIndex) => return no("instance_index (give the number as an attribute of each instance)"),
                Binding::BuiltIn(_) => return no("such an input of a shader"),
            };
            let _ = writeln!(set, "    {to} = {value};");
        }

        let r = e.function.result.as_ref().ok_or("internal error: an entry point without a result")?;
        // (field of the value, binding, type)
        let outs: Vec<(String, Binding, Handle<Type>)> = match (&r.binding, self.inner(r.ty)) {
            (Some(b), _) => vec![(String::new(), b.clone(), r.ty)],
            (None, TypeInner::Struct { members, .. }) => {
                let (_, fields) = self.strukt(r.ty)?;
                members.iter().zip(fields).map(|(x, f)| Ok((format!(".{f}"), x.binding.clone().ok_or("internal error: a stage output without a binding")?, x.ty))).collect::<R<_>>()?
            }
            _ => return Err("internal error: a stage output without a binding".into()),
        };
        let on = fresh(&format!("{name}_out"), &[&self.names]);
        self.names.insert(on.clone());
        let (mut out, mut give) = (String::new(), String::new());
        for (k, (from, b, ty)) in outs.iter().enumerate() {
            let (n, scalar) = match self.inner(*ty) {
                TypeInner::Scalar(s) => (1, *s),
                TypeInner::Vector { size, scalar } => (lanes(*size), *scalar),
                _ => return no("matrices in a stage output"),
            };
            if scalar.kind != ScalarKind::Float {
                return no("integers from the vertex to the fragment shader, or as a color (pass a float)");
            }
            let mut value = format!("value{from}");
            let (sem, n) = match (b, e.stage) {
                (Binding::Location { location, .. }, ShaderStage::Vertex) => (format!("TEXCOORD{location}"), n),
                (Binding::Location { location, .. }, _) => {
                    if n < 4 {
                        value = format!("float4({value}{})", ", 0.0".repeat(4 - n));
                    }
                    (format!("COLOR{location}"), 4)
                }
                (Binding::BuiltIn(BuiltIn::Position { .. }), _) => ("POSITION".into(), n),
                (Binding::BuiltIn(BuiltIn::FragDepth), _) => ("DEPTH".into(), n),
                _ => return no("such an output of a shader"),
            };
            let _ = writeln!(out, "    {} o{k} : {sem};", vec_ty("float", n));
            let _ = writeln!(give, "o.o{k} = {value};");
            if sem == "POSITION" {
                let _ = writeln!(give, "o.o{k}.xy += {HALF_PIXEL}.xy * o.o{k}.w;");
            }
        }
        fun.ret = Some(format!("{on}\n{give}"));
        let body = self.body(&mut fun)?;
        let mut params = String::new();
        if !ins.is_empty() {
            let inn = fresh(&format!("{name}_in"), &[&self.names]);
            self.names.insert(inn.clone());
            let _ = writeln!(self.decls, "struct {inn} {{\n{ins}}};\n");
            params = format!("{inn} in_");
        }
        let _ = writeln!(self.decls, "struct {on} {{\n{out}}};\n");
        // the pairs of a texture and a sampler, which the function and its helpers use
        let mut pairs: Vec<_> = self.samplers.iter().map(|(t, (s, n))| (self.slot(*t), *t, *s, n.clone())).collect();
        pairs.sort_by_key(|p| p.0);
        let gname = |h: Handle<naga::GlobalVariable>| self.m.global_variables[h].name.clone().unwrap_or_default();
        let mut textures = String::new();
        for (slot, t, s, n) in pairs {
            let _ = writeln!(textures, "{} {n} : register(s{slot});", ["sampler2D", "sampler3D", "samplerCUBE"][self.dim(t)?]);
            let _ = writeln!(head, "// {}: {} with {} is s{slot}", e.name, gname(t), gname(s));
        }
        let decls = std::mem::take(&mut self.decls);
        // helpers wrote themselves into `out` of this entry: textures stand before them
        let _ = write!(self.out, "{textures}{decls}{} {name}({params}) {{\n{set}{body}}}\n\n", on);
        Ok(head)
    }

    fn slot(&self, t: Handle<naga::GlobalVariable>) -> u32 {
        self.m.global_variables[t].name.as_ref().and_then(|n| self.slots.get(n)).map_or(0, |s| s.1)
    }

    /// 0: 2D, 1: 3D, 2: cube
    fn dim(&self, t: Handle<naga::GlobalVariable>) -> R<usize> {
        match self.inner(self.m.global_variables[t].ty) {
            TypeInner::Image { dim: naga::ImageDimension::D2, .. } => Ok(0),
            TypeInner::Image { dim: naga::ImageDimension::D3, .. } => Ok(1),
            TypeInner::Image { dim: naga::ImageDimension::Cube, .. } => Ok(2),
            _ => no("such a texture"),
        }
    }

    /// Does any function read member `k`, the position, of the stage input `st`? Shader model 3.0 has only its x
    /// and y: an error if another lane is read. Looks at every function, as helpers may take the struct.
    fn position(&self, st: Handle<Type>, k: u32) -> R<bool> {
        let mut used = false;
        let fs = self.m.functions.iter().map(|(h, f)| (f, &self.info[h])).chain(self.m.entry_points.iter().enumerate().filter(|(_, e)| e.stage == ShaderStage::Fragment).map(|(i, e)| (&e.function, self.info.get_entry_point(i))));
        for (f, info) in fs {
            let is = |h: H| match info[h].ty.inner_with(&self.m.types) {
                TypeInner::Pointer { base, .. } => *base == st,
                t => std::ptr::eq(t, &self.m.types[st].inner),
            };
            for (h, x) in f.expressions.iter() {
                if matches!(x, Ex::AccessIndex { base, index } if *index == k && is(*base)) {
                    used |= info[h].ref_count > 0;
                    self.lanes_read(f, h)?;
                }
            }
        }
        Ok(used)
    }

    /// The same for a position that is a parameter of the entry point.
    fn only_xy(&self, f: &Function, info: &naga::valid::FunctionInfo) -> R<()> {
        for (k, a) in f.arguments.iter().enumerate() {
            if !matches!(a.binding, Some(Binding::BuiltIn(BuiltIn::Position { .. }))) {
                continue;
            }
            for (h, x) in f.expressions.iter() {
                if matches!(x, Ex::FunctionArgument(n) if *n as usize == k) && info[h].ref_count > 0 {
                    self.lanes_read(f, h)?;
                }
            }
        }
        Ok(())
    }

    /// An error unless every use of the vector (or pointer) `v` reads only its x and y.
    fn lanes_read(&self, f: &Function, v: H) -> R<()> {
        let bad = || no("z and w of the position of a fragment, nor the whole position (read its x and y; pass the depth as a @location)");
        let mut reads = 0;
        for (h, x) in f.expressions.iter() {
            match x {
                Ex::AccessIndex { base, index } if *base == v => {
                    if *index > 1 {
                        return bad();
                    }
                    reads += 1;
                }
                Ex::Swizzle { size, vector, pattern } if *vector == v => {
                    if pattern[..lanes(*size)].iter().any(|c| *c as usize > 1) {
                        return bad();
                    }
                    reads += 1;
                }
                Ex::Load { pointer } if *pointer == v => {
                    self.lanes_read(f, h)?;
                    reads += 1;
                }
                _ => {}
            }
        }
        // some other use: a call, an operator on the whole vector
        let mut uses = 0;
        count_uses(f, v, &mut uses);
        if uses > reads { bad() } else { Ok(()) }
    }

    // ---- types

    fn ty(&mut self, t: Handle<Type>) -> R<String> {
        Ok(match self.inner(t) {
            TypeInner::Scalar(s) => scalar(*s)?.into(),
            TypeInner::Vector { size, scalar: s } => vec_ty(scalar(*s)?, lanes(*size)),
            // a column of WGSL is a row here, so that m[i] is the same: products swap their sides
            TypeInner::Matrix { columns, rows, .. } => format!("float{}x{}", lanes(*columns), lanes(*rows)),
            TypeInner::Struct { .. } => self.strukt(t)?.0,
            _ => return no("arrays as results or parameters"),
        })
    }

    /// `name` declared with type `t`: an array has its length after the name.
    fn declare(&mut self, t: Handle<Type>, name: &str) -> R<String> {
        if let TypeInner::Array { base, size: naga::ArraySize::Constant(n), .. } = self.inner(t) {
            return self.declare(*base, &format!("{name}[{n}]"));
        }
        Ok(format!("{} {name}", self.ty(t)?))
    }

    /// Name and field names of the struct `t`, declared the first time.
    fn strukt(&mut self, t: Handle<Type>) -> R<(String, Vec<String>)> {
        if let Some(s) = self.types.get(&t) {
            return Ok(s.clone());
        }
        let TypeInner::Struct { members, .. } = self.inner(t) else { return Err("internal error: not a struct".into()) };
        let mut fields = vec![];
        let mut s = String::new();
        let mut taken = HashSet::new();
        for (k, x) in members.iter().enumerate() {
            let f = fresh(x.name.as_deref().unwrap_or(&format!("m{k}")), &[&taken]);
            taken.insert(f.clone());
            let _ = writeln!(s, "    {};", self.declare(x.ty, &f)?);
            fields.push(f);
        }
        let n = fresh(self.m.types[t].name.as_deref().unwrap_or("S"), &[&self.names]);
        self.names.insert(n.clone());
        let _ = writeln!(self.out, "struct {n} {{\n{s}}};\n");
        self.types.insert(t, (n.clone(), fields.clone()));
        Ok((n, fields))
    }

    // ---- constants

    fn literal(&self, l: Literal) -> R<String> {
        let int = |v: i64| {
            if v.unsigned_abs() > EXACT as u64 {
                return no(&format!("integers above 16777216 ({v}): they are floats there"));
            }
            Ok(if v < 0 { format!("({v})") } else { v.to_string() })
        };
        match l {
            Literal::F32(v) => float(v),
            Literal::I32(v) => int(v as i64),
            Literal::U32(v) => int(v as i64),
            Literal::Bool(b) => Ok(b.to_string()),
            _ => no("64-bit integers or f16"),
        }
    }

    /// A constant expression; a struct or an array as an initializer in braces.
    fn global(&mut self, h: H) -> R<String> {
        self.constant_in(&self.m.global_expressions, h)
    }
    fn constant_in(&mut self, arena: &naga::Arena<Ex>, h: H) -> R<String> {
        match &arena[h] {
            Ex::Literal(l) => self.literal(*l),
            Ex::Constant(c) => self.constant(*c),
            Ex::ZeroValue(t) => self.zero(*t),
            Ex::Splat { size, value } => {
                let v = self.constant_in(arena, *value)?;
                Ok(splat(&v, lanes(*size)))
            }
            Ex::Compose { ty, components } => {
                let parts = components.iter().map(|c| self.constant_in(arena, *c)).collect::<R<Vec<_>>>()?;
                self.compose(*ty, &parts)
            }
            x => Err(format!("internal error: {x:?} in a constant")),
        }
    }
    fn constant(&mut self, c: Handle<naga::Constant>) -> R<String> {
        if let Some(s) = self.constants.get(&c) {
            return Ok(s.clone());
        }
        let k = &self.m.constants[c];
        let init = self.global(k.init)?;
        if !matches!(self.inner(k.ty), TypeInner::Struct { .. } | TypeInner::Array { .. }) {
            return Ok(init);
        }
        let n = fresh(k.name.as_deref().unwrap_or("constant"), &[&self.names]);
        self.names.insert(n.clone());
        let d = self.declare(k.ty, &n)?;
        let _ = writeln!(self.out, "static const {d} = {init};\n");
        self.constants.insert(c, n.clone());
        Ok(n)
    }
    /// The initializer of zeros of type `t`.
    fn zero(&mut self, t: Handle<Type>) -> R<String> {
        Ok(match self.inner(t) {
            TypeInner::Scalar(s) if s.kind == ScalarKind::Bool => "false".into(),
            TypeInner::Scalar(s) if s.kind == ScalarKind::Float => "0.0".into(),
            TypeInner::Scalar(_) => "0".into(),
            _ => {
                let d = self.declare(t, "")?;
                format!("({})0", d.replace(' ', ""))
            }
        })
    }
    fn compose(&mut self, t: Handle<Type>, parts: &[String]) -> R<String> {
        Ok(match self.inner(t) {
            TypeInner::Struct { .. } | TypeInner::Array { .. } => format!("{{ {} }}", parts.join(", ")),
            _ => format!("{}({})", self.ty(t)?, parts.join(", ")),
        })
    }

    // ---- functions

    fn body(&mut self, fun: &mut Fun<'a>) -> R<String> {
        let mut s = String::new();
        for (h, l) in fun.f.local_variables.iter() {
            let n = fresh(l.name.as_deref().unwrap_or("x"), &[&self.names, &fun.names]);
            fun.names.insert(n.clone());
            let init = match l.init {
                Some(i) => self.constant_in(&fun.f.expressions, i)?,
                None => self.zero(l.ty)?,
            };
            let _ = writeln!(s, "    {} = {init};", self.declare(l.ty, &n)?);
            fun.locals.insert(h, n);
        }
        self.block(fun, &fun.f.body, 1, &mut s)?;
        Ok(s)
    }

    /// The name of helper `h` for a call with the textures and samplers `with`, written if it is not yet.
    fn helper(&mut self, h: Handle<Function>, with: Vec<Option<Handle<naga::GlobalVariable>>>) -> R<String> {
        let key = (h, with);
        if let Some(n) = self.funcs.get(&key) {
            return Ok(n.clone());
        }
        let f = &self.m.functions[h];
        let name = fresh(f.name.as_deref().unwrap_or("helper"), &[&self.names]);
        self.names.insert(name.clone());
        let mut fun = Fun { f, info: &self.info[h], args: vec![], globals: key.1.clone(), locals: HashMap::new(), named: HashMap::new(), names: HashSet::new(), ret: None, loops: vec![] };
        let mut params = vec![];
        for (a, g) in f.arguments.iter().zip(&key.1) {
            let n = fresh(a.name.as_deref().unwrap_or("arg"), &[&self.names, &fun.names]);
            fun.names.insert(n.clone());
            if g.is_none() {
                let t = self.ty(a.ty)?;
                params.push(format!("{t} {n}"));
            }
            fun.args.push(n);
        }
        let ret = match &f.result {
            Some(r) => self.ty(r.ty)?,
            None => "void".into(),
        };
        let body = self.body(&mut fun)?;
        let _ = writeln!(self.decls, "{ret} {name}({}) {{\n{body}}}\n", params.join(", "));
        self.funcs.insert(key, name.clone());
        Ok(name)
    }

    fn block(&mut self, fun: &mut Fun<'a>, b: &'a [Statement], depth: usize, s: &mut String) -> R<()> {
        let pad = "    ".repeat(depth);
        for x in b {
            match x {
                Statement::Emit(range) => {
                    for h in range.clone() {
                        self.emit(fun, h, &pad, s)?;
                    }
                }
                Statement::Block(b) => {
                    let _ = writeln!(s, "{pad}{{");
                    self.block(fun, b, depth + 1, s)?;
                    let _ = writeln!(s, "{pad}}}");
                }
                Statement::If { condition, accept, reject } => {
                    let c = self.expr(fun, *condition)?;
                    let _ = writeln!(s, "{pad}if ({c}) {{");
                    self.block(fun, accept, depth + 1, s)?;
                    if !reject.is_empty() {
                        let _ = writeln!(s, "{pad}}} else {{");
                        self.block(fun, reject, depth + 1, s)?;
                    }
                    let _ = writeln!(s, "{pad}}}");
                }
                Statement::Loop { body, continuing, break_if: None } => self.looped(fun, body, continuing, depth, s)?,
                Statement::Break => {
                    let _ = writeln!(s, "{pad}break;");
                }
                Statement::Continue => {
                    if let Some(Some(c)) = fun.loops.last().copied() {
                        self.block(fun, c, depth, s)?;
                    }
                    let _ = writeln!(s, "{pad}continue;");
                }
                Statement::Return { value: Some(v) } => {
                    let v = self.expr(fun, *v)?;
                    match &fun.ret {
                        Some(r) => {
                            let (t, give) = r.split_once('\n').unwrap();
                            let _ = writeln!(s, "{pad}{{\n{pad}    {t} o;");
                            for l in give.lines() {
                                // `value`: a word that no name of the text is, as no name has it after ` = ` here
                                let l = if l.contains(" = ") { l.replacen("value", &v, 1) } else { l.to_string() };
                                let _ = writeln!(s, "{pad}    {l}");
                            }
                            let _ = writeln!(s, "{pad}    return o;\n{pad}}}");
                        }
                        None => {
                            let _ = writeln!(s, "{pad}return {v};");
                        }
                    }
                }
                Statement::Return { value: None } => {
                    let _ = writeln!(s, "{pad}return;");
                }
                Statement::Kill => {
                    let _ = writeln!(s, "{pad}discard;");
                }
                Statement::Store { pointer, value } => {
                    let v = self.expr(fun, *value)?;
                    // an index that is not a constant cannot be written there: one store for each item
                    for (k, (cond, to)) in self.stores(fun, *pointer)?.into_iter().enumerate() {
                        let _ = match cond.is_empty() {
                            true => writeln!(s, "{pad}{to} = {v};"),
                            false => writeln!(s, "{pad}{}if ({}) {to} = {v};", if k > 0 { "else " } else { "" }, cond.join(" && ")),
                        };
                    }
                }
                Statement::Call { function, arguments, result } => {
                    let (mut with, mut args) = (vec![], vec![]);
                    for a in arguments {
                        let g = self.resource(fun, *a);
                        if g.is_none() {
                            args.push(self.expr(fun, *a)?);
                        }
                        with.push(g);
                    }
                    let n = self.helper(*function, with)?;
                    let call = format!("{n}({})", args.join(", "));
                    match (result, &self.m.functions[*function].result) {
                        (Some(h), Some(r)) => {
                            let t = self.ty(r.ty)?;
                            let v = self.name(fun, *h);
                            let _ = writeln!(s, "{pad}const {t} {v} = {call};");
                        }
                        _ => {
                            let _ = writeln!(s, "{pad}{call};");
                        }
                    }
                }
                Statement::Atomic { .. } => return no("atomics"),
                Statement::ImageStore { .. } | Statement::ImageAtomic { .. } => return no("writes to images"),
                Statement::Switch { .. } => return no("switch"),
                x => {
                    let x = format!("{x:?}");
                    return no(&format!("such a statement ({})", x.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("")));
                }
            }
        }
        Ok(())
    }

    /// A loop. A `for` or `while` of WGSL starts with `if c {} else { break }`: written as it was, FXC unrolls a
    /// `for` with a known number of turns, which the indices of arrays in a pixel shader need.
    fn looped(&mut self, fun: &mut Fun<'a>, body: &'a naga::Block, continuing: &'a naga::Block, depth: usize, s: &mut String) -> R<()> {
        let pad = "    ".repeat(depth);
        let empty = |b: &naga::Block| b.iter().all(|x| matches!(x, Statement::Emit(_)));
        // the condition: only expressions before it, which are written inside it
        let first = body.iter().position(|x| !matches!(x, Statement::Emit(_)));
        let cond = first.and_then(|k| match &body[k] {
            Statement::If { condition, accept, reject } if empty(accept) && matches!(reject.iter().collect::<Vec<_>>()[..], [Statement::Break]) => Some((k, *condition)),
            _ => None,
        });
        let head = match cond {
            Some((_, c)) => self.expr(fun, c)?,
            None => "true".into(),
        };
        // the step: one store of an expression
        let steps: Vec<_> = continuing.iter().filter(|x| !matches!(x, Statement::Emit(_))).collect();
        let step = match steps[..] {
            [] => Some(String::new()),
            [Statement::Store { pointer, value }] => match self.place(fun, *pointer)? {
                Place::Local(p) => Some(format!("{p} = {}", self.expr(fun, *value)?)),
                _ => None,
            },
            _ => None,
        };
        let _ = match &step {
            Some(x) if !x.is_empty() => writeln!(s, "{pad}for (; {head}; {x}) {{"),
            _ => writeln!(s, "{pad}while ({head}) {{"),
        };
        fun.loops.push(if step.is_some() { None } else { Some(continuing) });
        let skip = cond.map_or(0, |c| c.0 + 1);
        self.block(fun, &body[skip..], depth + 1, s)?;
        if step.is_none() {
            self.block(fun, continuing, depth + 1, s)?;
        }
        fun.loops.pop();
        let _ = writeln!(s, "{pad}}}");
        Ok(())
    }

    // ---- expressions

    fn name(&mut self, fun: &mut Fun<'a>, h: H) -> String {
        let base = fun.f.named_expressions.get(&h).cloned().unwrap_or_else(|| format!("t{}", h.index()));
        let n = fresh(&base, &[&self.names, &fun.names]);
        fun.names.insert(n.clone());
        fun.named.insert(h, n.clone());
        n
    }

    /// Gives the expression `h` a name here if it is used more than once, or reads what may change later.
    fn emit(&mut self, fun: &mut Fun<'a>, h: H, pad: &str, s: &mut String) -> R<()> {
        let info = &fun.info[h];
        let refs = info.ref_count;
        if refs == 0 || matches!(info.ty.inner_with(&self.m.types), TypeInner::Pointer { .. } | TypeInner::ValuePointer { .. }) {
            return Ok(());
        }
        let ty = info.ty.clone();
        let x = &fun.f.expressions[h];
        let braces = matches!(ty.inner_with(&self.m.types), TypeInner::Struct { .. } | TypeInner::Array { .. });
        let keep = match x {
            Ex::Load { pointer } => braces || refs > 1 || !matches!(fun.info[*pointer].ty.inner_with(&self.m.types).pointer_space(), Some(AddressSpace::Uniform)),
            Ex::ImageSample { .. } | Ex::Derivative { .. } => true,
            Ex::Compose { .. } if braces => true,
            Ex::Access { .. } | Ex::AccessIndex { .. } | Ex::Swizzle { .. } => fun.f.named_expressions.contains_key(&h),
            _ => refs > 1 || fun.f.named_expressions.contains_key(&h),
        };
        if !keep {
            return Ok(());
        }
        let v = self.expr(fun, h)?;
        let n = self.name(fun, h);
        let d = match &ty {
            naga::proc::TypeResolution::Handle(t) => self.declare(*t, &n)?,
            naga::proc::TypeResolution::Value(t) => match t {
                TypeInner::Scalar(k) => format!("{} {n}", scalar(*k)?),
                TypeInner::Vector { size, scalar: k } => format!("{} {n}", vec_ty(scalar(*k)?, lanes(*size))),
                TypeInner::Matrix { columns, rows, .. } => format!("float{}x{} {n}", lanes(*columns), lanes(*rows)),
                _ => return Err("internal error: the type of an expression".into()),
            },
        };
        let _ = writeln!(s, "{pad}const {d} = {v};");
        Ok(())
    }

    /// The texture or sampler that `h` is.
    fn resource(&self, fun: &Fun<'a>, h: H) -> Option<Handle<naga::GlobalVariable>> {
        match &fun.f.expressions[h] {
            Ex::GlobalVariable(g) => Some(*g),
            Ex::FunctionArgument(k) => fun.globals[*k as usize],
            _ => None,
        }
    }

    /// The type that the pointer `h` points to, if it has a handle.
    fn pointee(&self, fun: &Fun<'a>, h: H) -> Option<Handle<Type>> {
        match fun.info[h].ty.inner_with(&self.m.types) {
            TypeInner::Pointer { base, .. } => Some(*base),
            _ => None,
        }
    }

    /// The variables that a store through the pointer `h` writes, each with the conditions on the indices.
    fn stores(&mut self, fun: &Fun<'a>, h: H) -> R<Vec<(Vec<String>, String)>> {
        let (base, at) = match &fun.f.expressions[h] {
            Ex::AccessIndex { base, index } => (*base, Err(*index)),
            Ex::Access { base, index } => (*base, Ok(self.expr(fun, *index)?)),
            _ => match self.place(fun, h)? {
                Place::Local(p) => return Ok(vec![(vec![], p)]),
                _ => return Err("internal error: a store to a uniform".into()),
            },
        };
        let t = self.pointee(fun, base).ok_or("internal error: a place without a type")?;
        let n = match self.inner(t) {
            TypeInner::Array { size: naga::ArraySize::Constant(n), .. } => n.get(),
            TypeInner::Vector { size, .. } | TypeInner::Matrix { columns: size, .. } => lanes(*size) as u32,
            _ => 0,
        };
        let mut out = vec![];
        for (cond, p) in self.stores(fun, base)? {
            match &at {
                Err(k) if matches!(self.inner(t), TypeInner::Struct { .. }) => out.push((cond, format!("{p}.{}", self.strukt(t)?.1[*k as usize]))),
                Err(k) => out.push((cond, format!("{p}[{k}]"))),
                Ok(i) => out.extend((0..n).map(|k| ([&cond[..], &[format!("{i} == {k}")]].concat(), format!("{p}[{k}]")))),
            }
        }
        Ok(out)
    }

    fn place(&mut self, fun: &Fun<'a>, h: H) -> R<Place> {
        Ok(match &fun.f.expressions[h] {
            Ex::LocalVariable(l) => Place::Local(fun.locals[l].clone()),
            Ex::GlobalVariable(g) => match self.uniforms.get(g) {
                Some(n) => Place::Uniform { name: n.clone(), at: 0, index: vec![] },
                None => return no("such a variable"),
            },
            Ex::AccessIndex { base, index } => {
                let t = self.pointee(fun, *base).ok_or("internal error: a place without a type")?;
                match self.place(fun, *base)? {
                    Place::Local(p) => Place::Local(match self.inner(t) {
                        TypeInner::Struct { .. } => format!("{p}.{}", self.strukt(t)?.1[*index as usize]),
                        TypeInner::Vector { .. } => format!("{p}.{}", ["x", "y", "z", "w"][*index as usize]),
                        _ => format!("{p}[{index}]"),
                    }),
                    Place::Uniform { name, at, index: i } => {
                        let step = match self.inner(t) {
                            TypeInner::Struct { members, .. } => members[*index as usize].offset,
                            TypeInner::Array { stride, .. } => stride * index,
                            TypeInner::Matrix { rows, .. } => column(*rows) * index,
                            _ => 4 * index,
                        };
                        Place::Uniform { name, at: at + step, index: i }
                    }
                    p => return Err(format!("internal error: a lane of {}", matches!(p, Place::Lane(..)))),
                }
            }
            Ex::Access { base, index } => {
                let i = self.expr(fun, *index)?;
                let t = self.pointee(fun, *base).ok_or("internal error: a place without a type")?;
                match (self.place(fun, *base)?, self.inner(t)) {
                    (p, TypeInner::Vector { .. }) => Place::Lane(Box::new(p), t, i),
                    (Place::Local(p), _) => Place::Local(format!("{p}[{i}]")),
                    (Place::Uniform { name, at, index: mut all }, inner) => {
                        let stride = match inner {
                            TypeInner::Array { stride, .. } => *stride,
                            TypeInner::Matrix { rows, .. } => column(*rows),
                            _ => return Err("internal error: an index into a struct".into()),
                        };
                        if stride % 16 != 0 {
                            return no("a column of a mat2 of a uniform by an index");
                        }
                        all.push(if stride == 16 { i } else { format!("{i} * {}", stride / 16) });
                        Place::Uniform { name, at, index: all }
                    }
                    _ => return Err("internal error: an index into a lane".into()),
                }
            }
            x => return Err(format!("internal error: {x:?} is not a place")),
        })
    }

    /// The value of type `t` at `at` bytes into a uniform.
    fn read(&mut self, name: &str, at: u32, index: &[String], t: Handle<Type>) -> R<String> {
        let reg = |at: u32| {
            let i: String = index.iter().map(|i| format!("{i} + ")).collect();
            format!("{name}[{i}{}]", at / 16)
        };
        // n floats, all in one register: WGSL aligns a vector so
        let vec = |at: u32, n: usize| {
            let k = (at % 16 / 4) as usize;
            let r = reg(at);
            if n == 4 { r } else { format!("{r}.{}", &"xyzw"[k..k + n]) }
        };
        let float = |s: &naga::Scalar| {
            if s.kind == ScalarKind::Float { Ok(()) } else { no("integers or bools in uniforms: its registers are floats (use float)") }
        };
        Ok(match self.inner(t) {
            TypeInner::Scalar(s) => {
                float(s)?;
                vec(at, 1)
            }
            TypeInner::Vector { size, scalar } => {
                float(scalar)?;
                vec(at, lanes(*size))
            }
            TypeInner::Matrix { columns, rows, .. } => {
                let cols: Vec<_> = (0..lanes(*columns)).map(|c| vec(at + c as u32 * column(*rows), lanes(*rows))).collect();
                format!("{}({})", self.ty(t)?, cols.join(", "))
            }
            TypeInner::Struct { members, .. } => {
                let parts = members.iter().map(|x| self.read(name, at + x.offset, index, x.ty)).collect::<R<Vec<_>>>()?;
                self.compose(t, &parts)?
            }
            TypeInner::Array { base, size: naga::ArraySize::Constant(n), stride } => {
                let parts = (0..n.get()).map(|k| self.read(name, at + k * stride, index, *base)).collect::<R<Vec<_>>>()?;
                self.compose(t, &parts)?
            }
            _ => return no("such a uniform"),
        })
    }

    fn load(&mut self, fun: &Fun<'a>, p: Place, pointer: H) -> R<String> {
        Ok(match p {
            Place::Local(p) => p,
            Place::Uniform { name, at, index } => match fun.info[pointer].ty.inner_with(&self.m.types) {
                TypeInner::Pointer { base, .. } => self.read(&name, at, &index, *base)?,
                TypeInner::ValuePointer { size: None, scalar, .. } if scalar.kind == ScalarKind::Float => {
                    let i: String = index.iter().map(|i| format!("{i} + ")).collect();
                    format!("{name}[{i}{}].{}", at / 16, ["x", "y", "z", "w"][(at % 16 / 4) as usize])
                }
                TypeInner::ValuePointer { size: Some(n), .. } => {
                    let i: String = index.iter().map(|i| format!("{i} + ")).collect();
                    let k = (at % 16 / 4) as usize;
                    format!("{name}[{i}{}].{}", at / 16, &"xyzw"[k..k + lanes(*n)])
                }
                _ => return no("integers or bools in uniforms: its registers are floats (use float)"),
            },
            Place::Lane(p, t, i) => {
                let v = match *p {
                    Place::Uniform { name, at, index } => self.read(&name, at, &index, t)?,
                    Place::Local(p) => p,
                    Place::Lane(..) => return Err("internal error: a lane of a lane".into()),
                };
                format!("{v}[{i}]")
            }
        })
    }

    fn expr(&mut self, fun: &Fun<'a>, h: H) -> R<String> {
        if let Some(n) = fun.named.get(&h) {
            return Ok(n.clone());
        }
        let types = &self.m.types;
        let inner = |h: H| fun.info[h].ty.inner_with(types);
        Ok(match &fun.f.expressions[h] {
            Ex::Literal(l) => self.literal(*l)?,
            Ex::Constant(c) => self.constant(*c)?,
            Ex::ZeroValue(t) => self.zero(*t)?,
            Ex::FunctionArgument(k) => fun.args[*k as usize].clone(),
            Ex::Compose { ty, components } => {
                let parts = components.iter().map(|c| self.expr(fun, *c)).collect::<R<Vec<_>>>()?;
                self.compose(*ty, &parts)?
            }
            Ex::Splat { size, value } => splat(&self.expr(fun, *value)?, lanes(*size)),
            Ex::Swizzle { size, vector, pattern } => {
                let v = self.expr(fun, *vector)?;
                let lanes: String = pattern[..lanes(*size)].iter().map(|c| ['x', 'y', 'z', 'w'][*c as usize]).collect();
                format!("{v}.{lanes}")
            }
            Ex::Load { pointer } => {
                let p = self.place(fun, *pointer)?;
                self.load(fun, p, *pointer)?
            }
            Ex::AccessIndex { base, index } => {
                let v = self.expr(fun, *base)?;
                match (&fun.info[*base].ty, inner(*base)) {
                    (naga::proc::TypeResolution::Handle(t), TypeInner::Struct { .. }) => format!("{v}.{}", self.strukt(*t)?.1[*index as usize]),
                    (_, TypeInner::Vector { .. }) => format!("{v}.{}", ["x", "y", "z", "w"][*index as usize]),
                    _ => format!("{v}[{index}]"),
                }
            }
            Ex::Access { base, index } => format!("{}[{}]", self.expr(fun, *base)?, self.expr(fun, *index)?),
            Ex::Unary { op, expr } => {
                let v = self.expr(fun, *expr)?;
                match op {
                    naga::UnaryOperator::Negate => format!("(-{v})"),
                    naga::UnaryOperator::LogicalNot => format!("(!{v})"),
                    naga::UnaryOperator::BitwiseNot => return no("operators on bits"),
                }
            }
            Ex::Binary { op, left, right } => {
                use naga::BinaryOperator as B;
                let (l, r) = (self.expr(fun, *left)?, self.expr(fun, *right)?);
                let is_bool = inner(*left).scalar_kind() == Some(ScalarKind::Bool);
                let matrix = |h: H| matches!(inner(h), TypeInner::Matrix { .. });
                let number = |h: H| matches!(inner(h), TypeInner::Scalar(_));
                let o = match op {
                    B::Multiply if (matrix(*left) || matrix(*right)) && !number(*left) && !number(*right) => return Ok(format!("mul({r}, {l})")),
                    B::Add => "+",
                    B::Subtract => "-",
                    B::Multiply => "*",
                    B::Divide => "/",
                    B::Modulo => "%",
                    B::Equal => "==",
                    B::NotEqual => "!=",
                    B::Less => "<",
                    B::LessEqual => "<=",
                    B::Greater => ">",
                    B::GreaterEqual => ">=",
                    B::LogicalAnd => "&&",
                    B::LogicalOr => "||",
                    B::And if is_bool => "&&",
                    B::InclusiveOr if is_bool => "||",
                    B::ExclusiveOr if is_bool => "!=",
                    _ => return no("operators on bits (& | ^ << >>)"),
                };
                format!("({l} {o} {r})")
            }
            Ex::Select { condition, accept, reject } => format!("({} ? {} : {})", self.expr(fun, *condition)?, self.expr(fun, *accept)?, self.expr(fun, *reject)?),
            Ex::Derivative { axis, expr, .. } => {
                let f = match axis {
                    naga::DerivativeAxis::X => "ddx",
                    naga::DerivativeAxis::Y => "ddy",
                    naga::DerivativeAxis::Width => "fwidth",
                };
                format!("{f}({})", self.expr(fun, *expr)?)
            }
            Ex::Relational { fun: f, argument } => {
                let v = self.expr(fun, *argument)?;
                match f {
                    naga::RelationalFunction::All => format!("all({v})"),
                    naga::RelationalFunction::Any => format!("any({v})"),
                    _ => return no("such a test of a number"),
                }
            }
            Ex::Math { fun: f, arg, arg1, arg2, .. } => {
                let mut a = vec![self.expr(fun, *arg)?];
                for x in [arg1, arg2].into_iter().flatten() {
                    a.push(self.expr(fun, *x)?);
                }
                math(*f, &a)?
            }
            Ex::Bitcast { .. } => return no("bitcasts"),
            Ex::As { expr, target } => {
                let v = self.expr(fun, *expr)?;
                let n = match inner(*expr) {
                    TypeInner::Vector { size, .. } => lanes(*size),
                    TypeInner::Matrix { .. } => return Ok(v),
                    _ => 1,
                };
                format!("{}({v})", vec_ty(scalar(*target)?, n))
            }
            Ex::ImageSample { image, sampler, gather, coordinate, array_index, offset, level, depth_ref, .. } => {
                if gather.is_some() || offset.is_some() || array_index.is_some() || depth_ref.is_some() {
                    return no("gather, offsets, or comparisons in textures");
                }
                let (Some(t), Some(smp)) = (self.resource(fun, *image), self.resource(fun, *sampler)) else {
                    return Err("internal error: which texture?".into());
                };
                let dim = self.dim(t)?;
                let n = match self.samplers.get(&t) {
                    Some((s, _)) if *s != smp => {
                        let t = self.m.global_variables[t].name.clone().unwrap_or_default();
                        return no(&format!("texture with two samplers (`{t}`): a texture and its sampler are one there; bind the texture twice"));
                    }
                    Some((_, n)) => n.clone(),
                    None => {
                        let n = fresh(self.m.global_variables[t].name.as_deref().unwrap_or("tex"), &[&self.names, &fun.names]);
                        self.names.insert(n.clone());
                        self.samplers.insert(t, (smp, n.clone()));
                        n
                    }
                };
                let f = ["tex2D", "tex3D", "texCUBE"][dim];
                let uv = self.expr(fun, *coordinate)?;
                let four = |l: &str| if dim == 0 { format!("float4({uv}, 0.0, {l})") } else { format!("float4({uv}, {l})") };
                match level {
                    naga::SampleLevel::Auto if self.stage == ShaderStage::Fragment => format!("{f}({n}, {uv})"),
                    naga::SampleLevel::Auto | naga::SampleLevel::Zero => format!("{f}lod({n}, {})", four("0.0")),
                    naga::SampleLevel::Exact(l) => {
                        let l = self.expr(fun, *l)?;
                        format!("{f}lod({n}, {})", four(&l))
                    }
                    naga::SampleLevel::Bias(l) => {
                        let l = self.expr(fun, *l)?;
                        format!("{f}bias({n}, {})", four(&l))
                    }
                    naga::SampleLevel::Gradient { x, y } => format!("{f}grad({n}, {uv}, {}, {})", self.expr(fun, *x)?, self.expr(fun, *y)?),
                }
            }
            Ex::ImageLoad { .. } | Ex::ImageQuery { .. } => return no("load or size of a texture (sample it, and give the size in a uniform)"),
            Ex::ArrayLength(_) => return no("lengths of buffers"),
            Ex::AtomicResult { .. } => return no("atomics"),
            x => {
                let x = format!("{x:?}");
                return no(&format!("such an operation ({})", x.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("")));
            }
        })
    }
}

fn scalar(s: naga::Scalar) -> R<&'static str> {
    Ok(match s.kind {
        _ if s.width == 8 => return no("64-bit integers"),
        ScalarKind::Float => "float",
        ScalarKind::Sint | ScalarKind::Uint => "int",
        ScalarKind::Bool => "bool",
        _ => return Err("internal error: an abstract number".into()),
    })
}
fn vec_ty(s: &str, n: usize) -> String {
    if n == 1 { s.into() } else { format!("{s}{n}") }
}
fn splat(v: &str, n: usize) -> String {
    format!("({v}).{}", &"xxxx"[..n])
}
/// The bytes from one column of a matrix to the next: a vec3 takes 16.
fn column(rows: VectorSize) -> u32 {
    if rows == VectorSize::Bi { 8 } else { 16 }
}

fn math(f: MathFunction, a: &[String]) -> R<String> {
    use MathFunction as M;
    let name = match f {
        M::Abs => "abs",
        M::Min => "min",
        M::Max => "max",
        M::Clamp => "clamp",
        M::Saturate => "saturate",
        M::Cos => "cos",
        M::Cosh => "cosh",
        M::Sin => "sin",
        M::Sinh => "sinh",
        M::Tan => "tan",
        M::Tanh => "tanh",
        M::Acos => "acos",
        M::Asin => "asin",
        M::Atan => "atan",
        M::Atan2 => "atan2",
        M::Radians => "radians",
        M::Degrees => "degrees",
        M::Ceil => "ceil",
        M::Floor => "floor",
        M::Round => "round",
        M::Fract => "frac",
        M::Trunc => "trunc",
        M::Exp => "exp",
        M::Exp2 => "exp2",
        M::Log => "log",
        M::Log2 => "log2",
        M::Pow => "pow",
        M::Dot => "dot",
        M::Cross => "cross",
        M::Distance => "distance",
        M::Length => "length",
        M::Normalize => "normalize",
        M::FaceForward => "faceforward",
        M::Reflect => "reflect",
        M::Refract => "refract",
        M::Sign => "sign",
        M::Mix => "lerp",
        M::Step => "step",
        M::SmoothStep => "smoothstep",
        M::Sqrt => "sqrt",
        M::InverseSqrt => "rsqrt",
        M::Transpose => "transpose",
        M::Determinant => "determinant",
        M::Fma => return Ok(format!("({} * {} + {})", a[0], a[1], a[2])),
        M::Asinh => return Ok(format!("log({0} + sqrt({0} * {0} + 1.0))", a[0])),
        M::Acosh => return Ok(format!("log({0} + sqrt({0} * {0} - 1.0))", a[0])),
        M::Atanh => return Ok(format!("(0.5 * log((1.0 + {0}) / (1.0 - {0})))", a[0])),
        _ => {
            let n = format!("{f:?}");
            return no(&format!("operators on bits, nor packing of numbers ({n})"));
        }
    };
    Ok(format!("{name}({})", a.join(", ")))
}

/// How often the statements and expressions of `f` use `v`.
fn count_uses(f: &Function, v: H, n: &mut usize) {
    for (_, x) in f.expressions.iter() {
        let mut one = |h: &H| *n += (*h == v) as usize;
        match x {
            Ex::Compose { components, .. } => components.iter().for_each(one),
            Ex::Access { base, index } => [base, index].into_iter().for_each(one),
            Ex::AccessIndex { base, .. } => one(base),
            Ex::Splat { value, .. } => one(value),
            Ex::Swizzle { vector, .. } => one(vector),
            Ex::Load { pointer } => one(pointer),
            Ex::Unary { expr, .. } | Ex::Derivative { expr, .. } | Ex::As { expr, .. } | Ex::Bitcast { expr, .. } => one(expr),
            Ex::Binary { left, right, .. } => [left, right].into_iter().for_each(one),
            Ex::Select { condition, accept, reject } => [condition, accept, reject].into_iter().for_each(one),
            Ex::Relational { argument, .. } => one(argument),
            Ex::Math { arg, arg1, arg2, arg3, .. } => [Some(arg), arg1.as_ref(), arg2.as_ref(), arg3.as_ref()].into_iter().flatten().for_each(one),
            Ex::ImageSample { coordinate, .. } => one(coordinate),
            _ => {}
        }
    }
    fn block(b: &naga::Block, v: H, n: &mut usize) {
        for s in b.iter() {
            match s {
                Statement::Block(b) => block(b, v, n),
                Statement::If { accept, reject, .. } => {
                    block(accept, v, n);
                    block(reject, v, n);
                }
                Statement::Loop { body, continuing, .. } => {
                    block(body, v, n);
                    block(continuing, v, n);
                }
                Statement::Store { value, .. } => *n += (*value == v) as usize,
                Statement::Return { value: Some(x) } => *n += (*x == v) as usize,
                Statement::Call { arguments, .. } => *n += arguments.iter().filter(|a| **a == v).count(),
                _ => {}
            }
        }
    }
    block(&f.body, v, n);
}
