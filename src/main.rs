mod clif;
mod repl;
mod wasm;

// the compiler without the JIT is the library, see lib.rs
use fledge::{ast, cgen, diag, fast, interp, modules, native, outline, own, stdlib};
use fledge::cc;
pub use fledge::{die, need_main, set_files};

use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use diag::esc;
use modules::Files;
use std::collections::HashMap;
use std::process::exit;
use std::time::Instant;

const RUNTIME_C: &str = include_str!("runtime.c");
const RUNTIME_A: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libfledgert.a"));
/// the runtime unit of release builds, see TN_UNIT_RT in runtime.c
const RUNTIME_O: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rt.o"));
/// the same for programs on one thread (TN_ONE_THREAD, see one_thread)
const RUNTIME_O1: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rt1.o"));

macro_rules! runtime {
    ($($n:ident),* $(,)?) => {
        #[link(name = "fledgert", kind = "static")]
        #[allow(clashing_extern_declarations)] // interp.rs declares them with their types
        extern "C" { $(fn $n();)* fn tn_init(); fn tn_flush(); fn tn_set_traps(t: *const u8); fn tn_add_traps(t: *const u8) -> i64; fn tn_set_args(argc: std::ffi::c_int, argv: *const *const std::ffi::c_char); fn tn_try(f: extern "C" fn()) -> *const std::ffi::c_char; fn tn_snap_stats(out: *mut i64); fn tn_snap_set_mode(m: i64); }
        const SYMS: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
    };
}
runtime!(
    tn_panic, tn_assert_cmp, tn_alloc, tn_concat, tn_concat_n, tn_append, tn_mark, tn_release, tn_streq, tn_slice, tn_chr, tn_str_int, tn_str_u64, tn_str_float,
    tn_str_bool, tn_str_bytes, tn_name, tn_str_f32, tn_print_f32, tn_parse_f32, tn_i128_f32, tn_u128_f32, tn_print, tn_print_int, tn_print_u64, tn_print_float, tn_print_bool, tn_arr_new, tn_arr_fill, tn_grow,
    tn_args, tn_globals, tn_read_input, tn_read_file, tn_write_file, tn_file_exists, tn_snap, tn_exit, tn_unhandled, tn_contract, tn_call_at, tn_call_take,
    tn_parse_int, tn_parse_float, tn_is_int, tn_is_float,
    tn_strcmp, tn_find, tn_split, tn_join, tn_sort, tn_sort_by,
    tn_map_new, tn_map_find, tn_map_at, tn_map_put, tn_map_del, tn_map_keys,
    tn_div_i128, tn_div_u128, tn_i128_f, tn_u128_f, tn_str_i128, tn_str_u128, tn_no_fit, tn_box, tn_fold_i128, tn_fold_u128, tn_index_i128,
    tn_fold, tn_hash64, tn_range, tn_reverse, tn_unique, tn_index, tn_replace, tn_strip, tn_case, tn_starts, tn_ends,
    tn_arr_copy, tn_map_copy, tn_sort_keys, tn_sorter_new, tn_sorter_next, tn_arr_slice, tn_insert, tn_remove_at, tn_cstr, tn_cstr_in, tn_cstr_at, tn_cstr_reset, tn_from_cstr,
    tn_side_enter, tn_side_exit, tn_set_in, tn_use, tn_unuse, tn_keep_str, tn_append_in, tn_grow_in, tn_map_put_in, tn_alloc_in, tn_arr_new_in,
    tn_side_enter_f, tn_side_round, tn_drop_in, tn_keep_new, tn_map_put_drop, tn_map_new_in,
    tn_conc, tn_tr_enter, tn_tr_set, tn_tr_line,
);

/// Windows: the runtime functions with an i128, as Cranelift calls them there (see clif::compile)
#[cfg(windows)]
macro_rules! wide {
    ($($n:ident),*) => {
        #[link(name = "fledgert", kind = "static")]
        extern "C" { $(fn $n();)* }
        const WIDE_SYMS: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
    };
}
#[cfg(windows)]
wide!(tn_div_i128_w, tn_div_u128_w, tn_i128_f_w, tn_u128_f_w, tn_i128_f32_w, tn_u128_f32_w, tn_str_i128_w, tn_str_u128_w, tn_no_fit_w, tn_box_w, tn_fold_i128_w, tn_fold_u128_w, tn_index_i128_w);
#[cfg(not(windows))]
const WIDE_SYMS: &[(&str, unsafe extern "C" fn())] = &[];

/// `fledge --version`: the version of Cargo.toml, and the commit when built from git (build.rs).
fn version() -> String {
    match option_env!("FLEDGE_COMMIT").filter(|c| !c.is_empty()) {
        Some(c) => format!("fledge {} ({c})", env!("CARGO_PKG_VERSION")),
        None => format!("fledge {}", env!("CARGO_PKG_VERSION")),
    }
}

const HELP: &str = concat!("Fledge ", env!("CARGO_PKG_VERSION"), "

  fledge check FILE               find errors, print JSON
  fledge fix FILE                 apply the suggested fixes to all files of the program
  fledge fmt [--check] FILE...    one tab per block level, no spaces around binary operators;
                                  --check only lists the files
  fledge test FILE                run the tests, print JSON
  fledge test --seed N --cases N FILE  property tests (`use prop`) from seed N, N cases each
  fledge test --update FILE       also rewrite snapshots of snap() that differ; --ci: write none
  fledge run FILE [ARGS]          compile in memory and run; ARGS go to the program
  fledge run --interpret FILE     run without making machine code (also test, eval, repl, watch)
  fledge FILE [ARGS]              the same; so `#!/usr/bin/env fledge` can start a file
  fledge build FILE [-o OUT]      fast native build
  fledge build --release FILE     optimised native build (needs clang or gcc)
  fledge build --release --native FILE   the same for the processor of this machine only
  fledge build --release --contracts=all FILE  also check ensures and invariant (release keeps requires)
  --no-contracts                  (run, test, build) check no requires, ensures or invariant
  fledge build --release --emit-c C FILE  also keep the generated C in the file C
  fledge build --target wasm32-wasi FILE  WebAssembly for WASI (wasmtime); wasm32-browser also writes
                                  OUT.mjs, which runs it in a page or node (experimental, needs wasi-sdk)
  --feature NAME                  (run, test, check, build) feature(\"NAME\") is true; --target-os, --target-arch
                                  set target.os and target.arch (spec/conditional.md)
  fledge build -g FILE            debug build for lldb and gdb (C, no optimisation); with --release: optimised
  fledge run --trace FILE         runtime errors list the calls that led to them (also test, build)
  fledge outline [--all] FILE...  print constants, types and function headers, without bodies;
                                  --all: also of the files that FILE uses
  fledge outline --calls NAME FILE  where a function, type or constant is used, as JSON
  fledge eval CODE [ARGS]         run statements and print the value of the last one
  fledge repl                     read code from standard input; definitions stay
  fledge watch FILE [run|test|check] [ARGS]  run again whenever a file of the program changes
  fledge watch --hot FILE [ARGS]  EXPERIMENTAL: put changed functions into the running program
  fledge shader FILE --target T [-o OUT]  GPU code of the shaders in FILE; T: msl, wgsl, spirv, hlsl
  fledge lsp                      language server for editors, over standard input and output
  fledge dap                      debug adapter for editors (DAP over lldb-dap); launch a .fdg `program`
  fledge spec                     print the language reference (give it to your agent)
  fledge spec NAME                print the page of a topic (codes, errors, generics, ...) or of the
                                  standard module NAME (`use NAME`)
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

/// Read the program that starts in `main`. `changed`: new contents of some files.
fn read(main: &str, changed: &HashMap<String, String>) -> Files {
    let mut f = Files::read(main, changed.clone()).unwrap_or_else(|e| die(e));
    f.caps.cli = ALLOW.get().cloned().flatten();
    f
}

fn isa(pic: bool, native: bool) -> cranelift::codegen::isa::OwnedTargetIsa {
    let mut f = settings::builder();
    f.set("opt_level", "speed").unwrap();
    f.set("is_pic", if pic { "true" } else { "false" }).unwrap();
    f.set("enable_llvm_abi_extensions", "true").unwrap(); // passes an i128 in registers, like C
    f.set("enable_multi_ret_implicit_sret", "true").unwrap(); // a value struct comes back as many values (spec/values.md)
    f.set("use_colocated_libcalls", "false").unwrap();
    f.set("unwind_info", "false").unwrap(); // nothing unwinds through Fledge code
    if cfg!(windows) {
        // Windows commits the stack one guard page at a time, so frames of more than 4 KiB must touch each page
        f.set("enable_probestack", "true").unwrap();
        f.set("probestack_strategy", "inline").unwrap();
    }
    f.set("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }).unwrap();
    cranelift_native::builder_with_options(native).unwrap().finish(settings::Flags::new(f)).unwrap()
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
        static tn_call_line: i64;
    }
    b.symbol("fdg_random_s", std::ptr::addr_of!(fdg_random_s) as *const u8);
    b.symbol("tn_call_line", std::ptr::addr_of!(tn_call_line) as *const u8);
    native::load(p).unwrap_or_else(|e| fail("FDG0009", e));
    let mut m = JITModule::new(b);
    let c = clif::compile(&mut m, p, tests, hot);
    m.finalize_definitions().unwrap();
    (m, c)
}

/// An error of the program that has no place in its source.
fn fail(code: &str, m: String) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", esc(&m));
    exit(1)
}

/// For `fledge run`, cut off everything after the file name: it belongs to the program, even if it looks like a flag.
fn split_prog_args(args: &mut Vec<std::ffi::OsString>) -> Vec<std::ffi::CString> {
    let (mut i, mut words) = (0, 0);
    while i < args.len() && words < 2 {
        if ["-o", "--emit-c", "--allow", "--feature", "--target-os", "--target-arch"].iter().any(|f| args[i] == *f) {
            i += 1;
        } else if !["--release", "--native", "--time", "--help", "--interpret", "--hot", "--no-contracts", "--contracts=all", "--trace", "-g"].iter().any(|f| args[i] == *f) {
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

/// `fledge spec from-LANG`: moving to Fledge from another language (spec/from/*.md). The first name is the one listed.
const FROM: &[(&[&str], &str)] = &[
    (&["python", "py"], include_str!("../spec/from/python.md")),
    (&["js", "javascript", "ts", "typescript"], include_str!("../spec/from/javascript.md")),
    (&["rust", "rs"], include_str!("../spec/from/rust.md")),
    (&["go", "golang"], include_str!("../spec/from/go.md")),
    (&["csharp", "cs", "c#"], include_str!("../spec/from/csharp.md")),
    (&["java", "kotlin", "kt"], include_str!("../spec/from/java.md")),
    (&["c", "cpp", "c++"], include_str!("../spec/from/c.md")),
    (&["lua"], include_str!("../spec/from/lua.md")),
    (&["php"], include_str!("../spec/from/php.md")),
    (&["swift"], include_str!("../spec/from/swift.md")),
    (&["ruby", "rb"], include_str!("../spec/from/ruby.md")),
];
fn from_page(lang: &str) -> Option<&'static str> {
    let l = lang.to_ascii_lowercase();
    FROM.iter().find(|f| f.0.contains(&l.as_str())).map(|f| f.1)
}

/// Commands of `fledge`; any other first word that names a file runs it.
const COMMANDS: &[&str] = &["check", "fix", "fmt", "test", "run", "build", "outline", "spec", "explain", "lsp", "dap"];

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
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("{}", version());
        return;
    }
    if let Some(cmd @ ("eval" | "repl" | "watch")) = args.first().and_then(|a| a.to_str()) {
        return tools(cmd, &args[1..]);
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
            println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0000\",\"message\":{}}}]}}", esc(&e));
            exit(1);
        }
        return;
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
    let prog_args = split_prog_args(&mut args);
    let mut args: Vec<String> = args.into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let is_test = args.first().is_some_and(|a| a == "test");
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.remove(i)).is_some();
    let (release, time, help) = (flag("--release"), flag("--time"), flag("--help"));
    let native = flag("--native");
    let debug = flag("-g");
    if flag("--trace") || debug {
        fledge::TRACE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let interpret = flag("--interpret");
    let hot = flag("--hot");
    let no_contracts = flag("--no-contracts");
    let all_contracts = flag("--contracts=all");
    let list_all = is_test && flag("--all");
    // snapshots (spec/tools.md): `fledge test --update` rewrites those that differ, `--ci` writes none
    let (update, ci) = (is_test && flag("--update"), is_test && flag("--ci"));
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
    let allow = value("--allow").map(|a| fledge::caps::parse(&a, true).unwrap_or_else(|(m, _, _)| die(format!("--allow {a}: {m}"))));
    let _ = ALLOW.set(allow);
    // conditional compilation (spec/conditional.md): features, and a target other than this machine for `check`
    let mut features = vec![];
    while let Some(f) = value("--feature") {
        features.extend(f.split(',').map(String::from));
    }
    let (os, arch) = (value("--target-os"), value("--target-arch"));
    fledge::cfg::set(features, os, arch);
    let target = value("--target");
    let emit_c = value("--emit-c").or_else(|| std::env::var("FLEDGE_EMIT_C").ok());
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
    if args.first().is_some_and(|c| c == "build") && target.as_deref().and_then(wasm::parse).is_some() {
        ast::set_ptr32(); // sizes of items in arrays, from the start: the checker uses them too
    }
    if hot && args.first().map_or("", |a| a.as_str()) != "run" {
        die("--hot works only with run and watch".into());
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
    if args[0] == "spec" {
        match args.get(1) {
            None => print!("{}", include_str!("../SPEC.md")),
            Some(n) if n.starts_with("from-") => match from_page(&n[5..]) {
                Some(p) => print!("{p}"),
                None => die(format!("no page `{n}`; there are: {}", FROM.iter().map(|f| format!("from-{}", f.0[0])).collect::<Vec<_>>().join(", "))),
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
        exit(2);
    }
    let (cmd, file) = (args[0].as_str(), args[1].as_str());
    let t0 = Instant::now();
    let tick = |what: &str, t: Instant| {
        if time {
            eprintln!("{what}: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    };

    if cmd == "fix" {
        let mut n = 0;
        let mut changed = HashMap::new();
        // fixing one error can reveal the next, so repeat until nothing changes
        for _ in 0..50 {
            let mut files = read(file, &changed);
            // errors, and the warnings that have a fix
            let errs = files.front().err().unwrap_or_default();
            let mut fixes: Vec<_> = errs.into_iter().chain(files.warns.drain(..)).filter_map(|e| e.fix).collect();
            if fixes.is_empty() {
                break;
            }
            fixes.sort_by_key(|f| (f.s, f.e));
            let mut fixes = fixes.into_iter().peekable();
            let before = n;
            for part in files.all.iter().filter(|f| !f.std) {
                let src = &files.src;
                let mut end = part.base;
                let mut res = String::new();
                let mut k = 0;
                while let Some(f) = fixes.next_if(|f| f.s <= part.end) {
                    if f.s < end || (k > 0 && f.s == end && f.e == f.s) {
                        continue; // overlaps the previous fix; handled next round
                    }
                    res.push_str(&src[end..f.s]);
                    res.push_str(&f.text);
                    end = f.e;
                    k += 1;
                }
                res.push_str(&src[end..part.end]);
                if k > 0 && res != src[part.base..part.end] {
                    n += k;
                    changed.insert(part.shown.clone(), res);
                }
            }
            if n == before {
                break;
            }
        }
        for (f, src) in &changed {
            std::fs::write(f, src).unwrap_or_else(|e| die(format!("cannot write {f}: {e}")));
        }
        let mut files = read(file, &changed);
        let r = files.front();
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

    let mut files = read(file, &HashMap::new());
    // spec/contracts.md: a release build keeps only `requires` unless asked for all
    files.contracts = if no_contracts { 0 } else if release && !all_contracts { 1 } else { 2 };
    let prog = files.front().unwrap_or_else(|e| {
        println!("{}", diag::report(&files, &e));
        exit(1)
    });
    tick("check", t0);
    let warns = diag::warnings(&files);
    if !warns.is_empty() && matches!(cmd, "run" | "test") {
        eprintln!("{{\"ok\":true{warns}}}");
    }
    match cmd {
        "check" => {
            println!("{{\"ok\":true{warns}}}");
            exit(0) // freeing the memory would take longer
        }
        "shader" => {
            let t = target.as_deref().unwrap_or_else(|| die("shader needs --target msl, wgsl, spirv or hlsl".into()));
            let t = fledge::shader::Target::parse(t).unwrap_or_else(|| die(format!("there is no target `{t}`; there are msl, wgsl, spirv and hlsl")));
            let code = fledge::shader::compile(&prog, t).unwrap_or_else(|e| fail("FDG0000", e));
            tick("shader", t0);
            match out {
                Some(o) => {
                    std::fs::write(&o, code).unwrap_or_else(|e| die(format!("cannot write {o}: {e}")));
                    println!("{{\"ok\":true,\"output\":{}}}", esc(&o));
                }
                None if t == fledge::shader::Target::Spirv => die("SPIR-V is binary: give a file with -o".into()),
                None => {
                    use std::io::Write;
                    let _ = std::io::stdout().write_all(&code);
                }
            }
        }
        "run" if interpret => interp::run(&prog, &prog_args, time, hot.then_some(file)),
        "run" => run_jit(&prog, &prog_args, time, hot.then_some(file)),
        "test" => {
            let t = Instant::now();
            // each test: its number in prog.funcs, and what it gives: an error or null
            let report = |run: &mut dyn FnMut(usize) -> *const std::ffi::c_char| {
                let (mut pass, mut fail, mut items) = (0, 0, vec![]);
                for (i, f) in prog.funcs.iter().enumerate().filter(|f| f.1.is_test && !files.all[files.at(f.1.sp.s)].std) {
                    // the file of a test is named when it is not the main file
                    let k = files.at(f.sp.s);
                    let from = if k > 0 { format!(",\"file\":{}", esc(&files.all[k].shown)) } else { String::new() };
                    // a test that draws values with `prop` runs many times (src/prop.rs)
                    let r = fledge::prop::test(&mut || run(i), popts, list_all);
                    let extra = r.extra;
                    match r.err {
                        None => {
                            pass += 1;
                            if list_all {
                                items.push(format!("{{\"name\":{}{from},\"ok\":true{extra}}}", esc(&f.name)));
                            }
                        }
                        Some(e) => {
                            fail += 1;
                            items.push(format!("{{\"name\":{}{from},\"ok\":false,\"error\":{e}{extra}}}", esc(&f.name)));
                        }
                    }
                }
                // only the tests that fail are listed, unless --all
                let list = if items.is_empty() { String::new() } else { format!(",\"tests\":[{}]", items.join(",")) };
                let mut snaps = [0i64; 2];
                unsafe { tn_snap_stats(snaps.as_mut_ptr()) };
                let snaps = if snaps == [0, 0] { String::new() } else { format!(",\"snapshots\":{{\"written\":{},\"updated\":{}}}", snaps[0], snaps[1]) };
                println!("{{\"ok\":{},\"passed\":{pass},\"failed\":{fail}{snaps}{list}}}", fail == 0);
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
        _ => {
            need_main(&prog);
            let wasm = target.as_deref().map(|t| wasm::parse(t).unwrap_or_else(|| die(format!("there is no build target `{t}`; there are {}", wasm::TARGETS))));
            if let Some(Err(e)) = wasm.map(|_| wasm::check(&files, &prog)) {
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
                build_release(&prog, &dir, &out, native, emit_c.as_deref(), time, dbg.as_ref().map(|d| (d, release)), false)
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
        }
    }
}

/// A new folder for files made on the way; removed at the end where that matters.
fn temp_dir(t0: Instant) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fledge-{}-{}", std::process::id(), t0.elapsed().as_nanos()));
    std::fs::create_dir(&dir).unwrap_or_else(|e| die(format!("cannot create a temporary folder: {e}")));
    dir
}

extern "C" {
    #[link_name = "_exit"]
    fn libc_exit(code: i32) -> !;
}

/// `fledge run`: compile `prog` in memory and run its main; `prog_args` go to the program. With `hot`, the main
/// file, functions are replaced when the files of the program change (`--hot`, src/hot.rs): calls go through a
/// table of code addresses, and each reload compiles the program into a module of its own.
pub fn run_jit(prog: &ast::Prog, prog_args: &[std::ffi::CString], time: bool, hot: Option<&str>) {
    use std::sync::atomic::{AtomicPtr, Ordering};
    let i = need_main(prog);
    let t = Instant::now();
    // lives as long as the process: code of other threads may still call through it
    let table: &'static [AtomicPtr<u8>] = match hot {
        Some(_) => Box::leak((0..prog.funcs.len() + fledge::hot::ROOM).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect()),
        None => &[],
    };
    let fill = |m: &JITModule, c: &clif::Compiled, which: &mut dyn Iterator<Item = usize>| {
        for i in which {
            if let Some(id) = c.ids[i] {
                table[i].store(m.get_finalized_function(id) as *mut u8, Ordering::Release);
            }
        }
    };
    let (m, c) = jit(prog, false, hot.map(|_| table.as_ptr() as usize));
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
    std::thread::scope(|s| {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        if let Some(file) = hot {
            let cur = prog.clone();
            s.spawn(move || {
                fledge::hot::watch(file, cur, table.len(), true, stopped, &mut |plan| {
                    let (m, c) = jit(&plan.prog, false, Some(table.as_ptr() as usize));
                    // no room for its traps: errors of the new code would have no line
                    if unsafe { tn_add_traps(m.get_finalized_data(c.traps).0) } == 0 {
                        eprintln!("{{\"hot\":\"restart\",\"reason\":{{\"what\":\"fn\",\"name\":\"\",\"why\":\"too many reloads\"}}}}");
                        unsafe {
                            tn_flush();
                            libc_exit(fledge::hot::RESTART)
                        }
                    }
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
            f();
            tn_flush();
        }
        drop(stop);
    });
    if time {
        eprintln!("run: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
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
            list.extend(files.all.iter().map(|f| (f.shown.clone(), files.src[f.base..f.end].to_string())));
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
    let mut m = ObjectModule::new(ObjectBuilder::new(isa(true, false), "fledge", default_libcall_names()).unwrap());
    let c = clif::compile(&mut m, p, false, None);
    // int main(int argc, char **argv) { tn_init(); tn_set_traps(table); tn_set_args(argc, argv); fledge_main(); tn_flush(); return 0; }
    let mut ctx = m.make_context();
    let mut fb = FunctionBuilderContext::new();
    let void = m.make_signature();
    ctx.func.signature.returns.push(AbiParam::new(types::I32));
    ctx.func.signature.params.extend([AbiParam::new(types::I32), AbiParam::new(types::I64)]);
    let mut args_sig = m.make_signature();
    args_sig.params.clone_from(&ctx.func.signature.params);
    let sig = ctx.func.signature.clone();
    let id = m.declare_function("main", cranelift_module::Linkage::Export, &sig).unwrap();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let e = b.create_block();
    b.switch_to_block(e);
    b.seal_block(e);
    b.append_block_params_for_function_params(e);
    let argv = b.block_params(e).to_vec();
    for (n, l) in [("tn_init", cranelift_module::Linkage::Import), ("fledge_main", cranelift_module::Linkage::Export), ("tn_flush", cranelift_module::Linkage::Import)] {
        let f = m.declare_function(n, l, &void).unwrap();
        let r = m.declare_func_in_func(f, b.func);
        b.ins().call(r, &[]);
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
    let z = b.ins().iconst(types::I32, 0);
    b.ins().return_(&[z]);
    b.finalize(m.target_config());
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
                std::fs::canonicalize(&f.shown).unwrap_or_else(|_| std::path::PathBuf::from(&f.shown))
            };
            (f.line, path.to_string_lossy().into_owned())
        })
        .collect();
    fledge::debuginfo::Debug { files }
}

/// `dbg`: a debug build (`-g`), and whether it is also optimised (`--release -g`). `threads`: do not use the
/// runtime for one thread (see one_thread).
fn build_release(p: &ast::Prog, dir: &std::path::Path, out: &str, native: bool, keep: Option<&str>, time: bool, dbg: Option<(&fledge::debuginfo::Debug, bool)>, threads: bool) -> Result<(), String> {
    let t = Instant::now();
    let jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    let c = cgen::emit_with(p, RUNTIME_C, &std_c, false, dbg.map(|d| d.0), fledge::trace());
    if let Some(keep) = keep {
        // the whole program in one file
        std::fs::write(keep, &cgen::emit_with(p, RUNTIME_C, &std_c, true, dbg.map(|d| d.0), fledge::trace()).units[0]).map_err(|e| format!("cannot write {keep}: {e}"))?;
    }
    if time {
        eprintln!("codegen: {:.3} ms, {} units", t.elapsed().as_secs_f64() * 1e3, c.units.len());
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
    if dbg.is_some() {
        // line tables, variables, and all types for tools/lldb/fledge.py; frames that debuggers can walk
        flags.extend(["-g", "-fno-omit-frame-pointer"].map(String::from));
        if cc.to_string_lossy().contains("clang") || String::from_utf8_lossy(&version).contains("clang") {
            flags.push("-fno-eliminate-unused-debug-types".into());
        }
    } else {
        // nothing unwinds through Fledge code
        flags.extend(["-fno-unwind-tables", "-fno-asynchronous-unwind-tables"].map(String::from));
    }
    if !cfg!(target_os = "macos") {
        // one section per function, so that the linker can drop unused ones (macOS does this by itself)
        flags.extend(["-ffunction-sections", "-fdata-sections"].map(String::from));
    }
    if native {
        flags.push("-march=native".into());
    }
    // FLEDGE_TEST_ONE_THREAD: as if one_thread saw no threads, to test that the linker then does (tests/one_thread.sh)
    let one = !threads && (one_thread(p, &c.units, c.head, &std_c) || std::env::var_os("FLEDGE_TEST_ONE_THREAD").is_some());
    if time {
        eprintln!("runtime: {}", if one { "one thread" } else { "threads" });
    }
    if one {
        flags.push("-DTN_ONE_THREAD".into());
    }
    if time {
        eprintln!("find compiler: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    let t = Instant::now();
    // the same text, flags and compiler give the same object file, so it is kept
    let mut id = cc.to_string_lossy().into_owned().into_bytes();
    id.extend(&version);
    id.extend(flags.join(" ").bytes());
    let cache = cache_dir();
    let texts = &c.units;
    let mut objs: Vec<std::path::PathBuf> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| match &cache {
            Some(d) => d.join(format!("{:032x}.o", hash(&[&id, text.as_bytes()]))),
            None => dir.join(format!("u{i}.o")),
        })
        .collect();
    let todo: Vec<usize> = (0..texts.len()).filter(|i| cache.is_none() || !touch(&objs[*i])).collect();
    // The runtime unit holds the state that all units share, and is the same for every program.
    let rt = match &cache {
        Some(d) => d.join(format!("{:032x}.o", hash(&[if one { RUNTIME_O1 } else { RUNTIME_O }]))),
        None => dir.join("rt.o"),
    };
    if cache.is_none() || !touch(&rt) {
        let tmp = rt.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, if one { RUNTIME_O1 } else { RUNTIME_O }).and_then(|_| std::fs::rename(&tmp, &rt)).map_err(|e| e.to_string())?;
    }
    // The start that the units share (the runtime) as a precompiled header of clang, kept in the cache: each
    // unit then reads only its own code. The header text stays next to it, unchanged, as clang wants.
    // A build that finds none makes it beside its units, for the builds after it: made first, it would cost as
    // much time as it saves.
    let head = &texts.first().map_or("", |t| &t[..c.head]);
    let mut making = None;
    let pch = match &cache {
        Some(d) if c.head > 0 && String::from_utf8_lossy(&version).contains("clang") && todo.iter().any(|i| texts[*i].starts_with(head)) => {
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
                let with_pch = pch.as_ref().filter(|_| texts[i].starts_with(head));
                let r = std::fs::write(&src, with_pch.map_or(&texts[i][..], |_| &texts[i][head.len()..])).map_err(|e| e.to_string()).and_then(|_| {
                    let mut o = std::process::Command::new(&cc).args(&flags).args(with_pch.map(|p| ["-include-pch".as_ref(), p.as_os_str()]).into_iter().flatten()).arg(&src).arg("-o").arg(&tmp).output().map_err(|e| e.to_string())?;
                    if !o.status.success() && with_pch.is_some() {
                        // a header of the system changed since the precompiled header was made, or it was pruned
                        let _ = std::fs::remove_file(with_pch.unwrap());
                        std::fs::write(&src, &texts[i]).map_err(|e| e.to_string())?;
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
    let t = Instant::now();
    objs.push(rt);
    let mut libs: Vec<String> = vec![];
    if !p.native.std.is_empty() {
        // vendored libraries of standard modules (std/lib/*.c); the linker takes only what is missing
        let a = dir.join("rt.a");
        std::fs::write(&a, RUNTIME_A).map_err(|e| e.to_string())?;
        libs.push(a.to_string_lossy().into_owned());
        if cfg!(target_os = "linux") {
            libs.push("-ldl".into());
        }
    }
    libs.extend(fledge::STACK.iter().map(|a| a.to_string()));
    libs.extend(fledge::GC_SECTIONS.iter().map(|a| a.to_string()));
    if dbg.is_none() && !cfg!(windows) {
        // no names of local functions in the program (debug builds keep them)
        libs.push("-Wl,-x".into());
    }
    let o = std::process::Command::new(&cc).args(&objs).args(&libs).args(["-lm", "-pthread", "-o", out]).args(native::link_args(p, "-O3").map_err(|e| format!("FDG0009: {e}"))?).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let text = String::from_utf8_lossy(&o.stderr);
        if one && text.contains("tn_needs_threads") {
            return build_release(p, dir, out, native, None, time, dbg, true);
        }
        return Err(format!("{} failed: {text}", cc.display()));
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
    if let Some(d) = &cache {
        prune(d);
    }
    Ok(())
}

/// Whether to build with TN_ONE_THREAD (runtime.c): per-thread state as plain static data, for a program that
/// starts no thread and calls no code that may start one. In doubt the answer is no. It is no
/// - for loops, sorts and tasks that the runtime runs on several threads;
/// - for standard modules that are not in the list below: they may have threads that run Fledge code;
/// - for a C function of the program (also of a `link` library) that gets or gives more than numbers and texts.
///   Threads of C touch our state only by calling Fledge code, and that takes a function value they were given.
/// A thread start that this misses does not link (tn_needs_threads), and build_release then uses threads.
fn one_thread(p: &ast::Prog, units: &[String], head: usize, std_c: &str) -> bool {
    const MODULES: &[&str] = &["cli", "csv", "encoding", "fs", "random", "regex", "terminal", "time", "unicode"];
    const THREADS: &[&str] = &["tn_par(", "tn_par_", "tn_sort", "tn_conc(", "tn_thread", "pthread_", "thrd_", "beginthread", "CreateThread", "dispatch_"];
    let starts = |u: &str| THREADS.iter().any(|m| u.contains(m));
    let rt = units.first().map_or("", |u| &u[..head.min(u.len())]);
    let callback = |f: &ast::Func| {
        let Some(x) = &f.ext else { return false };
        let std = stdlib::STD_SYMS.iter().any(|s| s.0 == x.sym);
        !std && (x.ret == ast::Ty::Ptr || f.locals.iter().take(f.nparams).any(|t| !matches!(t, ast::Ty::Int | ast::Ty::Long | ast::Ty::U64 | ast::Ty::Float | ast::Ty::F32 | ast::Ty::Bool | ast::Ty::Str)))
    };
    p.native.std.iter().all(|m| MODULES.contains(&m.as_str()))
        && !p.funcs.iter().any(callback)
        && !starts(std_c)
        // each unit after the start that all share, and the unit of the standard modules, whose C is std_c
        && units.iter().all(|u| u.starts_with("#define TN_UNIT\n#define FDG_HOME") || !starts(u.strip_prefix(rt).unwrap_or(u)))
}

/// `cc --version`, which takes a process (20 ms through Apple's /usr/bin shims). It is kept in the cache, under
/// the size and time of change of the compiler and, on macOS, of the compilers of Xcode and the Command Line
/// Tools behind the shims and the folder that xcode-select chose, so that an update of any of them asks again.
fn compiler_version(cc: &std::path::Path) -> Result<Vec<u8>, String> {
    let ask = || std::process::Command::new(cc).arg("--version").output().map(|o| o.stdout).map_err(|e| format!("{}: {e}", cc.display()));
    let Some(dir) = cache_dir() else { return ask() };
    let mut key = cc.to_string_lossy().into_owned().into_bytes();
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

/// A program in PATH.
fn which(name: &str) -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Where object files of release builds are kept: FLEDGE_CACHE, else ~/Library/Caches/fledge on macOS and
/// %LOCALAPPDATA%/fledge on Windows, $XDG_CACHE_HOME/fledge or ~/.cache/fledge elsewhere. FLEDGE_CACHE=off keeps nothing.
fn cache_dir() -> Option<std::path::PathBuf> {
    let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let d = match env("FLEDGE_CACHE") {
        Some(d) if d.as_os_str() == "off" => return None,
        Some(d) => d,
        None if cfg!(target_os = "macos") => env("HOME")?.join("Library/Caches/fledge"),
        None if cfg!(windows) => env("LOCALAPPDATA")?.join("fledge"),
        None => env("XDG_CACHE_HOME").unwrap_or(env("HOME")?.join(".cache")).join("fledge"),
    };
    std::fs::create_dir_all(&d).ok().map(|_| d)
}

/// Whether the file exists; if so, it is marked as just used.
fn touch(p: &std::path::Path) -> bool {
    std::fs::File::options().append(true).open(p).and_then(|f| f.set_modified(std::time::SystemTime::now())).is_ok()
}

/// Keeps the cache at most 2000 files: removes those used least recently.
fn prune(d: &std::path::Path) {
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
    if files.len() <= 2000 {
        return;
    }
    files.sort();
    for (_, p) in &files[..files.len() - 1500] {
        let _ = std::fs::remove_file(p);
    }
}

/// FNV-1a, 128 bits.
fn hash(parts: &[&[u8]]) -> u128 {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for p in parts {
        for b in p.iter().chain(&[0xff]) {
            h ^= *b as u128;
            h = h.wrapping_mul(0x0000000001000000000000000000013B);
        }
    }
    h
}
