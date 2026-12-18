//! Builds one rust-gpu shader crate to SPIR-V: builder CRATE_DIR OUT.spv [TARGET_DIR]
use spirv_builder::SpirvBuilder;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut b = SpirvBuilder::new(&args[1], "spirv-unknown-vulkan1.2").release(true);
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
