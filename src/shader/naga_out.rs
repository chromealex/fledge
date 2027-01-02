//! SPIR-V and HLSL, from the WGSL of emit.rs through naga, the shader translator of wgpu. naga also
//! validates that WGSL, so a mistake of the Fledge compiler shows here, not in a driver.

use super::emit::{Made, PKind};

fn module(wgsl: &str) -> Result<(naga::Module, naga::valid::ModuleInfo), String> {
    module_with(wgsl, |_| ())
}

/// WGSL refuses a constant that is infinite, not a number or outside of the range of a function: `1.0/0.0`, `sqrt(-1.0)`.
/// That is a mistake of the program or a value that only MSL has, not one of the compiler.
fn refused(wgsl: &str, message: &str, at: Option<usize>) -> Option<String> {
    let known = ["overflowed", "out of valid range", "is infinite", "is NaN", "is greater than `high`", "cannot represent the abstract value", "division by zero"];
    let message = known.iter().any(|k| message.contains(k)).then_some(message)?;
    let at = at.filter(|&i| wgsl.is_char_boundary(i))?;
    let line = wgsl[..at].rsplit('\n').next()?.len();
    let line = wgsl[at - line..].lines().next()?.trim();
    let name = wgsl[..at].rfind("\nfn ").and_then(|i| wgsl[i + 4..].split('(').next()).unwrap_or("a constant");
    let tip = if message.contains("by zero") { "" } else { "; use a finite value in the range, such as 3.4e38 for infinity, or --target msl" };
    Some(format!("FDG0023: `{name}`: a constant in `{line}` has no value in WGSL, from which SPIR-V, HLSL and GLSL are made too ({message}){tip}"))
}

/// The module of the WGSL after `change`
fn module_with(wgsl: &str, change: impl FnOnce(&mut naga::Module)) -> Result<(naga::Module, naga::valid::ModuleInfo), String> {
    let mut m = naga::front::wgsl::parse_str(wgsl).map_err(|e| {
        refused(wgsl, e.message(), e.location(wgsl).map(|l| l.offset as usize)).unwrap_or_else(|| format!("internal error: the WGSL written is wrong:\n{}\n{wgsl}", e.emit_to_string(wgsl)))
    })?;
    change(&mut m);
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::SUBGROUP
            | naga::valid::Capabilities::SHADER_INT64
            | naga::valid::Capabilities::SHADER_FLOAT16
            | naga::valid::Capabilities::RAY_QUERY
            | naga::valid::Capabilities::MESH_SHADER
            | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY
            | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY_NON_UNIFORM_INDEXING,
    );
    v.subgroup_stages(naga::valid::ShaderStages::COMPUTE | naga::valid::ShaderStages::FRAGMENT);
    v.subgroup_operations(naga::valid::SubgroupOperationSet::all());
    let info = v
        .validate(&m)
        .map_err(|e| {
            let text = e.emit_to_string(wgsl);
            let refused = text.contains("Division by zero").then(|| refused(wgsl, "division by zero", e.location(wgsl).map(|l| l.offset as usize))).flatten();
            refused.unwrap_or_else(|| format!("internal error: the WGSL written does not validate:\n{text}\n{wgsl}"))
        })?;
    Ok((m, info))
}

/// Does the WGSL use 64-bit integers, which WebGPU does not have (naga takes them for SPIR-V and HLSL)?
pub fn wide(wgsl: &str) -> bool {
    wgsl.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == "i64" || w == "u64" || ((w.ends_with("li") || w.ends_with("lu")) && w[..w.len() - 2].bytes().all(|b| b.is_ascii_digit()) && w.len() > 2))
}

pub fn validate(wgsl: &str) -> Result<(), String> {
    if wide(wgsl) {
        return Err("FDG0023: WGSL (WebGPU) has no 64-bit integers (long, u64); use --target msl, spirv or hlsl".into());
    }
    module(wgsl).map(|_| ())
}

#[cfg(not(no_spirv))]
pub fn spirv(wgsl: &str, entry_main: bool) -> Result<Vec<u8>, String> {
    let (mut m, info) = module(wgsl)?;
    if entry_main {
        let [entry] = m.entry_points.as_mut_slice() else {
            return Err("--entry-main needs one shader entry".into());
        };
        entry.name = "main".into();
    }
    let mut opt = naga::back::spv::Options::default();
    // mesh shaders (SPV_EXT_mesh_shader) need SPIR-V 1.4
    opt.lang_version = if wgsl.contains("enable wgpu_mesh_shader;") { (1, 4) } else { (1, 3) };
    // as in Fledge's MSL: an index or a pixel outside is undefined on the GPU (spec/shaders.md), not clamped
    let u = naga::proc::BoundsCheckPolicy::Unchecked;
    opt.bounds_check_policies = naga::proc::BoundsCheckPolicies { index: u, buffer: u, image_load: u, binding_array: u };
    // nor are loops bounded (a counter in every loop) or workgroup memory set to zero first, as in the MSL
    opt.force_loop_bounding = false;
    opt.zero_initialize_workgroup_memory = naga::back::spv::ZeroInitializeWorkgroupMemoryMode::None;
    let mut words = naga::back::spv::write_vec(&m, &info, &opt, None).map_err(|e| format!("SPIR-V: {e}"))?;
    // naga writes a != b of floats as OpFOrdNotEqual (182), false for a NaN: x != x would never find one. The
    // unordered one (183) is what every other target and the CPU do.
    let mut at = 5;
    while at < words.len() {
        if words[at] & 0xffff == 182 {
            words[at] += 1;
        }
        at += (words[at] >> 16).max(1) as usize;
    }
    // naga declares ShaderNonUniform, but not what an index into an array of textures needs besides: the capabilities
    // SampledImageArrayDynamicIndexing (29) and, with a NonUniform index, SampledImageArrayNonUniformIndexing (5307).
    // OpCapability (17) has 2 words; the capabilities come first, after the 5 words of the header.
    if wgsl.contains("enable wgpu_binding_array;") {
        const CAPABILITY: u32 = 2 << 16 | 17;
        let non_uniform = words[5..].chunks(2).take_while(|c| c[0] == CAPABILITY).any(|c| c[1] == 5301);
        words.splice(5..5, [CAPABILITY, 29].into_iter().chain(if non_uniform { vec![CAPABILITY, 5307] } else { vec![] }));
    }
    if wgsl.contains(super::emit::WGSL_ADDR) {
        words = addresses(&words)?;
    }
    Ok(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

#[cfg(not(no_spirv))]
/// Gives `fledge_at_address` of emit.rs its body, the read of a u32 at a 64-bit address, and the module what that
/// needs: naga has no buffer references (SPV_KHR_physical_storage_buffer).
fn addresses(words: &[u32]) -> Result<Vec<u32>, String> {
    let op = |code: u32, args: &[u32]| {
        let mut v = vec![(args.len() as u32 + 1) << 16 | code];
        v.extend(args);
        v
    };
    let mut all: Vec<&[u32]> = vec![];
    let mut at = 5;
    while at < words.len() {
        let n = (words[at] >> 16) as usize;
        all.push(words.get(at..at + n).filter(|w| !w.is_empty()).ok_or("internal error: SPIR-V cut off")?);
        at += n;
    }
    let code = |w: &[u32]| w[0] & 0xffff;
    const CAPABILITY: u32 = 17;
    const MEMORY_MODEL: u32 = 14;
    const CONSTANT: u32 = 43;
    const FUNCTION: u32 = 54;
    const PARAMETER: u32 = 55;
    const LABEL: u32 = 248;
    let lost = || "internal error: no fledge_at_address in the SPIR-V".to_string();
    let constant = |v: u32| all.iter().find(|w| code(w) == CONSTANT && w.len() == 4 && w[3] == v).map(|w| w[2]).ok_or_else(lost);
    let marks = [constant(1182033991)?, constant(2773105427)?];
    let starts: Vec<usize> = (0..all.len()).filter(|&i| code(all[i]) == FUNCTION).collect();
    let end = |s: usize| (s..all.len()).find(|&i| code(all[i]) == 56).unwrap_or(all.len());
    let f = *starts.iter().find(|&&s| marks.iter().all(|m| all[s..end(s)].iter().any(|w| w.len() > 3 && w[3..].contains(m)))).ok_or_else(lost)?;
    let (uint, params) = (all[f][1], (f..end(f)).filter(|&i| code(all[i]) == PARAMETER).map(|i| all[i][2]).collect::<Vec<_>>());
    let label = (f..end(f)).find(|&i| code(all[i]) == LABEL).ok_or_else(lost)?;
    let [address, index] = params[..] else { return Err(lost()) };
    let mut bound = words[3];
    let mut id = || {
        bound += 1;
        bound - 1
    };
    let [array, block, to_block, to_uint, zero, base, place, value] = std::array::from_fn(|_| id());
    // decorations stand before the first type, constant or variable; OpLine, OpUndef and all below 19 do not
    let types = (0..f).find(|&i| (19..=59).contains(&code(all[i])) && code(all[i]) != 54).ok_or_else(lost)?;
    let mut out = words[..5].to_vec();
    for (i, w) in all.iter().enumerate() {
        if i > 0 && code(all[i - 1]) == CAPABILITY && code(w) != CAPABILITY {
            out.extend(op(CAPABILITY, &[5347])); // PhysicalStorageBufferAddresses
            let name = b"SPV_KHR_physical_storage_buffer\0";
            out.extend(op(10, &name.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>()));
        }
        if i == types {
            out.extend(op(71, &[array, 6, 4])); // ArrayStride 4
            out.extend(op(71, &[block, 2])); // Block
            out.extend(op(72, &[block, 0, 35, 0])); // Offset 0
            out.extend(op(72, &[block, 0, 24])); // NonWritable
        }
        if i == starts[0] {
            const PHYSICAL: u32 = 5349;
            out.extend(op(29, &[array, uint]));
            out.extend(op(30, &[block, array]));
            out.extend(op(32, &[to_block, PHYSICAL, block]));
            out.extend(op(32, &[to_uint, PHYSICAL, uint]));
            out.extend(op(CONSTANT, &[uint, zero, 0]));
        }
        if code(w) == MEMORY_MODEL {
            out.extend(op(MEMORY_MODEL, &[5348, w[2]])); // PhysicalStorageBuffer64
        } else if i <= label || i >= end(f) {
            out.extend(*w);
        }
        if i == label {
            out.extend(op(124, &[to_block, base, address])); // OpBitcast of the uvec2
            out.extend(op(65, &[to_uint, place, base, zero, index]));
            out.extend(op(61, &[uint, value, place, 2, 4])); // Aligned 4
            out.extend(op(254, &[value]));
        }
    }
    out[3] = bound;
    Ok(out)
}

#[cfg(not(no_hlsl))]
/// Constant tables with plain lists: naga calls a function that returns an array, which glslang takes for recursion.
fn tables(hlsl: &str) -> String {
    let list = |l: &str| {
        let (decl, call) = l.strip_prefix("static const ")?.split_once(" = Constructarray")?;
        let items = call.split_once('(')?.1.strip_suffix(");")?;
        Some(format!("static const {decl} = {{{items}}};\n"))
    };
    hlsl.lines().map(|l| list(l).unwrap_or_else(|| format!("{l}\n"))).collect()
}

#[cfg(not(no_hlsl))]
pub fn hlsl(wgsl: &str) -> Result<String, String> {
    let (m, info) = module(wgsl)?;
    let mut opt = naga::back::hlsl::Options::default();
    // f16 needs shader model 6.2 (and dxc -enable-16bit-types), ray queries 6.5 (DXR 1.1), mesh shaders 6.5
    use naga::back::hlsl::ShaderModel;
    opt.shader_model = if wgsl.contains("enable wgpu_ray_query;") || wgsl.contains("enable wgpu_mesh_shader;") {
        ShaderModel::V6_5
    } else if super::emit::uses_f16(wgsl) {
        ShaderModel::V6_2
    } else {
        ShaderModel::V6_0
    };
    // as for SPIR-V: no bounds checks, loop counters or zeroed workgroup memory
    opt.restrict_indexing = false;
    opt.force_loop_bounding = false;
    opt.zero_initialize_workgroup_memory = false;
    let pipe = naga::back::hlsl::PipelineOptions { entry_point: None, multisampled: false };
    let mut s = String::new();
    let r = naga::back::hlsl::Writer::new(&mut s, &opt, &pipe).write(&m, &info, None).map_err(|e| format!("HLSL: {e}"))?;
    // naga writes HLSL 2018 (a bool vector as the condition of ?:), and adds `_` to an entry point that has the name
    // of an HLSL intrinsic, as `lit`: the first lines say how to compile each entry point
    let sm = opt.shader_model.to_str();
    let half = if sm == "6_0" { "" } else { " -enable-16bit-types" };
    let mut head = String::new();
    for (e, name) in m.entry_points.iter().zip(&r.entry_point_names) {
        let stage = match e.stage {
            naga::ShaderStage::Vertex => "vs",
            naga::ShaderStage::Fragment => "ps",
            naga::ShaderStage::Mesh => "ms",
            _ => "cs",
        };
        let name = name.as_deref().unwrap_or(&e.name);
        head.push_str(&format!("// {}: dxc -HV 2018{half} -T {stage}_{sm} -E {name}\n", e.name));
    }
    Ok(head + &non_uniform_sizes(&tables(&s)))
}

/// The registers of Direct3D 11 and Direct3D 9 for the resources of an entry point: the letter, and the number among
/// those of the letter, or that of `@slot`.
pub fn registers(e: &Made) -> Vec<(char, u32)> {
    let mut next = [0; 4];
    let one = |r: &super::emit::Resource| {
        let k = match r.kind {
            PKind::Uniform | PKind::UniformArr(_) => 0,
            PKind::Sampler => 2,
            PKind::Image => 3,
            PKind::Storage if r.access != "read" => 3,
            _ => 1,
        };
        next[k] += 1;
        (['b', 't', 's', 'u'][k], r.slot.unwrap_or(next[k] - 1))
    };
    e.resources.iter().map(one).collect()
}

#[cfg(not(no_hlsl))]
/// FXC loses a `return` in a loop in another loop when it can tell that it comes in the first rounds: it unrolls the
/// loop, and the function goes on after both. Here such a `return` keeps its value and sets a flag, `break` leaves the
/// loop, and the code after the loop looks at the flag. A `return` in at most `from` loops stays: one is right, but not
/// for shader model 3.0.
fn early_returns(m: &mut naga::Module, from: usize) {
    use naga::{Block, Expression as E, Handle, Literal, Span, Statement as S};
    const NO: Span = Span::UNDEFINED;
    struct Vars {
        done: Handle<E>,
        yes: Handle<E>,
        value: Option<Handle<E>>,
        from: usize,
    }
    fn found(b: &Block, depth: usize, from: usize) -> bool {
        b.iter().any(|s| match s {
            S::Return { .. } => depth > from,
            S::Block(b) => found(b, depth, from),
            S::If { accept, reject, .. } => found(accept, depth, from) || found(reject, depth, from),
            S::Switch { cases, .. } => cases.iter().any(|c| found(&c.body, depth, from)),
            S::Loop { body, .. } => found(body, depth + 1, from),
            _ => false,
        })
    }
    /// After a loop or a switch that a changed `return` left: leave what is around it too.
    fn on(out: &mut Block, ex: &mut naga::Arena<E>, v: &Vars, depth: usize) {
        let mut load = |out: &mut Block, pointer| {
            let from = ex.len();
            let x = ex.append(E::Load { pointer }, NO);
            out.push(S::Emit(ex.range_from(from)), NO);
            x
        };
        let condition = load(out, v.done);
        let mut accept = Block::new();
        if depth > v.from {
            accept.push(S::Break, NO);
        } else {
            let value = v.value.map(|p| load(&mut accept, p));
            accept.push(S::Return { value }, NO);
        }
        out.push(S::If { condition, accept, reject: Block::new() }, NO);
    }
    fn change(b: &mut Block, ex: &mut naga::Arena<E>, v: &Vars, depth: usize) {
        let mut out = Block::new();
        for (mut s, span) in std::mem::take(b).span_into_iter() {
            let mut left = false;
            match &mut s {
                S::Return { value } if depth > v.from => {
                    if let (Some(pointer), Some(value)) = (v.value, *value) {
                        out.push(S::Store { pointer, value }, span);
                    }
                    out.push(S::Store { pointer: v.done, value: v.yes }, span);
                    s = S::Break;
                }
                S::Block(b) => change(b, ex, v, depth),
                S::If { accept, reject, .. } => {
                    change(accept, ex, v, depth);
                    change(reject, ex, v, depth);
                }
                S::Switch { cases, .. } => {
                    left = cases.iter().any(|c| found(&c.body, depth, v.from));
                    cases.iter_mut().for_each(|c| change(&mut c.body, ex, v, depth));
                }
                S::Loop { body, .. } => {
                    left = found(body, depth + 1, v.from);
                    change(body, ex, v, depth + 1);
                }
                _ => (),
            }
            out.push(s, span);
            if left {
                on(&mut out, ex, v, depth);
            }
        }
        *b = out;
    }
    let bool_ = naga::Type { name: None, inner: naga::TypeInner::Scalar(naga::Scalar::BOOL) };
    let bool_ = m.types.insert(bool_, NO);
    for f in m.functions.iter_mut().map(|f| f.1).chain(m.entry_points.iter_mut().map(|e| &mut e.function)) {
        if !found(&f.body, 0, from) {
            continue;
        }
        let ex = &mut f.expressions;
        let no = ex.append(E::Literal(Literal::Bool(false)), NO);
        let done = f.local_variables.append(naga::LocalVariable { name: Some("fledge_done".into()), ty: bool_, init: Some(no) }, NO);
        let value = f.result.as_ref().map(|r| f.local_variables.append(naga::LocalVariable { name: Some("fledge_result".into()), ty: r.ty, init: None }, NO));
        let v = Vars { from, done: ex.append(E::LocalVariable(done), NO), yes: ex.append(E::Literal(Literal::Bool(true)), NO), value: value.map(|x| ex.append(E::LocalVariable(x), NO)) };
        change(&mut f.body, ex, &v, 0);
    }
}

#[cfg(not(no_hlsl))]
/// HLSL of shader model 3.0, for Direct3D 9.
pub fn hlsl30(wgsl: &str, made: &[Made]) -> Result<String, String> {
    let (m, info) = module_with(wgsl, |m| early_returns(m, 0))?;
    let slots = made.iter().enumerate().flat_map(|(i, e)| e.resources.iter().zip(registers(e)).map(move |(r, (_, n))| (r.code.clone(), (i, n)))).collect();
    super::hlsl3::write(&m, &info, &slots)
}

#[cfg(not(no_hlsl))]
/// HLSL of shader model 5.0, for Direct3D 11: what `hlsl` writes, with registers and semantics as programs for
/// Direct3D 11 have them.
pub fn hlsl50(wgsl: &str, made: &[Made]) -> Result<String, String> {
    use naga::back::hlsl;
    let (mut m, info) = module_with(wgsl, |m| early_returns(m, 1))?;
    let regs: std::collections::HashMap<&str, (char, u32)> = made.iter().flat_map(|e| e.resources.iter().zip(registers(e)).map(|(r, n)| (&r.code[..], n))).collect();
    let mut opt = hlsl::Options { shader_model: hlsl::ShaderModel::V5_0, restrict_indexing: false, force_loop_bounding: false, zero_initialize_workgroup_memory: false, ..Default::default() };
    for (_, g) in m.global_variables.iter_mut() {
        if let (Some(b), Some((letter, n))) = (&mut g.binding, g.name.as_ref().and_then(|n| regs.get(&n[..]))) {
            // naga knows a binding, not a letter: a group for each letter, all in register space 0
            let group = "btsu".find(*letter).unwrap() as u32;
            *b = naga::ResourceBinding { group, binding: *n };
            opt.binding_map.insert(b.clone(), hlsl::BindTarget { register: *n, ..Default::default() });
        }
    }
    opt.fake_missing_bindings = true;
    let pipe = hlsl::PipelineOptions { entry_point: None, multisampled: false };
    let mut s = String::new();
    let r = hlsl::Writer::new(&mut s, &opt, &pipe).write(&m, &info, None).map_err(|e| format!("HLSL: {e}"))?;
    let mut head = String::new();
    for (e, name) in m.entry_points.iter().zip(&r.entry_point_names) {
        let stage = match e.stage {
            naga::ShaderStage::Vertex => "vs",
            naga::ShaderStage::Fragment => "ps",
            _ => "cs",
        };
        head.push_str(&format!("// {}: fxc /T {stage}_5_0 /E {}\n", e.name, name.as_deref().unwrap_or(&e.name)));
        for e in made.iter().filter(|x| x.name == e.name) {
            for (r, (letter, n)) in e.resources.iter().zip(registers(e)) {
                head.push_str(&format!("// {}: {} is {letter}{n}\n", e.name, r.code));
            }
        }
    }
    let mut out = head;
    for l in tables(&s).lines() {
        // the samplers of naga are in a heap that Direct3D 12 has: here each has its register
        if l.starts_with("SamplerState nagaSamplerHeap[") || l.starts_with("SamplerComparisonState nagaComparisonSamplerHeap[") || l.starts_with("StructuredBuffer<uint> nagaGroup") {
            continue;
        }
        if let Some((decl, index)) = l.strip_prefix("static const Sampler").and_then(|l| l.split_once(" = naga")) {
            let n: String = index.rsplit('[').next().unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
            out.push_str(&format!("Sampler{decl} : register(s{n});\n"));
            continue;
        }
        // atomic_store of workgroup memory: FXC calls the memory not initialized if only Interlocked functions write
        // it. A plain store of 32 bits is as good.
        if let Some((pad, call)) = l.split_once("{ ").filter(|x| x.0.trim().is_empty()).and_then(|(pad, l)| Some((pad, l.split_once("; InterlockedExchange(")?.1))) {
            let mut depth = 0;
            let comma = call.char_indices().find(|&(_, c)| {
                depth += matches!(c, '(' | '[') as i32 - matches!(c, ')' | ']') as i32;
                depth == 0 && c == ','
            });
            if let (Some((c, _)), Some(end)) = (comma, call.rfind(", dummy")) {
                out.push_str(&format!("{pad}{} = {};\n", &call[..c], call[c + 1..end].trim()));
                continue;
            }
        }
        // the semantics of vertex attributes and of what goes to the fragment shader: TEXCOORDn, not LOCn
        let mut rest = l;
        while let Some(at) = rest.find(" : LOC") {
            let after = &rest[at + 6..];
            let digits = after.chars().take_while(|c| c.is_ascii_digit()).count();
            out.push_str(&rest[..at]);
            out.push_str(if digits > 0 { " : TEXCOORD" } else { " : LOC" });
            rest = after;
        }
        out.push_str(rest);
        out.push('\n');
    }
    Ok(single_stores(&out))
}

#[cfg(not(no_hlsl))]
/// FXC joins stores into one buffer that stand next to each other in memory, up to 16 bytes, and then loses some of them
/// when they do not come in the order of their addresses: of `o[i] = a[i]`, `o[i].b = 4.0` only the first bytes stay. In
/// that order all is right, when nothing else is written in between: else a load may move over that. The first store into a
/// buffer can move too, over a load of it, when something else was written after that load. So as soon as a store is not surely behind the ones before it, it and each later store (a
/// line, or the block with the parts of a struct) is in a loop of one round: FXC joins nothing across that. It also moves a
/// store that is in both branches of an `if` behind them, over a load of the same place, but not out of such a loop.
/// `[loop]` and the counter keep FXC from taking the loop away: `while(true) { ..; break; }` is not enough for the branches.
fn single_stores(hlsl: &str) -> String {
    /// An index `i + 1`, as naga writes it for an int or a u32: `i` and 1
    fn plus(e: &str) -> Option<(&str, u64)> {
        let (x, k) = match e.strip_prefix("asint(").and_then(|e| e.strip_suffix("))")) {
            Some(e) => (e.rsplit_once(" + asuint(int(")?.0.strip_prefix("asuint(")?.strip_suffix(')')?, e.rsplit_once(" + asuint(int(")?.1.strip_suffix(')')?),
            None => e.strip_prefix('(')?.strip_suffix("u)")?.rsplit_once(" + ")?,
        };
        let mut depth = 0;
        let whole = x.chars().all(|c| {
            depth += (c == '(') as i32 - (c == ')') as i32;
            depth >= 0
        });
        (whole && depth == 0).then_some((x, k.parse().ok()?))
    }
    /// `o.Store3(i*32+4, x);`: the buffer, the address without the numbers in it, their sum, and the end
    fn store(l: &str) -> Option<(&str, String, u64, u64)> {
        let (buf, rest) = l.split_once(".Store")?;
        if !buf.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return None;
        }
        let (n, rest) = rest.split_once('(')?;
        let words: u64 = if n.is_empty() { 1 } else { n.parse().ok()? };
        let (mut depth, mut from, mut base, mut at) = (0, 0, String::new(), 0);
        for (i, c) in rest.char_indices() {
            depth += matches!(c, '(' | '[') as i32 - matches!(c, ')' | ']') as i32;
            if depth == 0 && matches!(c, '+' | ',') {
                let part = rest[from..i].trim();
                match part.parse::<u64>() {
                    Ok(k) => at += k,
                    Err(_) => {
                        let (mut e, size) = part.rsplit_once('*').unwrap_or((part, ""));
                        while let (Some((x, k)), Ok(size)) = (plus(e), size.parse::<u64>()) {
                            e = x;
                            at += k * size;
                        }
                        base = base + "+" + e + "*" + size;
                    }
                }
                from = i + 1;
                if c == ',' {
                    return Some((buf, base, at, at + 4 * words));
                }
            }
        }
        None
    }
    /// The stores into a buffer before this line
    #[derive(Clone, PartialEq)]
    enum Before {
        /// maybe loads
        None,
        /// in order: the address without its numbers, and where the last one ends
        Rising(String, u64),
        Any,
    }
    let lines: Vec<&str> = hlsl.lines().collect();
    let entries: std::collections::HashSet<&str> = lines.iter().filter_map(|l| l.strip_prefix("// ")?.split_once(": fxc /T ")?.1.split_once(" /E ")).map(|x| x.1).collect();
    // other memory that a shader writes: images and what a workgroup shares
    let shared: Vec<String> = lines.iter().filter(|l| l.starts_with("RWTexture") || l.starts_with("groupshared ")).filter_map(|l| l.split([':', ';', '[']).next()?.trim().rsplit(' ').next()).flat_map(|n| [format!("{n}["), format!("{n}."), format!("{n} =")]).collect();
    // the buffers that a shader writes, as a load of them is written
    let written: Vec<(&str, String)> = lines.iter().filter_map(|l| l.strip_prefix("RWByteAddressBuffer ")?.split([' ', ':', ';']).next()).map(|n| (n, format!("{n}.Load"))).collect();
    // the functions that store, or only load from such a buffer: HLSL has a function before those that call it
    let mut storing: Vec<(String, bool)> = vec![];
    let (mut name, mut stores, mut loads, mut first) = ("", false, false, Before::None);
    let mut before: std::collections::HashMap<&str, Before> = Default::default();
    // for each open block whose line decides if or how often it runs: what was before it. None: another block
    let mut open: Vec<Option<_>> = vec![];
    let mut out = String::new();
    let (mut n, mut loops) = (0, 0);
    while n < lines.len() {
        let l = lines[n];
        let t = l.trim();
        let pad = &l[..l.len() - l.trim_start().len()];
        if pad.is_empty() && !l.starts_with(['}', '{', '/', '[']) && l.contains('(') && !l.ends_with(';') {
            name = l.split('(').next().unwrap_or("").rsplit(' ').next().unwrap_or("");
            (stores, loads) = (false, false);
            before.clear();
            // what the callers of another function stored is not known here
            first = if entries.contains(name) { Before::None } else { Before::Any };
        }
        // one store: this line, or a block that only stores the parts of a value
        let mut end = n + 1;
        if t == "{" && !pad.is_empty() {
            while end < lines.len() && !(lines[end].trim() == "}" && lines[end].len() == pad.len() + 1) {
                end += 1;
            }
            end = lines.len().min(end + 1);
        }
        let parts: Vec<_> = lines[n..end].iter().filter_map(|l| store(l.trim())).collect();
        let only = |l: &&str| matches!(l.trim(), "{" | "}") || store(l.trim()).is_some() || l.contains(" _value") && l.ends_with(';');
        if !parts.is_empty() && lines[n..end].iter().all(only) {
            let mut state = before.get(parts[0].0).unwrap_or(&first).clone();
            for (_, base, at, to) in parts.iter() {
                state = match state {
                    Before::None => Before::Rising(base.clone(), *to),
                    Before::Rising(b, e) if b == *base && e <= *at => Before::Rising(b, *to),
                    _ => Before::Any,
                };
            }
            if state != Before::Any {
                lines[n..end].iter().for_each(|l| out.extend([l, "\n"]));
            } else {
                // naga gives no name of the program a digit at its end
                loops += 1;
                let head = format!("{pad}[loop] for (uint once{loops} = 0u; once{loops} < 1u; once{loops}++) {{");
                if end == n + 1 {
                    out.push_str(&format!("{head} {t} }}\n"));
                } else {
                    out.push_str(&format!("{head}\n"));
                    lines[n + 1..end].iter().for_each(|l| out.extend([l, "\n"]));
                }
            }
            before.values_mut().for_each(|b| *b = Before::Any);
            before.insert(parts[0].0, state);
            stores = true;
            n = end;
            continue;
        }
        n += 1;
        if t.starts_with('}') {
            if let Some(Some((was, b, f))) = open.pop() {
                if stores {
                    // which stores of the block ran is not known behind it
                    before.clear();
                    first = Before::Any;
                } else {
                    let inside = std::mem::replace(&mut before, b);
                    first = f;
                    inside.into_keys().for_each(|n| _ = before.entry(n).or_insert(first.clone()));
                }
                stores |= was;
            }
            if l == "}" && (stores || loads) {
                storing.push((format!("{name}("), stores));
            }
        }
        let named = |x: &str| t.match_indices(x).any(|(i, _)| !t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'));
        let called = storing.iter().filter(|f| named(&f.0)).map(|f| f.1).max();
        for (n, load) in &written {
            // from here on it matters what else is written
            if called.is_some() || named(load) {
                loads = true;
                before.entry(n).or_insert(first.clone());
            }
        }
        if t.ends_with('{') {
            open.push((t != "{").then(|| (stores, before.clone(), first.clone())));
            if t != "{" {
                stores = false;
            }
            if t.starts_with("while") {
                // the round before may have stored
                before.clear();
                first = Before::Any;
            }
        } else if called == Some(true) {
            before.clear();
            first = Before::Any;
            stores = true;
        } else if t.contains("Interlocked") || shared.iter().any(|x| t.starts_with(&x[..])) {
            before.values_mut().for_each(|b| *b = Before::Any);
        }
        out.extend([l, "\n"]);
    }
    if loops > 0 {
        // FXC warns of each such loop
        let head = out.lines().take_while(|l| l.starts_with("//")).map(|l| l.len() + 1).sum();
        out.insert_str(head, "#pragma warning(disable: 3557)\n");
    }
    out
}

#[cfg(not(no_hlsl))]
/// naga asks the size of a texture of a table through a function that takes the texture, as
/// `NagaDimensions2D(t[NonUniformResourceIndex(k)])`: through the parameter DXC loses that the index differs
/// between threads, and every thread of a wave gets the size of the first one's texture (WARP does so, also with
/// `t[NonUniformResourceIndex(k)].GetDimensions` itself). Such a call becomes a function of the index,
/// `NagaDimensions2D_t(k)`, that asks the size of each texture of the table by its constant index, and keeps the
/// one of k (a loop over the indices of the wave, with WaveReadLaneFirst, did not help either).
fn non_uniform_sizes(hlsl: &str) -> String {
    const MARK: &str = "[NonUniformResourceIndex(";
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(hlsl.len());
    let mut made: Vec<(String, String)> = vec![];
    let mut rest = hlsl;
    while let Some(at) = rest.find("Naga") {
        let name_end = at + rest[at..].find(|c| !word(c)).unwrap_or(rest.len() - at);
        let name = &rest[at..name_end];
        // NAME(TABLE[NonUniformResourceIndex(INDEX)]...: INDEX up to its `)`, which `]` follows
        let call = rest[name_end..].strip_prefix('(').and_then(|a| {
            let t = a.find(MARK).filter(|&t| t > 0 && a[..t].chars().all(word))?;
            let inner = &a[t + MARK.len()..];
            let mut depth = 1;
            let close = inner.char_indices().find(|&(_, c)| {
                depth += (c == '(') as i32 - (c == ')') as i32;
                depth == 0
            })?.0;
            inner[close..].starts_with(")]").then(|| (&a[..t], &inner[..close], &inner[close + 2..]))
        });
        match call {
            Some((table, index, tail)) if name.contains("Dimensions") || name.contains("NumLevels") => {
                out.push_str(&rest[..at]);
                out.push_str(&format!("{name}_{table}({index}"));
                if !made.iter().any(|(n, t)| n == name && t == table) {
                    made.push((name.to_string(), table.to_string()));
                }
                rest = tail;
            }
            _ => {
                out.push_str(&rest[..name_end]);
                rest = &rest[name_end..];
            }
        }
    }
    out.push_str(rest);
    // each function of an index after the function of a texture it is made from: `TYPE tex` becomes `uint naga_k`
    for (name, table) in made {
        let Some(start) = out.find(&format!(" {name}(")).map(|i| out[..i].rfind('\n').map_or(0, |n| n + 1)) else { continue };
        let Some(end) = out[start..].find("\n}\n").map(|e| start + e + 3) else { continue };
        let f = &out[start..end];
        let (Some(open), Some(param)) = (f.find('('), f.find(" tex")) else { continue };
        // the length of the table, from `Texture2D<float4> t[N] : register(...)`
        let Some(n) = out.find(&format!(" {table}[")).and_then(|d| {
            let l = &out[d + table.len() + 2..];
            l[..l.find(']')?].parse::<u32>().ok()
        }) else {
            continue;
        };
        // each statement on the texture once for each texture of the table, by its own constant index
        let g: String = format!("{}_{table}(uint naga_k{}", &f[..open], &f[param + 4..])
            .split_inclusive('\n')
            .map(|l| match l.find("tex.") {
                Some(t) => format!(
                    "{}[unroll] for (uint naga_j = 0u; naga_j < {n}u; naga_j++) {{ if (naga_j == naga_k) {{ {} }} }}\n",
                    &l[..t],
                    l[t..].trim_end().replacen("tex.", &format!("{table}[naga_j]."), 1)
                ),
                None => l.to_string(),
            })
            .collect();
        out.insert_str(end, &format!("\n{g}"));
    }
    out
}

#[cfg(not(no_glsl))]
/// GLSL ES 3.00 has no functions for bits, and naga writes those of 3.10: here they are, for the ones that `s` calls.
fn bits300(s: String) -> String {
    let mut s = s;
    let mut need = [false; 4];
    let names = ["bitCount", "bitfieldReverse", "findLSB", "findMSB"];
    for (n, need) in names.iter().zip(&mut need) {
        let call = format!("{n}(");
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(at) = rest.find(&call) {
            // `mybitCount(` is a function of the program
            let whole = !rest[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
            *need |= whole;
            out.push_str(&rest[..at]);
            out.push_str(if whole { "fledge_" } else { "" });
            out.push_str(&call);
            rest = &rest[at + call.len()..];
        }
        out.push_str(rest);
        s = out;
    }
    if !need.contains(&true) {
        return s;
    }
    let mut fs = String::new();
    for (i, u) in [("int", "uint"), ("ivec2", "uvec2"), ("ivec3", "uvec3"), ("ivec4", "uvec4")] {
        // the others count with it
        if need[0] || need[2] || need[3] {
            fs += &format!("{i} fledge_bitCount({u} x) {{ x -= (x >> 1) & 0x55555555u; x = (x & 0x33333333u) + ((x >> 2) & 0x33333333u); return {i}((((x + (x >> 4)) & 0x0f0f0f0fu) * 0x01010101u) >> 24); }}\n");
            fs += &format!("{i} fledge_bitCount({i} x) {{ return fledge_bitCount({u}(x)); }}\n");
        }
        if need[1] {
            let swaps: String = [(1, "55555555"), (2, "33333333"), (4, "0f0f0f0f"), (8, "00ff00ff")].iter().map(|(n, m)| format!("x = ((x >> {n}) & 0x{m}u) | ((x & 0x{m}u) << {n}); ")).collect();
            fs += &format!("{u} fledge_bitfieldReverse({u} x) {{ {swaps}return (x >> 16) | (x << 16); }}\n");
            fs += &format!("{i} fledge_bitfieldReverse({i} x) {{ return {i}(fledge_bitfieldReverse({u}(x))); }}\n");
        }
        if need[2] {
            // -1 for 0
            let none = if i == "int" { "x == 0u ? 1 : 0".to_string() } else { format!("{i}(equal(x, {u}(0u)))") };
            fs += &format!("{i} fledge_findLSB({u} x) {{ return fledge_bitCount(~x & (x - 1u)) - 33 * ({none}); }}\n");
            fs += &format!("{i} fledge_findLSB({i} x) {{ return fledge_findLSB({u}(x)); }}\n");
        }
        if need[3] {
            fs += &format!("{i} fledge_findMSB({u} x) {{ x |= x >> 1; x |= x >> 2; x |= x >> 4; x |= x >> 8; x |= x >> 16; return fledge_bitCount(x) - 1; }}\n");
        }
    }
    let precise = "precision highp int;\n";
    let at = s.find(precise).map_or(0, |i| i + precise.len());
    s.insert_str(at, &fs);
    s
}

#[cfg(not(no_glsl))]
/// GLSL ES of each entry point (`name`, stage) of the WGSL, one text after the other, each with its own
/// `#version` and a comment that names the entry point and binds the names to the bindings of the other
/// targets. `slots`: the numbers of `@slot`, by the name of the variable. `version`: 300, 310, or 0 for 300 where the entry point fits in it, else 310.
pub fn glsl(wgsl: &str, entries: &[(String, super::emit::Stage)], version: u16, slots: &std::collections::HashMap<String, u32>) -> Result<String, String> {
    use naga::back::glsl;
    use super::emit::Stage;
    let (m, info) = module(wgsl)?;
    let mut out = String::new();
    for (name, stage) in entries {
        let st = match stage {
            Stage::Vertex => naga::ShaderStage::Vertex,
            Stage::Fragment => naga::ShaderStage::Fragment,
            Stage::Compute => naga::ShaderStage::Compute,
            Stage::Mesh => return Err(format!("FDG0023: GLSL ES has no mesh shaders (@mesh `{name}`); use --target msl, spirv or hlsl")),
        };
        let tries: Vec<u16> = match (version, stage) {
            (0, Stage::Compute) => vec![310],
            (0, _) => vec![300, 310],
            (v, _) => vec![v],
        };
        let mut last = String::new();
        let mut done = None;
        for v in tries {
            let mut opt = glsl::Options { version: glsl::Version::Embedded { version: v, is_webgl: v == 300 }, ..Default::default() };
            // as wgpu's GL backend: y of the position is flipped and z goes from 0..1 to GL's -1..1, so row 0 of a
            // texture drawn into is the top of the image, and position and derivatives agree with the other targets
            opt.writer_flags = glsl::WriterFlags::ADJUST_COORDINATE_SPACE;
            opt.zero_initialize_workgroup_memory = false;
            for (_, g) in m.global_variables.iter() {
                if let Some(b) = &g.binding {
                    opt.binding_map.insert(b.clone(), g.name.as_ref().and_then(|n| slots.get(n)).copied().unwrap_or(b.binding) as u8);
                }
            }
            let pipe = glsl::PipelineOptions { shader_stage: st, entry_point: name.clone(), multiview: None };
            let mut s = String::new();
            let policies = naga::proc::BoundsCheckPolicies::default();
            match glsl::Writer::new(&mut s, &m, &info, &opt, &pipe, policies).and_then(|mut w| w.write()) {
                Ok(r) => {
                    done = Some((s, r, v));
                    break;
                }
                Err(e) if e.to_string().contains("width") => last = format!("GLSL ES {v} has no 64-bit integers (long, u64): {e}"),
                Err(e) => last = format!("GLSL ES {v}: {e}"),
            }
        }
        let Some((mut s, r, v)) = done else {
            let code = if last.contains("64-bit") { "FDG0023: " } else { "" };
            return Err(format!("{code}entry point `{name}` cannot be GLSL ES: {last}"));
        };
        let stage = match stage {
            Stage::Vertex => "vertex",
            Stage::Fragment => "fragment",
            Stage::Compute => "compute",
            Stage::Mesh => "mesh",
        };
        if v == 300 {
            s = bits300(s);
        }
        // #version comes first in GLSL ES; the comments that name the entry and its bindings follow it
        let (version, rest) = s.split_once('\n').unwrap_or((&s, ""));
        out.push_str(version);
        out.push('\n');
        out.push_str(&format!("// fledge entry {name} {stage} {v} es\n"));
        let mut lines = vec![];
        let gname = |h: naga::Handle<naga::GlobalVariable>| {
            let g = &m.global_variables[h];
            let b = g.binding.as_ref().map_or(String::new(), |b| format!("binding {}", g.name.as_ref().and_then(|n| slots.get(n)).copied().unwrap_or(b.binding)));
            format!("{b} ({})", g.name.as_deref().unwrap_or("?"))
        };
        for (glname, t) in &r.texture_mapping {
            let smp = t.sampler.map_or(String::new(), |s| format!(" + sampler {}", gname(s)));
            lines.push(format!("// texture {}{smp}: {glname}", gname(t.texture)));
        }
        for (h, glname) in &r.uniforms {
            lines.push(format!("// buffer {}: {glname}", gname(*h)));
        }
        lines.sort();
        for l in lines {
            out.push_str(&l);
            out.push('\n');
        }
        // naga asks for it with the functions of subgroups only
        if rest.contains("gl_Subgroup") && !rest.contains("GL_KHR_shader_subgroup_basic") {
            out.push_str("#extension GL_KHR_shader_subgroup_basic : require\n");
        }
        out.push_str(rest);
        out.push('\n');
    }
    Ok(out)
}

/// The small library of tools/shaderlib may leave targets out.
#[cfg(any(no_spirv, no_hlsl, no_glsl))]
mod absent {
    use super::Made;
    #[allow(dead_code)]
    fn absent<T>(name: &str) -> Result<T, String> {
        Err(format!("this library was built without the target {name} (tools/shaderlib/build.sh)"))
    }
    #[cfg(no_spirv)]
    pub fn spirv(_: &str, _: bool) -> Result<Vec<u8>, String> {
        absent("spirv")
    }
    #[cfg(no_hlsl)]
    pub fn hlsl(_: &str) -> Result<String, String> {
        absent("hlsl")
    }
    #[cfg(no_hlsl)]
    pub fn hlsl50(_: &str, _: &[Made]) -> Result<String, String> {
        absent("hlsl50")
    }
    #[cfg(no_hlsl)]
    pub fn hlsl30(_: &str, _: &[Made]) -> Result<String, String> {
        absent("hlsl30")
    }
    #[cfg(no_glsl)]
    pub fn glsl(_: &str, _: &[(String, super::super::emit::Stage)], _: u16, _: &std::collections::HashMap<String, u32>) -> Result<String, String> {
        absent("glsl")
    }
}
#[cfg(any(no_spirv, no_hlsl, no_glsl))]
pub use absent::*;

#[cfg(all(test, not(no_hlsl)))]
mod tests {
    #[test]
    fn sizes_of_a_table_keep_the_index_non_uniform() {
        let h = "Texture2D<float4> look_t[5] : register(t0, space1);\nuint2 NagaDimensions2D(Texture2D<float4> tex)\n{\n    uint4 ret;\n    tex.GetDimensions(0, ret.x, ret.y, ret.z);\n    return ret.xy;\n}\n\nvoid f() {\n    int2 s = int2(NagaDimensions2D(look_t[NonUniformResourceIndex(min(uint(k), 4u))]));\n    int2 u = int2(NagaDimensions2D(look_o));\n}\n";
        let o = super::non_uniform_sizes(h);
        assert!(o.contains("int2(NagaDimensions2D_look_t(min(uint(k), 4u)))"), "{o}");
        assert!(o.contains("int2(NagaDimensions2D(look_o))"), "{o}");
        assert!(o.contains("uint2 NagaDimensions2D_look_t(uint naga_k)\n{\n    uint4 ret;\n    [unroll] for (uint naga_j = 0u; naga_j < 5u; naga_j++) { if (naga_j == naga_k) { look_t[naga_j].GetDimensions(0, ret.x, ret.y, ret.z); } }\n    return ret.xy;"), "{o}");
    }
}
