mod ast;
mod cgen;
mod check;
mod clif;
mod diag;
mod lexer;
mod parser;

use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use diag::{esc, Diag};
use std::ffi::CStr;
use std::process::{exit, Command};
use std::time::Instant;

const RUNTIME_C: &str = include_str!("runtime.c");
const RUNTIME_A: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libfledgert.a"));

macro_rules! runtime {
    ($($n:ident),* $(,)?) => {
        #[link(name = "fledgert", kind = "static")]
        extern "C" { $(fn $n();)* fn tn_init(); fn tn_flush(); fn tn_try(f: extern "C" fn()) -> *const std::ffi::c_char; }
        const SYMS: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
    };
}
runtime!(
    tn_panic, tn_assert_cmp, tn_alloc, tn_concat, tn_streq, tn_slice, tn_chr, tn_str_int, tn_str_float,
    tn_str_bool, tn_print, tn_print_int, tn_print_float, tn_print_bool, tn_arr_new, tn_arr_fill, tn_grow,
);

const HELP: &str = "Fledge 0.1

  fledge check FILE               find errors, print JSON
  fledge fix FILE                 apply the suggested fixes to the file
  fledge test FILE                run the tests, print JSON
  fledge run FILE                 compile in memory and run
  fledge build FILE [-o OUT]      fast native build
  fledge build --release FILE     optimised native build (needs clang or gcc)
  fledge spec                     print the language reference (give it to your agent)

Add --time to see how long each step took (on stderr).";

fn front(src: &str) -> Result<ast::Prog, Vec<Diag>> {
    let toks = lexer::lex(src).map_err(|d| vec![d])?;
    let mut p = parser::Parser::new(toks);
    let mut prog = p.program();
    let mut errs = p.errs;
    // Names cannot be resolved reliably when a whole item failed to parse.
    if errs.iter().all(|e| e.code == "E003") {
        errs.extend(check::check(src, &mut prog));
    }
    errs.sort_by_key(|e| e.span.s);
    if errs.is_empty() { Ok(prog) } else { Err(errs) }
}

fn isa(pic: bool, native: bool) -> cranelift::codegen::isa::OwnedTargetIsa {
    let mut f = settings::builder();
    f.set("opt_level", "speed").unwrap();
    f.set("is_pic", if pic { "true" } else { "false" }).unwrap();
    f.set("use_colocated_libcalls", "false").unwrap();
    f.set("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }).unwrap();
    cranelift_native::builder_with_options(native).unwrap().finish(settings::Flags::new(f)).unwrap()
}

fn jit(p: &ast::Prog, tests: bool) -> (JITModule, clif::Compiled) {
    let mut b = JITBuilder::with_isa(isa(false, true), default_libcall_names());
    for (n, f) in SYMS {
        b.symbol(*n, *f as *const u8);
    }
    let mut m = JITModule::new(b);
    let c = clif::compile(&mut m, p, tests);
    m.finalize_definitions().unwrap();
    (m, c)
}

fn die(m: String) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"E000\",\"message\":{}}}]}}", esc(&m));
    exit(2)
}

fn need_main(p: &ast::Prog) -> usize {
    p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap_or_else(|| die("no `fn main()` in this file".into()))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.remove(i)).is_some();
    let (release, time, help) = (flag("--release"), flag("--time"), flag("--help"));
    let mut out = None;
    if let Some(i) = args.iter().position(|a| a == "-o") {
        if i + 1 >= args.len() {
            die("-o needs a file name".into());
        }
        out = Some(args.remove(i + 1));
        args.remove(i);
    }
    if help || args.is_empty() {
        println!("{HELP}");
        return;
    }
    if args[0] == "spec" {
        print!("{}", include_str!("../SPEC.md"));
        return;
    }
    if args.len() != 2 || !["check", "fix", "test", "run", "build"].contains(&args[0].as_str()) {
        eprintln!("{HELP}");
        exit(2);
    }
    let (cmd, file) = (args[0].as_str(), args[1].as_str());
    let t0 = Instant::now();
    let mut src = std::fs::read_to_string(file).unwrap_or_else(|e| die(format!("cannot read {file}: {e}")));
    let tick = |what: &str, t: Instant| {
        if time {
            eprintln!("{what}: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    };

    if cmd == "fix" {
        let mut n = 0;
        // fixing one error can reveal the next, so repeat until nothing changes
        for _ in 0..50 {
            let Err(errs) = front(&src) else { break };
            let mut fixes: Vec<_> = errs.into_iter().filter_map(|e| e.fix).collect();
            fixes.sort_by_key(|f| (f.s, f.e));
            let mut end = 0;
            let mut res = String::new();
            let mut k = 0;
            for f in fixes {
                if f.s < end || (k > 0 && f.s == end && f.e == f.s) {
                    continue; // overlaps the previous fix; handled next round
                }
                res.push_str(&src[end..f.s]);
                res.push_str(&f.text);
                end = f.e;
                k += 1;
            }
            res.push_str(&src[end..]);
            if k == 0 || res == src {
                break;
            }
            n += k;
            src = res;
        }
        if n > 0 {
            std::fs::write(file, &src).unwrap_or_else(|e| die(format!("cannot write {file}: {e}")));
        }
        match front(&src) {
            Ok(_) => println!("{{\"ok\":true,\"fixed\":{n}}}"),
            Err(e) => {
                println!("{}", diag::report(file, &src, &e).replacen("{\"ok\":false", &format!("{{\"ok\":false,\"fixed\":{n}"), 1));
                exit(1)
            }
        }
        return;
    }

    let prog = front(&src).unwrap_or_else(|e| {
        println!("{}", diag::report(file, &src, &e));
        exit(1)
    });
    tick("check", t0);
    match cmd {
        "check" => println!("{{\"ok\":true}}"),
        "run" => {
            let i = need_main(&prog);
            let t = Instant::now();
            let (m, c) = jit(&prog, false);
            tick("codegen", t);
            let f: extern "C" fn() = unsafe { std::mem::transmute(m.get_finalized_function(c.ids[i].unwrap())) };
            let t = Instant::now();
            unsafe {
                tn_init();
                f();
                tn_flush();
            }
            tick("run", t);
        }
        "test" => {
            let t = Instant::now();
            let (m, c) = jit(&prog, true);
            tick("codegen", t);
            unsafe { tn_init() };
            let (mut pass, mut fail, mut items) = (0, 0, vec![]);
            for (i, f) in prog.funcs.iter().enumerate().filter(|f| f.1.is_test) {
                let p: extern "C" fn() = unsafe { std::mem::transmute(m.get_finalized_function(c.ids[i].unwrap())) };
                let r = unsafe { tn_try(p) };
                if r.is_null() {
                    pass += 1;
                    items.push(format!("{{\"name\":{},\"ok\":true}}", esc(&f.name)));
                } else {
                    fail += 1;
                    let e = unsafe { CStr::from_ptr(r) }.to_string_lossy();
                    items.push(format!("{{\"name\":{},\"ok\":false,\"error\":{e}}}", esc(&f.name)));
                }
            }
            println!("{{\"ok\":{},\"passed\":{pass},\"failed\":{fail},\"tests\":[{}]}}", fail == 0, items.join(","));
            if fail > 0 {
                exit(1);
            }
        }
        _ => {
            need_main(&prog);
            let out = out.unwrap_or_else(|| std::path::Path::new(file).file_stem().unwrap().to_string_lossy().into());
            let real = |p: &str| std::fs::canonicalize(p).ok();
            if real(&out) == real(file) {
                die(format!("the output would overwrite {file}; choose another name with -o"));
            }
            let dir = std::env::temp_dir().join(format!("fledge-{}-{}", std::process::id(), t0.elapsed().as_nanos()));
            std::fs::create_dir(&dir).unwrap_or_else(|e| die(format!("cannot create a temporary folder: {e}")));
            let t = Instant::now();
            let ok = if release { build_release(&prog, &dir, &out) } else { build_fast(&prog, &dir, &out) };
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(e) = ok {
                die(e);
            }
            tick("build", t);
            println!("{{\"ok\":true,\"output\":{}}}", esc(&out));
        }
    }
}

fn cc(cmds: &[&str], args: &[String]) -> Result<(), String> {
    for c in cmds {
        match Command::new(c).args(args).output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => return Err(format!("{c} failed: {}", String::from_utf8_lossy(&o.stderr))),
            Err(_) => continue,
        }
    }
    Err(format!("none of these compilers is installed: {}", cmds.join(", ")))
}

fn build_fast(p: &ast::Prog, dir: &std::path::Path, out: &str) -> Result<(), String> {
    let mut m = ObjectModule::new(ObjectBuilder::new(isa(true, false), "fledge", default_libcall_names()).unwrap());
    clif::compile(&mut m, p, false);
    // int main() { tn_init(); fledge_main(); tn_flush(); return 0; }
    let mut ctx = m.make_context();
    let mut fb = FunctionBuilderContext::new();
    let void = m.make_signature();
    ctx.func.signature.returns.push(AbiParam::new(types::I32));
    let sig = ctx.func.signature.clone();
    let id = m.declare_function("main", cranelift_module::Linkage::Export, &sig).unwrap();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let e = b.create_block();
    b.switch_to_block(e);
    b.seal_block(e);
    for (n, l) in [("tn_init", cranelift_module::Linkage::Import), ("fledge_main", cranelift_module::Linkage::Export), ("tn_flush", cranelift_module::Linkage::Import)] {
        let f = m.declare_function(n, l, &void).unwrap();
        let r = m.declare_func_in_func(f, b.func);
        b.ins().call(r, &[]);
    }
    let z = b.ins().iconst(types::I32, 0);
    b.ins().return_(&[z]);
    b.finalize(m.target_config());
    m.define_function(id, &mut ctx).unwrap();
    let (o, a) = (dir.join("o.o"), dir.join("rt.a"));
    std::fs::write(&o, m.finish().emit().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&a, RUNTIME_A).map_err(|e| e.to_string())?;
    let s = |p: &std::path::Path| p.to_string_lossy().to_string();
    cc(&["cc", "clang", "gcc"], &[s(&o), s(&a), "-lm".into(), "-o".into(), out.into()])
}

fn build_release(p: &ast::Prog, dir: &std::path::Path, out: &str) -> Result<(), String> {
    let c = dir.join("out.c");
    std::fs::write(&c, cgen::emit(p, RUNTIME_C)).map_err(|e| e.to_string())?;
    if let Ok(keep) = std::env::var("FLEDGE_EMIT_C") {
        std::fs::copy(&c, keep).map_err(|e| e.to_string())?;
    }
    let a = ["-O3", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w", "-o", out, &c.to_string_lossy(), "-lm"].map(String::from);
    cc(&["clang", "gcc", "cc"], &a)
}
