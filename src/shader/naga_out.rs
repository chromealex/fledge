//! SPIR-V and HLSL, from the WGSL of emit.rs through naga, the shader translator of wgpu. naga also
//! validates that WGSL, so a mistake of the Fledge compiler shows here, not in a driver.

fn module(wgsl: &str) -> Result<(naga::Module, naga::valid::ModuleInfo), String> {
    let m = naga::front::wgsl::parse_str(wgsl).map_err(|e| format!("internal error: the WGSL written is wrong:\n{}\n{wgsl}", e.emit_to_string(wgsl)))?;
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::SUBGROUP);
    v.subgroup_stages(naga::valid::ShaderStages::COMPUTE | naga::valid::ShaderStages::FRAGMENT);
    v.subgroup_operations(naga::valid::SubgroupOperationSet::all());
    let info = v
        .validate(&m)
        .map_err(|e| format!("internal error: the WGSL written does not validate:\n{}\n{wgsl}", e.emit_to_string(wgsl)))?;
    Ok((m, info))
}

pub fn validate(wgsl: &str) -> Result<(), String> {
    module(wgsl).map(|_| ())
}

pub fn spirv(wgsl: &str) -> Result<Vec<u8>, String> {
    let (m, info) = module(wgsl)?;
    let mut opt = naga::back::spv::Options::default();
    opt.lang_version = (1, 3);
    // as in Fledge's MSL: an index or a pixel outside is undefined on the GPU (spec/shaders.md), not clamped
    let u = naga::proc::BoundsCheckPolicy::Unchecked;
    opt.bounds_check_policies = naga::proc::BoundsCheckPolicies { index: u, buffer: u, image_load: u, binding_array: u };
    // nor are loops bounded (a counter in every loop) or workgroup memory set to zero first, as in the MSL
    opt.force_loop_bounding = false;
    opt.zero_initialize_workgroup_memory = naga::back::spv::ZeroInitializeWorkgroupMemoryMode::None;
    let words = naga::back::spv::write_vec(&m, &info, &opt, None).map_err(|e| format!("SPIR-V: {e}"))?;
    Ok(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

pub fn hlsl(wgsl: &str) -> Result<String, String> {
    let (m, info) = module(wgsl)?;
    let mut opt = naga::back::hlsl::Options::default();
    opt.shader_model = naga::back::hlsl::ShaderModel::V6_0;
    // as for SPIR-V: no bounds checks, loop counters or zeroed workgroup memory
    opt.restrict_indexing = false;
    opt.force_loop_bounding = false;
    opt.zero_initialize_workgroup_memory = false;
    let pipe = naga::back::hlsl::PipelineOptions { entry_point: None, multisampled: false };
    let mut s = String::new();
    naga::back::hlsl::Writer::new(&mut s, &opt, &pipe).write(&m, &info, None).map_err(|e| format!("HLSL: {e}"))?;
    Ok(s)
}
