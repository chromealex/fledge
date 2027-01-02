//! Entry points, and MSL and WGSL from the checked, lowered program.
use super::lower::{BUILTINS_IN, STAGES};
use super::*;
use crate::diag::{Diag, Span};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Vertex,
    Fragment,
    Compute,
    /// a mesh shader: a workgroup writes vertices and triangles
    Mesh,
}
#[derive(Clone, PartialEq, Debug)]
pub enum PKind {
    Builtin(String),
    Location(u32),
    /// a struct of locations and builtins: the input of a fragment shader
    StageIn,
    Uniform,
    Storage,
    Texture,
    /// `[texture2d; N]`: a table of N textures (EXPERIMENTAL)
    Table(u32),
    Image,
    Sampler,
    /// `@workgroup(n) name: [T]`: n items shared by the invocations of a workgroup
    Workgroup(u32),
    /// `@uniform(n)`: a uniform buffer of n items
    UniformArr(u32),
    /// an acceleration structure of ray tracing (a buffer in Metal)
    Accel,
    /// draws that a compute shader encodes (a buffer in Metal, the only target that has them)
    Draws,
    /// `@vertices(n) name: [V]` and `@triangles(n) name: [uvec3]`: the outputs of a mesh shader, at most n
    MeshVerts(u32),
    MeshTris(u32),
}
#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub g: G,
    pub kind: PKind,
    /// for resources: the binding in WGSL, SPIR-V and HLSL (all resources counted), and the index in Metal
    /// (buffers, textures and samplers counted apart). A table of textures is in group 1 of WGSL, counted apart
    pub binding: u32,
    pub metal: u32,
    /// the number that `@slot(n)` gives in every target
    pub slot: Option<u32>,
    /// format of an image2d: `@format(...)`, rgba32float without one
    pub fmt: String,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub func: usize,
    pub stage: Stage,
    pub wg: [u32; 3],
    pub params: Vec<Param>,
}

/// Attribute of the name at `on`.
fn attrs_on<'a>(p: &'a Prog, on: Span) -> impl Iterator<Item = &'a Attr> {
    p.attrs.iter().filter(move |a| a.on == on)
}
/// `@location(n)` or `@builtin(name)` of a field or parameter.
pub fn io_attr(p: &Prog, on: Span) -> Option<PKind> {
    attrs_on(p, on).find_map(|a| match (a.name.as_str(), a.args.first()) {
        ("location", Some(n)) => n.parse().ok().map(PKind::Location),
        ("builtin", Some(n)) => Some(PKind::Builtin(n.clone())),
        _ => None,
    })
}

/// The entry points of `p`, or an error for each that is wrong. Also checks every attribute.
/// `lowered`: after lower.rs, which writes u32 as long.
pub fn entries(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool) -> Vec<Result<Entry, Diag>> {
    let mut out = vec![];
    let e15 = |sp: Span, m: String| Err(Diag::new("FDG0015", sp, m));
    // what each attribute stands before
    let mut fields = HashSet::new();
    for s in &p.structs {
        for f in &s.fields {
            fields.insert((f.1.s, f.1.e));
        }
    }
    let mut entry_params = HashSet::new();
    for f in p.funcs.iter().filter(|f| p.attrs.iter().any(|a| a.on == f.sp && STAGES.contains(&a.name.as_str()))) {
        for x in &f.params {
            entry_params.insert((x.1.s, x.1.e));
        }
    }
    for a in &p.attrs {
        let ok = match a.name.as_str() {
            "vertex" | "fragment" => a.args.is_empty() && p.funcs.iter().any(|f| f.sp == a.on),
            "compute" | "mesh" => p.funcs.iter().any(|f| f.sp == a.on),
            "vertices" | "triangles" => entry_params.contains(&(a.on.s, a.on.e)) && a.args.len() == 1,
            "location" | "builtin" => a.args.len() == 1 && (fields.contains(&(a.on.s, a.on.e)) || entry_params.contains(&(a.on.s, a.on.e))),
            FIXED => true,    // layout.rs checks it
            "export" => true, // src/export.rs checks it
            "c" => a.args.is_empty() && (p.structs.iter().any(|s| s.sp == a.on) || p.gstructs.iter().any(|s| s.1.sp == a.on)),
            "workgroup" | "uniform" | "slot" => entry_params.contains(&(a.on.s, a.on.e)),
            "format" => entry_params.contains(&(a.on.s, a.on.e)) && a.args.len() == 1 && lower::FORMATS.iter().any(|f| f.0 == a.args[0]),
            _ => false,
        };
        if !ok {
            let m = match a.name.as_str() {
                "vertex" | "fragment" | "compute" | "mesh" => format!("@{} stands before a function: @{} fn name(...)", a.name, a.name),
                "export" => "@export stands before a function: @export fn name(...), or @export(name) fn name(...)".to_string(),
                "vertices" | "triangles" => format!("@{}(n) stands before an output array of a mesh shader: @vertices(64) verts: [VOut], @triangles(124) tris: [uvec3]", a.name),
                "location" | "builtin" => format!("@{}(...) stands before a field of a struct or a parameter of an entry point", a.name),
                "c" => "@c stands before a struct, without arguments: @c struct Name { ... }".into(),
                "workgroup" => "@workgroup(n) stands before an array parameter of a compute shader: @workgroup(256) tile: [float]".into(),
                "uniform" => UNIFORM_USE.into(),
                "slot" => SLOT_USE.into(),
                "format" => format!("@format(f) stands before an image2d parameter of an entry point; f is one of {}", lower::FORMATS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")),
                n => format!("there is no attribute @{n}; there are @vertex, @fragment, @compute(x, y, z), @mesh(x, y, z), @location(n), @builtin(name), @workgroup(n), @uniform(n), @slot(n), @format(f), @vertices(n), @triangles(n), @export and @c"),
            };
            out.push(Err(Diag::new("FDG0015", a.sp, m)));
        }
    }
    for (fi, f) in p.funcs.iter().enumerate() {
        let Some(sa) = attrs_on(p, f.sp).find(|a| STAGES.contains(&a.name.as_str())) else { continue };
        let stage = match sa.name.as_str() {
            "vertex" => Stage::Vertex,
            "fragment" => Stage::Fragment,
            "mesh" => Stage::Mesh,
            _ => Stage::Compute,
        };
        let mut wg = [1, 1, 1];
        if matches!(stage, Stage::Compute | Stage::Mesh) {
            let n: Vec<Option<u32>> = sa.args.iter().map(|x| x.parse().ok().filter(|n| *n > 0)).collect();
            if n.is_empty() || n.len() > 3 || n.iter().any(|x| x.is_none()) {
                let d = Diag::new("FDG0015", sa.sp, format!("@{0} needs the workgroup size: @{0}(64), or @{0}(8, 8) for 2D", sa.name));
                out.push(Err(if sa.args.is_empty() { d.fix(sa.sp.e, sa.sp.e, "(64)") } else { d }));
                continue;
            }
            for (i, x) in n.iter().enumerate() {
                wg[i] = x.unwrap();
            }
            // naga takes no more, and no GPU does
            if let Some(n) = wg.iter().find(|n| **n > 16384) {
                out.push(Err(Diag::new("FDG0015", sa.sp, format!("a workgroup of {n}: it is the group of invocations that share @workgroup memory, at most 16384 in each direction, and most GPUs take 128 to 1024 in all; how many groups run is up to the dispatch"))));
                continue;
            }
        }
        let st = match stage {
            Stage::Vertex => "vertex",
            Stage::Fragment => "fragment",
            Stage::Compute => "compute",
            Stage::Mesh => "mesh",
        };
        let mut params = vec![];
        let (mut binding, mut bufs, mut texs, mut smps, mut tables) = (0, 0, 0, 0, 0);
        let mut bad = None;
        for (k, (name, sp, t)) in f.params.iter().enumerate() {
            let g = lower::g_in(t, structs, lowered);
            let g = if lowered { known(p, &f.locals[k], g) } else { g };
            let g = layout::fixed(p, *sp, g);
            let shared = attrs_on(p, *sp).find(|a| a.name == "workgroup");
            let fmt = attrs_on(p, *sp).find(|a| a.name == "format").and_then(|a| a.args.first().cloned());
            if fmt.is_some() && g != G::Img {
                let a = attrs_on(p, *sp).find(|a| a.name == "format").unwrap();
                bad = Some(e15(a.sp, "@format(f) stands before an image2d parameter".into()));
                break;
            }
            let fmt = fmt.unwrap_or_else(|| "rgba32float".into());
            let mesh_out = attrs_on(p, *sp).find(|a| a.name == "vertices" || a.name == "triangles");
            let kind = match io_attr(p, *sp) {
                _ if mesh_out.is_some() => {
                    let a = mesh_out.unwrap();
                    let n = a.args.first().and_then(|x| x.parse::<u32>().ok()).filter(|n| (1..=256).contains(n));
                    let verts = a.name == "vertices";
                    let ok = match &g {
                        G::Buf(t) if verts => matches!(&**t, G::St(s) if structs[s].iter().enumerate().all(|(k, _)| has_io(p, s, k)) && (0..structs[s].len()).any(|k| is_position(p, s, k))),
                        G::Buf(t) => **t == G::V(S::U, 3),
                        _ => false,
                    };
                    match n {
                        Some(n) if ok && stage == Stage::Mesh => {
                            if verts {
                                PKind::MeshVerts(n)
                            } else {
                                PKind::MeshTris(n)
                            }
                        }
                        _ => {
                            bad = Some(e15(a.sp, "a mesh shader (@mesh) writes @vertices(n) verts: [V], V a struct with @builtin(position) pos: vec4 and @location fields, and @triangles(n) tris: [uvec3]; n from 1 to 256".into()));
                            break;
                        }
                    }
                }
                _ if attrs_on(p, *sp).any(|a| a.name == "uniform") => {
                    let a = attrs_on(p, *sp).find(|a| a.name == "uniform").unwrap();
                    match (uniform_len(a), &g) {
                        (Some(n), G::Buf(el)) if io_attr(p, *sp).is_none() && shared.is_none() => {
                            // std140 and WGSL: the items of an array in a uniform buffer start at multiples of 16
                            let nested = if layout::lengths(el, structs).is_empty() { layout::size_align(el, structs) } else { Err("an array of arrays cannot be in a GPU buffer; make it one array and compute the index, as i*W+j".into()) };
                            match nested {
                                Err(m) => bad = Some(Err(Diag::new("FDG0014", *sp, format!("`{name}`: {m}")))),
                                // a struct gets its own message, with the padding to add (layout::check)
                                Ok((size, _)) if size % 16 != 0 && !matches!(**el, G::St(_)) => bad = Some(Err(Diag::new("FDG0014", *sp, format!("an item of @uniform(n) is a multiple of 16 bytes, but a {} is {size}; use [vec4] and take the lanes apart, or drop @uniform({n}) for a storage buffer", el.name())))),
                                Ok((size, _)) if size as u64 * n as u64 > 65536 => bad = Some(Err(Diag::new("FDG0014", a.sp, format!("`{name}` is {} bytes, but a uniform buffer holds at most 65536; drop @uniform({n}) for a storage buffer", size as u64 * n as u64)))),
                                _ => {}
                            }
                            if bad.is_some() {
                                break;
                            }
                            PKind::UniformArr(n)
                        }
                        _ => {
                            bad = Some(e15(a.sp, UNIFORM_USE.into()));
                            break;
                        }
                    }
                }
                _ if shared.is_some() => {
                    let a = shared.unwrap();
                    let n = a.args.first().and_then(|x| x.parse::<u32>().ok()).filter(|n| (1..=65536).contains(n));
                    match (n, &g) {
                        (Some(n), G::Buf(t)) if stage == Stage::Compute => {
                            if let Some((at, f)) = cpu_field(p, structs, t, 0) {
                                bad = Some(e15(at, format!("a GPU has no type for the field {f}, and it is in the workgroup array `{name}`")));
                                break;
                            }
                            PKind::Workgroup(n)
                        }
                        _ => {
                            bad = Some(e15(a.sp, "@workgroup(n) stands before an array parameter of a compute shader, n a number: @workgroup(256) tile: [float]".into()));
                            break;
                        }
                    }
                }
                Some(PKind::Builtin(b)) => {
                    let Some(&(_, at)) = BUILTINS_IN.iter().find(|x| x.0 == b) else {
                        let d = Diag::new("FDG0015", *sp, format!("there is no builtin `{b}` for an input; there are {}", BUILTINS_IN.iter().filter(|x| x.1 == st).map(|x| x.0).collect::<Vec<_>>().join(", ")));
                        // names of other shader languages
                        let right = match b.as_str() {
                            "global_id" | "thread_id" | "thread_position_in_grid" | "SV_DispatchThreadID" | "gl_GlobalInvocationID" => "global_invocation_id",
                            "local_id" | "thread_position_in_threadgroup" | "SV_GroupThreadID" | "gl_LocalInvocationID" => "local_invocation_id",
                            "group_id" | "threadgroup_position_in_grid" | "SV_GroupID" | "gl_WorkGroupID" => "workgroup_id",
                            "vertex_id" | "SV_VertexID" | "gl_VertexID" | "gl_VertexIndex" => "vertex_index",
                            "instance_id" | "SV_InstanceID" | "gl_InstanceID" | "gl_InstanceIndex" => "instance_index",
                            "frag_coord" | "FragCoord" | "gl_FragCoord" | "SV_Position" => "position",
                            _ => "",
                        };
                        let a = p.attrs.iter().find(|a| a.on == *sp && a.name == "builtin").map_or(*sp, |a| a.sp);
                        bad = Some(Err(if right.is_empty() { d } else { d.fix(a.s, a.e, format!("@builtin({right})")) }));
                        break;
                    };
                    // a mesh shader runs in workgroups, as a compute shader
                    if at != st && !(st == "mesh" && at == "compute" && !b.starts_with("subgroup")) {
                        bad = Some(e15(*sp, format!("`{b}` is an input of a {at} shader, not of a {st} shader")));
                        break;
                    }
                    let want: &[G] = match b.as_str() {
                        "position" => &[G::V(S::F, 4)],
                        "front_facing" => &[B1],
                        "vertex_index" | "instance_index" | "local_invocation_index" | "subgroup_invocation_id" | "subgroup_size" => &[I1, U1],
                        _ => &[G::V(S::U, 3), G::V(S::I, 3)],
                    };
                    if !want.contains(&g) {
                        bad = Some(e15(*sp, format!("builtin `{b}` is a {}", want.iter().map(|g| g.name()).collect::<Vec<_>>().join(" or "))));
                        break;
                    }
                    PKind::Builtin(b)
                }
                Some(PKind::Location(n)) => {
                    if matches!(stage, Stage::Compute | Stage::Mesh) || !matches!(g, G::V(S::F | S::I | S::U, _)) {
                        bad = Some(e15(*sp, "@location is for numbers and vectors that a vertex or fragment shader gets".into()));
                        break;
                    }
                    PKind::Location(n)
                }
                _ => match &g {
                    G::Buf(_) => PKind::Storage,
                    G::Arr(_, n) if lower::is_table(t) => PKind::Table(*n),
                    g if g.is_tex() => PKind::Texture,
                    G::Img => PKind::Image,
                    G::Smp | G::SmpCmp => PKind::Sampler,
                    G::Accel => PKind::Accel,
                    G::Draws if stage != Stage::Compute => {
                        bad = Some(e15(*sp, "only a compute shader takes draw_commands".into()));
                        break;
                    }
                    G::Draws => PKind::Draws,
                    G::St(n) if structs[n].len() == structs[n].iter().enumerate().filter(|(k, _)| has_io(p, n, *k)).count() && !structs[n].is_empty() => {
                        if stage != Stage::Fragment {
                            bad = Some(e15(*sp, "a struct of @location fields is the input of a fragment shader; a vertex shader takes @location parameters".into()));
                            break;
                        }
                        PKind::StageIn
                    }
                    G::St(n) if structs[n].iter().enumerate().any(|(k, _)| has_io(p, n, k)) => {
                        bad = Some(e15(*sp, format!("give every field of `{n}` a @location or @builtin, or none of them for a uniform")));
                        break;
                    }
                    G::V(..) | G::M(_) | G::St(_) => PKind::Uniform,
                    _ => {
                        bad = Some(e15(*sp, format!("an entry point cannot take a {}", g.name())));
                        break;
                    }
                },
            };
            let (b, m) = match kind {
                PKind::Uniform | PKind::UniformArr(_) | PKind::Storage | PKind::Accel | PKind::Draws => {
                    bufs += 1;
                    (binding, bufs - 1)
                }
                // the registers of HLSL: the next table starts after the N textures of this one
                PKind::Table(n) => {
                    bufs += 1;
                    tables += n;
                    (tables - n, bufs - 1)
                }
                PKind::Texture | PKind::Image => {
                    texs += 1;
                    (binding, texs - 1)
                }
                PKind::Sampler => {
                    smps += 1;
                    (binding, smps - 1)
                }
                _ => (u32::MAX, u32::MAX),
            };
            if b != u32::MAX && !matches!(kind, PKind::Table(_)) {
                binding += 1;
            }
            let slot = attrs_on(p, *sp).find(|a| a.name == "slot");
            let n = slot.and_then(|a| a.args.first()).filter(|_| slot.unwrap().args.len() == 1).and_then(|x| x.parse::<u32>().ok()).filter(|n| *n < 256);
            if slot.is_some() && (n.is_none() || b == u32::MAX || matches!(kind, PKind::Table(_))) {
                bad = Some(e15(slot.unwrap().sp, SLOT_USE.into()));
                break;
            }
            let m = n.unwrap_or(m);
            // Metal and Direct3D count buffers, textures and samplers apart: in one of them a number is there once
            let class = |k: &PKind| match k {
                PKind::Texture | PKind::Image => 1,
                PKind::Sampler => 2,
                _ => 0,
            };
            if let Some(x) = params.iter().find(|x: &&Param| b != u32::MAX && x.metal == m && class(&x.kind) == class(&kind) && (n.is_some() || x.slot.is_some())) {
                bad = Some(e15(slot.map_or(*sp, |a| a.sp), format!("`{}` and `{name}` both have the number {m}; give each of them a @slot of its own", x.name)));
                break;
            }
            params.push(Param { name: name.clone(), g, kind, binding: b, metal: m, slot: n, fmt });
        }
        if let Some(b) = bad {
            out.push(b);
            continue;
        }
        let ret = f.ret.as_ref().map_or(G::Void, |t| lower::g_in(t, structs, lowered));
        let ret = if lowered { known(p, &f.ret_ty, ret) } else { ret };
        let outs = params.iter().filter(|x| matches!(x.kind, PKind::MeshVerts(_))).count() * 10 + params.iter().filter(|x| matches!(x.kind, PKind::MeshTris(_))).count();
        if stage == Stage::Mesh && outs != 11 {
            out.push(Err(Diag::new("FDG0015", f.sp, "a mesh shader has one @vertices(n) verts: [V] and one @triangles(n) tris: [uvec3] parameter")));
            continue;
        }
        let ret_ok = match (stage, &ret) {
            (Stage::Compute, G::Void) => Ok(()),
            (Stage::Mesh, G::Void) => Ok(()),
            (Stage::Mesh, _) => Err("a mesh shader returns nothing; it writes its @vertices and @triangles".to_string()),
            (Stage::Compute, _) => Err("a compute shader returns nothing; it writes to buffers or images".to_string()),
            (Stage::Vertex, G::V(S::F, 4)) => Ok(()),
            (Stage::Vertex, G::St(n)) if (0..structs[n].len()).all(|k| has_io(p, n, k)) && (0..structs[n].len()).any(|k| is_position(p, n, k)) => Ok(()),
            (Stage::Vertex, _) => Err("a vertex shader returns a vec4, the position, or a struct with a field @builtin(position) pos: vec4 and @location(n) fields".into()),
            (Stage::Fragment, G::V(S::F, 4) | G::Void) => Ok(()),
            (Stage::Fragment, G::St(n))
                if structs[n].iter().enumerate().all(|(k, f)| match field_io(p, n, k) {
                    Some(PKind::Location(_)) => true,
                    Some(PKind::Builtin(b)) => b == "frag_depth" && f.1 == F1,
                    _ => false,
                }) => Ok(()),
            (Stage::Fragment, _) => Err("a fragment shader returns a vec4, the color, or a struct of @location(n) fields, one per target, and maybe a @builtin(frag_depth) depth: float".into()),
        };
        if let Err(m) = ret_ok {
            out.push(Err(Diag::new("FDG0015", f.sp, m)));
            continue;
        }
        out.push(Ok(Entry { func: fi, stage, wg, params }));
    }
    out
}

/// The type `g`, read from a written type, with the structs that the checker found: after it each has a name of its own,
/// though two files may both write `Params`.
fn known(p: &Prog, t: &Ty, g: G) -> G {
    match (t, g) {
        (Ty::Struct(i), _) if !VEC_NAMES.contains(&p.structs[*i].name.as_str()) => G::St(p.structs[*i].name.clone()),
        (Ty::Arr(t), G::Buf(g)) => G::Buf(Box::new(known(p, t, *g))),
        (Ty::Arr(t), G::Arr(g, n)) => G::Arr(Box::new(known(p, t, *g)), n),
        (_, g) => g,
    }
}

const SLOT_USE: &str = "@slot(n) stands before a buffer, uniform, texture, image or sampler of an entry point and gives it the number n, below 256: @slot(8) frame: Frame";
const UNIFORM_USE: &str = "@uniform(n) stands before an array parameter of an entry point, n the number of items: @uniform(8) lights: [Light]";

/// The n of `@uniform(n)`.
pub fn uniform_len(a: &Attr) -> Option<u32> {
    a.args.first().filter(|_| a.args.len() == 1).and_then(|x| x.parse::<u32>().ok()).filter(|n| (1..=65536).contains(n))
}

fn field_span(p: &Prog, s: &str, k: usize) -> Option<Span> {
    // with two structs of a name (FDG0004) the first may have fewer fields
    p.structs.iter().find(|x| x.name == s).and_then(|x| x.fields.get(k)).map(|f| f.1)
}
fn field_io(p: &Prog, s: &str, k: usize) -> Option<PKind> {
    field_span(p, s, k).and_then(|sp| io_attr(p, sp))
}
fn has_io(p: &Prog, s: &str, k: usize) -> bool {
    field_io(p, s, k).is_some()
}
fn is_position(p: &Prog, s: &str, k: usize) -> bool {
    field_io(p, s, k) == Some(PKind::Builtin("position".into()))
}

/// Ray queries in MSL: the query type, its start, and its hits as the ray_hit of the prelude (kinds as in WGSL:
/// 0 none, 1 triangle, 2 generated, 3 a box of a candidate).
const MSL_RQ: &str = "typedef intersection_query<triangle_data, instancing> fledge_rq;

static void fledge_rq_init(thread fledge_rq& q, instance_acceleration_structure a, float3 o, float3 d, float tmin, float tmax, uint flags, uint mask) {
    intersection_params p;
    if (flags & 1u) p.force_opacity(forced_opacity::opaque);
    if (flags & 2u) p.force_opacity(forced_opacity::non_opaque);
    if (flags & 4u) p.accept_any_intersection(true);
    if (flags & 16u) p.set_triangle_cull_mode(triangle_cull_mode::back);
    if (flags & 32u) p.set_triangle_cull_mode(triangle_cull_mode::front);
    if (flags & 64u) p.set_opacity_cull_mode(opacity_cull_mode::opaque);
    if (flags & 128u) p.set_opacity_cull_mode(opacity_cull_mode::non_opaque);
    q.reset(ray(o, d, tmin, tmax), a, mask, p);
}

static ray_hit fledge_rq_committed(thread fledge_rq& q) {
    ray_hit h;
    intersection_type k = q.get_committed_intersection_type();
    h.kind = k == intersection_type::none ? 0u : k == intersection_type::triangle ? 1u : 2u;
    h.t = q.get_committed_distance();
    h.instance_custom_index = q.get_committed_user_instance_id();
    h.instance_index = q.get_committed_instance_id();
    h.geometry_index = q.get_committed_geometry_id();
    h.primitive_index = q.get_committed_primitive_id();
    h.barycentrics = q.get_committed_triangle_barycentric_coord();
    h.front_face = q.is_committed_triangle_front_facing();
    return h;
}

static ray_hit fledge_rq_candidate(thread fledge_rq& q) {
    ray_hit h;
    intersection_type k = q.get_candidate_intersection_type();
    h.kind = k == intersection_type::triangle ? 1u : k == intersection_type::bounding_box ? 3u : 0u;
    h.t = q.get_candidate_triangle_distance();
    h.instance_custom_index = q.get_candidate_user_instance_id();
    h.instance_index = q.get_candidate_instance_id();
    h.geometry_index = q.get_candidate_geometry_id();
    h.primitive_index = q.get_candidate_primitive_id();
    h.barycentrics = q.get_candidate_triangle_barycentric_coord();
    h.front_face = q.is_candidate_triangle_front_facing();
    return h;
}

";
/// A read at a buffer address in WGSL, which has none: naga_out::spirv finds this function in the SPIR-V by its two
/// constants and writes its real body.
pub const WGSL_ADDR: &str = "fn fledge_at_address(a: vec2<u32>, i: u32) -> u32 {\n    return (a.x ^ 1182033991u) + (a.y ^ 2773105427u) + i;\n}\n\n";
/// Ray queries in WGSL (naga's wgpu_ray_query, for SPIR-V and HLSL): the hit as the ray_hit of the prelude.
const WGSL_RQ: &str = "fn fledge_hit(h: RayIntersection) -> ray_hit {
    return ray_hit(h.kind, h.t, h.instance_custom_data, h.instance_index, h.geometry_index, h.primitive_index, h.barycentrics, h.front_face);
}

";

const MSL_WORDS: &[&str] = &[
    // functions of metal_stdlib that a program may define as its own (an overload would be ambiguous)
    "min3", "max3", "median3", "fmin3", "fmax3", "fmedian3", "fmin", "fmax", "rsqrt", "powr", "fdim", "rint", "copysign", "divide",
    "precise", "fast", "nextafter", "ilogb", "ldexp", "frexp", "modf", "fmod", "sincos", "sinpi", "cospi", "tanpi", "atanpi", "exp10", "log10",
    "absdiff", "addsat", "subsat", "hadd", "rhadd", "madhi", "madsat", "mulhi", "rotate", "popcount", "clz", "ctz", "extract_bits", "insert_bits",
    "reverse_bits", "as_type", "dfdx", "dfdy", "fwidth", "discard_fragment", "simd_sum", "isnan", "isinf", "isfinite", "signbit", "any", "all",
    "kernel", "vertex", "fragment", "device", "constant", "thread", "threadgroup", "texture", "sampler", "half", "float2", "float3", "float4", "int2", "int3", "int4", "uint", "uint2", "uint3",
    "uint4", "float4x4", "float3x3", "float2x2", "using", "namespace", "metal", "auto", "char", "short", "long", "double", "unsigned", "signed", "void", "static", "class", "public",
    "private", "template", "typename", "operator", "new", "delete", "this", "switch", "case", "default", "do", "goto", "union", "enum", "const", "volatile", "register", "extern", "inline",
    "virtual", "friend", "sizeof", "typedef", "true", "false", "and", "or", "not", "xor", "main", "uchar", "ushort", "size_t", "ptrdiff_t", "packed_float3", "access", "texture2d",
    // the rest of the words that a function cannot have as its name: C++, types, macros
    "acosh", "array", "asinh", "atanh", "double2", "double3", "double4", "filter", "move", "uniform", "r8unorm", "r8snorm", "rg8unorm", "rg8snorm", "rgba8unorm",
    "rgba8snorm", "r16unorm", "r16snorm", "rg16unorm", "rg16snorm", "rgba16unorm", "rgba16snorm",
    "CHAR_BIT", "CHAR_MAX", "CHAR_MIN", "FLT_DECIMAL_DIG", "FLT_DIG", "FLT_EPSILON", "FLT_MANT_DIG", "FLT_MAX", "FLT_MAX_10_EXP", "FLT_MAX_EXP", "FLT_MIN", "FLT_MIN_10_EXP",
    "FLT_MIN_EXP", "FLT_RADIX", "FP_ILOGB0", "FP_ILOGBNAN", "HALF_DECIMAL_DIG", "HALF_DIG", "HALF_EPSILON", "HALF_MANT_DIG", "HALF_MAX", "HALF_MAX_10_EXP", "HALF_MAX_EXP",
    "HALF_MIN", "HALF_MIN_10_EXP", "HALF_MIN_EXP", "HALF_RADIX", "HUGE_VALF", "HUGE_VALH", "INFINITY", "INT_MAX", "INT_MIN", "LONG_MAX", "LONG_MIN", "MAXFLOAT", "MAXHALF",
    "M_1_PI_F", "M_1_PI_H", "M_2_PI_F", "M_2_PI_H", "M_2_SQRTPI_F", "M_2_SQRTPI_H", "M_E_F", "M_E_H", "M_LN10_F", "M_LN10_H", "M_LN2_F", "M_LN2_H", "M_LOG10E_F",
    "M_LOG10E_H", "M_LOG2E_F", "M_LOG2E_H", "M_PI_2_F", "M_PI_2_H", "M_PI_4_F", "M_PI_4_H", "M_PI_F", "M_PI_H", "M_SQRT1_2_F", "M_SQRT1_2_H", "M_SQRT2_F", "M_SQRT2_H", "NAN",
    "SCHAR_MAX", "SCHAR_MIN", "SHRT_MAX", "SHRT_MIN", "UCHAR_MAX", "UINT_MAX", "ULONG_MAX", "USHRT_MAX", "alignas", "alignof", "and_eq", "asm", "atomic", "atomic_bool",
    "atomic_float", "atomic_int", "atomic_uint", "atomic_ulong", "bfloat", "bfloat2", "bfloat3", "bfloat4", "bitand", "bitor", "bool", "bool2", "bool3", "bool4", "catch",
    "char16_t", "char2", "char3", "char32_t", "char4", "coherent", "compl", "complex", "const_cast", "constexpr", "decltype", "dynamic_cast", "explicit", "export", "float", "float2x3",
    "float2x4", "float3x2", "float3x4", "float4x2", "float4x3", "half2", "half2x2", "half2x3", "half2x4", "half3", "half3x2", "half3x3", "half3x4", "half4", "half4x2",
    "half4x3", "half4x4", "imaginary", "int", "int16_t", "int32_t", "int64_t", "int8_t", "llong", "long2", "long3", "long4", "matrix", "mutable", "noexcept", "not_eq",
    "nullptr", "object_data", "or_eq", "packed_bfloat2", "packed_bfloat3", "packed_bfloat4", "packed_bool2", "packed_bool3", "packed_bool4", "packed_char2", "packed_char3",
    "packed_char4", "packed_float2", "packed_float4", "packed_half2", "packed_half3", "packed_half4", "packed_int2", "packed_int3", "packed_int4", "packed_long2",
    "packed_long3", "packed_long4", "packed_short2", "packed_short3", "packed_short4", "packed_uchar2", "packed_uchar3", "packed_uchar4", "packed_uint2", "packed_uint3",
    "packed_uint4", "packed_ushort2", "packed_ushort3", "packed_ushort4", "packed_vec", "protected", "quad", "ray_data", "reinterpret_cast", "short2", "simd_max", "simd_min", "simd_broadcast", "simd_prefix_exclusive_sum",
    "simd_prefix_inclusive_sum", "simd_shuffle", "short3", "short4",
    "static_assert", "static_cast", "thread_local", "threadgroup_imageblock", "throw", "try", "typeid", "uchar2", "uchar3", "uchar4", "uint16_t", "uint32_t", "uint64_t",
    "uint8_t", "ullong", "ulong2", "ulong3", "ulong4", "ushort2", "ushort3", "ushort4", "vec", "wchar_t", "xor_eq",
];
const WGSL_WORDS: &[&str] = &[
    "alias", "array", "atomic", "bitcast", "bool", "const", "continuing", "default", "diagnostic", "discard", "enable", "f16", "f32", "i32", "u32", "let", "loop", "mat2x2", "mat3x3",
    "mat4x4", "override", "ptr", "requires", "sampler", "struct", "switch", "texture_2d", "var", "i64", "u64", "vec2", "vec3", "vec4", "storage", "uniform", "workgroup", "private", "function",
    "read", "write", "read_write", "target", "filter", "sample", "texture", "image", "fn", "self", "type", "mod", "module", "case", "do", "enum", "static", "super", "this", "with",
    "yield", "async", "await", "export", "import", "new", "null", "typedef", "union", "using", "virtual", "where", "goto", "public", "macro", "handle", "layout", "in", "out",
    "inout", "main", "smooth", "flat", "precision", "highp", "lowp", "mediump", "auto", "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "const_cast",
    "sizeof", "extern", "inline", "register", "throw", "try", "catch", "final", "abstract", "as", "become", "box", "demote", "elif", "else_if", "from", "impl", "match", "mut",
    "nil", "noexcept", "readonly", "ref", "resource", "unless", "unsafe", "vertex", "fragment", "compute", "position", "location", "builtin", "group", "binding",
    // the functions of WGSL that the code calls by another name than that of Fledge: one of the program would hide them
    "inverseSqrt", "faceForward", "countOneBits", "countLeadingZeros", "countTrailingZeros", "reverseBits", "dpdxFine", "dpdyFine", "dpdxCoarse", "dpdyCoarse",
    "fwidthFine", "fwidthCoarse", "workgroupBarrier", "storageBarrier", "subgroupAdd", "subgroupInclusiveAdd", "subgroupExclusiveAdd", "subgroupMin", "subgroupMax",
    "subgroupShuffle", "subgroupBroadcast", "atomicLoad", "atomicStore", "atomicAdd", "atomicSub", "atomicMin", "atomicMax", "atomicAnd", "atomicOr", "atomicXor",
    "atomicExchange", "atomicCompareExchangeWeak", "textureDimensions", "textureGather", "textureLoad", "textureNumLayers", "textureSample", "textureSampleBias",
    "textureSampleCompareLevel", "textureSampleGrad", "textureSampleLevel", "textureStore", "rayQueryInitialize", "rayQueryProceed", "rayQueryConfirmIntersection",
    "rayQueryTerminate", "rayQueryGetCandidateIntersection", "rayQueryGetCommittedIntersection",
];
/// Words of HLSL, and functions of GLSL ES with extensions, that naga leaves as they are. They get a `u_` in front,
/// because naga takes a `_` at the end away.
const NAGA_WORDS: &[&str] = &["sampler1D", "sampler2D", "sampler3D", "samplerCUBE", "sampler1DShadow", "sampler2DShadow", "layout", "atomicLoad", "atomicStore", "countLeadingZeros", "countTrailingZeros"];
fn naga_word(n: &str) -> bool {
    NAGA_WORDS.contains(&n) || n.starts_with("subgroup")
}

struct E<'a> {
    p: &'a Prog,
    made: Vec<Made>,
    /// struct_map(p, true), made once
    structs: &'a HashMap<String, Vec<(String, G)>>,
    t: Target,
    out: String,
    tmp: usize,
    /// structs that live in buffers: their fields of three lanes are packed in Metal
    packed: HashSet<usize>,
    /// role of stage structs: true for the output of a fragment shader
    frag_out: HashSet<usize>,
    /// the functions that fragment shaders run, and whether the current one is among them
    frag: HashSet<usize>,
    auto: bool,
    /// constant tables by the number of the global: their names in the target
    consts: HashMap<usize, String>,
    /// resources of the entry being written: Fledge name to global name
    rename: HashMap<String, String>,
    /// Array parameter names in this function to the entry parameters they refer to.
    bindings: HashMap<String, usize>,
    instances: HashMap<buffers::Instance, String>,
    /// function names in the output
    fnames: HashMap<usize, String>,
    locals: Vec<Ty>,
    /// WGSL: names of the current function that some statement writes; a Fledge `let` of any other name that is
    /// no array becomes a WGSL `let`, a value without storage, which naga turns into fewer SPIR-V instructions
    written: HashSet<String>,
    ret: Ty,
    /// buffers and workgroup arrays of the entry being written that atomics use: their items are atomic
    atomic: HashSet<String>,
    /// MSL: write the helper of atomic_cas
    cas: bool,
    /// outputs of the mesh shader being written: name, and true for the vertices
    mesh: HashMap<String, bool>,
    /// the names of functions, structs and, in WGSL, of the module variables written so far
    globs: HashSet<String>,
    /// the tables of textures of the entry point being written, and the lengths of all that have their struct in MSL
    tables: HashMap<String, u32>,
    table_types: HashSet<u32>,
    /// MSL: the entry point being written is the copy `NAME_direct`, whose tables are bound as textures, not as an
    /// argument buffer: GPUs with argument buffers of tier 1 (Intel Macs, virtual GPUs) have only those
    direct: bool,
    /// WGSL: functions written into their one caller (`inlined`), the lines their calls put before the statement
    /// being written, and the names of the function being written, which those lines must not take
    inline: HashSet<usize>,
    hoist: Vec<String>,
    names: HashSet<String>,
    /// the variable in WGSL for the outputs of the mesh shader that is written
    mesh_out: String,
    /// in an expression of literals alone, whose floats are f32 (`literals`)
    single: bool,
    /// HLSL for Direct3D 11 and 12: all entry points of the file, for `not_taken`
    stages: Vec<Entry>,
}

/// `b`, or what is in it when it is one block alone, such as `unchecked { ... }`.
fn unwrapped(b: &[Stmt]) -> &[Stmt] {
    match b {
        [s] => always(s).map_or(b, unwrapped),
        _ => b,
    }
}

/// How many times the statements of `body` read the name `n`.
fn reads(body: &[Stmt], n: &str) -> usize {
    let mut k = 0;
    for s in body {
        lower::walk_stmt(s, &mut |x| k += matches!(&x.k, EK::Var(v, _) if v == n) as usize, &mut |_| {});
    }
    k
}

/// Whether a value of type `g` holds an array, in it or in a struct in it.
fn has_array(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> bool {
    match g {
        G::Arr(..) | G::Buf(_) => true,
        G::St(n) => structs.get(n).is_some_and(|fs| fs.iter().any(|f| has_array(&f.1, structs))),
        _ => false,
    }
}

/// Whether `e` indexes an array.
fn indexes(e: &Expr) -> bool {
    let mut y = false;
    lower::walk_expr(e, &mut |x| y |= matches!(x.k, EK::Index(..)));
    y
}

/// The attributes in Metal of a value between two stages: one that is no float is the same for the whole triangle.
fn user(n: u32, g: &G) -> String {
    format!("[[user(locn{n})]]{}", if matches!(g.kind(), Some(S::F | S::H)) { "" } else { " [[flat]]" })
}

/// The names of the parameters and locals of `f`, as written in WGSL or MSL.
fn names_in(f: &Func) -> HashSet<String> {
    let mut out: HashSet<String> = f.params.iter().map(|x| x.0.clone()).collect();
    fn go(b: &[Stmt], out: &mut HashSet<String>) {
        for s in b {
            match &s.k {
                SK::Let(n, ..) => {
                    out.insert(n.clone());
                }
                SK::For(n, _, _, _, body, _) => {
                    out.insert(n.clone());
                    go(body, out);
                }
                SK::If(_, a, b) => {
                    go(a, out);
                    go(b, out);
                }
                SK::While(_, b) | SK::Each(_, _, _, b, _) => go(b, out),
                _ => {}
            }
        }
    }
    go(&f.body, &mut out);
    out
}

/// The names that statements of `body` write, whole or in part (the root of every place assigned to).
fn written(body: &[Stmt]) -> HashSet<String> {
    fn go(b: &[Stmt], out: &mut HashSet<String>) {
        for s in b {
            match &s.k {
                SK::Assign(pl, ..) => {
                    if let Some(n) = lower::root(pl) {
                        out.insert(n.to_string());
                    }
                }
                SK::If(_, a, b) => {
                    go(a, out);
                    go(b, out);
                }
                SK::While(_, b) | SK::For(.., b, _) | SK::Each(_, _, _, b, _) => go(b, out),
                SK::Match(m) => m.arms.iter().for_each(|a| go(&a.body, out)),
                SK::Conc(_) => {}
                // `v[k] = 1.0` and `v.yx = a` of a vector or matrix, see shader/lower.rs
                SK::Expr(Expr { k: EK::Call(n, _, a, _), .. }) if ["shader_set_", "shader_put_", "shader_assign_"].iter().any(|x| n.starts_with(x)) => {
                    out.extend(lower::root(&a[0]).map(String::from));
                }
                _ => {}
            }
        }
    }
    let mut out = HashSet::new();
    go(body, &mut out);
    out
}

/// `p` where no local of a function has the name of another one that it hides. WGSL has the parameters in the scope of the
/// body, so `var k = k+1` would name one thing twice there; and in Metal `int a = a + 1;` of an inner block reads the new a.
fn unhidden(p: &Prog) -> Option<Prog> {
    #[derive(Default)]
    struct Names {
        /// in reach, all of the function, and the new ones by the id of the local
        seen: Vec<String>,
        all: HashSet<String>,
        new: HashMap<usize, String>,
    }
    impl Names {
        fn local(&mut self, n: &mut String, id: usize) {
            if self.seen.contains(n) {
                *n = (1..).map(|i| format!("{n}_{i}")).find(|x| !self.all.contains(x)).unwrap();
                self.all.insert(n.clone());
                self.new.insert(id, n.clone());
            }
            self.seen.push(n.clone());
        }
        fn block(&mut self, b: &mut [Stmt]) {
            let depth = self.seen.len();
            for s in b {
                match &mut s.k {
                    SK::Let(n, .., id) => self.local(n, *id),
                    SK::For(n, _, _, _, body, id) | SK::Each(n, _, _, body, id) => {
                        self.local(n, *id);
                        self.block(body);
                        self.seen.pop();
                    }
                    SK::If(_, a, b) => {
                        self.block(a);
                        self.block(b);
                    }
                    SK::While(_, b) => self.block(b),
                    _ => {}
                }
            }
            self.seen.truncate(depth);
        }
    }
    let mut out: Option<Prog> = None;
    for (i, f) in p.funcs.iter().enumerate() {
        let mut names = Names { seen: f.params.iter().map(|x| x.0.clone()).collect(), all: names_in(f), ..Default::default() };
        let mut body = f.body.clone();
        names.block(&mut body);
        if !names.new.is_empty() {
            crate::conc::walk(&mut body, &mut |e| {
                if let EK::Var(n, id) = &mut e.k {
                    if let Some(x) = names.new.get(id) {
                        n.clone_from(x);
                    }
                }
            }, &mut |_| {});
            out.get_or_insert_with(|| p.clone()).funcs[i].body = body;
        }
    }
    out
}

pub fn emit(p: &Prog, t: Target) -> Result<String, String> {
    selected(p, t, None)
}

/// Resolve the target names before filtering. Picking the second of two entries
/// called run must still emit tint_run even when the first is absent.
pub(super) fn selected(p: &Prog, t: Target, entry: Option<&str>) -> Result<String, String> {
    Ok(coded(p, t, entry)?.0)
}

/// An entry point of the text, with its resources in the order of the parameters.
pub struct Made {
    pub name: String,
    pub stage: Stage,
    pub wg: [u32; 3],
    pub resources: Vec<Resource>,
}
#[derive(Clone)]
pub struct Resource {
    pub name: String,
    /// its name in the text
    pub code: String,
    pub kind: PKind,
    /// how the shader uses a storage buffer or image
    pub access: &'static str,
    /// place among all resources, and `@slot`
    pub place: u32,
    pub slot: Option<u32>,
    pub metal: u32,
    /// bytes of a uniform
    pub size: Option<u32>,
}

/// The text for `t`, and its entry points.
pub(super) fn coded(p: &Prog, t: Target, entry: Option<&str>) -> Result<(String, Vec<Made>), String> {
    let other = unhidden(p);
    let p = other.as_ref().unwrap_or(p);
    let structs = struct_map(p, true);
    let mut es = vec![];
    for e in entries(p, &structs, true) {
        es.push(e.map_err(|d| d.msg)?);
    }
    if es.is_empty() {
        return Err("this file has no shader: mark an entry point with @vertex, @fragment or @compute(64)".into());
    }
    let all: Vec<_> = es.iter().map(|en| en.func).collect();
    let stages = if matches!(t, Target::Hlsl | Target::HlslFxc(50)) { es.clone() } else { vec![] };
    if let Some(name) = entry {
        let target = names(p, all.iter().copied(), t);
        let exact = target.values().any(|n| n == name);
        es.retain(|en| if exact { target[&en.func] == name } else { p.funcs[en.func].name == name });
        if es.is_empty() {
            return Err(format!("there is no entry point `{name}`"));
        }
    }
    if matches!(t, Target::Wgsl | Target::Spirv | Target::Hlsl) {
        // one count for all resources there (and in SPIR-V and HLSL, which come from it)
        for en in &es {
            let mut seen: HashMap<u32, &str> = HashMap::new();
            for x in en.params.iter().filter(|x| x.binding != u32::MAX && !matches!(x.kind, PKind::Table(_))) {
                let n = x.slot.unwrap_or(x.binding);
                if let Some(y) = seen.insert(n, &x.name) {
                    return Err(format!("`{y}` and `{}` of entry point `{}` both have the number {n}, and this target counts buffers, textures and samplers together: give each of them a @slot of its own", x.name, p.funcs[en.func].name));
                }
            }
        }
    }
    // naga, which checks these, takes no subgroup_invocation_id in a workgroup of more than one dimension
    if matches!(t, Target::Wgsl | Target::Spirv | Target::Hlsl | Target::Glsl(_)) {
        let flat = |en: &Entry| en.wg[1..].iter().all(|n| *n <= 1);
        if let Some(en) = es.iter().find(|en| !flat(en) && en.params.iter().any(|x| x.kind == PKind::Builtin("subgroup_invocation_id".into()))) {
            let [x, y, z] = en.wg;
            return Err(format!("FDG0023: `{}` takes subgroup_invocation_id, which needs a workgroup of one dimension in every target but msl: write @compute({}) and take the place in the group from local_invocation_index", p.funcs[en.func].name, x * y * z));
        }
    }
    // an f16 is a float there, so it cannot be in a buffer that the other targets share
    if let Target::Glsl(_) | Target::HlslFxc(_) = t {
        let lang = if let Target::Glsl(_) = t { "GLSL ES" } else { "HLSL of shader model 5.0 and older" };
        for en in &es {
            for x in &en.params {
                if matches!(x.kind, PKind::Uniform | PKind::UniformArr(_) | PKind::Storage) && has_half(&x.g, &structs) {
                    return Err(format!("FDG0023: `{}` of entry point `{}` holds an f16: {lang} has no 16-bit floats in buffers (use float there, or --target msl, spirv or hlsl)", x.name, p.funcs[en.func].name));
                }
            }
        }
    }
    let mut e = E { p, made: vec![], structs: &structs, t, out: String::new(), tmp: 0, packed: HashSet::new(), frag_out: HashSet::new(), frag: HashSet::new(), auto: false, rename: HashMap::new(), bindings: HashMap::new(), instances: HashMap::new(), fnames: HashMap::new(), mesh_out: String::new(), locals: vec![], written: HashSet::new(), ret: Ty::Void, atomic: HashSet::new(), cas: false, mesh: HashMap::new(), globs: HashSet::new(), consts: HashMap::new(), tables: HashMap::new(), table_types: HashSet::new(), direct: false, inline: HashSet::new(), hoist: vec![], names: HashSet::new(), single: false, stages };
    e.globs = (0..p.structs.len()).map(|i| e.sname(i)).collect();
    let buf = layout::buffer_structs(p, &structs, true);
    for (i, s) in p.structs.iter().enumerate() {
        if buf.contains(&s.name) {
            e.packed.insert(i);
        }
    }
    // functions in the order they can be written: callees first
    let mut order = vec![];
    let mut seen = HashSet::new();
    fn visit(p: &Prog, i: usize, seen: &mut HashSet<usize>, order: &mut Vec<usize>) {
        if !seen.insert(i) {
            return;
        }
        for s in &p.funcs[i].body {
            lower::walk_stmt(s, &mut |x| {
                if let EK::Call(_, _, _, Callee::User(j)) = &x.k {
                    if !p.funcs[*j].name.starts_with("shader_") {
                        visit(p, *j, seen, order);
                    }
                }
            }, &mut |_| {});
        }
        order.push(i);
    }
    for en in &es {
        visit(p, en.func, &mut seen, &mut order);
    }
    for en in es.iter().filter(|en| en.stage == Stage::Fragment) {
        visit(p, en.func, &mut e.frag, &mut vec![]);
    }
    // structs used, inner ones first
    let mut sorder = vec![];
    let mut sseen = HashSet::new();
    fn add_ty(p: &Prog, t: &Ty, seen: &mut HashSet<usize>, order: &mut Vec<usize>) {
        match t {
            Ty::Struct(i) if !VEC_NAMES.contains(&p.structs[*i].name.as_str()) => {
                if seen.insert(*i) {
                    for f in &p.structs[*i].tys {
                        add_ty(p, f, seen, order);
                    }
                    order.push(*i);
                }
            }
            Ty::Arr(t) => add_ty(p, t, seen, order),
            _ => {}
        }
    }
    for &f in &order {
        for t in p.funcs[f].locals.iter().chain([&p.funcs[f].ret_ty]) {
            add_ty(p, t, &mut sseen, &mut sorder);
        }
        // a struct that no variable holds: S { a: x, b: 1 }.a
        for s in &p.funcs[f].body {
            lower::walk_stmt(s, &mut |x| {
                if let EK::Struct(..) = &x.k {
                    add_ty(p, &x.ty, &mut sseen, &mut sorder);
                }
            }, &mut |_| {});
        }
    }
    for en in &es {
        if en.stage == Stage::Fragment {
            if let Ty::Struct(i) = p.funcs[en.func].ret_ty {
                e.frag_out.insert(i);
            }
        }
    }
    // ray queries: their hit is a struct of the prelude
    let mut addr = false;
    let mut rq = es.iter().any(|en| en.params.iter().any(|x| x.kind == PKind::Accel));
    for &f in &order {
        for s in &p.funcs[f].body {
            lower::walk_stmt(s, &mut |x| {
                if let EK::Call(n, ..) = &x.k {
                    rq |= n.starts_with("shader_rq_");
                    addr |= n.starts_with("shader_addr_u32_") || n.starts_with("shader_addr_float_");
                }
            }, &mut |_| {});
        }
    }
    if rq {
        if let Some(i) = p.structs.iter().position(|s| s.name == "ray_hit") {
            add_ty(p, &Ty::Struct(i), &mut sseen, &mut sorder);
        }
    }
    let mesh = es.iter().any(|en| en.stage == Stage::Mesh);
    let draws = es.iter().any(|en| en.params.iter().any(|x| x.kind == PKind::Draws));
    if draws && t != Target::Msl {
        return Err("FDG0023: only Metal encodes draws on the GPU (draw_commands); use --target msl, or write draw_indexed_args, which every target draws indirectly".into());
    }
    if t == Target::Msl {
        e.out.push_str("#include <metal_stdlib>\n");
        if draws {
            e.out.push_str("#include <metal_command_buffer>\n");
        }
        if rq {
            e.out.push_str("#include <metal_raytracing>\n");
        }
        e.out.push_str("using namespace metal;\n");
        if rq {
            e.out.push_str("using namespace raytracing;\n");
        }
        e.out.push('\n');
    } else {
        if rq {
            e.out.push_str("enable wgpu_ray_query;\n");
        }
        if mesh {
            e.out.push_str("enable wgpu_mesh_shader;\n");
        }
        let table = es.iter().any(|en| en.params.iter().any(|x| matches!(x.kind, PKind::Table(_))));
        if table {
            e.out.push_str("enable wgpu_binding_array;\n");
        }
        if rq || mesh || table {
            e.out.push('\n');
        }
    }
    for &s in &sorder {
        e.structure(s);
    }
    if draws {
        e.out.push_str("// the host puts its MTLIndirectCommandBuffer here with an MTLArgumentEncoder of this buffer index\nstruct fledge_draws {\n    command_buffer commands [[id(0)]];\n};\n\n");
    }
    if rq {
        e.out.push_str(if t == Target::Msl { MSL_RQ } else { WGSL_RQ });
    }
    if addr && t != Target::Msl {
        e.out.push_str(WGSL_ADDR);
    }
    // the functions of the main file keep their names
    let (own, others): (Vec<usize>, Vec<usize>) = order.iter().partition(|f| p.homes.get(**f).is_none_or(|h| h.is_empty()));
    e.fnames = names(p, all.into_iter().chain(own).chain(others), t);
    e.globs.extend(e.fnames.values().cloned());
    e.const_tables(&order);
    if t != Target::Msl {
        e.inline = e.inlined(&order, &es.iter().map(|en| en.func).collect());
    }
    for &f in &order {
        e.auto = e.frag.contains(&f);
        match es.iter().find(|x| x.func == f) {
            Some(en) => {
                let plan = buffers::plan(p, en, &|_, _, c| match c {
                    Callee::User(j) if !p.funcs[*j].name.starts_with("shader_") => Some(*j),
                    _ => None,
                }).map_err(|d| d.msg)?;
                e.entry(en, plan);
                if t == Target::Msl && en.stage != Stage::Mesh && en.params.iter().any(|x| matches!(x.kind, PKind::Table(_))) {
                    let plan = buffers::plan(p, en, &|_, _, c| match c {
                        Callee::User(j) if !p.funcs[*j].name.starts_with("shader_") => Some(*j),
                        _ => None,
                    }).map_err(|d| d.msg)?;
                    e.direct = true;
                    e.entry(en, plan);
                    e.direct = false;
                }
            }
            None if p.funcs[f].params.iter().any(|x| matches!(x.2, TyEx::Arr(_))) => {}
            None if e.inline.contains(&f) => {}
            None => e.func(f),
        }
    }
    // WGSL: f16 needs `enable f16;`
    if t != Target::Msl && uses_f16(&e.out) {
        e.out.insert_str(0, "enable f16;\n\n");
    }
    if e.cas {
        let at = e.out.find("using namespace metal;\n\n").map_or(0, |i| i + "using namespace metal;\n\n".len());
        e.out.insert_str(at, "template <typename P, typename T> static inline bool fledge_cas(P p, T c, T v) {\n    return atomic_compare_exchange_weak_explicit(p, &c, v, memory_order_relaxed, memory_order_relaxed);\n}\n\n");
    }
    Ok((e.out, e.made))
}

/// Names of metal_stdlib and its macros that MSL_WORDS does not have (Metal 4.1): before the line `---` those that no name
/// at all can be, since they are macros or the text for MSL uses them where a local would hide them, as in
/// `sample(s, uv, level(l))`; after it those that only a function or a struct cannot be (`using namespace metal` makes
/// the name ambiguous). Found with tests/shaders/words.py on every name in the headers.
const MSL_NAMES: &str = include_str!("msl_names.txt");

/// Does metal_stdlib have `n`, so that no function or struct of the shader can?
fn msl_global(n: &str) -> bool {
    static NAMES: std::sync::OnceLock<HashSet<&str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| MSL_NAMES.split("---").nth(1).unwrap_or("").split_whitespace().collect()).contains(n)
}

/// Is `n` a word that a name of the target cannot be? For WGSL also all that its specification reserves, such as `unorm`;
/// C++ keeps the names that start with `_` and a capital letter, or `__`.
fn reserved(n: &str, msl: bool) -> bool {
    // as sets: every name of the shader is looked up
    static WORDS: [std::sync::OnceLock<HashSet<&str>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let word = WORDS[msl as usize].get_or_init(|| if msl { MSL_WORDS.iter().copied().chain(MSL_NAMES.split("---").next().unwrap_or("").split_whitespace()).collect() } else { WGSL_WORDS.iter().chain(naga::keywords::wgsl::RESERVED).copied().collect() }).contains(n);
    if msl {
        word || n.starts_with("__") || n.starts_with('_') && n[1..].starts_with(|c: char| c.is_ascii_uppercase())
    } else {
        n.starts_with("__") || naga_word(n) || word
    }
}

/// The name that stands for the reserved `n`. WGSL has no name that starts with `__`.
fn other(n: &str, msl: bool) -> String {
    if n.starts_with("__") {
        format!("u{n}_")
    } else if !msl && naga_word(n) {
        format!("u_{n}")
    } else {
        format!("{n}_")
    }
}

/// The name of a function without the signs of an operator: `fn -(a: Fixed, b: Fixed)` is `op_sub`, `fn -(a: Fixed)` `op_neg`.
fn operator(f: &Func) -> String {
    let x = match f.name.as_str() {
        "+" => "op_add",
        "-" if f.params.len() == 1 => "op_neg",
        "-" => "op_sub",
        "*" => "op_mul",
        "/" => "op_div",
        "%" => "op_rem",
        "&" => "op_and",
        "|" => "op_or",
        "^" => "op_xor",
        "<<" => "op_shl",
        ">>" => "op_shr",
        "~" => "op_not",
        "==" => "op_eq",
        "<" => "op_less",
        "[]" => "op_get",
        "[]=" => "op_set",
        n => n,
    };
    x.to_string()
}

/// The name of the function `f` in the target: a word of the target gets a `_`.
fn fname(p: &Prog, f: usize, t: Target) -> String {
    let n = &operator(&p.funcs[f]);
    let x = if reserved(n, t == Target::Msl) || t == Target::Msl && msl_global(n) || lower::FUNCS.iter().any(|x| x.0 == n) { other(n, t == Target::Msl) } else { n.clone() };
    if p.structs.iter().any(|s| s.name == *n) {
        // a struct and a function may have one name in Fledge
        return format!("{x}_fn");
    }
    x
}
/// The names of `funcs` in the target. Functions of several files may have one name there: the first of `funcs`
/// keeps it, the others get the name of their file before it, as `shapes_area`.
fn names(p: &Prog, funcs: impl Iterator<Item = usize>, t: Target) -> HashMap<usize, String> {
    let mut m = HashMap::new();
    let mut used: HashSet<String> = p.structs.iter().map(|s| s.name.clone()).collect();
    for f in funcs {
        if m.contains_key(&f) {
            continue;
        }
        let mut n = fname(p, f, t);
        if used.contains(&n) {
            let home = p.homes.get(f).map_or("", |h| h.rsplit(['/', ':']).next().unwrap_or("").trim_end_matches(".fdg"));
            let home: String = home.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            // a name does not start with a digit or `_`
            n = format!("{}{home}_{n}", if home.starts_with(|c: char| c.is_ascii_alphabetic()) { "" } else { "f" });
            let base = n.clone();
            let mut k = 2;
            while used.contains(&n) || reserved(&n, t == Target::Msl) {
                n = format!("{base}_{k}");
                k += 1;
            }
        }
        used.insert(n.clone());
        m.insert(f, n);
    }
    m
}

/// The names of the entry points `es` in WGSL, SPIR-V, HLSL and GLSL: they come before all other functions, so that
/// a function of another file never changes them.
pub fn entry_names(p: &Prog, es: &[Entry]) -> HashMap<usize, String> {
    names(p, es.iter().map(|e| e.func), Target::Wgsl)
}

/// Fields of the structs by name. A name of structs in several files with other fields gets no fields, which
/// lower.rs treats as unknown types.
pub fn struct_map(p: &Prog, lowered: bool) -> HashMap<String, Vec<(String, G)>> {
    let mut m: HashMap<String, Vec<(String, G)>> = p.structs.iter().map(|s| (s.name.clone(), vec![])).collect();
    let mut seen: HashMap<String, Vec<(String, G)>> = HashMap::new();
    for s in &p.structs {
        let f = s.fields.iter().enumerate();
        let f: Vec<(String, G)> = f.map(|(k, f)| (f.0.clone(), layout::fixed(p, f.1, if lowered { known(p, &s.tys[k], lower::g_store(&f.2, &m)) } else { lower::g_in(&f.2, &m, false) }))).collect();
        match seen.get(&s.name) {
            Some(old) if *old != f => {
                m.insert(s.name.clone(), vec![]);
            }
            _ => {
                seen.insert(s.name.clone(), f.clone());
                m.insert(s.name.clone(), f);
            }
        }
    }
    layout::no_loops(&mut m);
    m
}

fn vec_of(name: &str) -> Option<G> {
    G::builtin(name).filter(|g| !g.is_scalar())
}

impl E<'_> {
    fn msl(&self) -> bool {
        self.t == Target::Msl
    }
    /// Is `x` the name of a function, a struct or a module variable of the target?
    fn taken(&self, x: &str) -> bool {
        self.globs.contains(x)
    }
    /// A name for the module variable that holds the parameter `param` of `entry`.
    fn global(&mut self, entry: &str, param: &str) -> String {
        let mut n = format!("{entry}_{param}");
        while self.taken(&n) {
            n.push_str("_res");
        }
        self.globs.insert(n.clone());
        n
    }
    /// Writes the constant tables that the functions `order` read, `const DISK = [vec2(0.0, 1.0), ...]`.
    fn const_tables(&mut self, order: &[usize]) {
        let p = self.p;
        let mut used = HashSet::new();
        for &f in order {
            used.extend(crate::check::global::named_in(&p.funcs[f].body).into_iter().filter(|g| p.globals[*g].table));
        }
        // their values are what the functions that set the globals store
        for f in p.funcs.iter().filter(|f| f.name.starts_with("0init")) {
            for s in &f.body {
                let SK::Assign(to, None, v) = &s.k else { continue };
                let (Some(g), EK::Array(items)) = (crate::check::global::global_of(to).filter(|g| used.contains(g)), &v.k) else { continue };
                let Ty::Arr(t) = &to.ty else { continue };
                let mut name = self.fid(&p.globals[g].name);
                while self.taken(&name) {
                    name.push_str("_table");
                }
                self.globs.insert(name.clone());
                let (t, n) = (self.ty(t), items.len());
                let vals: Vec<String> = items.iter().map(|x| strip(&self.ex(x)).to_string()).collect();
                let vals = vals.join(", ");
                let _ = if self.msl() { writeln!(self.out, "constant {t} {name}[{n}] = {{{vals}}};\n") } else { writeln!(self.out, "const {name} = array<{t}, {n}>({vals});\n") };
                self.consts.insert(g, name);
            }
        }
    }
    /// A name that the compiler makes up in an entry point: the program has none like it there.
    fn own(&mut self, mut n: String) -> String {
        // naga takes a `_` at the end off
        while self.taken(&n) || self.names.contains(&n) {
            n.push_str("_own");
        }
        self.names.insert(n.clone());
        n
    }
    /// A name with the next number that makes it one of its own.
    fn numbered(&mut self, name: impl Fn(usize) -> String) -> String {
        loop {
            self.tmp += 1;
            let n = name(self.tmp);
            if !self.taken(&n) && !self.names.contains(&n) {
                return n;
            }
        }
    }
    /// The names of the parameters and locals of `f`, in the program and in the target.
    fn names_of(&self, f: &Func) -> HashSet<String> {
        let mut out = names_in(f);
        out.extend(out.iter().map(|n| self.id(n)).collect::<Vec<_>>());
        out
    }
    fn id(&self, n: &str) -> String {
        if let Some(r) = self.rename.get(n) {
            return r.clone();
        }
        // in Fledge `let noise = noise(p)` is fine; the targets have one name space for variables, functions and structs
        let x = self.fid(n);
        if self.taken(&x) {
            return format!("{x}_var");
        }
        x
    }
    /// A name in the target that no resource renames: a field, or a name of a function or struct.
    fn fid(&self, n: &str) -> String {
        if reserved(n, self.msl()) || lower::FUNCS.iter().any(|x| x.0 == n) || lower::TEX.iter().any(|x| x.0 == n) || lower::INTR.iter().any(|x| x.0 == n) {
            other(n, self.msl())
        } else {
            n.into()
        }
    }
    fn sname(&self, i: usize) -> String {
        let n = &self.p.structs[i].name;
        if n.as_bytes()[0].is_ascii_digit() {
            format!("S{n}")
        } else if self.msl() && msl_global(n) {
            other(n, true)
        } else {
            self.fid(n)
        }
    }
    /// The target's name of a shader type.
    fn g(&self, g: &G) -> String {
        let m = self.msl();
        match g {
            G::V(s, n) => {
                let sc = match (s, m) {
                    (S::F, true) => "float",
                    (S::I, true) => "int",
                    (S::U, true) => "uint",
                    (S::B, true) => "bool",
                    (S::F, false) => "f32",
                    (S::I, false) => "i32",
                    (S::U, false) => "u32",
                    (S::B, false) => "bool",
                    (S::L, true) => "long",
                    (S::L, false) => "i64",
                    (S::Q, true) => "ulong",
                    (S::Q, false) => "u64",
                    (S::H, true) => "half",
                    // GLSL ES has no f16: a float there
                    (S::H, false) if matches!(self.t, Target::Glsl(_) | Target::HlslFxc(_)) => "f32",
                    (S::H, false) => "f16",
                };
                match (n, m) {
                    (1, _) => sc.into(),
                    (n, true) => format!("{sc}{n}"),
                    (n, false) => format!("vec{n}<{sc}>"),
                }
            }
            G::M(n) if m => format!("float{n}x{n}"),
            G::M(n) => format!("mat{n}x{n}<f32>"),
            G::Tex if m => "texture2d<float>".into(),
            G::Tex => "texture_2d<f32>".into(),
            G::Cube if m => "texturecube<float>".into(),
            G::Cube => "texture_cube<f32>".into(),
            G::TexArr if m => "texture2d_array<float>".into(),
            G::TexArr => "texture_2d_array<f32>".into(),
            G::Tex3 if m => "texture3d<float>".into(),
            G::Tex3 => "texture_3d<f32>".into(),
            G::Depth if m => "depth2d<float>".into(),
            G::Depth => "texture_depth_2d".into(),
            G::DepthArr if m => "depth2d_array<float>".into(),
            G::DepthArr => "texture_depth_2d_array".into(),
            G::Img => self.image("rgba32float", false),
            G::Smp | G::SmpCmp if m => "sampler".into(),
            G::Smp => "sampler".into(),
            G::SmpCmp => "sampler_comparison".into(),
            G::Accel if m => "instance_acceleration_structure".into(),
            G::Accel => "acceleration_structure".into(),
            G::RayQ if m => "fledge_rq".into(),
            G::RayQ => "ray_query".into(),
            G::Draws => "device fledge_draws&".into(),
            G::Addr if m => "ulong".into(),
            G::Addr => "vec2<u32>".into(),
            G::St(n) => match self.p.structs.iter().position(|s| &s.name == n) {
                Some(i) => self.sname(i),
                None => n.clone(),
            },
            _ => "void".into(),
        }
    }
    /// The type of an image2d of the format `fmt`; `rw` when the entry point also reads it.
    fn image(&self, fmt: &str, rw: bool) -> String {
        let k = lower::FORMATS.iter().find(|x| x.0 == fmt).map_or(S::F, |x| x.1);
        if self.msl() {
            let s = match k {
                S::U => "uint",
                S::I => "int",
                _ => "float",
            };
            format!("texture2d<{s}, access::{}>", if rw { "read_write" } else { "write" })
        } else {
            format!("texture_storage_2d<{fmt}, {}>", if rw { "read_write" } else { "write" })
        }
    }
    fn gty(&self, t: &Ty) -> G {
        match t {
            Ty::Int | Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 => I1,
            Ty::Long | Ty::U32 => U1,
            // in GPU code an i128 is an i64 (lower.rs)
            Ty::F32 => F1,
            // and an f64 an f16
            Ty::Float => H1,
            Ty::I128 => G::V(S::L, 1),
            Ty::U64 => G::V(S::Q, 1),
            Ty::Bool => B1,
            Ty::Struct(i) => {
                let n = &self.p.structs[*i].name;
                vec_of(n).unwrap_or(G::St(n.clone()))
            }
            Ty::Arr(t) => G::Buf(Box::new(self.gty(t))),
            Ty::Void => G::Void,
            _ => G::Other,
        }
    }
    fn ty(&self, t: &Ty) -> String {
        self.g(&self.gty(t))
    }

    fn structure(&mut self, i: usize) {
        let s = &self.p.structs[i];
        let name = self.sname(i);
        let packed = self.packed.contains(&i);
        let fo = self.frag_out.contains(&i);
        let mut fs = vec![];
        for (k, f) in s.fields.iter().enumerate() {
            // a long field is an i64: a u32 field is a u32 there
            let g = if s.tys[k] == Ty::Long { G::V(S::L, 1) } else { self.gty(&s.tys[k]) };
            let io = io_attr(self.p, f.1);
            if let G::Arr(t, n) = layout::fixed(self.p, f.1, g.clone()) {
                let (t, name) = (self.g(&t), self.fid(&f.0));
                fs.push(if self.msl() { format!("    {t} {name}[{n}];") } else { format!("    {name}: array<{t}, {n}>,") });
                continue;
            }
            let fname = self.fid(&f.0);
            if self.msl() {
                // 12 bytes, not 16: what follows stands right after it
                let t = if packed && matches!(g, G::V(_, 3)) { format!("packed_{}", self.g(&g)) } else { self.g(&g) };
                let a = match &io {
                    Some(PKind::Builtin(b)) if b == "position" => " [[position]]".to_string(),
                    Some(PKind::Builtin(b)) if b == "frag_depth" => " [[depth(any)]]".into(),
                    Some(PKind::Builtin(b)) if b == "front_facing" => " [[front_facing]]".into(),
                    Some(PKind::Location(n)) if fo => format!(" [[color({n})]]"),
                    Some(PKind::Location(n)) => format!(" {}", user(*n, &g)),
                    _ => String::new(),
                };
                fs.push(format!("    {t} {fname}{a};"));
            } else {
                let a = match &io {
                    Some(PKind::Builtin(b)) => format!("@builtin({b}) "),
                    Some(PKind::Location(n)) => format!("@location({n}) {}", if !matches!(g.kind(), Some(S::F | S::H)) { "@interpolate(flat) " } else { "" }),
                    _ => String::new(),
                };
                fs.push(format!("    {a}{fname}: {},", self.g(&g)));
            }
        }
        if self.msl() {
            let _ = writeln!(self.out, "struct {name} {{\n{}\n}};\n", fs.join("\n"));
        } else {
            let _ = writeln!(self.out, "struct {name} {{\n{}\n}}\n", fs.join("\n"));
        }
    }

    fn func(&mut self, fi: usize) {
        let f = &self.p.funcs[fi];
        self.rename.clear();
        let ps = f.params.iter().enumerate().map(|(i, x)| self.decl(&x.0, &f.locals[i])).collect();
        self.function(fi, self.fnames[&fi].clone(), ps);
    }

    fn function(&mut self, fi: usize, name: String, ps: Vec<String>) {
        let f = &self.p.funcs[fi];
        self.locals = f.locals.clone();
        self.written = written(&f.body);
        self.names = self.names_of(f);
        self.ret = f.ret_ty.clone();
        if self.msl() {
            // as SPIRV-Cross does: Metal's compiler keeps a big helper called four times as calls otherwise
            let _ = writeln!(self.out, "inline __attribute__((always_inline)) {} {name}({}) {{", if f.ret_ty == Ty::Void { "void".into() } else { self.ty(&f.ret_ty) }, ps.join(", "));
        } else {
            let r = if f.ret_ty == Ty::Void { String::new() } else { format!(" -> {}", self.ty(&f.ret_ty)) };
            let _ = writeln!(self.out, "fn {name}({}){r} {{", ps.join(", "));
        }
        self.block(&f.body, 1);
        self.out.push_str("}\n\n");
    }
    /// `T name` or `name: T`
    fn decl(&self, n: &str, t: &Ty) -> String {
        if self.msl() {
            format!("{} {}", self.ty(t), self.id(n))
        } else {
            format!("{}: {}", self.id(n), self.ty(t))
        }
    }

    // WGSL helpers use the resource globals directly. Metal passes pointers
    // qualified by the address space and access of the actual entry binding.
    fn buffer_helpers(&mut self, en: &Entry, plan: &buffers::Plan) {
        let globals = std::mem::take(&mut self.rename);
        let atomic = std::mem::take(&mut self.atomic);
        let tables = std::mem::take(&mut self.tables);
        let mesh = std::mem::take(&mut self.mesh);
        let auto = self.auto;
        for inst in &plan.helpers {
            self.bindings = inst.bindings(self.p);
            self.rename.clear();
            self.atomic.clear();
            let f = &self.p.funcs[inst.0];
            self.auto = self.frag.contains(&inst.0);
            let name = self.instances[inst].clone();
            let mut ps = vec![];
            for (i, (n, _, _)) in f.params.iter().enumerate() {
                let Some(&j) = self.bindings.get(n) else {
                    ps.push(self.decl(n, &f.locals[i]));
                    continue;
                };
                let x = &en.params[j];
                if atomic.contains(&x.name) {
                    self.atomic.insert(n.clone());
                }
                if self.msl() {
                    let space = match x.kind {
                        PKind::Workgroup(_) => "threadgroup",
                        PKind::UniformArr(_) => "constant",
                        _ if plan.written.contains(&x.name) => "device",
                        _ => "const device",
                    };
                    let G::Buf(el) = &x.g else { unreachable!() };
                    ps.push(format!("{space} {}* {}", self.item(el, n), self.id(n)));
                } else {
                    self.rename.insert(n.clone(), globals[&x.name].clone());
                }
            }
            self.function(inst.0, name, ps);
        }
        self.auto = auto;
        self.rename = globals;
        self.atomic = atomic;
        self.tables = tables;
        self.mesh = mesh;
        self.bindings = plan.entry.clone();
        self.locals = self.p.funcs[en.func].locals.clone();
        self.written = written(&self.p.funcs[en.func].body);
        self.names = self.names_of(&self.p.funcs[en.func]);
        self.ret = self.p.funcs[en.func].ret_ty.clone();
    }

    /// The `@location` fields of a struct that goes from one stage to the next; whether it has the position too.
    fn between(&self, t: &Ty) -> (Vec<(u32, Ty)>, bool) {
        let Ty::Struct(i) = t else { return (vec![], false) };
        let s = &self.p.structs[*i];
        let io: Vec<_> = s.fields.iter().map(|f| io_attr(self.p, f.1)).collect();
        let at = io.iter().zip(&s.tys).filter_map(|(x, t)| if let Some(PKind::Location(n)) = x { Some((*n, t.clone())) } else { None }).collect();
        (at, io.iter().any(|x| matches!(x, Some(PKind::Builtin(b)) if b == "position")))
    }
    /// Direct3D 11 and 12 give the values between two stages registers in the order of their locations, the position
    /// last, and both stages must have the same. So a fragment shader that takes only some values needs those before
    /// them too: the ones of the vertex or mesh shader in this file that has all it takes. None if two such shaders
    /// differ in them.
    fn not_taken(&self, en: &Entry) -> Vec<(u32, Ty)> {
        let f = &self.p.funcs[en.func];
        let (mut takes, mut place) = (vec![], false);
        for (x, t) in en.params.iter().zip(&f.locals) {
            match &x.kind {
                PKind::Location(n) => takes.push((*n, t.clone())),
                PKind::Builtin(b) => place |= b == "position",
                PKind::StageIn => {
                    let (at, pos) = self.between(t);
                    takes.extend(at);
                    place |= pos;
                }
                _ => {}
            }
        }
        let last = if place { u32::MAX } else { takes.iter().map(|x| x.0).max().unwrap_or(0) };
        let mut found: Option<Vec<(u32, Ty)>> = None;
        for v in self.stages.iter().filter(|v| matches!(v.stage, Stage::Vertex | Stage::Mesh)) {
            let f = &self.p.funcs[v.func];
            let out = match v.params.iter().position(|x| matches!(x.kind, PKind::MeshVerts(_))) {
                Some(k) => match &f.locals[k] {
                    Ty::Arr(t) => &**t,
                    _ => continue,
                },
                None => &f.ret_ty,
            };
            let gives = self.between(out).0;
            if !takes.iter().all(|(n, t)| gives.iter().any(|(k, u)| k == n && self.gty(t) == self.gty(u))) {
                continue;
            }
            let mut more: Vec<_> = gives.into_iter().filter(|(n, _)| *n < last && !takes.iter().any(|x| x.0 == *n)).collect();
            more.sort_by_key(|x| x.0);
            match &found {
                Some(old) if old.iter().map(|x| (x.0, self.gty(&x.1))).ne(more.iter().map(|x| (x.0, self.gty(&x.1)))) => return vec![],
                _ => found = Some(more),
            }
        }
        found.unwrap_or_default()
    }

    fn entry(&mut self, en: &Entry, plan: buffers::Plan) {
        let p = self.p;
        let f = &p.funcs[en.func];
        self.locals = f.locals.clone();
        self.written = written(&f.body);
        self.ret = f.ret_ty.clone();
        self.rename.clear();
        let name = self.fnames[&en.func].clone() + if self.direct { "_direct" } else { "" };
        let m = self.msl();
        let mut ps = vec![];
        let mut pre = vec![];
        let mut inputs = vec![];
        // Metal has one [[stage_in]] for an entry point: a struct beside other inputs is put together from it
        let alone = en.params.iter().filter(|x| matches!(x.kind, PKind::StageIn | PKind::Location(_))).count() == 1;
        // Reserve helper names before issuing any parameter declarations.
        for (k, inst) in plan.helpers.iter().enumerate() {
            let name = self.global(&self.fnames[&inst.0].clone(), &format!("buf{k}"));
            self.instances.insert(inst.clone(), name);
        }
        if !self.direct {
            self.made.push(Made { name: name.clone(), stage: en.stage, wg: en.wg, resources: vec![] });
        }
        let written = &plan.written;
        let mut read = HashSet::new();
        for s in &f.body {
            lower::walk_stmt(s, &mut |e| {
                if let EK::Call(n, _, a, _) = &e.k {
                    if let Some(EK::Var(v, _)) = a.first().map(|x| &x.k) {
                        if n.starts_with("shader_tex_load_image2d") {
                            read.insert(v.clone());
                        }
                    }
                }
            }, &mut |_| {});
        }
        self.atomic = plan.atomic.clone();
        self.tables = en.params.iter().filter_map(|x| if let PKind::Table(n) = x.kind { Some((x.name.clone(), n)) } else { None }).collect();
        if m && !self.direct {
            for n in en.params.iter().filter_map(|x| if let PKind::Table(n) = x.kind { Some(n) } else { None }) {
                if self.table_types.insert(n) {
                    let _ = writeln!(self.out, "// needs MTLDevice.argumentBuffersSupport tier 2: on tier 1 a table reads 0\nstruct fledge_textures_{n} {{\n    array<texture2d<float>, {n}> t;\n}};\n");
                }
            }
        }
        if en.stage == Stage::Fragment && !self.stages.is_empty() {
            for (n, t) in self.not_taken(en) {
                let g = self.gty(&t);
                let flat = if !matches!(g.kind(), Some(S::F | S::H)) { "@interpolate(flat) " } else { "" };
                ps.push(format!("@location({n}) {flat}fledge_not_taken_{n}: {}", self.g(&g)));
            }
        }
        // the names outside of the function first, so that those in it can keep away from them
        let mut outer = HashMap::new();
        for x in en.params.iter().filter(|_| !m) {
            if !matches!(x.kind, PKind::Builtin(_) | PKind::Location(_) | PKind::StageIn | PKind::MeshVerts(_) | PKind::MeshTris(_)) {
                outer.insert(&x.name, self.global(&name, &x.name));
            }
        }
        self.names = self.names_of(f);
        let (mut prim, mut out) = (String::new(), String::new());
        if !m && en.stage == Stage::Mesh {
            for (n, to) in [("prim", &mut prim), ("out", &mut out)] {
                *to = self.own(format!("{name}_{n}"));
                self.globs.insert(to.clone());
            }
            self.mesh_out = self.own(format!("{name}_mesh"));
            self.globs.insert(self.mesh_out.clone());
        }
        let mut stage_in = "in_".to_string();
        while self.names.contains(&stage_in) || self.taken(&stage_in) {
            stage_in.push('_');
        }
        let mut taken = HashSet::new();
        for (i, x) in en.params.iter().enumerate() {
            let t = &f.locals[i];
            let id = self.id(&x.name);
            match &x.kind {
                // naga writes a second SV_GroupIndex for the local index of a mesh shader: take it from the local id
                PKind::Builtin(b) if !m && en.stage == Stage::Mesh && b == "local_invocation_index" => {
                    let lid = self.own(format!("{id}_lid"));
                    ps.push(format!("@builtin(local_invocation_id) {lid}: vec3<u32>"));
                    let (wx, wy) = (en.wg[0], en.wg[1]);
                    pre.push(format!("let {id} = {}({lid}.x + {lid}.y * {wx}u + {lid}.z * {}u);", self.g(&x.g), wx * wy));
                }
                PKind::Builtin(b) => {
                    let (native, attr) = match b.as_str() {
                        "vertex_index" => (U1, "vertex_id"),
                        "instance_index" => (U1, "instance_id"),
                        "position" => (G::V(S::F, 4), "position"),
                        "front_facing" => (B1, "front_facing"),
                        "global_invocation_id" => (G::V(S::U, 3), "thread_position_in_grid"),
                        "local_invocation_id" => (G::V(S::U, 3), "thread_position_in_threadgroup"),
                        "workgroup_id" => (G::V(S::U, 3), "threadgroup_position_in_grid"),
                        "num_workgroups" => (G::V(S::U, 3), "threadgroups_per_grid"),
                        "subgroup_invocation_id" => (U1, "thread_index_in_simdgroup"),
                        "subgroup_size" => (U1, "threads_per_simdgroup"),
                        _ => (U1, "thread_index_in_threadgroup"),
                    };
                    let raw = if native == x.g { id.clone() } else { self.own(format!("{id}_in")) };
                    ps.push(if m { format!("{} {raw} [[{attr}]]", self.g(&native)) } else { format!("@builtin({b}) {raw}: {}", self.g(&native)) });
                    if raw != id {
                        pre.push(if m { format!("{} {id} = {}({raw});", self.g(&x.g), self.g(&x.g)) } else { format!("let {id} = {}({raw});", self.g(&x.g)) });
                    }
                }
                PKind::Location(n) => {
                    if m {
                        let a = if en.stage == Stage::Vertex { format!("[[attribute({n})]]") } else { user(*n, &x.g) };
                        inputs.push(format!("    {} {id} {a};", self.g(&x.g)));
                        pre.push(format!("{} {id} = {stage_in}.{id};", self.g(&x.g)));
                    } else {
                        let flat = if en.stage == Stage::Fragment && !matches!(x.g.kind(), Some(S::F | S::H)) { "@interpolate(flat) " } else { "" };
                        ps.push(format!("@location({n}) {flat}{id}: {}", self.g(&x.g)));
                    }
                }
                PKind::StageIn if m && !alone => {
                    let Ty::Struct(s) = t else { unreachable!() };
                    let s = &p.structs[*s];
                    let mut fields = vec![];
                    for (f, t) in s.fields.iter().zip(&s.tys) {
                        let mut n = self.fid(&format!("{id}_{}", f.0));
                        while en.params.iter().any(|x| self.id(&x.name) == n) || taken.contains(&n) {
                            n.push('_');
                        }
                        let g = self.gty(t);
                        let a = match io_attr(p, f.1) {
                            Some(PKind::Location(l)) => user(l, &g),
                            Some(PKind::Builtin(b)) => format!("[[{b}]]"),
                            _ => String::new(),
                        };
                        inputs.push(format!("    {} {n} {a};", self.g(&g)));
                        fields.push(format!("{stage_in}.{n}"));
                        taken.insert(n);
                    }
                    let t = self.ty(t);
                    pre.push(format!("{t} {id} = {t}{{{}}};", fields.join(", ")));
                }
                PKind::StageIn => {
                    ps.push(if m { format!("{} {id} [[stage_in]]", self.ty(t)) } else { format!("{id}: {}", self.ty(t)) });
                }
                PKind::MeshVerts(_) | PKind::MeshTris(_) => {
                    self.mesh.insert(x.name.clone(), matches!(x.kind, PKind::MeshVerts(_)));
                    // one output: Metal's mesh<V, void, NV, NP, triangle>, WGSL a workgroup struct of naga's builtins
                    if matches!(x.kind, PKind::MeshVerts(_)) {
                        let (nv, np) = mesh_sizes(en);
                        let G::Buf(v) = &x.g else { unreachable!() };
                        let vt = self.g(v);
                        if m {
                            ps.push(format!("mesh<{vt}, void, {nv}, {np}, topology::triangle> fledge_mesh"));
                        } else {
                            let (prim, out, mesh) = (&prim, &out, &self.mesh_out);
                            let _ = writeln!(self.out, "struct {prim} {{\n    @builtin(triangle_indices) idx: vec3<u32>,\n}}\n\nstruct {out} {{\n    @builtin(vertices) vertices: array<{vt}, {nv}>,\n    @builtin(primitives) primitives: array<{prim}, {np}>,\n    @builtin(vertex_count) vertex_count: u32,\n    @builtin(primitive_count) primitive_count: u32,\n}}\n\nvar<workgroup> {mesh}: {out};");
                        }
                    }
                }
                PKind::Workgroup(n) => {
                    let G::Buf(el) = &x.g else { unreachable!() };
                    let el = self.item(el, &x.name);
                    if m {
                        pre.push(format!("threadgroup {el} {id}[{n}];"));
                    } else {
                        let glob = outer[&x.name].clone();
                        self.rename.insert(x.name.clone(), glob.clone());
                        let _ = writeln!(self.out, "var<workgroup> {glob}: array<{el}, {n}>;");
                    }
                }
                k => {
                    let glob = if m { id.clone() } else { outer[&x.name].clone() };
                    self.rename.insert(x.name.clone(), glob.clone());
                    // the texts for GLSL ES and FXC are made from WGSL too, but number each kind apart: naga_out.rs
                    let (b, mi) = (if matches!(self.t, Target::Wgsl | Target::Spirv | Target::Hlsl) { x.slot.unwrap_or(x.binding) } else { x.binding }, x.metal);
                    if !self.direct {
                        let size = match (k, &x.g) {
                            (PKind::Uniform, g) => layout::size_align(g, self.structs).ok().map(|s| s.0.next_multiple_of(s.1)),
                            (PKind::UniformArr(n), G::Buf(el)) => layout::size_align(el, self.structs).ok().map(|s| s.0.next_multiple_of(s.1) * n),
                            _ => None,
                        };
                        let r = Resource { name: x.name.clone(), code: glob.clone(), kind: k.clone(), access: match k {
                            PKind::Storage if written.contains(&x.name) => "read_write",
                            PKind::Image if !read.contains(&x.name) => "write",
                            PKind::Image => "read_write",
                            _ => "read",
                        }, place: x.binding, slot: x.slot, metal: mi, size };
                        self.made.last_mut().unwrap().resources.push(r);
                    }
                    let text = match (k, m) {
                        (PKind::Draws, true) => format!("device fledge_draws& {glob} [[buffer({mi})]]"),
                        (PKind::Accel, true) => format!("instance_acceleration_structure {glob} [[buffer({mi})]]"),
                        (PKind::Uniform, true) => format!("constant {}& {glob} [[buffer({mi})]]", self.g(&x.g)),
                        (PKind::Storage, true) => {
                            let G::Buf(el) = &x.g else { unreachable!() };
                            let c = if written.contains(&x.name) { "" } else { "const " };
                            format!("{c}device {}* {glob} [[buffer({mi})]]", self.item(el, &x.name))
                        }
                        (PKind::Image, true) => format!("{} {glob} [[texture({mi})]]", self.image(&x.fmt, read.contains(&x.name))),
                        (PKind::Texture, true) => format!("{} {glob} [[texture({mi})]]", self.g(&x.g)),
                        // NAME_direct: after the other textures of the entry point, the tables one after the other
                        (PKind::Table(n), true) if self.direct => {
                            let others = en.params.iter().filter(|y| matches!(y.kind, PKind::Texture | PKind::Image)).count() as u32;
                            format!("array<texture2d<float>, {n}> {glob} [[texture({})]]", others + b)
                        }
                        (PKind::Table(n), true) => format!("constant fledge_textures_{n}& {glob} [[buffer({mi})]]"),
                        (PKind::Table(n), false) => format!("@group(1) @binding({b}) var {glob}: binding_array<texture_2d<f32>, {n}>;"),
                        (PKind::Sampler, true) => format!("sampler {glob} [[sampler({mi})]]"),
                        (PKind::Uniform, false) => format!("@group(0) @binding({b}) var<uniform> {glob}: {};", self.g(&x.g)),
                        (PKind::UniformArr(_), true) => {
                            let G::Buf(el) = &x.g else { unreachable!() };
                            format!("constant {}* {glob} [[buffer({mi})]]", self.g(el))
                        }
                        (PKind::UniformArr(n), false) => {
                            let G::Buf(el) = &x.g else { unreachable!() };
                            format!("@group(0) @binding({b}) var<uniform> {glob}: array<{}, {n}>;", self.g(el))
                        }
                        (PKind::Storage, false) => {
                            let G::Buf(el) = &x.g else { unreachable!() };
                            let acc = if written.contains(&x.name) { "read_write" } else { "read" };
                            format!("@group(0) @binding({b}) var<storage, {acc}> {glob}: array<{}>;", self.item(el, &x.name))
                        }
                        (PKind::Image, false) => format!("@group(0) @binding({b}) var {glob}: {};", self.image(&x.fmt, read.contains(&x.name))),
                        (_, false) => format!("@group(0) @binding({b}) var {glob}: {};", self.g(&x.g)),
                        _ => unreachable!(),
                    };
                    if m {
                        ps.push(text);
                    } else {
                        let _ = writeln!(self.out, "{text}");
                        // a uniform struct read in several places: one load, and its fields taken from the value. naga
                        // writes a pointer and a load for each field read from the variable; not with an array in it,
                        // which a value can only index by constants
                        if *k == PKind::Uniform && matches!(&x.g, G::St(_)) && reads(&f.body, &x.name) > 1 && !has_array(&x.g, self.structs) {
                            pre.push(format!("let {id} = {glob};"));
                            self.rename.insert(x.name.clone(), id.clone());
                        }
                    }
                }
            }
        }
        if !plan.helpers.is_empty() {
            self.buffer_helpers(en, &plan);
        }
        // naga takes the id of the workgroup as one value of the whole dispatch, but an index made from it must be marked:
        // what comes from a variable it marks
        let tables = !self.tables.is_empty();
        for x in en.params.iter().filter(|x| !m && tables && x.kind == PKind::Builtin("workgroup_id".into())) {
            let id = self.id(&x.name);
            let each = self.own(format!("{id}_each"));
            pre.push(format!("var {each} = {id};"));
            self.rename.insert(x.name.clone(), each);
        }
        if m && !inputs.is_empty() {
            let of = self.own(format!("{name}_in"));
            let _ = writeln!(self.out, "struct {of} {{\n{}\n}};\n", inputs.join("\n"));
            ps.insert(0, format!("{of} {stage_in} [[stage_in]]"));
        }
        let ret = &f.ret_ty;
        if m {
            let (kw, r) = match en.stage {
                Stage::Compute => ("kernel", "void".to_string()),
                Stage::Mesh => ("[[mesh]]", "void".to_string()),
                Stage::Vertex => ("vertex", self.ty(ret)),
                Stage::Fragment => ("fragment", if *ret == Ty::Void { "void".into() } else { self.ty(ret) }),
            };
            if matches!(en.stage, Stage::Compute | Stage::Mesh) {
                let _ = writeln!(self.out, "// workgroup size {} {} {}", en.wg[0], en.wg[1], en.wg[2]);
            }
            let _ = writeln!(self.out, "{kw} {r} {name}({}) {{", ps.join(", "));
        } else {
            if !en.params.iter().all(|x| x.binding == u32::MAX) {
                self.out.push('\n');
            }
            let head = match en.stage {
                Stage::Compute => format!("@compute @workgroup_size({}, {}, {})", en.wg[0], en.wg[1], en.wg[2]),
                Stage::Mesh => format!("@mesh({}) @workgroup_size({}, {}, {})", self.mesh_out, en.wg[0], en.wg[1], en.wg[2]),
                Stage::Vertex => "@vertex".into(),
                Stage::Fragment => "@fragment".into(),
            };
            let r = match (en.stage, ret) {
                (_, Ty::Void) => String::new(),
                (Stage::Vertex, Ty::Float | Ty::F32 | Ty::Struct(_)) if self.gty(ret) == G::V(S::F, 4) => " -> @builtin(position) vec4<f32>".into(),
                (Stage::Fragment, _) if self.gty(ret) == G::V(S::F, 4) => " -> @location(0) vec4<f32>".into(),
                _ => format!(" -> {}", self.ty(ret)),
            };
            let _ = writeln!(self.out, "{head}\nfn {name}({}){r} {{", ps.join(", "));
        }
        for l in pre {
            let _ = writeln!(self.out, "    {l}");
        }
        // without the checks of the lengths of fixed arrays, which lowering puts first for the CPU
        let structs = self.structs;
        let checks: usize = en
            .params
            .iter()
            .map(|x| match (&x.kind, &x.g) {
                (PKind::UniformArr(_) | PKind::Table(_), _) => 1,
                (_, G::Buf(t)) => layout::lengths(t, structs).len(),
                (_, g) => layout::lengths(g, structs).len(),
            })
            .sum();
        self.block(&f.body[checks..], 1);
        self.out.push_str("}\n\n");
        self.rename.clear();
        self.atomic.clear();
        self.mesh.clear();
        self.bindings.clear();
        self.instances.clear();
    }

    /// The type of an item of the array `name`: atomic if atomics use it.
    fn item(&self, el: &G, name: &str) -> String {
        let t = self.g(el);
        match (self.atomic.contains(name), self.msl()) {
            (false, _) => t,
            (true, true) => format!("atomic_{t}"),
            (true, false) => format!("atomic<{t}>"),
        }
    }
    /// An atomic operation (lower::ATOMICS) of the call with these arguments: buffer, index, values. `used`:
    /// the result is used, so add, min and the others give the new value.
    fn atomic_op(&mut self, op: &str, args: &[Expr], used: bool) -> String {
        let m = self.msl();
        let (a, i) = (self.ex(&args[0]), self.ex(&args[1]));
        let vs: Vec<String> = args[2..].iter().map(|x| strip(&self.ex(x)).to_string()).collect();
        let p = self.at_ptr(&a, &i);
        let el = match self.gty(&args[0].ty) {
            G::Buf(t) => self.g(&t),
            _ => "uint".into(),
        };
        let (msl, wgsl, after) = match op {
            "atadd" => ("add", "Add", Some("+")),
            "atsub" => ("sub", "Sub", Some("-")),
            "atmin" => ("min", "Min", Some("min")),
            "atmax" => ("max", "Max", Some("max")),
            "atand" => ("and", "And", Some("&")),
            "ator" => ("or", "Or", Some("|")),
            "atxor" => ("xor", "Xor", Some("^")),
            "atxchg" => ("exchange", "Exchange", None),
            "atget" => return if m { format!("atomic_load_explicit({p}, memory_order_relaxed)") } else { format!("atomicLoad({p})") },
            "atset" => return if m { format!("atomic_store_explicit({p}, {}, memory_order_relaxed)", vs[0]) } else { format!("atomicStore({p}, {})", vs[0]) },
            _ => {
                // cas: whether it set the value
                if m {
                    self.cas = true;
                    return format!("fledge_cas({p}, ({el})({}), ({el})({}))", vs[0], vs[1]);
                }
                return format!("atomicCompareExchangeWeak({p}, {}, {}).exchanged", vs[0], vs[1]);
            }
        };
        let call = if m {
            let f = if op == "atxchg" { "atomic_exchange_explicit".to_string() } else { format!("atomic_fetch_{msl}_explicit") };
            format!("{f}({p}, {}, memory_order_relaxed)", vs[0])
        } else {
            format!("atomic{wgsl}({p}, {})", vs[0])
        };
        match after {
            Some(f @ ("min" | "max")) if used => format!("{f}({call}, {})", vs[0]),
            Some(o) if used => format!("({call} {o} {})", vs[0]),
            _ => call,
        }
    }

    /// `&a[i]` of an atomic item.
    fn at_ptr(&self, a: &str, i: &str) -> String {
        format!("&{a}[{}]", strip(i))
    }

    fn ind(&mut self, d: usize) {
        for _ in 0..d {
            self.out.push_str("    ");
        }
    }
    fn block(&mut self, b: &[Stmt], d: usize) {
        for s in b {
            self.stmt(s, d);
            // what follows never runs, and some compilers refuse it
            if always(s).is_some_and(|b| crate::check::stops(b, true)) || leaves(s) {
                break;
            }
        }
    }
    /// A statement, after the lines of the functions written into it.
    fn stmt(&mut self, s: &Stmt, d: usize) {
        if self.inline.is_empty() {
            return self.stmt_in(s, d);
        }
        let outer = std::mem::take(&mut self.hoist);
        let at = self.out.len();
        self.stmt_in(s, d);
        let lines = std::mem::replace(&mut self.hoist, outer);
        if !lines.is_empty() {
            let pad = "    ".repeat(d);
            let text: String = lines.iter().map(|l| format!("{pad}{l}\n")).collect();
            self.out.insert_str(at, &text);
        }
    }
    fn stmt_in(&mut self, s: &Stmt, d: usize) {
        let m = self.msl();
        match &s.k {
            SK::Let(n, _, _, _, _, v, id) if lower::private_array(v) => {
                // array(N, x): N items of this invocation, each set to x
                let EK::Call(_, _, a, _) = &v.k else { unreachable!() };
                let Ty::Arr(el) = self.locals[*id].clone() else { unreachable!() };
                let EK::Int(k) = a[0].k else { unreachable!() };
                let x = self.ex(&a[1]);
                let (i, el) = (self.id(n), self.ty(&el));
                let j = self.numbered(|k| format!("i_{k}"));
                self.ind(d);
                if m {
                    let _ = writeln!(self.out, "{el} {i}[{k}];");
                    self.ind(d);
                    let _ = writeln!(self.out, "for (int {j} = 0; {j} < {k}; {j}++) {{ {i}[{j}] = {}; }}", strip(&x));
                } else if k <= 64 {
                    // naga writes the HLSL of a constructor that every HLSL compiler reads
                    let all = vec![strip(&x).to_string(); k as usize].join(", ");
                    let _ = writeln!(self.out, "var {i} = array<{el}, {k}>({all});");
                } else {
                    let _ = writeln!(self.out, "var {i}: array<{el}, {k}>;");
                    self.ind(d);
                    let _ = writeln!(self.out, "for (var {j} = 0; {j} < {k}; {j}++) {{ {i}[{j}] = {}; }}", strip(&x));
                }
            }
            SK::Let(n, _, _, _, _, v, _) if matches!(&v.k, EK::Call(c, ..) if c == "shader_rq_new") => {
                // a ray query: declared, then started
                let EK::Call(_, _, a, _) = &v.k else { unreachable!() };
                let a: Vec<String> = a.iter().map(|x| strip(&self.ex(x)).to_string()).collect();
                let q = self.id(n);
                self.ind(d);
                if m {
                    let _ = writeln!(self.out, "fledge_rq {q};");
                    self.ind(d);
                    let _ = writeln!(self.out, "fledge_rq_init({q}, {});", a.join(", "));
                } else {
                    let _ = writeln!(self.out, "var {q}: ray_query;");
                    self.ind(d);
                    let _ = writeln!(self.out, "rayQueryInitialize(&{q}, {}, RayDesc({}, {}, {}, {}, {}, {}));", a[0], a[5], a[6], a[3], a[4], a[1], a[2]);
                }
            }
            SK::Assign(pl, None, v) if self.mesh_item(pl).is_some() => {
                let t = self.mesh_write(pl, v, d);
                self.out.push_str(&t);
            }
            SK::Let(n, _, _, mutable, _, v, id) => {
                let t = self.locals[*id].clone();
                let v = self.ex(v);
                self.ind(d);
                let kw = if *mutable || self.written.contains(n) || matches!(t, Ty::Arr(_)) { "var" } else { "let" };
                let v = strip(&v);
                let line = if m { format!("{} = {v};", self.decl(n, &t)) } else { format!("{kw} {} = {v};", self.decl(n, &t)) };
                let _ = writeln!(self.out, "{line}");
            }
            SK::Assign(pl, op, v) if matches!(&pl.k, EK::Index(a, _) if matches!(&a.k, EK::Var(x, _) if self.atomic.contains(x))) => {
                // an item that atomics use: a plain write is an atomic store
                let EK::Index(a, i) = &pl.k else { unreachable!() };
                let (a, i, val) = (self.ex(a), self.ex(i), v);
                let v = self.ex(val);
                let ptr = self.at_ptr(&a, &i);
                let v = match op {
                    Some(o @ (Op::Shl | Op::Shr)) if !m => format!("atomicLoad({ptr}) {} {}", lower::op_sym(*o), self.count(&self.gty(&pl.ty), val, &v)),
                    Some(o) => {
                        let cur = if m { format!("atomic_load_explicit({ptr}, memory_order_relaxed)") } else { format!("atomicLoad({ptr})") };
                        format!("{cur} {} {v}", lower::op_sym(*o))
                    }
                    None => strip(&v).to_string(),
                };
                self.ind(d);
                if m {
                    let _ = writeln!(self.out, "atomic_store_explicit({ptr}, {v}, memory_order_relaxed);");
                } else {
                    let _ = writeln!(self.out, "atomicStore({ptr}, {v});");
                }
            }
            SK::Assign(pl, op, v) if self.moving_lane(pl, &[]) => {
                let t = self.lane_write(pl, &[], &[""], *op, v, d);
                self.out.push_str(&t);
            }
            SK::Assign(pl, op, val) => {
                let (p, v) = (self.place(pl), self.ex(val));
                let o = op.map_or("", |o| lower::op_sym(o));
                let v = if !m && matches!(op, Some(Op::Shl | Op::Shr)) { self.count(&self.gty(&pl.ty), val, &v) } else { strip(&v).to_string() };
                self.ind(d);
                let _ = writeln!(self.out, "{p} {o}= {v};");
            }
            SK::Expr(e) => {
                if let Some(t) = self.helper_stmt(e, d) {
                    self.out.push_str(&t);
                    return;
                }
                let x = self.ex(e);
                self.ind(d);
                let value = match &e.k {
                    EK::Call(_, _, _, Callee::User(j)) => self.p.funcs[*j].ret_ty != Ty::Void,
                    EK::Call(_, _, _, Callee::Builtin(_)) => e.ty != Ty::Void,
                    _ => false,
                };
                // `int(x);` declares an `x` in C++
                let cast = m && value && x.split('(').next() == Some(&self.g(&self.gty(&e.ty)));
                let _ = writeln!(self.out, "{}{x};", if cast { "(void)" } else if !m && value { "_ = " } else { "" });
            }
            _ if always(s).is_some() => {
                self.ind(d);
                self.out.push_str("{\n");
                self.block(always(s).unwrap_or_default(), d + 1);
                self.ind(d);
                self.out.push_str("}\n");
            }
            SK::If(c, a, b) => {
                let c = self.ex(c);
                self.ind(d);
                let _ = writeln!(self.out, "if ({}) {{", strip(&c));
                self.block(a, d + 1);
                if !b.is_empty() {
                    self.ind(d);
                    if b.len() == 1 && matches!(&b[0].k, SK::If(c, ..) if !self.calls_inline(c)) {
                        self.out.push_str("} else ");
                        let at = self.out.len();
                        self.stmt(&b[0], d);
                        // the nested `if` was indented; join it to this line
                        let rest = self.out[at..].trim_start().to_string();
                        self.out.truncate(at);
                        self.out.push_str(&rest);
                        return;
                    }
                    self.out.push_str("} else {\n");
                    self.block(b, d + 1);
                }
                self.ind(d);
                self.out.push_str("}\n");
            }
            SK::While(c, b) => {
                let c = self.ex(c);
                self.ind(d);
                let _ = writeln!(self.out, "while ({}) {{", strip(&c));
                self.block(b, d + 1);
                self.ind(d);
                self.out.push_str("}\n");
            }
            SK::For(n, _, a, b, body, id) => {
                let t = self.locals[*id].clone();
                let (a, b) = (self.ex(a), self.ex(b));
                // `for _ in`: WGSL and GLSL have no variable `_`, nor names with `__`
                let i = if n == "_" { self.numbered(|k| format!("fledge_turn{k}")) } else { self.id(n) };
                let end = self.numbered(|k| format!("{i}_end{k}"));
                self.ind(d);
                if m {
                    let _ = writeln!(self.out, "for ({} {i} = {a}, {end} = {b}; {i} < {end}; {i}++) {{", self.ty(&t));
                } else {
                    let _ = writeln!(self.out, "let {end} = {b};");
                    self.ind(d);
                    let _ = writeln!(self.out, "for (var {i}: {} = {a}; {i} < {end}; {i}++) {{", self.ty(&t));
                }
                self.block(body, d + 1);
                self.ind(d);
                self.out.push_str("}\n");
            }
            SK::Return(v) => {
                let v = v.as_ref().map(|v| self.ex(v));
                self.ind(d);
                match v {
                    Some(v) => {
                        let _ = writeln!(self.out, "return {};", strip(&v));
                    }
                    None => self.out.push_str("return;\n"),
                }
            }
            SK::Break => {
                self.ind(d);
                self.out.push_str("break;\n");
            }
            SK::Continue => {
                self.ind(d);
                self.out.push_str("continue;\n");
            }
            _ => {
                self.ind(d);
                self.out.push_str("// not for the GPU\n");
            }
        }
    }

    /// Helpers that are statements: swizzle and item writes, store.
    fn helper_stmt(&mut self, e: &Expr, d: usize) -> Option<String> {
        let EK::Call(_, _, args, Callee::User(j)) = &e.k else { return None };
        let n = self.p.funcs[*j].name.clone();
        let rest = n.strip_prefix("shader_")?;
        let parts: Vec<&str> = rest.split('_').collect();
        let pad = "    ".repeat(d);
        Some(match parts[0] {
            "set" if self.moving_lane(&args[0], &[]) => {
                let lanes: Vec<String> = parts[2].chars().map(String::from).collect();
                let lanes: Vec<&str> = lanes.iter().map(String::as_str).collect();
                self.lane_write(&args[0], &[], &lanes, None, &args[1], d)
            }
            "assign" if self.moving_lane(&args[0], &[]) => self.lane_write(&args[0], &[], &[""], None, &args[1], d),
            "put" if self.moving_lane(&args[0], &args[1..args.len() - 1]) => {
                let (v, at) = args[1..].split_last()?;
                self.lane_write(&args[0], at, &[""], None, v, d)
            }
            "put" if parts[1] == "lane" => {
                let base = self.place(&args[0]);
                let (i, j, v) = (self.ex(&args[1]), self.ex(&args[2]), self.ex(&args[3]));
                format!("{pad}{base}[{}][{}] = {};\n", strip(&i), strip(&j), strip(&v))
            }
            "set" => {
                let base = self.place(&args[0]);
                let v = self.ex(&args[1]);
                if self.msl() {
                    format!("{pad}{base}.{} = {};\n", parts[2], strip(&v))
                } else {
                    let t = self.numbered(|k| format!("swz{k}"));
                    let mut s = format!("{pad}let {t} = {};\n", strip(&v));
                    for (i, c) in parts[2].chars().enumerate() {
                        let _ = writeln!(s, "{pad}{base}.{c} = {t}.{};", ["x", "y", "z", "w"][i]);
                    }
                    s
                }
            }
            "assign" if self.mesh_item(&args[0]).is_some() => self.mesh_write(&args[0], &args[1], d),
            "assign" => {
                let base = self.place(&args[0]);
                let v = self.ex(&args[1]);
                format!("{pad}{base} = {};\n", strip(&v))
            }
            "put" => {
                let base = self.place(&args[0]);
                let (i, v) = (self.ex(&args[1]), self.ex(&args[2]));
                format!("{pad}{base}[{}] = {};\n", strip(&i), strip(&v))
            }
            "rq" if parts[1] == "ok" => format!("{pad}{};\n", if self.msl() { format!("{}.commit_triangle_intersection()", self.ex(&args[0])) } else { format!("rayQueryConfirmIntersection(&{})", self.ex(&args[0])) }),
            "rq" if parts[1] == "end" => format!("{pad}{};\n", if self.msl() { format!("{}.abort()", self.ex(&args[0])) } else { format!("rayQueryTerminate(&{})", self.ex(&args[0])) }),
            "x" if parts[1] == "meshn" => {
                let (nv, np) = (self.ex(&args[0]), self.ex(&args[1]));
                let (nv, np) = (strip(&nv).to_string(), strip(&np).to_string());
                if self.msl() {
                    format!("{pad}fledge_mesh.set_primitive_count(uint({np}));\n")
                } else {
                    let mesh = &self.mesh_out;
                    format!("{pad}{mesh}.vertex_count = u32({nv});\n{pad}{mesh}.primitive_count = u32({np});\n")
                }
            }
            "x" if parts[1] == "discard" => format!("{pad}{};\n", if self.msl() { "discard_fragment()" } else { "discard" }),
            "x" if parts[1].starts_with("at") && parts[1] != "atget" && parts[1] != "atcas" => {
                // the result is not used: the operation alone
                let x = self.atomic_op(parts[1], args, false);
                format!("{pad}{x};\n")
            }
            "x" if parts[1] == "barrier" || parts[1] == "sbarrier" => {
                let (msl, wgsl) = if parts[1] == "barrier" { ("threadgroup_barrier(mem_flags::mem_threadgroup)", "workgroupBarrier()") } else { ("threadgroup_barrier(mem_flags::mem_device)", "storageBarrier()") };
                format!("{pad}{};\n", if self.msl() { msl } else { wgsl })
            }
            "tex" if parts[1] == "store" => {
                let (t, c, v) = (self.ex(&args[0]), self.ex(&args[1]), self.ex(&args[2]));
                if self.msl() {
                    format!("{pad}{t}.write({}, uint2({}));\n", strip(&v), strip(&c))
                } else {
                    format!("{pad}textureStore({t}, {}, {});\n", strip(&c), strip(&v))
                }
            }
            _ => return None,
        })
    }

    /// A variable, field or item to assign to.
    fn place(&mut self, e: &Expr) -> String {
        match &e.k {
            EK::Field(x, f, ..) if matches!(self.gty(&x.ty), G::M(_)) => format!("{}[{}]", self.place(x), "xyzw".find(f.as_str()).unwrap_or(0)),
            EK::Field(x, f, ..) => format!("{}.{}", self.place(x), self.fid(f)),
            EK::Index(a, i) => {
                let i = self.ex(i);
                format!("{}[{}]", self.place(a), strip(&i))
            }
            _ => self.ex(e),
        }
    }

    /// The index `i` of a lane or a column, if it is not a literal.
    fn moving(i: &Expr) -> bool {
        match &i.k {
            EK::Index(a, i) if matches!(a.k, EK::Str(_)) => Self::moving(i),
            k => !matches!(k, EK::Int(_)),
        }
    }
    /// For FXC: whether the place `e`, or its lane or column `at` (or lane of a column), is in a local and has a lane
    /// or a column that is known only when the shader runs. FXC cannot write there (X3500). hlsl3.rs has its own way.
    fn moving_lane(&self, mut e: &Expr, at: &[Expr]) -> bool {
        if self.t != Target::HlslFxc(50) {
            return false;
        }
        let mut y = at.iter().any(Self::moving);
        loop {
            match &e.k {
                EK::Field(x, ..) => e = x,
                EK::Index(a, i) => {
                    y |= matches!(self.gty(&a.ty), G::V(..) | G::M(_)) && Self::moving(i);
                    e = a;
                }
                EK::Var(n, _) => return y && !self.rename.contains_key(n) && !self.bindings.contains_key(n),
                _ => return false,
            }
        }
    }
    /// The write of `v` to such a place: each lane that can be meant gets the value or keeps its own. `lanes`: of a
    /// swizzle, the ones after the place, else "".
    fn lane_write(&mut self, pl: &Expr, at: &[Expr], lanes: &[&str], op: Option<Op>, v: &Expr, d: usize) -> String {
        self.tmp += 1;
        let k = self.tmp;
        let mut lines = vec![];
        let mut places = self.lane_places(pl, k, &mut lines);
        for i in at {
            places = self.lane_index(places, self.gty(&pl.ty).lanes(), i, k, &mut lines);
        }
        let v = self.ex(v);
        lines.push(format!("let fledge_value{k} = {};", strip(&v)));
        for (p, c) in &places {
            for (j, l) in lanes.iter().enumerate() {
                let p = if l.is_empty() { p.clone() } else { format!("{p}.{l}") };
                let v = if l.is_empty() || lanes.len() == 1 { format!("fledge_value{k}") } else { format!("fledge_value{k}.{}", ["x", "y", "z", "w"][j]) };
                let v = match op {
                    Some(o @ (Op::Shl | Op::Shr)) => format!("{p} {} u32({v})", lower::op_sym(o)),
                    Some(o) => format!("{p} {} {v}", lower::op_sym(o)),
                    None => v,
                };
                lines.push(format!("{p} = select({p}, {v}, {c});"));
            }
        }
        lines.iter().map(|l| format!("{}{l}\n", "    ".repeat(d))).collect()
    }
    /// The places that `e` can be, each with the condition that it is the one; `lines` get the values of the indexes.
    fn lane_places(&mut self, e: &Expr, k: usize, lines: &mut Vec<String>) -> Vec<(String, String)> {
        let end = match &e.k {
            EK::Field(x, f, ..) if matches!(self.gty(&x.ty), G::M(_)) => format!("[{}]", "xyzw".find(f.as_str()).unwrap_or(0)),
            EK::Field(_, f, ..) => format!(".{}", self.fid(f)),
            _ => String::new(),
        };
        match &e.k {
            EK::Field(x, ..) => self.lane_places(x, k, lines).into_iter().map(|(p, c)| (p + &end, c)).collect(),
            EK::Index(a, i) => {
                let all = self.lane_places(a, k, lines);
                let n = match self.gty(&a.ty) {
                    G::V(_, n) | G::M(n) => n,
                    _ => 0,
                };
                self.lane_index(all, n, i, k, lines)
            }
            _ => vec![(self.ex(e), String::new())],
        }
    }
    /// The item `i` of each of the places `all`: vectors or matrices with `n` lanes, or 0 for arrays.
    fn lane_index(&mut self, all: Vec<(String, String)>, n: u8, i: &Expr, k: usize, lines: &mut Vec<String>) -> Vec<(String, String)> {
        let ix = self.ex(i);
        if !Self::moving(i) {
            return all.into_iter().map(|(p, c)| (format!("{p}[{}]", strip(&ix)), c)).collect();
        }
        let name = format!("fledge_at{k}_{}", lines.len());
        lines.push(format!("let {name} = {};", strip(&ix)));
        if n == 0 {
            return all.into_iter().map(|(p, c)| (format!("{p}[{name}]"), c)).collect();
        }
        let mut out = vec![];
        for (p, c) in all {
            for l in 0..n {
                out.push((format!("{p}[{l}]"), if c.is_empty() { format!("{name} == {l}") } else { format!("({c}) & ({name} == {l})") }));
            }
        }
        out
    }

    /// `e` as an item of an output of the mesh shader: true for a vertex, false for a triangle.
    fn mesh_item(&self, e: &Expr) -> Option<bool> {
        let EK::Index(a, _) = &e.k else { return None };
        let EK::Var(n, _) = &a.k else { return None };
        self.mesh.get(n).copied()
    }
    /// The statement that writes `v` to the item `pl` of an output of a mesh shader.
    fn mesh_write(&mut self, pl: &Expr, v: &Expr, d: usize) -> String {
        let EK::Index(_, i) = &pl.k else { unreachable!() };
        let (i, v) = (self.ex(i), self.ex(v));
        let (i, v) = (strip(&i), strip(&v));
        let (pad, mesh) = ("    ".repeat(d), &self.mesh_out);
        match (self.mesh_item(pl) == Some(true), self.msl()) {
            (true, true) => format!("{pad}fledge_mesh.set_vertex({i}, {v});\n"),
            (true, false) => format!("{pad}{mesh}.vertices[{i}] = {v};\n"),
            (false, false) => format!("{pad}{mesh}.primitives[{i}].idx = {v};\n"),
            (false, true) => {
                let t = self.numbered(|k| format!("t_{k}"));
                let j = self.own(format!("i_{}", self.tmp));
                let mut s = format!("{pad}uint3 {t} = {v};\n{pad}uint {j} = 3u * uint({i});\n");
                for (k, l) in ["x", "y", "z"].iter().enumerate() {
                    let _ = writeln!(s, "{pad}fledge_mesh.set_index({j} + {k}u, {t}.{l});");
                }
                s
            }
        }
    }

    /// A float literal of kind `k`: f32 or f16.
    fn lit_k(&self, v: f64, k: S) -> String {
        if k != S::H || matches!(self.t, Target::Glsl(_) | Target::HlslFxc(_)) {
            return self.lit_f(v);
        }
        let h = round_f16(v);
        let mut s = if h.is_finite() { format!("{:?}", h as f32) } else { format!("{}65504.0", if h < 0.0 { "-" } else { "" }) };
        if !s.contains('.') && !s.contains('e') {
            s.push_str(".0");
        }
        s.push('h');
        s
    }
    fn lit_f(&self, v: f64) -> String {
        let v32 = v as f32;
        let mut s = if v32.is_finite() { format!("{v32:?}") } else if v32.is_nan() { "(0.0 / 0.0)".into() } else { format!("{}1e39", if v32 < 0.0 { "-" } else { "" }) };
        if !s.contains('.') && !s.contains('e') && v32.is_finite() {
            s.push_str(".0");
        }
        if self.msl() && v32.is_finite() {
            s.push('f');
        }
        s
    }

    fn ex(&mut self, e: &Expr) -> String {
        let m = self.msl();
        if !self.single && matches!(e.k, EK::Bin(..) | EK::Call(_, _, _, Callee::Builtin(_))) && literals(e) {
            self.single = true;
            let s = self.ex(e);
            self.single = false;
            return s;
        }
        if !m && matches!(e.k, EK::Bin(..) | EK::Neg(_) | EK::Widen(_) | EK::Call(..)) {
            // nor does naga convert a constant of 64 bits
            let wide = |x: &Expr| self.gty(&x.ty).kind().is_some_and(S::wide);
            let cast = matches!(&e.k, EK::Call(_, _, a, _) if a.len() == 1 && wide(&a[0]) != wide(e));
            if let (EK::Call(_, _, a, _), G::V(k @ (S::F | S::H), 1), true) = (&e.k, self.gty(&e.ty), cast) {
                let math = matches!(&e.k, EK::Call(_, _, _, Callee::User(j)) if !self.p.funcs[*j].name.starts_with("shader_cvt_"));
                if let Some((v, _)) = self.whole(&a[0]).filter(|_| !math && wide(&a[0])) {
                    return self.lit_k(v as f64, k);
                }
            }
            if let Some((v, over)) = self.whole(e) {
                if over || cast {
                    return self.ex(&Expr { k: EK::Int(v), ..e.clone() });
                }
            }
        }
        match &e.k {
            EK::Int(v) => {
                if matches!(e.ty, Ty::Long) {
                    // the bits of a negative number: WGSL has no `-1u`
                    // (32 bits do not hold a larger one: naga refuses it, and nothing cuts it in silence)
                    // MSL takes a larger one for a number of 64 bits, so `NONE*2>>1` would keep the bits above: cut here
                    let far = *v > u32::MAX as i128 || *v < i32::MIN as i128;
                    format!("{}u", if m == far { *v as u32 as i128 } else { *v })
                } else if matches!(e.ty, Ty::U64) {
                    format!("{}{}", if m { *v } else { *v as u64 as i128 }, if m { "UL" } else { "lu" })
                } else if matches!(e.ty, Ty::I128) {
                    // the smallest one is no number with a minus before it: 9223372036854775808 alone is too large
                    let s = if *v == i64::MIN as i128 { format!("{}{} - 1", v + 1, if m { "L" } else { "li" }) } else { format!("{v}{}", if m { "L" } else { "li" }) };
                    if *v < 0 {
                        format!("({s})")
                    } else {
                        s
                    }
                } else if m && *v == i32::MIN as i128 {
                    // 2147483648 alone is a long of MSL
                    format!("({} - 1)", v + 1)
                } else if *v < 0 {
                    format!("({v})")
                } else {
                    v.to_string()
                }
            }
            EK::Float(v) => {
                // an f64 of GPU code is an f16 (lower.rs)
                let s = if e.ty == Ty::Float && !self.single { self.lit_k(*v, S::H) } else { self.lit_f(*v) };
                if s.starts_with('-') {
                    format!("({s})")
                } else {
                    s
                }
            }
            EK::Bool(b) => b.to_string(),
            EK::Var(n, _) => self.id(n),
            EK::Widen(x) => {
                let from = self.gty(&x.ty);
                let x = self.ex(x);
                // an i128 here is a long (rename_ty), a long is a u32
                let to = self.gty(&e.ty);
                if to.kind().is_some_and(S::wide) {
                    self.cast(&to, &from, &x)
                } else if m {
                    format!("uint({})", strip(&x))
                } else {
                    format!("u32({})", strip(&x))
                }
            }
            EK::Bin(op, ea, eb) => {
                let (mut a, mut b) = (self.ex(ea), self.ex(eb));
                // the parentheses that the order of operations makes needless, as a person writes it: a + b * c, a * b / c
                // (the same tree; the right side keeps them at the same level, a - (b - c))
                if let Some(p) = arith(*op) {
                    (a, b) = self.unparen(p, ea, a, eb, b);
                }
                // an int or u32 next to an i64 or u64 becomes one (WGSL mixes no types)
                let (ga, gb) = (self.gty(&ea.ty), self.gty(&eb.ty));
                let wide = |g: &G| g.kind().is_some_and(S::wide);
                if !matches!(op, Op::Shl | Op::Shr) && wide(&ga) != wide(&gb) && !matches!(ea.k, EK::Int(_)) && !matches!(eb.k, EK::Int(_)) {
                    if wide(&ga) {
                        b = self.cast(&ga, &gb, &b);
                    } else {
                        a = self.cast(&gb, &ga, &a);
                    }
                }
                // to WGSL a number shifted by a constant has no type, so more than 32 bits: 5<<ivec2(30, 1).x
                if !m && matches!(op, Op::Shl | Op::Shr) && ga == G::V(S::I, 1) && self.whole(ea).is_some() && self.whole(eb).is_none() && fixed(self.p, eb) {
                    a = format!("i32({})", strip(&a));
                }
                // an i64 wraps. To MSL an overflow of a long is undefined: Metal takes the sign of `i64(u)*C` for known and
                // makes a shift without the sign of a later `h>>13`. A ulong wraps
                let (long, shl) = (G::V(S::L, 1), *op == Op::Shl);
                if m && (shl && ga == long || matches!(op, Op::Add | Op::Sub | Op::Mul) && (ga == long || gb == long)) {
                    let b = if shl { b } else { format!("ulong({})", strip(&b)) };
                    return format!("long(ulong({}) {} {b})", strip(&a), lower::op_sym(*op));
                }
                let b = if !m && matches!(op, Op::Shl | Op::Shr) { self.count(&ga, eb, &b) } else { b };
                // WGSL: `&&` and `||` with a small right side that reads no memory and calls no function of the program
                // become `&` and `|`, without the branch and variable that naga writes for each short circuit. Not in
                // MSL: Metal's compiler then orders the float work of a loop like mandel's otherwise, and with fast
                // math 0.12% of its pixels came out other than those of the hand-written MSL
                if !m && matches!(op, Op::And | Op::Or) && self.plain(eb, &mut 12) {
                    let o = if *op == Op::And { "&" } else { "|" };
                    return format!("({a} {o} {b})");
                }
                format!("({a} {} {b})", lower::op_sym(*op))
            }
            EK::Neg(x) => {
                let g = self.gty(&x.ty);
                let x = self.ex(x);
                self.neg(&g, &x)
            }
            EK::Not(x) => format!("(!{})", self.ex(x)),
            EK::Inv(x) => format!("(~{})", self.ex(x)),
            EK::Field(..) if crate::check::global::global_of(e).is_some_and(|g| self.consts.contains_key(&g)) => self.consts[&crate::check::global::global_of(e).unwrap()].clone(),
            EK::Field(x, f, _, k) => {
                let base = self.ex(x);
                // a column of a matrix
                if let G::M(_) = self.gty(&x.ty) {
                    return format!("{base}[{}]", "xyzw".find(f.as_str()).unwrap_or(0));
                }
                let s = format!("{base}.{}", self.fid(f));
                if m {
                    if let Ty::Struct(i) = x.ty {
                        let g = self.gty(&self.p.structs[i].tys[*k]);
                        if self.packed.contains(&i) && matches!(g, G::V(_, 3)) {
                            return format!("{}({s})", self.g(&g));
                        }
                    }
                }
                s
            }
            // the check that a lane exists (in_lanes in lower.rs) is for the CPU
            EK::Index(a, i) if matches!(a.k, EK::Str(_)) => self.ex(i),
            // past the end, or below 0: the last texture, never a foreign descriptor
            EK::Index(a, i) if matches!(&a.k, EK::Var(v, _) if self.tables.contains_key(v)) => {
                let EK::Var(v, _) = &a.k else { unreachable!() };
                let last = self.tables[v] - 1;
                let (a, t) = (self.ex(a), if m && !self.direct { ".t" } else { "" });
                match &i.k {
                    EK::Int(k) if (0..=last as i128).contains(k) => format!("{a}{t}[{k}]"),
                    _ => {
                        let i = self.ex(i);
                        format!("{a}{t}[min({}({}), {last}u)]", if m { "uint" } else { "u32" }, strip(&i))
                    }
                }
            }
            EK::Index(a, i) => {
                let at = matches!(&a.k, EK::Var(v, _) if self.atomic.contains(v));
                let (a, i) = (self.ex(a), self.ex(i));
                match (at, m) {
                    (true, true) => format!("atomic_load_explicit({}, memory_order_relaxed)", self.at_ptr(&a, &i)),
                    (true, false) => format!("atomicLoad({})", self.at_ptr(&a, &i)),
                    _ => format!("{a}[{}]", strip(&i)),
                }
            }
            EK::Struct(_, inits) => {
                let Ty::Struct(si) = e.ty else { return "/*?*/".into() };
                let mut v: Vec<(usize, String)> = inits.iter().map(|x| (x.idx, self.ex(&x.val))).collect();
                v.sort_by_key(|x| x.0);
                let vals: Vec<String> = v.into_iter().map(|x| item(&x.1, m).to_string()).collect();
                if m {
                    format!("{}{{{}}}", self.sname(si), vals.join(", "))
                } else {
                    format!("{}({})", self.sname(si), vals.join(", "))
                }
            }
            EK::Call(_, _, args, Callee::User(j)) => {
                let name = self.p.funcs[*j].name.clone();
                if let Some(r) = name.strip_prefix("shader_") {
                    return self.helper(r, args, &e.ty);
                }
                if self.inline.contains(j) {
                    return self.inline_call(*j, args);
                }
                let callee = &self.p.funcs[*j];
                let specialized = callee.params.iter().any(|x| matches!(x.2, TyEx::Arr(_)));
                let target = if specialized {
                    let inst = buffers::call(self.p, *j, args, &self.bindings).expect("checked shader buffer arguments");
                    self.instances[&inst].clone()
                } else {
                    self.fnames.get(j).cloned().unwrap_or(name)
                };
                let a: Vec<String> = args.iter().enumerate()
                    .filter(|(i, _)| m || !specialized || !matches!(callee.params[*i].2, TyEx::Arr(_)))
                    .map(|(_, x)| item(&self.ex(x), m).to_string()).collect();
                format!("{target}({})", a.join(", "))
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                let a: Vec<String> = args.iter().map(|x| item(&self.ex(x), m).to_string()).collect();
                // the same number; in GLSL and HLSL naga reads it as an int to take its abs
                if *b == B::Abs && matches!(self.gty(&args[0].ty).kind(), Some(S::U | S::Q)) {
                    return self.ex(&args[0]);
                }
                let f = match (b, m) {
                    (B::Int, true) => "int",
                    (B::Int, false) => "i32",
                    (B::Float | B::F32, true) => "float",
                    (B::Float | B::F32, false) => "f32",
                    (B::Long, true) => "uint",
                    (B::Long, false) => "u32",
                    (B::Sqrt, _) => "sqrt",
                    (B::Floor, _) => "floor",
                    (B::Abs, _) => "abs",
                    (B::Min, _) => "min",
                    (B::Max, _) => "max",
                    _ => "/*not for the GPU*/",
                };
                // int(x) of a float keeps the range of an int on the CPU; the GPU does the same
                format!("{f}({})", a.join(", "))
            }
            _ => "/*not for the GPU*/".into(),
        }
    }

    /// The functions to write into their caller in WGSL. naga keeps each WGSL function as a SPIR-V function, with
    /// its type, parameters and call, where the compilers of Slang, and of GLSL with spirv-opt, put a small one into
    /// its caller; the MSL marks its helpers always_inline. So: a function of `let`s and a `return`, whose
    /// parameters are values, called once, in a statement that runs once (not the condition of a `while`), whose
    /// other parts have no atomic and call no function that can write a buffer or an image. Its lines go before
    /// that statement, so they run even where a short circuit or select() would skip the call: no index in them,
    /// which such a guard may keep in bounds, and no atomic or call that writes.
    fn inlined(&self, order: &[usize], entries: &HashSet<usize>) -> HashSet<usize> {
        let p = self.p;
        let shorts: HashSet<&str> = lower::ATOMICS.iter().map(|a| a.1).collect();
        let values = |j: usize| (0..p.funcs[j].params.len()).all(|i| matches!(self.gty(&p.funcs[j].locals[i]), G::V(..) | G::M(_) | G::St(_)));
        // an atomic, or a call of a function of the program that can write a buffer or an image
        let writes = |e: &Expr| {
            let mut w = false;
            lower::walk_expr(e, &mut |x| match &x.k {
                EK::Call(n, _, _, c) => match n.strip_prefix("shader_") {
                    Some(r) => w |= shorts.contains(r.split('_').next().unwrap_or("")),
                    None => w |= matches!(c, Callee::User(j) if !values(*j)),
                },
                _ => {}
            });
            w
        };
        let mut count: HashMap<usize, usize> = HashMap::new();
        let mut bad: HashSet<usize> = HashSet::new();
        fn calls(e: &Expr, out: &mut Vec<usize>) {
            lower::walk_expr(e, &mut |x| {
                if let EK::Call(n, _, _, Callee::User(j)) = &x.k {
                    if !n.starts_with("shader_") {
                        out.push(*j);
                    }
                }
            });
        }
        fn go(b: &[Stmt], count: &mut HashMap<usize, usize>, bad: &mut HashSet<usize>, writes: &dyn Fn(&Expr) -> bool) {
            for s in b {
                let mut own: Vec<&Expr> = vec![];
                let mut blocks: Vec<&[Stmt]> = vec![];
                let mut whole_bad = false;
                match &s.k {
                    SK::Let(_, _, _, _, _, v, _) => {
                        own.push(v);
                        // array(N, x) and ray queries are written apart
                        whole_bad = lower::private_array(v) || matches!(&v.k, EK::Call(c, ..) if c.starts_with("shader_rq_"));
                    }
                    SK::Assign(a, _, v) => own.extend([a, v]),
                    SK::Return(Some(v)) => own.push(v),
                    SK::Expr(v) => {
                        own.push(v);
                        // a call whose value is not used stays a call
                        if let EK::Call(_, _, _, Callee::User(j)) = &v.k {
                            bad.insert(*j);
                        }
                    }
                    SK::If(c, x, y) => {
                        own.push(c);
                        blocks.extend([&x[..], &y[..]]);
                    }
                    SK::For(_, _, x, y, body, _) => {
                        own.extend([x, y]);
                        blocks.push(body);
                    }
                    SK::While(c, body) | SK::Each(_, _, c, body, _) => {
                        own.push(c);
                        whole_bad = true;
                        blocks.push(body);
                    }
                    _ => {
                        let mut v = vec![];
                        lower::walk_stmt(s, &mut |x| calls(x, &mut v), &mut |_| {});
                        for j in v {
                            *count.entry(j).or_default() += 1;
                            bad.insert(j);
                        }
                        continue;
                    }
                }
                let mut v = vec![];
                for e in &own {
                    calls(e, &mut v);
                }
                whole_bad |= own.iter().any(|e| writes(e));
                for j in v {
                    *count.entry(j).or_default() += 1;
                    if whole_bad {
                        bad.insert(j);
                    }
                }
                for b in blocks {
                    go(b, count, bad, writes);
                }
            }
        }
        for &f in order {
            go(&p.funcs[f].body, &mut count, &mut bad, &writes);
        }
        order
            .iter()
            .copied()
            .filter(|&j| {
                let f = &p.funcs[j];
                let Some((last, lets)) = unwrapped(&f.body).split_last() else { return false };
                !entries.contains(&j)
                    && !bad.contains(&j)
                    && count.get(&j) == Some(&1)
                    && f.ret_ty != Ty::Void
                    && values(j)
                    && matches!(&last.k, SK::Return(Some(v)) if !writes(v) && !indexes(v))
                    && lets.iter().all(|s| matches!(&s.k, SK::Let(_, _, _, _, _, v, _) if !lower::private_array(v) && !writes(v) && !indexes(v) && !matches!(&v.k, EK::Call(c, ..) if c.starts_with("shader_rq_"))))
            })
            .collect()
    }
    fn calls_inline(&self, e: &Expr) -> bool {
        let mut y = false;
        lower::walk_expr(e, &mut |x| y |= matches!(&x.k, EK::Call(_, _, _, Callee::User(j)) if self.inline.contains(j)));
        y
    }
    /// A call of a function of `inline`: its parameters and lets become lets before the statement, its value is that
    /// of its `return`.
    fn inline_call(&mut self, j: usize, args: &[Expr]) -> String {
        let p = self.p;
        let f = &p.funcs[j];
        let a: Vec<String> = args.iter().map(|x| strip(&self.ex(x)).to_string()).collect();
        let locals = std::mem::replace(&mut self.locals, f.locals.clone());
        let written = std::mem::take(&mut self.written);
        let rename = std::mem::take(&mut self.rename);
        for (i, (n, _, _)) in f.params.iter().enumerate() {
            let name = self.fresh(n);
            let t = self.ty(&f.locals[i]);
            self.hoist.push(format!("let {name}: {t} = {};", a[i]));
            self.rename.insert(n.clone(), name);
        }
        let mut r = String::new();
        for s in unwrapped(&f.body) {
            match &s.k {
                SK::Let(n, _, _, _, _, v, id) => {
                    let v = self.ex(v);
                    let name = self.fresh(n);
                    let t = self.ty(&f.locals[*id]);
                    self.hoist.push(format!("let {name}: {t} = {};", strip(&v)));
                    self.rename.insert(n.clone(), name);
                }
                SK::Return(Some(v)) => r = self.ex(v),
                _ => unreachable!("inlined() takes only lets and a return"),
            }
        }
        self.locals = locals;
        self.written = written;
        self.rename = rename;
        format!("({})", strip(&r))
    }
    /// A name for a value of an inlined function: `n_1`, a name no function, struct, module variable or name of
    /// the function being written has.
    fn fresh(&mut self, n: &str) -> String {
        loop {
            self.tmp += 1;
            let x = format!("{}_{}", self.fid(n), self.tmp);
            if !self.taken(&x) && !self.names.contains(&x) {
                self.names.insert(x.clone());
                return x;
            }
        }
    }

    /// A `shader_...` function of the prelude, as an operator or a built-in of the target.
    /// Whether e is arithmetic, comparisons and math of the prelude on locals, fields and literals, in at most
    /// `budget` parts: no index (which a short circuit may guard), texture, atomic or call of the program's own.
    fn plain(&self, e: &Expr, budget: &mut i32) -> bool {
        *budget -= 1;
        if *budget < 0 {
            return false;
        }
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Var(..) => true,
            EK::Field(x, ..) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) => self.plain(x, budget),
            EK::Bin(_, a, b) => self.plain(a, budget) && self.plain(b, budget),
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                matches!(b, B::Int | B::Float | B::F32 | B::Sqrt | B::Floor | B::Abs | B::Min | B::Max) && a.iter().all(|x| self.plain(x, budget))
            }
            EK::Call(_, _, a, Callee::User(j)) => {
                let n = &self.p.funcs[*j].name;
                let Some(r) = n.strip_prefix("shader_") else { return false };
                matches!(r.split('_').next(), Some("add" | "sub" | "mul" | "div" | "rem" | "neg" | "u32" | "copy" | "i64" | "low" | "cvt" | "new" | "swz" | "fn"))
                    && a.iter().all(|x| self.plain(x, budget))
            }
            _ => false,
        }
    }

    /// The level of +, -, * or / (arith) of an operation of numbers or of vectors, None for others
    fn level(&self, e: &Expr) -> Option<u8> {
        match &e.k {
            EK::Bin(o, ..) => arith(*o),
            EK::Call(_, _, _, Callee::User(j)) => match self.p.funcs[*j].name.strip_prefix("shader_")?.split('_').next()? {
                "add" | "sub" => Some(1),
                "mul" | "div" => Some(2),
                _ => None,
            },
            _ => None,
        }
    }

    /// a and b, the two sides of an operation of level p, without the parentheses that the order of operations makes
    /// needless, as a person writes it: a + b * c, a * b / c (the same tree; the right side keeps them at the same
    /// level, a - (b - c))
    fn unparen(&self, p: u8, ea: &Expr, a: String, eb: &Expr, b: String) -> (String, String) {
        let a = if self.level(ea).is_some_and(|q| q >= p && q > 0) { strip(&a).to_string() } else { a };
        let b = if self.level(eb).is_some_and(|q| q > p && q > 0) { strip(&b).to_string() } else { b };
        (a, b)
    }

    /// `x` of type `from` as a `to`. naga writes for SPIR-V a u32 that becomes an i64 with its top bit as the sign, and an
    /// int that becomes a u64 without its sign: both go through the 64-bit type of their own sign.
    fn cast(&self, to: &G, from: &G, x: &str) -> String {
        let x = strip(x);
        // a number that is a long already
        if *to == G::V(S::L, 1) && to == from && x.strip_suffix(if self.msl() { "L" } else { "li" }).is_some_and(|n| n.bytes().all(|c| c.is_ascii_digit())) {
            return x.to_string();
        }
        let via = match (to, from) {
            (G::V(S::L, 1), G::V(S::U, 1)) if !self.msl() => "u64",
            (G::V(S::Q, 1), G::V(S::I, 1)) if !self.msl() => "i64",
            _ => return format!("{}({x})", self.g(to)),
        };
        format!("{}({via}({x}))", self.g(to))
    }

    /// The right side `e` of a shift of a `g`, written `s`. WGSL takes no constant that shifts all bits out; the language
    /// uses the low 5 bits, 6 for 64-bit types.
    fn count(&self, g: &G, e: &Expr, s: &str) -> String {
        let bits = if g.kind().is_some_and(S::wide) { 64 } else { 32 };
        match self.whole(e) {
            // `u32(3lu)` is no constant of WGSL for naga: `q >>= 3` of a u64
            Some((v, _)) if !(0..bits).contains(&v) || self.gty(&e.ty).kind().is_some_and(S::wide) => format!("{}u", v & (bits - 1)),
            // a constant that only WGSL computes: ivec2(3, 40).y
            None if fixed(self.p, e) => format!("(u32({}) & {}u)", strip(s), bits - 1),
            // SPIR-V and GLSL leave the result of a larger amount open, and naga writes the amount as it is
            None if matches!(self.t, Target::Spirv | Target::Glsl(_)) && !self.small_count(e, bits) => format!("(u32({}) & {}u)", strip(s), bits - 1),
            _ => format!("u32({})", strip(s)),
        }
    }
    /// Whether `e` is `x&15`, below `bits` whatever x is.
    fn small_count(&self, e: &Expr, bits: i128) -> bool {
        matches!(&e.k, EK::Bin(Op::BitAnd, a, b) if [a, b].iter().any(|x| self.whole(x).is_some_and(|(v, _)| (0..bits).contains(&v))))
    }

    /// `-x` of a value of type `g`: WGSL has it not for u32 and u64, where it wraps.
    fn neg(&self, g: &G, x: &str) -> String {
        match g {
            G::V(S::U | S::Q, _) if !self.msl() => format!("({}() - {x})", self.g(g)),
            G::V(S::L, 1) if self.msl() => format!("long(-ulong({}))", strip(x)),
            // `--21u` is no expression of MSL
            _ if x.starts_with('-') => format!("(-({x}))"),
            _ => format!("(-{x})"),
        }
    }

    /// The value of a constant whole number, and whether it wrapped on the way, which WGSL takes for an error in a constant.
    fn whole(&self, e: &Expr) -> Option<(i128, bool)> {
        let G::V(k @ (S::I | S::U | S::L | S::Q), 1) = self.gty(&e.ty) else { return None };
        // the value of the type with the low bits of `v`
        let wrap = |v: i128| match k {
            S::I => v as i32 as i128,
            S::U => v as u32 as i128,
            S::L => v as i64 as i128,
            _ => v as u64 as i128,
        };
        let (v, over) = match &e.k {
            EK::Int(v) => (*v, false),
            EK::Call(_, _, a, c) if a.len() == 1 && matches!(a[0].k, EK::Bool(_)) => {
                if !self.converts(c) {
                    return None;
                }
                (matches!(a[0].k, EK::Bool(true)) as i128, false)
            }
            // long(1.5)
            EK::Call(_, _, a, c) if matches!(a[..], [Expr { k: EK::Float(_), .. }]) => {
                let EK::Float(v) = a[0].k else { return None };
                if !self.converts(c) || !(0.0..2147483648.0).contains(&v) {
                    return None;
                }
                (v as i128, false)
            }
            EK::Neg(x) => self.whole(x).map(|(v, o)| (-v, o))?,
            EK::Inv(x) => {
                let (v, o) = self.whole(x)?;
                return Some((wrap(!v), o));
            }
            EK::Widen(x) => self.whole(x)?,
            // u32(-1), and the wrapping of the CPU
            EK::Call(_, _, args, Callee::User(j)) if args.len() == 1 && matches!(self.p.funcs[*j].name.as_str(), "shader_u32" | "shader_i64") || self.p.funcs[*j].name.starts_with("shader_cvt_") => self.whole(&args[0])?,
            EK::Call(_, _, args, Callee::User(j)) if self.p.funcs[*j].name.starts_with("shader_low_") => return self.whole(&args[0]),
            EK::Call(_, _, args, Callee::Builtin(B::Int | B::Long)) => self.whole(&args[0])?,
            // to WGSL `abs(1)` is a number without a type, and so without 32 bits: `abs(1)<<31` would not wrap
            EK::Call(_, _, args, Callee::Builtin(b @ (B::Abs | B::Min | B::Max))) => self.whole_fn(match b { B::Abs => "abs", B::Min => "min", _ => "max" }, args)?,
            EK::Call(_, _, args, Callee::User(j)) if self.p.funcs[*j].name.starts_with("shader_fn_") => self.whole_fn(self.p.funcs[*j].name.split('_').nth(2)?, args)?,
            EK::Bin(op, a, b) => {
                let ((b, y), (a, x)) = (self.whole(b)?, self.whole(a)?);
                let bits = if k.wide() { 64 } else { 32 };
                let shift = (b & (bits - 1)) as u32;
                let v = match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a.wrapping_mul(b),
                    Op::Div => a.checked_div(b)?,
                    Op::Rem => a.checked_rem(b)?,
                    Op::BitAnd => a & b,
                    Op::BitOr => a | b,
                    Op::BitXor => a ^ b,
                    Op::Shl => a << shift,
                    Op::Shr => a >> shift,
                    _ => return None,
                };
                (v, x || y || matches!(op, Op::Shl | Op::Shr) && b != shift as i128)
            }
            _ => return None,
        };
        Some((wrap(v), over || wrap(v) != v))
    }

    /// Is this a conversion of a number, and no function of the program?
    fn converts(&self, c: &Callee) -> bool {
        match c {
            Callee::Builtin(b) => matches!(b, B::Int | B::Long),
            Callee::User(j) => ["shader_u32", "shader_i64", "shader_cvt_"].iter().any(|x| self.p.funcs[*j].name.starts_with(x)),
            _ => false,
        }
    }
    /// `whole` of a call of `f`.
    fn whole_fn(&self, f: &str, args: &[Expr]) -> Option<(i128, bool)> {
        if let ("select", [a, b, Expr { k: EK::Bool(c), .. }]) = (f, args) {
            return self.whole(if *c { b } else { a });
        }
        let all: Vec<_> = args.iter().map(|x| self.whole(x)).collect::<Option<_>>()?;
        let v = match (f, &all[..]) {
            ("abs", [a]) => a.0.abs(),
            ("sign", [a]) => a.0.signum(),
            ("min", [a, b]) => a.0.min(b.0),
            ("max", [a, b]) => a.0.max(b.0),
            ("clamp", [x, lo, hi]) if lo.0 <= hi.0 => x.0.clamp(lo.0, hi.0),
            _ => return None,
        };
        Some((v, all.iter().any(|x| x.1)))
    }

    /// Is `e` a constant vector made of other vectors, `vec4(vec3(1.0, 0.0, 0.0), 0.0)`? naga refuses a product with a
    /// constant matrix that has such a column; with a swizzle behind it, naga takes the numbers out.
    fn nested(&self, e: &Expr) -> bool {
        fn constant(p: &Prog, e: &Expr) -> bool {
            match &e.k {
                EK::Int(_) | EK::Float(_) | EK::Bool(_) => true,
                EK::Neg(a) | EK::Widen(a) => constant(p, a),
                EK::Bin(_, a, b) => constant(p, a) && constant(p, b),
                EK::Call(_, _, args, Callee::Builtin(_)) => args.iter().all(|x| constant(p, x)),
                EK::Call(_, _, args, Callee::User(j)) => p.funcs[*j].name.starts_with("shader_") && args.iter().all(|x| constant(p, x)),
                _ => false,
            }
        }
        let EK::Call(_, _, args, Callee::User(j)) = &e.k else { return false };
        self.p.funcs[*j].name.starts_with("shader_new_") && args.iter().any(|x| self.gty(&x.ty).lanes() > 1) && constant(self.p, e)
    }

    fn helper(&mut self, r: &str, args: &[Expr], ty: &Ty) -> String {
        let m = self.msl();
        let parts: Vec<&str> = r.split('_').collect();
        let a: Vec<String> = args.iter().map(|x| self.ex(x)).collect();
        let tys: Vec<G> = args.iter().map(|x| self.gty(&x.ty)).collect();
        let res = self.gty(ty);
        let st = |x: &String| item(x, m).to_string();
        match parts[0] {
            "add" | "sub" | "mul" | "div" | "rem" => {
                let o = match parts[0] {
                    "add" => "+",
                    "sub" => "-",
                    "mul" => "*",
                    "div" => "/",
                    _ => "%",
                };
                let p = if matches!(o, "+" | "-") { 1 } else { 2 };
                let (l, r) = if o == "%" { (a[0].clone(), a[1].clone()) } else { self.unparen(p, &args[0], a[0].clone(), &args[1], a[1].clone()) };
                format!("({l} {o} {r})")
            }
            "neg" => self.neg(&tys[0], &a[0]),
            // wrapping, rounding and reading of the CPU: the GPU does them by itself
            "u32" | "copy" | "i64" | "rd" | "wr" | "hr" | "low" => a[0].clone(),
            "cvt" => self.cast(&res, &tys[0], &a[0]),
            "new" => {
                let t = self.g(&res);
                let k = res.kind().unwrap();
                if let G::M(n) = res {
                    if tys.len() == 1 && !m {
                        let s = st(&a[0]);
                        let all: Vec<String> = (0..n * n).map(|i| if i % (n + 1) == 0 { s.clone() } else { "0.0".into() }).collect();
                        return format!("{t}({})", all.join(", "));
                    }
                    let columns: Vec<String> = a.iter().zip(args).map(|(x, e)| if !m && self.nested(e) { format!("{}.{}", st(x), &"xyzw"[..n as usize]) } else { st(x) }).collect();
                    return format!("{t}({})", columns.join(", "));
                }
                // arguments of another kind are converted first
                let conv: Vec<String> = a
                    .iter()
                    .zip(&tys)
                    .map(|(x, g)| if g.kind() == Some(k) || matches!(args[0].k, EK::Int(_) | EK::Float(_)) && false { st(x) } else { format!("{}({})", self.g(&g.with(k)), st(x)) })
                    .collect();
                let conv: Vec<String> = conv
                    .into_iter()
                    .zip(&tys)
                    .zip(args)
                    .map(|((c, g), x)| match (&x.k, k) {
                        _ if g.kind() == Some(k) => c,
                        // naga converts no constant of 64 bits
                        (_, S::I | S::U) if !m && g.kind().is_some_and(S::wide) && self.whole(x).is_some() => {
                            let v = self.whole(x).unwrap().0;
                            if k == S::I { format!("i32({})", v as i32) } else { format!("{}u", v as u32) }
                        }
                        (_, S::F | S::H) if !m && g.kind().is_some_and(S::wide) && self.whole(x).is_some() => self.lit_k(self.whole(x).unwrap().0 as f64, k),
                        (EK::Int(v), S::F | S::H) => self.lit_k(*v as f64, k),
                        (EK::Float(v), S::H) => self.lit_k(*v, k),
                        _ => c,
                    })
                    .collect();
                format!("{t}({})", conv.join(", "))
            }
            "swz" => format!("{}.{}", a[0], parts[2]),
            "rq" => match (parts[1], m) {
                ("next", true) => format!("{}.next()", a[0]),
                ("next", false) => format!("rayQueryProceed(&{})", a[0]),
                ("cand", true) => format!("fledge_rq_candidate({})", a[0]),
                ("cand", false) => format!("fledge_hit(rayQueryGetCandidateIntersection(&{}))", a[0]),
                ("hit", true) => format!("fledge_rq_committed({})", a[0]),
                ("hit", false) => format!("fledge_hit(rayQueryGetCommittedIntersection(&{}))", a[0]),
                _ => format!("/*{r}*/"),
            },
            // Metal only: the other targets refuse draw_commands before they get here
            "draw" => {
                let n = |i: usize| if tys[i] == U1 || matches!(args[i].k, EK::Int(_)) { st(&a[i]) } else { format!("uint({})", st(&a[i])) };
                let c = format!("render_command({}.commands, {})", a[0], n(1));
                let all = |from: usize| (from..a.len()).map(n).collect::<Vec<_>>().join(", ");
                // the name of a generic function ends in its types: vertex[vec4]
                match parts[1].split('[').next().unwrap_or("") {
                    "reset" => format!("{c}.reset()"),
                    "indexed" => format!("{c}.draw_indexed_primitives(primitive_type::triangle, {}, {} + {}, {}, {}, {})", n(3), a[2], n(5), n(4), st(&a[6]), n(7)),
                    stage => format!("{c}.set_{stage}_buffer(reinterpret_cast<const device uchar*>({}) + {})", a[2], all(3)),
                }
            }
            "addr" => match (parts[1], m) {
                ("null", true) => format!("({} == 0)", a[0]),
                ("null", false) => format!("all({} == vec2<u32>(0u, 0u))", a[0]),
                (t, true) => format!("reinterpret_cast<const device {}*>({})[{}]", if t == "u32" { "uint" } else { "float" }, st(&a[0]), st(&a[1])),
                (t, false) => {
                    let i = if tys[1] == U1 { st(&a[1]) } else { format!("u32({})", st(&a[1])) };
                    let v = format!("fledge_at_address({}, {i})", st(&a[0]));
                    if t == "u32" { v } else { format!("bitcast<f32>({v})") }
                }
            },
            "at" => format!("{}[{}]", a[0], st(&a[1])),
            "fn" => {
                let f = parts[1];
                // spread scalars over the lanes where the target asks for it
                let wide = tys.iter().max_by_key(|t| t.lanes()).cloned().unwrap_or(F1);
                let spread = |e: &mut Self, i: usize| -> String {
                    if tys[i].is_scalar() && wide.is_vec() && !(f == "mix" && i == 2) && !(f == "select" && i == 2) && !matches!(f, "refract") {
                        format!("{}({})", e.g(&wide.with(tys[i].kind().unwrap())), st(&a[i]))
                    } else {
                        st(&a[i])
                    }
                };
                let fixed = !m && args.iter().all(constant);
                // naga stops at a select of constants that are made of other vectors: one lane at a time
                if fixed && f == "select" && wide.is_vec() {
                    let lane = |i: usize, l: char| if tys[i].is_scalar() { st(&a[i]) } else { format!("{}.{l}", a[i]) };
                    let lanes: Vec<String> = "xyzw".chars().take(wide.lanes() as usize).map(|l| format!("select({}, {}, {})", lane(0, l), lane(1, l), lane(2, l))).collect();
                    return format!("{}({})", self.g(&res), lanes.join(", "));
                }
                let mut args: Vec<String> = (0..a.len()).map(|i| spread(self, i)).collect();
                // it does not compute these, and refuses literals without a type in them
                if fixed && matches!(f, "mix" | "smoothstep") && wide == F1 {
                    args[0] = format!("f32({})", args[0]);
                }
                let j = args.join(", ");
                let kind = wide.kind();
                let unsigned = kind == Some(S::U);
                match (f, m) {
                    // of numbers without a type it would be one too, see whole
                    ("select" | "clamp", false) if fixed && res == I1 => format!("i32({f}({j}))"),
                    // no u32 is below 0; WGSL has no sign for it
                    ("abs", _) if unsigned => a[0].clone(),
                    ("sign", _) if unsigned => format!("min({j}, {}(1))", self.g(&wide)),
                    // Metal has sign for floats only
                    ("sign", true) if kind == Some(S::I) => format!("clamp({j}, {0}(-1), {0}(1))", self.g(&wide)),
                    ("inversesqrt", true) => format!("rsqrt({j})"),
                    ("inversesqrt", false) => format!("inverseSqrt({j})"),
                    ("faceforward", false) => format!("faceForward({j})"),
                    // pow of a negative base is undefined in WGSL, GLSL and HLSL; Metal's powr is that pow, and faster
                    ("pow", true) => format!("powr({j})"),
                    ("radians", _) => format!("({} * {})", a[0], self.lit_k(std::f64::consts::PI / 180.0, wide.kind().unwrap_or(S::F))),
                    ("degrees", _) => format!("({} * {})", a[0], self.lit_k(180.0 / std::f64::consts::PI, wide.kind().unwrap_or(S::F))),
                    ("length", _) if tys[0].is_scalar() => format!("abs({j})"),
                    ("distance", _) if tys[0].is_scalar() => format!("abs({} - {})", a[0], a[1]),
                    ("normalize", _) if tys[0].is_scalar() => format!("sign({j})"),
                    _ => format!("{f}({j})"),
                }
            }
            "x" => {
                let f = parts[1];
                let j = a.iter().map(st).collect::<Vec<_>>().join(", ");
                let bc = |e: &Self, s: S| e.g(&res.with(s));
                match (f, m) {
                    ("sgadd", true) => format!("simd_sum({j})"),
                    ("sgadd", false) => format!("subgroupAdd({j})"),
                    ("sgincl", true) => format!("simd_prefix_inclusive_sum({j})"),
                    ("sgincl", false) => format!("subgroupInclusiveAdd({j})"),
                    ("sgexcl", true) => format!("simd_prefix_exclusive_sum({j})"),
                    ("sgexcl", false) => format!("subgroupExclusiveAdd({j})"),
                    ("sgmin", true) => format!("simd_min({j})"),
                    ("sgmin", false) => format!("subgroupMin({j})"),
                    ("sgmax", true) => format!("simd_max({j})"),
                    ("sgmax", false) => format!("subgroupMax({j})"),
                    ("sgshuffle", true) => format!("simd_shuffle({}, ushort({}))", st(&a[0]), st(&a[1])),
                    ("sgshuffle", false) => format!("subgroupShuffle({}, u32({}))", st(&a[0]), st(&a[1])),
                    ("sgbcast", true) => format!("simd_broadcast({}, ushort({}))", st(&a[0]), st(&a[1])),
                    // WGSL's broadcast takes a constant lane
                    ("sgbcast", false) => match args[1].k {
                        EK::Int(v) => format!("subgroupBroadcast({}, {v}u)", st(&a[0])),
                        _ => format!("subgroupShuffle({}, u32({}))", st(&a[0]), st(&a[1])),
                    },
                    ("bcf", true) => format!("as_type<{}>({j})", bc(self, S::F)),
                    ("bcu", true) => format!("as_type<{}>({j})", bc(self, S::U)),
                    ("bci", true) => format!("as_type<{}>({j})", bc(self, S::I)),
                    ("bcf", false) => format!("bitcast<{}>({j})", bc(self, S::F)),
                    ("bcu", false) => format!("bitcast<{}>({j})", bc(self, S::U)),
                    ("bci", false) => format!("bitcast<{}>({j})", bc(self, S::I)),
                    ("popc", true) => format!("popcount({j})"),
                    ("popc", false) => format!("countOneBits({j})"),
                    ("clz", true) => format!("clz({j})"),
                    // in GLSL ES 3.00 naga takes the logarithm of a float for it, which has 24 bits of the number only
                    ("clz", false) if matches!(self.t, Target::Glsl(_)) => {
                        let u = bc(self, S::U);
                        let n = format!("{u}(31u) - firstLeadingBit({u}({j}))");
                        if res.kind() == Some(S::U) { format!("({n})") } else { format!("{}({n})", self.g(&res)) }
                    }
                    ("clz", false) => format!("countLeadingZeros({j})"),
                    ("ctz", true) => format!("ctz({j})"),
                    ("ctz", false) => format!("countTrailingZeros({j})"),
                    ("rev", true) => format!("reverse_bits({j})"),
                    ("rev", false) => format!("reverseBits({j})"),
                    ("gather", _) => {
                        let EK::Int(c) = args[3].k else { unreachable!() };
                        if m {
                            format!("{}.gather({}, {}, int2(0), component::{})", a[0], st(&a[1]), st(&a[2]), ["x", "y", "z", "w"][c as usize])
                        } else {
                            format!("textureGather({c}, {}, {}, {})", a[0], st(&a[1]), st(&a[2]))
                        }
                    }
                    // texture2d_array: the layer before the level
                    ("lod", true) if tys[0] == G::TexArr => format!("{}.sample({}, {}, uint({}), level({}))", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4])),
                    ("lod", false) if tys[0] == G::TexArr => format!("textureSampleLevel({}, {}, {}, {}, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4])),
                    ("lod", true) => format!("{}.sample({}, {}, level({}))", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("lod", false) => format!("textureSampleLevel({}, {}, {}, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    (d, _) if lower::DERIV.contains(&d) => {
                        let f = match (d, m) {
                            ("ddx" | "ddxf" | "ddxc", true) => "dfdx",
                            ("ddy" | "ddyf" | "ddyc", true) => "dfdy",
                            (_, true) => "fwidth",
                            ("ddx", false) => "dpdx",
                            ("ddy", false) => "dpdy",
                            ("fw", false) => "fwidth",
                            ("ddxf", false) => "dpdxFine",
                            ("ddyf", false) => "dpdyFine",
                            ("ddxc", false) => "dpdxCoarse",
                            ("ddyc", false) => "dpdyCoarse",
                            ("fwf", false) => "fwidthFine",
                            _ => "fwidthCoarse",
                        };
                        format!("{f}({j})")
                    }
                    (o, _) if o.starts_with("at") => self.atomic_op(o, args, true),
                    _ => format!("/*{r}*/"),
                }
            }
            "tex" => {
                let t = &tys[0];
                let arr = matches!(t, G::TexArr | G::DepthArr);
                let j = a.iter().map(st).collect::<Vec<_>>().join(", ");
                match (parts[1], m) {
                    // a fragment shader takes the level from the neighbouring pixels (uniformity.rs), other stages level 0
                    ("sample", true) if self.auto && arr => format!("{}.sample({}, {}, uint({}))", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("sample", true) if self.auto => format!("{}.sample({}, {})", a[0], st(&a[1]), st(&a[2])),
                    ("sample", false) if self.auto => format!("textureSample({j})"),
                    ("bias", true) if arr => format!("{}.sample({}, {}, uint({}), bias({}))", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4])),
                    ("bias", true) => format!("{}.sample({}, {}, bias({}))", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("bias", false) => format!("textureSampleBias({j})"),
                    ("grad", true) if arr => format!("{}.sample({}, {}, uint({}), gradient2d({}, {}))", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4]), st(&a[5])),
                    ("grad", true) => format!("{}.sample({}, {}, gradient{}d({}, {}))", a[0], st(&a[1]), st(&a[2]), if *t == G::Tex3 { 3 } else { 2 }, st(&a[3]), st(&a[4])),
                    ("grad", false) => format!("textureSampleGrad({j})"),
                    ("sample", true) if arr => format!("{}.sample({}, {}, uint({}), level(0.0f))", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("sample", false) if arr => format!("textureSampleLevel({}, {}, {}, {}, 0.0)", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("sample", true) => format!("{}.sample({}, {}, level(0.0f))", a[0], st(&a[1]), st(&a[2])),
                    ("sample", false) => format!("textureSampleLevel({}, {}, {}, 0.0)", a[0], st(&a[1]), st(&a[2])),
                    ("sampleoff", true) if self.auto => format!("{}.sample({}, {}, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("sampleoff", false) if self.auto => format!("textureSample({j})"),
                    ("sampleoff", true) => format!("{}.sample({}, {}, level(0.0f), {})", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("sampleoff", false) => format!("textureSampleLevel({}, {}, {}, 0.0, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("cmp", true) if arr => format!("{}.sample_compare({}, {}, uint({}), {}, level(0))", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4])),
                    ("cmp", false) if arr => format!("textureSampleCompareLevel({}, {}, {}, {}, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3]), st(&a[4])),
                    ("cmp", true) => format!("{}.sample_compare({}, {}, {}, level(0))", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("cmp", false) => format!("textureSampleCompareLevel({}, {}, {}, {})", a[0], st(&a[1]), st(&a[2]), st(&a[3])),
                    ("load", true) if arr => format!("{}.read(uint2({}), uint({}))", a[0], st(&a[1]), st(&a[2])),
                    ("load", false) if arr => format!("textureLoad({}, {}, {}, 0)", a[0], st(&a[1]), st(&a[2])),
                    ("load", true) if *t == G::Tex3 => format!("{}.read(uint3({}))", a[0], st(&a[1])),
                    ("load", true) => format!("{}.read(uint2({}))", a[0], st(&a[1])),
                    ("load", false) if *t == G::Img => format!("textureLoad({}, {})", a[0], st(&a[1])),
                    ("load", false) => format!("textureLoad({}, {}, 0)", a[0], st(&a[1])),
                    ("size", true) if *t == G::Tex3 => format!("int3(int({0}.get_width()), int({0}.get_height()), int({0}.get_depth()))", a[0]),
                    ("size", false) if *t == G::Tex3 => format!("vec3<i32>(textureDimensions({}))", a[0]),
                    ("size", true) => format!("int2(int({0}.get_width()), int({0}.get_height()))", a[0]),
                    ("size", false) => format!("vec2<i32>(textureDimensions({}))", a[0]),
                    ("layers", true) => format!("int({}.get_array_size())", a[0]),
                    ("layers", false) => format!("i32(textureNumLayers({}))", a[0]),
                    _ => "/*?*/".into(),
                }
            }
            _ => format!("/*{r}*/"),
        }
    }
}

/// Most vertices and triangles of a mesh shader: the sizes of its @vertices and @triangles.
fn mesh_sizes(en: &Entry) -> (u32, u32) {
    let mut r = (0, 0);
    for x in &en.params {
        match x.kind {
            PKind::MeshVerts(n) => r.0 = n,
            PKind::MeshTris(n) => r.1 = n,
            _ => {}
        }
    }
    r
}

/// A field of the struct `g`, or of one in it, that no GPU has a type for: a text, an array, a map, an enum, `T?`.
fn cpu_field(p: &Prog, structs: &HashMap<String, Vec<(String, G)>>, g: &G, deep: usize) -> Option<(Span, String)> {
    use crate::ast::TyEx;
    fn lacks(p: &Prog, t: &TyEx) -> bool {
        match t {
            // a synonym such as i32, or a name that the checker reports
            TyEx::Name(n, _) => {
                let n = n.rsplit('.').next().unwrap();
                // a struct of this name may stand in one file and an enum in another
                n == "str" || p.enums.iter().any(|e| e.name == n) && !p.structs.iter().any(|s| s.name == n)
            }
            TyEx::Gen(_, _, a) => a.iter().any(|t| lacks(p, t)),
            _ => true,
        }
    }
    let G::St(n) = g else { return None };
    let s = p.structs.iter().find(|s| s.name == *n).filter(|_| deep < 50)?; // a struct in itself is FDG0013
    s.fields.iter().zip(structs.get(n)?).find_map(|(f, (_, g))| match g {
        G::V(..) | G::M(_) => None,
        G::St(_) => cpu_field(p, structs, g, deep + 1),
        G::Arr(t, _) => cpu_field(p, structs, t, deep + 1),
        G::Other if !lacks(p, &f.2) => None,
        _ => Some((f.1, format!("`{}` of type `{}`", f.0, crate::parser::show_ty(&f.2)))),
    })
}

/// Does `g` hold an f16, also in a field of a struct?
fn has_half(g: &G, structs: &HashMap<String, Vec<(String, G)>>) -> bool {
    match g {
        G::V(S::H, _) => true,
        G::Buf(t) | G::Arr(t, _) => has_half(t, structs),
        G::St(n) => structs.get(n).is_some_and(|fs| fs.iter().any(|f| has_half(&f.1, structs))),
        _ => false,
    }
}

/// Does this WGSL use f16: the type, or a literal such as 0.5h?
pub fn uses_f16(w: &str) -> bool {
    w.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').any(|x| x == "f16" || (x.len() > 1 && x.ends_with('h') && x[..x.len() - 1].bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b'e')))
}

/// `x` without the outer parentheses that `ex` puts around operators.
/// The level of +, -, * and / (and of a comparison, 0, as a parent only), for leaving out parentheses: higher binds
/// first. None for the others, whose parentheses stay.
fn arith(op: Op) -> Option<u8> {
    match op {
        Op::Mul | Op::Div => Some(2),
        Op::Add | Op::Sub => Some(1),
        Op::Lt | Op::Le | Op::Gt | Op::Ge => Some(0),
        _ => None,
    }
}

/// Does `e` have only literals in it, through vectors and structs too?
fn fixed(p: &Prog, e: &Expr) -> bool {
    let mut all = true;
    lower::walk_expr(e, &mut |x| {
        all &= match &x.k {
            EK::Var(..) | EK::Index(..) => false,
            EK::Call(_, _, _, Callee::User(j)) => p.funcs[*j].name.starts_with("shader_"),
            _ => true,
        }
    });
    all
}
fn strip(x: &str) -> &str {
    if x.starts_with('(') && x.ends_with(')') {
        let inner = &x[1..x.len() - 1];
        let mut depth = 0i32;
        for c in inner.chars() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        return x;
                    }
                }
                _ => {}
            }
        }
        if depth == 0 {
            return inner;
        }
    }
    x
}

/// `x` as one of several arguments. WGSL reads `f(a < b, c > d)` as `f(a<b, c> d)`, so there `(a < b)` keeps its
/// parentheses.
fn item(x: &str, msl: bool) -> &str {
    let s = strip(x);
    let mut depth = 0i32;
    let less = s.as_bytes().windows(3).any(|w| {
        depth += (w[0] == b'(') as i32 - (w[0] == b')') as i32;
        depth == 0 && w == b" < "
    });
    if less && !msl {
        x
    } else {
        s
    }
}

/// Is `s` a jump, or an `if` whose both branches end in one?
fn leaves(s: &Stmt) -> bool {
    let ends = |b: &[Stmt]| b.iter().any(leaves);
    match &s.k {
        SK::Return(_) | SK::Break | SK::Continue => true,
        _ if always(s).is_some() => always(s).is_some_and(ends),
        SK::If(_, a, b) => ends(a) && ends(b),
        _ => false,
    }
}

/// Is no variable in `e`? The compilers of WGSL compute such an expression.
fn constant(e: &Expr) -> bool {
    let mut yes = true;
    lower::walk_expr(e, &mut |x| yes &= !matches!(x.k, EK::Var(..)));
    yes
}

/// Is `e` made of literals, operators and built-ins alone? Then the checker gave its floats the type f64, as nothing
/// next to them says f32. An f16 (an f64 too, src/shader/lower.rs) always has a variable or a `shader_` function.
fn literals(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) => true,
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) => literals(x),
        EK::Bin(_, a, b) => literals(a) && literals(b),
        EK::Call(_, _, a, Callee::Builtin(_)) => a.iter().all(literals),
        _ => false,
    }
}

/// The body of `if true { ... }`, which `unchecked { ... }` is too (src/wrap.rs), or of the `else` of `if false`. Written as a block alone, so that a
/// `return` in it counts for the function. Not for `discard()`, which src/shader/lower.rs makes.
fn always(s: &Stmt) -> Option<&[Stmt]> {
    match &s.k {
        SK::If(Expr { k: EK::Bool(true), .. }, a, _) => match a.first().map(|s| &s.k) {
            Some(SK::Expr(Expr { k: EK::Call(n, ..), .. })) if n == "shader_x_discard" => None,
            _ => Some(a),
        },
        SK::If(Expr { k: EK::Bool(false), .. }, _, b) if !b.is_empty() => Some(b),
        _ => None,
    }
}
