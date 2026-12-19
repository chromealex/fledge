//! Capabilities (EXPERIMENTAL, spec/permissions.md): what a program may do outside itself. The main file declares
//! them in its header, `allow net:api.example.com, read:./data`; `fledge run --allow LIST` grants more, and an
//! embedding host grants them with `fledge_allow`. Without any of these a program may do everything, as before.
//!
//! Compile time: a use of a standard function, a built-in or an `extern fn` that needs a capability the program
//! does not have is FDG0018, with a fix that adds it to the `allow` line. Run time: the C runtime gets the list
//! (`tn_caps_set`) and checks paths, hosts and names where the work is done (FDG1027).
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::modules::Files;

pub const READ: u8 = 1;
pub const WRITE: u8 = 2;
pub const NET: u8 = 4;
pub const PROCESS: u8 = 8;
pub const ENV: u8 = 16;
pub const FFI: u8 = 32;
pub const LLM: u8 = 64;
pub const DEVICE: u8 = 128;
pub const ALL: u8 = 255;

/// Names in `allow` lines and --allow, what they give, and whether they take `:ARG`.
pub const NAMES: &[(&str, u8, bool)] = &[
    ("fs", READ | WRITE, true),
    ("read", READ, true),
    ("write", WRITE, true),
    ("net", NET, true),
    ("process", PROCESS, false),
    ("env", ENV, true),
    ("ffi", FFI, false),
    ("llm", LLM, false),
    ("device", DEVICE, false),
];

/// The capabilities that public functions of standard modules need: module, functions, capabilities.
/// Functions not named here need none. A module whose functions all need it has "*".
const TABLE: &[(&str, &str, u8)] = &[
    ("audio", "read", READ),
    ("audio", "write", WRITE),
    ("audio", "play record", DEVICE),
    ("c", "*", FFI),
    ("com", "*", FFI),
    ("config", "reader", READ),
    ("csv", "open", READ),
    ("fs", "list walk info exists is_dir", READ),
    ("fs", "make_dir remove rename temp_file temp_dir", WRITE),
    ("fs", "copy", READ | WRITE),
    ("http", "serve serve_with start start_with send open get post", NET),
    ("http", "start_tls serve_tls", NET | READ),
    ("image", "read", READ),
    ("image", "write", WRITE),
    ("llm", "ask chat stream run", LLM),
    ("log", "to_file", WRITE),
    ("mail", "send", NET),
    ("objc", "*", FFI),
    ("postgres", "open", NET),
    ("process", "run pipe shell", PROCESS),
    ("process", "env set_env unset_env", ENV),
    ("process", "cd", READ),
    ("sqlite", "open", READ | WRITE),
    ("websocket", "serve start connect", NET),
    ("websocket", "start_tls serve_tls", NET | READ),
    ("vk", "*", FFI),
    ("window", "open open_gpu", DEVICE),
    ("zip", "list read read_all", READ),
    ("zip", "extract", READ | WRITE),
    ("zip", "write", WRITE),
];

/// What function `name` of standard module `module` needs.
pub fn needs(module: &str, name: &str) -> u8 {
    TABLE.iter().filter(|t| t.0 == module && (t.1 == "*" || t.1.split(' ').any(|n| n == name))).fold(0, |a, t| a | t.2)
}

/// Numbers of what an embedded program may not do, for tn_panic (FDG1027): what needs `process` but is no file,
/// host or program that the runtime checks, and threads, which an embedded program never has.
pub const NO_PROCESS: i64 = 0;
pub const NO_THREADS: i64 = 1;
/// Built-ins and C functions of the standard modules that an embedded program with the capabilities `have` may not
/// call: the rest is refused by `check` below when it compiles, or checked in the runtime.
pub fn embed_denies(b: B, have: u8) -> Option<i64> {
    match b {
        B::ReadInput | B::Args if have & PROCESS == 0 => Some(NO_PROCESS),
        B::Conc => Some(NO_THREADS),
        _ => None,
    }
}
pub fn embed_denies_c(module: &str, sym: &str, have: u8) -> bool {
    have & PROCESS == 0 && (matches!(module, "jobs" | "terminal") || matches!(sym, "fdg_time_sleep" | "fdg_audio_sleep"))
}

/// The shortest name that gives all of `bits`, for messages and fixes.
pub fn name_of(bits: u8) -> &'static str {
    NAMES.iter().find(|n| n.1 == bits).or_else(|| NAMES.iter().find(|n| n.1 & bits == bits)).map_or("fs", |n| n.0)
}

/// One capability as written: `net`, `read:./data`.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub arg: Option<String>,
    pub bits: u8,
}
impl Item {
    pub fn text(&self) -> String {
        match &self.arg {
            Some(a) if a.contains([',', ' ', '"']) => format!("{}:\"{}\"", self.name, a.replace('"', "")),
            Some(a) => format!("{}:{a}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Parse a list of capabilities: `net:api.example.com, read:./data, process`. `cli`: also `all` and `none`.
/// An argument with a comma or a space goes in quotes: `read:"my data"`. Errors: the message and where it
/// starts in `text`.
pub fn parse(text: &str, cli: bool) -> Result<Vec<Item>, (String, usize, usize)> {
    let mut out = vec![];
    let b = text.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b'\t') {
            *i += 1;
        }
    };
    loop {
        skip(&mut i);
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = &text[start..i];
        if name.is_empty() {
            let m = if i >= b.len() { "a capability is missing after the comma".to_string() } else { format!("`{}` is no capability name", text[i..].split([',', ' ']).next().unwrap_or("")) };
            return Err((m, start, (start + 1).min(text.len())));
        }
        let arg = if i < b.len() && b[i] == b':' {
            i += 1;
            let a0 = i;
            let a = if i < b.len() && b[i] == b'"' {
                let Some(e) = text[i + 1..].find('"') else { return Err(("a quote is not closed".into(), i, text.len())) };
                let a = text[i + 1..i + 1 + e].to_string();
                i += e + 2;
                a
            } else {
                while i < b.len() && b[i] != b',' {
                    i += 1;
                }
                text[a0..i].trim().to_string()
            };
            if a.is_empty() {
                return Err((format!("`{name}:` needs a value after the colon, or no colon"), start, i));
            }
            Some(a)
        } else {
            None
        };
        if cli && (name == "all" || name == "none") && arg.is_none() {
            out.push(Item { name: name.into(), arg: None, bits: if name == "all" { ALL } else { 0 } });
        } else {
            match NAMES.iter().find(|n| n.0 == name) {
                None => {
                    let all: Vec<&str> = NAMES.iter().map(|n| n.0).collect();
                    let near = crate::check::nearest(name, all.iter().copied()).map_or(String::new(), |n| format!("; did you mean `{n}`?"));
                    return Err((format!("`{name}` is no capability; there are {}{near}", all.join(", ")), start, start + name.len()));
                }
                Some(n) if !n.2 && arg.is_some() => return Err((format!("`{name}` takes no value after a colon"), start, i)),
                Some(n) => out.push(Item { name: name.into(), arg, bits: n.1 }),
            }
        }
        skip(&mut i);
        if i >= b.len() {
            return Ok(out);
        }
        if b[i] != b',' {
            return Err(("capabilities are separated by commas: allow net, read:./data".into(), i, i + 1));
        }
        i += 1;
    }
}

/// What the program may do, from its `allow` line, `--allow` and the host.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// `allow` lines of the main file: their items, the span of the last line's list (where a fix adds more)
    pub declared: Option<(Vec<Item>, Span)>,
    /// from `fledge run --allow LIST`
    pub cli: Option<Vec<Item>>,
    /// an embedded program: only what the host grants counts, also when there is none
    pub host: Option<Vec<Item>>,
    /// an embedded program: where the declarations that the host added begin (embed.rs); its C functions are its own
    pub host_at: Option<usize>,
}
impl Policy {
    /// Whether anything is restricted at all.
    pub fn strict(&self) -> bool {
        if self.cli.as_ref().is_some_and(|c| c.iter().any(|i| i.name == "all")) {
            return false;
        }
        self.declared.is_some() || self.cli.is_some() || self.host.is_some()
    }
    fn items(&self) -> Vec<&Item> {
        match &self.host {
            Some(h) => h.iter().collect(),
            None => self.declared.iter().flat_map(|d| &d.0).chain(self.cli.iter().flatten()).collect(),
        }
    }
    pub fn bits(&self) -> u8 {
        if !self.strict() {
            return ALL;
        }
        self.items().iter().fold(0, |a, i| a | i.bits)
    }
    /// The list for the runtime (`tn_caps_set`), or None when everything is allowed.
    pub fn spec(&self) -> Option<String> {
        if !self.strict() {
            return None;
        }
        Some(self.items().iter().filter(|i| i.name != "none").map(|i| i.text()).collect::<Vec<_>>().join(","))
    }
}

/// Uses of what the program lacks, as FDG0018 errors with a fix for the first use of each capability.
pub fn check(files: &Files, p: &Prog, pol: &Policy) -> Vec<Diag> {
    let have = pol.bits();
    if have == ALL {
        return vec![];
    }
    let mut errs = vec![];
    let mut fixed = 0u8;
    let mut need = |bits: u8, what: &str, sp: Span, errs: &mut Vec<Diag>| {
        let miss = bits & !have;
        if miss == 0 {
            return;
        }
        let name = name_of(miss);
        let mut d = if pol.host.is_some() {
            Diag::new("FDG0018", sp, format!("{what} needs `{name}`, which the host does not grant this program (fledge_allow)"))
        } else {
            Diag::new("FDG0018", sp, format!("{what} needs `{name}`, which this program does not allow; add it to the `allow` line at the top of the main file"))
        };
        if pol.host.is_none() && fixed & miss != miss {
            fixed |= miss;
            d = match &pol.declared {
                Some((_, at)) => d.fix(at.e, at.e, format!(", {name}")),
                None => {
                    let (at, after) = files.allow_room();
                    d.fix(at, at, if after { format!("\nallow {name}") } else { format!("allow {name}\n") })
                }
            };
        }
        errs.push(d);
    };
    // what needs a capability: bits, what it is, where; in the order of the source
    let mut uses: Vec<(u8, String, Span)> = vec![];
    for (path, sp) in &p.links {
        if !files.all[files.at(sp.s)].std {
            uses.push((FFI, format!("`link \"{path}\"`"), *sp));
        }
    }
    for f in p.funcs.iter() {
        let k = files.at(f.sp.s);
        if files.all[k].std {
            continue;
        }
        if f.ext.is_some() {
            if pol.host_at.is_some_and(|at| f.sp.s >= at) {
                continue;
            }
            uses.push((FFI, format!("`extern fn {}`", f.name), f.sp));
            continue;
        }
        let mut on = |e: &Expr| {
            let target = match &e.k {
                EK::Call(_, sp, args, Callee::User(i)) => Some((*i, *sp, args.first())),
                EK::Closure(i, _) | EK::Func(i) if *i != LAMBDA => Some((*i, e.sp, None)),
                EK::Call(_, sp, _, Callee::Builtin(b)) => {
                    let (bits, n) = match b {
                        B::ReadFile => (READ, "read_file"),
                        B::FileExists => (READ, "file_exists"),
                        B::WriteFile => (WRITE, "write_file"),
                        _ => (0, ""),
                    };
                    if bits != 0 {
                        uses.push((bits, format!("`{n}`"), *sp));
                    }
                    None
                }
                _ => None,
            };
            if let Some((i, sp, first)) = target {
                let g = &p.funcs[i];
                let m = &files.all[files.at(g.sp.s)];
                if m.std {
                    let name = g.name.rsplit('.').next().unwrap_or(&g.name);
                    let mut bits = needs(&m.path, name);
                    // an in-memory database touches no file
                    if m.path == "sqlite" && matches!(first.map(|a| &a.k), Some(EK::Str(s)) if s == ":memory:" || s.is_empty()) {
                        bits = 0;
                    }
                    if bits != 0 {
                        uses.push((bits, format!("`{}.{name}`", m.path), sp));
                    }
                }
            }
        };
        for s in &f.body {
            each_stmt_expr(s, &mut on);
        }
    }
    uses.sort_by_key(|u| u.2.s);
    for (bits, what, sp) in uses {
        need(bits, &what, sp, &mut errs);
    }
    errs
}

/// Calls `f` for every expression in `s`, inner ones too, without changing anything.
fn each_stmt_expr(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
    let block = |b: &[Stmt], f: &mut dyn FnMut(&Expr)| b.iter().for_each(|s| each_stmt_expr(s, f));
    match &s.k {
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => each_expr(e, f),
        SK::Assign(l, _, r) => {
            each_expr(l, f);
            each_expr(r, f);
        }
        SK::If(c, x, y) => {
            each_expr(c, f);
            block(x, f);
            block(y, f);
        }
        SK::While(c, x) => {
            each_expr(c, f);
            block(x, f);
        }
        SK::For(_, _, a, b, x, _) => {
            each_expr(a, f);
            each_expr(b, f);
            block(x, f);
        }
        SK::Each(_, _, e, x, _) => {
            each_expr(e, f);
            block(x, f);
        }
        SK::Match(m) => each_match(m, f),
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                each_expr(a, f);
                each_expr(b, f);
                block(body, f);
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| each_expr(&l.e, f)),
            Conc::Lock { m, body, .. } => {
                each_expr(m, f);
                block(body, f);
            }
        },
        SK::Return(None) | SK::Break | SK::Continue => {}
    }
}
fn each_match(m: &Match, f: &mut dyn FnMut(&Expr)) {
    each_expr(&m.on, f);
    for a in &m.arms {
        a.body.iter().for_each(|s| each_stmt_expr(s, f));
        if let Some(v) = &a.value {
            each_expr(v, f);
        }
    }
}
fn each_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.k {
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) | EK::Fun(_, x) | EK::Generic(_, x) => each_expr(x, f),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            each_expr(l, f);
            each_expr(r, f);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) | EK::Closure(_, a) => a.iter().for_each(|x| each_expr(x, f)),
        EK::CallFn(g, a) => {
            each_expr(g, f);
            a.iter().for_each(|x| each_expr(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|i| each_expr(&i.val, f)),
        EK::Map(v) => v.iter().for_each(|(k, x)| {
            each_expr(k, f);
            each_expr(x, f);
        }),
        EK::Match(m) => each_match(m, f),
        _ => {}
    }
}
