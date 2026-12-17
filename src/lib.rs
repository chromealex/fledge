//! Fledge as a library: the front end, the interpreter and the C embedding API (see spec/embedding.md and
//! include/fledge.h). The `fledge` command adds the Cranelift JIT and the native builds on top.
pub mod ast;
pub mod cgen;
pub mod check;
pub mod diag;
pub mod embed;
pub mod fast;
pub mod interp;
pub mod lexer;
pub mod modules;
pub mod names;
pub mod outline;
pub mod parser;

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_set_files(t: *const std::ffi::c_char);
}

/// The command itself failed: JSON on standard output, exit code 2.
pub fn die(m: String) -> ! {
    println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0000\",\"message\":{}}}]}}", diag::esc(&m));
    std::process::exit(2)
}

pub fn need_main(p: &ast::Prog) -> usize {
    p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap_or_else(|| die("no `fn main()` in this file".into()))
}

/// Tell the runtime which lines belong to which file, if there are several.
pub fn set_files(p: &ast::Prog) {
    if !p.files.is_empty() {
        let table = std::ffi::CString::new(p.files.as_str()).unwrap();
        unsafe { tn_set_files(table.into_raw()) }; // for as long as the program runs
    }
}
