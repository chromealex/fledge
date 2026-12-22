//! `fledge profile FILE` and fledge_set_profiling (spec/profile.md): where a program spends its processor time.
//! A sampling profiler: src/profile.c reads the stacks of the program's threads from outside up to 1000 times a
//! second. The interpreter and machine code have nothing in them for it. `fledge profile` compiles with frame
//! pointers and the line of each statement; `fledge run` and `build` do not look at any of this.
use crate::ast::Prog;
use crate::diag::esc;
use crate::lint::{walk, Node};
use crate::modules::Files;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX: usize = 1024; // as in profile.c
#[repr(C)]
struct Out {
    at: [u64; MAX],
    n: i64,
    cut: i64,
}
/// A function of machine code in memory, for profile.c.
#[repr(C)]
struct Place {
    start: u64,
    size: u64,
    frame: u64,
}
/// The call of an embedded program that runs now.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Target {
    vm: *const c_void,
    tid: u64,
    root: i64,
    on: i64,
}
extern "C" {
    fn fprof_code(f: *const Place, nf: usize, r: *const u64, nr: usize);
    fn fprof_target(t: *const Target, old: *mut Target);
    fn fprof_root() -> i64;
    fn fprof_self() -> u64;
    fn fprof_tick(f: Option<extern "C" fn(*mut c_void, *const Out, u64, i64)>, u: *mut c_void, only: u64);
    fn atexit(f: extern "C" fn()) -> i32;
}
/// Systems whose threads profile.c can look at.
pub const WORKS: bool = cfg!(any(target_os = "macos", target_os = "windows", target_os = "linux")) && cfg!(any(target_arch = "x86_64", target_arch = "aarch64"));

static ON: AtomicBool = AtomicBool::new(false);
/// Is this `fledge profile`? Then machine code keeps frame pointers and lines (jit.rs, clif.rs).
pub fn on() -> bool {
    ON.load(Relaxed)
}

/// What the code generator knows of a function: its number, size, frame, lines by offset, and return addresses.
pub struct Made {
    pub i: usize,
    pub size: usize,
    pub frame: u32,
    pub lines: Vec<(u32, u32)>,
    pub rets: Vec<u32>,
}
static MADE: Mutex<Vec<Made>> = Mutex::new(vec![]);
pub fn made(m: Made) {
    MADE.lock().unwrap().push(m);
}

// ---- the program

struct Fun {
    name: String,
    /// its file, in `Data::files`
    file: usize,
    /// first and last line, counted through all files
    from: usize,
    to: usize,
}
struct Data {
    funcs: Vec<Fun>,
    /// first line, name, and whether the file is a standard module
    files: Vec<(usize, String, bool)>,
    src: Vec<String>,
    /// machine code: start, what is known of it; by address
    code: Vec<(u64, Made)>,
    start: Instant,
    /// stacks, outermost function first: ns
    stacks: HashMap<Vec<u32>, u64>,
    lines: HashMap<usize, u64>,
    samples: u64,
    opts: Opts,
}
#[derive(Default, Clone)]
struct Opts {
    out: Vec<String>,
    text: bool,
    seconds: f64,
}
static DATA: Mutex<Option<Data>> = Mutex::new(None);
static OPTS: Mutex<Option<Opts>> = Mutex::new(None);

pub const USAGE: &str = "fledge profile [-o OUT] [--text] [--seconds N] FILE [ARGS]: OUT ending in .trace.json is for the Chrome trace viewer and Perfetto, another .json for speedscope.app, another one has folded stacks for flame graphs";
/// Take the options of `fledge profile` out of the arguments, up to the file; what is left runs as `fledge run`.
pub fn options(args: &mut Vec<std::ffi::OsString>) -> Result<(), String> {
    if !WORKS {
        return Err("fledge profile works on macOS, Linux and Windows with x86-64 or arm64".into());
    }
    let mut o = Opts::default();
    let mut i = 1;
    while i < args.len() {
        let a = args[i].to_string_lossy().into_owned();
        match a.as_str() {
            "--text" => o.text = true,
            "-o" | "--seconds" => {
                if i + 1 >= args.len() {
                    return Err(format!("{a} needs a value; {USAGE}"));
                }
                let v = args.remove(i + 1).to_string_lossy().into_owned();
                if a == "-o" {
                    o.out.push(v);
                } else {
                    o.seconds = v.parse().ok().filter(|s: &f64| *s > 0.0 && *s < 1e9).ok_or(format!("--seconds needs a number above 0, not {v}"))?;
                }
            }
            "--interpret" | "--hot" | "--release" | "--native" => return Err(format!("fledge profile has no {a}: it measures the machine code of `fledge run`")),
            _ if a.starts_with('-') => {
                // an option of `fledge run`
                i += if ["--allow", "--feature", "--target-os", "--target-arch"].contains(&a.as_str()) { 2 } else { 1 };
                continue;
            }
            _ => break,
        }
        args.remove(i);
    }
    if i >= args.len() {
        return Err(USAGE.into());
    }
    args[0] = "run".into();
    *OPTS.lock().unwrap() = Some(o);
    ON.store(true, Relaxed);
    Ok(())
}

/// Remember names and lines of the program, before it is compiled.
pub fn program(files: &Files, p: &Prog) {
    let mut funcs = vec![];
    for f in &p.funcs {
        let (file, mut to) = (files.at(f.sp.s), f.sp.line);
        walk(&f.body, &mut |n| match n {
            Node::Stmt(s) if files.at(s.sp.s) == file => to = to.max(s.sp.line),
            Node::Expr(e) if files.at(e.sp.s) == file => to = to.max(e.sp.line),
            _ => {}
        });
        funcs.push(Fun { name: f.name.clone(), file, from: f.sp.line, to });
    }
    // two functions of one name in different files
    let mut seen: HashMap<String, HashMap<usize, ()>> = HashMap::new();
    for f in &funcs {
        seen.entry(f.name.clone()).or_default().insert(f.file, ());
    }
    for f in &mut funcs {
        if seen[&f.name].len() > 1 {
            f.name = format!("{} ({})", f.name, files.all[f.file].shown);
        }
    }
    *DATA.lock().unwrap() = Some(Data {
        funcs,
        files: files.all.iter().map(|f| (f.line, f.shown.clone(), f.std)).collect(),
        src: files.all.iter().map(|f| files.src[f.base..f.end].to_string()).collect(),
        code: vec![],
        start: Instant::now(),
        stacks: HashMap::new(),
        lines: HashMap::new(),
        samples: 0,
        opts: OPTS.lock().unwrap().clone().unwrap_or_default(),
    });
}

/// The program is in memory, function i at `at(i)`, and starts now on this thread.
pub fn start(at: &dyn Fn(usize) -> Option<u64>) {
    let mut g = DATA.lock().unwrap();
    let Some(d) = g.as_mut() else { return };
    let mut code: Vec<(u64, Made)> = MADE.lock().unwrap().drain(..).filter_map(|m| at(m.i).map(|a| (a, m))).collect();
    code.sort_by_key(|c| c.0);
    let places: Vec<Place> = code.iter().map(|(a, m)| Place { start: *a, size: m.size as u64, frame: m.frame as u64 }).collect();
    let mut rets: Vec<u64> = code.iter().flat_map(|(a, m)| m.rets.iter().map(move |r| a + *r as u64)).collect();
    rets.sort_unstable();
    let (places, rets) = (places.leak(), rets.leak());
    unsafe { fprof_code(places.as_ptr(), places.len(), rets.as_ptr(), rets.len()) };
    d.code = code;
    d.start = Instant::now();
    let seconds = d.opts.seconds;
    drop(g);
    unsafe { atexit(at_exit) };
    ctrl_c();
    let (ready, go) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        unsafe { fprof_tick(None, std::ptr::null_mut(), 0) }; // what was used until now does not count
        let t = Instant::now();
        let _ = ready.send(());
        loop {
            std::thread::sleep(Duration::from_millis(1));
            let mut g = DATA.lock().unwrap_or_else(|e| e.into_inner());
            let Some(d) = g.as_mut() else { return };
            unsafe { fprof_tick(Some(code_sample), d as *mut Data as *mut c_void, 0) };
            drop(g);
            let stop = STOP.load(Relaxed);
            if stop != 0 || seconds > 0.0 && t.elapsed().as_secs_f64() >= seconds {
                report();
                unsafe { leave(stop as i32) };
            }
        }
    });
    let _ = go.recv();
}
/// 128 + the signal that ends the program (Ctrl-C): the sampler writes the report then.
static STOP: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
fn ctrl_c() {
    extern "C" fn stop(s: i32) {
        STOP.store(128 + s as usize, Relaxed);
    }
    extern "C" {
        fn signal(s: i32, f: extern "C" fn(i32)) -> usize;
    }
    unsafe { (signal(2, stop), signal(15, stop)) };
}
#[cfg(not(unix))]
fn ctrl_c() {}
extern "C" {
    fn tn_flush();
    #[link_name = "_exit"]
    fn now(code: i32) -> !;
}
/// End the process while the program runs: what it printed goes out first.
unsafe fn leave(code: i32) -> ! {
    tn_flush();
    now(code)
}
extern "C" fn at_exit() {
    report();
}

/// A stack of machine code: functions and, for the innermost one, the line.
extern "C" fn code_sample(d: *mut c_void, o: *const Out, ns: u64, _: i64) {
    let (d, o) = unsafe { (&mut *(d as *mut Data), &*o) };
    let mut stack: Vec<u32> = vec![];
    let mut leaf = None;
    for pc in &o.at[..o.n as usize] {
        let pc = pc - 1; // inside the call
        let Some((a, m)) = d.code[..d.code.partition_point(|c| c.0 <= pc)].last() else { continue };
        let off = (pc - a) as u32;
        let line = m.lines[..m.lines.partition_point(|l| l.0 <= off)].last().filter(|l| l.1 < 1 << 24).map_or(0, |l| l.1 as usize);
        let f = &d.funcs[m.i];
        // a line of another function: that one was put in place of a call
        if line != 0 && !(f.from..=f.to).contains(&line) {
            let of = d.funcs.iter().enumerate().filter(|(_, g)| (g.from..=g.to).contains(&line)).min_by_key(|(_, g)| g.to - g.from);
            if let Some((j, _)) = of {
                stack.push(j as u32);
            }
        }
        stack.push(m.i as u32);
        leaf = leaf.or(Some(line));
    }
    stack.reverse();
    if o.cut != 0 {
        stack.insert(0, CUT);
    }
    *d.stacks.entry(stack).or_default() += ns;
    if let Some(l) = leaf.filter(|l| *l != 0) {
        *d.lines.entry(l).or_default() += ns;
    }
    d.samples += 1;
}
/// the outer part of a stack that was too deep to keep
const CUT: u32 = u32::MAX;

/// Stacks as text, outermost first, and their ns; sorted, so that the same stacks give the same file.
type Named = Vec<(Vec<String>, u64)>;
fn named(stacks: &HashMap<Vec<u32>, u64>, name: &dyn Fn(u32) -> String) -> Named {
    let mut v: Named = stacks
        .iter()
        .map(|(s, ns)| {
            let mut s: Vec<String> = s.iter().map(|f| if *f == CUT { "(deeper stack)".into() } else { name(*f) }).collect();
            if s.is_empty() {
                s.push("(outside of Fledge code)".into());
            }
            (s, *ns)
        })
        .collect();
    v.sort();
    v
}
/// One stack per line, `main;work;add 1200000` with ns: for flamegraph.pl, inferno and speedscope.
fn folded(v: &Named) -> String {
    v.iter().map(|(s, ns)| format!("{} {ns}\n", s.iter().map(|n| n.replace([';', '\n', '\r'], "_")).collect::<Vec<_>>().join(";"))).collect()
}
/// The file format of speedscope.app: each stack once, as long as it took.
fn speedscope(v: &Named, title: &str) -> String {
    let (mut frames, mut at) = (vec![], HashMap::new());
    let (mut samples, mut weights, mut total) = (vec![], vec![], 0u128);
    for (s, ns) in v {
        let ids: Vec<String> = s
            .iter()
            .map(|n| {
                at.entry(n).or_insert_with(|| {
                    frames.push(format!("{{\"name\":{}}}", esc(n)));
                    frames.len() - 1
                })
                .to_string()
            })
            .collect();
        samples.push(format!("[{}]", ids.join(",")));
        weights.push(ns.to_string());
        total += *ns as u128;
    }
    format!(
        "{{\"$schema\":\"https://www.speedscope.app/file-format-schema.json\",\"shared\":{{\"frames\":[{}]}},\"profiles\":[{{\"type\":\"sampled\",\"name\":{},\"unit\":\"nanoseconds\",\"startValue\":0,\"endValue\":{total},\"samples\":[{}],\"weights\":[{}]}}],\"activeProfileIndex\":0,\"exporter\":\"Fledge\"}}\n",
        frames.join(","), esc(title), samples.join(","), weights.join(",")
    )
}

/// The trace event format of the Chrome trace viewer (chrome://tracing, ui.perfetto.dev): the stacks merged into one
/// tree, each call as long as all its samples, in the order of the sorted stacks; times in microseconds.
fn trace(v: &Named) -> String {
    struct Node<'a> {
        name: &'a str,
        ns: u64,
        kids: Vec<usize>,
    }
    let mut t = vec![Node { name: "", ns: 0, kids: vec![] }];
    for (s, ns) in v {
        let mut at = 0;
        t[0].ns += ns;
        for n in s {
            let k = match t[at].kids.iter().find(|k| t[**k].name == n.as_str()) {
                Some(k) => *k,
                None => {
                    t.push(Node { name: n, ns: 0, kids: vec![] });
                    let k = t.len() - 1;
                    t[at].kids.push(k);
                    k
                }
            };
            t[k].ns += ns;
            at = k;
        }
    }
    let mut ev = vec![
        "{\"name\":\"process_name\",\"ph\":\"M\",\"pid\":1,\"tid\":1,\"args\":{\"name\":\"Fledge\"}}".to_string(),
        "{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":1,\"args\":{\"name\":\"all threads\"}}".to_string(),
    ];
    // (node, start in ns); a node's children start where it starts, one after the other
    let mut todo = vec![(0, 0u64)];
    while let Some((k, start)) = todo.pop() {
        let n = &t[k];
        if k > 0 {
            ev.push(format!(
            "{{\"name\":{},\"cat\":\"fledge\",\"ph\":\"X\",\"pid\":1,\"tid\":1,\"ts\":{:.3},\"dur\":{:.3}}}",
            esc(n.name),
            start as f64 / 1000.0,
            n.ns as f64 / 1000.0
            ));
        }
        let mut at = start;
        let mut kids = vec![];
        for c in &n.kids {
            kids.push((*c, at));
            at += t[*c].ns;
        }
        todo.extend(kids.into_iter().rev());
    }
    format!("{{\"traceEvents\":[\n{}\n],\"displayTimeUnit\":\"ms\",\"otherData\":{{\"exporter\":\"Fledge\"}}}}\n", ev.join(",\n"))
}

/// The result of `fledge profile`: the files of `-o`, and the last line of standard error. Once.
/// `fledge run` calls it too: on Windows the end of a Rust program does not run what `atexit` was given.
pub fn report() {
    if !on() {
        return;
    }
    // held to the end: the other thread that may end the process waits until all is written
    let mut g = DATA.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = g.take() else { return };
    let wall = d.start.elapsed().as_secs_f64();
    let v = named(&d.stacks, &|f| d.funcs[f as usize].name.clone());
    let mut wrong = String::new();
    for o in &d.opts.out {
        let text = if o.ends_with(".trace.json") {
            trace(&v)
        } else if o.ends_with(".json") {
            // the file of the program: the first one that is not a standard module
            speedscope(&v, &d.files.iter().find(|f| !f.2).map_or(String::new(), |f| f.1.clone()))
        } else {
            folded(&v)
        };
        if let Err(e) = std::fs::write(o, text) {
            wrong = format!(",\"error\":{}", esc(&format!("cannot write {o}: {e}")));
        }
    }
    let all: u64 = d.stacks.values().sum();
    let percent = |ns: u64| if all == 0 { 0.0 } else { ns as f64 * 100.0 / all as f64 };
    // by function: ns of its own, and with what it called; a function that calls itself counts once per stack
    let mut sum: HashMap<u32, (u64, u64)> = HashMap::new();
    for (s, ns) in &d.stacks {
        if let Some(f) = s.last().filter(|f| **f != CUT) {
            sum.entry(*f).or_default().0 += ns;
        }
        let mut each = s.clone();
        each.sort_unstable();
        each.dedup();
        each.iter().filter(|f| **f != CUT).for_each(|f| sum.entry(*f).or_default().1 += ns);
    }
    let outside = d.stacks.get(&vec![]).copied().unwrap_or(0);
    let mut funcs: Vec<(u32, (u64, u64))> = sum.into_iter().collect();
    funcs.sort_by_key(|(f, (own, total))| (std::cmp::Reverse(*own), std::cmp::Reverse(*total), *f));
    funcs.truncate(20);
    let mut lines: Vec<(usize, u64)> = d.lines.iter().map(|(l, ns)| (*l, *ns)).collect();
    lines.sort_by_key(|(l, ns)| (std::cmp::Reverse(*ns), *l));
    lines.truncate(10);
    let place = |line: usize| {
        let k = d.files.partition_point(|f| f.0 < line).max(1) - 1;
        let at = line - d.files[k].0;
        (d.files[k].1.as_str(), at, d.src[k].lines().nth(at.max(1) - 1).unwrap_or("").trim())
    };
    if d.opts.text {
        let mut t = format!("{:.3} s, {:.3} s of processor time, {} samples\n  self  total  function\n", wall, all as f64 / 1e9, d.samples);
        for (f, (own, total)) in &funcs {
            let f = &d.funcs[*f as usize];
            let (file, at, _) = place(f.from);
            t += &format!("{:5.1}% {:5.1}%  {}  {file}:{at}\n", percent(*own), percent(*total), f.name);
        }
        if outside > 0 {
            t += &format!("{:5.1}%         (outside of Fledge code)\n", percent(outside));
        }
        t += "  self  line\n";
        for (l, ns) in &lines {
            let (file, at, src) = place(*l);
            t += &format!("{:5.1}%  {file}:{at}  {src}\n", percent(*ns));
        }
        eprint!("{t}");
        return;
    }
    let fs: Vec<String> = funcs
        .iter()
        .map(|(f, (own, total))| {
            let f = &d.funcs[*f as usize];
            let (file, at, _) = place(f.from);
            format!("{{\"name\":{},\"file\":{},\"at\":\"{at}\",\"self\":{:.1},\"total\":{:.1}}}", esc(&f.name), esc(file), percent(*own), percent(*total))
        })
        .collect();
    let ls: Vec<String> = lines
        .iter()
        .map(|(l, ns)| {
            let (file, at, src) = place(*l);
            format!("{{\"file\":{},\"at\":\"{at}\",\"self\":{:.1},\"source\":{}}}", esc(file), percent(*ns), esc(src))
        })
        .collect();
    eprintln!(
        "{{\"profile\":{{\"seconds\":{wall:.3},\"cpu_seconds\":{:.3},\"samples\":{},\"outside\":{:.1},\"functions\":[{}],\"lines\":[{}]{wrong}}}}}",
        all as f64 / 1e9, d.samples, percent(outside), fs.join(","), ls.join(",")
    );
}

// ---- embedded programs (fledge_set_profiling): calls in the interpreter, on the thread of the host that calls

/// The profile of one embedded program.
#[derive(Default)]
pub(crate) struct Embedded {
    on: AtomicBool,
    /// stacks as profile.c gives them: the function the host called, then for each call that runs, outermost
    /// first, the code that makes it and the number of the function it calls
    stacks: Mutex<HashMap<Vec<u64>, u64>>,
}
/// The profile whose call runs now, or null; the sampler holds the lock while it adds to it.
static NOW: Mutex<usize> = Mutex::new(0);
/// Programs with profiling on: the sampler thread ends when there are none.
static USERS: Mutex<(usize, bool)> = Mutex::new((0, false));
extern "C" fn vm_sample(_: *mut c_void, o: *const Out, ns: u64, vm: i64) {
    let now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    if vm == 0 || *now == 0 {
        return;
    }
    let (o, e) = unsafe { (&*o, &*(*now as *const Embedded)) };
    let mut key = vec![unsafe { fprof_root() } as u64, o.cut as u64];
    key.extend(o.at[..o.n as usize].chunks_exact(2).rev().flatten());
    *e.stacks.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default() += ns;
}
static TID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn sampler() {
    let mut last = 0;
    loop {
        std::thread::sleep(Duration::from_millis(1));
        {
            let mut u = USERS.lock().unwrap_or_else(|e| e.into_inner());
            if u.0 == 0 {
                u.1 = false;
                return;
            }
        }
        let tid = TID.load(Relaxed);
        if tid != 0 {
            // the time of a thread before its first profiled call does not count
            unsafe { fprof_tick(if tid == last { Some(vm_sample) } else { None }, std::ptr::null_mut(), tid) };
            last = tid;
        }
    }
}
impl Embedded {
    /// Turn it on, with an empty profile, or off; what was measured stays.
    pub(crate) fn set(&self, on: bool) {
        let was = self.on.swap(on, Relaxed);
        if on {
            self.stacks.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        let mut u = USERS.lock().unwrap_or_else(|e| e.into_inner());
        u.0 = u.0 + on as usize - was as usize;
        if u.0 > 0 && !u.1 {
            u.1 = true;
            std::thread::spawn(sampler);
        }
    }
    #[inline(always)]
    pub(crate) fn on(&self) -> bool {
        self.on.load(Relaxed)
    }
    /// Saved stacks identify bytecode by address. Keep those addresses reserved.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn has_samples(&self) -> bool {
        !self.stacks.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }
    /// A call of function `f` starts on this thread; it ends when the result is dropped.
    pub(crate) fn call(&self, f: usize, vm: *const c_void) -> Running {
        let tid = unsafe { fprof_self() };
        TID.store(tid, Relaxed);
        let before = std::mem::replace(&mut *NOW.lock().unwrap_or_else(|e| e.into_inner()), self as *const Embedded as usize);
        let mut old = Target { vm: std::ptr::null(), tid: 0, root: 0, on: 0 };
        unsafe { fprof_target(&Target { vm, tid, root: f as i64, on: 1 }, &mut old) };
        Running { old, before }
    }
    /// The profile as folded stacks or for speedscope.app. `of`: the number of a function by its code.
    pub(crate) fn text(&self, names: &dyn Fn(usize) -> String, of: &dyn Fn(u64) -> Option<usize>, scope: bool) -> String {
        let mut stacks: HashMap<Vec<u32>, u64> = HashMap::new();
        for (k, ns) in self.stacks.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            let mut s = if k[1] != 0 { vec![CUT] } else { vec![k[0] as u32] };
            for call in k[2..].chunks_exact(2) {
                // a call through C or Rust code (sort_by, a function value) leaves no mark of its own
                if let Some(i) = of(call[0]).filter(|i| s.last() != Some(&(*i as u32))) {
                    s.push(i as u32);
                }
                s.push(call[1] as u32);
            }
            *stacks.entry(s).or_default() += ns;
        }
        let v = named(&stacks, &|f| names(f as usize));
        if scope { speedscope(&v, "Fledge") } else { folded(&v) }
    }
}
impl Drop for Embedded {
    fn drop(&mut self) {
        self.set(false);
    }
}
/// A profiled call; the one around it goes on when it ends.
pub(crate) struct Running {
    old: Target,
    before: usize,
}
impl Drop for Running {
    fn drop(&mut self) {
        unsafe { fprof_target(&self.old, std::ptr::null_mut()) };
        *NOW.lock().unwrap_or_else(|e| e.into_inner()) = self.before;
    }
}
