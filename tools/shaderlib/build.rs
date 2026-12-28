// A target that is not among the features is left out of src/shader: cfg(no_spirv), cfg(no_hlsl), cfg(no_glsl).
fn main() {
    for (name, feature) in [("no_spirv", "SPIRV"), ("no_hlsl", "HLSL"), ("no_glsl", "GLSL")] {
        println!("cargo::rustc-check-cfg=cfg({name})");
        if std::env::var_os(format!("CARGO_FEATURE_{feature}")).is_none() {
            println!("cargo::rustc-cfg={name}");
        }
    }
    println!("cargo::rerun-if-changed=build.rs");
}
