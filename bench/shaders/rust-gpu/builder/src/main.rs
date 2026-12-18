//! Builds one rust-gpu shader crate to SPIR-V: builder CRATE_DIR OUT.spv [TARGET_DIR]
use spirv_builder::{Capability, SpirvBuilder};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // the codegen backend that cargo built next to this program
    let backend = std::env::current_exe().unwrap().with_file_name("librustc_codegen_spirv.dylib");
    let mut b = SpirvBuilder::new(&args[1], "spirv-unknown-vulkan1.2")
        .release(true)
        .rustc_codegen_spirv_location(backend)
        // texture sizes (textureSize, GetDimensions)
        .capability(Capability::ImageQuery)
        // subgroup scans, shuffles and broadcasts (the prefix sum)
        .capability(Capability::GroupNonUniform)
        .capability(Capability::GroupNonUniformArithmetic)
        .capability(Capability::GroupNonUniformShuffle)
        .capability(Capability::GroupNonUniformBallot);
    b.build_script.defaults = false;
    if let Some(dir) = args.get(3) {
        b = b.target_dir_path(dir);
    }
    let r = b.build().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    std::fs::copy(r.module.unwrap_single(), &args[2]).unwrap();
}
