//! The root of the small library libfledge_shader.a (tools/shaderlib): the shader compiler of `fledge` for games,
//! `fledge_shader` in include/fledge.h. The modules are those of the compiler itself, so both give the same code. What
//! they name of the modules left out is at the end.
#![allow(dead_code, unused_imports, unused_macros)]
mod anew;
mod ast;
mod bounds;
mod cache;
mod caps;
mod cfg;
mod cgen;
mod check;
mod conc;
mod contracts;
mod cret;
mod debuginfo;
mod delete;
mod derive;
mod diag;
mod export;
mod fast;
mod fmt;
mod foreign;
mod iface;
mod inline;
mod joins;
mod lean;
mod lexer;
mod lift;
mod linear;
mod links;
mod lint;
mod loop_ranges;
mod modules;
mod names;
mod outline;
mod own;
mod parser;
mod pkg;
mod refute;
mod regions;
mod shader;
mod splice;
mod values;
mod wrap;
#[path = "shaderlib/stdlib.rs"]
mod stdlib;

mod interp {
    /// No program runs here.
    pub static EMBEDDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
}
mod explain {
    pub fn normalize(_: &str) -> Option<String> {
        None
    }
    pub fn entry(_: &str) -> Option<String> {
        None
    }
}
/// Only the command line ends with a message.
fn die(m: String) -> ! {
    panic!("{m}")
}
fn trace_names(_: &ast::Prog) -> String {
    String::new()
}
