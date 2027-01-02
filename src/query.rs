//! Answers about a program for agents, as short JSON (spec/agents.md): `fledge context`, `query`, `api`, `impact`,
//! `verify`, `fix --preview` and `spec --json`. `fledge mcp` (src/mcp.rs) gives the same answers.
//!
//! A path is a file, the program that starts there, or a folder, all programs in it. Each program is checked as
//! `fledge check` does it; definitions and uses of all of them are joined into one graph.
use crate::check::nearest;
use crate::diag::Span;
use crate::lexer::{Tok, T};
use crate::lsp::{obj, parse, s, J};
use crate::modules::Files;
use crate::outline;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const COMMANDS: &[&str] = &["context", "query", "api", "impact", "verify", "rename", "mcp"];
/// AGENTS.md for a new project (`fledge init`).
pub const AGENTS_TEMPLATE: &str = include_str!("agents_template.md");
/// The largest answer in bytes, unless `--max` says otherwise.
pub const MAX: usize = 20_000;
/// Files larger than this are not read.
const BIG: u64 = 8 << 20;

/// `fledge mcp`: only files below this folder (as a full path) are read, written or run.
pub static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// An answer, or a failure as the JSON of `die`.
pub type R = Result<J, J>;
pub fn err(code: &str, m: impl Into<String>) -> J {
    obj(vec![("ok", J::Bool(false)), ("errors", J::Arr(vec![obj(vec![("code", s(code)), ("message", s(m))])]))])
}
fn bad<X>(m: impl Into<String>) -> Result<X, J> {
    Err(err("FDG0000", m))
}
fn num(n: usize) -> J {
    J::Num(n as f64)
}

// ---------------------------------------------------------------- files

/// A path without `.` and `a/..`, and from the working folder if it is below it.
fn norm(p: &str) -> String {
    if p.starts_with('<') {
        return p.into();
    }
    let mut v: Vec<Component> = vec![];
    for c in Path::new(p).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(v.last(), Some(Component::Normal(_))) => drop(v.pop()),
            c => v.push(c),
        }
    }
    let full: PathBuf = v.iter().collect();
    let here = std::env::current_dir().ok().and_then(|d| full.strip_prefix(d).ok().or_else(|| full.strip_prefix(ROOT.get()?).ok()).map(Path::to_path_buf));
    let p = here.unwrap_or(full).to_string_lossy().into_owned();
    if cfg!(windows) { p.replace('\\', "/") } else { p }
}

/// Is this file or folder inside `ROOT`, links followed?
fn inside(p: &Path) -> bool {
    ROOT.get().is_none_or(|r| std::fs::canonicalize(p).is_ok_and(|f| f.starts_with(r)))
}

/// Check that `path` may be read, before anything opens it.
fn may(path: &str) -> Result<(), J> {
    let p = Path::new(path);
    // the same message for what is missing and what is outside: it does not tell what exists there
    if ROOT.get().is_some() && !inside(p) {
        return bad(format!("{path} is not in the project folder"));
    }
    let Ok(m) = std::fs::metadata(p) else { return bad(format!("there is no file or folder {path}")) };
    if !m.is_dir() && (!m.is_file() || m.len() > BIG) {
        return bad(format!("{path} is no ordinary file of at most {} MB", BIG >> 20));
    }
    if ROOT.get().is_some() && m.is_file() && p.extension().is_none_or(|e| e != "fdg") {
        return bad(format!("{path} is no .fdg file"));
    }
    Ok(())
}

/// May `fix` change this file? With a `ROOT` only what is really inside it, and never a package in `deps`.
fn writable(p: &Path) -> bool {
    let Some(root) = ROOT.get() else { return true };
    let Ok(full) = std::fs::canonicalize(p) else { return false };
    full.extension().is_some_and(|e| e == "fdg") && full.strip_prefix(root).is_ok_and(|r| !r.components().any(|c| c.as_os_str().eq_ignore_ascii_case("deps")))
}
/// Write all of `text` or nothing: into a new file beside it, which then takes its place.
fn replace(p: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    // a link stays a link
    let full = std::fs::canonicalize(p)?;
    let tmp = full.with_extension(format!("{}.tmp", std::process::id()));
    let write = || {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::set_permissions(&tmp, std::fs::metadata(&full)?.permissions())?;
        std::fs::rename(&tmp, &full)
    };
    let r = write();
    // not when the file was there before: then it is not ours
    if r.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::AlreadyExists) {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Read the program that starts in `path`. With a `ROOT`, its files are inside it or are packages.
fn read(path: &str) -> Result<Files, J> {
    read_over(path, &HashMap::new())
}
/// The same, with new texts for some files (by the path as `Files` shows it), as a rename makes them.
fn read_over(path: &str, over: &HashMap<String, String>) -> Result<Files, J> {
    may(path)?;
    let files = Files::read(path, over.clone()).map_err(|e| err("FDG0000", e))?;
    if ROOT.get().is_some() {
        let pkgs = std::fs::canonicalize(crate::pkg::home()).ok();
        for f in files.all.iter().filter(|f| !f.std) {
            let full = std::fs::canonicalize(&f.shown).unwrap_or_default();
            if !inside(Path::new(&f.shown)) && !pkgs.as_ref().is_some_and(|p| full.starts_with(p)) {
                return bad(format!("{path} uses {}, which is not in the project folder", f.shown));
            }
        }
    }
    Ok(files)
}

/// All .fdg files below a folder, without hidden folders, links, build output and vendored packages.
fn walk(dir: &Path, out: &mut Vec<String>) {
    let Ok(d) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<_> = d.flatten().collect();
    all.sort_by_key(|e| e.file_name());
    for e in all {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() && !name.starts_with('.') && !["target", "node_modules", "deps"].contains(&name.as_str()) {
            walk(&e.path(), out);
        } else if t.is_file() && name.ends_with(".fdg") {
            out.push(norm(&e.path().to_string_lossy()));
        }
    }
}

/// The programs of `path`: the file itself, or the files of a folder that no other one uses.
fn programs(path: &str) -> Result<Vec<Files>, J> {
    programs_over(path, &HashMap::new())
}
fn programs_over(path: &str, over: &HashMap<String, String>) -> Result<Vec<Files>, J> {
    if !Path::new(path).is_dir() {
        return Ok(vec![read_over(path, over)?]);
    }
    may(path)?;
    let mut names = vec![];
    walk(Path::new(path), &mut names);
    if names.is_empty() {
        return bad(format!("no .fdg files in {path}"));
    }
    let all: Vec<Files> = crate::modules::parallel(names, true, |n| read_over(&n, over).ok()).into_iter().flatten().collect();
    let used: HashSet<String> = all.iter().flat_map(|f| f.all[1..].iter().filter(|g| !g.std).map(|g| norm(&g.shown))).collect();
    let root = |f: &Files| !used.contains(&norm(&f.all[0].shown));
    // files that use each other in a circle have no first one: then all count
    if !all.iter().any(root) {
        return Ok(all);
    }
    Ok(all.into_iter().filter(root).collect())
}

// ---------------------------------------------------------------- the graph

#[derive(Debug)]
struct Def {
    file: usize,
    name: String,
    kind: &'static str,
    /// where its name is in the text of its file
    at: usize,
    /// its text, with attributes but without the comment above; empty for a field or variant
    from: usize,
    to: usize,
    /// a program that contains it
    program: usize,
}
struct Source {
    name: String,
    /// the path as `Files` shows it: the key of a new text
    shown: String,
    text: String,
    toks: Vec<Tok>,
    /// offsets of line starts
    lines: Vec<usize>,
    std: bool,
    /// by position
    defs: Vec<usize>,
    /// headers by the place of their first token; made when asked for
    heads: OnceLock<HashMap<usize, String>>,
}
struct Use {
    /// definition it is in, if any
    from: Option<usize>,
    to: usize,
    file: usize,
    line: usize,
    /// where it is in the text of its file
    s: usize,
    e: usize,
}
#[derive(Default)]
struct Graph {
    programs: Vec<String>,
    /// programs with errors: uses in them may be missing
    broken: Vec<String>,
    files: Vec<Source>,
    by_name: HashMap<String, usize>,
    defs: Vec<Def>,
    uses: Vec<Use>,
    /// a function of an interface and a function of an `impl` of it with the same name
    family: Vec<(usize, usize)>,
    /// the fields of short struct literals, `Point { x, y }`: file and place
    short: HashSet<(usize, usize)>,
}

fn p(t: &[Tok], k: usize, x: &str) -> bool {
    matches!(t.get(k), Some(Tok { t: T::P(q) | T::Kw(q), .. }) if *q == x)
}
/// The token after the bracket that closes the one at `k`.
fn close(t: &[Tok], mut k: usize) -> usize {
    let mut open = 0;
    while k < t.len() && t[k].t != T::Eof {
        match t[k].t {
            T::P("(" | "[" | "{") => open += 1,
            T::P(")" | "]" | "}") => open -= 1,
            _ => {}
        }
        k += 1;
        if open <= 0 {
            break;
        }
    }
    k
}
/// First token, token of the body's `{` (or the end) and the end of the item whose name is token `k`.
fn extent(t: &[Tok], k: usize, kind: &str) -> (usize, usize, usize) {
    let line = |mut j: usize| {
        while j > 0 && !t[j].nl {
            j -= 1;
        }
        j
    };
    let mut from = line(k);
    while from > 0 && p(t, line(from - 1), "@") {
        from = line(from - 1);
    }
    let block = matches!(kind, "fn" | "test" | "struct" | "enum" | "interface");
    let mut j = k + 1;
    while j < t.len() && t[j].t != T::Eof {
        if block && p(t, j, "{") && !p(t, j - 1, "->") {
            return (from, j, close(t, j));
        }
        // no body: `extern fn`, `const`, a variable
        if t[j].nl && !outline::continues(&t[j - 1]) && !matches!(&t[j].t, T::Id(w) if w == "requires" || w == "ensures") {
            break;
        }
        j = if p(t, j, "(") || p(t, j, "[") || p(t, j, "{") { close(t, j) } else { j + 1 };
    }
    (from, j, j)
}

impl Graph {
    /// The graph for a question about `name`: only the programs that have it, or all if none does, for the message.
    fn about(name: &str, path: &str) -> Result<Graph, J> {
        let g = Graph::new(path, word(name))?;
        if g.find(name).is_empty() && !word(name).is_empty() { Graph::new(path, "") } else { Ok(g) }
    }
    /// `need`: leave out programs whose text does not have this word.
    fn new(path: &str, need: &str) -> Result<Graph, J> {
        Graph::over(path, need, &HashMap::new())
    }
    /// The same with new texts for some files.
    fn over(path: &str, need: &str, over: &HashMap<String, String>) -> Result<Graph, J> {
        let mut g = Graph::default();
        for mut f in programs_over(path, over)? {
            if f.src.contains(need) {
                g.add(&mut f);
            }
        }
        Ok(g)
    }
    fn add(&mut self, files: &mut Files) {
        let program = self.programs.len();
        self.programs.push(norm(&files.all[0].shown));
        // `front` adds what `json.read` and the like need, so that the types after them are known
        if files.front().is_err() {
            self.broken.push(self.programs[program].clone());
        }
        let (prog, used) = files.analyse();
        // number of each file in the graph, and whether it is new there
        let mut map: Vec<(usize, bool)> = vec![];
        for (k, f) in files.all.iter().enumerate() {
            let name = if f.std { format!("<std>/{}", f.path) } else { norm(&f.shown) };
            if let Some(i) = self.by_name.get(&name) {
                map.push((*i, false));
                continue;
            }
            let text = files.src[f.base..f.end].to_string();
            let lines = std::iter::once(0).chain(text.match_indices('\n').map(|x| x.0 + 1)).collect();
            let toks = if Some(k) == files.derived { vec![] } else { outline::tokens(&text).unwrap_or_default() };
            self.files.push(Source { name: name.clone(), shown: f.shown.clone(), text, toks, lines, std: f.std, defs: vec![], heads: OnceLock::new() });
            self.by_name.insert(name, self.files.len() - 1);
            map.push((self.files.len() - 1, true));
        }

        let mut items: Vec<(Span, &'static str, String)> = vec![];
        let plain = |sp: Span| files.src.get(sp.s..sp.e).unwrap_or("").to_string();
        for f in prog.funcs.iter().filter(|f| !f.name.contains('[') || f.is_test) {
            items.push((f.sp, if f.is_test { "test" } else { "fn" }, if f.is_test { f.name.clone() } else { plain(f.sp) }));
        }
        items.extend(prog.gfuncs.iter().map(|f| (f.1.sp, "fn", plain(f.1.sp))));
        // not the struct that holds the variables of the modules inside the compiler
        for x in prog.structs.iter().filter(|x| !x.name.contains('[') && x.name != crate::ast::GLOBALS).chain(prog.gstructs.iter().map(|x| &x.1)) {
            items.push((x.sp, "struct", plain(x.sp)));
            items.extend(x.fields.iter().map(|f| (f.1, "field", format!("{}.{}", plain(x.sp), f.0))));
        }
        // before the enums: an interface is one too, inside the compiler
        for x in &prog.ifaces {
            items.push((x.sp, "interface", plain(x.sp)));
            items.extend(x.members.iter().map(|m| (m.f.sp, "fn", plain(m.f.sp))));
        }
        for e in prog.enums.iter().filter(|e| !e.name.is_empty()) {
            items.push((e.sp, "enum", plain(e.sp)));
            items.extend(e.variants.iter().map(|v| (v.sp, "variant", format!("{}.{}", plain(e.sp), v.name))));
        }
        items.extend(prog.consts.iter().map(|c| (c.sp, "const", plain(c.sp))));
        items.extend(prog.globals.iter().map(|c| (c.sp, if c.table { "const" } else { "var" }, plain(c.sp))));
        items.retain(|x| x.0.e > x.0.s && !x.2.is_empty());
        // a variable before the function that the compiler makes at its place
        items.sort_by_key(|x| (x.0.s, x.1 == "fn"));
        items.dedup_by_key(|x| x.0.s);
        // several: functions of one name for different types
        let mut ids: HashMap<(usize, String), Vec<usize>> = HashMap::new();
        for (sp, kind, name) in items {
            let k = files.at(sp.s);
            let (file, new) = map[k];
            let at = sp.s - files.all[k].base;
            let id = if new {
                let t = &self.files[file].toks;
                // not a token of the source: made by the compiler
                let Ok(tok) = t.binary_search_by_key(&at, |x| x.sp.s) else { continue };
                let (from, to) = match kind {
                    "field" | "variant" => (at, at),
                    _ => {
                        let (a, _, b) = extent(t, tok, kind);
                        (t[a].sp.s, t[b - 1].sp.e)
                    }
                };
                self.defs.push(Def { file, name: name.clone(), kind, at, from, to, program });
                self.files[file].defs.push(self.defs.len() - 1);
                self.defs.len() - 1
            } else {
                let defs = &self.files[file].defs;
                match defs.binary_search_by_key(&at, |d| self.defs[*d].at) {
                    Ok(i) => defs[i],
                    Err(_) => continue,
                }
            };
            if kind != "test" {
                ids.entry((k, name)).or_default().push(id);
            }
        }
        // the functions of an interface and those of its impls, which a rename changes together
        let def_at = |g: &Graph, sp: Span| {
            if sp.e <= sp.s || sp.e > files.src.len() {
                return None;
            }
            let k = files.at(sp.s);
            let (defs, at) = (&g.files[map[k].0].defs, sp.s - files.all[k].base);
            defs.binary_search_by_key(&at, |d| g.defs[*d].at).ok().map(|i| defs[i])
        };
        for im in &prog.impls {
            let Some(i) = im.of else { continue };
            for m in &prog.ifaces[i].members {
                let Some(a) = def_at(self, m.f.sp) else { continue };
                for f in im.fns.iter().filter_map(|f| prog.funcs.get(*f)).filter(|f| f.sp.e > f.sp.s && f.sp.e <= files.src.len() && files.src[f.sp.s..f.sp.e] == files.src[m.f.sp.s..m.f.sp.e]) {
                    if let Some(b) = def_at(self, f.sp) {
                        self.family.push((a, b));
                    }
                }
            }
        }
        for s in crate::lsp::short_fields(&prog) {
            let k = files.at(s);
            self.short.insert((map[k].0, s - files.all[k].base));
        }
        let members = crate::lsp::member_uses(files, &prog);
        let last = |n: &str| n.rsplit('.').next().unwrap().to_string();
        let mut named = vec![];
        for (n, sp, i) in prog.impls.iter().filter_map(|x| Some((&x.iface, x.isp, x.of?))) {
            named.push((sp, files.at(prog.ifaces[i].sp.s), last(n)));
        }
        for t in prog.gfuncs.iter().flat_map(|g| &g.0).chain(prog.gstructs.iter().flat_map(|g| &g.0)) {
            for (n, sp) in &t.cons {
                if let Some(i) = t.ifs.iter().map(|i| &prog.ifaces[*i]).find(|i| i.name == last(n)) {
                    named.push((*sp, files.at(i.sp.s), last(n)));
                }
            }
        }
        // the exact function where the checker knows it, else every one of the name
        let mut found: Vec<(Span, usize)> = vec![];
        for (sp, f) in crate::lsp::call_targets(&prog) {
            if f.e == f.s || f.e > files.src.len() {
                continue;
            }
            let k = files.at(f.s);
            let (defs, at) = (&self.files[map[k].0].defs, f.s - files.all[k].base);
            if let Ok(i) = defs.binary_search_by_key(&at, |d| self.defs[*d].at) {
                found.push((sp, defs[i]));
            }
        }
        let known: HashSet<(usize, usize)> = found.iter().map(|c| (c.0.s, c.0.e)).collect();
        for (sp, home, name) in used.into_iter().chain(members).chain(named) {
            let Some(to) = ids.get(&(home, name)) else { continue };
            if self.defs[to[0]].kind != "fn" || !known.contains(&(sp.s, sp.e)) {
                found.extend(to.iter().map(|d| (sp, *d)));
            }
        }
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        for (sp, to) in found {
            let k = files.at(sp.s);
            let (file, new) = map[k];
            if !new || files.all[k].std || Some(k) == files.derived || !seen.insert((sp.s, to)) {
                continue;
            }
            let off = sp.s - files.all[k].base;
            if self.defs[to].file == file && self.defs[to].at == off {
                continue; // the line that makes a variable
            }
            let u = Use { from: self.around(file, off), to, file, line: self.line(file, off), s: off, e: sp.e - files.all[k].base };
            self.uses.push(u);
        }
    }
    /// The definition this place is in.
    fn around(&self, file: usize, off: usize) -> Option<usize> {
        let defs = &self.files[file].defs;
        let n = defs.partition_point(|d| self.defs[*d].from <= off);
        // fields and variants, which are empty, stand between
        defs[..n].iter().rev().copied().find(|d| self.defs[*d].to > self.defs[*d].from).filter(|d| off < self.defs[*d].to)
    }
    fn line(&self, file: usize, off: usize) -> usize {
        self.files[file].lines.partition_point(|l| *l <= off)
    }
    fn text(&self, file: usize, line: usize) -> &str {
        let f = &self.files[file];
        f.text[f.lines[line - 1]..].lines().next().unwrap_or("").trim()
    }
    /// `shapes.area`
    fn full(&self, d: usize) -> String {
        format!("{}.{}", stem(&self.files[self.defs[d].file].name), self.defs[d].name)
    }
    /// The signature of a function, the fields of a struct, the line of anything else.
    fn head(&self, d: usize) -> String {
        let x = &self.defs[d];
        let f = &self.files[x.file];
        let Ok(k) = f.toks.binary_search_by_key(&x.at, |t| t.sp.s) else { return String::new() };
        if x.to == x.from {
            return f.text[x.at..].lines().next().unwrap_or("").split("//").next().unwrap_or("").trim().trim_end_matches([',', '}', ' ']).into();
        }
        let heads = f.heads.get_or_init(|| outline::items(&f.text).map(|v| v.1.into_iter().map(|i| (i.at, i.text)).collect()).unwrap_or_default());
        let (from, body, _) = extent(&f.toks, k, x.kind);
        // the header starts at `fn` or `struct`, which may follow `value` or an attribute
        if let Some(h) = (from..=k).find_map(|j| heads.get(&f.toks[j].sp.s)) {
            return h.clone();
        }
        outline::tidy(&f.text, &f.toks[from..body])
    }
    fn lines(&self, d: usize) -> String {
        let x = &self.defs[d];
        if x.to == x.from {
            return self.line(x.file, x.at).to_string();
        }
        let (a, b) = (self.line(x.file, x.from), self.line(x.file, x.to - 1));
        if a == b { a.to_string() } else { format!("{a}-{b}") }
    }
    fn shown(&self, d: usize) -> String {
        let x = &self.defs[d];
        if x.kind == "test" { format!("test {}", x.name) } else { x.name.clone() }
    }
    /// `"file"`, unless it is the file that the answer names at its top, and `"at"`.
    fn place(&self, v: &mut Vec<(&str, J)>, file: usize, top: usize, at: String) {
        if file != top {
            v.push(("file", s(self.files[file].name.clone())));
        }
        v.push(("at", s(at)));
    }
    fn entry(&self, d: usize, top: usize, head: bool) -> J {
        let x = &self.defs[d];
        let mut v = vec![("name", s(x.name.clone()))];
        self.place(&mut v, x.file, top, self.line(x.file, x.at).to_string());
        if head {
            v.push(("head", s(self.head(d))));
        }
        obj(v)
    }

    /// What `name` means: `area`, `shapes.area`, `Item.price`, the name of a test, or `shapes.fdg:12`.
    fn find(&self, name: &str) -> Vec<usize> {
        if let Some((f, l)) = name.rsplit_once(':') {
            if let Ok(l) = l.parse::<usize>() {
                let Some(&file) = self.by_name.get(&norm(f)) else { return vec![] };
                // the innermost: a function of an interface, not the interface
                return self.on(file, l, l).into_iter().max_by_key(|d| self.defs[*d].from).into_iter().collect();
            }
        }
        let path = name.trim_start_matches("./");
        let fits = |d: usize| {
            let x = &self.defs[d];
            if x.name == name {
                return !self.files[x.file].std;
            }
            let full = self.full(d);
            full == path || full.ends_with(path) && full[..full.len() - path.len()].ends_with('/')
        };
        let mut v: Vec<usize> = (0..self.defs.len()).filter(|d| fits(*d)).collect();
        // a function before a test of the same name
        if v.iter().any(|d| self.defs[*d].kind != "test") {
            v.retain(|d| self.defs[*d].kind != "test");
        }
        v
    }
    /// The definitions that the lines `a..=b` of a file touch; a field belongs to its struct.
    fn on(&self, file: usize, a: usize, b: usize) -> BTreeSet<usize> {
        let hit = |d: &&usize| {
            let x = &self.defs[**d];
            x.to > x.from && self.line(file, x.from) <= b && a <= self.line(file, x.to - 1)
        };
        self.files[file].defs.iter().filter(hit).copied().collect()
    }
    fn one(&self, name: &str) -> Result<usize, J> {
        let v = self.find(name);
        match v[..] {
            [d] => Ok(d),
            [] => {
                let all = self.defs.iter().filter(|d| !self.files[d.file].std).map(|d| d.name.as_str());
                let near = nearest(name, all).map_or(String::new(), |x| format!("; did you mean `{x}`?"));
                Err(err("FDG0005", format!("no definition `{name}` here{near}")))
            }
            _ => {
                let some = &v[..v.len().min(8)];
                let mut names: Vec<String> = some.iter().map(|d| self.full(*d)).collect();
                // the same name twice: only the line tells them apart
                if names.iter().collect::<HashSet<_>>().len() < names.len() {
                    names = some.iter().map(|d| format!("{}:{}", self.files[self.defs[*d].file].name, self.line(self.defs[*d].file, self.defs[*d].at))).collect();
                }
                let more = if v.len() > 8 { format!(" or {} more", v.len() - 8) } else { String::new() };
                Err(err("FDG0005", format!("{} definitions of `{name}`; write {}{more}", v.len(), names.join(" or "))))
            }
        }
    }
    /// The functions and tests that use `d`, with the lines.
    fn callers(&self, d: usize) -> BTreeMap<(usize, usize), BTreeSet<usize>> {
        let mut m: BTreeMap<_, BTreeSet<usize>> = BTreeMap::new();
        for u in self.uses.iter().filter(|u| u.to == d) {
            if let Some(f) = u.from.filter(|f| *f != d) {
                m.entry((self.defs[f].file, f)).or_default().insert(u.line);
            }
        }
        m
    }
    /// What the code of `d` uses. A struct comes with its fields, so these get no entries of their own.
    fn callees(&self, d: usize) -> BTreeSet<usize> {
        self.uses.iter().filter(|u| u.from == Some(d) && u.to != d && self.defs[u.to].to > self.defs[u.to].from).map(|u| u.to).collect()
    }
    /// Everything that reaches `from`, with the number of steps.
    fn reach(&self, from: &BTreeSet<usize>) -> BTreeMap<usize, usize> {
        let mut into: HashMap<usize, Vec<usize>> = HashMap::new();
        for u in &self.uses {
            if let Some(f) = u.from {
                into.entry(u.to).or_default().push(f);
            }
        }
        Self::distances(from, &into)
    }
    /// Follow checked references outwards. Like callees(), omit separate field and variant entries.
    fn dependencies(&self, d: usize, top: usize) -> Vec<J> {
        let mut edges: HashMap<usize, Vec<usize>> = HashMap::new();
        for u in &self.uses {
            if let Some(f) = u.from {
                let target = &self.defs[u.to];
                if target.to > target.from {
                    edges.entry(f).or_default().push(u.to);
                }
            }
        }
        let mut found: Vec<_> = Self::distances(&BTreeSet::from([d]), &edges).into_iter()
            .filter(|&(id, _)| id != d).map(|(id, steps)| (steps, id)).collect();
        found.sort_unstable();
        found.into_iter().map(|(steps, id)| self.step(id, top, steps)).collect()
    }
    fn step(&self, d: usize, top: usize, steps: usize) -> J {
        let J::Obj(mut e) = self.entry(d, top, false) else { unreachable!() };
        e.push(("steps".into(), num(steps)));
        J::Obj(e)
    }
    fn distances(from: &BTreeSet<usize>, into: &HashMap<usize, Vec<usize>>) -> BTreeMap<usize, usize> {
        let mut seen: BTreeMap<usize, usize> = from.iter().map(|d| (*d, 0)).collect();
        let mut todo: std::collections::VecDeque<usize> = from.iter().copied().collect();
        while let Some(d) = todo.pop_front() {
            let n = seen[&d] + 1;
            for &f in into.get(&d).into_iter().flatten() {
                if let std::collections::btree_map::Entry::Vacant(e) = seen.entry(f) {
                    e.insert(n);
                    todo.push_back(f);
                }
            }
        }
        seen
    }
    /// The tests that reach `from`, nearest first.
    fn tests(&self, from: &BTreeSet<usize>) -> Vec<usize> {
        let mut v: Vec<(usize, usize)> = self.reach(from).into_iter().filter(|x| self.defs[x.0].kind == "test").map(|x| (x.1, x.0)).collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    }
    /// `"partial"`: programs with errors, in which uses may be missing.
    fn partial(&self, v: &mut Vec<(&str, J)>) {
        if !self.broken.is_empty() {
            v.push(("partial", J::Arr(self.broken.iter().map(|b| s(b.clone())).collect())));
        }
    }
    /// The definition at the top of an answer: its file, and its fields.
    fn home(&self, d: usize) -> (usize, Vec<(&'static str, J)>) {
        let x = &self.defs[d];
        (x.file, vec![("name", s(x.name.clone())), ("kind", s(x.kind)), ("file", s(self.files[x.file].name.clone())), ("at", s(self.lines(d)))])
    }
}

/// `net/http.fdg` -> `net/http`, `<std>/json` -> `json`
fn stem(file: &str) -> &str {
    let f = file.strip_prefix("<std>/").unwrap_or(file);
    f.strip_suffix(".fdg").unwrap_or(f)
}
/// The word that a program must have for `name` to be in it, for `Graph::new`.
fn word(name: &str) -> &str {
    if name.contains([':', ' ']) { "" } else { name.rsplit('.').next().unwrap_or("") }
}

// ---------------------------------------------------------------- answers

fn ok(v: Vec<(&str, J)>) -> J {
    let mut all = vec![("ok", J::Bool(true))];
    all.extend(v);
    obj(all)
}
fn is_file(name: &str) -> bool {
    name.ends_with(".fdg") && Path::new(name).is_file()
}
fn caller(g: &Graph, top: usize, c: (&(usize, usize), &BTreeSet<usize>)) -> J {
    let mut v = vec![("name", s(g.shown(c.0 .1)))];
    g.place(&mut v, c.0 .0, top, c.1.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(","));
    obj(v)
}

pub fn context(name: &str, path: &str) -> R {
    if is_file(name) {
        return context_file(name, path);
    }
    let g = Graph::about(name, path)?;
    let d = g.one(name)?;
    let (top, mut v) = g.home(d);
    let x = &g.defs[d];
    if x.to == x.from {
        v.push(("head", s(g.head(d))));
    } else {
        let text = &g.files[top].text;
        v.push(("code", s(outline::comment_above(text, x.from) + &text[x.from..x.to])));
        let needs: Vec<J> = g.callees(d).into_iter().map(|n| g.entry(n, top, true)).collect();
        if !needs.is_empty() {
            v.push(("needs", J::Arr(needs)));
        }
    }
    let callers = g.callers(d);
    let list = |test: bool| J::Arr(callers.iter().filter(|c| (g.defs[c.0 .1].kind == "test") == test).map(|c| if test { g.entry(c.0 .1, top, false) } else { caller(&g, top, c) }).collect());
    v.push(("callers", list(false)));
    v.push(("tests", list(true)));
    g.partial(&mut v);
    Ok(ok(v))
}
fn context_file(name: &str, path: &str) -> R {
    may(name)?;
    let me = norm(name);
    let mut g = Graph::new(path, "").unwrap_or_default();
    if !g.by_name.contains_key(&me) {
        g = Graph::new(name, "")?;
    }
    let k = g.by_name[&me];
    let f = &g.files[k];
    let text = outline::outline(&f.text).map_err(|d| err(d.code, format!("{name}, line {}: {}", d.span.line, d.msg)))?;
    let by: BTreeSet<&str> = g.files.iter().enumerate().filter(|(i, _)| *i != k).filter(|(i, _)| g.uses.iter().any(|u| u.file == *i && g.defs[u.to].file == k)).map(|x| x.1.name.as_str()).collect();
    let tests = f.defs.iter().filter(|d| g.defs[**d].kind == "test").count();
    let mut v = vec![("file", s(me)), ("outline", s(text)), ("used_by", J::Arr(by.into_iter().map(s).collect())), ("tests", num(tests))];
    g.partial(&mut v);
    Ok(ok(v))
}

pub const QUERIES: &[&str] = &["defs", "uses", "callers", "callees", "dependencies", "tests", "type"];
pub fn query(what: &str, name: &str, path: &str) -> R {
    if what == "type" {
        return type_at(name);
    }
    let Some(what) = QUERIES.iter().copied().find(|q| *q == what) else {
        return bad(format!("there is no query `{what}`; there are {}", QUERIES.join(", ")));
    };
    let g = Graph::about(name, path)?;
    if what == "defs" {
        let mut defs = g.find(name);
        if defs.is_empty() {
            defs.push(g.one(name)?);
        }
        let one = |d: usize| {
            let mut v = g.home(d).1;
            v.push(("head", s(g.head(d))));
            obj(v)
        };
        let mut v = vec![("defs", J::Arr(defs.into_iter().map(one).collect()))];
        g.partial(&mut v);
        return Ok(ok(v));
    }
    let d = g.one(name)?;
    let (top, mut v) = g.home(d);
    let list: Vec<J> = match what {
        "uses" => {
            // one entry for each line
            let lines: BTreeMap<(&str, usize), &Use> = g.uses.iter().filter(|u| u.to == d).map(|u| ((g.files[u.file].name.as_str(), u.line), u)).collect();
            let one = |u: &Use| {
                let mut v = vec![];
                g.place(&mut v, u.file, top, u.line.to_string());
                if let Some(f) = u.from {
                    v.push(("in", s(g.shown(f))));
                }
                v.push(("text", s(g.text(u.file, u.line))));
                obj(v)
            };
            lines.into_values().map(one).collect()
        }
        "callers" => g.callers(d).iter().map(|c| caller(&g, top, c)).collect(),
        "dependencies" => g.dependencies(d, top),
        "callees" => g.callees(d).into_iter().map(|t| g.entry(t, top, true)).collect(),
        _ => g.tests(&BTreeSet::from([d])).into_iter().map(|t| g.entry(t, top, false)).collect(),
    };
    v.push((what, J::Arr(list)));
    g.partial(&mut v);
    Ok(ok(v))
}

/// `FILE:LINE:COL` (1-based; a tab is one column) as a file and an offset in its text.
fn spot(place: &str) -> Result<(String, usize, String), J> {
    let usage = || bad(format!("`{place}` is no place; write FILE:LINE:COL, such as main.fdg:12:9"));
    let mut it = place.rsplitn(3, ':');
    let (Some(c), Some(l), Some(file)) = (it.next(), it.next(), it.next()) else { return usage() };
    let (Ok(l), Ok(c)) = (l.parse::<usize>(), c.parse::<usize>()) else { return usage() };
    if l == 0 || c == 0 {
        return usage();
    }
    may(file)?;
    let text = std::fs::read_to_string(file).map_err(|e| err("FDG0000", format!("cannot read {file}: {e}")))?;
    let Some(line) = text.split_inclusive('\n').nth(l - 1) else { return bad(format!("{file} has no line {l}")) };
    let start = line.as_ptr() as usize - text.as_ptr() as usize;
    let Some((i, _)) = line.char_indices().nth(c - 1) else { return bad(format!("line {l} of {file} has no column {c}")) };
    Ok((file.to_string(), start + i, text))
}
/// `fledge query type FILE:LINE:COL`: what stands there, its type, and where it is defined.
fn type_at(place: &str) -> R {
    let (file, off, text) = spot(place)?;
    let broken = read(&file)?.front().is_err();
    let Some(a) = crate::lsp::Analysis::new(&file, &HashMap::new()) else { return bad(format!("cannot check {file}")) };
    let Some((kind, sp, ty, head, def)) = a.describe(off) else {
        return Err(err("FDG0005", format!("nothing with a type at {place}")));
    };
    let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|x| x.0 + 1)).collect();
    let pos = |o: usize, t: &str| {
        let l = lines.partition_point(|x| *x <= o);
        format!("{l}:{}", t[lines[l - 1]..o].chars().count() + 1)
    };
    let mut v = vec![("file", s(norm(&file))), ("at", s(pos(sp.s, &text))), ("text", s(text.get(sp.s..sp.e).unwrap_or(""))), ("kind", s(kind))];
    if let Some(t) = ty {
        v.push(("type", s(t)));
    }
    if let Some(h) = head {
        v.push(("head", s(h)));
    }
    if let Some((f, o, std)) = def {
        let at = if std {
            None
        } else if norm(&f) == norm(&file) {
            Some(pos(o, &text))
        } else {
            std::fs::read_to_string(&f).ok().map(|t| {
                let lines: Vec<usize> = std::iter::once(0).chain(t.match_indices('\n').map(|x| x.0 + 1)).collect();
                let l = lines.partition_point(|x| *x <= o);
                format!("{l}:{}", t[lines[l - 1]..o.min(t.len())].chars().count() + 1)
            })
        };
        let mut d = vec![("file", s(if std { f } else { norm(&f) }))];
        if let Some(at) = at {
            d.push(("at", s(at)));
        }
        v.push(("def", obj(d)));
    }
    if broken {
        v.push(("partial", J::Arr(vec![s(norm(&file))])));
    }
    Ok(ok(v))
}

// ---------------------------------------------------------------- rename

fn ident(w: &str) -> bool {
    let mut c = w.chars();
    c.next().is_some_and(|c| c.is_alphabetic() || c == '_') && c.all(|c| c.is_alphanumeric() || c == '_') && !crate::lexer::KEYWORDS.contains(&w)
}
/// Where `word` stands as a whole word in `text[s..e]`: tokens first, the text where there are none (inside `$"{..}"`).
fn word_in(f: &Source, s: usize, e: usize, word: &str) -> Vec<usize> {
    let a = f.toks.partition_point(|t| t.sp.s < s);
    let v: Vec<usize> = f.toks[a..].iter().take_while(|t| t.sp.e <= e).filter(|t| matches!(&t.t, T::Id(w) if w == word)).map(|t| t.sp.s).collect();
    if !v.is_empty() {
        return v;
    }
    let part = f.text.get(s..e.min(f.text.len())).unwrap_or("");
    let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    part.match_indices(word).filter(|(i, _)| edge(part[..*i].chars().next_back()) && edge(part[i + word.len()..].chars().next())).map(|(i, _)| s + i).collect()
}
/// `fledge rename NAME NEW [PATH] [--write]`: change the name of a definition and of every checked use of it.
/// Nothing is written unless all programs are as correct as before and every use still reaches it.
pub fn rename(name: &str, new: &str, path: &str, write: bool) -> R {
    if !ident(new) {
        return bad(format!("`{new}` is no name"));
    }
    // all programs, to compare with all of them after the change
    let g = Graph::new(path, "")?;
    let d = g.one(name)?;
    let x = &g.defs[d];
    let (_, mut v) = g.home(d);
    let old = x.name.rsplit('.').next().unwrap_or(&x.name).to_string();
    let refuse = |m: String| Err(err("FDG0000", m));
    if x.kind == "test" {
        return refuse("a test is named by its text; change that text".into());
    }
    if old == new {
        return refuse(format!("`{name}` is already called `{new}`"));
    }
    if g.files[x.file].std || !writable(Path::new(&g.files[x.file].shown)) || g.files[x.file].shown.starts_with('@') {
        return refuse(format!("`{name}` is in {}, which is not changed here", g.files[x.file].name));
    }
    if old == "main" && x.kind == "fn" {
        return refuse("`main` is where a program starts".into());
    }
    // a function of an interface goes with those of its impls
    let mut all = BTreeSet::from([d]);
    loop {
        let more: Vec<usize> = g.family.iter().filter(|(a, b)| all.contains(a) != all.contains(b)).map(|(a, b)| if all.contains(a) { *b } else { *a }).collect();
        if more.is_empty() {
            break;
        }
        all.extend(more);
    }
    // every place, the definitions and the uses, by file: how long the old text is, and the new one
    let mut at: BTreeMap<usize, BTreeMap<usize, (usize, String)>> = BTreeMap::new();
    let plain = || (old.len(), new.to_string());
    for &t in &all {
        let y = &g.defs[t];
        let f = &g.files[y.file];
        if f.std || !writable(Path::new(&f.shown)) || f.shown.starts_with('@') {
            return refuse(format!("`{name}` goes with {} in {}, which is not changed here", g.full(t), f.name));
        }
        match word_in(f, y.at, y.at + old.len(), &old)[..] {
            [o] => drop(at.entry(y.file).or_default().insert(o, plain())),
            _ => return refuse(format!("cannot find the name of `{}` in its file", g.full(t))),
        }
        // `extern fn` without `= "name"` calls the C function of its own name
        let toks = &f.toks[f.toks.partition_point(|t| t.sp.s < y.from)..f.toks.partition_point(|t| t.sp.e <= y.to)];
        if let (true, Some(e)) = (y.kind == "fn" && toks.iter().any(|t| t.sp.s < y.at && matches!(&t.t, T::Id(w) if w == "extern")) && !toks.iter().any(|t| t.t == T::P("=")), toks.last()) {
            at.entry(y.file).or_default().insert(e.sp.e, (0, format!(" = \"{old}\"")));
        }
    }
    let uses: BTreeSet<(usize, usize, usize)> = g.uses.iter().filter(|u| all.contains(&u.to)).map(|u| (u.file, u.s, u.e)).collect();
    for &(file, us, ue) in &uses {
        let found = word_in(&g.files[file], us, ue, &old);
        // the name itself, or the last of `a.b.name`; a call of another function of the same name comes after it
        let Some(&o) = found.iter().find(|o| **o == us).or(found.first()) else {
            // `Red` is a use of `Color`, too, but only the call of a function changes with the name
            if x.kind != "fn" {
                continue;
            }
            return refuse(format!("`{name}` is used in {} line {} where its name is not written (an operator or an interface); rename it by hand", g.files[file].name, g.line(file, us)));
        };
        // `Point { x, y }`: the field and the value have one name, and only one of them gets a new one
        let text = match (g.short.contains(&(file, o)), x.kind) {
            (true, "field") => format!("{new}: {old}"),
            (true, _) => format!("{old}: {new}"),
            _ => new.to_string(),
        };
        at.entry(file).or_default().insert(o, (old.len(), text));
    }
    let mut over: HashMap<String, String> = HashMap::new();
    let mut edits = vec![];
    let mut places = 0;
    for (&file, offs) in &at {
        let f = &g.files[file];
        if f.std || !writable(Path::new(&f.shown)) || f.shown.starts_with('@') {
            return refuse(format!("`{name}` is used in {}, which is not changed here", f.name));
        }
        let mut text = String::with_capacity(f.text.len());
        let mut end = 0;
        for (&o, (len, x)) in offs {
            text.push_str(&f.text[end..o]);
            text.push_str(x);
            end = o + len;
            places += (*len > 0) as usize;
        }
        text.push_str(&f.text[end..]);
        for (l, a, b) in hunks(&f.text, &text) {
            let l = if a.len() > 1 { format!("{l}-{}", l + a.len() - 1) } else { l.to_string() };
            edits.push(obj(vec![("file", s(f.name.clone())), ("at", s(l)), ("old", s(a.join("\n"))), ("new", s(b.join("\n")))]));
        }
        over.insert(f.shown.clone(), text);
    }
    v.push(("new", s(new)));
    if all.len() > 1 {
        // the others: the interface's function and the impls'
        let with = all.iter().filter(|t| **t != d).map(|t| {
            let y = &g.defs[*t];
            obj(vec![("file", s(g.files[y.file].name.clone())), ("at", s(g.line(y.file, y.at).to_string()))])
        });
        v.push(("with", J::Arr(with.collect())));
    }
    v.push(("renamed", num(places)));
    // check the result: no program gets errors, and the uses are the same
    let h = Graph::over(path, "", &over)?;
    let before: BTreeSet<&String> = g.broken.iter().collect();
    let worse: Vec<&String> = h.broken.iter().filter(|b| !before.contains(b)).collect();
    let mut errors = None;
    if let Some(p) = worse.first() {
        let mut files = read_over(p, &over)?;
        let e = match files.front() {
            Ok(prog) => files.certain(&prog),
            Err(e) => e,
        };
        errors = Some(parse(&crate::diag::report(&files, &e)).unwrap_or(J::Null).get("errors").clone());
    } else {
        // where each definition is now, and whether it has the same uses
        let count = |g: &Graph, d: usize| g.uses.iter().filter(|u| u.to == d).map(|u| (u.file, u.line)).collect::<BTreeSet<_>>().len();
        let lost = h.uses.len() != g.uses.len()
            || all.iter().any(|&t| {
                let y = &g.defs[t];
                let (less, more) = at[&y.file].range(..y.at).fold((0, 0), |(a, b), (_, (len, x))| (a + len, b + x.len()));
                let now = y.at + more - less;
                let file = h.by_name.get(&g.files[y.file].name).copied();
                let e = file.and_then(|f| h.files[f].defs.iter().copied().find(|e| h.defs[*e].at == now));
                e.is_none_or(|e| count(&h, e) != count(&g, t))
            });
        if lost {
            return refuse(format!("after renaming `{name}` to `{new}` other code would mean another definition, or this one would lose uses; choose another name"));
        }
    }
    v.push(("written", J::Bool(write && errors.is_none())));
    v.push(("edits", J::Arr(edits)));
    if let Some(e) = errors {
        v.push(("errors", e));
        let mut all = vec![("ok", J::Bool(false))];
        all.extend(v);
        return Ok(obj(all));
    }
    if write {
        let mut names: Vec<&String> = over.keys().collect();
        names.sort();
        for f in names {
            replace(f, &over[f]).map_err(|e| err("FDG0000", format!("cannot write {f}: {e}")))?;
        }
    }
    g.partial(&mut v);
    Ok(ok(v))
}

/// Is this file under a folder `internal`, which only its own module or package may use?
fn internal(path: &str) -> bool {
    Path::new(path).parent().is_some_and(|p| p.components().any(|c| c.as_os_str() == "internal"))
}
/// The headers other files can use: no `use`, `allow` and `link` lines, no `main`.
fn headers(text: &str, docs: bool) -> Result<Vec<String>, J> {
    let (_, items) = outline::items(text).map_err(|d| err(d.code, format!("line {}: {}", d.span.line, d.msg)))?;
    let skip = |t: &str| ["use ", "allow ", "link ", "fn main()"].iter().any(|w| t.starts_with(w));
    Ok(items.into_iter().filter(|i| !skip(&i.text)).map(|i| if docs { i.doc + &i.text } else { i.text }).collect())
}
/// The name a header defines.
fn named(h: &str) -> &str {
    let h = h.trim_start_matches("extern ").trim_start_matches("value ");
    let h = h.split_once(' ').map_or("", |x| x.1);
    &h[..h.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(h.len())]
}
fn load(f: &str) -> Result<String, J> {
    may(f)?;
    std::fs::read_to_string(f).map_err(|e| err("FDG0000", format!("cannot read {f}: {e}")))
}
pub fn api(what: &str, docs: bool) -> R {
    let list = |v: Vec<String>| J::Arr(v.into_iter().map(J::Str).collect());
    let file = if is_file(what) { Some(what.to_string()) } else { Some(format!("{what}.fdg")).filter(|f| Path::new(f).is_file()) };
    if let Some(f) = file {
        let mut v = vec![("file", s(norm(&f)))];
        if internal(&norm(&f)) {
            v.push(("internal", J::Bool(true)));
        }
        v.push(("api", list(headers(&load(&f)?, docs)?)));
        return Ok(ok(v));
    }
    if let Some(m) = crate::stdlib::get(what) {
        // names that its page does not describe are internal (spec/stability.md)
        let described = |n: &str| {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            m.spec.match_indices(n).any(|(i, _)| {
                let (before, after) = (m.spec[..i].chars().last().unwrap_or(' '), m.spec[i + n.len()..].chars().next().unwrap_or(' '));
                !word(before) && !word(after) && (after == '(' || matches!(before, '.' | '`') || n.starts_with(|c: char| c.is_uppercase()))
            })
        };
        let code = |h: &str| h.lines().find(|l| !l.starts_with("//")).map_or(String::new(), |l| named(l).to_string());
        let all = headers(m.src, docs)?.into_iter().filter(|h| described(&code(h))).collect();
        return Ok(ok(vec![("module", s(what)), ("api", list(all)), ("page", s(format!("fledge spec {what}")))]));
    }
    if Path::new(what).is_dir() {
        may(what)?;
        let mut names = vec![];
        walk(Path::new(what), &mut names);
        let base = norm(what);
        let mut mods = vec![];
        for n in names {
            let rel = if base.is_empty() { n.clone() } else { n.strip_prefix(&format!("{base}/")).unwrap_or(&n).to_string() };
            if internal(&rel) {
                continue;
            }
            // a file that cannot be read as Fledge has no headers to show
            if let Some(h) = load(&n).and_then(|t| headers(&t, docs)).ok().filter(|h| !h.is_empty()) {
                mods.push((stem(&rel).to_string(), list(h)));
            }
        }
        return Ok(ok(vec![("folder", s(what)), ("modules", J::Obj(mods))]));
    }
    let near = nearest(what, crate::stdlib::MODULES.iter().map(|m| m.name)).map_or(String::new(), |n| format!("; did you mean `{n}`?"));
    bad(format!("there is no file, folder or standard module `{what}`{near}"))
}

/// Files and their changed lines (in the new text) of a unified diff.
pub fn diff_lines(diff: &str) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = vec![];
    let (mut line, mut old, mut new) = (0usize, 0usize, 0usize);
    let mut on = false;
    for l in diff.lines() {
        if old + new > 0 {
            // inside a hunk; its header says how many lines follow
            let first = l.as_bytes().first();
            if on && matches!(first, Some(b'+' | b'-')) {
                out.last_mut().unwrap().1.push(line.max(1));
            }
            if !matches!(first, Some(b'-' | b'\\')) {
                line += 1;
                new = new.saturating_sub(1);
            }
            if !matches!(first, Some(b'+' | b'\\')) {
                old = old.saturating_sub(1);
            }
        } else if let Some(f) = l.strip_prefix("+++ ") {
            let f = f.split('\t').next().unwrap().trim();
            let f = f.strip_prefix("b/").unwrap_or(f);
            on = f.ends_with(".fdg");
            if on {
                out.push((norm(f), vec![]));
            }
        } else if let Some(h) = l.strip_prefix("@@ -") {
            let mut w = h.split(' ');
            let range = |t: Option<&str>| -> Option<(usize, usize)> {
                let t = t?;
                let (a, n) = t.split_once(',').unwrap_or((t, "1"));
                Some((a.parse().ok()?, n.parse().ok()?))
            };
            if let (Some((_, o)), Some((a, n))) = (range(w.next()), range(w.next().and_then(|x| x.strip_prefix('+')))) {
                // a hunk that only removes names the line before it
                (line, old, new) = (if n == 0 { a + 1 } else { a }, o, n);
            }
        }
    }
    out
}

/// What was changed: names and files, or a diff.
pub enum Changed {
    Names(Vec<String>),
    Diff(String),
}
impl Graph {
    fn changed(&self, c: &Changed) -> Result<BTreeSet<usize>, J> {
        let mut set = BTreeSet::new();
        match c {
            Changed::Names(v) => {
                for n in v {
                    match self.by_name.get(&norm(n)) {
                        Some(f) if n.ends_with(".fdg") => set.extend(self.files[*f].defs.iter().filter(|d| self.defs[**d].to > self.defs[**d].from)),
                        _ => drop(set.insert(self.one(n)?)),
                    }
                }
            }
            Changed::Diff(d) => {
                for (f, lines) in diff_lines(d) {
                    if let Some(&file) = self.by_name.get(&f) {
                        lines.into_iter().for_each(|l| set.extend(self.on(file, l, l)));
                    }
                }
            }
        }
        Ok(set)
    }
}
pub fn impact(c: &Changed, path: &str) -> R {
    let g = Graph::new(path, "")?;
    let set = g.changed(c)?;
    let top = usize::MAX;
    let reach = g.reach(&set);
    let mut hit: Vec<(usize, usize)> = reach.iter().map(|(d, n)| (*n, *d)).filter(|x| x.0 > 0 && g.defs[x.1].kind != "test").collect();
    hit.sort();
    let mains: BTreeSet<&str> = reach.keys().filter(|d| g.defs[**d].name == "main").map(|d| g.files[g.defs[*d].file].name.as_str()).collect();
    let mut v = vec![
        ("changed", J::Arr(set.iter().map(|d| g.entry(*d, top, false)).collect())),
        ("affected", J::Arr(hit.into_iter().map(|(n, d)| g.step(d, top, n)).collect())),
        ("tests", J::Arr(g.tests(&set).into_iter().map(|t| g.entry(t, top, false)).collect())),
        ("programs", J::Arr(mains.into_iter().map(s).collect())),
    ];
    g.partial(&mut v);
    Ok(ok(v))
}

// ---------------------------------------------------------------- verify

pub struct Verify<'a> {
    pub path: &'a str,
    pub changed: Option<Changed>,
    /// run tests; else the answer only says which ones to run
    pub run: bool,
    /// the capabilities that tests get, whatever the `allow` lines of their program say
    pub host: Option<String>,
    /// seconds for the tests of one program
    pub timeout: u64,
}
/// Add `"file"` to findings of the main file, and leave out those that another program gave too.
fn collect(list: &mut Vec<J>, j: &J, main: &str) {
    for e in j.arr() {
        let J::Obj(mut e) = e.clone() else { continue };
        match e.iter_mut().find(|x| x.0 == "file") {
            Some((_, J::Str(f))) => *f = norm(f),
            _ => e.insert(0, ("file".into(), s(main))),
        }
        let e = J::Obj(e);
        if !list.contains(&e) {
            list.push(e);
        }
    }
}
pub fn verify(o: &Verify) -> R {
    let (mut errs, mut warns, mut unformatted, mut broken) = (vec![], vec![], BTreeSet::new(), HashSet::new());
    let mut g = Graph::default();
    for files in &mut programs(o.path)? {
        let main = norm(&files.all[0].shown);
        let found = match files.front() {
            Ok(prog) => files.certain(&prog),
            Err(e) => e,
        };
        let text = match found {
            e if e.is_empty() => format!("{{\"ok\":true{}}}", crate::diag::warnings(files)),
            e => {
                broken.insert(main.clone());
                crate::diag::report(files, &e)
            }
        };
        let j = parse(&text).map_err(|e| err("FDG0000", e))?;
        collect(&mut errs, j.get("errors"), &main);
        collect(&mut warns, j.get("warnings"), &main);
        for (k, f) in files.all.iter().enumerate() {
            if !f.std && Some(k) != files.derived && !f.path.starts_with('@') && std::fs::read_to_string(&f.shown).is_ok_and(|t| crate::fmt::format(&t) != t) {
                unformatted.insert(norm(&f.shown));
            }
        }
        g.add(files);
    }
    let all: Vec<usize> = (0..g.defs.len()).filter(|d| g.defs[*d].kind == "test" && !g.files[g.defs[*d].file].std).collect();
    let chosen: Vec<usize> = match &o.changed {
        Some(c) => g.tests(&g.changed(c)?),
        None => all.clone(),
    };
    let mut good = errs.is_empty() && unformatted.is_empty();
    let mut tests = vec![("selected", num(chosen.len())), ("of", num(all.len()))];
    if o.run {
        let (mut passed, mut failed, mut skipped) = (0, vec![], 0);
        for (i, main) in g.programs.iter().enumerate() {
            let mine: Vec<&Def> = chosen.iter().map(|d| &g.defs[*d]).filter(|d| d.program == i).collect();
            if mine.is_empty() {
                continue;
            }
            if broken.contains(main) {
                skipped += mine.len(); // it does not compile
                continue;
            }
            let only = mine.iter().map(|d| format!("{}:{}", g.files[d.file].name, g.line(d.file, d.at))).collect();
            match run_tests(main, only, o) {
                Ok(j) => {
                    passed += j.get("passed").num().unwrap_or(0.0) as usize;
                    collect(&mut failed, j.get("tests"), main);
                    // an error of the whole program
                    collect(&mut failed, j.get("errors"), main);
                }
                Err(e) => failed.push(obj(vec![("file", s(main.clone())), ("error", s(e))])),
            }
        }
        good &= failed.is_empty() && skipped == 0;
        tests.push(("passed", num(passed)));
        tests.push(("failed", J::Arr(failed)));
        if skipped > 0 {
            tests.push(("skipped", num(skipped)));
        }
    } else {
        tests.push(("not_run", J::Arr(chosen.iter().map(|d| g.entry(*d, usize::MAX, false)).collect())));
    }
    let mut v = vec![("ok", J::Bool(good)), ("programs", num(g.programs.len())), ("errors", J::Arr(errs))];
    if !warns.is_empty() {
        v.push(("warnings", J::Arr(warns)));
    }
    v.push(("unformatted", J::Arr(unformatted.into_iter().map(J::Str).collect())));
    v.push(("tests", obj(tests)));
    Ok(obj(v))
}

/// `fledge test` in a process of its own, which is stopped after the timeout: tests may crash or never end.
fn run_tests(main: &str, only: Vec<String>, o: &Verify) -> Result<J, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = Command::new(exe);
    c.arg("test").arg("--only").arg(only.join(","));
    if let Some(h) = &o.host {
        c.arg("--ci").arg("--host-allow").arg(h);
    }
    // `./` keeps a name that starts with `-` from being an option
    c.arg(if Path::new(main).is_absolute() { main.to_string() } else { format!("./{main}") });
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot start the tests: {e}"))?;
    let mut out = child.stdout.take().unwrap();
    // the report is the last line; what the tests print comes before it
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut keep, mut buf) = (vec![], [0u8; 65536]);
        while let Ok(n @ 1..) = out.read(&mut buf) {
            keep.extend_from_slice(&buf[..n]);
            if keep.len() > 8 << 20 {
                keep.drain(..keep.len() - (4 << 20));
            }
        }
        let _ = tx.send(keep);
    });
    let end = std::time::Instant::now() + std::time::Duration::from_secs(o.timeout);
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(st) => break st,
            None if std::time::Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the tests did not end in {} s", o.timeout));
            }
            None => std::thread::sleep(std::time::Duration::from_millis(2)),
        }
    };
    let keep = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or_default();
    let text = String::from_utf8_lossy(&keep);
    let last = text.trim_end().lines().last().unwrap_or("");
    // output without a line break at its end stands in front of the report
    let last = if last.starts_with("{\"ok\":") { last } else { last.find("{\"ok\":").map_or("", |i| &last[i..]) };
    parse(last).map_err(|_| format!("the tests stopped without a report ({status})"))
}

/// Is the test at `sp` one of `only`, a list of FILE:LINE? For `fledge test --only`.
pub fn chosen(files: &Files, sp: Span, only: &[String]) -> bool {
    let f = &files.all[files.at(sp.s)];
    let at = format!("{}:{}", norm(&f.shown), sp.line - f.line);
    only.iter().any(|o| *o == at || o.rsplit_once(':').is_some_and(|(p, l)| format!("{}:{l}", norm(p)) == at))
}

// ---------------------------------------------------------------- fix

/// Apply the fixes of errors and warnings until none is left: how many, and the new texts of changed files.
pub fn fixes(read: &dyn Fn(&HashMap<String, String>) -> Files) -> (usize, HashMap<String, String>) {
    let mut n = 0;
    let mut changed = HashMap::new();
    // fixing one error can reveal the next, so repeat until nothing changes
    for _ in 0..50 {
        let mut files = read(&changed);
        // errors, and the warnings that have a fix
        let errs = match files.front() {
            Ok(prog) => files.certain(&prog),
            Err(e) => e,
        };
        let mut fixes: Vec<_> = errs.into_iter().chain(files.warns.drain(..)).filter_map(|e| e.fix).collect();
        // the files of fetched packages stay as their hash says
        fixes.retain(|f| !files.all[files.at(f.s)].path.starts_with('@'));
        if fixes.is_empty() {
            break;
        }
        fixes.sort_by_key(|f| (f.s, f.e));
        let mut fixes = fixes.into_iter().peekable();
        let before = n;
        for part in files.all.iter().filter(|f| !f.std) {
            let src = &files.src;
            let mut end = part.base;
            let mut res = String::new();
            let mut k = 0;
            while let Some(f) = fixes.next_if(|f| f.s <= part.end) {
                if f.s < end || (k > 0 && f.s == end && f.e == f.s) {
                    continue; // overlaps the previous fix; handled next round
                }
                res.push_str(&src[end..f.s]);
                res.push_str(&f.text);
                end = f.e;
                k += 1;
            }
            res.push_str(&src[end..part.end]);
            if k > 0 && res != src[part.base..part.end] {
                n += k;
                changed.insert(part.shown.clone(), res);
            }
        }
        if n == before {
            break;
        }
    }
    (n, changed)
}
/// The lines that differ: first old line, old lines, new lines.
fn hunks<'a>(a: &'a str, b: &'a str) -> Vec<(usize, Vec<&'a str>, Vec<&'a str>)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let head = a.iter().zip(&b).take_while(|x| x.0 == x.1).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|x| x.0 == x.1).count();
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if x.len() * y.len() > 4_000_000 {
        return vec![(head + 1, x.to_vec(), y.to_vec())];
    }
    // longest common subsequence
    let w = y.len() + 1;
    let mut l = vec![0u32; (x.len() + 1) * w];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            l[i * w + j] = if x[i] == y[j] { l[(i + 1) * w + j + 1] + 1 } else { l[(i + 1) * w + j].max(l[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out: Vec<(usize, Vec<&str>, Vec<&str>)> = vec![];
    let mut open = false;
    while i < x.len() || j < y.len() {
        if i < x.len() && j < y.len() && x[i] == y[j] {
            (i, j, open) = (i + 1, j + 1, false);
            continue;
        }
        if !open {
            out.push((head + i + 1, vec![], vec![]));
            open = true;
        }
        let h = out.last_mut().unwrap();
        if j >= y.len() || i < x.len() && l[(i + 1) * w + j] >= l[i * w + j + 1] {
            h.1.push(x[i]);
            i += 1;
        } else {
            h.2.push(y[j]);
            j += 1;
        }
    }
    out
}
/// What `fledge fix` would do; `write`: and do it. `format`: also `fledge fmt` of the files of the program.
pub fn fix(path: &str, write: bool, format: bool, set: &dyn Fn(&mut Files)) -> R {
    read(path)?;
    let load = |c: &HashMap<String, String>| {
        let mut f = Files::read(path, c.clone()).unwrap();
        set(&mut f);
        f
    };
    let (n, mut changed) = fixes(&load);
    if format {
        for f in load(&changed).all.iter().filter(|f| !f.std && !f.path.starts_with('@')) {
            let old = changed.get(&f.shown).cloned().or_else(|| std::fs::read_to_string(&f.shown).ok()).unwrap_or_default();
            let new = crate::fmt::format(&old);
            if new != old {
                changed.insert(f.shown.clone(), new);
            }
        }
    }
    changed.retain(|f, _| writable(Path::new(f)));
    let mut names: Vec<&String> = changed.keys().collect();
    names.sort();
    let mut edits = vec![];
    for f in names {
        let old = std::fs::read_to_string(f).map_err(|e| err("FDG0000", format!("cannot read {f}: {e}")))?;
        for (at, a, b) in hunks(&old, &changed[f]) {
            let at = if a.len() > 1 { format!("{at}-{}", at + a.len() - 1) } else { at.to_string() };
            edits.push(obj(vec![("file", s(norm(f))), ("at", s(at)), ("old", s(a.join("\n"))), ("new", s(b.join("\n")))]));
        }
        if write {
            replace(f, &changed[f]).map_err(|e| err("FDG0000", format!("cannot write {f}: {e}")))?;
        }
    }
    let mut files = load(&changed);
    let left = match files.front() {
        Ok(prog) => Some(files.certain(&prog)).filter(|e| !e.is_empty()),
        Err(e) => Some(e),
    };
    let left = left.map(|e| parse(&crate::diag::report(&files, &e)).unwrap_or(J::Null).get("errors").clone());
    let mut v = vec![("ok", J::Bool(left.is_none())), ("fixed", num(n)), ("written", J::Bool(write)), ("edits", J::Arr(edits))];
    if let Some(e) = left {
        v.push(("errors", e));
    }
    Ok(obj(v))
}

// ---------------------------------------------------------------- spec

/// About how many tokens a text costs.
fn tokens(t: &str) -> J {
    num(t.len() / 4)
}
const CORE: &str = include_str!("../SPEC.md");
/// A page in sections, or one section of it; without a name the list of pages.
pub fn spec(name: Option<&str>, section: Option<&str>) -> R {
    use crate::stdlib::{FROM, MODULES, TOPICS};
    let Some(name) = name else {
        let page = |n: &str, t: &str| obj(vec![("page", s(n)), ("title", s(t.lines().find(|l| !l.is_empty()).unwrap_or("").trim_start_matches(['#', ' ']))), ("tokens", tokens(t))]);
        let mut v = vec![page("core", CORE)];
        v.extend(TOPICS.iter().map(|t| page(t.0, t.1)));
        v.extend(MODULES.iter().map(|m| page(m.name, m.spec)));
        v.extend(FROM.iter().map(|f| page(&format!("from-{}", f.0[0]), f.1)));
        return Ok(ok(vec![("pages", J::Arr(v))]));
    };
    let text = match name {
        "core" => Some(CORE.to_string()),
        n => n.strip_prefix("from-").and_then(crate::stdlib::from_page).map(String::from).or_else(|| crate::stdlib::page(n)),
    };
    let Some(text) = text else {
        let all = TOPICS.iter().map(|t| t.0).chain(MODULES.iter().map(|m| m.name));
        let near = nearest(name, all).map_or(String::new(), |n| format!("; did you mean `{n}`?"));
        return bad(format!("there is no page `{name}`{near}"));
    };
    // the parts between `## ` headings, not those inside ``` blocks
    let (mut parts, mut code) = (vec![(String::new(), String::new())], false);
    for l in text.split_inclusive('\n') {
        code ^= l.starts_with("```");
        match l.strip_prefix("## ").filter(|_| !code) {
            Some(t) => parts.push((t.trim().into(), String::new())),
            None => parts.last_mut().unwrap().1 += l,
        }
    }
    parts.retain(|x| !x.0.is_empty() || !x.1.trim().is_empty());
    if let Some(want) = section {
        let low = want.to_lowercase();
        let hit = parts.iter().find(|x| x.0.to_lowercase() == low).or_else(|| parts.iter().find(|x| x.0.to_lowercase().contains(&low)));
        let Some((t, x)) = hit else {
            let all: Vec<&str> = parts.iter().filter(|x| !x.0.is_empty()).map(|x| x.0.as_str()).collect();
            return bad(format!("page `{name}` has no section `{want}`; it has: {}", all.join(", ")));
        };
        return Ok(ok(vec![("page", s(name)), ("section", s(t.clone())), ("text", s(x.trim()))]));
    }
    let parts = parts.into_iter().map(|(t, x)| obj(vec![("section", s(t)), ("text", s(x.trim()))])).collect();
    Ok(ok(vec![("page", s(name)), ("sections", J::Arr(parts))]))
}

// ---------------------------------------------------------------- output

/// Characters that change how text looks without being seen (direction marks, zero width, tags) are shown as
/// `<U+202E>`: source text goes to readers who must see what is there.
fn visible(t: &str) -> String {
    let hidden = |c: char| matches!(c as u32, 0x7f..=0x9f | 0xad | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff | 0xfff9..=0xfffb | 0xe0000..=0xe0fff);
    if !t.contains(hidden) {
        return t.into();
    }
    t.chars().map(|c| if hidden(c) { format!("<U+{:04X}>", c as u32) } else { c.into() }).collect()
}
fn clean(j: &mut J) {
    match j {
        J::Str(t) => *t = visible(t),
        J::Arr(v) => v.iter_mut().for_each(clean),
        J::Obj(v) => v.iter_mut().for_each(|x| {
            x.0 = visible(&x.0);
            clean(&mut x.1)
        }),
        _ => {}
    }
}
fn size(j: &J) -> usize {
    let mut o = String::new();
    j.write(&mut o);
    o.len()
}
/// The larger half of a list or text goes; how many entries or bytes that were. 0: nothing left to cut.
fn halve(j: &mut J) -> usize {
    match j {
        J::Arr(a) => a.split_off(a.len() / 2).len(),
        J::Obj(a) => a.split_off(a.len() / 2).len(),
        J::Str(t) => {
            let mut n = t.len() / 2;
            while !t.is_char_boundary(n) {
                n -= 1;
            }
            t.split_off(n).len()
        }
        _ => 0,
    }
}
/// The answer as text of about `max` bytes at most: the largest lists and texts are cut, and `"omitted"` says how
/// many entries of a list or bytes of a text are missing.
pub fn text(mut j: J, max: usize) -> String {
    clean(&mut j);
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    while size(&j) > max {
        let J::Obj(v) = &mut j else { break };
        let Some((k, x)) = v.iter_mut().max_by_key(|x| size(&x.1)).filter(|x| size(&x.1) > 64) else { break };
        let n = halve(x);
        if n == 0 {
            break;
        }
        *left.entry(k.clone()).or_default() += n;
    }
    if let (J::Obj(v), false) = (&mut j, left.is_empty()) {
        v.push(("omitted".into(), J::Obj(left.into_iter().map(|(k, n)| (k, num(n))).collect())));
    }
    let mut o = String::new();
    j.write(&mut o);
    o
}

/// On a stack of its own, as programs may nest deeply; a crash of the checker becomes an error.
pub fn guarded(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|sc| {
        let t = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(sc, f);
        match t.map(|t| t.join()) {
            Ok(Ok(r)) => r,
            _ => bad("the compiler failed on this program; please report it"),
        }
    })
}

// ---------------------------------------------------------------- command line

pub const HELP: &str = "Questions about a program, answers as JSON (fledge spec agents).
PATH is a file, or a folder with all programs in it; the working folder if left out.

  fledge context NAME|FILE|FILE:LINE [PATH]   code, what it needs, callers, tests; of a file: its headers
  fledge query defs|uses|callers|callees|dependencies|tests NAME [PATH]
  fledge query type FILE:LINE:COL             what stands there, its type, where it is defined
  fledge api [--docs] MODULE|FILE|FOLDER      public headers
  fledge rename NAME NEW [PATH] [--write]     a checked rename: the edits; --write saves them
  fledge impact NAME|FILE... [--in PATH]      what a change reaches, and its tests
  git diff | fledge impact - [--in PATH]      the same for a diff
  fledge verify [PATH] [--changed NAME|FILE|-]... [--timeout SECONDS]
                                              check, formatting and tests; --changed: only the tests it reaches
  fledge mcp [--root DIR] [--allow-write] [--allow-run]   the same as an MCP server
  --max BYTES                                 limit of the answer (20000)";

/// The commands of COMMANDS except `mcp`. The exit code.
pub fn cli(cmd: &str, args: &[String]) -> i32 {
    let mut args: Vec<String> = args.to_vec();
    if args.iter().any(|a| a == "--help") {
        println!("{HELP}");
        return 0;
    }
    let mut max = MAX;
    let r = answer(cmd, &mut args, &mut max);
    finish(r, max)
}
/// Take the option `n` and its value out of `args`.
pub fn value(args: &mut Vec<String>, n: &str) -> Result<Option<String>, J> {
    let Some(i) = args.iter().position(|a| a == n) else { return Ok(None) };
    if i + 1 >= args.len() {
        return bad(format!("{n} needs a value"));
    }
    args.remove(i);
    Ok(Some(args.remove(i)))
}
fn answer(cmd: &str, args: &mut Vec<String>, max: &mut usize) -> R {
    if let Some(m) = value(args, "--max")? {
        *max = m.parse().or_else(|_| bad("--max needs a number of bytes"))?;
    }
    let inside = value(args, "--in")?;
    let timeout = value(args, "--timeout")?.map_or(Ok(120), |t| t.parse().or_else(|_| bad("--timeout needs a number of seconds")))?;
    let mut changed = vec![];
    while let Some(c) = value(args, "--changed")? {
        changed.push(c);
    }
    let docs = args.iter().position(|a| a == "--docs").map(|i| args.remove(i)).is_some();
    let write = cmd == "rename" && args.iter().position(|a| a == "--write").map(|i| args.remove(i)).is_some();
    if let Some(o) = args.iter().find(|a| a.starts_with("--")) {
        return bad(format!("unknown option {o}; see fledge {cmd} --help"));
    }
    let change = |v: Vec<String>| -> Result<Changed, J> {
        if v != ["-"] {
            return Ok(Changed::Names(v));
        }
        let mut d = vec![];
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut d).map_err(|e| err("FDG0000", e.to_string()))?;
        Ok(Changed::Diff(String::from_utf8_lossy(&d).into_owned()))
    };
    let a = &*args;
    let path = |i: usize| a.get(i).map_or(".", |x| x.as_str());
    match (cmd, a.len()) {
        ("context", 1 | 2) => guarded(|| context(&a[0], path(1))),
        ("query", 2 | 3) => guarded(|| query(&a[0], &a[1], path(2))),
        ("api", 1) => guarded(|| api(&a[0], docs)),
        ("rename", 2 | 3) => guarded(|| rename(&a[0], &a[1], path(2), write)),
        ("impact", 1..) => {
            let c = change(a.to_vec())?;
            guarded(|| impact(&c, inside.as_deref().unwrap_or(".")))
        }
        ("verify", 0 | 1) => {
            let changed = if changed.is_empty() { None } else { Some(change(changed)?) };
            guarded(|| verify(&Verify { path: path(0), changed, run: true, host: None, timeout }))
        }
        _ => bad(format!("wrong arguments; see fledge {cmd} --help")),
    }
}
/// Print an answer. The exit code: 0, 1 for `"ok":false`, 2 when the command itself failed.
pub fn finish(r: R, max: usize) -> i32 {
    let (j, code) = match r {
        Ok(j) => {
            let code = (j.get("ok") != &J::Bool(true)) as i32;
            (j, code)
        }
        Err(j) => {
            let code = if j.get("errors").arr().first().is_some_and(|e| e.get("code").str() == Some("FDG0000")) { 2 } else { 1 };
            (j, code)
        }
    };
    println!("{}", text(j, max));
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diffs() {
        let d = "--- a/x.fdg\n+++ b/x.fdg\n@@ -1,3 +1,3 @@\n a\n-b\n+c\n d\n@@ -9,1 +8,0 @@\n-gone\n--- a/y.txt\n+++ b/y.txt\n@@ -1 +1 @@\n-a\n+b\n";
        assert_eq!(diff_lines(d), vec![("x.fdg".to_string(), vec![2, 2, 9])]);
        assert_eq!(hunks("a\nb\nc\nd", "a\nx\nc\nd\ne"), vec![(2, vec!["b"], vec!["x"]), (5, vec![], vec!["e"])]);
        assert!(hunks("a", "a").is_empty());
    }
    #[test]
    fn output() {
        assert_eq!(visible("a\u{202e}b"), "a<U+202E>b");
        let t = text(obj(vec![("ok", J::Bool(true)), ("v", J::Arr((0..1000).map(num).collect()))]), 200);
        assert!(t.len() < 260 && t.contains("\"omitted\":{\"v\":"), "{t}");
        assert_eq!(norm("./a/../b/c.fdg"), "b/c.fdg");
    }
}
