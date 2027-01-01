mod cross;
mod bind_c;
mod repl;
mod js;
mod wasm;

// the compiler without the JIT is the library, see lib.rs
use fledge::jit::{isa, SYMS, WIDE_SYMS};
use fledge::{ast, cgen, clif, diag, interp, modules, native, outline, stdlib};
use fledge::cc;
pub use fledge::{die, need_main, set_files};

use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use diag::esc;
use modules::Files;
use std::collections::HashMap;
use fledge::exit;
use std::time::Instant;

static RUNTIME_C: &str = include_str!("runtime.c");
static RUNTIME_A: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libfledgert.a"));
/// the runtime unit of release builds, see TN_UNIT_RT in runtime.c
static RUNTIME_O: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rt.o"));

#[link(name = "fledgert", kind = "static")]
#[allow(clashing_extern_declarations)] // interp.rs declares them with their types
extern "C" {
    fn tn_init();
    fn tn_finish() -> i32;
    fn tn_set_traps(t: *const u8);
    fn tn_set_args(argc: std::ffi::c_int, argv: *const *const std::ffi::c_char);
    fn tn_try(f: extern "C" fn()) -> *const std::ffi::c_char;
    fn tn_test_report(text: *const *const u8, n: *const i64);
    fn tn_add_traps(t: *const u8) -> i64;
    fn tn_snap_stats(out: *mut i64);
    fn tn_snap_set_mode(m: i64);
}


/// `fledge --version`: the version of Cargo.toml, and the commit when built from git (build.rs).
fn version() -> String {
    match option_env!("FLEDGE_COMMIT").filter(|c| !c.is_empty()) {
        Some(c) => format!("fledge {} ({c})", env!("CARGO_PKG_VERSION")),
        None => format!("fledge {}", env!("CARGO_PKG_VERSION")),
    }
}

const HELP: &str = concat!("Fledge ", env!("CARGO_PKG_VERSION"), "

  fledge check FILE               find errors, print JSON
  fledge fix FILE                 apply the suggested fixes to all files of the program;
                                  --preview only shows the edits, as JSON
  fledge fmt [--check] FILE...    one tab per block level, no spaces around binary operators;
                                  --check only lists the files
  fledge test FILE                run the tests, print JSON
  fledge test --seed N --cases N FILE  property tests (`use prop`) from seed N, N cases each
  fledge test --update FILE       also rewrite snapshots of snap() that differ; --ci: write none
  fledge test --filter TEXT --in FILE2 FILE  only tests with TEXT in their name, only those of the file FILE2
  fledge test --list FILE         the names and places of the tests, as JSON; runs none
  fledge test --coverage FILE     also the lines that did not run; --coverage=text: as a table;
                                  --lcov OUT: also in the LCOV format, in the file OUT
  fledge run FILE [ARGS]          compile in memory and run; ARGS go to the program
  fledge run --interpret FILE     run without making machine code (also test, eval, repl, watch)
  fledge FILE [ARGS]              the same; so `#!/usr/bin/env fledge` can start a file
  fledge build FILE [-o OUT]      fast native build
  fledge build --release FILE     optimised native build (needs clang or gcc)
  fledge build --release --native FILE   the same for the processor of this machine only
  fledge build --release --wide FILE   x86-64: loops also get code for AVX2, used where the processor has it
  fledge build --release --contracts=all FILE  also check ensures and invariant (release keeps requires)
  --no-contracts                  (run, test, build) check no requires, ensures or invariant
  fledge build --release --emit-c C FILE  also keep the generated C in the file C
  fledge build --release --shared-runtime FILE  the runtime in a library next to the program
                                  (libfledgert-HASH.dylib or .so), which the program loads from there
  fledge build --release --lib static|shared FILE [-o OUT]  a C library of the `@export fn`s and a header
  fledge build --lib static|shared [--asan] FILE  a debug library: stops a call that gets an expired result
                                  (FDG1031); --asan: built with AddressSanitizer. --prefix NAME_ before
                                  the C names of either kind
  fledge build --target wasm32-wasi FILE  WebAssembly for WASI (wasmtime); wasm32-browser also writes
                                  OUT.mjs, which runs it in a page or node (experimental, needs wasi-sdk)
  fledge build --target wasm32-emscripten --lib static FILE [-o OUT.c]  the C of a library, its header and OUT.js,
                                  its JavaScript, for emcc OUT.c --js-library OUT.js (spec/interop.md)
  fledge build --target T FILE    for a phone: T is aarch64-apple-ios, aarch64-apple-ios-sim,
                                  aarch64-linux-android, x86_64-linux-android, ... (experimental, spec/mobile.md)
  --feature NAME                  (run, test, check, build) feature(\"NAME\") is true; --target-os, --target-arch
                                  set target.os and target.arch (spec/conditional.md)
  fledge build -g FILE            debug build for lldb and gdb (C, no optimisation); with --release: optimised
  fledge run --trace FILE         runtime errors list the calls that led to them (also test, build)
  fledge outline [--all] FILE...  print constants, types and function headers, without bodies;
                                  --all: also of the files that FILE uses
  fledge outline --calls NAME FILE  where a function, type or constant is used, as JSON
  fledge context NAME|FILE [PATH]  a definition with what it needs, its callers and tests; or the headers of a file
  fledge query defs|uses|callers|callees|dependencies|tests NAME [PATH]  where a name is defined and used, as JSON
  fledge query type FILE:LINE:COL  what stands at a place, its type and where it is defined
  fledge api MODULE|FILE|FOLDER   public headers, as JSON
  fledge impact NAME|FILE|-       what a change reaches, and its tests; `-` reads a diff from standard input
  fledge verify [PATH] [--changed NAME|FILE|-]  check, formatting and tests in one call
  fledge rename NAME NEW [PATH]   the edits of a checked rename, as JSON; --write saves them
  fledge mcp [--root DIR]         the same for agents, as an MCP server; reads only (--allow-write, --allow-run)
  fledge eval CODE [ARGS]         run statements and print the value of the last one
  fledge repl                     read code from standard input; definitions stay
  fledge watch FILE [run|test|check] [ARGS]  run again whenever a file of the program changes
  fledge watch --hot FILE [ARGS]  EXPERIMENTAL: put changed functions into the running program
  fledge lint [--fix] [--skip CODES] FILE...  find code that runs but is surely not meant (spec/lint.md)
  fledge profile FILE [ARGS]      run the program and tell where its time goes (spec/profile.md); --text: as a table;
                       -o OUT.json for speedscope.app, -o OUT folded stacks; --seconds N stops it then
  fledge init [DIR]               start a program: fledge.toml, main.fdg with a test, .gitignore, AGENTS.md
  fledge doctor [--text]          what this machine has for Fledge, what is missing and how to get it; changes nothing
  fledge completion SHELL         a script that completes commands; SHELL: bash, zsh, fish, powershell
  fledge shader FILE --target T [-o OUT]  GPU code of the shaders in FILE; T: msl, wgsl, spirv, hlsl, hlsl50, hlsl30, glsl, webgl2
                       [--entry NAME]   only this entry point (GLSL has one per text)
                       [--entry-main]   export that SPIR-V entry as main
                       [--resources]    not the code, but its entry points and their resources, as JSON
  fledge bind OUT.fdg --plugin API.fdg Interface  Native plugin adapter and C header (experimental)
  fledge bind OUT.fdg --winmd W NAME...  Fledge bindings of Win32/COM NAMEs from Windows metadata
  fledge lsp                      language server for editors, over standard input and output
  fledge dap                      debug adapter for editors (DAP over lldb-dap); launch a .fdg `program`
  fledge spec                     print the language reference (give it to your agent)
  fledge spec NAME                print the page of a topic (codes, errors, generics, ...) or of the
                                  standard module NAME (`use NAME`); `fledge spec --json [NAME [SECTION]]`
  fledge explain FDG0005          what an error code means, a wrong and a fixed example; also 0005 or 5,
                                  or the JSON of a command on standard input: fledge check F | fledge explain
  fledge add|remove|update|fetch|vendor|hash|publish|yank|search   packages (EXPERIMENTAL): fledge add --help
  --allow LIST (check, fix, test, run, build)  grant capabilities: net,read:./data (spec/permissions.md);
                                  `fledge fix --allow none FILE` adds the `allow` line a program needs
  fledge --version                print the version (also -V)

FILE is the main file of a program; the files it uses are found from there.
Add --time before FILE to see how long each step took (on stderr).");

/// Capabilities of --allow, for every reading of the program.
static ALLOW: std::sync::OnceLock<Option<Vec<fledge::caps::Item>>> = std::sync::OnceLock::new();

/// Capabilities that replace those of the program: `test --host-allow`, which `fledge mcp --allow-run` uses.
static HOST: std::sync::OnceLock<Vec<fledge::caps::Item>> = std::sync::OnceLock::new();
/// `build --release --shared-runtime`: the program calls the runtime in a library of its own, next to it
static SHARED_RT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn shared_rt() -> bool {
    SHARED_RT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Read the program that starts in `main`. `changed`: new contents of some files.
fn read(main: &str, changed: &HashMap<String, String>) -> Files {
    let mut f = Files::read(main, changed.clone()).unwrap_or_else(|e| die(e));
    f.caps.cli = ALLOW.get().cloned().flatten();
    f.caps.host = HOST.get().cloned();
    f
}

/// `hot`: see clif::Env::hot.
fn jit(p: &ast::Prog, tests: bool, hot: Option<usize>) -> (JITModule, clif::Compiled) {
    let mut b = JITBuilder::with_isa(isa(false, true), default_libcall_names());
    for (n, f) in SYMS.iter().chain(stdlib::STD_SYMS).chain(WIDE_SYMS) {
        b.symbol(*n, *f as *const u8);
    }
    if cfg!(windows) {
        // memcpy, fmod and the functions of `extern fn` live in DLLs, not in fledge.exe
        b.symbol_lookup_fn(Box::new(native::lookup));
    }
    // the state of std/random.c, which code from clif.rs reads and changes
    extern "C" {
        static fdg_random_s: u64;
    static fdg_random_on: i32;
        static tn_call_line: i64;
    }
    b.symbol("fdg_random_s", std::ptr::addr_of!(fdg_random_s) as *const u8);
    b.symbol("fdg_random_on", std::ptr::addr_of!(fdg_random_on) as *const u8);
    b.symbol("tn_call_line", std::ptr::addr_of!(tn_call_line) as *const u8);
    // Code and data in one reserved range of addresses: with separate allocations a large program (bench/scale)
    // gets data more than 2 GB away from the code that reads it, which arm64 and x86-64 cannot reach. The range
    // is only reserved, not used, until code goes there. Windows would commit all of it at once.
    if !cfg!(windows) {
        if let Ok(a) = cranelift_jit::ArenaMemoryProvider::new_with_size(3 << 29) {
            b.memory_provider(Box::new(a));
        }
    }
    native::load(p).unwrap_or_else(|e| fail("FDG0009", e));
    let mut m = JITModule::new(b);
    let c = clif::compile(&mut m, p, tests, hot, &[], (0, 0));
    m.finalize_definitions().unwrap();
    (m, c)
}

/// An error of the program that has no place in its source.
fn fail(code: &str, m: String) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", esc(&m));
    exit(1)
}

/// `fledge test` without anything to run is an error: "ok" would say that the program was tested.
fn no_tests(m: &str) -> ! {
    println!("{{\"ok\":false,\"passed\":0,\"failed\":0,\"errors\":[{{\"code\":\"FDG0031\",\"message\":{}}}]}}", esc(m));
    exit(2)
}

/// For `fledge run`, cut off everything after the file name: it belongs to the program, even if it looks like a flag.
fn split_prog_args(args: &mut Vec<std::ffi::OsString>) -> Vec<std::ffi::CString> {
    let (mut i, mut words) = (0, 0);
    while i < args.len() && words < 2 {
        if ["-o", "--emit-c", "--allow", "--feature", "--target-os", "--target-arch", "--lcov", "--filter", "--in"].iter().any(|f| args[i] == *f) {
            i += 1;
        } else if !["--release", "--native", "--wide", "--time", "--help", "--interpret", "--hot", "--no-contracts", "--contracts=all", "--trace", "-g"].iter().any(|f| args[i] == *f) {
            if words == 0 && args[i] != "run" {
                if !is_script(&args[i]) {
                    return vec![];
                }
                // `fledge FILE ARGS` is `fledge run FILE ARGS`, also from a `#!/usr/bin/env fledge` line
                args.insert(i, "run".into());
                words += 1;
                i += 1;
            }
            words += 1;
        }
        i += 1;
    }
    args.split_off(i.min(args.len())).into_iter().map(|a| std::ffi::CString::new(os_bytes(a)).unwrap()).collect()
}

/// The bytes of an argument: as they are on Unix, as UTF-8 on Windows (where the runtime expects UTF-8).
#[cfg(unix)]
fn os_bytes(a: std::ffi::OsString) -> Vec<u8> {
    std::os::unix::ffi::OsStringExt::into_vec(a)
}
#[cfg(not(unix))]
fn os_bytes(a: std::ffi::OsString) -> Vec<u8> {
    a.to_string_lossy().into_owned().into_bytes()
}

/// `fledge fmt [--check] FILE...`: formats the files, or with --check lists those that would change (exit code 1).
fn fmt(args: &[String]) {
    let check = args[0] == "--check";
    let mut changed = vec![];
    for f in &args[check as usize..] {
        let src = std::fs::read_to_string(f).unwrap_or_else(|e| die(format!("cannot read {f}: {e}")));
        let new = fledge::fmt::format(&src);
        if new != src {
            if !check {
                std::fs::write(f, &new).unwrap_or_else(|e| die(format!("cannot write {f}: {e}")));
            }
            changed.push(esc(f));
        }
    }
    let list = changed.join(",");
    if check && !changed.is_empty() {
        println!("{{\"ok\":false,\"unformatted\":[{list}]}}");
        exit(1);
    }
    println!("{{\"ok\":true,\"formatted\":[{list}]}}");
}

/// Commands of `fledge`; any other first word that names a file runs it.
const COMMANDS: &[&str] = &["check", "fix", "fmt", "test", "run", "build", "outline", "spec", "explain", "lsp", "dap", "context", "query", "api", "impact", "verify", "rename", "mcp"];

fn is_script(a: &std::ffi::OsStr) -> bool {
    let s = a.to_string_lossy();
    !COMMANDS.contains(&s.as_ref()) && !s.starts_with('-') && (s.ends_with(".fdg") || std::path::Path::new(a).is_file())
}

/// `fledge fix --migrate-float FILE...`: until version 0.6, `float` was the 64-bit type; now it is a synonym of f32.
/// Rewrites every `float` and `is_float` of the code (not of comments or the text of strings) to `f64` and `is_f64`.
fn migrate_float(files: &[std::ffi::OsString]) {
    let mut bad = false;
    for f in files {
        let Ok(src) = std::fs::read_to_string(f) else {
            eprintln!("cannot read {}", f.to_string_lossy());
            bad = true;
            continue;
        };
        let start = if src.starts_with("#!") { src.find('\n').unwrap_or(src.len()) } else { 0 };
        let toks = match fledge::lexer::lex_from(&src, start, 1) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{}:{}: {} (file left as it is)", f.to_string_lossy(), e.span.line, e.msg);
                bad = true;
                continue;
            }
        };
        let mut out = String::new();
        let mut end = 0;
        let mut n = 0;
        for t in &toks {
            let to = match &t.t {
                fledge::lexer::T::Id(x) if x == "float" => "f64",
                fledge::lexer::T::Id(x) if x == "is_float" => "is_f64",
                _ => continue,
            };
            out.push_str(&src[end..t.sp.s]);
            out.push_str(to);
            end = t.sp.e;
            n += 1;
        }
        out.push_str(&src[end..]);
        if n > 0 {
            std::fs::write(f, out).unwrap_or_else(|e| die(format!("cannot write {}: {e}", f.to_string_lossy())));
            println!("{}: {n}", f.to_string_lossy());
        }
    }
    if bad {
        exit(1);
    }
}

fn main() {
    fledge::quiet_output();
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("{}", version());
        return;
    }
    if let Some(c) = fledge::lite::command(&args) {
        fledge::lite::hand_over(&args);
        fledge::lite::run(c)
    }
    if let Some(cmd @ ("eval" | "repl" | "watch")) = args.first().and_then(|a| a.to_str()) {
        return tools(cmd, &args[1..]);
    }
    if args.first().is_some_and(|a| a == "bind") {
        let a: Vec<String> = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        match fledge::bind::main(&a) {
            Ok(j) => println!("{j}"),
            Err(e) => die(e),
        }
        return;
    }
    if args.first().is_some_and(|a| a == "explain") {
        let codes: Vec<String> = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        exit(fledge::explain::run(&codes));
    }
    if let Some(cmd) = args.first().and_then(|a| a.to_str()).filter(|c| fledge::pkg::COMMANDS.contains(c)) {
        let cmd = cmd.to_string();
        let rest: Vec<String> = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        if rest.iter().any(|a| a == "--help") {
            println!("{}", fledge::pkg::HELP);
            return;
        }
        if let Err(e) = fledge::pkg::cli(&cmd, &rest) {
            let (code, e) = fledge::pkg::split_code(&e);
            println!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", esc(&e));
            exit(1);
        }
        return;
    }
    if let Some(cmd @ ("init" | "doctor" | "lint" | "completion")) = args.first().and_then(|a| a.to_str()) {
        let rest: Vec<String> = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        exit(match cmd {
            "init" => fledge::init::cli(&rest),
            "lint" => fledge::lint::cli(&rest),
            "doctor" => fledge::doctor::cli(&rest, &fledge::doctor::Host { cache: fledge::doctor::cache_path(), wasi: wasm::sdk() }),
            _ => fledge::complete::cli(&rest, &[HELP, fledge::pkg::HELP], &stdlib::FROM.iter().map(|f| f.0[0]).collect::<Vec<_>>()),
        });
    }
    // questions about a program (src/query.rs)
    if let Some(cmd) = args.first().and_then(|a| a.to_str()).filter(|c| fledge::query::COMMANDS.contains(c)) {
        let rest: Vec<String> = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        exit(if cmd == "mcp" { fledge::mcp::serve(&rest) } else { fledge::query::cli(cmd, &rest) });
    }
    if args.len() == 1 && args[0] == "lsp" {
        exit(fledge::lsp::serve());
    }
    if args.len() == 1 && args[0] == "dap" {
        exit(fledge::dap::serve());
    }
    if args.len() >= 4 && args[0] == "__child" {
        return child(&args[1..]);
    }
    if args.len() > 2 && args[0] == "fix" && args[1] == "--migrate-float" {
        return migrate_float(&args[2..]);
    }
    if args.first().is_some_and(|a| a == "profile") {
        // runs as `fledge run`, with what src/profile.rs turns on
        fledge::profile::options(&mut args).unwrap_or_else(|e| die(e));
    }
    let prog_args = split_prog_args(&mut args);
    let mut args: Vec<String> = args.into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let is_test = args.first().is_some_and(|a| a == "test");
    let is_build = args.first().is_some_and(|a| a == "build");
    let entry_main = args.first().is_some_and(|a| a == "shader");
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.remove(i)).is_some();
    let (release, time, help) = (flag("--release"), flag("--time"), flag("--help"));
    let native = flag("--native");
    let wide = flag("--wide");
    let resources = entry_main && flag("--resources");
    let entry_main = entry_main && flag("--entry-main");
    let debug = flag("-g");
    if flag("--trace") || debug {
        fledge::TRACE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let asan = flag("--asan");
    if flag("--shared-runtime") {
        if !release || debug || cfg!(windows) || !is_build {
            die("--shared-runtime goes with build --release, on macOS and Linux".into());
        }
        SHARED_RT.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let interpret = flag("--interpret");
    let hot = flag("--hot");
    let no_contracts = flag("--no-contracts");
    let all_contracts = flag("--contracts=all");
    let list_all = is_test && flag("--all");
    let preview = flag("--preview");
    let json = flag("--json");
    // snapshots (spec/tools.md): `fledge test --update` rewrites those that differ, `--ci` writes none
    let (update, ci) = (is_test && flag("--update"), is_test && flag("--ci"));
    let list_only = is_test && flag("--list");
    let cover_text = is_test && flag("--coverage=text");
    let cover = is_test && flag("--coverage") || cover_text;
    if update || ci {
        // before any thread starts
        std::env::set_var("FLEDGE_SNAP", if update { "update" } else { "ci" });
        unsafe { tn_snap_set_mode(if update { 1 } else { 2 }) };
    }
    if interpret && !["run", "test"].contains(&args.first().map_or("", |a| a.as_str())) {
        die("--interpret works only with run, test, eval, repl and watch".into());
    }
    let mut value = |n: &str| {
        let i = args.iter().position(|a| a == n)?;
        if i + 1 >= args.len() {
            die(format!("{n} needs {}", if n == "--allow" { "a list such as net,read:./data" } else { "a file name" }));
        }
        args.remove(i);
        Some(args.remove(i))
    };
    let out = value("-o");
    let mut pick = Pick::default();
    // `fledge verify` runs only some tests: `--only FILE:LINE,...`
    pick.only = value("--only").map(|v| v.split(',').map(String::from).collect());
    if let Some(h) = value("--host-allow") {
        let _ = HOST.set(fledge::caps::parse(&h, true).unwrap_or_else(|(m, _, _)| die(format!("--host-allow {h}: {m}"))));
    }
    if !is_test && (pick.only.is_some() || HOST.get().is_some()) {
        die("--only and --host-allow work only with test".into());
    }
    let allow = value("--allow").map(|a| fledge::caps::parse(&a, true).unwrap_or_else(|(m, _, _)| die(format!("--allow {a}: {m}"))));
    let _ = ALLOW.set(allow);
    // conditional compilation (spec/conditional.md): features, and a target other than this machine for `check`
    let mut features = vec![];
    while let Some(f) = value("--feature") {
        features.extend(f.split(',').map(String::from));
    }
    let (os, arch) = (value("--target-os"), value("--target-arch"));
    fledge::cfg::set(features, os, arch);
    let lcov = if is_test { value("--lcov") } else { None };
    if is_test {
        pick.names = std::iter::from_fn(|| value("--filter")).collect();
        pick.files = std::iter::from_fn(|| value("--in")).collect();
    }
    let target = value("--target");
    let entry = value("--entry");
    let emit_c = value("--emit-c").or_else(|| std::env::var("FLEDGE_EMIT_C").ok());
    let lib = value("--lib");
    let prefix = value("--prefix");
    let jni = value("--jni");
    // property tests (src/prop.rs): `fledge test --seed N --cases N`
    let mut number = |n: &str| -> Option<u64> {
        let i = args.iter().position(|a| a == n)?;
        match args.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
            Some(v) if is_test && (n == "--seed" || v > 0) => {
                args.drain(i..i + 2);
                Some(v)
            }
            _ if !is_test => die(format!("{n} works only with test")),
            _ => die(format!("{n} needs a number: fledge test {n} 42 FILE")),
        }
    };
    let popts = fledge::prop::Opts { seed: Some(number("--seed").unwrap_or_else(fledge::prop::new_seed)), cases: number("--cases").map(|n| n.min(i64::MAX as u64) as i64) };
    if lib.as_deref().is_some_and(|l| l != "static" && l != "shared") {
        die("--lib takes static or shared".into());
    }
    if lib.is_some() && args.first().is_some_and(|a| a != "build") {
        die("--lib works only with build: `build --lib` for a debug library, `build --release --lib` for the fast one".into());
    }
    if (prefix.is_some() || asan) && lib.is_none() {
        die("--prefix and --asan work only with build --lib".into());
    }
    if (prefix.is_some() || asan) && target.is_some() {
        die("--prefix and --asan work only with a library for this machine, without --target".into());
    }
    if shared_rt() && (lib.is_some() || target.is_some()) {
        die("--shared-runtime is for a program for this machine, not with --lib or --target".into());
    }
    if asan && release {
        die("--asan makes a debug library: build --lib static|shared --asan, without --release".into());
    }
    if let Some(x) = &prefix {
        let ok = x.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok || ["tn_", "f_", "fdg_", "x_", "fl_"].iter().any(|r| x.starts_with(r)) {
            die(format!("--prefix takes the start of a C name, as geo_, that does not start with tn_, f_, fdg_, x_ or fl_; got `{x}`"));
        }
    }
    if args.first().is_some_and(|c| c == "build") && target.as_deref().and_then(wasm::parse).is_some() {
        ast::set_ptr32(); // sizes of items in arrays, from the start: the checker uses them too
    }
    if hot && args.first().map_or("", |a| a.as_str()) != "run" {
        die("--hot works only with run and watch".into());
    }
    if wide {
        if !release && target.is_none() {
            die("--wide works only with --release or --target".into());
        }
        if native {
            die("--wide is for programs that run on other machines; --native already uses all of this one".into());
        }
        fledge::cgen::WIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if native && !release {
        die("--native works only with --release".into());
    }
    if emit_c.is_some() && !release && !debug && target.is_none() {
        die("--emit-c works only with --release, -g or --target".into());
    }
    if debug && args.first().is_some_and(|a| a != "build") {
        die("-g works only with build: `fledge build -g FILE` (see `fledge spec debugging`)".into());
    }
    if no_contracts && all_contracts {
        die("--no-contracts and --contracts=all do not go together".into());
    }
    if help || args.is_empty() {
        println!("{HELP}");
        return;
    }
    if preview && args[0] != "fix" || json && args[0] != "spec" {
        die("--preview works only with fix, --json only with spec".into());
    }
    if args[0] == "spec" && json {
        exit(fledge::query::finish(fledge::query::spec(args.get(1).map(|a| a.as_str()), args.get(2).map(|a| a.as_str())), usize::MAX));
    }
    if args[0] == "spec" {
        match args.get(1) {
            None => print!("{}", include_str!("../SPEC.md")),
            Some(n) if n.starts_with("from-") => match stdlib::from_page(&n[5..]) {
                Some(p) => print!("{p}"),
                None => die(format!("no page `{n}`; there are: {}", stdlib::FROM.iter().map(|f| format!("from-{}", f.0[0])).collect::<Vec<_>>().join(", "))),
            },
            Some(n) => match stdlib::page(n) {
                Some(p) => print!("{p}"),
                None => {
                    let topics: Vec<&str> = stdlib::TOPICS.iter().map(|t| t.0).collect();
                    let all: Vec<&str> = stdlib::MODULES.iter().map(|m| m.name).collect();
                    die(format!("there is no page `{n}`; topics: {}; modules: {}; or an error code such as FDG0005", topics.join(", "), all.join(", ")))
                }
            },
        }
        return;
    }
    if args[0] == "fmt" && args.len() > 1 {
        return fmt(&args[1..]);
    }
    if args[0] == "outline" && args.len() > 1 {
        return headers(&args[1..]);
    }
    if args.len() != 2 || !["check", "fix", "test", "run", "build", "shader"].contains(&args[0].as_str()) {
        eprintln!("{HELP}");
        // last, where a terminal shows it: the help is longer than a screen
        match args[0].as_str() {
            "check" | "fix" | "test" | "run" | "build" | "shader" | "fmt" | "outline" if args.len() == 1 => eprintln!("\nfledge {} needs a FILE", args[0]),
            "check" | "fix" | "test" | "run" | "build" | "shader" => eprintln!("\nfledge {} does not take these arguments: {}", args[0], args[1..].join(" ")),
            c => eprintln!("\nfledge has no command `{c}`, and there is no file of that name"),
        }
        exit(2);
    }
    let (cmd, file) = (args[0].as_str(), args[1].as_str());
    fledge::modules::TIME.store(time, std::sync::atomic::Ordering::Relaxed);
    let t0 = Instant::now();
    let tick = |what: &str, t: Instant| {
        if time {
            eprintln!("{what}: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    };

    if cmd == "fix" {
        if preview {
            let set = |f: &mut Files| f.caps.cli = ALLOW.get().cloned().flatten();
            exit(fledge::query::finish(fledge::query::fix(file, false, false, &set), usize::MAX));
        }
        let (n, changed) = fledge::query::fixes(&|changed| read(file, changed));
        for (f, src) in &changed {
            std::fs::write(f, src).unwrap_or_else(|e| die(format!("cannot write {f}: {e}")));
        }
        let mut files = read(file, &changed);
        let r = files.front().map(|p| files.certain(&p)).and_then(|e| if e.is_empty() { Ok(()) } else { Err(e) });
        let mut fixed = format!("\"fixed\":{n}");
        if files.all.len() > 1 && n > 0 {
            let mut names: Vec<String> = changed.keys().map(|f| esc(f)).collect();
            names.sort();
            fixed += &format!(",\"changed\":[{}]", names.join(","));
        }
        match r {
            Ok(_) => println!("{{\"ok\":true,{fixed}}}"),
            Err(e) => {
                println!("{}", diag::report(&files, &e).replacen("{\"ok\":false", &format!("{{\"ok\":false,{fixed}"), 1));
                exit(1)
            }
        }
        return;
    }

    if hot {
        fledge::hot::compiling();
    }
    let mut files = read(file, &HashMap::new());
    files.lean = cmd == "run" && interpret && !hot && !fledge::profile::on();
    if matches!(cmd, "run" | "test" | "build") && !interpret && !hot {
        files.frees = Some(fledge::linear::insert);
    }
    let hot = hot.then(|| (file, fledge::hot::texts(&files)));
    // spec/contracts.md: a release build keeps only `requires` unless asked for all
    files.contracts = if no_contracts { 0 } else if release && !all_contracts { 1 } else { 2 };
    // the shader backends need only the signatures of the prelude (src/shader/prelude.rs)
    files.gpu = cmd == "shader";
    // check and shader need none of the passes for the CPU backends
    let prog = if matches!(cmd, "check" | "shader") { files.checked() } else { files.front() };
    let mut prog = prog.unwrap_or_else(|e| {
        println!("{}", diag::report(&files, &e));
        exit(1)
    });
    // tests may do this on purpose, so `test` leaves it to the run
    if matches!(cmd, "check" | "run" | "build") {
        let errs = files.certain(&prog);
        if !errs.is_empty() {
            println!("{}", diag::report(&files, &errs));
            exit(1)
        }
    }
    tick("check", t0);
    let warns = diag::warnings(&files);
    if !warns.is_empty() && matches!(cmd, "run" | "test") {
        eprintln!("{{\"ok\":true{warns}}}");
    }
    if cmd != "check" && !prog.native.js.is_empty() && target.as_deref().and_then(wasm::parse).is_none_or(|k| k == wasm::Kind::Wasi) {
        let names: Vec<&str> = prog.native.js.iter().map(|j| j.0.as_str()).collect();
        fail("FDG0017", format!("this program links JavaScript ({}): build it with `fledge build --target wasm32-browser` and run the .mjs in a page or node", names.join(", ")));
    }
    if matches!(cmd, "run" | "build") && hot.is_none() {
        prog.leave_tests();
    }
    // Keep actual calls visible to reload, tracing, profiling and coverage.
    if matches!(cmd, "run" | "build" | "test") && hot.is_none() && !fledge::trace()
        && !fledge::profile::on() && !cover && lcov.is_none() {
        fledge::lift::direct_arguments(&mut prog);
        fledge::own::text_updates(&mut prog);
        if !interpret {
            fledge::own::direct_setters(&mut prog);
            fledge::own::stream_values(&mut prog);
            // a debugger shows the calls as they are written
            if !debug {
                fledge::splice::splice(&mut prog);
            }
            fledge::splice::rebox(&mut prog);
            if !debug {
                fledge::regions::free_parts(&mut prog);
            }
        }
    }
    match cmd {
        "check" => {
            println!("{{\"ok\":true{warns}}}");
            exit(0) // freeing the memory would take longer
        }
        "shader" => {
            let t = target.as_deref().unwrap_or_else(|| die("shader needs --target msl, wgsl, spirv, hlsl, hlsl50, hlsl30 or glsl".into()));
            let t = fledge::shader::Target::parse(t).unwrap_or_else(|| die(format!("there is no target `{t}`; there are {}", fledge::shader::TARGETS)));
            let result = match (entry_main, t, entry.as_deref()) {
                _ if resources => fledge::shader::resources(&prog, t, entry.as_deref()).map(String::into_bytes),
                (true, fledge::shader::Target::Spirv, Some(name)) => fledge::shader::spirv_main(&prog, name),
                (true, _, _) => die("--entry-main needs --target spirv and --entry NAME".into()),
                (false, target, name) => fledge::shader::compile(&prog, target, name),
            };
            let code = result.unwrap_or_else(|e| match e.strip_prefix("FDG0023: ") {
                Some(m) => fail("FDG0023", m.to_string()),
                None => {
                    // naga refuses an index that is always out of range: say it as `check` does
                    let errs = if e.starts_with("internal error") { files.certain(&prog) } else { vec![] };
                    if !errs.is_empty() {
                        println!("{}", diag::report(&files, &errs));
                        exit(1)
                    }
                    match fledge::shader::bad_index(&e) {
                        Some(m) => fail("FDG0030", m),
                        None => fail("FDG0000", e),
                    }
                }
            });
            tick("shader", t0);
            match out {
                Some(o) => {
                    std::fs::write(&o, code).unwrap_or_else(|e| die(format!("cannot write {o}: {e}")));
                    println!("{{\"ok\":true,\"output\":{}}}", esc(&o));
                }
                None if t == fledge::shader::Target::Spirv && !resources => die("SPIR-V is binary: give a file with -o".into()),
                None => {
                    use std::io::Write;
                    let mut o = std::io::stdout().lock();
                    let _ = o.write_all(&code);
                    let _ = o.flush();
                }
            }
            exit(0) // freeing the program would take longer
        }
        "run" if interpret => interp::run(&prog, &prog_args, time, hot),
        "run" => {
            if fledge::profile::on() {
                fledge::profile::program(&files, &prog);
            }
            run_jit(&prog, &prog_args, time, hot);
            exit(0) // freeing the program and its code would take longer
        }
        "test" => {
            let t = Instant::now();
            let skipped = pick.apply(&files, &mut prog);
            if list_only {
                return list_tests(&files, &prog);
            }
            // a report of `fledge verify` (--only) may have none
            if pick.only.is_none() && !prog.funcs.iter().any(|f| f.is_test && !files.all[files.at(f.sp.s)].std) {
                no_tests(&format!("there is no test in {file} or the files it uses, so nothing was run; write `test \"name\" {{ assert 1+1==2 }}`, or run the program with `fledge run {file}`"));
            }
            let cover = (cover || lcov.is_some()).then(|| fledge::cover::Cover::new(&files, &mut prog));
            // each test: its number in prog.funcs, and what it gives: an error or null
            let report = |run: &mut dyn FnMut(usize) -> *const std::ffi::c_char| {
                let (mut pass, mut fail, mut items) = (0, 0, String::new());
                let mut ends = vec![]; // where each item ends
                let tests: Vec<_> = prog.funcs.iter().enumerate().filter(|f| f.1.is_test && !files.all[files.at(f.1.sp.s)].std).collect();
                for (n, (i, f)) in tests.iter().copied().enumerate() {
                    // the file of a test is named when it is not the main file
                    let k = files.at(f.sp.s);
                    let from = if k > 0 { format!(",\"file\":{}", esc(&files.all[k].shown)) } else { String::new() };
                    let comma = if items.is_empty() { "" } else { "," };
                    // a bad memory access ends the process at once: this is the report then (tn_bad in runtime.c)
                    let parts = [
                        format!("{{\"ok\":false,\"passed\":{pass},\"failed\":{},\"not_run\":{},\"tests\":[", fail + 1, tests.len() - n - 1),
                        std::mem::take(&mut items),
                        format!("{comma}{{\"name\":{}{from},\"ok\":false,\"error\":", esc(&f.name)),
                        "}]}\n".into(),
                    ];
                    unsafe { tn_test_report(parts.each_ref().map(|p| p.as_ptr()).as_ptr(), parts.each_ref().map(|p| p.len() as i64).as_ptr()) };
                    // a test that draws values with `prop` runs many times (src/prop.rs)
                    let r = fledge::prop::test(&mut || run(i), popts, list_all);
                    let extra = r.extra;
                    unsafe { tn_test_report(std::ptr::null(), std::ptr::null()) };
                    [_, items, _, _] = parts;
                    let before = items.len();
                    match r.err {
                        None => {
                            pass += 1;
                            if list_all {
                                items += &format!("{comma}{{\"name\":{}{from},\"ok\":true{extra}}}", esc(&f.name));
                            }
                        }
                        Some(e) => {
                            fail += 1;
                            items += &format!("{comma}{{\"name\":{}{from},\"ok\":false,\"error\":{e}{extra}}}", esc(&f.name));
                        }
                    }
                    if items.len() > before {
                        ends.push(items.len());
                    }
                }
                // only the tests that fail are listed, unless --all
                let list = if items.is_empty() { String::new() } else { format!(",\"tests\":[{items}]") };
                let mut snaps = [0i64; 2];
                unsafe { tn_snap_stats(snaps.as_mut_ptr()) };
                let snaps = if snaps == [0, 0] { String::new() } else { format!(",\"snapshots\":{{\"written\":{},\"updated\":{}}}", snaps[0], snaps[1]) };
                let skipped = if skipped > 0 || pick.only.is_some() { format!(",\"skipped\":{skipped}") } else { String::new() };
                let covered = cover.as_ref().map_or(String::new(), |c| c.json(&files));
                if let (Some(o), Some(c)) = (&lcov, &cover) {
                    std::fs::write(o, c.lcov(&files)).unwrap_or_else(|e| die(format!("cannot write {o}: {e}")));
                }
                match cover.as_ref().filter(|_| cover_text) {
                    Some(c) => {
                        // one line for each item
                        let mut from = 0;
                        let lines: String = ends.iter().map(|&to| format!("\n{}", items[std::mem::replace(&mut from, to)..to].trim_start_matches(','))).collect();
                        println!("{pass} passed, {fail} failed{lines}\n{}", c.text(&files).trim_end())
                    }
                    None => println!("{{\"ok\":{},\"passed\":{pass},\"failed\":{fail}{skipped}{snaps}{list}{covered}}}", fail == 0),
                }
                fail
            };
            let fail = if interpret {
                let mut fail = 0;
                interp::test(&prog, &mut |run| fail = report(run));
                fail
            } else {
                let (m, c) = jit(&prog, true, None);
                unsafe { tn_set_traps(m.get_finalized_data(c.traps).0) };
                tick("codegen", t);
                unsafe { tn_init() };
                set_files(&prog);
                fledge::set_trace(&prog);
                report(&mut |i| {
                    let p: extern "C" fn() = unsafe { std::mem::transmute(m.get_finalized_function(c.ids[i].unwrap())) };
                    unsafe { tn_try(p) }
                })
            };
            if fail > 0 {
                exit(1);
            }
        }
        _ if target.as_deref().and_then(cross::parse).is_some() => {
            let ts = target.as_deref().and_then(cross::parse).unwrap();
            if let Err(e) = cross::check(&files, &ts) {
                fail("FDG0017", e.trim_start_matches("FDG0017: ").into());
            }
            if native {
                die("--native is for this machine; it does not go with --target".into());
            }
            if jni.is_some() && (lib.as_deref() != Some("shared") || ts.iter().any(|t| t.os != cross::Os::Android)) {
                die("--jni goes with --target android (or one Android target) and --lib shared".into());
            }
            let dir = temp_dir(t0);
            let t = Instant::now();
            if let Some(kind) = lib.as_deref() {
                let stem = lib_stem(file);
                let build = |tg: &cross::Target, o: &std::path::Path, d: &std::path::Path, jni: Option<&str>| build_lib(&prog, file, d, Some(o.to_string_lossy().as_ref()), &LibHow { shared: kind == "shared", debug: false, asan: false, prefix: None }, false, emit_c.as_deref(), time, Some(tg), jni);
                let ok = cross::package(&ts, &stem, out.as_deref(), kind == "shared", jni.as_deref(), &dir, &build);
                let _ = std::fs::remove_dir_all(&dir);
                match ok {
                    Ok(r) => {
                        tick("build", t);
                        println!("{r}");
                    }
                    Err(e) => match e.strip_prefix("FDG0009: ") {
                        Some(e) => fail("FDG0009", e.into()),
                        None => die(e),
                    },
                }
                return;
            }
            need_main(&prog);
            if ts.len() > 1 {
                die(format!("`{}` names {} targets; a program is built for one, as --target {}; a library (--lib) for all", target.unwrap(), ts.len(), ts[0].name()));
            }
            let out: String = out.unwrap_or_else(|| std::path::Path::new(file).file_stem().unwrap().to_string_lossy().into());
            let real = |p: &str| std::fs::canonicalize(p).ok();
            if let Some(f) = files.all.iter().find(|f| !f.std && real(&f.shown).is_some_and(|r| real(&out) == Some(r))) {
                die(format!("the output would overwrite {}; choose another name with -o", f.shown));
            }
            let ok = cross::build_exe(&prog, &dir, &out, &ts[0], emit_c.as_deref(), RUNTIME_C, time);
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(e) = ok {
                die(e);
            }
            tick("build", t);
            println!("{{\"ok\":true,\"output\":{},\"target\":{}{warns}}}", esc(&out), esc(&ts[0].name()));
        }
        _ if lib.is_some() => {
            let dir = temp_dir(t0);
            let t = Instant::now();
            let kind = target.as_deref().and_then(wasm::parse);
            let web = match target.as_deref() {
                None => false,
                Some(_) if kind.is_some_and(|k| k != wasm::Kind::Wasi) => true,
                Some(t) => die(format!("--lib goes with --target wasm32-browser or wasm32-emscripten, phones ({}) or none, not `{t}`", cross::TARGETS)),
            };
            if let Some(Err(e)) = web.then(|| wasm::check(&files, &prog, true, emit_c.is_some())) {
                fail("FDG0017", e.trim_start_matches("FDG0017: ").into());
            }
            let ok = if kind == Some(wasm::Kind::Emscripten) {
                if lib.as_deref() == Some("shared") {
                    die("--target wasm32-emscripten goes with --lib static".into());
                }
                cross::emscripten_lib(&mut prog, &lib_stem(file), out.as_deref(), prefix.clone(), RUNTIME_C)
            } else if web {
                cross::web_lib(&prog, &lib_stem(file), &dir, out.as_deref(), emit_c.as_deref(), RUNTIME_C)
            } else {
                let how = LibHow { shared: lib.as_deref() == Some("shared"), debug: !release, asan, prefix: prefix.clone() };
                build_lib(&prog, file, &dir, out.as_deref(), &how, native, emit_c.as_deref(), time, None, None)
            };
            let _ = std::fs::remove_dir_all(&dir);
            match ok {
                Ok(r) => {
                    tick("build", t);
                    println!("{r}");
                }
                Err(e) => match e.strip_prefix("FDG0009: ") {
                    Some(e) => fail("FDG0009", e.into()),
                    None => die(e),
                },
            }
        }
        _ => {
            if target.as_deref().and_then(wasm::parse) == Some(wasm::Kind::Emscripten) {
                die("--target wasm32-emscripten makes libraries for a program that emcc builds: add --lib static, or build a program with --target wasm32-browser".into());
            }
            need_main(&prog);
            let wasm = target.as_deref().map(|t| wasm::parse(t).unwrap_or_else(|| die(format!("there is no build target `{t}`; there are {}, and for phones {}", wasm::TARGETS, cross::TARGETS))));
            if let Some(Err(e)) = wasm.map(|_| wasm::check(&files, &prog, false, false)) {
                fail("FDG0017", e.trim_start_matches("FDG0017: ").into());
            }
            if wasm.is_some() && native {
                die("--native is for this machine; it does not go with --target".into());
            }
            let mut out: String = out.unwrap_or_else(|| {
                let stem = std::path::Path::new(file).file_stem().unwrap().to_string_lossy();
                if wasm.is_some() { format!("{stem}.wasm") } else { stem.into() }
            });
            if wasm.is_none() && cfg!(windows) && std::path::Path::new(&out).extension().is_none() {
                out += ".exe"; // what the linker writes anyway, and what Windows runs
            }
            let real = |p: &str| std::fs::canonicalize(p).ok();
            if let Some(f) = files.all.iter().find(|f| !f.std && real(&f.shown).is_some_and(|r| real(&out) == Some(r))) {
                die(format!("the output would overwrite {}; choose another name with -o", f.shown));
            }
            let dir = temp_dir(t0);
            let t = Instant::now();
            let dbg = debug.then(|| debug_info(&files));
            let ok = if let Some(kind) = wasm {
                wasm::build(&prog, &dir, &out, kind, emit_c.as_deref(), time, RUNTIME_C)
            } else if release || debug {
                build_release(&prog, &dir, &out, native, emit_c.as_deref(), time, dbg.as_ref().map(|d| (d, release)))
            } else {
                build_fast(&prog, &dir, &out)
            };
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(e) = ok {
                match e.strip_prefix("FDG0009: ") {
                    Some(e) => fail("FDG0009", e.into()),
                    None => die(e),
                }
            }
            tick("build", t);
            println!("{{\"ok\":true,\"output\":{}{warns}}}", esc(&out));
            exit(0) // freeing the memory would take longer
        }
    }
}

/// The tests that `fledge test` runs: --filter, --in and --only. None given: all.
#[derive(Default)]
struct Pick {
    names: Vec<String>,
    files: Vec<String>,
    /// `--only FILE:LINE,...`, of `fledge verify`
    only: Option<Vec<String>>,
}
impl Pick {
    /// Does this test run?
    fn wants(&self, files: &Files, f: &ast::Func) -> bool {
        let shown = files.all[files.at(f.sp.s)].shown.replace('\\', "/");
        // `shapes.fdg` is also lib/shapes.fdg, but not myshapes.fdg
        let is = |n: &String| {
            let n = n.replace('\\', "/");
            let n = n.trim_start_matches("./");
            shown.trim_start_matches("./").strip_suffix(n).is_some_and(|r| r.is_empty() || r.ends_with('/'))
        };
        (self.names.is_empty() || self.names.iter().any(|n| f.name.contains(n.as_str()))) && (self.files.is_empty() || self.files.iter().any(is)) && self.only.as_ref().is_none_or(|o| fledge::query::chosen(files, f.sp, o))
    }
    /// Takes the other tests out of the program, so that they are not compiled either; gives their number.
    fn apply(&self, files: &Files, p: &mut ast::Prog) -> usize {
        let named = !self.names.is_empty() || !self.files.is_empty();
        if !named && self.only.is_none() {
            return 0;
        }
        let (mut left, mut out) = (0, 0);
        for f in p.funcs.iter_mut().filter(|f| f.is_test && !files.all[files.at(f.sp.s)].std) {
            if self.wants(files, f) {
                left += 1;
            } else {
                (f.is_test, f.name) = (false, format!("test {}", f.name));
                f.body.clear();
                out += 1;
            }
        }
        if left == 0 && out > 0 && named {
            no_tests(&format!("none of the {out} tests fits --filter and --in, so nothing was run; `fledge test --list FILE` shows them"));
        }
        out
    }
}

/// `fledge test --list`
fn list_tests(files: &Files, p: &ast::Prog) {
    let one = |f: &ast::Func| {
        let k = files.at(f.sp.s);
        let from = if k > 0 { format!(",\"file\":{}", esc(&files.all[k].shown)) } else { String::new() };
        format!("{{\"name\":{}{from},\"at\":\"{}\"}}", esc(&f.name), f.sp.line - files.all[k].line)
    };
    let all: Vec<String> = p.funcs.iter().filter(|f| f.is_test && !files.all[files.at(f.sp.s)].std).map(one).collect();
    println!("{{\"ok\":true,\"tests\":[{}]}}", all.join(","));
}

/// A new folder for files made on the way; removed at the end where that matters.
fn temp_dir(t0: Instant) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fledge-{}-{}", std::process::id(), t0.elapsed().as_nanos()));
    std::fs::create_dir(&dir).unwrap_or_else(|e| die(format!("cannot create a temporary folder: {e}")));
    dir
}

/// `fledge run`: compile `prog` in memory and run its main; `prog_args` go to the program. With `hot`, the main
/// file, functions are replaced when the files of the program change (`--hot`, src/hot.rs): calls go through a
/// table of code addresses, and each reload compiles the program into a module of its own.
pub fn run_jit(prog: &ast::Prog, prog_args: &[std::ffi::CString], time: bool, hot: Option<(&str, fledge::hot::Texts)>) {
    use std::sync::atomic::{AtomicPtr, Ordering};
    let i = need_main(prog);
    let t = Instant::now();
    // lives as long as the process: code of other threads may still call through it
    let table: &'static [AtomicPtr<u8>] = match &hot {
        Some(_) => Box::leak((0..prog.funcs.len() + fledge::hot::room().0).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect()),
        None => &[],
    };
    let fill = |m: &JITModule, c: &clif::Compiled, which: &mut dyn Iterator<Item = usize>| {
        for i in which {
            if let Some(id) = c.ids[i] {
                table[i].store(m.get_finalized_function(id) as *mut u8, Ordering::Release);
            }
        }
    };
    let (m, c) = jit(prog, false, hot.as_ref().map(|_| table.as_ptr() as usize));
    unsafe { tn_set_traps(m.get_finalized_data(c.traps).0) };
    fill(&m, &c, &mut (0..table.len().min(c.ids.len())));
    if time {
        eprintln!("codegen: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    let f: extern "C" fn() = unsafe { std::mem::transmute(m.get_finalized_function(c.ids[i].unwrap())) };
    // like in a built binary: program name first, null last
    let mut argv = vec![c"fledge".as_ptr()];
    argv.extend(prog_args.iter().map(|a| a.as_ptr()));
    argv.push(std::ptr::null());
    let t = Instant::now();
    let mut bad = 0;
    std::thread::scope(|s| {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        if let Some((file, seen)) = hot {
            fledge::hot::started();
            let cur = prog.clone();
            s.spawn(move || {
                fledge::hot::watch(file, seen, cur, table.len(), true, stopped, &mut |plan| {
                    let (m, c) = jit(&plan.prog, false, Some(table.as_ptr() as usize));
                    // without room for its traps errors of the new code would have no line; hot::watch counts the reloads
                    assert!(unsafe { tn_add_traps(m.get_finalized_data(c.traps).0) } != 0);
                    fill(&m, &c, &mut plan.install.iter().copied());
                    std::mem::forget(m); // frames and function values may still use the old code
                })
            });
        }
        unsafe {
            tn_init();
            set_files(prog);
            fledge::set_trace(prog);
            tn_set_args(argv.len() as i32 - 1, argv.as_ptr());
            if fledge::profile::on() {
                fledge::profile::start(&|i| c.ids[i].map(|id| m.get_finalized_function(id) as u64));
            }
            f();
            bad = tn_finish();
            fledge::profile::report();
        }
        drop(stop);
    });
    if time {
        eprintln!("run: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    if bad != 0 {
        exit(bad)
    }
}

/// The child process of `fledge eval` and `repl` on Windows, which has no fork: INTERPRET NAME FILE ARGS...
/// runs the program in FILE as if it were file NAME.
fn child(a: &[std::ffi::OsString]) {
    let name = a[1].to_string_lossy().into_owned();
    let src = std::fs::read_to_string(&a[2]).unwrap_or_else(|e| die(format!("cannot read {}: {e}", a[2].to_string_lossy())));
    let mut files = Files::read(&name, HashMap::from([(name.clone(), src)])).unwrap_or_else(|e| die(e));
    let prog = files.front().unwrap_or_else(|e| {
        println!("{}", diag::report(&files, &e));
        exit(1)
    });
    let args: Vec<std::ffi::CString> = a[3..].iter().map(|x| std::ffi::CString::new(os_bytes(x.clone())).unwrap()).collect();
    if a[0] == "1" {
        interp::run(&prog, &args, false, None);
    } else {
        run_jit(&prog, &args, false, None);
    }
}

/// `fledge eval`, `fledge repl` and `fledge watch`, whose arguments after the first ones go to the program.
fn tools(cmd: &str, args: &[std::ffi::OsString]) {
    let hot = cmd == "watch" && args.first().is_some_and(|a| a == "--hot");
    let args = &args[hot as usize..];
    let interpret = args.first().is_some_and(|a| a == "--interpret");
    let args = &args[interpret as usize..];
    let text = |a: &std::ffi::OsString| a.to_string_lossy().into_owned();
    let rest = |from: usize| -> Vec<std::ffi::CString> { args.iter().skip(from).map(|a| std::ffi::CString::new(os_bytes(a.clone())).unwrap()).collect() };
    match cmd {
        "eval" => match args.first() {
            Some(code) => repl::eval(&text(code), &rest(1), interpret),
            None => die("usage: fledge eval CODE [ARGS]".into()),
        },
        "repl" if args.is_empty() => repl::repl(interpret),
        "watch" if !args.is_empty() => {
            let what = args.get(1).map(text);
            let what = if hot { "run" } else { what.as_deref().unwrap_or("run") };
            if !["run", "test", "check"].contains(&what) {
                die(format!("fledge watch runs run, test or check, not {what}"));
            }
            let more: Vec<String> = args.iter().skip(if hot { 1 } else { 2 }).map(text).collect();
            if what == "check" && interpret {
                die("--interpret works only with run and test".into());
            }
            repl::watch(&text(&args[0]), what, &more, interpret, hot)
        }
        _ => die(format!("usage: fledge {cmd}{}", if cmd == "repl" { "" } else { " FILE [run|test|check] [ARGS]" })),
    }
}

/// `fledge outline`
fn headers(args: &[String]) {
    let bad = |m: String| {
        println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0005\",\"message\":{}}}]}}", esc(&m));
        exit(1)
    };
    if args[0] == "--calls" {
        let [_, name, file] = args else { die("usage: fledge outline --calls NAME FILE".into()) };
        let files = read(file, &HashMap::new());
        return match files.calls(name) {
            Ok(text) => println!("{text}"),
            Err(m) => bad(m),
        };
    }
    let all = args[0] == "--all";
    let mut list = vec![]; // name and text
    for f in &args[all as usize..] {
        if f.starts_with("--") {
            die(format!("unknown option {f}; usage: fledge outline [--all] FILE..."));
        }
        if all {
            let files = read(f, &HashMap::new());
            // not the internal files of its modules and packages: name one to see it
            list.extend(files.all.iter().filter(|x| files.visible(&files.all[0].path, &x.path)).map(|f| (f.shown.clone(), files.src[f.base..f.end].to_string())));
        } else {
            list.push((f.clone(), std::fs::read_to_string(f).unwrap_or_else(|e| die(format!("cannot read {f}: {e}")))));
        }
    }
    for (i, (name, src)) in list.iter().enumerate() {
        match outline::outline(src) {
            Ok(text) if list.len() == 1 => print!("{text}"),
            Ok(text) => print!("{}// file {name}\n{text}", if i > 0 { "\n" } else { "" }),
            Err(d) => bad(format!("{name}, line {}: {}", d.span.line, d.msg)),
        }
    }
}

fn build_fast(p: &ast::Prog, dir: &std::path::Path, out: &str) -> Result<(), String> {
    let arm_coff = cfg!(all(windows, target_arch = "aarch64"));
    let mut m = ObjectModule::new(ObjectBuilder::new(isa(!arm_coff, false), "fledge", default_libcall_names()).unwrap());
    let c = clif::compile(&mut m, p, false, None, &[], (0, 0));
    // int main(int argc, char **argv) { tn_init(); tn_set_traps(table); tn_set_args(argc, argv); fledge_main(); return tn_finish(); }
    let mut ctx = m.make_context();
    let mut fb = FunctionBuilderContext::new();
    let void = m.make_signature();
    ctx.func.signature.returns.push(AbiParam::new(types::I32));
    ctx.func.signature.params.extend([AbiParam::new(types::I32), AbiParam::new(types::I64)]);
    let mut args_sig = m.make_signature();
    args_sig.params.clone_from(&ctx.func.signature.params);
    let mut gives = m.make_signature();
    gives.returns.push(AbiParam::new(types::I32));
    let sig = ctx.func.signature.clone();
    let id = m.declare_function("main", cranelift_module::Linkage::Export, &sig).unwrap();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let e = b.create_block();
    b.switch_to_block(e);
    b.seal_block(e);
    b.append_block_params_for_function_params(e);
    let argv = b.block_params(e).to_vec();
    for (n, l) in [("tn_init", cranelift_module::Linkage::Import), ("fledge_main", cranelift_module::Linkage::Export), ("tn_finish", cranelift_module::Linkage::Import)] {
        let end = n == "tn_finish";
        let f = m.declare_function(n, l, if end { &gives } else { &void }).unwrap();
        let r = m.declare_func_in_func(f, b.func);
        let call = b.ins().call(r, &[]);
        if end {
            let code = b.inst_results(call)[0];
            b.ins().return_(&[code]);
        }
        if n == "tn_init" {
            let f = m.declare_function("tn_set_args", cranelift_module::Linkage::Import, &args_sig).unwrap();
            let r = m.declare_func_in_func(f, b.func);
            b.ins().call(r, &argv);
            let mut sig = m.make_signature();
            sig.params.push(AbiParam::new(types::I64));
            let f = m.declare_function("tn_set_traps", cranelift_module::Linkage::Import, &sig).unwrap();
            let (r, t) = (m.declare_func_in_func(f, b.func), m.declare_data_in_func(c.traps, b.func));
            let t = b.ins().symbol_value(types::I64, t);
            b.ins().call(r, &[t]);
            if p.has_delete() {
                let f = m.declare_function("tn_del_delay", cranelift_module::Linkage::Import, &sig).unwrap();
                let (r, n) = (m.declare_func_in_func(f, b.func), b.ins().iconst(types::I64, fledge::delete::DELAY));
                b.ins().call(r, &[n]);
            }
            if fledge::trace() {
                let names = fledge::trace_names(p);
                let table = m.declare_anonymous_data(false, false).unwrap();
                let mut d = cranelift_module::DataDescription::new();
                d.define([names.as_bytes(), &[0]].concat().into());
                m.define_data(table, &d).unwrap();
                let f = m.declare_function("tn_set_trace", cranelift_module::Linkage::Import, &sig).unwrap();
                let (r, t) = (m.declare_func_in_func(f, b.func), m.declare_data_in_func(table, b.func));
                let t = b.ins().symbol_value(types::I64, t);
                b.ins().call(r, &[t]);
            }
            if !p.files.is_empty() {
                let table = m.declare_anonymous_data(false, false).unwrap();
                let mut d = cranelift_module::DataDescription::new();
                d.define([p.files.as_bytes(), &[0]].concat().into());
                m.define_data(table, &d).unwrap();
                let f = m.declare_function("tn_set_files", cranelift_module::Linkage::Import, &sig).unwrap();
                let (r, t) = (m.declare_func_in_func(f, b.func), m.declare_data_in_func(table, b.func));
                let t = b.ins().symbol_value(types::I64, t);
                b.ins().call(r, &[t]);
            }
            if let Some(caps) = &p.caps {
                // what the program may do (spec/permissions.md), before any of its code runs
                let table = m.declare_anonymous_data(false, false).unwrap();
                let mut d = cranelift_module::DataDescription::new();
                d.define([caps.as_bytes(), &[0]].concat().into());
                m.define_data(table, &d).unwrap();
                let f = m.declare_function("tn_caps_set", cranelift_module::Linkage::Import, &sig).unwrap();
                let (r, t) = (m.declare_func_in_func(f, b.func), m.declare_data_in_func(table, b.func));
                let t = b.ins().symbol_value(types::I64, t);
                b.ins().call(r, &[t]);
            }
        }
    }
    b.finalize(m.target_config());
    if arm_coff {
        clif::far_symbols(&mut ctx);
    }
    m.define_function(id, &mut ctx).unwrap();
    let (o, a) = (dir.join("o.o"), dir.join("rt.a"));
    std::fs::write(&o, m.finish().emit().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&a, RUNTIME_A).map_err(|e| e.to_string())?;
    let s = |p: &std::path::Path| p.to_string_lossy().to_string();
    let mut args = vec![s(&o), s(&a)];
    args.extend(native::link_args(p, "-O2").map_err(|e| format!("FDG0009: {e}"))?);
    args.extend(["-lm".into(), "-pthread".into(), "-o".into(), out.into()]);
    if cfg!(target_os = "linux") {
        args.push("-ldl".into()); // dlopen in standard modules, before glibc 2.34
    }
    args.extend(fledge::STACK.iter().map(|a| a.to_string()));
    args.extend(fledge::GC_SECTIONS.iter().map(|a| a.to_string()));
    cc(fledge::CCS, &args)
}

/// Where the files of the program are, for a debug build. Standard modules are copied to the cache, so that
/// debuggers can show them too.
fn debug_info(files: &Files) -> fledge::debuginfo::Debug {
    let files = files
        .all
        .iter()
        .map(|f| {
            let path = if f.std {
                let text = &files.src[f.base..f.end];
                let d = cache_dir().unwrap_or_else(std::env::temp_dir).join(format!("src/{:032x}", hash(&[text.as_bytes()])));
                let file = d.join(format!("{}.fdg", f.path));
                if !file.exists() {
                    let _ = std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&file, text));
                }
                file
            } else {
                std::fs::canonicalize(&f.shown).map_or_else(|_| std::path::PathBuf::from(&f.shown), |p| fledge::modules::plain_path(p).into())
            };
            (f.line, path.to_string_lossy().into_owned())
        })
        .collect();
    fledge::debuginfo::Debug { files }
}

/// Object files of a release build, compiled in parallel and kept in the cache: the units of the program and the
/// runtime unit. With `lib`, the unit of exported functions too (src/export.rs), compiled for a library.
struct Objects {
    objs: Vec<std::path::PathBuf>,
    cc: std::path::PathBuf,
    /// the runtime library with the C of standard modules, when the program uses them
    rt_a: Option<std::path::PathBuf>,
    header: String,
    /// for another target (src/cross.rs): the flags that pick it, and its archiver
    cflags: Vec<String>,
    ar: Option<std::path::PathBuf>,
}

/// `dbg`: a debug build (`-g`), and whether it is also optimised (`--release -g`).
fn build_release(p: &ast::Prog, dir: &std::path::Path, out: &str, native: bool, keep: Option<&str>, time: bool, dbg: Option<(&fledge::debuginfo::Debug, bool)>) -> Result<(), String> {
    let o = objects(p, dir, native, keep, time, None, false, dbg, None)?;
    let t = Instant::now();
    let mut libs: Vec<String> = vec![];
    if let Some(a) = &o.rt_a {
        libs.push(a.to_string_lossy().into_owned());
        if cfg!(target_os = "linux") {
            libs.push("-ldl".into());
        }
    }
    if shared_rt() && dbg.is_none() {
        let lib = runtime_library(p, &o.cc, time)?;
        let name = lib.file_name().unwrap();
        let next = std::path::Path::new(out).parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(".".as_ref()).join(name);
        let tmp = next.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::copy(&lib, &tmp).and_then(|_| std::fs::rename(&tmp, &next)).map_err(|e| format!("cannot write {}: {e}", next.display()))?;
        libs.push(lib.to_string_lossy().into_owned());
        libs.push(if cfg!(target_os = "macos") { "-Wl,-rpath,@executable_path" } else { "-Wl,-rpath,$ORIGIN" }.into());
    }
    libs.extend(fledge::STACK.iter().map(|a| a.to_string()));
    libs.extend(fledge::GC_SECTIONS.iter().map(|a| a.to_string()));
    if dbg.is_none() && !cfg!(windows) {
        // without the names of functions that only the program sees (the owner's choice, 21 Dec 2026): 2 KB less
        // for a small program. Debuggers and profilers get them from a build with -g.
        libs.push("-Wl,-x".into());
    }
    let r = std::process::Command::new(&o.cc).args(fledge::ARCH).args(object_args(&o.objs, dir)?).args(&libs).args(["-lm", "-pthread", "-o", out]).args(native::link_args(p, "-O3").map_err(|e| format!("FDG0009: {e}"))?).output().map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(format!("{} failed: {}", o.cc.display(), String::from_utf8_lossy(&r.stderr)));
    }
    if time {
        eprintln!("link: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    if dbg.is_some() && cfg!(target_os = "macos") {
        // the debug information stays in the object files on macOS, which are temporary: collect it in OUT.dSYM
        let t = Instant::now();
        let o = std::process::Command::new("dsymutil").arg(out).output().map_err(|e| format!("dsymutil: {e}"))?;
        if !o.status.success() {
            return Err(format!("dsymutil failed: {}", String::from_utf8_lossy(&o.stderr)));
        }
        if time {
            eprintln!("dsymutil: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    }
    if let Some(d) = &cache_dir() {
        prune(d, o.objs.len());
    }
    Ok(())
}

/// The runtime library of `build --release --shared-runtime`: the runtime with the C of the standard modules that the
/// program uses and the libraries they include, kept in the cache. The program finds it next to itself; its name
/// changes with its contents, so a program always gets the one it was built with.
fn runtime_library(p: &ast::Prog, cc: &std::path::Path, time: bool) -> Result<std::path::PathBuf, String> {
    let t = Instant::now();
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    let version = compiler_version(cc)?;
    let mut flags: Vec<String> = ["-O3", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-fno-common", "-fPIC", "-w", "-c"].map(String::from).to_vec();
    flags.extend(fledge::UNALIGNED.iter().chain(fledge::gcc_flags(&version)).map(|a| a.to_string()));
    flags.extend(fledge::ARCH.iter().map(|a| a.to_string()));
    let links: Vec<String> = native::link_args(p, "-O3").map_err(|e| format!("FDG0009: {e}"))?.into_iter().filter(|a| a != "-O3" && !p.native.cfiles.contains(a)).collect();
    let units = [format!("#define TN_UNIT_RT\n#define TN_SHARED\n{RUNTIME_C}"), if std_c.is_empty() { String::new() } else { format!("#define TN_UNIT\n#define FDG_HOME\n{RUNTIME_C}\n{std_c}") }];
    let id = hash(&[&version, flags.join(" ").as_bytes(), links.join(" ").as_bytes(), units[0].as_bytes(), units[1].as_bytes(), RUNTIME_A, std::env::consts::ARCH.as_bytes()]);
    let name = if cfg!(target_os = "macos") { format!("libfledgert-{:016x}.dylib", id as u64) } else { format!("libfledgert-{:016x}.so", id as u64) };
    let dir = cache_dir().unwrap_or_else(std::env::temp_dir);
    let lib = dir.join(&name);
    if touch(&lib) {
        return Ok(lib);
    }
    let _ = std::fs::create_dir_all(&dir);
    let pid = std::process::id();
    let mut objs = vec![];
    for (i, u) in units.iter().enumerate().filter(|(_, u)| !u.is_empty()) {
        let (src, obj) = (dir.join(format!("{name}.{pid}.{i}.c")), dir.join(format!("{name}.{pid}.{i}.o")));
        std::fs::write(&src, u).map_err(|e| e.to_string())?;
        let o = std::process::Command::new(cc).args(&flags).arg(&src).arg("-o").arg(&obj).output().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&src);
        if !o.status.success() {
            return Err(format!("{} failed: {}", cc.display(), String::from_utf8_lossy(&o.stderr)));
        }
        objs.push(obj);
    }
    // the vendored libraries of the standard modules: the linker takes the members that the C of the modules needs
    let a = dir.join(format!("{name}.{pid}.a"));
    std::fs::write(&a, RUNTIME_A).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{name}.{pid}.tmp"));
    let mut cmd = std::process::Command::new(cc);
    cmd.args(fledge::ARCH).args(&objs).arg(&a);
    if cfg!(target_os = "macos") {
        cmd.arg("-dynamiclib").arg(format!("-Wl,-install_name,@rpath/{name}"));
    } else {
        cmd.arg("-shared").arg(format!("-Wl,-soname,{name}")).arg("-ldl");
    }
    let o = cmd.args(["-lm", "-pthread"]).args(&links).arg("-o").arg(&tmp).output().map_err(|e| e.to_string());
    for x in objs.iter().chain([&a]) {
        let _ = std::fs::remove_file(x);
    }
    let o = o?;
    if !o.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{} failed: {}", cc.display(), String::from_utf8_lossy(&o.stderr)));
    }
    std::fs::rename(&tmp, &lib).map_err(|e| e.to_string())?;
    if time {
        eprintln!("runtime library: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    Ok(lib)
}

/// The object files, all there and marked as just used, so that no build running beside this one removes them
/// before they are linked (see prune). One that such a build took while the others were compiled is made again.
#[allow(clippy::too_many_arguments)]
fn objects(p: &ast::Prog, dir: &std::path::Path, native: bool, keep: Option<&str>, time: bool, lib: Option<(&fledge::export::Lib, &str)>, asan: bool, dbg: Option<(&fledge::debuginfo::Debug, bool)>, cross: Option<&cross::Target>) -> Result<Objects, String> {
    let mut o = compile_objects(p, dir, native, keep, time, lib, asan, dbg, cross)?;
    for _ in 0..3 {
        // all of them, without stopping at the first that is gone
        if o.objs.iter().filter(|x| !touch(x)).count() == 0 {
            break;
        }
        o = compile_objects(p, dir, native, None, time, lib, asan, dbg, cross)?;
    }
    Ok(o)
}

/// `asan`: the whole program and the runtime in one unit, compiled with AddressSanitizer (`build --lib --asan`).
#[allow(clippy::too_many_arguments)]
fn compile_objects(p: &ast::Prog, dir: &std::path::Path, native: bool, keep: Option<&str>, time: bool, lib: Option<(&fledge::export::Lib, &str)>, asan: bool, dbg: Option<(&fledge::debuginfo::Debug, bool)>, cross: Option<&cross::Target>) -> Result<Objects, String> {
    let t = Instant::now();
    let jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    // LLD for ARM64 COFF has no relocatable link (-r). Keep the runtime and Fledge
    // definitions private to the single translation unit in a static library.
    let one = asan || (cfg!(all(windows, target_arch = "aarch64")) && cross.is_none() && lib.is_some_and(|(l, _)| !l.shared));
    let shared = shared_rt() && lib.is_none() && cross.is_none() && dbg.is_none();
    let mut c = if shared {
        // only declarations of the runtime and no unit for the C of standard modules: both are in the library
        static DECLS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let decls = DECLS.get_or_init(|| format!("#define TN_EXT\n{}", cgen::runtime_decls(RUNTIME_C)));
        cgen::emit_with(p, decls, "", false, None, fledge::trace(), None)
    } else {
        cgen::emit_with(p, RUNTIME_C, &std_c, one, dbg.map(|d| d.0), fledge::trace() && lib.is_none(), lib)
    };
    // A program of one unit takes the runtime into that unit: clang then sees which parts of the runtime the program
    // can never reach (stack traces of callbacks it never makes, the state of threads it never starts), and the
    // program is up to a third smaller. Its run time stays the same; its first build has no precompiled header.
    let one = one || {
        let whole = c.parts == 1 && lib.is_none() && dbg.is_none() && cross.is_none() && !shared;
        if whole {
            c = cgen::emit_with(p, RUNTIME_C, &std_c, true, None, fledge::trace(), None);
        }
        whole
    };
    if let Some(keep) = keep {
        // the whole program in one file
        std::fs::write(keep, &cgen::emit_with(p, RUNTIME_C, &std_c, true, dbg.map(|d| d.0), fledge::trace() && lib.is_none(), lib).units[0]).map_err(|e| format!("cannot write {keep}: {e}"))?;
    }
    if time {
        eprintln!("codegen: {:.3} ms, {} units", t.elapsed().as_secs_f64() * 1e3, c.units.len());
    }
    if let Some(target) = cross {
        // the runtime unit is compiled for the target too
        let tool = cross::tool(target)?;
        let extra: Vec<String> = if lib.is_some() { vec!["-fvisibility=hidden".into()] } else { vec![] };
        let objs = cross::objects(&c, RUNTIME_C, &tool, dir, &extra)?;
        return Ok(Objects { objs, cc: tool.cc, rt_a: None, header: c.header, cflags: tool.flags, ar: Some(tool.ar) });
    }
    let t = Instant::now();
    let ccs: &[&str] = if cfg!(windows) { fledge::CCS } else { &["clang", "gcc", "cc"] };
    let cc = ccs.iter().find_map(|c| which(c)).ok_or(format!("none of these compilers is installed: {}", ccs.join(", ")))?;
    let version = compiler_version(&cc)?;
    let opt = match dbg {
        Some((_, false)) => "-O0",
        _ => "-O3",
    };
    let mut flags: Vec<String> = [opt, "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w", "-c"].map(String::from).to_vec();
    if !cfg!(target_os = "macos") {
        // one section per function, so that the linker can drop unused ones (macOS does this by itself)
        flags.extend(["-ffunction-sections", "-fdata-sections"].map(String::from));
    }
    if dbg.is_some() {
        // line tables, variables, and all types for tools/lldb/fledge.py; frames that debuggers can walk
        flags.extend(["-g", "-fno-omit-frame-pointer"].map(String::from));
        if cc.to_string_lossy().contains("clang") || String::from_utf8_lossy(&version).contains("clang") {
            flags.push("-fno-eliminate-unused-debug-types".into());
        }
    } else if !(cfg!(windows) && lib.is_some()) {
        // Nothing unwinds through Fledge code. But in a library for Windows the system must find its way from a fault to
        // the crash handler of the host (SetUnhandledExceptionFilter, __try), and needs the tables for that
        flags.extend(["-fno-unwind-tables", "-fno-asynchronous-unwind-tables"].map(String::from));
    }
    flags.extend(fledge::UNALIGNED.iter().chain(fledge::gcc_flags(&version)).map(|a| a.to_string()));
    if native {
        // on arm64, -march=native of Apple clang leaves out features of the default CPU (AES, SHA2, SHA3, FP16):
        // -mcpu=native has them all
        flags.push(if cfg!(target_arch = "aarch64") { "-mcpu=native" } else { "-march=native" }.into());
    }
    if lib.is_some_and(|l| l.0.debug) {
        flags.push("-g".into());
    }
    if asan {
        flags[0] = "-O1".into();
        flags.extend(["-fsanitize=address", "-fno-omit-frame-pointer"].map(String::from));
    }
    if lib.is_some() {
        // only the exported functions are seen from outside; -fPIC for shared libraries and hosts that are PIE
        flags.push("-fvisibility=hidden".into());
        if !cfg!(windows) {
            flags.push("-fPIC".into());
        } else if cfg!(target_arch = "x86_64") {
            // MinGW reaches variables of other units through .refptr COMDAT sections, which the linker merges by
            // name across libraries: two Fledge libraries would share one runtime's variables. The small model
            // reaches them directly (the library is far below 2 GB).
            flags.push("-mcmodel=small".into());
        }
    }
    flags.extend(fledge::ARCH.iter().map(|a| a.to_string()));
    if time {
        eprintln!("find compiler: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    let t = Instant::now();
    // the same text, flags and compiler give the same object file, so it is kept
    let mut id = cc.to_string_lossy().into_owned().into_bytes();
    id.extend(&version);
    id.extend(flags.join(" ").bytes());
    // what clang takes from outside the command: the macOS version
    id.extend(std::env::consts::ARCH.bytes());
    id.extend(std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_default().bytes());
    let cache = cache_dir();
    let texts = &c.units;
    // the name of each object and whether the cache has it, on all cores: a large program has thousands of units
    // the hash of the start that they share is made once
    let id_hash = hash(&[&id]);
    let start_hash = hash_on(id_hash, c.start.as_bytes());
    let found = fledge::modules::parallel(texts.iter().enumerate().collect(), texts.len() >= 64, |(i, text)| match &cache {
        Some(d) => {
            let o = d.join(format!("{:032x}.o", hash_on(hash_on(if i < c.parts { start_hash } else { id_hash }, text.as_bytes()), &[0xff])));
            let have = touch(&o);
            (o, have)
        }
        None => (dir.join(format!("u{i}.o")), false),
    });
    let todo: Vec<usize> = (0..texts.len()).filter(|i| !found[*i].1).collect();
    let mut objs: Vec<std::path::PathBuf> = found.into_iter().map(|x| x.0).collect();
    // The runtime unit holds the state that all units share, and is the same for every program.
    let rt = match &cache {
        Some(d) => d.join(format!("{:032x}.o", hash(&[RUNTIME_O]))),
        None => dir.join("rt.o"),
    };
    if cache.is_none() || !touch(&rt) {
        let tmp = rt.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, RUNTIME_O).and_then(|_| std::fs::rename(&tmp, &rt)).map_err(|e| e.to_string())?;
    }
    // The start that the units share (the runtime) as a precompiled header of clang, kept in the cache: each
    // unit then reads only its own code. The header text stays next to it, unchanged, as clang wants.
    // A build that finds none makes it beside its units, for the builds after it: made first, it would cost as
    // much time as it saves.
    let head = &c.start[..];
    let mut making = None;
    let pch = match &cache {
        Some(d) if !head.is_empty() && String::from_utf8_lossy(&version).contains("clang") && todo.iter().any(|i| *i < c.parts) => {
            let base = d.join(format!("{:032x}", hash(&[&id, head.as_bytes()])));
            let (h, pch) = (base.with_extension("h"), base.with_extension("pch"));
            if h.exists() && touch(&pch) {
                Some(pch)
            } else {
                let pid = std::process::id();
                let (th, tp) = (base.with_extension(format!("h.{pid}.tmp")), base.with_extension(format!("pch.{pid}.tmp")));
                if h.exists() || std::fs::write(&th, head).and_then(|_| std::fs::rename(&th, &h)).is_ok() {
                    let null = std::process::Stdio::null;
                    let child = std::process::Command::new(&cc).args(flags.iter().filter(|f| *f != "-c")).args(["-x", "c-header"]).arg(&h).arg("-o").arg(&tp).stdout(null()).stderr(null()).spawn();
                    making = child.ok().map(|c| (c, tp, pch));
                }
                None
            }
        }
        _ => None,
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let errs = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..jobs.min(todo.len()) {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&i) = todo.get(k) else { break };
                let src = dir.join(format!("u{i}.c"));
                // written under another name first, so that no other build sees half a file
                let tmp = objs[i].with_extension(format!("{}.{i}.tmp", std::process::id()));
                let with_pch = pch.as_ref().filter(|_| i < c.parts);
                let r = write_joined(&src, [if with_pch.is_some() { "" } else { c.start_of(i) }, &texts[i]]).map_err(|e| e.to_string()).and_then(|_| {
                    let mut o = std::process::Command::new(&cc).args(&flags).args(with_pch.map(|p| ["-include-pch".as_ref(), p.as_os_str()]).into_iter().flatten()).arg(&src).arg("-o").arg(&tmp).output().map_err(|e| e.to_string())?;
                    if !o.status.success() && with_pch.is_some() {
                        // a header of the system changed since the precompiled header was made, or it was pruned
                        let _ = std::fs::remove_file(with_pch.unwrap());
                        write_joined(&src, [c.start_of(i), &texts[i]]).map_err(|e| e.to_string())?;
                        o = std::process::Command::new(&cc).args(&flags).arg(&src).arg("-o").arg(&tmp).output().map_err(|e| e.to_string())?;
                    }
                    if !o.status.success() {
                        return Err(format!("{} failed: {}", cc.display(), String::from_utf8_lossy(&o.stderr)));
                    }
                    std::fs::rename(&tmp, &objs[i]).map_err(|e| e.to_string())
                });
                if let Err(e) = r {
                    let _ = std::fs::remove_file(&tmp);
                    errs.lock().unwrap().push(e);
                }
            });
        }
    });
    if let Some((mut child, tp, pch)) = making {
        if child.wait().is_ok_and(|s| s.success()) {
            let _ = std::fs::rename(&tp, &pch);
        }
        let _ = std::fs::remove_file(&tp);
    }
    if let Some(e) = errs.into_inner().unwrap().into_iter().next() {
        return Err(e);
    }
    if time {
        eprintln!("compile: {:.3} ms, {} of {} units, {} at a time", t.elapsed().as_secs_f64() * 1e3, todo.len(), texts.len(), jobs.min(todo.len()));
    }
    if !one && !shared {
        objs.push(rt); // else the runtime is in the one unit, or in the library
    }
    let mut rt_a = None;
    if !p.native.std.is_empty() && !shared {
        // vendored libraries of standard modules (std/lib/*.c); the linker takes only what is missing
        let a = dir.join("rt.a");
        #[cfg(all(windows, target_arch = "aarch64"))]
        let deps = if one { include_bytes!(concat!(env!("OUT_DIR"), "/libfledgevendor.a")).as_slice() } else { RUNTIME_A };
        #[cfg(not(all(windows, target_arch = "aarch64")))]
        let deps = RUNTIME_A;
        std::fs::write(&a, deps).map_err(|e| e.to_string())?;
        rt_a = Some(a);
    }
    Ok(Objects { objs, cc, rt_a, header: c.header, cflags: fledge::ARCH.iter().map(|a| a.to_string()).collect(), ar: None })
}

/// What `--lib` makes: shared or static, a debug library (without --release), with AddressSanitizer, `--prefix`.
struct LibHow {
    shared: bool,
    debug: bool,
    asan: bool,
    prefix: Option<String>,
}

/// A library has no module-level variables that change: they would be set before `main`, which it does not have, and
/// its calls free what they leave. Globals it only reads are set once, at its first call (tn_lib_globals_ready).
fn no_globals(p: &ast::Prog) -> Result<(), String> {
    match fledge::check::global::constant(p).iter().position(|ok| !ok) {
        None => Ok(()),
        Some(g) => Err(format!("a library may have `let` globals that it only reads, such as tables, which are set at its first call; `{}` is a `var`, is changed, is given to a function or holds shared data: keep such state in a struct that the host passes to each call", p.globals[g].name)),
    }
}

/// The name of a library: that of the main file, as a C name.
fn lib_stem(file: &str) -> String {
    let raw = std::path::Path::new(file).file_stem().unwrap().to_string_lossy().into_owned();
    let mut stem: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if stem.starts_with(|c: char| c.is_ascii_digit()) {
        stem.insert_str(0, "fl");
    }
    stem
}

/// `fledge build [--release] --lib static|shared`: a C library of the `@export fn`s and its header (spec/export.md),
/// also for a phone (`cross`), with JNI functions for the Java class `jni`. Gives the JSON to print.
#[allow(clippy::too_many_arguments)]
fn build_lib(p: &ast::Prog, file: &str, dir: &std::path::Path, out: Option<&str>, how: &LibHow, native: bool, keep: Option<&str>, time: bool, cross: Option<&cross::Target>, jni: Option<&str>) -> Result<String, String> {
    let shared = how.shared;
    use std::path::{Path, PathBuf};
    let (mac, win) = match cross {
        Some(t) => (t.os != cross::Os::Android, false),
        None => (cfg!(target_os = "macos"), cfg!(windows)),
    };
    let stem = lib_stem(file);
    let exports = fledge::export::exports(p);
    if exports.is_empty() {
        return Err("this program has no `@export fn`: mark the functions that C calls, as in `@export fn add(a: int, b: int) -> int`".into());
    }
    no_globals(p)?;
    let names = how.prefix.clone().unwrap_or_default();
    let pre = how.prefix.clone().unwrap_or(format!("{stem}_"));
    let syms = fledge::export::symbols(p, &pre, &names);
    for (_, n) in &exports {
        let n = &format!("{names}{n}");
        if ["tn_", "f_", "fdg_", "x_", "fl_"].iter().any(|r| n.starts_with(r)) {
            return Err(format!("the exported name `{n}` starts like a name of the Fledge runtime; choose another --prefix"));
        }
        if syms.iter().filter(|s| *s == n).count() > 1 {
            return Err(format!("the exported name `{n}` is also a function of the library itself; rename it with @export(c_name)"));
        }
    }
    let out: PathBuf = match out {
        Some(o) => o.into(),
        None if !shared => format!("lib{stem}.a").into(),
        None if win => format!("{stem}.dll").into(),
        None if mac => format!("lib{stem}.dylib").into(),
        None => format!("lib{stem}.so").into(),
    };
    let header = out.parent().unwrap_or(Path::new("")).join(format!("{stem}.h"));
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if [&out, &header].iter().any(|o| real(o).is_some() && real(o) == real(Path::new(file))) {
        return Err(format!("the output would overwrite {file}; choose another name with -o"));
    }
    let lib = fledge::export::Lib { prefix: pre, names, shared, windows: win, debug: how.debug };
    let o = objects(p, dir, native, keep, time, Some((&lib, &stem)), how.asan, None, cross)?;
    let t = Instant::now();
    let run = |cmd: &mut std::process::Command| -> Result<(), String> {
        let r = cmd.output().map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
        if r.status.success() { Ok(()) } else { Err(format!("{:?} failed: {}{}", cmd.get_program(), String::from_utf8_lossy(&r.stderr), String::from_utf8_lossy(&r.stdout))) }
    };
    let mut objs = o.objs.clone();
    // C files of `link "x.c"` become part of the library
    for (i, c) in p.native.cfiles.iter().enumerate() {
        let obj = dir.join(format!("c{i}.o"));
        let mut cmd = std::process::Command::new(&o.cc);
        cmd.args(&o.cflags).args(["-O3", "-w", "-fvisibility=hidden", "-c"]).arg(c).arg("-o").arg(&obj);
        if !win {
            cmd.arg("-fPIC");
        }
        run(&mut cmd)?;
        objs.push(obj);
    }
    if let Some(a) = &o.rt_a {
        objs.push(a.clone());
    }
    // JNI functions for Java (src/bind_c.rs), made from the header: exported too
    let mut syms = syms;
    if let Some(class) = jni {
        let (c, _) = bind_c::jni(&o.header, &stem, class)?;
        std::fs::write(dir.join(format!("{stem}.h")), &o.header).map_err(|e| e.to_string())?;
        let src = dir.join("jni.c");
        std::fs::write(&src, &c).map_err(|e| e.to_string())?;
        let obj = dir.join("jni.o");
        run(std::process::Command::new(&o.cc).args(&o.cflags).args(["-O2", "-w", "-fPIC", "-fvisibility=hidden", "-c", "-I"]).arg(dir).arg(&src).arg("-o").arg(&obj))?;
        objs.push(obj);
        syms.extend(c.lines().filter_map(|l| l.strip_prefix("JNIEXPORT ")).filter_map(|l| l.split(" JNICALL ").nth(1)).filter_map(|l| l.split('(').next()).map(String::from));
    }
    // libraries of `link`, without the C files that link_args lists too
    let mut libs: Vec<String> = match cross {
        // the SDK or NDK of the target has them
        Some(t) => cross::libs(p, t),
        None => native::link_args(p, "-O3").map_err(|e| format!("FDG0009: {e}"))?.into_iter().filter(|a| a != "-O3" && !p.native.cfiles.contains(a)).collect(),
    };
    if !win && cross.is_none() {
        libs.extend(["-lm".to_string(), "-lpthread".to_string()]);
    }
    if win && cross.is_none() {
        libs.push("-lws2_32".into()); // Winsock for http and websocket, as in STACK
    }
    if cfg!(target_os = "linux") && o.rt_a.is_some() {
        libs.push("-ldl".into());
    }
    if how.asan {
        libs.push("-fsanitize=address".into()); // the host links the AddressSanitizer runtime
    }
    let list = dir.join("exports.txt");
    let _ = std::fs::remove_file(&out);
    if shared {
        let mut cmd = std::process::Command::new(&o.cc);
        cmd.args(&o.cflags);
        if mac {
            std::fs::write(&list, syms.iter().map(|s| format!("_{s}\n")).collect::<String>()).map_err(|e| e.to_string())?;
            let name = out.file_name().unwrap().to_string_lossy();
            cmd.arg("-dynamiclib").arg(format!("-Wl,-exported_symbols_list,{}", list.display())).arg(format!("-Wl,-install_name,@rpath/{name}"));
        } else if win {
            let imp = out.with_file_name(format!("lib{}.dll.a", out.file_stem().unwrap().to_string_lossy()));
            cmd.arg("-shared").arg(format!("-Wl,--out-implib,{}", imp.display()));
        } else {
            std::fs::write(&list, format!("{{ global: {}; local: *; }};\n", syms.join("; "))).map_err(|e| e.to_string())?;
            let name = out.file_name().unwrap().to_string_lossy();
            cmd.arg("-shared").arg(format!("-Wl,--version-script={}", list.display())).arg(format!("-Wl,-soname,{name}"));
        }
        cmd.args(object_args(&objs, dir)?).arg("-o").arg(&out).args(&libs);
        if !win {
            cmd.arg("-pthread");
        }
        run(&mut cmd)?;
    } else if win && cfg!(target_arch = "aarch64") {
        // The Fledge object is already private (see compile_objects). L flattens
        // the optional archive of standard module dependencies into the result.
        let ar = which("llvm-ar").ok_or("llvm-ar is not installed (MSYS2 CLANGARM64)")?;
        let archive = dir.join("static.a");
        run(std::process::Command::new(ar).arg("qcsL").arg(&archive).args(object_args(&objs, dir)?))?;
        std::fs::copy(&archive, &out).map_err(|e| e.to_string())?;
    } else {
        // one object in which only the exported names are global: the runtime of two Fledge libraries, or a
        // function of the host, cannot clash with it
        let all = dir.join(format!("{stem}.o"));
        let mut cmd = std::process::Command::new(&o.cc);
        cmd.args(&o.cflags).args(["-r", "-nostdlib"]).args(object_args(&objs, dir)?).arg("-o").arg(&all);
        if cfg!(target_os = "linux") && cross.is_none() {
            cmd.arg("-no-pie"); // gcc of distributions that make PIE by default would pass -pie, which -r refuses
        }
        if mac {
            std::fs::write(&list, syms.iter().map(|s| format!("_{s}\n")).collect::<String>()).map_err(|e| e.to_string())?;
            cmd.arg(format!("-Wl,-exported_symbols_list,{}", list.display()));
        }
        run(&mut cmd)?;
        if !mac {
            std::fs::write(&list, syms.iter().map(|s| format!("{s}\n")).collect::<String>()).map_err(|e| e.to_string())?;
            let objcopy = match &o.ar {
                // llvm-objcopy next to llvm-ar of the NDK
                Some(ar) => ar.with_file_name(format!("llvm-objcopy{}", if cfg!(windows) { ".exe" } else { "" })),
                None => ["objcopy", "x86_64-w64-mingw32-objcopy", "llvm-objcopy"].iter().find_map(|c| which(c)).ok_or("objcopy is not installed (binutils)")?,
            };
            run(std::process::Command::new(objcopy).arg(format!("--keep-global-symbols={}", list.display())).arg(&all))?;
        }
        let ar = match &o.ar {
            Some(ar) => ar.clone(),
            None => ["ar", "x86_64-w64-mingw32-ar", "llvm-ar"].iter().find_map(|c| which(c)).ok_or("ar is not installed (binutils)")?,
        };
        run(std::process::Command::new(ar).arg("rcs").arg(&out).arg(&all))?;
    }
    std::fs::write(&header, &o.header).map_err(|e| format!("cannot write {}: {e}", header.display()))?;
    if time {
        eprintln!("link: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    if let Some(d) = &cache_dir() {
        prune(d, objs.len());
    }
    let link: Vec<String> = if shared { vec![] } else { libs };
    let link: Vec<String> = link.iter().map(|l| esc(l)).collect();
    Ok(format!("{{\"ok\":true,\"output\":{},\"header\":{},\"link\":[{}]}}", esc(&out.to_string_lossy()), esc(&header.to_string_lossy()), link.join(",")))
}

/// `cc --version`, which takes a process (20 ms through Apple's /usr/bin shims). It is kept in the cache, under
/// the size and time of change of the compiler and, on macOS, of the compilers of Xcode and the Command Line
/// Tools behind the shims and the folder that xcode-select chose, so that an update of any of them asks again.
fn compiler_version(cc: &std::path::Path) -> Result<Vec<u8>, String> {
    let ask = || std::process::Command::new(cc).arg("--version").output().map(|o| o.stdout).map_err(|e| format!("{}: {e}", cc.display()));
    let Some(dir) = cache_dir() else { return ask() };
    let mut key = cc.to_string_lossy().into_owned().into_bytes();
    // the text names the target: under Rosetta an x86-64 fledge gets another one from the same compiler
    key.extend(std::env::consts::ARCH.bytes());
    let mut stamp = |p: &std::path::Path| {
        if let Ok(m) = std::fs::metadata(p) {
            let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            key.extend(format!("|{}:{}:{t}", p.display(), m.len()).bytes());
        }
    };
    stamp(cc);
    if cfg!(target_os = "macos") {
        for p in ["/Library/Developer/CommandLineTools/usr/bin/clang", "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/clang"] {
            stamp(std::path::Path::new(p));
        }
        if let Ok(l) = std::fs::read_link("/var/db/xcode_select_link") {
            key.extend(l.to_string_lossy().bytes());
        }
        key.extend(std::env::var("DEVELOPER_DIR").unwrap_or_default().bytes());
    }
    let file = dir.join(format!("{:032x}.version", hash(&[&key])));
    if let Ok(v) = std::fs::read(&file) {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    let v = ask()?;
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let _ = std::fs::write(&tmp, &v).and_then(|_| std::fs::rename(&tmp, &file));
    Ok(v)
}

/// Object files as arguments of a compiler or archiver. A command line of Windows has at most 32767 characters, which a
/// program of some hundred parts exceeds (os error 206): there a long list goes into a file, which gcc, clang and ar read
/// for `@FILE`, and gcc hands it on to the linker in the same way.
fn object_args(objs: &[std::path::PathBuf], dir: &std::path::Path) -> Result<Vec<String>, String> {
    let names: Vec<String> = objs.iter().map(|o| o.to_string_lossy().into_owned()).collect();
    if !cfg!(windows) || names.iter().map(|n| n.len() + 3).sum::<usize>() < 16000 {
        return Ok(names);
    }
    // a backslash is an escape there
    let text: String = names.iter().map(|n| format!("\"{}\"\n", n.replace('\\', "/"))).collect();
    let list = dir.join("objects.txt");
    std::fs::write(&list, text).map_err(|e| format!("cannot write {}: {e}", list.display()))?;
    Ok(vec![format!("@{}", list.to_string_lossy().replace('\\', "/"))])
}

/// A program in PATH.
fn which(name: &str) -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Where object files of release builds are kept: FLEDGE_CACHE, else ~/Library/Caches/fledge on macOS and
/// %LOCALAPPDATA%/fledge on Windows, $XDG_CACHE_HOME/fledge or ~/.cache/fledge elsewhere. FLEDGE_CACHE=off keeps nothing.
fn cache_dir() -> Option<std::path::PathBuf> {
    let d = fledge::doctor::cache_path()?;
    std::fs::create_dir_all(&d).ok().map(|_| d)
}

/// Whether the file exists; if so, it is marked as just used.
fn touch(p: &std::path::Path) -> bool {
    std::fs::File::options().append(true).open(p).and_then(|f| f.set_modified(std::time::SystemTime::now())).is_ok()
}

/// Keeps the cache at most 2000 files, or more for a program of many units: removes those used least recently,
/// never those of the build that just ended (`live` files), which are the newest, nor any used in the last ten
/// minutes: another build may have compiled them and not linked yet.
fn prune(d: &std::path::Path, live: usize) {
    let keep = 1500.max(live + 500);
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let mut files: Vec<_> = rd.filter_map(|e| { let e = e.ok()?; Some((e.metadata().ok()?.modified().ok()?, e.path())) }).collect();
    // Precompiled headers are 5 MB each: keep the 8 used last (one per set of modules and flags). Their header
    // texts go with them, not by age: clang refuses a precompiled header whose header was touched.
    let is = |p: &std::path::Path, x: &str| p.extension().is_some_and(|e| e == x);
    let mut pchs: Vec<_> = files.iter().filter(|f| is(&f.1, "pch")).cloned().collect();
    pchs.sort();
    for (_, p) in &pchs[..pchs.len().saturating_sub(8)] {
        let _ = std::fs::remove_file(p);
        let _ = std::fs::remove_file(p.with_extension("h"));
    }
    let day = std::time::SystemTime::now() - std::time::Duration::from_secs(86400);
    for (t, p) in files.iter().filter(|f| is(&f.1, "h")) {
        if *t < day && !p.with_extension("pch").exists() {
            let _ = std::fs::remove_file(p);
        }
    }
    files.retain(|f| !is(&f.1, "h") && !is(&f.1, "pch"));
    if files.len() <= keep + 500 {
        return;
    }
    files.sort();
    let recent = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    for (_, p) in files[..files.len() - keep].iter().filter(|f| f.0 < recent) {
        // another build may have taken it since the list was made
        if p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < recent) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// FNV-1a, 128 bits.
fn hash(parts: &[&[u8]]) -> u128 {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for p in parts {
        h = hash_on(hash_on(h, p), &[0xff]);
    }
    h
}
/// The hash `h` continued over more bytes.
fn hash_on(h: u128, bytes: &[u8]) -> u128 {
    bytes.iter().fold(h, |h, b| (h ^ *b as u128).wrapping_mul(0x0000000001000000000000000000013B))
}
/// The hash of `hash(&[.., text])`, where `h` is that of the parts before and `text` is in two pieces.
fn hash_joined(h: u128, text: &[&str; 2]) -> u128 {
    hash_on(text.iter().fold(h, |h, t| hash_on(h, t.as_bytes())), &[0xff])
}
/// Writes a file from two pieces, without a copy of both in memory.
fn write_joined(path: &std::path::Path, text: [&str; 2]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    text.iter().try_for_each(|t| f.write_all(t.as_bytes()))
}
