//! Standard modules: `use NAME` without a NAME.fdg next to the program (and always inside std) gives std/NAME.fdg, built into the
//! compiler. Their C code, std/NAME.c, is part of the runtime (see build.rs). How to add one: std/README.md.

pub struct Module {
    pub name: &'static str,
    /// Fledge source, std/NAME.fdg
    pub src: &'static str,
    /// the page for `fledge spec NAME`, spec/modules/NAME.md
    pub spec: &'static str,
}

macro_rules! module {
    ($n:literal) => {
        Module { name: $n, src: include_str!(concat!("../std/", $n, ".fdg")), spec: include_str!(concat!("../spec/modules/", $n, ".md")) }
    };
}

/// One line per module, in alphabetical order.
pub const MODULES: &[Module] = &[
    module!("audio"),
    module!("c"),
    module!("cli"),
    module!("collections"),
    module!("config"),
    module!("crypto"),
    module!("csv"),
    module!("encoding"),
    module!("fs"),
    module!("html"),
    module!("http"),
    module!("image"),
    module!("jobs"),
    module!("js"),
    module!("json"),
    module!("llm"),
    module!("log"),
    module!("mail"),
    module!("math"),
    module!("postgres"),
    module!("process"),
    module!("random"),
    module!("regex"),
    module!("sqlite"),
    module!("terminal"),
    module!("time"),
    module!("unicode"),
    module!("url"),
    module!("vector"),
    module!("webgl"),
    module!("webgpu"),
    module!("websocket"),
    module!("window"),
    module!("zip"),
];

/// JavaScript of standard modules for `--target wasm32-browser` (spec/interop.md): `link "NAME.js"` in std/NAME.fdg.
pub const STD_JS: &[(&str, &str)] = &[("js", include_str!("../std/js.js")), ("webgl", include_str!("../std/webgl.js")), ("webgpu", include_str!("../std/webgpu.js"))];

pub fn get(name: &str) -> Option<&'static Module> {
    MODULES.iter().find(|m| m.name == name)
}

// From build.rs: STD_C, the C code of each module for release builds, and STD_SYMS, its functions for `fledge run`.
include!(concat!(env!("OUT_DIR"), "/std_c.rs"));
