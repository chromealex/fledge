//! The Fledge playground in the browser: `fledge-play MODE` reads a program from standard input.
//! MODE is `run` (check, then the interpreter of `fledge run --interpret`), `test` (the same for its tests),
//! `check` (the JSON of `fledge check`) or `fmt` (the formatted text). The page (tools/site/play.js) gives it a
//! small WASI: arguments, standard input and output, clocks and random numbers; no files, no network.
use fledge::{diag, interp, modules::Files};
use std::collections::HashMap;
use std::io::{Read, Write};

/// Standard modules the playground lacks, and what they need (as MISSING in src/wasm.rs).
const MISSING: &[(&str, &str)] = &[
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

const MAIN: &str = "main.fdg";

fn fail(code: &str, msg: &str) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", diag::esc(msg));
    std::process::exit(1)
}

fn main() {
    fledge::ast::set_ptr32(); // 32-bit pointers: sizes of items, from the start
    let mode = std::env::args().nth(1).unwrap_or_else(|| "run".into());
    let mut src = String::new();
    std::io::stdin().read_to_string(&mut src).unwrap_or_else(|e| fail("FDG0000", &format!("cannot read the program: {e}")));
    if mode == "fmt" {
        print!("{}", fledge::fmt::format(&src));
        return;
    }
    let mut files = Files::read(MAIN, HashMap::from([(MAIN.to_string(), src)])).unwrap_or_else(|e| fail("FDG0000", &e));
    let prog = files.front().unwrap_or_else(|e| {
        println!("{}", diag::report(&files, &e));
        std::process::exit(1)
    });
    let warns = diag::warnings(&files);
    let mut bad: Vec<String> = vec![];
    for f in files.all.iter().filter(|f| f.std) {
        if let Some((m, why)) = MISSING.iter().find(|m| m.0 == f.path) {
            bad.push(format!("`use {m}` (needs {why})"));
        }
    }
    if prog.funcs.iter().any(|f| f.ext.is_some() && !files.all[files.at(f.sp.s)].std) || !prog.native.libs.is_empty() || !prog.native.cfiles.is_empty() {
        bad.push("C code of the program (`extern fn`, `link`)".into());
    }
    if let Some(f) = fledge::conc::first_spawn(&prog) {
        bad.push(format!("`spawn` in `{f}` (needs threads)"));
    }
    if !bad.is_empty() && mode != "check" {
        fail("FDG0017", &format!("the playground cannot run {}; install Fledge to run this program", bad.join(", ")));
    }
    match mode.as_str() {
        "check" => println!("{{\"ok\":true{warns}}}"),
        "run" => {
            fledge::need_main(&prog);
            if !warns.is_empty() {
                eprintln!("{{\"ok\":true{warns}}}");
            }
            interp::run(&prog, &[], false, None);
        }
        "test" => {
            let mut fail = 0;
            interp::test(&prog, &mut |run| {
                let (mut pass, mut items) = (0, vec![]);
                for (i, f) in prog.funcs.iter().enumerate().filter(|f| f.1.is_test && !files.all[files.at(f.1.sp.s)].std) {
                    let r = run(i);
                    if r.is_null() {
                        pass += 1;
                        items.push(format!("{{\"name\":{},\"ok\":true}}", diag::esc(&f.name)));
                    } else {
                        fail += 1;
                        let e = unsafe { std::ffi::CStr::from_ptr(r) }.to_string_lossy();
                        items.push(format!("{{\"name\":{},\"ok\":false,\"error\":{e}}}", diag::esc(&f.name)));
                    }
                }
                println!("{{\"ok\":{},\"passed\":{pass},\"failed\":{fail},\"tests\":[{}]}}", fail == 0, items.join(","));
                fail
            });
            let _ = std::io::stdout().flush();
            if fail > 0 {
                std::process::exit(1);
            }
        }
        m => fail("FDG0000", &format!("there is no mode `{m}`; there are run, test, check and fmt")),
    }
}
