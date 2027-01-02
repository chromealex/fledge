//! Hot reload (EXPERIMENTAL, spec/hot.md): put the functions of a changed program in place of those of the
//! program that runs, keeping its data. `plan` decides whether that is safe and numbers the new program like
//! the running one, so that a function keeps its index: running code calls functions by index (interp.rs,
//! vm.c), and function values hold one.
//! - Functions with the same file and name keep their index. New ones get the next free indices. Removed ones stay
//!   (frames or function values may still use them). Functions the compiler made (inline functions used as values,
//!   `parallel` bodies; their names have a space) keep the index of one with the same code; with other code they are
//!   new, and values made before keep the old code. No index is ever given back, so one run takes ROOM new functions;
//!   then it goes on with the code it has. Tests, which do not run here, take the places of tests.
//! - Structs and enums must keep their layout; new ones may be added after the old ones. A function that
//!   exists in both must keep its parameter and result types, and C functions and libraries must stay.
//! - Code compiled for the old program relies on what it knew of the functions it calls (src/fast.rs): a loop
//!   frees what each round made when its calls do not keep anything. So each function must keep `keeps`, and
//!   with machine code (`strict`) all the facts the compilers use.
//!
//! Anything else is a reason to restart, given as JSON.
use crate::ast::*;
use crate::diag::esc;
use crate::fast::Facts;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// What a reload does.
pub struct Plan {
    /// the new program, numbered like the running one; functions it lacks are those that run now
    pub prog: Prog,
    /// the functions of `prog` to put in place
    pub install: Vec<usize>,
    /// names of functions whose code changed, that are new, and that are gone (whose old code stays)
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// the index of each removed function
    pub gone: Vec<usize>,
}

impl Plan {
    /// `{"hot":"reloaded",...}` for a log
    pub fn json(&self) -> String {
        let list = |v: &[String]| v.iter().map(|n| esc(n)).collect::<Vec<_>>().join(",");
        format!("{{\"hot\":\"reloaded\",\"changed\":[{}],\"added\":[{}],\"removed\":[{}]}}", list(&self.changed), list(&self.added), list(&self.removed))
    }
}

/// The reason when a running program can take no more `what`.
fn full(what: &str) -> (String, bool) {
    (why("program", "", &format!("no room for more new {what} in this run; it goes on with the code it has: start it again to take the change")), false)
}

/// The reason to restart: `{"what":"struct","name":"P","why":"..."}`
fn why(what: &str, name: &str, why: &str) -> String {
    format!("{{\"what\":{},\"name\":{},\"why\":{}}}", esc(what), esc(name), esc(why))
}

/// Can a function be matched by its name? Names the compiler makes have a space; the types of a copy of a generic
/// function may have some too: `first[{str: int}]`, but `first[{str: int}] lambda` is made.
fn named(f: &Func) -> bool {
    let mut open = 0;
    let made = f.name.chars().any(|c| {
        open += matches!(c, '[' | '(' | '{') as i32 - matches!(c, ']' | ')' | '}') as i32;
        c == ' ' && open == 0
    });
    !f.is_test && (!made || f.name == crate::modules::OTHER_MAIN)
}

/// The text of `x` without places in the source, so that moved code counts as the same.
fn fingerprint(x: &impl std::fmt::Debug) -> String {
    let s = format!("{x:?}");
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("Span {") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find('}').map_or(rest.len(), |e| e + 1);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn struct_shape(s: &Struct) -> String {
    let names: Vec<&str> = s.fields.iter().map(|f| f.0.as_str()).collect();
    format!("{names:?} {:?} {:?} {} {:?}", s.tys, s.at, s.value, s.vat)
}
fn enum_shape(e: &Enum) -> String {
    let vs: Vec<(&str, &Vec<Ty>)> = e.variants.iter().map(|v| (v.name.as_str(), &v.tys)).collect();
    format!("{vs:?} {} {:?}", e.value, e.vat)
}
fn signature(f: &Func) -> String {
    format!("{:?} {:?} {:?}", &f.locals[..f.nparams.min(f.locals.len())], f.ret_ty, f.ext.as_ref().map(|x| (&x.sym, &x.params, &x.ret)))
}

/// A function is the same one when its file and its name are; for a name that the file gives several functions
/// (an operator of each simd vector type, `fn +(x: f64x2, ...)`), when also the types of its parameters are.
type Key = (std::sync::Arc<str>, String);
fn keys(p: &Prog) -> Vec<Key> {
    let home = |i: usize| p.homes.get(i).cloned().unwrap_or_default();
    let mut count: HashMap<Key, usize> = HashMap::new();
    for i in (0..p.funcs.len()).filter(|&i| named(&p.funcs[i])) {
        *count.entry((home(i), p.funcs[i].name.clone())).or_default() += 1;
    }
    (0..p.funcs.len())
        .map(|i| {
            let (f, k) = (&p.funcs[i], (home(i), p.funcs[i].name.clone()));
            if count.get(&k).is_some_and(|n| *n > 1) { (k.0, format!("{} {:?}", f.name, &f.locals[..f.nparams.min(f.locals.len())])) } else { k }
        })
        .collect()
}
/// The functions that occur once among those matched by `keys`, with their index.
fn names(p: &Prog, keys: &[Key]) -> HashMap<Key, usize> {
    let mut seen: HashMap<Key, Option<usize>> = HashMap::new();
    for (i, _) in p.funcs.iter().enumerate().filter(|f| named(f.1)) {
        seen.entry(keys[i].clone()).and_modify(|x| *x = None).or_insert(Some(i));
    }
    seen.into_iter().filter_map(|(n, i)| Some((n, i?))).collect()
}

/// What function `i` does, as a number that is the same for two functions of one file with the same name and code,
/// so that an inline function that did not change keeps its place. `at`: the running index of each matched function.
fn same(p: &Prog, i: usize, at: &[Option<usize>], ids: &mut HashMap<String, usize>) -> usize {
    const MADE: usize = 1 << (usize::BITS - 2); // above every index
    if let Some(k) = at[i] {
        return k;
    }
    let f = &p.funcs[i];
    if named(f) {
        // new: no running function calls it
        let n = MADE + ids.len();
        return *ids.entry(format!("new {i}")).or_insert(n);
    }
    let mut body = f.body.clone();
    crate::lift::each_expr(&mut body, &mut |e| match &mut e.k {
        EK::Call(_, _, _, Callee::User(k)) | EK::Func(k) => *k = same(p, *k, at, ids),
        EK::Closure(k, _) if *k != LAMBDA => *k = same(p, *k, at, ids),
        _ => {}
    });
    let code = format!("{:?} {} {:?} {:?} {:?} {}", p.homes.get(i), f.nparams, f.locals, f.ret_ty, f.env, fingerprint(&body));
    let n = MADE + ids.len();
    *ids.entry(format!("{} {code}", f.name)).or_insert(n)
}

/// How to go from the running program `old` to `new`, or why not: the reason as JSON, and whether a restart helps at
/// once; else there is no room left, and the program goes on with the code it has. `room`: how many functions the
/// running program has room for. `strict`: the running code is machine code, which relies on more facts.
pub fn plan(old: &Prog, mut new: Prog, room: usize, strict: bool) -> Result<Plan, (String, bool)> {
    let why = |what, name: &str, text: &str| (why(what, name, text), true);
    for (i, s) in old.structs.iter().enumerate() {
        match new.structs.get(i) {
            Some(n) if n.name == s.name && struct_shape(n) == struct_shape(s) => {}
            Some(n) if n.name == s.name => return Err(why("struct", &s.name, "its fields, their types or how it is stored changed")),
            _ => return Err(why("struct", &s.name, "removed, renamed or moved before another struct")),
        }
    }
    for (i, e) in old.enums.iter().enumerate() {
        match new.enums.get(i) {
            Some(n) if n.name == e.name && enum_shape(n) == enum_shape(e) => {}
            Some(n) if n.name == e.name => return Err(why("enum", &e.name, "its variants, their types or how it is stored changed")),
            _ => return Err(why("enum", &e.name, "removed, renamed or moved before another enum")),
        }
    }
    // the C code of standard modules is in the runtime already: using one more or one less of them links nothing new
    let link = |n: &crate::ast::Native| (n.libs.clone(), n.cfiles.clone(), n.js.clone(), n.js_syms.clone());
    if link(&old.native) != link(&new.native) {
        return Err(why("link", "", "C libraries or C files changed"));
    }
    let (ko, kn) = (keys(old), keys(&new));
    let (was, now) = (names(old, &ko), names(&new, &kn));
    // the index of each new function in the running program
    let mut next = old.funcs.len();
    let mut at = vec![0; new.funcs.len()];
    let matched: Vec<Option<usize>> = (0..new.funcs.len()).map(|j| Some(&kn[j]).filter(|k| now.contains_key(*k)).and_then(|k| was.get(k).copied())).collect();
    // the running functions that the compiler made, by what they do; the first ones are taken first
    let (mut ids, mut made): (_, HashMap<usize, Vec<usize>>) = Default::default();
    let itself: Vec<Option<usize>> = (0..old.funcs.len()).map(|i| Some(i).filter(|_| named(&old.funcs[i]) || old.funcs[i].is_test)).collect();
    for i in (0..old.funcs.len()).rev().filter(|&i| itself[i].is_none()) {
        made.entry(same(old, i, &itself, &mut ids)).or_default().push(i);
    }
    let (mut added, mut kept) = (vec![], vec![]);
    let mut tests = (0..old.funcs.len()).filter(|&i| old.funcs[i].is_test);
    for (j, f) in new.funcs.iter().enumerate() {
        let like = if named(f) || f.is_test { None } else { made.get_mut(&same(&new, j, &matched, &mut ids)).and_then(Vec::pop) };
        match matched[j].or(like) {
            Some(i) => {
                if signature(&old.funcs[i]) != signature(f) {
                    return Err(why("fn", &f.name, "its parameter or result types changed, or it is an extern fn that changed"));
                }
                at[j] = i;
                kept.push(i);
            }
            None => {
                if named(f) {
                    added.push(f.name.clone());
                }
                at[j] = if f.is_test { tests.next().unwrap_or(next) } else { next };
                next += (at[j] == next) as usize;
            }
        }
    }
    if next > room {
        return Err(full("functions"));
    }
    // renumber the calls, function names and function values of the new code
    for f in new.funcs.iter_mut() {
        crate::lift::each_expr(&mut f.body, &mut |e| match &mut e.k {
            EK::Call(_, _, _, Callee::User(i)) | EK::Func(i) => *i = at[*i],
            EK::Closure(i, _) if *i != LAMBDA => *i = at[*i],
            _ => {}
        });
    }
    let mut homes: Vec<_> = (0..next).map(|i| old.homes.get(i).cloned().unwrap_or_default()).collect();
    for (j, h) in new.homes.iter().enumerate() {
        homes[at[j]] = h.clone();
    }
    new.homes = homes;
    let mut funcs: Vec<Option<Func>> = (0..next).map(|_| None).collect();
    for (j, f) in std::mem::take(&mut new.funcs).into_iter().enumerate() {
        funcs[at[j]] = Some(f);
    }
    let install: Vec<usize> = (0..next).filter(|i| funcs[*i].as_ref().is_some_and(|f| !f.is_test)).collect();
    // a function the new program lacks stays as it runs, numbered as it is
    new.funcs = funcs.into_iter().enumerate().map(|(i, f)| f.unwrap_or_else(|| old.funcs[i].clone())).collect();
    // what running code knows of the functions it calls must stay true
    // (the facts that the running code was made with)
    let facts = |p: &Prog| if strict { Facts::new(p) } else { Facts::heap(p) };
    let (fo, fnew) = (facts(old), facts(&new));
    // running loops free their rounds around calls of function values of these types
    if fo.quiet != fnew.quiet {
        return Err(why("fn", "", "makes a function value that stores what it gets, of a type whose calls stored nothing before (or the reverse); loops of running code free memory by that (spec/memory.md)"));
    }
    // and what a filtered array leaves out, when no other name or place has that array
    if !crate::own::once(old, &fo).is_subset(&crate::own::once(&new, &fnew)) {
        return Err(why("fn", "", "gives an array a second name or place that `x.items = filter(x.items, f)` puts back; loops of running code free memory by that (spec/memory.md)"));
    }
    // and move values with a function in a field, when it was one that captures nothing (own::movable)
    let fields = |p: &Prog| p.structs.iter().flat_map(|s| s.tys.clone()).filter(|t| matches!(t, Ty::Fn(..))).collect::<Vec<_>>();
    if fields(old).iter().any(|t| crate::own::fixed_fn(fo.values(), t) && !crate::own::fixed_fn(fnew.values(), t)) {
        return Err(why("fn", "", "captures values in a function value of a type that a struct holds, where no function did before; loops of running code free memory by that (spec/memory.md)"));
    }
    // what the loops rely on that run now, also those of an earlier version
    let mut relied = crate::own::asked(old);
    relied.extend(&old.relied);
    // (one that the new program lacks runs on with what it calls)
    if let Some(a) = relied.iter().filter(|a| !crate::own::still(&new, &fnew, **a)).min_by_key(|a| (!kept.contains(&a.0), **a)) {
        return Err(why("fn", &new.funcs[a.0].name, "may keep what it gets, or give something in it a second place, unlike before; loops of running code free memory by that (spec/memory.md)"));
    }
    for &i in &kept {
        let ((a, ta), (b, tb)) = (fo.info(i), fnew.info(i));
        if a.keeps != b.keeps {
            let how = if b.keeps { "now stores into or grows data made before it was called" } else { "no longer stores into or grows data made before it was called" };
            return Err(why("fn", &new.funcs[i].name, &format!("{how}; loops of running code free memory by that (spec/memory.md)")));
        }
        if fo.back(i) != fnew.back(i) {
            return Err(why("fn", &new.funcs[i].name, "changes the lifetime of Objective-C callback objects"));
        }
        if fo.links.sums[i] != fnew.links.sums[i] {
            return Err(why("fn", &new.funcs[i].name, "stores into other arguments than before, or connects them differently with its result; loops of running code free memory by that (spec/memory.md)"));
        }
        // a running loop gives such a function the arena to store into, and only to such a one (src/own.rs)
        if fo.pkeep[i] != fnew.pkeep[i] {
            let how = if fo.pkeep[i] { "now stores something into its arguments that was made earlier" } else { "stores into its arguments only what it makes there, unlike before" };
            return Err(why("fn", &new.funcs[i].name, &format!("{how}; loops of running code free memory by that (spec/memory.md)")));
        }
        if fo.idle[i] != fnew.idle[i] {
            return Err(why("fn", &new.funcs[i].name, "makes something new for its arguments, unlike before (or the reverse); loops of running code free memory by that (spec/memory.md)"));
        }
        if !fnew.lent[i].params.is_subset(&fo.lent[i].params) {
            return Err(why("fn", &new.funcs[i].name, "now stores something into its arguments that was made earlier; loops of running code free memory by that (spec/memory.md)"));
        }
        let ((ia, na), (ib, nb)) = (crate::own::relied_on(old, &fo, i), crate::own::relied_on(&new, &fnew, i));
        if ia != ib {
            return Err(why("fn", &new.funcs[i].name, "gives other values a second place than before; loops of running code free memory by that (spec/memory.md)"));
        }
        if na && !nb {
            return Err(why("fn", &new.funcs[i].name, "may give back something that was made earlier, unlike before; loops of running code free memory by that (spec/memory.md)"));
        }
        if strict && (a.pure != b.pure || a.fails != b.fails || a.makes != b.makes || a.resizes != b.resizes || ta != tb) {
            return Err(why("fn", &new.funcs[i].name, "changes data, makes memory or may fail where it did not before (or the reverse); compiled callers rely on that"));
        }
    }
    new.relied = relied;
    let changed = kept.iter().filter(|&&i| fingerprint(&old.funcs[i].body) != fingerprint(&new.funcs[i].body)).map(|&i| new.funcs[i].name.clone()).collect();
    let gone: Vec<usize> = was.iter().filter(|(n, _)| !now.contains_key(*n)).map(|(_, &i)| i).collect();
    let mut removed: Vec<String> = gone.iter().map(|&i| old.funcs[i].name.clone()).collect();
    removed.sort();
    Ok(Plan { prog: new, install, changed, added, removed, gone })
}

/// Room for functions that reloads add, in the table of a program that runs with `--hot`, and for reloads of machine
/// code (TN_MORE_TRAPS in src/runtime.c). FLEDGE_HOT_ROOM=FUNCTIONS,RELOADS gives less, for tests/hot.sh.
pub fn room() -> (usize, usize) {
    let v = std::env::var("FLEDGE_HOT_ROOM").unwrap_or_default();
    let mut n = v.split(',').map(|n| n.parse::<usize>().unwrap_or(usize::MAX));
    (n.next().unwrap_or(usize::MAX).min(4096), n.next().unwrap_or(usize::MAX).min(256))
}
/// Exit code of a program run with `--hot` that must restart; `fledge watch --hot` starts it again.
pub const RESTART: i32 = 75;
/// Exit code of a program run by `fledge watch --hot` that never started, as it has errors. A change saved while it was
/// being compiled is then still to be run.
pub const NOT_STARTED: i32 = 76;
/// Set by `fledge watch --hot` for the program it runs.
pub const WATCHED: &str = "FLEDGE_WATCHED";
static COMPILING: AtomicBool = AtomicBool::new(false);
/// Called before anything is read. Until `started` every end gives the exit code NOT_STARTED, if WATCHED is set: errors
/// through `crate::exit`, and on Unix a panic of the compiler too (`std::process::exit` of Windows calls no `atexit`).
pub fn compiling() {
    if std::env::var_os(WATCHED).is_some() {
        unsafe { std::env::remove_var(WATCHED) }; // not for programs that this one runs
        COMPILING.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            extern "C" {
                fn atexit(f: extern "C" fn()) -> i32;
            }
            extern "C" fn end() {
                if not_started() {
                    unsafe { _exit(NOT_STARTED) }
                }
            }
            unsafe { atexit(end) };
        }
    }
}
pub fn started() {
    COMPILING.store(false, Ordering::SeqCst);
}
pub fn not_started() -> bool {
    COMPILING.load(Ordering::SeqCst)
}

/// What the files of a program said when it was read: name, hash of the text (0: empty) and time of each. A change is
/// what differs from the text that runs, so it does not matter when a file was saved: while the program was compiled,
/// twice within one tick of the clock of the file system, or under another name that was then given to it.
pub type Texts = Vec<(String, u64, Option<SystemTime>)>;
type Read = Result<crate::modules::Files, String>;
pub fn texts(f: &crate::modules::Files) -> Texts {
    let hash = |t: &str| {
        let mut h = std::hash::DefaultHasher::new();
        t.hash(&mut h);
        if t.is_empty() { 0 } else { h.finish().max(1) }
    };
    let time = |n: &str| std::fs::metadata(n).and_then(|m| m.modified()).ok();
    f.all.iter().enumerate().filter(|(i, f1)| !f1.std && Some(*i) != f.derived).map(|(_, f1)| (f1.shown.clone(), hash(&f.src[f1.base..f1.end]), time(&f1.shown))).collect()
}

/// What the system says of a file without reading it: times, size and which file it is.
type Mark = Option<(Option<SystemTime>, u64, [i64; 3])>;
fn mark(name: &str) -> Mark {
    let m = std::fs::metadata(name).ok()?;
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        [m.ino() as i64, m.ctime(), m.ctime_nsec()]
    };
    #[cfg(not(unix))]
    let id = [0; 3];
    Some((m.modified().ok(), m.len(), id))
}

/// Sees changes of the files of a program. Reading a large project ten times a second would take a whole core, so a look
/// asks the system for the marks of the files, and reads them only when a mark moved in the last 2 s (clocks of file
/// systems are coarse), and else so seldom that it takes 0.5% of a core, but at least every 2 minutes: that finds what
/// moves no mark. The place of a file that a `use` did not find is looked at like the others.
pub struct Watch {
    file: String,
    names: Vec<String>,
    marks: Vec<Mark>,
    moved: Instant,
    /// when the files are read again though no mark moved
    due: Instant,
    /// the last reading did not find a file
    missing: bool,
    /// Until the next look: 100 ms, or so long that the marks take at most 1% of a core, but not over 2 s.
    pub wait: Duration,
}
impl Watch {
    pub fn new(file: &str) -> Watch {
        Watch { file: file.to_string(), names: vec![file.to_string()], marks: vec![], moved: Instant::now(), due: Instant::now(), missing: false, wait: Duration::from_millis(100) }
    }
    pub fn read(&mut self) -> (Read, Texts) {
        let marks: Vec<Mark> = self.names.iter().map(|n| mark(n)).collect();
        let t = Instant::now();
        let read = crate::modules::Files::read(&self.file, HashMap::new());
        let now = read.as_ref().map_or(vec![], texts);
        // large projects are read on all cores
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let cost = t.elapsed() * cores;
        // a missing file gets a mark when it appears; only for one of a package that is not there the place is not known
        let absent = read.as_ref().map_or(vec![], |f| f.absent());
        self.missing = read.is_err() || !absent.is_empty();
        let unknown = absent.iter().any(|f| f.starts_with('<') || f.contains("@?/"));
        self.due = Instant::now() + if unknown { (cost * 20).min(Duration::from_secs(10)) } else { (cost * 200).min(Duration::from_secs(120)) };
        // marks from before the reading; those of new names come with the next look
        let same = now.is_empty() || now.iter().map(|x| &x.0).chain(&absent).eq(&self.names);
        let marks = if same { marks } else { vec![] };
        if marks != self.marks {
            self.moved = Instant::now();
            self.marks = marks;
        }
        if !same {
            self.names = now.iter().map(|x| x.0.clone()).chain(absent).collect();
        }
        (read, now)
    }
    /// The files as they are, if they differ from `seen`; with `saved` also if one was only saved again. `stop` waits for
    /// a time and says whether to give up.
    pub fn look(&mut self, seen: &Texts, saved: bool, stop: &mut dyn FnMut(Duration) -> bool) -> Option<(Read, Texts)> {
        let t = Instant::now();
        let marks: Vec<Mark> = self.names.iter().map(|n| mark(n)).collect();
        self.wait = (t.elapsed() * 100).clamp(Duration::from_millis(100), Duration::from_secs(2));
        if marks == self.marks && self.moved.elapsed() > Duration::from_secs(2) && Instant::now() < self.due {
            return None;
        }
        let same = |a: &Texts, b: &Texts| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0 == b.0 && a.1 == b.1 && (!saved || a.2 == b.2));
        // An editor may empty a file and then write it, or remove it for a moment: take the files once they stay the
        // same for 50 ms, and an empty or missing one that had a text only after a second.
        let mut last = self.read();
        let began = Instant::now();
        loop {
            if same(&last.1, seen) {
                return None;
            }
            if stop(Duration::from_millis(50)) {
                return None;
            }
            let now = self.read();
            let half = seen.iter().any(|s| match now.1.iter().find(|x| x.0 == s.0) {
                Some(x) => x.1 == 0 && s.1 != 0,
                None => self.missing,
            });
            if same(&now.1, &last.1) && (!half || began.elapsed() > Duration::from_secs(1)) {
                return Some(now);
            }
            last = now;
        }
    }
}

/// What a reload with the files just read gives: Ok(plan), or the JSON to log and whether to restart.
fn reload(read: Read, cur: &Prog, room: usize, strict: bool) -> Result<Plan, (String, bool)> {
    let mut files = read.map_err(|e| (format!("{{\"hot\":\"rejected\",\"errors\":[{{\"code\":\"FDG0000\",\"message\":{}}}]}}", esc(&e)), false))?;
    let new = files.front().map_err(|e| (crate::diag::report(&files, &e).replacen("{\"ok\":false", "{\"hot\":\"rejected\"", 1), false))?;
    if let Err(e) = crate::interp::prepare(&new) {
        return Err((format!("{{\"hot\":\"restart\",\"reason\":{}}}", why("link", "", &e)), true));
    }
    plan(cur, new, room, strict).map_err(|(r, restart)| (format!("{{\"hot\":\"{}\",\"reason\":{r}}}", if restart { "restart" } else { "full" }), restart))
}

extern "C" {
    fn tn_flush();
    fn _exit(code: i32) -> !;
}

/// Looks at the files of the program in `file` until `stop` says so, and reloads it when they change.
/// `seen`: the texts that the running program was made from.
/// `install` puts a plan in place. Logs one JSON line per change on standard error. When the change needs a
/// restart, ends the process with exit code RESTART, also while the program runs.
pub fn watch(file: &str, mut seen: Texts, mut cur: Prog, room: usize, strict: bool, stop: std::sync::mpsc::Receiver<()>, install: &mut dyn FnMut(&Plan)) {
    let mut left = if strict { self::room().1 } else { usize::MAX };
    let mut files = Watch::new(file);
    // the sender is dropped when the program ends, so this says so from then on
    let mut stop = |d| !matches!(stop.recv_timeout(d), Err(std::sync::mpsc::RecvTimeoutError::Timeout));
    while !stop(files.wait) {
        let Some((read, now)) = files.look(&seen, false, &mut stop) else { continue };
        seen = now;
        let t = Instant::now();
        let plan = reload(read, &cur, room, strict);
        let plan = if plan.is_ok() && left == 0 { Err((format!("{{\"hot\":\"full\",\"reason\":{}}}", full("reloads").0), false)) } else { plan };
        match plan {
            Ok(plan) => {
                left -= 1;
                install(&plan);
                crate::set_files(&plan.prog);
                let ms = t.elapsed().as_secs_f64() * 1e3;
                eprintln!("{},\"ms\":{ms:.1}}}", plan.json().trim_end_matches('}'));
                cur = plan.prog;
            }
            Err((json, restart)) => {
                eprintln!("{json}");
                if restart {
                    unsafe {
                        tn_flush();
                        _exit(RESTART)
                    }
                }
            }
        }
    }
}
