fn main() {
    println!("cargo:rerun-if-changed=src/runtime.c");
    // Without this cc-rs targets the version of the installed SDK (say macOS 26), while rustc targets 11.0,
    // so the runtime would claim to need a newer macOS than the compiler that links it.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") && std::env::var_os("MACOSX_DEPLOYMENT_TARGET").is_none() {
        std::env::set_var("MACOSX_DEPLOYMENT_TARGET", "11.0");
    }
    cc::Build::new().file("src/runtime.c").opt_level(2).pic(true).compile("fledgert");
    println!("cargo:rustc-link-lib=m");
}
