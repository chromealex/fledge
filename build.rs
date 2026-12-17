fn main() {
    println!("cargo:rerun-if-changed=src/runtime.c");
    cc::Build::new().file("src/runtime.c").opt_level(2).pic(true).compile("fledgert");
    println!("cargo:rustc-link-lib=m");
}
