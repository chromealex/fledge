//! Hot reload (EXPERIMENTAL, spec/hot.md): put the functions of a changed program in place of those of the
//! program that runs, keeping its data. `plan` decides whether that is safe and numbers the new program like
//! the running one, so that a function keeps its index: running code calls functions by index (interp.rs,
//! vm.c), and function values hold one.
//! - Functions with the same name keep their index. New ones get the next free indices. Removed ones stay (frames
//!   or function values may still use them). Functions the compiler made (inline functions used as values,
//!   `parallel` bodies; their names have a space) are never matched: values made before keep the old code.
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
}

impl Plan {
    /// `{"hot":"reloaded",...}` for a log
    pub fn json(&self) -> String {
        let list = |v: &[String]| v.iter().map(|n| esc(n)).collect::<Vec<_>>().join(",");
        format!("{{\"hot\":\"reloaded\",\"changed\":[{}],\"added\":[{}],\"removed\":[{}]}}", list(&self.changed), list(&self.added), list(&self.removed))
    }
}

/// The reason to restart: `{"what":"struct","name":"P","why":"..."}`
fn why(what: &str, name: &str, why: &str) -> String {
    format!("{{\"what\":{},\"name\":{},\"why\":{}}}", esc(what), esc(name), esc(why))
}

/// Can a function be matched by its name?
fn named(f: &Func) -> bool {
    !f.is_test && !f.name.contains(' ')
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

/// Function names that occur once among those matched by name, with their index.
fn names(p: &Prog) -> HashMap<String, usize> {
    let mut seen: HashMap<String, Option<usize>> = HashMap::new();
    for (i, f) in p.funcs.iter().enumerate().filter(|f| named(f.1)) {
        seen.entry(f.name.clone()).and_modify(|x| *x = None).or_insert(Some(i));
    }
    seen.into_iter().filter_map(|(n, i)| Some((n, i?))).collect()
}

/// How to go from the running program `old` to `new`, or why that needs a restart. `room`: how many functions
/// the running program has room for. `strict`: the running code is machine code, which relies on more facts.
pub fn plan(old: &Prog, mut new: Prog, room: usize, strict: bool) -> Result<Plan, String> {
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
    if fingerprint(&old.native) != fingerprint(&new.native) {
        return Err(why("link", "", "C libraries or C files changed"));
    }
    let (was, now) = (names(old), names(&new));
    // the index of each new function in the running program
    let mut next = old.funcs.len();
    let mut at = vec![0; new.funcs.len()];
    let (mut added, mut kept) = (vec![], vec![]);
    for (j, f) in new.funcs.iter().enumerate() {
        match (now.get(&f.name), was.get(&f.name)) {
            (Some(_), Some(&i)) => {
                if signature(&old.funcs[i]) != signature(f) {
                    return Err(why("fn", &f.name, "its parameter or result types changed, or it is an extern fn that changed"));
                }
                at[j] = i;
                kept.push(i);
            }
            _ => {
                if named(f) {
                    added.push(f.name.clone());
                }
                at[j] = next;
                next += 1;
            }
        }
    }
    if next > room {
        return Err(why("fn", "", "more new functions than the running program has room for"));
    }
    // renumber the calls, function names and function values of the new code
    for f in new.funcs.iter_mut() {
        crate::lift::each_expr(&mut f.body, &mut |e| match &mut e.k {
            EK::Call(_, _, _, Callee::User(i)) | EK::Func(i) => *i = at[*i],
            EK::Closure(i, _) if *i != LAMBDA => *i = at[*i],
            _ => {}
        });
    }
    let mut funcs: Vec<Option<Func>> = (0..next).map(|_| None).collect();
    for (j, f) in std::mem::take(&mut new.funcs).into_iter().enumerate() {
        funcs[at[j]] = Some(f);
    }
    let install: Vec<usize> = (0..next).filter(|i| funcs[*i].as_ref().is_some_and(|f| !f.is_test)).collect();
    // a function the new program lacks stays as it runs, numbered as it is
    new.funcs = funcs.into_iter().enumerate().map(|(i, f)| f.unwrap_or_else(|| old.funcs[i].clone())).collect();
    // what running code knows of the functions it calls must stay true
    let facts = if strict { Facts::new } else { Facts::on_heap };
    let (fo, fnew) = (facts(old), facts(&new));
    for &i in &kept {
        let ((a, ta), (b, tb)) = (fo.info(i), fnew.info(i));
        if a.keeps != b.keeps {
            let how = if b.keeps { "now stores into or grows data made before it was called" } else { "no longer stores into or grows data made before it was called" };
            return Err(why("fn", &new.funcs[i].name, &format!("{how}; loops of running code free memory by that (spec/memory.md)")));
        }
        if strict && (a.pure != b.pure || a.fails != b.fails || a.makes != b.makes || a.resizes != b.resizes || ta != tb) {
            return Err(why("fn", &new.funcs[i].name, "changes data, makes memory or may fail where it did not before (or the reverse); compiled callers rely on that"));
        }
    }
    let changed = kept.iter().filter(|&&i| fingerprint(&old.funcs[i].body) != fingerprint(&new.funcs[i].body)).map(|&i| new.funcs[i].name.clone()).collect();
    let mut removed: Vec<String> = was.iter().filter(|(n, _)| !now.contains_key(*n)).map(|(n, _)| n.clone()).collect();
    removed.sort();
    Ok(Plan { prog: new, install, changed, added, removed })
}

/// Room for functions that reloads add, in the table of a program that runs with `--hot`.
pub const ROOM: usize = 4096;
/// Exit code of a program run with `--hot` that must restart; `fledge watch --hot` starts it again.
pub const RESTART: i32 = 75;

/// Name, time and size of each file of the program, to see changes.
pub fn stamp(file: &str) -> Vec<(String, Option<std::time::SystemTime>, u64)> {
    let names = match crate::modules::Files::read(file, HashMap::new()) {
        Ok(f) => f.all.iter().filter(|f| !f.std).map(|f| f.shown.clone()).collect(),
        Err(_) => vec![file.to_string()],
    };
    names
        .into_iter()
        .map(|n| {
            let m = std::fs::metadata(&n).ok();
            let t = m.as_ref().and_then(|m| m.modified().ok());
            (n, t, m.map_or(0, |m| m.len()))
        })
        .collect()
}

/// What a reload of the program in `file` gives: Ok(plan), or the JSON to log and whether to restart.
pub fn reload(file: &str, cur: &Prog, room: usize, strict: bool) -> Result<Plan, (String, bool)> {
    let mut files = crate::modules::Files::read(file, HashMap::new()).map_err(|e| (format!("{{\"hot\":\"rejected\",\"errors\":[{{\"code\":\"FDG0000\",\"message\":{}}}]}}", esc(&e)), false))?;
    let new = files.front().map_err(|e| (crate::diag::report(&files, &e).replacen("{\"ok\":false", "{\"hot\":\"rejected\"", 1), false))?;
    if let Err(e) = crate::interp::prepare(&new) {
        return Err((format!("{{\"hot\":\"restart\",\"reason\":{}}}", why("link", "", &e)), true));
    }
    plan(cur, new, room, strict).map_err(|r| (format!("{{\"hot\":\"restart\",\"reason\":{r}}}"), true))
}

extern "C" {
    fn tn_flush();
    fn _exit(code: i32) -> !;
}

/// Looks at the files of the program in `file` every 100 ms until `stop` says so, and reloads it when they change:
/// `install` puts a plan in place. Logs one JSON line per change on standard error. When the change needs a
/// restart, ends the process with exit code RESTART, also while the program runs.
pub fn watch(file: &str, mut cur: Prog, room: usize, strict: bool, stop: std::sync::mpsc::Receiver<()>, install: &mut dyn FnMut(&Plan)) {
    let mut before = stamp(file);
    while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = stop.recv_timeout(std::time::Duration::from_millis(100)) {
        let now = stamp(file);
        if now == before {
            continue;
        }
        before = now;
        let t = std::time::Instant::now();
        match reload(file, &cur, room, strict) {
            Ok(plan) => {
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
