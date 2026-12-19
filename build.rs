use std::fmt::Write;

/// AVX code of gcc on Win64: see UNALIGNED in src/lib.rs.
fn unaligned(b: &mut cc::Build) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        b.flag("-Wa,-muse-unaligned-vector-move");
    }
}

fn main() {
    commit();
    println!("cargo:rerun-if-changed=src/runtime.c");
    println!("cargo:rerun-if-changed=src/vm.c");
    println!("cargo:rerun-if-changed=src/vm_loop.h");
    println!("cargo:rerun-if-changed=std");
    // Without this cc-rs targets the version of the installed SDK (say macOS 26), while rustc targets 11.0,
    // so the runtime would claim to need a newer macOS than the compiler that links it.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") && std::env::var_os("MACOSX_DEPLOYMENT_TARGET").is_none() {
        std::env::set_var("MACOSX_DEPLOYMENT_TARGET", "11.0");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        panic!("Fledge on Windows builds with MinGW-w64: rustup default stable-x86_64-pc-windows-gnu, with gcc on PATH (see README)");
    }
    // The C code of the standard modules, std/NAME.c, is part of the runtime library.
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("std");
    let mut cs: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "c")).collect();
    cs.sort();
    let mut b = cc::Build::new();
    unaligned(&mut b);
    b.file("src/runtime.c").opt_level(2).pic(true);
    // std/lib/*.c: C code that includes vendored libraries (vendor/). It is only part of the runtime library,
    // which every build links; it is not pasted into release builds, so it may be large.
    let lib = dir.join("lib");
    let mut libs: Vec<_> = std::fs::read_dir(&lib).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "c")).collect();
    libs.sort();
    for c in &libs {
        println!("cargo:rerun-if-changed={}", c.display());
        b.file(c);
    }
    println!("cargo:rerun-if-changed=vendor");
    b.include("vendor").flag_if_supported("-w");
    // a * b + c is never fused into one rounding (spec/numbers.md): release builds compile std/*.c so too, and
    // without this the same program gives other bits with `run` and `build` on ARM64.
    b.flag_if_supported("-ffp-contract=off");
    let (mut list, mut syms) = (String::new(), vec![]);
    for c in &cs {
        println!("cargo:rerun-if-changed={}", c.display());
        b.file(c);
        let name = c.file_stem().unwrap().to_string_lossy().into_owned();
        let _ = writeln!(list, "    ({name:?}, include_str!({:?})),", c.display().to_string());
        syms.extend(exported(&std::fs::read_to_string(c).unwrap()));
    }
    b.compile("fledgert");
    // the loop of the bytecode interpreter, see vm.rs
    // At a fixed place within a cache line: otherwise any change elsewhere in the program moves the loop, and its
    // speed with it, by up to 8% (same instructions).
    cc::Build::new().file("src/vm.c").opt_level(3).pic(true).flag("-ffp-contract=off").flag_if_supported("-falign-functions=64").compile("fledgevm");
    // The runtime unit of release builds, ready made; flags as in build_release in main.rs.
    // rt1.o: the same for programs on one thread (TN_ONE_THREAD, see one_thread in main.rs)
    for (one, name) in [(false, "rt.o"), (true, "rt1.o")] {
        let mut b = cc::Build::new();
        unaligned(&mut b);
        b.file("src/runtime.c").define("TN_UNIT_RT", None).opt_level(3).pic(true).warnings(false);
        if one {
            b.define("TN_ONE_THREAD", None);
        }
        for f in ["-fno-common", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-ffunction-sections", "-fdata-sections", "-w"] {
            b.flag_if_supported(f);
        }
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { // there libraries need them, see main.rs
            b.flag_if_supported("-fno-unwind-tables").flag_if_supported("-fno-asynchronous-unwind-tables");
        }
        let objs = b.compile_intermediates();
        std::fs::copy(&objs[0], std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(name)).unwrap();
    }
    println!("cargo:rustc-link-lib=m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=dl"); // dlopen for `link` in `fledge run`
    }
    // Not -fixup_chains, though dyld would start `fledge` a little sooner with them: the linkers of Apple and LLVM use
    // chained fixups on their own only for macOS 12 or 13 and later, and fledge runs from macOS 11 on.
    if std::env::var("TARGET").as_deref() == Ok("aarch64-apple-darwin") {
        // Functions of libSystem that a short command does not call are looked up at their first call, not at the
        // start: 8 million instructions less. Given as an object, so that it comes before the library.
        println!("cargo:rerun-if-changed=src/lazy_imports.S");
        let lazy = cc::Build::new().file("src/lazy_imports.S").compile_intermediates();
        println!("cargo:rustc-link-arg-bins={}", lazy[0].display());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=shell32"); // CommandLineToArgvW
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"); // 8 MB for `fledge run`, as on Linux and macOS
    }
    // For `fledge run`: the functions of std/*.c by name. Naming them here also keeps the linker from dropping them.
    let mut out = format!("/// C code of the standard modules: name and text\npub const STD_C: &[(&str, &str)] = &[\n{list}];\n");
    out += "extern \"C\" {\n";
    for s in &syms {
        let _ = writeln!(out, "    fn {s}();");
    }
    out += "}\n/// functions of std/*.c that Fledge code calls\npub const STD_SYMS: &[(&str, unsafe extern \"C\" fn())] = &[\n";
    for s in &syms {
        let _ = writeln!(out, "    ({s:?}, {s}),");
    }
    out += "];\n";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("std_c.rs"), out).unwrap();
}

/// Functions defined in a C file whose names start with `fdg_`: a line that starts with the return type.
fn exported(src: &str) -> Vec<String> {
    let mut v = vec![];
    for l in src.lines() {
        if l.starts_with(|c: char| c.is_whitespace() || "#/*}".contains(c)) || l.starts_with("static") || l.starts_with("typedef") || l.trim_end().ends_with(';') {
            continue;
        }
        let Some(open) = l.find('(') else { continue };
        let head = l[..open].trim_end();
        let name = &head[head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i + 1)..];
        if name.starts_with("fdg_") && !v.iter().any(|x| x == name) {
            v.push(name.to_string());
        }
    }
    v
}

/// FLEDGE_COMMIT for `fledge --version`: given by the environment (release builds), else the short hash of HEAD,
/// else nothing (a source archive without git).
fn commit() {
    println!("cargo:rerun-if-env-changed=FLEDGE_COMMIT");
    let git = |a: &[&str]| {
        let o = std::process::Command::new("git").args(a).output().ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let c = match std::env::var("FLEDGE_COMMIT") {
        Ok(c) => c,
        Err(_) => {
            // run again when HEAD moves: the file HEAD and the branch it names (loose or packed);
            // only files that exist, else cargo would run this script on every build
            let mut watch = vec![git(&["rev-parse", "--git-path", "HEAD"]), git(&["rev-parse", "--git-common-dir"]).map(|d| format!("{d}/packed-refs"))];
            if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"]) {
                watch.push(git(&["rev-parse", "--git-path", &r]));
            }
            for p in watch.into_iter().flatten() {
                if std::path::Path::new(&p).exists() {
                    println!("cargo:rerun-if-changed={p}");
                }
            }
            git(&["rev-parse", "--short=10", "HEAD"]).unwrap_or_default()
        }
    };
    println!("cargo:rustc-env=FLEDGE_COMMIT={c}");
}
