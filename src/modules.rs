//! Programs of several files: reads the files, follows `use`, and joins them.
//!
//! All files stand one after the other in one text, the main file first, and spans count from its start. So a
//! span says which file it is in, and nothing else has to carry a file around. Lines count through in the same way:
//! a runtime error finds its file in a table only when it happens, and the code of a program is as fast as that of
//! a single file.
use crate::ast::*;
use crate::check::{misspelt, nearest};
use crate::diag::{Diag, Fix, Span};
use crate::lexer::{self, Tok, KEYWORDS, T};
use crate::parser::Parser;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Use {
    /// how this file calls the other one
    pub name: String,
    /// where it is: `net/http`
    pub path: String,
    /// None when there is no such file
    pub file: Option<usize>,
}
pub struct File {
    /// `net/http`, from the folder of the main file
    pub path: String,
    /// for messages
    pub shown: String,
    /// where its text starts and ends in `Files::src`
    pub base: usize,
    pub end: usize,
    /// lines of the files before it
    pub line: usize,
    pub uses: Vec<Use>,
    /// a standard module, built into the compiler
    pub std: bool,
    /// end of the `use` lines at its top: offset and line
    head: (usize, usize),
    /// where a new `use` line goes: offset, and whether it follows another one
    room: (usize, bool),
    errs: Vec<Diag>,
    /// `allow` lines at its top: the list after `allow`, and where that list is
    allow: Vec<(String, Span)>,
}
/// The name of `main` of a file that is not the main file.
pub const OTHER_MAIN: &str = "other main";
/// The function that `objc.sel("literal")` calls: a name no program can write.
pub const SEL_LITERAL: &str = "objc sel literal";

pub struct Files {
    pub all: Vec<File>,
    pub src: String,
    folder: PathBuf,
    /// contents that replace those on disk
    changed: HashMap<String, String>,
    /// files may come from the disk; false: only from `changed` (the C function fledge_shader)
    disk: bool,
    by_path: HashMap<String, usize>,
    /// the file that derive.rs made, if any
    pub derived: Option<usize>,
    /// what the checker told src/shader/lower.rs, for when the program is made again
    lanes: std::sync::Mutex<crate::shader::lower::Found>,
    /// FDG2xxx: things that work but may not be what was meant
    pub warns: Vec<Diag>,
    /// the packages of fledge.lock (EXPERIMENTAL, spec/packages.md); their files have paths `@ID/NAME`
    pkgs: Option<crate::pkg::Packages>,
    /// capabilities: the `allow` lines of the main file, and what --allow or the host adds (src/caps.rs)
    pub caps: crate::caps::Policy,
    /// which contracts are checked (spec/contracts.md): 0 none (`--no-contracts`), 1 only `requires` (release
    /// builds), 2 all
    pub contracts: u8,
    /// Only the GPU backends follow (`fledge shader`): the functions of the shader prelude are declared without
    /// bodies, which only the CPU runs, and are not checked.
    pub gpu: bool,
    /// Only the functions of standard modules that the program can call are read (src/lean.rs): for
    /// `run --interpret`. `front` turns it off when there is any error, and starts again.
    pub lean: bool,
    /// The program becomes machine code, by `run`, `test` or `build`: the nodes of its linked structures are freed where
    /// that is proven (src/linear.rs). The interpreter does not do this.
    pub frees: Option<fn(&mut Prog) -> Vec<usize>>,
}

/// The package a path belongs to: `@geom/shapes` is in `geom`.
fn owner(path: &str) -> Option<&str> {
    path.strip_prefix('@').and_then(|p| p.split_once('/')).map(|x| x.0)
}

/// The folder whose code may use the file `path`: the one that holds its innermost `internal` folder, so `shapes` for
/// `shapes/internal/area` and `` for `internal/area`. None for a file that all may use. Any case counts, because
/// some file systems find `internal` by the name `Internal`.
fn inner(path: &str) -> Option<&str> {
    let dirs = path.strip_prefix("./").unwrap_or(path).rsplit_once('/')?.0;
    let mut end = dirs.len();
    loop {
        let start = dirs[..end].rfind('/').map_or(0, |i| i + 1);
        if dirs[start..end].eq_ignore_ascii_case("internal") {
            return Some(dirs[..start].trim_end_matches('/'));
        }
        end = start.checked_sub(1)?;
    }
}
/// May the file `from` use the file `path`? Code in an `internal` folder is for the files in the folder that holds
/// it, at any depth, and for the module of that folder's name: shapes/internal/area.fdg for shapes.fdg and shapes/*.
/// One at the top of a program or package is for all of that program or package.
fn visible(from: &str, path: &str) -> bool {
    let Some(dir) = inner(path) else { return true };
    let from = from.strip_prefix("./").unwrap_or(from);
    owner(from) == owner(path) && (dir.is_empty() || from.strip_prefix(dir).is_some_and(|r| r.is_empty() || r.starts_with('/')))
}

/// Run `f` on each item, on all cores if `many`. The results are in order.
/// `--time`: the phases of `front` print their times to standard error.
pub static TIME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Prints the time since `t` for `what` if `--time` was given, and starts the next phase.
pub fn phase(what: &str, t: &mut std::time::Instant) {
    if TIME.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("  {what}: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    *t = std::time::Instant::now();
}

pub fn parallel<X: Send, Y: Send>(items: Vec<X>, many: bool, f: impl Fn(X) -> Y + Sync) -> Vec<Y> {
    parallel_with(items, many, || (), |_, x| f(x))
}
/// The same; each thread starts with `state()` and gives it to `f`.
pub fn parallel_with<S, X: Send, Y: Send>(items: Vec<X>, many: bool, state: impl Fn() -> S + Sync, f: impl Fn(&mut S, X) -> Y + Sync) -> Vec<Y> {
    let threads = if many { std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len()) } else { 1 };
    if threads < 2 {
        let mut s = state();
        return items.into_iter().map(|x| f(&mut s, x)).collect();
    }
    // each thread takes the next item by a counter: one lock for all items made the threads wait for each
    // other when items are small, as the functions of a large program are
    let n = items.len();
    let slots: Vec<Mutex<Option<X>>> = items.into_iter().map(|x| Mutex::new(Some(x))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let scope = crate::cfg::scope();
    let work = || crate::cfg::within(scope.clone(), || {
        let (mut done, mut s) = (vec![], state());
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= n {
                return done;
            }
            let x = slots[i].lock().unwrap().take().unwrap();
            done.push((i, f(&mut s, x)));
        }
    });
    let mut all = std::thread::scope(|s| {
        // as in clif.rs: this thread works too, and nested expressions need a large stack
        let spawn = |_| std::thread::Builder::new().stack_size(8 << 20).spawn_scoped(s, work).ok();
        let others: Vec<_> = (1..threads).filter_map(spawn).collect();
        let mut all = work();
        for t in others {
            all.extend(t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        all
    });
    all.sort_unstable_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && !KEYWORDS.contains(&s)
}
fn is_path(s: &str) -> bool {
    s.split('/').all(|p| !(cfg!(windows) && crate::pkg::is_device(p)) && p.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') && p.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')))
}
fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

/// `use PATH` or `use PATH as NAME`
fn plain_use(line: &str) -> Option<(&str, Option<&str>)> {
    let w: Vec<&str> = line.split_whitespace().collect();
    match w.as_slice() {
        ["use", p] if is_path(p) => Some((p, None)),
        ["use", p, "as", n] if is_path(p) => Some((p, Some(n))),
        _ => None,
    }
}
/// `allow net, read:./data`: a line of capabilities (src/caps.rs). Not `allow = 1` or `allow(x)`.
fn is_allow(line: &str) -> bool {
    line.strip_prefix("allow").is_some_and(|r| r.starts_with([' ', '\t']) && r.trim_start().starts_with(|c: char| c.is_ascii_lowercase()))
}
fn without_comment(line: &str) -> &str {
    line.find("//").filter(|i| !line[..*i].contains('"')).map_or(line, |i| &line[..i]).trim()
}

/// Does this source define `name` (`fn name`, `struct name`, ...) for other files?
fn defines(src: &str, name: &str) -> bool {
    defines_kind(src, name, &["fn", "struct", "enum", "const"])
}
fn defines_kind(src: &str, name: &str, kinds: &[&str]) -> bool {
    src.lines().any(|l| {
        let l = l.trim_start();
        let l = if kinds.contains(&"fn") { l.strip_prefix("extern ").map_or(l, |r| r.trim_start()) } else { l };
        let rest = l.split_once(' ').filter(|x| kinds.contains(&x.0)).map(|x| x.1.trim_start());
        rest.and_then(|r| r.strip_prefix(name)).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    })
}
fn is_builtin(n: &str) -> bool {
    BUILTINS.iter().any(|b| b.0 == n)
}

/// What a line in the style of another language can mean: files with their names, and the items it names in
/// the one file. `*` stands for all items. The first that fits what exists is right.
type Meaning = (Vec<(String, Option<String>)>, Vec<String>);

fn foreign(line: &str) -> Option<Vec<Meaning>> {
    let line = line.trim_end_matches(';').trim_end();
    let line = line.strip_prefix("pub ").unwrap_or(line);
    let (word, _) = line.split_once([' ', '\t', '"', '<'])?;
    let rest = line[word.len()..].trim();
    if word != "#include" && rest.len() == line.len() - word.len() {
        return None; // no space in between
    }
    // `shapes`, `"./net/http.h"`, `net.http`, `crate::shapes` as a path
    let path = |t: &str| -> Option<String> {
        let t = t.trim();
        let quoted = t.len() > 2 && (t.starts_with('"') && t.ends_with('"') || t.starts_with('\'') && t.ends_with('\'') || t.starts_with('<') && t.ends_with('>'));
        let mut t = if quoted { t[1..t.len() - 1].to_string() } else { t.to_string() };
        while let Some(x) = ["./", "crate::", "self::", "."].iter().find_map(|p| t.strip_prefix(p)) {
            t = x.to_string();
        }
        for end in [".fdg", ".hpp", ".h", ".cpp", ".c", ".js", ".ts", ".py", ".rs"] {
            if let Some(x) = t.strip_suffix(end).filter(|_| quoted || end == ".fdg") {
                t = x.to_string();
                break;
            }
        }
        let t = if quoted { t } else { t.replace("::", "/").replace('.', "/") };
        is_path(&t).then_some(t)
    };
    let list = |t: &str| -> Vec<String> { t.trim().trim_start_matches(['{', '(']).trim_end_matches(['}', ')']).split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() };
    // `a`, `a as b`
    let module = |t: &str, inside: &str| -> Option<(String, Option<String>)> {
        let (p, n) = t.split_once(" as ").map_or((t, None), |(p, n)| (p, Some(n.trim().to_string())));
        let p = path(p)?;
        let n = n.filter(|n| n != last(&p));
        Some((if inside.is_empty() { p } else { format!("{inside}/{p}") }, n))
    };
    // items of `p`, or files in the folder `p`
    let items = |p: &str, names: &[String]| -> Vec<Meaning> {
        let mut v = vec![(vec![(p.to_string(), None)], names.to_vec())];
        if let Some(all) = names.iter().map(|n| module(n, p)).collect::<Option<Vec<_>>>() {
            v.push((all, vec![]));
        }
        v
    };
    Some(match word {
        "mod" | "#include" => vec![(vec![(path(rest)?, None)], vec![])],
        "from" => {
            let (from, names) = rest.split_once(" import ")?;
            match path(from) {
                Some(p) => items(&p, &list(names)),
                None if from.trim() == "." => vec![(list(names).iter().map(|n| module(n, "")).collect::<Option<Vec<_>>>()?, vec![])],
                None => return None,
            }
        }
        "import" if rest.contains(" from ") => {
            let (names, from) = rest.split_once(" from ")?;
            let p = path(from)?;
            if names.trim().starts_with('{') {
                items(&p, &list(names))
            } else {
                let n = names.trim().trim_start_matches("* as ").to_string();
                vec![(vec![(p.clone(), Some(n).filter(|n| n != last(&p)))], vec![])]
            }
        }
        "use" | "import" => {
            if let Some((p, names)) = rest.split_once("::{").or_else(|| rest.split_once(".{")) {
                return Some(items(&path(p)?, &list(names)));
            }
            if let Some(p) = rest.strip_suffix("::*").or_else(|| rest.strip_suffix(".*")) {
                return Some(vec![(vec![(path(p)?, None)], vec!["*".into()])]);
            }
            let all = list(rest).iter().map(|t| module(t, "")).collect::<Option<Vec<_>>>()?;
            let mut v = vec![(all.clone(), vec![])];
            if let [(p, None)] = &all[..] {
                if let Some((p, n)) = p.rsplit_once('/') {
                    v.push((vec![(p.to_string(), None)], vec![n.to_string()]));
                }
            }
            v
        }
        _ => return None,
    })
}

/// What stands above the items of a file. Offsets and lines count from its start.
struct Head {
    /// name, path, and the place of the line
    uses: Vec<(Option<String>, String, Span)>,
    errs: Vec<Diag>,
    warns: Vec<Diag>,
    /// the file is a standard module
    std: bool,
    /// the path of the file, as in `File`
    path: String,
    end: (usize, usize),
    room: (usize, bool),
    allow: Vec<(String, Span)>,
}

impl Files {
    /// Read `main` and all files it uses. `changed` has new contents for some of them.
    pub fn read(main: &str, changed: HashMap<String, String>) -> Result<Files, String> {
        let text = match changed.get(main) {
            Some(t) => t.clone(),
            None => std::fs::read_to_string(main).map_err(|e| format!("cannot read {main}: {e}"))?,
        };
        let pkgs = crate::pkg::Packages::find(Path::new(main).parent().unwrap_or(Path::new("")));
        let (folder, path) = home(main, &text, pkgs.as_ref());
        Ok(Files::start(main, text, changed, folder, path, pkgs, true))
    }
    /// The same without the disk: `use a/b` is the text of `a/b.fdg` in `texts`, or a standard module.
    pub fn in_memory(main: &str, text: String, texts: HashMap<String, String>) -> Files {
        let path = main.strip_suffix(".fdg").map(String::from);
        Files::start(main, text, texts, PathBuf::new(), path, None, false)
    }
    fn start(main: &str, text: String, changed: HashMap<String, String>, folder: PathBuf, path: Option<String>, pkgs: Option<crate::pkg::Packages>, disk: bool) -> Files {
        let mut f = Files { all: vec![], src: String::new(), folder, changed, disk, by_path: HashMap::new(), warns: vec![], derived: None, lanes: Default::default(), pkgs, caps: Default::default(), contracts: 2, gpu: false, lean: false, frees: None };
        let path = path.map(|p| f.key(&p, false, None));
        let head = f.head(&text, false, path.as_deref().unwrap_or_default());
        if let Some(p) = &path {
            f.by_path.insert(p.clone(), 0);
        }
        f.add(path.unwrap_or_default(), main.to_string(), text, head);
        f.follow(0);
        f.declared();
        f
    }
    /// The `allow` lines: those of the main file declare the program's capabilities; other files have none.
    fn declared(&mut self) {
        let mut items = vec![];
        let mut last = None;
        for k in 0..self.all.len() {
            for (text, sp) in std::mem::take(&mut self.all[k].allow) {
                if k > 0 {
                    let d = Diag::new("FDG0002", sp, "only the main file has `allow` lines: they say what the whole program may do; move this one there");
                    let line_start = self.src[..sp.s].rfind('\n').map_or(0, |i| i + 1);
                    let line_end = self.src[sp.e..].find('\n').map_or(self.src.len(), |i| sp.e + i + 1);
                    self.all[k].errs.push(d.fix(line_start, line_end, ""));
                    continue;
                }
                match crate::caps::parse(&text, false) {
                    Ok(v) => items.extend(v),
                    Err((m, s, e)) => self.all[0].errs.push(Diag::new("FDG0002", Span { s: sp.s + s, e: sp.s + e.max(s + 1).min(text.len()), line: sp.line }, m)),
                }
                last = Some(sp);
            }
        }
        if let Some(sp) = last {
            self.caps.declared = Some((items, sp));
        }
    }
    /// Where a new `allow` line goes in the main file: offset, and whether it follows another header line.
    pub fn allow_room(&self) -> (usize, bool) {
        self.all[0].room
    }
    fn shown(&self, path: &str) -> String {
        match self.standard(path) {
            Some(m) => format!("<std>/{}.fdg", m.name),
            None => self.local(path),
        }
    }
    /// Where the files should be that a `use` did not find.
    pub fn absent(&self) -> Vec<String> {
        let mut v: Vec<String> = self.all.iter().flat_map(|f| &f.uses).filter(|u| u.file.is_none()).map(|u| self.shown(&u.path)).collect();
        v.sort();
        v.dedup();
        v
    }
    fn local(&self, path: &str) -> String {
        let p = match path.strip_prefix('@').and_then(|p| p.split_once('/')) {
            Some((id, sub)) => match self.pkgs.as_ref().and_then(|k| k.pkgs.get(id)) {
                Some(k) => k.0.join(format!("{sub}.fdg")).to_string_lossy().into_owned(),
                None => format!("<package {id}>/{sub}.fdg"),
            },
            None => self.folder.join(format!("{}.fdg", path.trim_start_matches("./"))).to_string_lossy().into_owned(),
        };
        // names as on other systems: data/store.fdg, ../shapes.fdg (Windows takes / too)
        if cfg!(windows) { p.replace('\\', "/") } else { p }
    }
    /// The standard module for this path. A file of the program with the name of one has the path `./NAME`.
    fn standard(&self, path: &str) -> Option<&'static crate::stdlib::Module> {
        crate::stdlib::get(path)
    }
    /// The path for `use p` in a file: in a standard module always the standard one; in the program its own
    /// file NAME.fdg comes before the standard module NAME, and is called `./NAME`.
    /// In a package, its own files come first, then the packages it depends on, then the standard modules. In the
    /// program, its files come before its packages.
    fn key(&self, p: &str, std: bool, owner: Option<&str>) -> String {
        if std {
            return p.to_string();
        }
        if let Some(id) = owner {
            if self.pkgs.as_ref().and_then(|k| k.pkgs.get(id)).is_some_and(|k| k.0.join(format!("{p}.fdg")).is_file()) {
                return format!("@{id}/{p}");
            }
            // a file that is missing there is missing: the program's file of that path is none of the package
            return self.dep(owner, p).unwrap_or_else(|| if crate::stdlib::get(p).is_some() { p.to_string() } else { format!("@{id}/{p}") });
        }
        if self.is_file(&self.local(p)) {
            return if crate::stdlib::get(p).is_some() { format!("./{p}") } else { p.to_string() };
        }
        self.dep(None, p).unwrap_or_else(|| p.to_string())
    }
    /// `use geom` and `use geom/shapes` for a package `geom` of the program or of package `owner`
    fn dep(&self, owner: Option<&str>, p: &str) -> Option<String> {
        let k = self.pkgs.as_ref()?;
        let (first, rest) = p.split_once('/').map_or((p, None), |x| (x.0, Some(x.1)));
        let id = match owner {
            None => k.root.get(first),
            Some(o) => k.pkgs.get(o)?.2.get(first),
        };
        match id.map(|id| (id, k.pkgs.get(id))) {
            Some((id, Some(pk))) => Some(format!("@{id}/{}", rest.unwrap_or(&pk.1))),
            // a package that cannot be used (see `missing`) is no standard module of the same name either
            Some((_, None)) => Some(format!("@?/{p}")),
            None if owner.is_none() && k.missing.contains_key(first) => Some(format!("@?/{p}")),
            None => None,
        }
    }
    fn text(&self, path: &str) -> std::io::Result<String> {
        if let Some(m) = self.standard(path) {
            return Ok(m.src.to_string());
        }
        let f = self.shown(path);
        match self.changed.get(&f) {
            Some(t) => Ok(t.clone()),
            None if !self.disk => Err(std::io::ErrorKind::NotFound.into()),
            None => std::fs::read_to_string(f),
        }
    }
    /// A file on disk, or one whose text was given (the playground has no disk).
    fn is_file(&self, shown: &str) -> bool {
        self.changed.contains_key(shown) || self.disk && Path::new(shown).is_file()
    }
    fn exists(&self, path: &str) -> bool {
        if owner(path).is_some() {
            return Path::new(&self.local(path)).is_file();
        }
        is_path(path) && (self.is_file(&self.local(path)) || crate::stdlib::get(path).is_some())
    }

    fn add(&mut self, path: String, shown: String, text: String, mut h: Head) {
        if !self.all.is_empty() {
            self.src.push('\n');
        }
        let (base, line) = (self.src.len(), self.all.last().map_or(0, |f| f.line + self.src[f.base..].bytes().filter(|c| *c == b'\n').count()));
        let shift = |s: &mut Span| *s = Span { s: s.s + base, e: s.e + base, line: s.line + line };
        for a in &mut h.allow {
            shift(&mut a.1);
        }
        for d in h.errs.iter_mut().chain(&mut h.warns) {
            shift(&mut d.span);
            if let Some(f) = &mut d.fix {
                *f = Fix { s: f.s + base, e: f.e + base, text: std::mem::take(&mut f.text) };
            }
        }
        let uses = h.uses.into_iter().map(|(name, path, _)| Use { name: name.unwrap_or_else(|| last(&path).to_string()), path, file: None }).collect();
        self.src.push_str(&text);
        let (head, room) = ((h.end.0 + base, h.end.1 + line), (h.room.0 + base, h.room.1));
        let std = shown.starts_with("<std>/");
        self.warns.append(&mut h.warns);
        self.all.push(File { path, shown, base, end: self.src.len(), line, uses, std, head, room, errs: h.errs, allow: h.allow });
    }

    /// Read what the files from number `from` on use, until nothing is missing.
    fn follow(&mut self, mut from: usize) {
        while from < self.all.len() {
            let mut new = vec![];
            // one that is not for this file stays unread: it gives nothing here, like a missing file
            for (f, u) in self.all[from..].iter().flat_map(|f| f.uses.iter().map(move |u| (f, u))) {
                if (f.std || self.visible(&f.path, &u.path)) && !self.by_path.contains_key(&u.path) && !new.contains(&u.path) {
                    new.push(u.path.clone());
                }
            }
            from = self.all.len();
            let many = new.len() >= 8;
            let this = &*self;
            let read = parallel(new, many, |p| {
                let t = this.text(&p);
                let h = t.as_ref().map(|t| this.head(t, this.standard(&p).is_some(), &p)).ok();
                (p, t, h)
            });
            for (p, t, h) in read {
                if let (Ok(t), Some(h)) = (t, h) {
                    self.by_path.insert(p.clone(), self.all.len());
                    let shown = self.shown(&p);
                    self.add(p, shown, t, h);
                }
            }
        }
        for i in 0..self.all.len() {
            for k in 0..self.all[i].uses.len() {
                let f = &self.all[i];
                let path = &f.uses[k].path;
                let file = self.by_path.get(path).copied().filter(|_| f.std || self.visible(&f.path, path));
                self.all[i].uses[k].file = file;
            }
        }
    }

    /// Read the `use` lines at the top of `text`, the file with this path.
    fn head(&self, text: &str, std: bool, path: &str) -> Head {
        let mut h = Head { uses: vec![], errs: vec![], warns: vec![], std, path: path.to_string(), end: (0, 1), room: (0, false), allow: vec![] };
        let (mut at, mut no) = (0, 0);
        if text.starts_with("#!") {
            // `#!/usr/bin/env fledge` on the first line: the lexer starts below it
            at = text.find('\n').map_or(text.len(), |i| i + 1);
            no = 1;
            h.end = (at, 2);
            h.room = (at, false);
        }
        let mut top = true;
        while at < text.len() {
            let rest = &text[at..];
            let len = rest.find('\n').map_or(rest.len(), |i| i + 1);
            let full = &rest[..len];
            no += 1;
            let line = without_comment(full);
            let word = line.split(|c: char| c.is_whitespace() || c == '"' || c == '<').next().unwrap_or("");
            let ours = matches!(word, "use" | "import" | "from" | "mod" | "#include") || word == "pub" && line.starts_with("pub mod ") || is_allow(line);
            if !line.is_empty() {
                if !ours {
                    if top {
                        (h.end, top) = ((at, no), false);
                    }
                    // a `use` line can be nothing else, wherever it stands
                    match rest.find("\nuse ") {
                        Some(i) => {
                            no += rest[..i].bytes().filter(|c| *c == b'\n').count();
                            at += i + 1;
                            continue;
                        }
                        None => break,
                    }
                }
                let s = at + full.find(line).unwrap();
                let sp = Span { s, e: s + line.len(), line: no };
                if top && is_allow(line) {
                    h.room = (sp.e, true);
                    let list = line[5..].trim_start();
                    let s = sp.e - list.len();
                    h.allow.push((list.to_string(), Span { s, e: sp.e, line: no }));
                } else if top {
                    h.room = (sp.e, true);
                    self.use_line(line, sp, at + len, &mut h);
                } else if let Some((p, n)) = plain_use(line) {
                    h.errs.push(Diag::new("FDG0003", sp, "`use` lines stand at the top of the file, above everything else").fix(at, at + len, ""));
                    let d = Diag::new("FDG0003", sp, format!("`{line}` belongs here, at the top of the file"));
                    let (at, after) = h.room;
                    h.errs.push(d.fix(at, at, if after { format!("\n{line}") } else { format!("{line}\n") }));
                    h.uses.push((n.map(String::from), p.to_string(), sp));
                }
            }
            at += len;
        }
        if top {
            h.end = (text.len(), no.max(1));
        }
        if !std {
            self.implicit_uses(text, &mut h);
        }
        for u in &mut h.uses {
            let k = self.key(&u.1, std, owner(path));
            if !std && !self.visible(path, &k) {
                h.errs.push(self.hidden(&k, u.2));
            }
            if k.starts_with('@') && u.0.is_none() {
                u.0 = Some(last(&u.1).to_string());
            }
            u.1 = k;
        }
        h
    }

    /// A standard module that the file names as `json.parse(...)` with no `use json` is used as if the line were
    /// there (spec/modules.md): unless the file has a name `json` of its own (a variable, parameter, field or
    /// function), or the program a file json.fdg, or another `use` already gives that name. Never the modules of C
    /// pointers (c, objc, com, js, gl, vk, webgl, webgpu: src/caps.rs `raw`): their use stays visible in the file.
    fn implicit_uses(&self, text: &str, h: &mut Head) {
        // most files name no module without `use`: a look at the bytes before each `.` says so without the lexer
        let b = text.as_bytes();
        let word = |e: usize| {
            let s = (0..e).rev().find(|i| !(b[*i].is_ascii_alphanumeric() || b[*i] == b'_')).map_or(0, |i| i + 1);
            (s == 0 || b[s - 1] != b'.').then(|| &text[s..e])
        };
        let maybe = |w: &str| !w.is_empty() && crate::stdlib::get(w).is_some() && !crate::caps::raw(w) && !h.uses.iter().any(|u| u.0.as_deref().unwrap_or(last(&u.1)) == w || u.1 == w);
        if !(h.end.0..b.len()).any(|i| b[i] == b'.' && word(i).is_some_and(maybe)) {
            return;
        }
        let Ok(toks) = lexer::lex_from(text, h.end.0, h.end.1) else { return };
        let id = |i: usize| match toks.get(i).map(|t| &t.t) {
            Some(T::Id(n)) => Some(n.as_str()),
            _ => None,
        };
        let p = |i: usize, s: &str| toks.get(i).is_some_and(|t| matches!(&t.t, T::P(x) if *x == s));
        let kw = |i: usize, s: &str| toks.get(i).is_some_and(|t| matches!(&t.t, T::Kw(x) if *x == s));
        // names the file gives itself: `let x`, `var x`, `fn x`, `for x`, `x:` (a parameter or field), `x =>`
        let mut own: HashSet<&str> = HashSet::new();
        for i in 0..toks.len() {
            if let Some(n) = id(i) {
                let before = i > 0 && (["let", "var", "fn", "for", "struct"].iter().any(|k| kw(i - 1, k)) || id(i - 1).is_some_and(|w| matches!(w, "enum" | "const")));
                if before || p(i + 1, ":") || p(i + 1, "=>") {
                    own.insert(n);
                }
            }
        }
        for i in 0..toks.len() {
            let Some(n) = id(i) else { continue };
            if !p(i + 1, ".") || i > 0 && p(i - 1, ".") || own.contains(n) || !is_name(n) || crate::stdlib::get(n).is_none() || crate::caps::raw(n) {
                continue;
            }
            if h.uses.iter().any(|u| u.0.as_deref().unwrap_or(last(&u.1)) == n || u.1 == n) || self.is_file(&self.local(n)) {
                continue;
            }
            h.uses.push((None, n.to_string(), toks[i].sp));
        }
    }

    /// One line at the top of a file. `next` is the start of the line that follows.
    fn use_line(&self, line: &str, sp: Span, next: usize, h: &mut Head) {
        // the made file of json and reflect names files of packages by their path, `use @geom/shapes as _f1`; nobody else can
        let made = || line.strip_prefix("use @").filter(|_| h.std).and_then(|r| r.split_once(" as ")).map(|(p, n)| (&line[4..5 + p.len()], Some(n)));
        if let Some((p, n)) = plain_use(line).or_else(made) {
            let name = n.unwrap_or(last(p));
            if matches!(name, "checked" | "unchecked") {
                h.errs.push(Diag::new("FDG0002", sp, format!("`{name}` is a word of the language (spec/numbers.md); give the file another name: use {p} as NAME")));
                return;
            }
            if !is_name(name) {
                let d = Diag::new("FDG0002", sp, format!("`{name}` cannot be a name here; give another one: use {p} as NAME"));
                let better = name.replace('-', "_");
                h.errs.push(if n.is_none() && is_name(&better) { d.fix(sp.e, sp.e, format!(" as {better}")) } else { d });
                return;
            }
            if let Some(old) = h.uses.iter().find(|u| u.1 == p) {
                let called = old.0.as_deref().unwrap_or(last(p));
                let d = Diag::new("FDG0004", sp, format!("{p}.fdg is already used above, as `{called}`"));
                let same = called == name;
                h.errs.push(if same { d.fix(sp.s, next, "") } else { d });
                if same {
                    return;
                }
            } else if h.uses.iter().any(|u| u.0.as_deref().unwrap_or(last(&u.1)) == name) {
                h.errs.push(Diag::new("FDG0004", sp, format!("another file above is already called `{name}`; rename this one: use {p} as NAME")));
                return;
            }
            let k = self.key(p, h.std, owner(&h.path));
            if !h.std && !self.visible(&h.path, &k) {
                // `head` says so; not whether there is such a file, nor what stands beside it
            } else if !k.starts_with("./") && !self.exists(&k) {
                h.errs.push(self.no_file(p, &k, sp));
            } else if k.starts_with("./") {
                let m = format!("{p}.fdg of this program hides the standard module {p}; `use {p}` loads your file. For the standard one, rename your file and its `use` lines");
                h.warns.push(Diag::new("FDG2001", sp, m));
            }
            return h.uses.push((n.map(String::from), p.to_string(), sp));
        }
        let meanings = foreign(line).unwrap_or_default();
        for (files, names) in &meanings {
            let fits = files.iter().all(|f| self.exists(&f.0)) && (names.is_empty() || self.text(&files[0].0).is_ok_and(|t| {
                // `area` without `shapes.` is found and repaired later, but not if a built-in has that name
                names.iter().all(|n| if n == "*" { !BUILTINS.iter().any(|b| defines_kind(&t, b.0, &["fn"])) } else { defines(&t, n) && !is_builtin(n) })
            }));
            if !fits || files.is_empty() {
                continue;
            }
            let text: Vec<String> = files.iter().map(|(p, n)| format!("use {p}{}", n.as_ref().map_or(String::new(), |n| format!(" as {n}")))).collect();
            let m = format!("write `{}`; then write `{}.` before each name of that file", text.join("` and `"), files[0].1.as_deref().unwrap_or(last(&files[0].0)));
            h.errs.push(Diag::new("FDG0003", sp, m).fix(sp.s, sp.e, text.join("\n")));
            return h.uses.extend(files.iter().map(|(p, n)| (n.clone(), p.clone(), sp)));
        }
        if line.starts_with("#include <") || line.starts_with("use std::") {
            let m = if line.starts_with('#') { "built-in functions need no `use`; C functions need no header, declare them with `extern fn` (fledge spec c)" } else { "built-in functions need no `use`; standard modules are `use NAME`" };
            return h.errs.push(Diag::new("FDG0003", sp, m).fix(sp.s, next, ""));
        }
        h.errs.push(match meanings.first().and_then(|m| m.0.iter().find(|f| !self.exists(&f.0))) {
            Some((p, _)) => Diag::new("FDG0005", sp, format!("there is no file {}; `use NAME` is for your own files, built-in functions need none", self.shown(p))),
            None => Diag::new("FDG0002", sp, "write `use shapes` to get the items of shapes.fdg as shapes.NAME; folders: `use net/http`; another name: `use shapes as s`"),
        });
    }
    /// `visible` for a file that is not a standard module; what is internal there is for the standard modules only.
    pub fn visible(&self, from: &str, k: &str) -> bool {
        inner(k).is_none() || self.standard(k).is_none() && visible(from, k)
    }
    /// The error for `use` of a file that is not for the one with the line.
    fn hidden(&self, k: &str, sp: Span) -> Diag {
        let whose = match (inner(k).unwrap_or_default(), owner(k)) {
            (d, _) if self.standard(k).is_some() => format!("the standard module `{d}`"),
            (d, Some(id)) if d.len() == id.len() + 1 => format!("the package `{id}`"),
            (d, Some(id)) => format!("`{}` in the package `{id}`", &d[id.len() + 2..]),
            (d, None) => format!("`{d}`"),
        };
        let m = format!("code in an `internal` folder is private: only files of {whose} can use this one; use what {whose} offers, or move the code out of `internal`");
        Diag::new("FDG0029", sp, m)
    }
    fn no_file(&self, p: &str, k: &str, sp: Span) -> Diag {
        if let Some(id) = owner(k).filter(|id| *id != "?") {
            return Diag::new("FDG0005", sp, format!("the package `{id}` has no file {}.fdg", &k[id.len() + 2..]));
        }
        let first = p.split('/').next().unwrap_or(p);
        if let Some(why) = self.pkgs.as_ref().and_then(|k| k.missing.get(first)) {
            return Diag::new("FDG0005", sp, format!("package `{first}` cannot be used yet: {why}"));
        }
        let mut d = Diag::new("FDG0005", sp, format!("there is no file {}; paths start in the folder of the main file", self.shown(p)));
        if !p.contains('/') {
            // an old fledge, built before the module was added, says this for `use crypto`
            d.msg += &format!(", and this fledge has no standard module {p} (`fledge spec {p}` lists them)");
        }
        let dir = p.rsplit_once('/').map_or("", |x| x.0);
        let here: Vec<String> = if self.disk {
            let all = std::fs::read_dir(self.folder.join(dir).join(".")).into_iter().flatten();
            all.filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".fdg").map(|n| n.to_string())).collect()
        } else {
            let mut all: Vec<String> = self.changed.keys().filter_map(|n| n.strip_suffix(".fdg")).filter(|n| n.rsplit_once('/').map_or("", |x| x.0) == dir).map(|n| last(n).to_string()).collect();
            all.sort();
            all
        };
        if let Some(x) = nearest(last(p), here.iter().map(|s| s.as_str())) {
            let full = if dir.is_empty() { x.clone() } else { format!("{dir}/{x}") };
            d.msg = format!("there is no file {}; did you mean `use {full}`?", self.shown(p));
            if misspelt(last(p), &x) && is_path(&x) {
                d = d.fix(sp.s + 4, sp.s + 4 + p.len(), full);
            }
        }
        d
    }

    /// The package that file number `i` is of: its id, its name, the capabilities it declares, as names and as bits.
    pub fn package_of(&self, i: usize) -> Option<(String, String, Vec<String>, u8)> {
        let id = owner(&self.all[i].path)?;
        let k = self.pkgs.as_ref()?;
        let (list, bits) = k.caps.get(id).cloned().unwrap_or_default();
        Some((id.to_string(), k.pkgs.get(id).map_or(id, |p| p.1.as_str()).to_string(), list, bits))
    }
    /// What certainly goes wrong when `prog`, made from these files, runs: indexes that are always out of range
    /// (src/bounds.rs), or else a contract clause that always fails (src/refute.rs).
    /// Loops that go past the end in their last round (FDG2006) go to the warnings.
    pub fn certain(&mut self, prog: &Prog) -> Vec<Diag> {
        let home = |s: Span| Some(&self.all[self.at(s.s)]).filter(|f| !f.std).map(|f| f.line);
        let (errs, warns) = crate::bounds::out_of_range(prog, &home);
        let errs = if errs.is_empty() && self.contracts != 0 && prog.funcs.iter().any(|f| f.may(has::CONTRACT)) { crate::refute::refute(prog, &|s| home(s).is_some()).into_iter().collect() } else { errs };
        self.warns.extend(warns);
        errs
    }
    /// Number of the file that has this place.
    pub fn at(&self, offset: usize) -> usize {
        self.all.partition_point(|f| f.base <= offset) - 1
    }
    /// For the runtime: the first line and the name of each file. Empty for a single file.
    pub fn table(&self) -> String {
        if self.all.len() == 1 {
            return String::new();
        }
        self.all.iter().map(|f| format!("{} {}\n", f.line, crate::diag::esc(&f.shown))).collect()
    }
    pub(crate) fn tokens(&self, f: &File) -> Result<Vec<Tok>, Diag> {
        lexer::lex_from(&self.src[..f.end], f.head.0, f.head.1)
    }
    /// The parts of each file that the program needs, None for all of it; see `lean`.
    fn parts(&self) -> Vec<Option<Vec<crate::lean::Part>>> {
        if !self.lean || !self.all.iter().any(|f| f.std) {
            return self.all.iter().map(|_| None).collect();
        }
        let source = |(i, f): (usize, &File)| crate::lean::Source { text: &self.src[..f.end], head: f.head, std: f.std && self.derived != Some(i) };
        crate::lean::needed(&self.all.iter().enumerate().map(source).collect::<Vec<_>>())
    }
    /// The tokens of these parts of a file.
    fn tokens_of(&self, parts: &[crate::lean::Part]) -> Result<Vec<Tok>, Diag> {
        let mut out: Vec<Tok> = vec![];
        for (from, to, line) in parts {
            out.pop_if(|t| t.t == T::Eof);
            out.extend(lexer::lex_from(&self.src[..*to], *from, *line)?);
        }
        if out.is_empty() { lexer::lex_from("", 0, 1) } else { Ok(out) }
    }

    pub(crate) fn parse(&self, f: &File) -> (Prog, Vec<Diag>, bool) {
        self.parse_part(f, None)
    }
    fn parse_part(&self, f: &File, part: Option<&[crate::lean::Part]>) -> (Prog, Vec<Diag>, bool) {
        let mut errs = f.errs.clone();
        let mut t = match part.map_or_else(|| self.tokens(f), |p| self.tokens_of(p)) {
            Ok(t) => t,
            Err(d) => {
                errs.push(d);
                return (Prog::default(), errs, false);
            }
        };
        if !f.uses.is_empty() {
            t = join_names(t, &f.uses, &mut errs);
        }
        // threads as other languages write them; these lines give no other errors
        let mut habits = crate::conc::habits(&t, &self.src);
        habits.extend(crate::foreign::habits(&t, &self.src));
        let mut p = Parser::new(t);
        p.coll = f.uses.iter().find(|u| u.path == "collections").map(|u| u.name.clone());
        let prog = p.program();
        // a `use` below the top has its own message
        p.errs.retain(|e| !f.errs.iter().any(|d| d.span.s == e.span.s));
        let ok = p.errs.iter().all(|e| e.code == "FDG0003");
        p.errs.retain(|e| !habits.iter().any(|h| h.span.line == e.span.line));
        p.errs.extend(habits);
        errs.extend(p.errs);
        (prog, errs, ok)
    }

    /// Parse and check everything, and prepare the program for the CPU backends.
    pub fn front(&mut self) -> Result<Prog, Vec<Diag>> {
        if self.lean {
            // an `extern fn` of the program may name a C function that a module declares in another way
            self.lean = !self.all.iter().any(|f| !f.std && crate::lean::has_word(&self.src[f.base..f.end], "extern"));
        }
        match self.check_all().and_then(|p| self.prepare(p)) {
            Err(_) if self.lean => {
                self.lean = false;
                self.front()
            }
            r => r,
        }
    }
    /// Parse and check everything: what `fledge check` and the shader backends need, without the passes of the
    /// CPU backends.
    pub fn checked(&mut self) -> Result<Prog, Vec<Diag>> {
        let mut prog = self.check_all()?;
        // the errors of `@export` and `@c` (src/export.rs) depend on which structs are values
        if !self.gpu && prog.attrs.iter().any(|a| a.name == "export" || a.name == "c") {
            return self.prepare(prog);
        }
        // `certain` must see what `run` sees, else it misses what parallel code, inline functions and copied structs
        // change and refuses correct programs. It needs no layouts and no types of handles, so this is less than `prepare`
        let need = crate::bounds::needs(&prog, &|s| Some(0).filter(|_| !self.all[self.at(s.s)].std));
        if need.any && !self.gpu {
            if need.lift {
                crate::lift::lift(&mut prog);
            }
            crate::values::copies(&mut prog);
            if need.conc {
                crate::values::decide(&mut prog);
                crate::conc::lower(&mut prog, false);
            }
        }
        self.other_mains(&mut prog);
        if !prog.attrs.is_empty() {
            self.homes(&mut prog); // for the names in shaders
        }
        Ok(prog)
    }
    fn homes(&self, prog: &mut Prog) {
        let home = |(i, f): (usize, &File)| if i == 0 { "".into() } else if f.std { format!("std:{}", f.path).into() } else { f.path.as_str().into() };
        let paths: Vec<std::sync::Arc<str>> = self.all.iter().enumerate().map(home).collect();
        prog.homes = prog.funcs.iter().map(|f| paths[self.at(f.sp.s)].clone()).collect();
    }
    /// The passes for the CPU backends.
    fn prepare(&self, mut prog: Prog) -> Result<Prog, Vec<Diag>> {
        let mut t = std::time::Instant::now();
        crate::delete::mark(&mut prog, self.frees);
        crate::loop_ranges::ranges(&mut prog);
        phase("loop ranges", &mut t);
        crate::inline::sincos(&mut prog);
        crate::lift::lift(&mut prog);
        crate::lift::close_unused_queries(&mut prog);
        crate::joins::joins(&mut prog);
        crate::regions::regions(&mut prog);
        crate::values::copies(&mut prog);
        phase("lift", &mut t);
        // values first: the copies of parallel code are made for the layouts of compiled code; then again for the
        // functions that lowering made (the same answers)
        crate::values::decide(&mut prog);
        crate::anew::anew(&mut prog);
        if crate::conc::lower(&mut prog, true) {
            crate::values::decide(&mut prog);
        } else {
            crate::cache::grow_fields(&mut prog);
        }
        crate::values::changes(&mut prog);
        phase("values and threads", &mut t);
        self.selector_refs(&mut prog);
        // `@export fn` needs the value structs: arrays of them are C arrays
        let errs = crate::export::check(&prog);
        if !errs.is_empty() {
            return Err(errs);
        }
        self.other_mains(&mut prog);
        self.homes(&mut prog);
        Ok(prog)
    }
    /// `main` of a file other than the main file is an ordinary function. After conc::lower, which makes every
    /// `main` wait for its tasks.
    fn other_mains(&self, prog: &mut Prog) {
        for f in &mut prog.funcs {
            if f.name == "main" && !f.is_test && self.at(f.sp.s) > 0 {
                f.name = OTHER_MAIN.into();
            }
        }
    }
    fn check_all(&mut self) -> Result<Prog, Vec<Diag>> {
        let (p, errs, needs) = self.join(None);
        let (mut prog, mut errs, mut needs) = if !errs.is_empty() && !self.lean && self.forgotten() { self.join(None) } else { (p, errs, needs) };
        // `json.read(T, text)` has the type T! only once the made file names it, so errors may come from that;
        // check again with the made file. Its readers can show that more are needed: `json.write(json.read(..)?)`.
        // Every round names all that it needs, with the numbers that its types have in that round.
        let mut made = HashSet::new();
        for _ in 0..8 {
            if needs.iter().filter(|n| made.insert(n.func.clone())).count() == 0 {
                break;
            }
            (prog, errs, needs) = self.derive(&prog, &needs)?;
        }
        // warnings of the checker, once each, and not in the standard modules
        let mut warns: Vec<Diag> = errs.extract_if(.., |d| d.code.starts_with("FDG2")).filter(|d| !self.all[self.at(d.span.s)].std).collect();
        warns.dedup_by_key(|d| (d.span.s, d.code));
        self.warns.retain(|w| !w.code.starts_with("FDG2") || w.code == "FDG2001");
        self.warns.extend(warns);
        if !errs.is_empty() {
            return Err(errs);
        }
        let mut errs = crate::caps::undeclared(self, &prog);
        errs.extend(crate::caps::check(self, &prog, &self.caps));
        errs.extend(self.native(&mut prog));
        if !errs.is_empty() {
            return Err(errs);
        }
        prog.caps = self.caps.spec();
        // the backends need different names; a digit at the start keeps these apart from all others
        for s in &mut prog.structs {
            if let i @ 1.. = self.at(s.sp.s) {
                s.name = format!("{i}_{}", s.name);
            }
        }
        self.shader_names(&mut prog);
        Ok(prog)
    }
    /// The backends know the functions of the shader prelude by their names: `shader_set_vec3_1(v, x)` changes v in place. A function
    /// of the program that is called like that, `shader_set_int(s, at, v)`, gets another name here.
    fn shader_names(&self, p: &mut Prog) {
        let own = |f: &Func| f.name.starts_with("shader_") && self.src.get(f.sp.s..f.sp.e).is_some_and(|t| t.starts_with("shader_"));
        let mut new: HashMap<usize, String> = HashMap::new();
        let found: Vec<usize> = (0..p.funcs.len()).filter(|i| own(&p.funcs[*i]) && !p.attrs.iter().any(|a| a.on.s == p.funcs[*i].sp.s)).collect();
        for i in found {
            let mut n = p.funcs[i].name.replacen("shader_", "Shader_", 1);
            while p.funcs.iter().any(|f| f.name == n) {
                n.insert(0, '_');
            }
            p.funcs[i].name.clone_from(&n);
            new.insert(i, n);
        }
        if new.is_empty() {
            return;
        }
        for f in &mut p.funcs {
            crate::lift::each_expr(&mut f.body, &mut |e| {
                if let EK::Call(n, _, _, Callee::User(f)) = &mut e.k {
                    if let Some(x) = new.get(f) {
                        n.clone_from(x);
                    }
                }
            });
        }
    }
    /// `objc.sel("name")` with a literal calls `sel_lit` of std/objc/internal/core.fdg, whose C side keeps the selector by the address of
    /// the literal, as clang's selector references do. It compares the name too: fledge_free frees literals.
    fn selector_refs(&self, p: &mut Prog) {
        let find = |p: &Prog, n: &str| {
            p.funcs.iter().position(|f| f.name.trim_start_matches('_') == n && {
                let x = &self.all[self.at(f.sp.s)];
                x.std && crate::stdlib::module_of(&x.path) == "objc"
            })
        };
        let (Some(sel), Some(lit)) = (find(p, "sel"), find(p, "sel_lit")) else { return };
        p.funcs[lit].name = SEL_LITERAL.into(); // the backends keep the selector of each name (clif.rs, cgen.rs)
        for f in &mut p.funcs {
            crate::conc::each_expr_mut(&mut f.body, &mut |e| {
                if let EK::Call(_, _, a, c) = &mut e.k {
                    if matches!(c, Callee::User(i) if *i == sel) && a.len() == 1 && matches!(a[0].k, EK::Str(_)) {
                        *c = Callee::User(lit);
                    }
                }
            });
        }
    }
    /// The file that `link "NAME"` in `f` means. In a package it is one of the package's own, so part of its hash:
    /// told from the name alone before the disk is looked at, and once more after links are followed. Every line of
    /// the language that names a file goes through here, or is a `use`, whose paths are checked by `is_path`.
    fn linked(&self, f: &File, name: &str) -> Result<PathBuf, String> {
        let dir = Path::new(&f.shown).parent().unwrap_or(Path::new(""));
        let what = if name.ends_with(".js") { "JavaScript" } else { "C" };
        let outside = || format!("`{name}` is outside the package; a package links only its own {what} files");
        let id = owner(&f.path);
        if let Some((_, here)) = id.and_then(|_| f.path.split_once('/')) {
            crate::pkg::inside(here, name).ok_or_else(outside)?;
        }
        let full = dir.join(name);
        let missing = || format!("there is no {what} file {}; paths start in the folder of this file", full.display());
        if !self.disk {
            return Err(missing());
        }
        let real = std::fs::canonicalize(&full).ok().filter(|p| p.is_file()).ok_or_else(missing)?;
        if let Some(id) = id {
            let home = self.pkgs.as_ref().and_then(|k| k.pkgs.get(id)).and_then(|k| std::fs::canonicalize(&k.0).ok());
            if !home.is_some_and(|h| real.starts_with(h)) {
                return Err(outside());
            }
        }
        Ok(real)
    }
    /// What the program needs from C: the libraries and C files of its `link` lines, and its standard modules.
    fn native(&self, p: &mut Prog) -> Vec<Diag> {
        let mut errs = vec![];
        for (name, sp) in &p.links {
            let f = &self.all[self.at(sp.s)];
            if !f.std && name.ends_with(".c") {
                match self.linked(f, name) {
                    Ok(full) => {
                        let full = plain_path(full); // C compilers do not take \\?\C:\...
                        if !p.native.cfiles.contains(&full) {
                            p.native.cfiles.push(full);
                        }
                    }
                    Err(e) => errs.push(Diag::new("FDG0009", *sp, e)),
                }
            } else if let Some(stem) = name.strip_suffix(".js") {
                // JavaScript for the browser target: its exported functions are what `extern fn` imports
                let text = if f.std {
                    crate::stdlib::STD_JS.iter().find(|m| m.0 == stem).map(|m| (format!("fledge-{stem}.mjs"), m.1.to_string())).ok_or_else(|| format!("there is no JavaScript file {name}"))
                } else {
                    self.linked(f, name).and_then(|full| std::fs::read_to_string(full).map_err(|e| format!("cannot read {name}: {e}"))).map(|t| (name.rsplit('/').next().unwrap_or(name).to_string(), t))
                };
                match text {
                    Ok((n, t)) if !p.native.js.iter().any(|x| x.0 == n) => {
                        p.native.js_syms.extend(js_exports(&t));
                        p.native.js.push((n, t));
                    }
                    Ok(_) => {}
                    Err(e) => errs.push(Diag::new("FDG0009", *sp, e)),
                }
            } else if name.is_empty() || name.starts_with('-') || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-.+".contains(&c)) {
                errs.push(Diag::new("FDG0009", *sp, format!("`{name}` is no library name; write the name without `lib` and ending, as for -l: link \"z\" for libz")));
            } else {
                let lib = name.strip_prefix("lib").filter(|_| name.len() > 3).unwrap_or(name).to_string();
                if !p.native.libs.contains(&lib) && !["c", "m", "pthread", "dl"].contains(&lib.as_str()) {
                    p.native.libs.push(lib);
                }
            }
        }
        // the glue converts the values of a JavaScript function by their Fledge types, one set for each name: [int] and
        // [f64] are the same to C, but not to it
        let mut seen: HashMap<&str, (&[Ty], &Ty)> = HashMap::new();
        for f in &p.funcs {
            let Some(x) = f.ext.as_ref().filter(|x| p.native.js_syms.contains(&x.sym)) else { continue };
            let types = (&x.params[..], &x.ret);
            if *seen.entry(&x.sym).or_insert(types) != types {
                errs.push(Diag::new("FDG0006", f.sp, format!("JavaScript function `{0}` is declared elsewhere with other types; export it under a second name for these: export const {0}2 = {0}", x.sym)));
            }
        }
        for f in self.all.iter().filter(|f| f.std) {
            let m = crate::stdlib::module_of(&f.path);
            if crate::stdlib::STD_C.iter().any(|c| c.0 == m) && !p.native.std.iter().any(|x| x == m) {
                p.native.std.push(m.to_string());
            }
        }
        errs
    }
    /// Where the function, type or constant `name` is used, as JSON. The program may have errors.
    pub fn calls(&self, name: &str) -> Result<String, String> {
        let (p, used) = self.analyse();
        crate::outline::calls(self, &p, &used, name)
    }
    /// The program as checked, also when it has errors, and where functions, types and constants are used:
    /// for `fledge outline --calls` and `fledge lsp`.
    pub fn analyse(&self) -> (Prog, Vec<(Span, usize, String)>) {
        let mut used = vec![];
        let (p, _, _) = self.join(Some(&mut used));
        (p, used)
    }
    /// Make the readers and writers of `needs` (see derive.rs) as a file of the program, and check it again.
    #[allow(clippy::type_complexity)]
    fn derive(&mut self, p: &Prog, needs: &[crate::derive::Need]) -> Result<(Prog, Vec<Diag>, Vec<crate::derive::Need>), Vec<Diag>> {
        let file = |path: &str| self.all.iter().position(|f| f.std && f.path == path);
        let homes = (p.structs.iter().map(|s| self.at(s.sp.s)).collect(), p.enums.iter().map(|e| self.at(e.sp.s)).collect());
        let json = file("json");
        if json.is_none() {
            if let Some(n) = needs.iter().find(|n| n.kind == crate::derive::Kind::Config) {
                return Err(vec![Diag::new("FDG0005", n.sp, "config.read needs `use json` in config.fdg")]);
            }
        }
        let gen = crate::derive::Gen::new(p, homes, json, file("config"), file("reflect"), file("prop"));
        let paths: Vec<String> = self.all.iter().map(|f| f.path.clone()).collect();
        let (text, files) = gen.source(needs, &paths)?;
        if let Some(d) = self.derived {
            // made before, by an earlier `front`: drop it
            let f = &self.all[d];
            self.src.truncate(f.base.saturating_sub(1));
            self.lanes.get_mut().unwrap().cut(f.base);
            self.all.truncate(d);
        }
        let head = self.head(&text, true, crate::derive::PATH);
        self.derived = Some(self.all.len());
        self.add(crate::derive::PATH.into(), "<std>/json and reflect, made for this program".into(), text, head);
        let f = self.all.last_mut().unwrap();
        for u in &mut f.uses {
            u.file = files.iter().find(|x| x.0 == u.name).map(|x| x.1);
        }
        Ok(self.join(None))
    }

    /// The whole program with its errors. `uses`: also list where names are used, as in `Checker::used`.
    ///
    /// src/shader/lower.rs turns `v.p+w`, `m[1].y` and `dot(a, b)` into calls before types are known, and follows only
    /// the types it needs most. The checker tells where vectors stand that the lowering did not see, and the program is
    /// made again with that. A program with none is made once.
    fn join(&self, uses: Option<&mut Vec<(Span, usize, String)>>) -> (Prog, Vec<Diag>, Vec<crate::derive::Need>) {
        let mut found = std::mem::take(&mut *self.lanes.lock().unwrap());
        let listed = uses.is_some();
        let mut used = vec![];
        let (mut r, mut seen) = self.join_once(listed.then_some(&mut used), &mut found);
        while found.add(seen, r.1.iter().any(|d| matches!(d.code, "FDG0005" | "FDG0006"))) {
            used.clear();
            (r, seen) = self.join_once(listed.then_some(&mut used), &mut found);
        }
        *self.lanes.lock().unwrap() = found;
        if let Some(u) = uses {
            *u = used;
        }
        r
    }
    #[allow(clippy::type_complexity)]
    fn join_once(&self, uses: Option<&mut Vec<(Span, usize, String)>>, lanes: &mut crate::shader::lower::Found) -> ((Prog, Vec<Diag>, Vec<crate::derive::Need>), Vec<(Span, crate::shader::G)>) {
        lanes.start();
        let mut seen = vec![];
        let one = self.all.len() == 1;
        let mut t = std::time::Instant::now();
        let only = self.parts();
        let parts = parallel(self.all.iter().zip(&only).collect(), !one && self.src.len() > 100_000, |(f, p)| self.parse_part(f, p.as_deref()));
        phase("parse", &mut t);
        let std = self.all.iter().filter(|f| f.std).map(|f| (f.path.clone(), f.base, f.end)).collect();
        let mut prog = Prog { files: self.table(), std, ..Prog::default() };
        let (mut errs, mut good, mut needs) = (vec![], vec![], vec![]);
        for (p, e, ok) in parts {
            // a new field of Prog must be joined here too
            let Prog { consts, funcs, structs, enums, links, threadsafe_links, native: _, files: _, std: _, gfuncs, gstructs, attrs, globals, caps: _, contracts, ifaces, impls, homes: _, modes, deleted: _, reach: _ } = p;
            prog.modes.extend(modes);
            prog.globals.extend(globals);
            prog.contracts.extend(contracts);
            prog.ifaces.extend(ifaces);
            prog.impls.extend(impls);
            prog.gfuncs.extend(gfuncs);
            prog.gstructs.extend(gstructs);
            prog.attrs.extend(attrs);
            prog.links.extend(links);
            prog.threadsafe_links.extend(threadsafe_links);
            prog.consts.extend(consts);
            prog.funcs.extend(funcs);
            prog.structs.extend(structs);
            prog.enums.extend(enums);
            errs.extend(e);
            good.push(ok);
        }
        // requires, ensures and invariants become ordinary code: src/contracts.rs
        errs.extend(crate::contracts::lower(&mut prog, &self.src, self.contracts, &|s| self.at(s), &|f, name| self.all[f].uses.iter().find(|u| u.name == name).and_then(|u| u.file), self.derived));
        // vector types and shaders become ordinary structs and calls: src/shader/lower.rs
        if crate::shader::wanted(&prog, &|s| self.at(s)) {
            let uses = |f: usize, name: &str| self.all[f].uses.iter().find(|u| u.name == name).and_then(|u| u.file);
            let label = |f: usize| last(&self.all[f].path).to_string();
            errs.extend(crate::shader::lower::lower(&mut prog, &|s| self.at(s), &uses, &label, !self.gpu, lanes));
        }
        // interfaces and operators become enums, functions and generic functions: src/iface.rs
        if !prog.ifaces.is_empty() || !prog.impls.is_empty() || prog.funcs.iter().any(|f| is_op_name(&f.name)) {
            let uses = |f: usize, name: &str| self.all[f].uses.iter().find(|u| u.name == name).and_then(|u| u.file);
            errs.extend(crate::iface::lower(&mut prog, &|s| self.at(s), &uses, &|f| self.all[f].path.clone()));
        }
        // Names cannot be resolved reliably when a whole item failed to parse, or in files that use such a file.
        if !one || good[0] || uses.is_some() {
            let (found, n, s) = crate::check::check(self, &mut prog, uses, lanes);
            seen = s;
            phase("check", &mut t);
            needs = n;
            errs.extend(found.into_iter().filter_map(|d| {
                let f = &self.all[self.at(d.span.s)];
                let sound = good[self.at(d.span.s)] && f.uses.iter().all(|u| u.file.is_none_or(|i| good[i]));
                if sound { self.explain(d, f) } else { None }
            }));
        }
        errs.sort_by_key(|e| e.span.s);
        ((prog, errs, needs), seen)
    }

    /// Improve an error about an unknown name of another file.
    fn explain(&self, mut d: Diag, f: &File) -> Option<Diag> {
        if d.code != "FDG0005" || f.uses.is_empty() {
            return Some(d);
        }
        let word = |s: &str| s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
        let t = &self.src[d.span.s..f.end];
        let m = &t[..word(t)];
        if !t[m.len()..].starts_with('.') {
            return Some(d);
        }
        let Some(u) = f.uses.iter().find(|u| u.name == m) else { return Some(d) };
        let file = &self.all[u.file?]; // a missing file has its own error
        let n = &t[(m.len() + 1).min(t.len())..];
        let n = &n[..word(n)];
        if file.std && !f.std && defines_kind(&self.src[file.base..file.end], n, &["fn"]) {
            // src/caps.rs, own_function
            d = Diag::new("FDG0029", d.span, format!("`{m}.{n}` is only for the code of the standard module `{0}`; `fledge spec {0}` shows its functions", file.path));
        }
        if d.msg.starts_with("unknown") && d.msg.ends_with('`') {
            d.msg += &format!("; `fledge outline {}` shows what there is", file.shown);
        }
        Some(d)
    }

    /// Find files whose names are used without a `use` line, and add them: a standard module as if the line were there,
    /// a file of the program with an error that has the fix.
    /// True if there were any.
    fn forgotten(&mut self) -> bool {
        let mut add = vec![];
        for (i, f) in self.all.iter().enumerate() {
            let Ok(t) = self.tokens(f) else { continue };
            let mut seen = HashSet::new();
            for k in 0..t.len() {
                let Some((m, n)) = dotted(&t, k) else { continue };
                if f.uses.iter().any(|u| u.name == m || last(&u.path) == m) || seen.contains(m) || !is_name(m) || !unbound(&t, m) {
                    continue;
                }
                // files of the same program or package come first, then what `use m` would give: a package or a
                // standard module. A file of another owner is none: a package means the same in every program.
                let own = owner(&f.path);
                let has = |p: &str| p != f.path && self.text(p).is_ok_and(|t| defines(&t, n));
                let mut paths: Vec<&str> = self.all.iter().map(|f| f.path.as_str()).filter(|p| !f.std && last(p) == m && owner(p) == own && self.standard(p).is_none() && self.visible(&f.path, p) && has(p)).collect();
                let km = self.key(m, f.std, own);
                // names that work with `use m` but stand in no text: math leaves five to the built-ins (math_builtin in
                // src/check.rs), and the compiler makes the others (src/derive.rs, src/check/reflect.rs)
                let made = self.standard(&km).is_some()
                    && matches!(
                        (km.as_str(), n),
                        ("math", "max" | "min" | "abs" | "sqrt" | "floor")
                            | ("json", "read" | "write" | "pretty")
                            | ("config", "read")
                            | ("prop", "any")
                            | ("reflect", "id" | "name" | "fields" | "types" | "encode" | "decode")
                    );
                if paths.is_empty() && owner(&km) != Some("?") && self.exists(&km) && (made || has(&km)) {
                    paths.push(&km);
                }
                let [p] = paths[..] else { continue };
                seen.insert(m.to_string());
                // a standard module needs no `use` line (SPEC.md, Several files); a file of the program does, and so
                // does a module of C pointers, as `use c` asks for the ffi capability (spec/permissions.md)
                let d = (self.standard(p).is_none() || crate::caps::raw(p)).then(|| {
                    let w = if p == km { m } else { own.and_then(|id| p.strip_prefix('@')?.strip_prefix(id)?.strip_prefix('/')).unwrap_or(p).trim_start_matches("./") };
                    let d = Diag::new("FDG0005", t[k].sp, format!("`{m}` is not known in this file; write `use {w}` at its top"));
                    let (at, after) = f.room;
                    d.fix(at, at, if after { format!("\nuse {w}") } else { format!("use {w}\n") })
                });
                add.push((i, p.to_string(), d));
            }
        }
        let (any, from) = (!add.is_empty(), self.all.len());
        for (i, path, d) in add {
            let f = &mut self.all[i];
            f.uses.push(Use { name: last(&path).to_string(), file: None, path });
            f.errs.extend(d);
        }
        if any {
            // the files before `from` have new uses too
            let missing: Vec<String> = self.all.iter().flat_map(|f| f.uses.iter().map(move |u| (f, &u.path))).filter(|(f, p)| !self.by_path.contains_key(*p) && (f.std || self.visible(&f.path, p))).map(|x| x.1.clone()).collect();
            for p in missing {
                if let (false, Ok(t)) = (self.by_path.contains_key(&p), self.text(&p)) {
                    let h = self.head(&t, self.standard(&p).is_some(), &p);
                    self.by_path.insert(p.clone(), self.all.len());
                    let shown = self.shown(&p);
                    self.add(p, shown, t, h);
                }
            }
            self.follow(from);
        }
        any
    }
}

/// The folder from which paths count, and the path of `main` in it. Usually the folder of `main`. For a file
/// in a subfolder of a program, which names other files from the folder of its main file, a folder above.
fn home(main: &str, text: &str, pkgs: Option<&crate::pkg::Packages>) -> (PathBuf, Option<String>) {
    let main = Path::new(main);
    let mut folder = main.parent().unwrap_or(Path::new("")).to_path_buf();
    let stem = main.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".fdg"));
    let uses: Vec<&str> = text.lines().skip(text.starts_with("#!") as usize).map(without_comment).take_while(|l| l.is_empty() || l.starts_with("use ")).filter_map(plain_use).map(|u| u.0).collect();
    let all = |d: &Path| uses.iter().all(|p| d.join(format!("{p}.fdg")).is_file() || crate::stdlib::get(p).is_some() || pkgs.is_some_and(|k| k.root.contains_key(p.split('/').next().unwrap_or(p))));
    let first = (folder.clone(), stem.map(String::from));
    if all(&folder) {
        return first;
    }
    let Ok(full) = std::fs::canonicalize(folder.join(".")) else { return first };
    let mut path = stem.unwrap_or_default().to_string();
    for part in full.components().rev() {
        let std::path::Component::Normal(part) = part else { break };
        path = format!("{}/{path}", part.to_string_lossy());
        folder = match folder.file_name() {
            Some(_) => folder.parent().unwrap().to_path_buf(),
            None => folder.join(".."),
        };
        if all(&folder) {
            return (folder, stem.map(|_| path));
        }
    }
    first
}

/// `m.n` or `m::n` at token `k`, if it is not part of a longer chain
fn dotted(t: &[Tok], k: usize) -> Option<(&str, &str)> {
    let dot = |t: &Tok| matches!(t.t, T::P("." | "::"));
    if k > 0 && dot(&t[k - 1]) {
        return None;
    }
    match &t[k..] {
        [Tok { t: T::Id(m), .. }, d, Tok { t: T::Id(n), .. }, ..] if dot(d) => Some((m, n)),
        _ => None,
    }
}
/// Does the name `m` stand only before a `.`, so that it is no variable or item of this file?
fn unbound(t: &[Tok], m: &str) -> bool {
    let dot = |t: &Tok| matches!(t.t, T::P("." | "::"));
    // the kinds of the open brackets: `time: f64` in `{` is a field, in `(` a parameter
    let mut open: Vec<&str> = vec![];
    for k in 0..t.len() {
        match &t[k].t {
            T::P(b @ ("(" | "[" | "{")) => open.push(b),
            T::P(")" | "]" | "}") => _ = open.pop(),
            T::Id(x) if x == m => {
                let before = k > 0 && (matches!(t[k - 1].t, T::Kw("let" | "var")) || matches!(&t[k - 1].t, T::Id(w) if w == "const"));
                let field = matches!(t[k + 1].t, T::P(":")) && open.last() == Some(&"{") && !before;
                if !(field || k > 0 && dot(&t[k - 1]) || dot(&t[k + 1])) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// Make one name of `shapes . area` for each file in `uses`, so that the parser sees `shapes.area` like any name.
fn join_names(mut t: Vec<Tok>, uses: &[Use], errs: &mut Vec<Diag>) -> Vec<Tok> {
    let mut names: HashMap<&str, &str> = uses.iter().map(|u| (u.name.as_str(), u.name.as_str())).collect();
    for u in uses {
        let m = last(&u.path);
        if !names.contains_key(m) && unbound(&t, m) {
            names.insert(m, &u.name); // renamed with `as`, but called by its old name
        }
    }
    let mut out: Vec<Tok> = Vec::with_capacity(t.len());
    let mut k = 0;
    while k < t.len() {
        let hit = match dotted(&t, k) {
            Some((m, n)) => names.get(m).map(|as_| (m, *as_, n)),
            None => None,
        };
        let Some((m, name, n)) = hit else {
            out.push(t[k].take());
            k += 1;
            continue;
        };
        if m != name {
            let sp = t[k].sp;
            errs.push(Diag::new("FDG0005", sp, format!("{m}.fdg is called `{name}` in this file")).fix(sp.s, sp.e, name));
        }
        out.push(Tok { t: T::Id(format!("{name}.{n}")), sp: t[k].sp.to(t[k + 2].sp), nl: t[k].nl });
        let mut colons = |d: &Tok| errs.push(Diag::new("FDG0003", d.sp, "write `.` after the name of a file or enum").fix(d.sp.s, d.sp.e, "."));
        if t[k + 1].t == T::P("::") {
            colons(&t[k + 1]);
        }
        k += 3;
        if t[k].t == T::P("::") && matches!(t[k + 1].t, T::Id(_)) {
            colons(&t[k]); // shapes::Shape::Circle
            out.push(Tok { t: T::P("."), ..t[k].clone() });
            k += 1;
        }
    }
    out
}

/// Names a JavaScript module exports: `export function f`, `export async function f`, `export const f`.
pub fn js_exports(text: &str) -> Vec<String> {
    let mut out = vec![];
    for l in text.lines() {
        let Some(rest) = l.trim_start().strip_prefix("export ") else { continue };
        let rest = rest.trim_start();
        let rest = ["async function ", "function ", "const ", "let "].iter().find_map(|k| rest.strip_prefix(k));
        if let Some(r) = rest {
            let n: String = r.trim_start().trim_start_matches('*').trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// A full path as other programs and the runtime take it: canonicalize on Windows gives \\?\C:\x and \\?\UNC\host\x.
pub fn plain_path(full: PathBuf) -> String {
    let s = full.to_string_lossy().into_owned();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => s.strip_prefix(r"\\?\").map(String::from).unwrap_or(s),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_paths() {
        for (full, plain) in [(r"\\?\C:\a\b.c", r"C:\a\b.c"), (r"\\?\UNC\host\share\b.c", r"\\host\share\b.c"), (r"C:\a", r"C:\a"), ("/a/b", "/a/b")] {
            assert_eq!(super::plain_path(full.into()), plain);
        }
    }
}
