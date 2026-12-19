//! `fledge build --target wasm32-wasi` and `--target wasm32-browser` (experimental, spec/wasm.md): the C of a
//! release build in one file, compiled by the clang of wasi-sdk against wasi-libc.
use fledge::{ast, cgen, modules::Files, stdlib};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// a WASI command module, for wasmtime, wasmer, node:wasi
    Wasi,
    /// the same module with old-style wasm exceptions, which every browser runs, and NAME.mjs that gives it a small WASI
    Browser,
}

pub const TARGETS: &str = "wasm32-wasi (also wasm32-wasip1) and wasm32-browser (also wasm32-unknown)";

pub fn parse(t: &str) -> Option<Kind> {
    match t {
        "wasm32-wasi" | "wasm32-wasip1" => Some(Kind::Wasi),
        "wasm32-browser" | "wasm32-unknown" | "wasm32-unknown-unknown" => Some(Kind::Browser),
        _ => None,
    }
}

/// Standard modules that cannot work in wasm32, and what they lack there.
pub const MISSING: &[(&str, &str)] = &[
    ("audio", "audio devices"),
    ("crypto", "libsodium"),
    ("http", "sockets"),
    ("image", "the vendored stb library"),
    ("jobs", "threads and signals"),
    ("llm", "sockets (http)"),
    ("mail", "sockets (http)"),
    ("postgres", "sockets and libpq"),
    ("process", "processes and signals"),
    ("sqlite", "libsqlite3"),
    ("terminal", "a terminal (termios)"),
    ("websocket", "sockets"),
    ("window", "windows and a GPU"),
    ("zip", "libz and libzip"),
];

/// FDG0017 when the program needs what wasm32 lacks: such standard modules, or C libraries of `link`.
pub fn check(files: &Files, p: &ast::Prog) -> Result<(), String> {
    let mut bad: Vec<String> = vec![];
    for f in files.all.iter().filter(|f| f.std) {
        if let Some((m, why)) = MISSING.iter().find(|m| m.0 == f.path) {
            bad.push(format!("`use {m}` (needs {why})"));
        }
    }
    // libraries of the standard modules above are named by their module
    let of_std = |l: &str| bad.iter().any(|b| [("sodium", "crypto"), ("pq", "postgres"), ("sqlite3", "sqlite"), ("z", "zip"), ("zip", "zip")].iter().any(|(x, m)| *x == l && b.starts_with(&format!("`use {m}`"))));
    let libs: Vec<String> = p.native.libs.iter().filter(|l| !of_std(l)).map(|l| format!("`link \"{l}\"` (a native library; a C file of `link` is compiled for wasm instead)")).collect();
    bad.extend(libs);
    if let Some(f) = fledge::conc::first_spawn(p) {
        bad.push(format!("`spawn` in `{f}` (needs threads; `parallel` runs on one thread there)"));
    }
    if bad.is_empty() {
        return Ok(());
    }
    Err(format!("FDG0017: wasm32 builds cannot have {}; build without --target for this machine, or leave these out", bad.join(", ")))
}

/// The folder of wasi-sdk: WASI_SDK_PATH, else the usual places.
pub fn sdk() -> Result<PathBuf, String> {
    let ok = |d: &Path| d.join("bin/clang").is_file() && d.join("share/wasi-sysroot").is_dir();
    if let Some(d) = std::env::var_os("WASI_SDK_PATH").filter(|d| !d.is_empty()).map(PathBuf::from) {
        return if ok(&d) { Ok(d) } else { Err(format!("WASI_SDK_PATH={} has no bin/clang and share/wasi-sysroot", d.display())) };
    }
    let mut places: Vec<PathBuf> = vec!["/opt/wasi-sdk".into(), "/usr/local/wasi-sdk".into(), "/usr/lib/wasi-sdk".into()];
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        for d in [h.join(".local/share"), h.join("opt"), h.clone()] {
            // wasi-sdk-35.0-arm64-macos and the like: the newest first
            let mut found: Vec<PathBuf> = std::fs::read_dir(&d).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wasi-sdk"))).collect();
            found.sort();
            places.extend(found.into_iter().rev());
        }
    }
    places.into_iter().find(|d| ok(d)).ok_or_else(|| {
        "no wasi-sdk found: download a release of https://github.com/WebAssembly/wasi-sdk, unpack it and set WASI_SDK_PATH to its folder (or put it in /opt/wasi-sdk)".to_string()
    })
}

/// Builds `out` (a .wasm file); for the browser also the glue next to it, OUT without .wasm plus .mjs.
pub fn build(p: &ast::Prog, dir: &Path, out: &str, kind: Kind, keep: Option<&str>, time: bool, runtime: &str) -> Result<(), String> {
    let t = std::time::Instant::now();
    // JavaScript interop (spec/interop.md): a reactor module that imports the functions of linked .js files and
    // exports the `@export fn`s, with glue made for their types
    let interop = kind == Kind::Browser && (!p.native.js.is_empty() || p.attrs.iter().any(|a| a.name == "export"));
    if kind == Kind::Wasi && (!p.native.js.is_empty() || p.attrs.iter().any(|a| a.name == "export")) {
        return Err("FDG0017: JavaScript (`link \"x.js\"`, `@export fn`) needs --target wasm32-browser".into());
    }
    let with_js;
    let runtime = if interop {
        with_js = format!("#define TN_JS 1\n{runtime}");
        with_js.as_str()
    } else {
        runtime
    };
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    let c = cgen::emit(p, runtime, &std_c, true).units.swap_remove(0);
    if let Some(keep) = keep {
        std::fs::write(keep, &c).map_err(|e| format!("cannot write {keep}: {e}"))?;
    }
    let src = dir.join("prog.c");
    std::fs::write(&src, &c).map_err(|e| e.to_string())?;
    if time {
        eprintln!("codegen: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    let t = std::time::Instant::now();
    let sdk = sdk()?;
    let mut cmd = fledge::deep::cc(sdk.join("bin/clang"));
    cmd.arg("--target=wasm32-wasip1").arg(format!("--sysroot={}", sdk.join("share/wasi-sysroot").display()));
    cmd.args(["-O3", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w"]).args(fledge::deep::seen().then_some(fledge::deep::BRACKETS));
    // setjmp/longjmp (runtime errors, `parallel`) as wasm exceptions: the standard ones for WASI engines,
    // the older ones that all browsers have for the browser
    cmd.args(["-mllvm", "-wasm-enable-sjlj", "-mllvm"]).arg(format!("-wasm-use-legacy-eh={}", kind == Kind::Browser));
    // 8 MB of stack, as native builds have (wasi-sdk gives 64 KB), below the data, so that an overflow traps
    // instead of writing over it; no names of functions
    cmd.args(["-Wl,-z,stack-size=8388608", "-Wl,--stack-first", "-Wl,--strip-all"]);
    if interop {
        cmd.args(["-mexec-model=reactor", "-Wl,--export-table"]);
    }
    cmd.arg(&src).args(&p.native.cfiles).args(["-lsetjmp", "-o", out]);
    let o = cmd.output().map_err(|e| format!("{}: {e}", sdk.join("bin/clang").display()))?;
    if !o.status.success() {
        return Err(format!("{} failed: {}", sdk.join("bin/clang").display(), String::from_utf8_lossy(&o.stderr)));
    }
    if kind == Kind::Browser {
        let glue = Path::new(out).with_extension("mjs");
        let name = Path::new(out).file_name().unwrap().to_string_lossy().into_owned();
        let mut text = GLUE.replace("PROGRAM.wasm", &name);
        // glue only for the functions the module imports: clang drops the extern fns nobody calls
        let glue_js = if interop { Some(crate::js::glue(p, &crate::js::imports(&std::fs::read(out).map_err(|e| e.to_string())?))?) } else { None };
        if let Some(g) = &glue_js {
            text = text.replace("/*FLEDGE_IMPORTS*/", &g.imports).replace("\t/*FLEDGE_JS*/\n", &g.setup).replace("/*FLEDGE_EXPORTS*/ {}", &g.exports);
            // the linked modules next to the glue, which imports them by these names
            let at = Path::new(out).parent().unwrap_or(Path::new(""));
            for (n, t) in &p.native.js {
                std::fs::write(at.join(n), t).map_err(|e| format!("cannot write {n}: {e}"))?;
            }
        }
        std::fs::write(&glue, text).map_err(|e| format!("cannot write {}: {e}", glue.display()))?;
    }
    if time {
        eprintln!("compile: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    Ok(())
}

/// The JavaScript of the browser target: a WASI with output, arguments, clocks and random numbers, no files.
const GLUE: &str = include_str!("wasm_glue.mjs");
