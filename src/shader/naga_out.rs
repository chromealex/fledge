//! SPIR-V and HLSL, from the WGSL of emit.rs through naga, the shader translator of wgpu. naga also
//! validates that WGSL, so a mistake of the Fledge compiler shows here, not in a driver.

use super::emit::{Made, PKind};

fn module(wgsl: &str) -> Result<(naga::Module, naga::valid::ModuleInfo), String> {
    let m = naga::front::wgsl::parse_str(wgsl).map_err(|e| format!("internal error: the WGSL written is wrong:\n{}\n{wgsl}", e.emit_to_string(wgsl)))?;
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
        .map_err(|e| format!("internal error: the WGSL written does not validate:\n{}\n{wgsl}", e.emit_to_string(wgsl)))?;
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

#[cfg(feature = "spirv")]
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

#[cfg(feature = "spirv")]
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

#[cfg(feature = "hlsl")]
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
    Ok(head + &non_uniform_sizes(&s))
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

#[cfg(feature = "hlsl")]
/// HLSL of shader model 3.0, for Direct3D 9.
pub fn hlsl30(wgsl: &str, made: &[Made]) -> Result<String, String> {
    let (m, info) = module(wgsl)?;
    let slots = made.iter().enumerate().flat_map(|(i, e)| e.resources.iter().zip(registers(e)).map(move |(r, (_, n))| (r.code.clone(), (i, n)))).collect();
    super::hlsl3::write(&m, &info, &slots)
}

#[cfg(feature = "hlsl")]
/// HLSL of shader model 5.0, for Direct3D 11: what `hlsl` writes, with registers and semantics as programs for
/// Direct3D 11 have them.
pub fn hlsl50(wgsl: &str, made: &[Made]) -> Result<String, String> {
    use naga::back::hlsl;
    let (mut m, info) = module(wgsl)?;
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
    for l in s.lines() {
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
    Ok(out)
}

#[cfg(feature = "hlsl")]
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

#[cfg(feature = "glsl")]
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
        let Some((s, r, v)) = done else {
            let code = if last.contains("64-bit") { "FDG0023: " } else { "" };
            return Err(format!("{code}entry point `{name}` cannot be GLSL ES: {last}"));
        };
        let stage = match stage {
            Stage::Vertex => "vertex",
            Stage::Fragment => "fragment",
            Stage::Compute => "compute",
            Stage::Mesh => "mesh",
        };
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
        out.push_str(rest);
        out.push('\n');
    }
    Ok(out)
}

/// The small library of tools/shaderlib may leave targets out.
#[cfg(not(all(feature = "spirv", feature = "hlsl", feature = "glsl")))]
mod absent {
    use super::Made;
    #[allow(dead_code)]
    fn absent<T>(name: &str) -> Result<T, String> {
        Err(format!("this library was built without the target {name} (tools/shaderlib/build.sh)"))
    }
    #[cfg(not(feature = "spirv"))]
    pub fn spirv(_: &str, _: bool) -> Result<Vec<u8>, String> {
        absent("spirv")
    }
    #[cfg(not(feature = "hlsl"))]
    pub fn hlsl(_: &str) -> Result<String, String> {
        absent("hlsl")
    }
    #[cfg(not(feature = "hlsl"))]
    pub fn hlsl50(_: &str, _: &[Made]) -> Result<String, String> {
        absent("hlsl50")
    }
    #[cfg(not(feature = "hlsl"))]
    pub fn hlsl30(_: &str, _: &[Made]) -> Result<String, String> {
        absent("hlsl30")
    }
    #[cfg(not(feature = "glsl"))]
    pub fn glsl(_: &str, _: &[(String, super::super::emit::Stage)], _: u16, _: &std::collections::HashMap<String, u32>) -> Result<String, String> {
        absent("glsl")
    }
}
#[cfg(not(all(feature = "spirv", feature = "hlsl", feature = "glsl")))]
pub use absent::*;

#[cfg(all(test, feature = "hlsl"))]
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
