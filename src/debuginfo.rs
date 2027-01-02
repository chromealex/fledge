//! Debug builds (`fledge build -g`, spec/debugging.md): the C of cgen.rs with `#line` directives that point
//! at the .fdg files, locals and fields under their Fledge names, and types that name what an array, map or
//! enum holds, so that lldb and gdb step through Fledge source and tools/lldb/fledge.py shows the values.
use crate::ast::*;
use crate::fast::{blocks, exprs, match_of, parts};
use std::collections::HashSet;
use std::fmt::Write;

/// Where the files of a program are, for `#line`.
pub struct Debug {
    /// the line before each file (as in `Prog::files`) and its full path
    pub files: Vec<(usize, String)>,
}

impl Debug {
    /// The file and the line in it of a line of the program.
    pub fn place(&self, line: usize) -> (usize, &str) {
        let k = self.files.iter().rposition(|f| f.0 < line).unwrap_or(0);
        match self.files.get(k) {
            Some((start, path)) => (line - start, path),
            None => (line, "?"),
        }
    }
    /// A `#line` directive for a line of the program, on a line of its own.
    pub fn directive(&self, line: usize) -> String {
        let (l, f) = self.place(line);
        format!("#line {l} {}\n", c_quote(f))
    }
}

/// Where the code that has no Fledge line goes: the main function, wrappers. Debuggers step over it.
pub const NOWHERE: &str = "#line 1 \"<fledge>\"\n";

fn c_quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                o.push('\\');
                o.push(c)
            }
            '\n' => o.push_str("\\n"),
            _ => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The Fledge name of each local of `f`, where it has one.
pub fn local_names(f: &Func) -> Vec<Option<String>> {
    let mut names = vec![None; f.locals.len()];
    for (k, p) in f.params.iter().enumerate() {
        // functions of inline functions have the captured values first
        let k = k + f.nparams.saturating_sub(f.params.len());
        if k < names.len() {
            names[k] = Some(p.0.clone());
        }
    }
    fn set(names: &mut [Option<String>], id: usize, n: &str) {
        if id < names.len() && names[id].is_none() && n != "_" && n != STREAM && !n.starts_with('?') {
            names[id] = Some(n.to_string());
        }
    }
    fn expr(e: &Expr, names: &mut Vec<Option<String>>) {
        match &e.k {
            EK::Var(n, id) => set(names, *id, n),
            EK::Fun(ps, _) => ps.iter().for_each(|p| set(names, p.2, &p.0)),
            EK::Match(m) => {
                arms(m, names);
                expr(&m.on, names);
                for a in &m.arms {
                    block(&a.body, names);
                    a.value.iter().for_each(|x| expr(x, names));
                }
                return;
            }
            _ => {}
        }
        parts(e, &mut |x| expr(x, names));
    }
    // what the patterns bind; the bodies are for the caller, once: twice doubles the time with every level
    fn arms(m: &Match, names: &mut Vec<Option<String>>) {
        for a in &m.arms {
            let Some(vs) = a.pats.iter().find_map(|p| if let PK::Name(_, _, _, Some(v)) = &p.k { Some(v) } else { None }) else { continue };
            for (pos, id) in &a.binds {
                if let Some(v) = vs.get(*pos) {
                    set(names, *id, &v.0);
                }
            }
        }
    }
    fn block(b: &[Stmt], names: &mut Vec<Option<String>>) {
        for s in b {
            match &s.k {
                SK::Let(n, .., id) | SK::For(n, .., id) | SK::Each(n, .., id) => set(names, *id, n),
                _ => {}
            }
            if let Some(m) = match_of(s) {
                arms(m, names);
            }
            for (e, _) in exprs(s) {
                expr(e, names);
            }
            for b in blocks(s) {
                block(b, names);
            }
        }
    }
    block(&f.body, &mut names);
    names
}

const C_WORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while", "asm", "typeof", "bool", "true", "false", "alignas", "alignof", "noreturn", "thread_local", "static_assert",
    // macros of C libraries that a name could meet
    "stdin", "stdout", "stderr", "errno", "assert", "unix", "linux", "i386", "environ", "complex", "imaginary", "main", "mark", "tags",
];

/// A name that C takes as it is.
pub fn ident(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && n.bytes().all(is_word)
}

/// A C name for a Fledge name that clashes with nothing in `taken`, and is new there afterwards.
pub fn c_name(n: &str, taken: &mut HashSet<String>) -> String {
    let caps = n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let reserved = n.starts_with("__") || (n.starts_with('_') && n[1..].starts_with(|c: char| c.is_ascii_uppercase()));
    let fine = !C_WORDS.contains(&n) && !reserved && !n.starts_with("tn_") && !caps && !numbered(n);
    let mut s = if fine { n.to_string() } else { format!("{n}_") };
    let mut k = 2;
    while taken.contains(&s) || C_WORDS.contains(&s.as_str()) {
        s = format!("{n}_{k}");
        k += 1;
    }
    taken.insert(s.clone());
    s
}

/// A name like those of the C that cgen.rs makes: a letter or two and a number.
fn numbered(s: &str) -> bool {
    let d = s.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    d.len() < s.len() && s.len() - d.len() <= 3 && !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit() || c == b'_')
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// The names in a C text, without those after `.` and `->` (fields), in `#line`, and the locals `v<number>`.
pub fn idents(t: &str, out: &mut HashSet<String>) {
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'#' && t[i..].starts_with("#line ") {
            // the words of its path are no names
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if is_word(b[i]) && (i == 0 || !is_word(b[i - 1])) {
            let s = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            let w = &t[s..i];
            let member = (s >= 1 && b[s - 1] == b'.') || (s >= 2 && &b[s - 2..s] == b"->");
            if !member && !b[s].is_ascii_digit() && local_id(w).is_none() {
                out.insert(w.to_string());
            }
        } else {
            i += 1;
        }
    }
}

fn local_id(w: &str) -> Option<usize> {
    let d = w.strip_prefix('v')?;
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

/// The C of one function made readable for debuggers: `v<k>` becomes `names[k]`, each line gets the `#line`
/// of its statement, and the temporaries of cgen.rs are hidden from debuggers.
pub fn finish(text: &str, names: &[String]) -> String {
    let mut o = String::with_capacity(text.len() * 2);
    let mut cur: Option<&str> = None;
    let mut fresh = false; // the directive was the line before
    for line in text.split_inclusive('\n') {
        if line.starts_with("#line ") {
            cur = Some(line);
            fresh = true;
            o.push_str(line);
            continue;
        }
        if let (Some(d), false) = (cur, fresh) {
            o.push_str(d);
        }
        fresh = false;
        let line = hide(line, names);
        rename(&line, names, &mut o);
    }
    o
}

fn rename(line: &str, names: &[String], o: &mut String) {
    let b = line.as_bytes();
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if is_word(b[i]) && (i == 0 || !is_word(b[i - 1])) {
            let s = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            if let Some(k) = local_id(&line[s..i]) {
                if let Some(n) = names.get(k) {
                    o.push_str(&line[last..s]);
                    o.push_str(n);
                    last = i;
                }
            }
        } else if b[i] == b'"' {
            // string literals of the C: skip them
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    o.push_str(&line[last.min(line.len())..]);
}

/// A declaration of a temporary at the start of the line gets `__attribute__((nodebug))`, so that debuggers
/// show only the variables of the program.
fn hide<'a>(line: &'a str, names: &[String]) -> std::borrow::Cow<'a, str> {
    let mut t = line.trim_start();
    // `_Alignas(8) char b3[72];`
    if let Some(r) = t.strip_prefix("_Alignas(") {
        if let Some(k) = r.find(") ") {
            t = &r[k + 2..];
        }
    }
    let (lead, t) = match t.strip_prefix("for (") {
        Some(r) => (&line[..line.len() - t.len() + 5], r),
        None => (&line[..line.len() - t.len()], t),
    };
    let b = t.as_bytes();
    let word = |mut i: usize| {
        let s = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        (&t[s..i], i)
    };
    let (ty, mut i) = word(0);
    let typey = matches!(ty, "char" | "int" | "double" | "float" | "uint8_t" | "int8_t" | "_Bool") || ty.ends_with("_t") || ty.starts_with("tn_") || ty.starts_with("S_") || ty.starts_with("A_") || ty.starts_with("M_") || ty.starts_with("En") || (ty.len() > 1 && (ty.starts_with('E') || ty.starts_with('V') || ty.starts_with('c')) && ty[1..].starts_with(|c: char| c.is_ascii_digit()));
    if !typey {
        return line.into();
    }
    while i < b.len() && (b[i] == b' ' || b[i] == b'*') {
        i += 1;
    }
    let (name, j) = word(i);
    // locals that have a Fledge name stay; those the compiler made (`v<k>` still) go too
    let unnamed = local_id(name).is_some_and(|k| names.get(k).is_none_or(|n| n == name));
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) || (local_id(name).is_some() && !unnamed) || names.iter().any(|n| n == name) && !unnamed {
        return line.into();
    }
    let rest = t[j..].trim_start();
    if !(rest.starts_with('=') && !rest.starts_with("==") || rest.starts_with(';') || rest.starts_with('[')) {
        return line.into();
    }
    format!("{lead}__attribute__((nodebug)) {t}").into()
}

/// Codes for types inside the names of debug types, read back by tools/lldb/fledge.py: one letter for a
/// number, bool, str or C pointer; `A` and an item for an array, `M`, key and value for a map, `S`/`V`, the
/// length and the C name for a struct (behind a pointer, or a value), `E` and the number of an enum, then how
/// it is kept: `p` behind a pointer, `v` a value, `1`, `2` or `4` an integer of that many bytes.
pub fn code(p: &Prog, t: &Ty) -> String {
    match t {
        Ty::I8 => "a".into(),
        Ty::U8 => "h".into(),
        Ty::I16 => "s".into(),
        Ty::U16 => "t".into(),
        Ty::Int => "i".into(),
        Ty::U32 => "j".into(),
        Ty::Long => "l".into(),
        Ty::U64 => "m".into(),
        Ty::I128 => "n".into(),
        Ty::U128 => "o".into(),
        Ty::F32 => "f".into(),
        Ty::Float => "d".into(),
        Ty::Bool => "b".into(),
        Ty::Str => "z".into(),
        Ty::Arr(x) => format!("A{}", code(p, x)),
        Ty::Map(k, v) => format!("M{}{}", code(p, k), code(p, v)),
        Ty::Struct(i) => {
            let n = format!("S_{}", p.structs[*i].name);
            format!("{}{}{n}", if p.structs[*i].value { "V" } else { "S" }, n.len())
        }
        Ty::Enum(i, 0) if p.enums[*i].value => format!("E{i}v"),
        Ty::Enum(i, 0) => format!("E{i}p"),
        Ty::Enum(i, s) => format!("E{i}{s}"),
        Ty::Fn(..) => "F".into(),
        _ => "p".into(),
    }
}

/// The C definitions of debug types, in order, and the names that the C of the unit already uses.
#[derive(Default)]
pub struct Made {
    pub list: Vec<(String, String)>,
    pub taken: HashSet<String>,
}
impl Made {
    fn has(&self, n: &str) -> bool {
        self.list.iter().any(|m| m.0 == n)
    }
}

/// The C type of a variable, parameter or field of type `t` in a debug build, if it differs from `plain`:
/// an alias whose name says what is inside. Each alias that is used goes to `made`.
pub fn ty(p: &Prog, t: &Ty, made: &mut Made) -> Option<String> {
    let (name, of) = match t {
        Ty::Arr(_) | Ty::Map(..) => {
            for x in match t {
                Ty::Arr(x) => vec![&**x],
                Ty::Map(k, v) => vec![&**k, &**v],
                _ => unreachable!(),
            } {
                ty(p, x, made);
            }
            let c = code(p, t);
            (format!("{}_{}", &c[..1], &c[1..]), if c.starts_with('A') { "tn_arr" } else { "tn_map" })
        }
        Ty::Enum(i, 0) if p.enums[*i].value => {
            names_of(p, *i, made);
            return None;
        }
        Ty::Enum(i, 0) => {
            names_of(p, *i, made);
            (format!("En{i}"), "tn_enum")
        }
        // an enum without values is a C enum of the same size, so debuggers show the name of the variant
        Ty::Enum(i, s) if p.enums[*i].variants.is_empty() => (format!("En{i}_{s}"), ["", "uint8_t", "uint16_t", "", "int32_t"][*s as usize]),
        Ty::Enum(i, s) => {
            names_of(p, *i, made);
            let n = format!("En{i}_{s}");
            if !made.has(&n) {
                made.list.push((n.clone(), format!("typedef enum En{i}_names {n};\n_Static_assert(sizeof({n}) == {s}, \"{n}\");\n")));
            }
            return Some(n);
        }
        Ty::Bool => ("tn_bool".to_string(), "uint8_t"),
        Ty::Struct(i) if !p.structs[*i].value => return None,
        _ => return None,
    };
    if !made.has(&name) {
        made.list.push((name.clone(), format!("typedef {of} {name};\n")));
    }
    Some(if of.starts_with("tn_") { format!("{name} *") } else { name })
}

/// A C enum with the names of the variants of enum `i`, for the debugger: the names themselves where they
/// clash with nothing, else `En<i>__NAME`. Packed: an enum without values is kept in as many bytes.
fn names_of(p: &Prog, i: usize, made: &mut Made) {
    let n = format!("En{i}_names");
    let e = &p.enums[i];
    if made.has(&n) || e.variants.is_empty() {
        return;
    }
    let mut o = format!("enum __attribute__((packed)) {n} {{\n");
    for (k, v) in e.variants.iter().enumerate() {
        let caps = v.name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        let long = format!("En{i}__{}", v.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>());
        if ident(&v.name) && !caps && !numbered(&v.name) && !v.name.starts_with('_') && !v.name.starts_with("tn_") && !C_WORDS.contains(&v.name.as_str()) && made.taken.insert(v.name.clone()) {
            // a macro of a system header may have the name
            let _ = write!(o, "#ifndef {0}\n{0} = {k},\n#else\n{long} = {k},\n#endif\n", v.name);
        } else {
            let _ = writeln!(o, "{long} = {k},");
        }
    }
    // a variable of the type, so that the linker (dsymutil) keeps it with the debug information
    let _ = writeln!(o, "}};\nstatic __attribute__((used)) enum {n} tn_dbg_{n};");
    made.list.push((n, o));
    for v in &e.variants {
        for t in &v.tys {
            ty(p, t, made);
        }
    }
}

/// The C name of field `i` of a struct in a debug build: its own name, unless C reserves it.
pub fn field(s: &Struct, i: usize) -> String {
    let n = &s.fields[i].0;
    if !ident(n) {
        return format!("f{i}");
    }
    let bad = C_WORDS.contains(&n.as_str()) || n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') || numbered(n) || n == "pad";
    let mut c = n.clone();
    if bad {
        c.push('_');
        while s.fields.iter().any(|f| f.0 == c) {
            c.push('_');
        }
    }
    c
}

/// The aliases of all debug types of the program, see `ty`.
/// `runtime`: the C before them, whose names the variants of enums must not take.
pub fn typedefs(p: &Prog, runtime: &str) -> String {
    let mut made = Made::default();
    idents(runtime, &mut made.taken);
    for f in &p.funcs {
        for t in &f.locals {
            ty(p, t, &mut made);
        }
    }
    for s in &p.structs {
        for t in &s.tys {
            ty(p, t, &mut made);
        }
    }
    for i in 0..p.enums.len() {
        names_of(p, i, &mut made);
    }
    made.list.into_iter().map(|m| m.1).collect()
}
