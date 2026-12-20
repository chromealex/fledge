//! SPIR-V and HLSL, from the WGSL of emit.rs through naga, the shader translator of wgpu. naga also
//! validates that WGSL, so a mistake of the Fledge compiler shows here, not in a driver.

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
    // naga declares ShaderNonUniform, but not what an index into an array of textures needs besides: the capabilities
    // SampledImageArrayDynamicIndexing (29) and, with a NonUniform index, SampledImageArrayNonUniformIndexing (5307).
    // OpCapability (17) has 2 words; the capabilities come first, after the 5 words of the header.
    if wgsl.contains("enable wgpu_binding_array;") {
        const CAPABILITY: u32 = 2 << 16 | 17;
        let non_uniform = words[5..].chunks(2).take_while(|c| c[0] == CAPABILITY).any(|c| c[1] == 5301);
        words.splice(5..5, [CAPABILITY, 29].into_iter().chain(if non_uniform { vec![CAPABILITY, 5307] } else { vec![] }));
    }
    Ok(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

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
    Ok(head + &s)
}

/// GLSL ES of each entry point (`name`, stage) of the WGSL, one text after the other, each with its own
/// `#version` and a comment that names the entry point and binds the names to the bindings of the other
/// targets. `version`: 300, 310, or 0 for 300 where the entry point fits in it, else 310.
pub fn glsl(wgsl: &str, entries: &[(String, super::emit::Stage)], version: u16) -> Result<String, String> {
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
                    opt.binding_map.insert(b.clone(), b.binding as u8);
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
            let b = g.binding.as_ref().map_or(String::new(), |b| format!("binding {}", b.binding));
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
