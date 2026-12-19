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

macro_rules! internal {
    ($n:literal) => {
        Module { name: concat!($n, "/internal/core"), src: include_str!(concat!("../std/", $n, "/internal/core.fdg")), spec: "" }
    };
}

/// One line per module, in alphabetical order.
pub const MODULES: &[Module] = &[
    module!("audio"),
    module!("c"),
    module!("cli"),
    module!("collections"),
    module!("com"),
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
    module!("objc"),
    module!("postgres"),
    module!("process"),
    module!("prop"),
    module!("random"),
    module!("reflect"),
    module!("regex"),
    module!("sqlite"),
    module!("terminal"),
    module!("time"),
    module!("unicode"),
    module!("url"),
    module!("vector"),
    module!("vk"),
    module!("webgl"),
    module!("webgpu"),
    module!("websocket"),
    module!("window"),
    module!("zip"),
];

/// JavaScript of standard modules for `--target wasm32-browser` (spec/interop.md): `link "NAME.js"` in std/NAME.fdg.
pub const STD_JS: &[(&str, &str)] = &[("js", include_str!("../std/js.js")), ("webgl", include_str!("../std/webgl.js")), ("webgpu", include_str!("../std/webgpu.js"))];

/// What a module keeps for itself, std/NAME/internal/core.fdg: only the standard modules can use it.
pub const INTERNAL: &[Module] = &[
    internal!("audio"),
    internal!("c"),
    internal!("cli"),
    internal!("collections"),
    internal!("com"),
    internal!("config"),
    internal!("crypto"),
    internal!("csv"),
    internal!("encoding"),
    internal!("fs"),
    internal!("html"),
    internal!("http"),
    internal!("image"),
    internal!("jobs"),
    internal!("json"),
    internal!("llm"),
    internal!("log"),
    internal!("mail"),
    internal!("objc"),
    internal!("postgres"),
    internal!("process"),
    internal!("prop"),
    internal!("random"),
    internal!("reflect"),
    internal!("regex"),
    internal!("sqlite"),
    internal!("terminal"),
    internal!("time"),
    internal!("unicode"),
    internal!("url"),
    internal!("websocket"),
    internal!("window"),
    internal!("zip"),
];

/// The module that a file of std belongs to: `csv` for `csv/internal/core`.
pub fn module_of(path: &str) -> &str {
    path.split("/internal/").next().unwrap_or(path)
}

pub fn get(name: &str) -> Option<&'static Module> {
    MODULES.iter().chain(INTERNAL).find(|m| m.name == name)
}

macro_rules! topic {
    ($n:literal) => {
        ($n, include_str!(concat!("../spec/", $n, ".md")))
    };
}

/// Topic pages of the language for `fledge spec NAME`, spec/NAME.md.
pub const TOPICS: &[(&str, &str)] = &[
    topic!("bind"),
    topic!("codes"),
    topic!("concurrency"),
    topic!("conditional"),
    topic!("contracts"),
    topic!("debugging"),
    topic!("editors"),
    topic!("embedding"),
    topic!("errors"),
    topic!("export"),
    topic!("functions"),
    topic!("generics"),
    topic!("globals"),
    topic!("hot"),
    topic!("interfaces"),
    topic!("interop"),
    topic!("memory"),
    topic!("mobile"),
    topic!("numbers"),
    topic!("packages"),
    topic!("permissions"),
    topic!("shaders"),
    topic!("stability"),
    topic!("strings"),
    topic!("tools"),
    topic!("values"),
    topic!("wasm"),
];

/// The page `fledge spec NAME` prints: a topic, a standard module, or the entry of an error code (`FDG1003`).
pub fn page(name: &str) -> Option<String> {
    if let Some((_, t)) = TOPICS.iter().find(|t| t.0 == name) {
        return Some(t.to_string());
    }
    if let Some(m) = get(name) {
        return Some(m.spec.to_string());
    }
    code_entry(name)
}

/// The entry of one error code in spec/codes.md: from its `## FDGxxxx` heading to the next heading.
pub fn code_entry(code: &str) -> Option<String> {
    let code = code.to_ascii_uppercase();
    if code.len() != 7 || !code.starts_with("FDG") || !code[3..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let codes = TOPICS.iter().find(|t| t.0 == "codes")?.1;
    let head = format!("\n## {code}");
    let at = codes.find(&head)? + 1;
    let rest = &codes[at..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4);
    Some(rest[..end].to_string())
}

// From build.rs: STD_C, the C code of each module for release builds, and STD_SYMS, its functions for `fledge run`.
include!(concat!(env!("OUT_DIR"), "/std_c.rs"));
