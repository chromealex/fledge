//! Fledge as a library: the front end, the interpreter and the C embedding API (see spec/embedding.md and
//! include/fledge.h), and the Cranelift JIT (clif.rs) that `fledge run` and embedded programs use.
// The playground (tools/play, wasm32) has no machine code: neither the JIT nor the embedding API.
mod anew;
pub(crate) mod joins;
pub(crate) mod regions;
pub mod ast;
pub mod bind;
pub mod bounds;
pub mod cache;
pub mod caps;
pub mod cfg;
pub mod cgen;
pub mod check;
pub mod complete;
#[cfg(not(target_family = "wasm"))]
pub mod clif;
pub mod conc;
pub mod contracts;
pub mod cover;
pub mod delete;
pub mod linear;
pub mod derive;
pub mod debuginfo;
pub mod dap;
pub mod diag;
pub mod doctor;
#[cfg(not(target_family = "wasm"))]
pub mod embed;
#[cfg(not(target_family = "wasm"))]
pub mod embed_co;
#[cfg(not(target_family = "wasm"))]
pub mod embed_jit;
pub mod explain;
pub mod export;
pub mod fast;
pub mod fmt;
pub mod foreign;
pub mod hot;
pub mod init;
pub mod iface;
pub mod inline;
pub mod cret;
#[cfg(not(target_family = "wasm"))]
pub mod jit;
pub mod interp;
pub(crate) mod lean;
pub mod lexer;
pub mod lift;
pub mod links;
pub mod lint;
#[cfg(not(target_family = "wasm"))]
pub mod lite;
pub mod loop_ranges;
pub mod lsp;
pub mod mcp;
pub mod modules;
pub mod names;
pub mod native;
pub mod outline;
pub mod own;
pub mod parser;
pub mod pkg;
pub mod profile;
pub mod prop;
pub mod query;
pub mod refute;
pub mod shader;
pub mod stdlib;
pub mod values;
pub mod winmd;
pub mod wrap;

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_set_files(t: *const std::ffi::c_char);
    fn tn_caps_set(spec: *const std::ffi::c_char);
}

/// The command itself failed: JSON on standard output, exit code 2.
pub fn die(m: String) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0000\",\"message\":{}}}]}}", diag::esc(&m));
    exit(2)
}
/// Ends the compiler; inside `fledge watch --hot` the code says whether the program had started (hot::compiling).
pub fn exit(code: i32) -> ! {
    std::process::exit(if hot::not_started() { hot::NOT_STARTED } else { code })
}

pub fn need_main(p: &ast::Prog) -> usize {
    p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap_or_else(|| die("no `fn main()` in this file".into()))
}

/// `--trace` (and `build -g`): compiled code and the interpreters keep the calls that run, so that a runtime
/// error lists them (spec/debugging.md). Set once, before anything is compiled.
pub static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn trace() -> bool {
    TRACE.load(std::sync::atomic::Ordering::Relaxed)
}

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_set_trace(t: *const std::ffi::c_char);
    fn tn_del_delay(n: i64);
}
/// The names of the functions for traces, one per line, as JSON text without the quotes.
pub fn trace_names(p: &ast::Prog) -> String {
    p.funcs.iter().map(|f| format!("{}\n", &diag::esc(&f.name)[1..diag::esc(&f.name).len() - 1])).collect()
}
/// Give the runtime the names of the functions, for traces, when they are kept.
pub fn set_trace(p: &ast::Prog) {
    if trace() {
        let names = trace_names(p);
        let table = std::ffi::CString::new(names).unwrap();
        unsafe { tn_set_trace(table.into_raw()) };
    }
}

/// Tell the runtime which lines belong to which file, if there are several, and what the program may do.
pub fn set_files(p: &ast::Prog) {
    set_caps(p.caps.as_deref());
    if p.has_delete() {
        unsafe { tn_del_delay(delete::DELAY) };
    }
    if !p.files.is_empty() {
        let table = std::ffi::CString::new(p.files.as_str()).unwrap();
        unsafe { tn_set_files(table.into_raw()) }; // for as long as the program runs
    }
}

/// What the program may do from now on (spec/permissions.md); None: everything.
pub fn set_caps(spec: Option<&str>) {
    let c = spec.map(|s| std::ffi::CString::new(s).unwrap_or_default());
    unsafe { tn_caps_set(c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())) }; // the runtime copies it
}

/// C compilers to try, in order. Windows: MinGW-w64 gcc, which has the POSIX parts the runtime needs (unistd.h).
pub const CCS: &[&str] = if cfg!(all(windows, target_arch = "aarch64")) {
    // A plain clang on PATH may be MSVC, or an x64 compiler under emulation.
    &["aarch64-w64-mingw32-clang", "aarch64-w64-mingw32-gcc"]
} else if cfg!(windows) {
    &["gcc", "x86_64-w64-mingw32-gcc"]
} else {
    &["cc", "clang", "gcc"]
};
/// macOS: the C compiler makes code for the architecture of this fledge. Without the flag it takes that of the program
/// that started fledge, x86-64 under an Intel shell or terminal on Apple silicon, and the parts do not link.
pub const ARCH: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    &["-arch", "arm64"]
} else if cfg!(target_os = "macos") {
    &["-arch", "x86_64"]
} else {
    &[]
};
/// Linker flags that drop functions and data nothing refers to (the runtime has many a program does not use).
pub const GC_SECTIONS: &[&str] = if cfg!(target_os = "macos") {
    &["-Wl,-dead_strip"]
} else if cfg!(windows) {
    &[]
} else {
    &["-Wl,--gc-sections"]
};
/// Windows gives the main thread 1-2 MB of stack; Linux and macOS 8 MB. The same depth of recursion everywhere.
/// Also Winsock, for http and websocket (the linker takes it only when a program uses them), and no time of the build
/// in the .exe: the same source gives the same file (tests/determinism.sh).
pub const STACK: &[&str] = if cfg!(windows) { &["-Wl,--stack,8388608", "-Wl,--no-insert-timestamp", "-lws2_32"] } else { &[] };
/// gcc on Win64 aligns the stack to 16 bytes only (gcc bug 54412), but loads and stores 32-byte AVX values there with
/// instructions that need 32: the assembler writes the unaligned ones (binutils 2.38). Also in build.rs.
pub const UNALIGNED: &[&str] = if cfg!(all(windows, target_arch = "x86_64")) { &["-Wa,-muse-unaligned-vector-move"] } else { &[] };

/// Run the first C compiler of `cmds` that is installed.
pub fn cc(cmds: &[&str], args: &[String]) -> Result<(), String> {
    for c in cmds {
        match std::process::Command::new(c).args(ARCH).args(args).output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => return Err(format!("{c} failed: {}", String::from_utf8_lossy(&o.stderr))),
            Err(_) => continue,
        }
    }
    Err(format!("none of these compilers is installed: {}", cmds.join(", ")))
}
