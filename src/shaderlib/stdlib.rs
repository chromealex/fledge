//! src/stdlib.rs for the shader library: only the standard modules that a shader can use, without their C code and pages.

pub struct Module {
    pub name: &'static str,
    pub src: &'static str,
    pub spec: &'static str,
}
pub static MODULES: &[Module] = &[Module { name: "math", src: include_str!("../../std/math.fdg"), spec: "" }];
pub const INTERNAL: &[Module] = &[];
pub static STD_JS: &[(&str, &str)] = &[];
pub static STD_C: &[(&str, &str)] = &[];
pub static STD_SYMS: &[(&str, unsafe extern "C" fn())] = &[];

pub fn module_of(path: &str) -> &str {
    path.split("/internal/").next().unwrap_or(path)
}
pub fn get(name: &str) -> Option<&'static Module> {
    MODULES.iter().find(|m| m.name == name)
}
