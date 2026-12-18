//! The C embedding API of libfledge: compile Fledge source, call its functions with ints, floats, bools and
//! texts, and let it call functions of the host. Declared in include/fledge.h, described in spec/embedding.md.
//! Programs run in the interpreter, so this works wherever the host runs, without making machine code.
//! A context holds host functions and the capabilities the host grants (caps.rs); a program has its limits:
//! memory, steps, time and stack for each call, and can be stopped from another thread.
use crate::ast::{Prog, Ty, B};
use crate::caps;
use crate::interp::{self, Deny, Gauge, V};
use crate::modules::Files;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

pub const FLEDGE_NONE: i32 = 0;
pub const FLEDGE_INT: i32 = 1;
pub const FLEDGE_FLOAT: i32 = 2;
pub const FLEDGE_BOOL: i32 = 3;
pub const FLEDGE_STR: i32 = 4;
pub const FLEDGE_ERROR: i32 = 5;

/// A value that crosses between the host and Fledge; see `fledge_value` in fledge.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FledgeValue {
    pub kind: i32,
    pub i: i64,
    pub f: f64,
    pub s: *const c_char,
    pub len: i64,
}
impl FledgeValue {
    fn none() -> FledgeValue {
        FledgeValue { kind: FLEDGE_NONE, i: 0, f: 0.0, s: std::ptr::null(), len: 0 }
    }
}

pub type HostFn = extern "C" fn(user: *mut c_void, args: *const FledgeValue, n: i32) -> FledgeValue;

#[derive(Clone)]
struct Host {
    header: String,
    name: String,
    f: HostFn,
    user: usize,
}
/// Host functions and capabilities for the programs compiled in it. The functions without a context use DEFAULT.
pub struct Context {
    hosts: Mutex<Vec<Host>>,
    /// bits of caps::NAMES
    caps: AtomicU32,
}
static DEFAULT: Context = Context { hosts: Mutex::new(vec![]), caps: AtomicU32::new(0) };
fn context<'a>(c: *const Context) -> &'a Context {
    unsafe { c.as_ref() }.unwrap_or(&DEFAULT)
}
/// The runtime keeps one error at a time, so one call runs at a time.
static ONE: Mutex<()> = Mutex::new(());
thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

/// Calls take `&Program`: fledge_interrupt may come from another thread while one runs.
pub struct Program {
    /// the checked program and its functions by name, which fledge_reload replaces
    shape: Mutex<(Prog, HashMap<String, usize>)>,
    code: interp::Program,
    /// the text of the last value, until the next call
    last: Mutex<CString>,
    /// bytes of stack a call may use
    room: AtomicU64,
    /// limits of each call, 0 for none: bytes of memory, steps, microseconds
    memory: AtomicU64,
    steps: AtomicU64,
    micros: AtomicU64,
    /// set by fledge_set_interruptible: calls count steps, so that fledge_interrupt can stop them
    interruptible: AtomicBool,
    /// set by fledge_interrupt; cleared when a call starts
    stop: AtomicBool,
    /// steps that the last call took
    used: AtomicU64,
    /// host functions and capabilities (bits of caps::NAMES) of its context when it was compiled; fledge_reload
    /// keeps them
    hosts: Vec<Host>,
    caps: u32,
}

fn error(code: &str, msg: &str) -> String {
    format!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", crate::diag::esc(msg))
}
fn give(out: *mut *mut c_char, e: String) {
    if !out.is_null() {
        unsafe { *out = CString::new(e).unwrap_or_default().into_raw() };
    }
}
unsafe fn text<'a>(s: *const c_char) -> &'a str {
    if s.is_null() {
        ""
    } else {
        CStr::from_ptr(s).to_str().unwrap_or("")
    }
}

/// Types that cross between the host and Fledge.
fn plain(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Long | Ty::Float | Ty::Bool | Ty::Str | Ty::Void)
}
/// A Fledge value of type `t` from a host value.
fn to_fledge(v: &FledgeValue, t: &Ty) -> Result<V, &'static str> {
    Ok(match (t, v.kind) {
        (Ty::Int, FLEDGE_INT) if i32::try_from(v.i).is_ok() => v.i as V,
        (Ty::Int, FLEDGE_INT) => return Err("does not fit in int"),
        (Ty::Long, FLEDGE_INT) => v.i as V,
        (Ty::Float, FLEDGE_FLOAT) => interp::of_float(v.f),
        (Ty::Float, FLEDGE_INT) => interp::of_float(v.i as f64),
        (Ty::Bool, FLEDGE_BOOL | FLEDGE_INT) => (v.i != 0) as V,
        (Ty::Str, FLEDGE_STR) => {
            let b = if v.s.is_null() {
                &[][..]
            } else if v.len >= 0 {
                unsafe { std::slice::from_raw_parts(v.s as *const u8, v.len as usize) }
            } else {
                unsafe { CStr::from_ptr(v.s).to_bytes() }
            };
            interp::text(b)
        }
        (Ty::Void, _) => 0,
        _ => return Err("has the wrong kind"),
    })
}
/// A host value from a Fledge value of type `t`. A text points into `keep`.
fn from_fledge(v: V, t: &Ty, keep: &mut CString) -> FledgeValue {
    let mut r = FledgeValue::none();
    match t {
        Ty::Int | Ty::Long => (r.kind, r.i) = (FLEDGE_INT, v as i64),
        Ty::Float => (r.kind, r.f) = (FLEDGE_FLOAT, interp::float(v)),
        Ty::Bool => (r.kind, r.i) = (FLEDGE_BOOL, v as i64),
        Ty::Str => {
            let b = unsafe { interp::bytes(v) };
            // a NUL inside stays: `len` counts all bytes
            let mut owned = b.to_vec();
            owned.push(0);
            *keep = CString::from_vec_with_nul(owned).unwrap_or_else(|e| unsafe { CString::from_vec_with_nul_unchecked(e.into_bytes()) });
            (r.kind, r.s, r.len) = (FLEDGE_STR, keep.as_ptr(), b.len() as i64);
        }
        _ => {}
    }
    r
}

/// Add a function of the host, for programs compiled from now on. `header` is its Fledge header, such as
/// `fn clamp(x: int, lo: int, hi: int) -> int`. Gives 0, or 1 when the header is not one.
#[no_mangle]
pub extern "C" fn fledge_host(header: *const c_char, f: HostFn, user: *mut c_void) -> i32 {
    fledge_context_host(std::ptr::null_mut(), header, f, user)
}

/// A new context: no host functions, no capabilities.
#[no_mangle]
pub extern "C" fn fledge_context_new() -> *mut Context {
    Box::into_raw(Box::new(Context { hosts: Mutex::new(vec![]), caps: AtomicU32::new(0) }))
}
/// Programs compiled in `c` keep working after it is freed.
#[no_mangle]
pub extern "C" fn fledge_context_free(c: *mut Context) {
    if !c.is_null() {
        drop(unsafe { Box::from_raw(c) });
    }
}
/// Grant the capabilities in `names` ("fs,net"; "all") to programs compiled in `c` (null: the default context)
/// from now on. Gives 0, or 1 for a name that is not one of caps::NAMES, and then grants nothing.
#[no_mangle]
pub extern "C" fn fledge_allow(c: *mut Context, names: *const c_char) -> i32 {
    match caps::bits(unsafe { text(names) }) {
        Some(b) => {
            context(c).caps.fetch_or(b, Relaxed);
            0
        }
        None => 1,
    }
}
/// fledge_host for context `c` (null: the default context).
#[no_mangle]
pub extern "C" fn fledge_context_host(c: *mut Context, header: *const c_char, f: HostFn, user: *mut c_void) -> i32 {
    let header = unsafe { text(header) }.trim().to_string();
    let Some(rest) = header.strip_prefix("fn ") else { return 1 };
    let name: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if name.is_empty() || !header.contains('(') || header.contains('{') || header.contains('\n') {
        return 1;
    }
    let mut hosts = context(c).hosts.lock().unwrap_or_else(|e| e.into_inner());
    hosts.retain(|h| h.name != name);
    hosts.push(Host { header, name, f, user: user as usize });
    0
}

/// Compile a program. Gives it, or null and the errors as JSON in `*error` (free with fledge_free_error).
#[no_mangle]
pub extern "C" fn fledge_compile(source: *const c_char, error: *mut *mut c_char) -> *mut Program {
    fledge_context_compile(std::ptr::null_mut(), source, error)
}
/// fledge_compile in context `c` (null: the default context).
#[no_mangle]
pub extern "C" fn fledge_context_compile(c: *mut Context, source: *const c_char, error: *mut *mut c_char) -> *mut Program {
    let src = unsafe { text(source) };
    match compile(context(c), src) {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => {
            give(error, e);
            std::ptr::null_mut()
        }
    }
}

/// The program of `src` with the host functions `hosts` added, checked, and what it may not do with the
/// capabilities `granted` (bits of caps::NAMES).
fn front(src: &str, hosts: &[Host], granted: u32) -> Result<(Prog, Deny), String> {
    let has = |cap: usize| granted & (1 << cap) != 0;
    interp::EMBEDDED.store(true, Relaxed);
    // each host function stands in the program with a body that the interpreter replaces
    let mut all = src.to_string();
    for h in hosts {
        let ret = h.header.rsplit_once("->").map(|x| x.1.trim()).filter(|_| h.header.rfind(')') < h.header.rfind("->"));
        let value = match ret {
            None => "",
            Some("int" | "long") => "0",
            Some("f64" | "double") => "0.0",
            Some("bool") => "false",
            Some("str") => "\"\"",
            Some(t) => return Err(error("FDG0006", &format!("host function `{}` gives {t}; host functions take and give int, long, f64, bool and str", h.name))),
        };
        all += &format!("\n{} {{\n    return {value}\n}}\n", h.header);
    }
    let name = "embedded.fdg";
    let denied = |cap: usize, what: &str| error("FDG1027", &format!("capability `{}` is not granted: {what}; the host allows it with fledge_allow", caps::NAMES[cap]));
    // files of the program besides the source come from the disk: refused before anything is read
    if !has(caps::FS) {
        for l in src.lines() {
            let Some(rest) = l.trim_start().strip_prefix("use ") else { continue };
            let m = rest.split_whitespace().next().unwrap_or("");
            if crate::stdlib::get(m).is_none() {
                return Err(denied(caps::FS, &format!("`use {m}` reads a file")));
            }
        }
    }
    let mut files = Files::read(name, HashMap::from([(name.to_string(), all)])).map_err(|e| error("FDG0000", &e))?;
    if !has(caps::FS) {
        if let Some(f) = files.all.iter().skip(1).find(|f| !f.std) {
            return Err(denied(caps::FS, &format!("`use {}` reads a file", f.path)));
        }
    }
    // `link` loads C libraries and compiles C files of the program
    if !has(caps::FFI) {
        for f in files.all.iter().filter(|f| !f.std) {
            if files.src[f.base..f.end].lines().any(|l| l.trim_start().strip_prefix("link").is_some_and(|r| r.starts_with([' ', '\t', '"']))) {
                return Err(denied(caps::FFI, "`link` loads C code"));
            }
        }
    }
    let prog = files.front().map_err(|e| crate::diag::report(&files, &e))?;
    // what the program may not call
    let mut deny = Deny::default();
    for (i, f) in prog.funcs.iter().enumerate() {
        let Some(x) = &f.ext else { continue };
        let file = &files.all[files.at(f.sp.s)];
        let module = file.std.then_some(file.path.as_str());
        if let Some(cap) = caps::of_extern(module, &x.sym).filter(|c| !has(*c)) {
            deny.funcs.insert(i, cap as i64);
        }
    }
    for b in [B::ReadFile, B::WriteFile, B::FileExists, B::ReadInput, B::Args, B::Conc] {
        if let Some(cap) = caps::of_builtin(b).filter(|c| !has(*c)) {
            deny.builtins.push((b, cap as i64));
        }
    }
    interp::prepare(&prog).map_err(|e| error("FDG0009", &e))?;
    Ok((prog, deny))
}

/// Functions callable by name; not those in `gone` (removed by a reload, whose code stays).
fn names_of(prog: &Prog, gone: &[String]) -> HashMap<String, usize> {
    let mut names = HashMap::new();
    for (i, f) in prog.funcs.iter().enumerate().filter(|f| !f.1.is_test && !gone.contains(&f.1.name)) {
        names.entry(f.name.clone()).or_insert(i);
    }
    names
}

/// The code of each host function: its index in `prog`, how many values it takes, and what it does.
type Native = (usize, usize, Box<dyn Fn(&[V]) -> V>);
fn natives(prog: &Prog, names: &HashMap<String, usize>, hosts: Vec<Host>) -> Result<Vec<Native>, String> {
    let mut out: Vec<Native> = vec![];
    for h in hosts {
        let i = names[&h.name];
        let f = &prog.funcs[i];
        let tys: Vec<Ty> = f.locals[..f.nparams].to_vec();
        let ret = f.ret_ty.clone();
        if !tys.iter().chain([&ret]).all(plain) {
            return Err(error("FDG0006", &format!("host function `{}`: host functions take and give int, long, f64, bool and str", h.name)));
        }
        let n = tys.len();
        out.push((
            i,
            n,
            Box::new(move |args| {
                let mut keep: Vec<CString> = (0..args.len()).map(|_| CString::default()).collect();
                let vals: Vec<FledgeValue> = args.iter().zip(&tys).zip(&mut keep).map(|((v, t), k)| from_fledge(*v, t, k)).collect();
                let r = (h.f)(h.user as *mut c_void, vals.as_ptr(), vals.len() as i32);
                // an error jumps over this frame: free what it holds first, and make the message in memory of
                // the runtime, which the call frees
                let out = if r.kind == FLEDGE_ERROR {
                    Err(interp::text(if r.s.is_null() { b"error" } else { unsafe { CStr::from_ptr(r.s) }.to_bytes() }))
                } else {
                    to_fledge(&r, &ret).map_err(|_| interp::text(format!("host function `{}` gave a value of the wrong kind", h.name).as_bytes()))
                };
                drop((keep, vals));
                match out {
                    Ok(v) => v,
                    Err(msg) => interp::raise(msg),
                }
            }),
        ));
    }
    Ok(out)
}

/// Room for functions that fledge_reload adds.
const ROOM: usize = 1024;

fn compile(cx: &Context, src: &str) -> Result<Program, String> {
    let hosts = cx.hosts.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let caps = cx.caps.load(Relaxed);
    let (prog, deny) = front(src, &hosts, caps)?;
    let names = names_of(&prog, &[]);
    let mut code = interp::Program::sandboxed(&prog, false, prog.funcs.len() + ROOM, &deny);
    for (i, n, body) in natives(&prog, &names, hosts.clone())? {
        code.set_native(i, n, body);
    }
    let zero = || AtomicU64::new(0);
    Ok(Program {
        shape: Mutex::new((prog, names)),
        code,
        last: Mutex::new(CString::default()),
        room: AtomicU64::new(1 << 20),
        memory: zero(),
        steps: zero(),
        micros: zero(),
        interruptible: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        used: zero(),
        hosts,
        caps,
    })
}

/// Only one fledge_reload at a time.
static RELOAD: Mutex<()> = Mutex::new(());

/// EXPERIMENTAL (spec/hot.md): replace the functions of `p` with those of `source`, also while a call runs (for
/// example from a host function); running calls finish with the old code, later calls of each function take the
/// new one. Gives 0; 1 with JSON in `*error` when `source` has errors; 2 when the change needs a new program
/// (types or headers changed), with the reason as JSON. On 1 and 2, `p` stays as it was.
#[no_mangle]
pub extern "C" fn fledge_reload(p: *mut Program, source: *const c_char, error_out: *mut *mut c_char) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else {
        give(error_out, error("FDG0000", "no program"));
        return 1;
    };
    let _one = RELOAD.lock().unwrap_or_else(|e| e.into_inner());
    // the host functions and capabilities of the program stay those it was compiled with
    let (new, deny) = match front(unsafe { text(source) }, &p.hosts, p.caps) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    let old = p.shape.lock().unwrap_or_else(|e| e.into_inner()).0.clone();
    let mut plan = match crate::hot::plan(&old, new, p.code.room(), false) {
        Ok(plan) => plan,
        Err(why) => {
            give(error_out, format!("{{\"ok\":false,\"restart\":{why}}}"));
            return 2;
        }
    };
    let names = names_of(&plan.prog, &plan.removed);
    let natives = match natives(&plan.prog, &names, p.hosts.clone()) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    plan.install.retain(|i| !natives.iter().any(|n| n.0 == *i));
    unsafe {
        p.code.install(&plan.prog, &plan.install, &deny);
        for (i, n, body) in natives {
            p.code.set_native_shared(i, n, body);
        }
    }
    *p.shape.lock().unwrap_or_else(|e| e.into_inner()) = (plan.prog, names);
    0
}

/// Call function `name` of `p` with `n` values. Gives 0 and the value in `*result`; 1 when there is no such
/// function or the values do not fit its parameters; 101 for a runtime error. Errors are JSON in `*error`.
#[no_mangle]
pub extern "C" fn fledge_call(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else {
        give(error_out, error("FDG0000", "no program"));
        return 1;
    };
    if INSIDE.get() {
        give(error_out, error("FDG0000", "fledge_call inside a host function is not supported"));
        return 1;
    }
    let name = unsafe { text(name) };
    let args: &[FledgeValue] = if n <= 0 || args.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(args, n as usize) } };
    let shape = p.shape.lock().unwrap_or_else(|e| e.into_inner());
    let Some(&i) = shape.1.get(name) else {
        give(error_out, error("FDG0005", &format!("there is no function `{name}`")));
        return 1;
    };
    let f = &shape.0.funcs[i];
    if args.len() != f.nparams {
        give(error_out, error("FDG0006", &format!("`{name}` takes {} values, not {}", f.nparams, args.len())));
        return 1;
    }
    let (tys, ret) = (f.locals[..f.nparams].to_vec(), f.ret_ty.clone());
    drop(shape);
    if !tys.iter().chain([&ret]).all(plain) {
        give(error_out, error("FDG0006", &format!("`{name}` takes or gives a type other than int, long, f64, bool or str")));
        return 1;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    INSIDE.set(true);
    p.stop.store(false, Relaxed);
    let mark = interp::mark();
    let mut vals = vec![];
    for (k, (a, t)) in args.iter().zip(&tys).enumerate() {
        match to_fledge(a, t) {
            Ok(v) => vals.push(v),
            Err(why) => {
                interp::release(mark);
                INSIDE.set(false);
                give(error_out, error("FDG0006", &format!("value {} of `{name}` {why}", k + 1)));
                return 1;
            }
        }
    }
    // steps are counted only with a limit of steps or time, or for fledge_interrupt: else the call runs the
    // code that does not count, at full speed
    let (steps, micros) = (p.steps.load(Relaxed), p.micros.load(Relaxed));
    let mut gauge = (steps > 0 || micros > 0 || p.interruptible.load(Relaxed)).then(|| Gauge::new(steps, micros, &p.stop));
    let memory = p.memory.load(Relaxed).min(i64::MAX as u64) as i64;
    interp::limit_memory(memory);
    let r = p.code.call(i, &vals, p.room.load(Relaxed) as usize, gauge.as_mut());
    p.used.store(gauge.map_or(0, |g| g.used()), Relaxed);
    let code = match r {
        Ok(v) => {
            if !result.is_null() {
                let mut last = p.last.lock().unwrap_or_else(|e| e.into_inner());
                let r = from_fledge(v, &ret, &mut last);
                unsafe { *result = r };
            }
            0
        }
        Err(e) => {
            // a host function has no line
            let e = e.replace(",\"line\":0}", "}");
            give(error_out, format!("{{\"ok\":false,\"runtime_error\":{e}}}"));
            101
        }
    };
    // nothing that the call made can be reached any more: Fledge has no global variables
    interp::release(mark);
    interp::limit_memory(0);
    INSIDE.set(false);
    code
}

/// Bytes of stack below the caller that calls of `p` may use; 1 MB at first. A call that would need more stops
/// with FDG1009.
#[no_mangle]
pub extern "C" fn fledge_set_stack(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.room.store(bytes, Relaxed);
    }
}

/// Bytes of memory that each call of `p` may hold; 0 (at first): no limit. A call that would need more stops with
/// FDG1023, and all it made is freed.
#[no_mangle]
pub extern "C" fn fledge_set_memory(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.memory.store(bytes, Relaxed);
    }
}
/// Steps that each call of `p` may take (each call of a function and each round of a loop is one); 0 (at first):
/// no limit. A call that would take more stops with FDG1024, at the same place every time.
#[no_mangle]
pub extern "C" fn fledge_set_steps(p: *mut Program, steps: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.steps.store(steps, Relaxed);
    }
}
/// Microseconds that each call of `p` may run; 0 (at first): no limit. A call that runs longer stops with FDG1025.
#[no_mangle]
pub extern "C" fn fledge_set_time(p: *mut Program, micros: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.micros.store(micros, Relaxed);
    }
}
/// Whether calls of `p` can be stopped by fledge_interrupt (0 at first). They then count steps, as with a limit
/// of steps or time, which costs a little speed.
#[no_mangle]
pub extern "C" fn fledge_set_interruptible(p: *mut Program, on: i32) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.interruptible.store(on != 0, Relaxed);
    }
}
/// Stop the call of `p` that runs now, from any thread; it ends with FDG1026. Does nothing when none runs, or
/// when the call counts no steps: no limit of steps or time, and not fledge_set_interruptible.
#[no_mangle]
pub extern "C" fn fledge_interrupt(p: *mut Program) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.stop.store(true, Relaxed);
    }
}
/// Steps that the last call of `p` took; 0 when it counted none (see fledge_interrupt).
#[no_mangle]
pub extern "C" fn fledge_steps(p: *mut Program) -> u64 {
    unsafe { p.as_ref() }.map_or(0, |p| p.used.load(Relaxed))
}

#[no_mangle]
pub extern "C" fn fledge_free(p: *mut Program) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

#[no_mangle]
pub extern "C" fn fledge_free_error(e: *mut c_char) {
    if !e.is_null() {
        drop(unsafe { CString::from_raw(e) });
    }
}
