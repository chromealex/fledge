use std::fmt::Write;

/// AVX code of gcc on Win64: see UNALIGNED in src/lib.rs.
fn unaligned(b: &mut cc::Build) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        b.flag("-Wa,-muse-unaligned-vector-move");
    }
}

/// See gcc_flags in src/lib.rs.
fn no_bit_cp(b: &mut cc::Build) {
    b.flag_if_supported("-fno-ipa-bit-cp");
}

fn main() {
    commit();
    println!("cargo:rerun-if-changed=src/runtime.c");
    println!("cargo:rerun-if-changed=src/vm.c");
    println!("cargo:rerun-if-changed=src/vm_loop.h");
    println!("cargo:rerun-if-changed=src/profile.c");
    println!("cargo:rerun-if-changed=std");
    // Without this cc-rs targets the version of the installed SDK (say macOS 26), while rustc targets 11.0,
    // so the runtime would claim to need a newer macOS than the compiler that links it.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") && std::env::var_os("MACOSX_DEPLOYMENT_TARGET").is_none() {
        std::env::set_var("MACOSX_DEPLOYMENT_TARGET", "11.0");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        panic!("Fledge on Windows builds with MinGW-w64: stable-x86_64-pc-windows-gnu with gcc or stable-aarch64-pc-windows-gnullvm with MSYS2 CLANGARM64 (see README)");
    }
    // The C code of the standard modules, std/NAME.c, is part of the runtime library.
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("std");
    let mut cs: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "c")).collect();
    cs.sort();
    // wasm32 (the playground, tools/play/build.sh): the interpreter only, with the C of the clang of wasi-sdk and
    // only the modules that wasm32 has (WASM_MISSING in src/stdlib.rs).
    let wasm = std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("wasm");
    if wasm {
        let missing = wasm_missing();
        println!("cargo:rerun-if-changed=src/stdlib.rs");
        println!("cargo:rerun-if-env-changed=WASI_SDK_PATH");
        cs.retain(|c| !missing.iter().any(|m| *m == c.file_stem().unwrap().to_string_lossy()));
    }
    let new = || {
        let mut b = cc::Build::new();
        if wasm {
            let sdk = std::path::PathBuf::from(std::env::var("WASI_SDK_PATH").expect("the wasm32 build needs WASI_SDK_PATH (spec/wasm.md)"));
            b.compiler(sdk.join("bin/clang")).flag(format!("--sysroot={}", sdk.join("share/wasi-sysroot").display()));
            // setjmp/longjmp (runtime errors) as the older wasm exceptions, which every browser runs
            b.flag("-mllvm").flag("-wasm-enable-sjlj").flag("-mllvm").flag("-wasm-use-legacy-eh=true").flag("-w");
        }
        no_bit_cp(&mut b);
        b
    };
    let mut b = new();
    unaligned(&mut b);
    b.file("src/runtime.c").opt_level(2).pic(true);
    if std::env::var("TARGET").as_deref() == Ok("aarch64-pc-windows-gnullvm") {
        // Keep the frame chain for fledge profile across JIT -> runtime -> callback.
        b.flag("-fno-omit-frame-pointer");
    }
    // std/lib/*.c: C code that includes vendored libraries (vendor/). It is only part of the runtime library,
    // which every build links; it is not pasted into release builds, so it may be large.
    let lib = dir.join("lib");
    let mut libs: Vec<_> = std::fs::read_dir(&lib).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "c")).collect();
    libs.sort();
    if wasm {
        libs.clear(); // vendored libraries of image and the like
    }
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
    if std::env::var("TARGET").as_deref() == Ok("aarch64-pc-windows-gnullvm") {
        // ARM64 COFF does not have a partial linker. Only the vendored objects
        // may be added to a static library alongside the private runtime unit.
        new().files(&libs).include("vendor").opt_level(2).warnings(false).cargo_metadata(false).compile("fledgevendor");
    }
    // the loop of the bytecode interpreter, see vm.rs
    // At a fixed place within a cache line: otherwise any change elsewhere in the program moves the loop, and its
    // speed with it, by up to 8% (same instructions).
    new().file("src/vm.c").file("src/profile.c").opt_level(3).pic(true).flag("-ffp-contract=off").flag_if_supported("-falign-functions=64").compile("fledgevm");
    if wasm {
        // setjmp and longjmp of wasi-sdk; a copy, since its folder would also give its own libc to the linker,
        // which must use the one of Rust
        let sdk = std::env::var("WASI_SDK_PATH").unwrap();
        let out = std::env::var("OUT_DIR").unwrap();
        std::fs::copy(format!("{sdk}/share/wasi-sysroot/lib/wasm32-wasip1/libsetjmp.a"), format!("{out}/libfledgesetjmp.a")).unwrap();
        println!("cargo:rustc-link-lib=static=fledgesetjmp");
    }
    // The runtime unit of release builds, ready made; flags as in build_release in main.rs.
    let mut b = new();
    unaligned(&mut b);
    b.file("src/runtime.c").define("TN_UNIT_RT", None).opt_level(3).pic(true).warnings(false);
    for f in ["-fno-common", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-ffunction-sections", "-fdata-sections", "-w"] {
        b.flag_if_supported(f);
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { // there libraries need them, see main.rs
        b.flag_if_supported("-fno-unwind-tables").flag_if_supported("-fno-asynchronous-unwind-tables");
    }
    let objs = b.compile_intermediates();
    std::fs::copy(&objs[0], std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("rt.o")).unwrap();
    if !wasm {
        println!("cargo:rustc-link-lib=m"); // wasm32: part of libc
    }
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
    // The code that `fledge run` of a short script runs lies together (tools/order.sh, tools/order_interp.sh): starting touches fewer pages of
    // the binary, 3.7 instead of 6.0 MB for hello world.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for bin in ["fledge", "fledge-interp"] {
            println!("cargo:rerun-if-changed=tools/{bin}.order");
            let order = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(format!("tools/{bin}.order"));
            if order.exists() {
                println!("cargo:rustc-link-arg-bin={bin}=-Wl,-order_file,{}", order.display());
            }
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=shell32"); // CommandLineToArgvW
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"); // 8 MB for `fledge run`, as on Linux and macOS
    }
    // For `fledge run`: the functions of std/*.c by name. Naming them here also keeps the linker from dropping them.
    let mut out = format!("/// C code of the standard modules: name and text\npub static STD_C: &[(&str, &str)] = &[\n{list}];\n");
    out += "extern \"C\" {\n";
    for s in &syms {
        let _ = writeln!(out, "    fn {s}();");
    }
    out += "}\n/// functions of std/*.c that Fledge code calls\npub static STD_SYMS: &[(&str, unsafe extern \"C\" fn())] = &[\n";
    for s in &syms {
        let _ = writeln!(out, "    ({s:?}, {s}),");
    }
    out += "];\n";
    if wasm {
        // wrappers that take the integers and floats of a call as two arrays (fn symbol in src/interp.rs)
        let (mut c, mut seen) = (String::from("#include <stdint.h>\n#include <string.h>\n"), vec![]);
        out += "extern \"C\" {\n";
        let mut table = String::new();
        let mut protos: Vec<_> = cs.iter().flat_map(|f| prototypes(&std::fs::read_to_string(f).unwrap())).collect();
        // <math.h>, which `use math` and vectors call by name
        for (n, names) in [(1, "sin cos tan asin acos atan sinh cosh tanh asinh acosh atanh exp exp2 expm1 log log2 log10 log1p sqrt cbrt fabs ceil floor trunc round rint nearbyint"), (2, "atan2 pow hypot fmod fmin fmax copysign")] {
            for f in names.split(' ') {
                protos.push(("double", f.to_string(), vec!["double"; n]));
                protos.push(("float", format!("{f}f"), vec!["float"; n]));
            }
        }
        {
            for (ret, name, params) in protos {
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name.clone());
                let (mut decl, mut args, mut ni, mut nf) = (vec![], vec![], 0, 0);
                for t in &params {
                    decl.push(t.to_string());
                    args.push(match *t {
                        "double" => (format!("f[{nf}]"), nf += 1).0,
                        "float" => (format!("tw_f32(f[{nf}])"), nf += 1).0,
                        "void *" => (format!("(void *)(intptr_t)i[{ni}]"), ni += 1).0,
                        t => (format!("({t})i[{ni}]"), ni += 1).0,
                    });
                }
                let d = if decl.is_empty() { "void".to_string() } else { decl.join(", ") };
                let call = format!("{name}({})", args.join(", "));
                let body = match ret {
                    "void" => format!("{call}; return 0;"),
                    "double" => format!("double r = {call}; uint64_t u; memcpy(&u, &r, 8); return u;"),
                    "float" => format!("float r = {call}; uint32_t u; memcpy(&u, &r, 4); return u;"),
                    "void *" => format!("return (uint64_t)(intptr_t){call};"),
                    _ => format!("return (uint64_t)(int64_t){call};"),
                };
                let _ = writeln!(c, "{ret} {name}({d});\nuint64_t tw_{name}(const int64_t *i, const double *f) {{ (void)i; (void)f; {body} }}");
                let _ = writeln!(out, "    fn tw_{name}(i: *const i64, f: *const f64) -> u64;");
                let _ = writeln!(table, "    ({name:?}, tw_{name}),");
            }
        }
        out += &format!("}}\n/// wasm32: the functions of std/*.c, each behind a wrapper of one type (fn symbol in src/interp.rs)\npub const STD_WRAPS: &[(&str, unsafe extern \"C\" fn(*const i64, *const f64) -> u64)] = &[\n{table}];\n");
        // a float in the low half of the bits of a double, as the interpreter passes it
        c = c.replace("#include <string.h>\n", "#include <string.h>\nstatic float tw_f32(double d) { uint64_t u; memcpy(&u, &d, 8); uint32_t w = (uint32_t)u; float x; memcpy(&x, &w, 4); return x; }\n");
        let file = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("wasm_calls.c");
        std::fs::write(&file, c).unwrap();
        new().file(&file).opt_level(2).compile("fledgewasmcalls");
    }
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("std_c.rs"), out).unwrap();
}

/// The C type of a parameter or result as wasm32 sees it: pointers are `void *`, small integers `int32_t`.
fn wasm_type(t: &str) -> &'static str {
    let t = t.trim();
    if t.contains('*') {
        return "void *";
    }
    let t = t.trim_start_matches("const ").trim();
    match t {
        "void" => "void",
        "double" => "double",
        "float" => "float",
        "int64_t" | "uint64_t" | "long long" | "unsigned long long" => "int64_t",
        _ => "int32_t", // int, int32_t, uint32_t, _Bool, uint8_t, size_t and long (32 bits in wasm32)
    }
}

/// Result, name and parameters of each `fdg_` function defined in a C file, in wasm32 types.
fn prototypes(src: &str) -> Vec<(&'static str, String, Vec<&'static str>)> {
    let mut v = vec![];
    for l in src.lines() {
        if l.starts_with(|c: char| c.is_whitespace() || "#/*}".contains(c)) || l.starts_with("static") || l.starts_with("typedef") || l.trim_end().ends_with(';') {
            continue;
        }
        let (Some(open), Some(close)) = (l.find('('), l.find(')')) else { continue };
        let head = l[..open].trim_end();
        let at = head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i + 1);
        let name = &head[at..];
        if !name.starts_with("fdg_") {
            continue;
        }
        let params = l[open + 1..close].trim();
        let params = if params.is_empty() || params == "void" {
            vec![]
        } else {
            params.split(',').map(|p| {
                let p = p.trim();
                // drop the name: the last word, unless the type ends in a star
                let cut = p.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i + 1);
                wasm_type(if cut == 0 { p } else { &p[..cut] })
            }).collect()
        };
        v.push((wasm_type(&head[..at]), name.to_string(), params));
    }
    v
}

/// Standard modules that wasm32 lacks: the names of WASM_MISSING in src/stdlib.rs.
fn wasm_missing() -> Vec<String> {
    let s = std::fs::read_to_string("src/stdlib.rs").unwrap();
    let s = s.split("pub const WASM_MISSING").nth(1).expect("WASM_MISSING in src/stdlib.rs").split("];").next().unwrap();
    s.lines().filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next().map(String::from)).collect()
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
