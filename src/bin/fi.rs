// Trial: `fledge run --interpret FILE` alone, without Cranelift and the C backend, to measure its memory.
use fledge::{diag, interp, modules::Files};
use std::collections::HashMap;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = &args[0];
    let mut files = Files::read(file, HashMap::new()).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });
    let mut prog = files.front().unwrap_or_else(|e| { println!("{}", diag::report(&files, &e)); std::process::exit(1) });
    let errs = files.certain(&prog);
    if !errs.is_empty() { println!("{}", diag::report(&files, &errs)); std::process::exit(1) }
    fledge::lift::direct_arguments(&mut prog);
    fledge::own::text_updates(&mut prog);
    let a: Vec<std::ffi::CString> = std::iter::once(file).chain(&args[1..]).map(|s| std::ffi::CString::new(s.as_str()).unwrap()).collect();
    interp::run(&prog, &a, false, None)
}
