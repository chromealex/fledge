//! Hashes the sources of the compiler. A package of its own, because the build script of the compiler compiles the C
//! code each time it runs, and this one has to run after every change.
use std::path::Path;

fn add(p: &Path, h: &mut u64) {
    if p.is_dir() {
        let mut all: Vec<_> = std::fs::read_dir(p).unwrap().map(|e| e.unwrap().path()).collect();
        all.sort();
        all.iter().for_each(|p| add(p, h));
    } else {
        // FNV-1a, also over the length, so that text cannot move from one file to the next
        let b = std::fs::read(p).unwrap();
        for x in b.iter().chain(&(b.len() as u64).to_le_bytes()) {
            *h = (*h ^ *x as u64).wrapping_mul(0x100000001b3);
        }
    }
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let mut h = 0xcbf29ce484222325;
    for f in ["src", "std", "vendor", "build.rs", "Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={}", root.join(f).display());
        add(&root.join(f), &mut h);
    }
    println!("cargo:rustc-env=FLEDGE_BUILD_ID={h:016x}");
}
