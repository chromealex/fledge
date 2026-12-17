// Compiles ../add.c into a static library with the C compiler, as the cc crate would, without a dependency.
use std::process::Command;

fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let ok = |c: &mut Command| assert!(c.status().unwrap().success());
    ok(Command::new("cc").args(["-O3", "-fPIC", "-c", "../add.c", "-o"]).arg(format!("{out}/add.o")));
    ok(Command::new("ar").args(["crs"]).arg(format!("{out}/libadd.a")).arg(format!("{out}/add.o")));
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=add");
    println!("cargo:rerun-if-changed=../add.c");
}
