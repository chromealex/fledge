//! The C embedding API of libfledge: compile Fledge source, call its functions with ints, floats, bools and
//! texts, and let it call functions of the host. Declared in include/fledge.h, described in spec/embedding.md.
//! Programs run in the interpreter, so this works wherever the host runs, without making machine code.
use crate::ast::{Prog, Ty};
use crate::interp::{self, V};
use crate::modules::Files;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    cost: u64,
}
/// What programs compiled from now on may do (spec/permissions.md): nothing until fledge_allow.
static GRANT: Mutex<Vec<crate::caps::Item>> = Mutex::new(vec![]);
/// Functions of the host, for all programs compiled after they were added.
static HOSTS: Mutex<Vec<Host>> = Mutex::new(vec![]);
/// The runtime keeps one error at a time, so one call runs at a time.
static ONE: Mutex<()> = Mutex::new(());
thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    static HOST_CALLS: Cell<(u64, u64)> = const { Cell::new((u64::MAX, 0)) };
    static HOST_COST: Cell<(u64, u64)> = const { Cell::new((u64::MAX, 0)) };
}

pub struct Program {
    grant: Vec<crate::caps::Item>,
    hosts: Vec<Host>,
    /// the checked program and its functions by name, which fledge_reload replaces
    shape: Mutex<(Prog, HashMap<String, usize>)>,
    code: interp::Program,
    /// the text of the last value, until the next call
    last: Mutex<Vec<u8>>,
    /// bytes of stack a call may use
    room: AtomicUsize,
    max_input_bytes: AtomicUsize,
    max_output_bytes: AtomicUsize,
    print_budget: std::sync::atomic::AtomicU64,
    host_budget: std::sync::atomic::AtomicU64,
    last_host_calls: std::sync::atomic::AtomicU64,
    host_cost_budget: std::sync::atomic::AtomicU64,
    last_host_cost: std::sync::atomic::AtomicU64,
    last_execution: Mutex<FledgeExecutionStats>,
    profiling: std::sync::atomic::AtomicBool,
    last_profile: Mutex<FledgeProfileStats>,
    function_counts: Mutex<Vec<u64>>,
    function_times: Mutex<Vec<FledgeFunctionTime>>,
    function_edges: Mutex<Vec<FledgeCallEdge>>,
    profile_names: Mutex<Vec<String>>,
    folded_profile: Mutex<String>,
    profile_session: std::sync::atomic::AtomicU64,
    profile_context: AtomicUsize,
    speedscope_profile: Mutex<String>,
    trace_enabled: std::sync::atomic::AtomicBool,
    trace_profile: Mutex<String>,
    fuel: std::sync::atomic::AtomicU64,
    timeout_ms: std::sync::atomic::AtomicU64,
    alloc_budget: std::sync::atomic::AtomicU64,
    deny_workers: std::sync::atomic::AtomicBool,
    last_alloc_bytes: std::sync::atomic::AtomicU64,
    cancel_epoch: std::sync::atomic::AtomicU64,
}

extern "C" { fn tn_task_retire_session(session: u64); fn tn_profile_context_new(id: u64) -> *mut c_void; fn tn_profile_context_swap(p: *mut c_void) -> *mut c_void; fn tn_profile_context_retire(p: *mut c_void); }
impl Drop for Program {
    fn drop(&mut self) {
        let session = self.profile_session.load(Ordering::Relaxed);
        unsafe { tn_profile_context_retire(self.profile_context.load(Ordering::Relaxed) as *mut c_void); }
        if session != 0 { unsafe { tn_task_retire_session(session); } }
    }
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
            if v.len < -1 || v.len > isize::MAX as i64 || (v.s.is_null() && v.len > 0) {
                return Err("has an invalid string length or pointer");
            }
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
fn from_fledge(v: V, t: &Ty, keep: &mut Vec<u8>) -> FledgeValue {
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
            *keep = owned;
            (r.kind, r.s, r.len) = (FLEDGE_STR, keep.as_ptr().cast(), b.len() as i64);
        }
        _ => {}
    }
    r
}

/// Grant capabilities to programs compiled from now on (EXPERIMENTAL, spec/permissions.md): a list such as
/// `net:api.example.com,read:./data`, `all`, or `none` (the start). Replaces the earlier grant. Gives 0, or 1 and
/// the reason as JSON in `*error` when the list is not one.
#[no_mangle]
pub extern "C" fn fledge_allow(caps: *const c_char, error: *mut *mut c_char) -> i32 {
    match crate::caps::parse(unsafe { text(caps) }, true) {
        Ok(v) => {
            *GRANT.lock().unwrap_or_else(|e| e.into_inner()) = v;
            0
        }
        Err((m, _, _)) => {
            give(error, self::error("FDG0002", &m));
            1
        }
    }
}

/// Add a function of the host, for programs compiled from now on. `header` is its Fledge header, such as
/// `fn clamp(x: int, lo: int, hi: int) -> int`. Gives 0, or 1 when the header is not one.
#[no_mangle]
pub extern "C" fn fledge_host(header: *const c_char, f: Option<HostFn>, user: *mut c_void) -> i32 {
    let Some(f) = f else { return 1 };
    let header = unsafe { text(header) }.trim().to_string();
    let Some(rest) = header.strip_prefix("fn ") else { return 1 };
    let name: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if name.is_empty() || !header.contains('(') || header.contains('{') || header.contains('\n') {
        return 1;
    }
    let mut hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    hosts.retain(|h| h.name != name);
    hosts.push(Host { header, name, f, user: user as usize, cost: 1 });
    0
}

/// Compile a program. Gives it, or null and the errors as JSON in `*error` (free with fledge_free_error).
#[no_mangle]
pub extern "C" fn fledge_compile(source: *const c_char, error: *mut *mut c_char) -> *mut Program {
    let src = unsafe { text(source) };
    match compile(src) {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => {
            give(error, e);
            std::ptr::null_mut()
        }
    }
}

/// Explicit host callback descriptor; copied during compilation.
#[repr(C)]
pub struct FledgeHostBinding {
    pub header: *const c_char,
    pub callback: Option<HostFn>,
    pub user: *mut c_void,
}

/// Compile with explicit capabilities and callback bindings, never global defaults.
#[no_mangle]
pub unsafe extern "C" fn fledge_compile_with_hosts(source: *const c_char, caps: *const c_char, bindings: *const FledgeHostBinding, count: usize, error_out: *mut *mut c_char) -> *mut Program {
    compile_host_bindings(source, caps, bindings, count, std::ptr::null(), error_out)
}

/// Optional parallel array of host-defined costs; null means unit cost.
#[no_mangle]
pub unsafe extern "C" fn fledge_compile_with_host_costs(source: *const c_char, caps: *const c_char, bindings: *const FledgeHostBinding, count: usize, costs: *const u64, error_out: *mut *mut c_char) -> *mut Program {
    compile_host_bindings(source, caps, bindings, count, costs, error_out)
}

unsafe fn compile_host_bindings(source: *const c_char, caps: *const c_char, bindings: *const FledgeHostBinding, count: usize, costs: *const u64, error_out: *mut *mut c_char) -> *mut Program {
    let build = || -> Result<Program, String> {
        if count > (isize::MAX as usize / std::mem::size_of::<FledgeHostBinding>()) || (count != 0 && bindings.is_null()) {
            return Err(error("FDG0006", "invalid host binding array"));
        }
        let grant = crate::caps::parse(text(caps), true).map_err(|(m, _, _)| error("FDG0002", &m))?;
        let entries = if count == 0 { &[][..] } else { std::slice::from_raw_parts(bindings, count) };
        let mut hosts: Vec<Host> = Vec::new();
        hosts.try_reserve_exact(count).map_err(|_| error("FDG0000", "cannot allocate host registry"))?;
        let mut names = std::collections::HashSet::new();
        names.try_reserve(count).map_err(|_| error("FDG0000", "cannot allocate host name index"))?;
        for (index, entry) in entries.iter().enumerate() {
            let f = entry.callback.ok_or_else(|| error("FDG0006", "null host callback"))?;
            let header = text(entry.header).trim().to_string();
            let rest = header.strip_prefix("fn ").ok_or_else(|| error("FDG0006", "invalid host header"))?;
            let name: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if name.is_empty() || !header.contains('(') || header.contains(['{', '}', '\n', '\r', ';']) || !names.insert(name.clone()) {
                return Err(error("FDG0006", "invalid or duplicate host binding"));
            }
            hosts.push(Host { header, name, f, user: entry.user as usize, cost: if costs.is_null() { 1 } else { *costs.add(index) } });
        }
        compile_with(text(source), grant, hosts)
    };
    match build() {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => { give(error_out, e); std::ptr::null_mut() }
    }
}

/// Compile with explicit capabilities and no registered host callbacks.
#[no_mangle]
pub unsafe extern "C" fn fledge_compile_isolated(source: *const c_char, caps: *const c_char, error_out: *mut *mut c_char) -> *mut Program {
    let grant = match crate::caps::parse(text(caps), true) {
        Ok(v) => v,
        Err((m, _, _)) => { give(error_out, error("FDG0002", &m)); return std::ptr::null_mut(); }
    };
    match compile_with(text(source), grant, vec![]) {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => { give(error_out, e); std::ptr::null_mut() }
    }
}

/// The program of `src` with the functions of the host added, checked, and the host functions.
fn front(src: &str, grant: &[crate::caps::Item], hosts: &[Host]) -> Result<(Prog, Vec<Host>), String> {
    let hosts = hosts.to_vec();
    // each host function stands in the program with a body that the interpreter replaces
    let mut all = src.to_string();
    for h in &hosts {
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
    let mut files = Files::read(name, HashMap::from([(name.to_string(), all)])).map_err(|e| error("FDG0000", &e))?;
    // the host decides what the program may do; `allow` lines of the program grant nothing here
    if grant.iter().any(|i| i.name == "all") {
        files.caps.declared = None;
    } else {
        files.caps.host = Some(grant.to_vec());
    }
    let prog = files.front().map_err(|e| crate::diag::report(&files, &e))?;
    interp::prepare(&prog).map_err(|e| error("FDG0009", &e))?;
    Ok((prog, hosts))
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
        let Some(&i) = names.get(&h.name) else {
            return Err(error("FDG0005", &format!("host function `{}` is missing from the callable program", h.name)));
        };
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
                let allowed = HOST_CALLS.with(|state| {
                    let (limit, used) = state.get();
                    if used >= limit { return false; }
                    let cost_ok = HOST_COST.with(|cost| {
                        let (cap, spent) = cost.get();
                        if cap != u64::MAX && h.cost > cap.saturating_sub(spent) { return false; }
                        cost.set((cap, spent.saturating_add(h.cost)));
                        true
                    });
                    if !cost_ok { return false; }
                    state.set((limit, used.saturating_add(1)));
                    true
                });
                if !allowed { interp::unhandled(b"host call budget exhausted"); }
                let mut keep: Vec<Vec<u8>> = (0..args.len()).map(|_| Vec::new()).collect();
                let vals: Vec<FledgeValue> = args.iter().zip(&tys).zip(&mut keep).map(|((v, t), k)| from_fledge(*v, t, k)).collect();
                let r = (h.f)(h.user as *mut c_void, vals.as_ptr(), vals.len() as i32);
                if r.kind == FLEDGE_ERROR {
                    let msg = if r.s.is_null() { b"error".to_vec() } else { unsafe { CStr::from_ptr(r.s) }.to_bytes().to_vec() };
                    interp::unhandled(&msg);
                }
                match to_fledge(&r, &ret) {
                    Ok(v) => v,
                    Err(_) => interp::unhandled(format!("host function `{}` gave a value of the wrong kind", h.name).as_bytes()),
                }
            }),
        ));
    }
    Ok(out)
}

/// Room for functions that fledge_reload adds.
const ROOM: usize = 1024;

fn compile(src: &str) -> Result<Program, String> {
    let grant = GRANT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    compile_with(src, grant, hosts)
}

fn compile_with(src: &str, grant: Vec<crate::caps::Item>, registered: Vec<Host>) -> Result<Program, String> {
    let (prog, hosts) = front(src, &grant, &registered)?;
    let names = names_of(&prog, &[]);
    let mut code = interp::Program::with_room(&prog, false, prog.funcs.len() + ROOM);
    for (i, n, body) in natives(&prog, &names, hosts)? {
        code.set_native(i, n, body);
    }
    Ok(Program { grant, hosts: registered, shape: Mutex::new((prog, names)), code, last: Mutex::new(Vec::new()), room: AtomicUsize::new(1 << 20), max_input_bytes: AtomicUsize::new(usize::MAX), max_output_bytes: AtomicUsize::new(usize::MAX), print_budget: std::sync::atomic::AtomicU64::new(u64::MAX), host_budget: std::sync::atomic::AtomicU64::new(u64::MAX), last_host_calls: std::sync::atomic::AtomicU64::new(0), host_cost_budget: std::sync::atomic::AtomicU64::new(u64::MAX), last_host_cost: std::sync::atomic::AtomicU64::new(0), last_execution: Mutex::new(FledgeExecutionStats::default()), profiling: std::sync::atomic::AtomicBool::new(false), last_profile: Mutex::new(FledgeProfileStats::default()), function_counts: Mutex::new(Vec::new()), function_times: Mutex::new(Vec::new()), function_edges: Mutex::new(Vec::new()), profile_names: Mutex::new(Vec::new()), folded_profile: Mutex::new(String::new()), profile_session: std::sync::atomic::AtomicU64::new(0), profile_context: AtomicUsize::new(0), speedscope_profile: Mutex::new(String::new()), trace_enabled: std::sync::atomic::AtomicBool::new(false), trace_profile: Mutex::new(String::new()), fuel: std::sync::atomic::AtomicU64::new(u64::MAX), timeout_ms: std::sync::atomic::AtomicU64::new(0), alloc_budget: std::sync::atomic::AtomicU64::new(u64::MAX), deny_workers: std::sync::atomic::AtomicBool::new(false), last_alloc_bytes: std::sync::atomic::AtomicU64::new(0), cancel_epoch: std::sync::atomic::AtomicU64::new(0) })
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
    let (new, hosts) = match front(unsafe { text(source) }, &p.grant, &p.hosts) {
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
    let natives = match natives(&plan.prog, &names, hosts) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    plan.install.retain(|i| !natives.iter().any(|n| n.0 == *i));
    // Publish the callable shape only after installing its code. New lookups
    // must not observe a partially published reload.
    let mut shape = p.shape.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        p.code.install(&plan.prog, &plan.install);
        for (i, n, body) in natives {
            p.code.set_native_shared(i, n, body);
        }
    }
    *shape = (plan.prog, names);
    0
}

/// Call function `name` of `p` with `n` values. Gives 0 and the value in `*result`; 1 when there is no such
/// function or the values do not fit its parameters; 101 for a runtime error. Errors are JSON in `*error`.
#[no_mangle]
pub extern "C" fn fledge_call(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    call_impl(p, name, args, n, result, error_out, false)
}

/// Like fledge_call, but a returned string belongs to the caller.
#[no_mangle]
pub extern "C" fn fledge_call_owned(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    call_impl(p, name, args, n, result, error_out, true)
}

fn call_impl(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char, owned: bool) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else {
        give(error_out, error("FDG0000", "no program"));
        return 1;
    };
    if INSIDE.get() {
        give(error_out, error("FDG0000", "fledge_call inside a host function is not supported"));
        return 1;
    }
    let name = unsafe { text(name) };
    if n < 0 || (n > 0 && args.is_null()) || (n as usize) > (isize::MAX as usize / std::mem::size_of::<FledgeValue>()) {
        give(error_out, error("FDG0006", "invalid argument count or pointer"));
        return 1;
    }
    let args: &[FledgeValue] = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(args, n as usize) } };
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
    let caps = shape.0.caps.clone();
    let profile_names = if p.profiling.load(Ordering::Relaxed) {
        shape.0.funcs.iter().map(|f| f.name.clone()).collect()
    } else { Vec::new() };
    drop(shape);
    if !tys.iter().chain([&ret]).all(plain) {
        give(error_out, error("FDG0006", &format!("`{name}` takes or gives a type other than int, long, f64, bool or str")));
        return 1;
    }
    // Check the aggregate string input budget before entering the runtime arena.
    let mut remaining = p.max_input_bytes.load(Ordering::Relaxed);
    for (arg, ty) in args.iter().zip(&tys) {
        if *ty != Ty::Str || arg.kind != FLEDGE_STR { continue; }
        if arg.len < -1 || arg.len > isize::MAX as i64 || (arg.s.is_null() && arg.len > 0) {
            give(error_out, error("FDG0006", "invalid string metadata"));
            return 1;
        }
        let len = if arg.s.is_null() { 0 } else if arg.len >= 0 { arg.len as usize } else {
            // With a finite budget, require explicit lengths rather than scanning
            // an unbounded C string.
            if remaining != usize::MAX {
                give(error_out, error("FDG0006", "finite input budget requires explicit string lengths"));
                return 1;
            }
            unsafe { CStr::from_ptr(arg.s).to_bytes().len() }
        };
        if remaining != usize::MAX {
            let Some(left) = remaining.checked_sub(len) else {
                give(error_out, error("FDG0006", "string input budget exceeded"));
                return 1;
            };
            remaining = left;
        }
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    INSIDE.set(true);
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
    crate::set_caps(caps.as_deref());
    struct Stop<'a> { epoch: &'a std::sync::atomic::AtomicU64, initial: u64, start: std::time::Instant, timeout: u64 }
    extern "C" fn check_stop(ctx: *mut c_void) -> i32 {
        let s = unsafe { &*(ctx as *const Stop<'_>) };
        (s.epoch.load(Ordering::Relaxed) != s.initial || (s.timeout != 0 && s.start.elapsed().as_millis() >= s.timeout as u128)) as i32
    }
    extern "C" {
        fn fvm_swap_fuel(fuel: u64) -> u64;
        fn fvm_set_stop(check: Option<extern "C" fn(*mut c_void) -> i32>, ctx: *mut c_void);
    }
    let mut stop = Stop { epoch: &p.cancel_epoch, initial: p.cancel_epoch.load(Ordering::Relaxed), start: std::time::Instant::now(), timeout: p.timeout_ms.load(Ordering::Relaxed) };
    unsafe { fvm_set_stop(Some(check_stop), (&mut stop as *mut Stop<'_>).cast()); }
    let configured_fuel = p.fuel.load(Ordering::Relaxed);
    let old_fuel = unsafe { fvm_swap_fuel(configured_fuel) };
    extern "C" { fn tn_swap_alloc_budget(bytes: u64) -> u64; }
    let budget = p.alloc_budget.load(Ordering::Relaxed);
    let old_alloc = unsafe { tn_swap_alloc_budget(budget) };
    extern "C" { fn tn_swap_deny_workers(deny: i32) -> i32; }
    let old_workers = unsafe { tn_swap_deny_workers(p.deny_workers.load(Ordering::Relaxed) as i32) };
    extern "C" { fn tn_swap_print_budget(bytes: u64) -> u64; }
    let old_print = unsafe { tn_swap_print_budget(p.print_budget.load(Ordering::Relaxed)) };
    let old_host_cost = HOST_COST.with(|s| s.replace((p.host_cost_budget.load(Ordering::Relaxed), 0)));
    let old_host_calls = HOST_CALLS.with(|s| s.replace((p.host_budget.load(Ordering::Relaxed), 0)));
    extern "C" {
        fn fvm_profile_begin(enabled: i32);
        fn fvm_profile_end() -> u64;
        fn tn_profile_begin(enabled: i32);
        fn tn_profile_end(alloc: *mut u64, printed: *mut u64);
    }
    let profiling = p.profiling.load(Ordering::Relaxed);
    extern "C" { fn tn_install_vm_profile_hooks(begin: unsafe extern "C" fn(i32), end: unsafe extern "C" fn() -> u64); }
    static INSTALL_VM_PROFILE: std::sync::Once = std::sync::Once::new();
    INSTALL_VM_PROFILE.call_once(|| unsafe { tn_install_vm_profile_hooks(fvm_profile_begin, fvm_profile_end); });
    unsafe { fvm_profile_begin(profiling as i32); tn_profile_begin(profiling as i32); }
    extern "C" { fn fvm_function_profile(counts: *mut u64, len: usize); }
    let mut function_counts = if profiling { vec![0u64; p.code.room()] } else { Vec::new() };
    unsafe { fvm_function_profile(function_counts.as_mut_ptr(), function_counts.len()); }
    extern "C" { fn fvm_function_events(event: Option<extern "C" fn(*mut c_void, usize, i32)>, ctx: *mut c_void); }
    extern "C" { fn tn_install_vm_event_hook(hook: unsafe extern "C" fn(Option<extern "C" fn(*mut c_void, usize, i32)>, *mut c_void)); }
    static INSTALL_VM_EVENTS: std::sync::Once = std::sync::Once::new();
    INSTALL_VM_EVENTS.call_once(|| unsafe { tn_install_vm_event_hook(fvm_function_events); });
    type Event = extern "C" fn(*mut c_void, usize, i32);
    extern "C" {
        fn fvm_get_function_events(event: *mut Option<Event>, ctx: *mut *mut c_void);
        fn tn_install_vm_get_events_hook(hook: unsafe extern "C" fn(*mut Option<Event>, *mut *mut c_void));
    }
    static INSTALL_VM_GET_EVENTS: std::sync::Once = std::sync::Once::new();
    INSTALL_VM_GET_EVENTS.call_once(|| unsafe { tn_install_vm_get_events_hook(fvm_get_function_events); });

    extern "C" { fn tn_profile_clock_ns() -> u64; }
    let mut timing = FunctionTiming { trace: if profiling && p.trace_enabled.load(Ordering::Relaxed) { Some(Vec::new()) } else { None }, origin: std::time::Instant::now(), clock_origin: unsafe { tn_profile_clock_ns() }, paths: HashMap::new(), edges: HashMap::new(), frames: Vec::new(), slots: if profiling { vec![FledgeFunctionTime::default(); function_counts.len()] } else { Vec::new() }, valid: true };
    if profiling { unsafe { fvm_function_events(Some(function_event), (&mut timing as *mut FunctionTiming).cast()); } }
    extern "C" { fn tn_profile_swap_session(id: u64) -> u64; }
    static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let session = if profiling {
        NEXT_SESSION.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1)).unwrap_or(0)
    } else { 0 };
    let context = if session != 0 { unsafe { tn_profile_context_new(session) } } else { std::ptr::null_mut() };
    let old_context = unsafe { tn_profile_context_swap(context) };
    let old_session = unsafe { tn_profile_swap_session(session) };
    let execution_start = std::time::Instant::now();
    let r = p.code.call(i, &vals, p.room.load(Ordering::Relaxed));
    let elapsed_ns = execution_start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
    let runtime_failed = r.is_err();
    unsafe { tn_profile_swap_session(old_session); tn_profile_context_swap(old_context); }
    let previous_context = p.profile_context.swap(context as usize, Ordering::AcqRel);
    unsafe { tn_profile_context_retire(previous_context as *mut c_void); }
    let previous_session = p.profile_session.swap(session, Ordering::AcqRel);
    if previous_session != 0 && previous_session != session {
        unsafe { tn_task_retire_session(previous_session); }
    }
    unsafe { fvm_function_events(None, std::ptr::null_mut()); }
    // Runtime errors may bypass exits through longjmp; do not publish partial timing.
    if runtime_failed || !timing.valid || !timing.frames.is_empty() { timing.slots.clear(); }
    let mut edges = Vec::new();
    if profiling && !runtime_failed && timing.valid && timing.frames.is_empty() {
        edges.extend(timing.edges.into_iter().map(|((caller, callee), (calls, inclusive_ns))| FledgeCallEdge { caller: caller as u64, callee: callee as u64, calls, inclusive_ns }));
        edges.sort_unstable_by_key(|e| (e.caller, e.callee));
    }
    *p.function_edges.lock().unwrap_or_else(|e| e.into_inner()) = edges;
    let mut folded = String::new();
    let mut speedscope = String::new();
    if profiling && !runtime_failed && timing.valid && timing.frames.is_empty() {
        use std::fmt::Write;
        let mut paths: Vec<_> = timing.paths.into_iter().collect();
        paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        // Sampled Speedscope representation: each distinct stack is weighted
        // by exclusive elapsed time, not a chronological event trace.
        let mut frames = Vec::new();
        let mut indices = HashMap::new();
        let mut samples = Vec::new();
        let mut weights = Vec::new();
        let mut total = 0u128;
        for (path, weight) in &paths {
            if *weight == 0 { continue; }
            let mut sample = Vec::new();
            for &slot in path {
                let index = *indices.entry(slot).or_insert_with(|| {
                    let name = profile_names.get(slot).map(String::as_str).unwrap_or("slot");
                    frames.push(format!("{{\"name\":{}}}", crate::diag::esc(&format!("{name}#{slot}"))));
                    frames.len() - 1
                });
                sample.push(index.to_string());
            }
            samples.push(format!("[{}]", sample.join(",")));
            weights.push(weight.to_string());
            total += *weight as u128;
        }
        speedscope = format!(
            "{{\"$schema\":\"https://www.speedscope.app/file-format-schema.json\",\"shared\":{{\"frames\":[{}]}},\"profiles\":[{{\"type\":\"sampled\",\"name\":\"Fledge\",\"unit\":\"nanoseconds\",\"startValue\":0,\"endValue\":{},\"samples\":[{}],\"weights\":[{}]}}],\"activeProfileIndex\":0,\"exporter\":\"Fledge\"}}",
            frames.join(","), total, samples.join(","), weights.join(",")
        );
        for (path, weight) in paths {
            if weight == 0 { continue; }
            for (i, slot) in path.into_iter().enumerate() {
                if i != 0 { folded.push(';'); }
                if let Some(name) = profile_names.get(slot) {
                    let clean = name.replace([';', '\n', '\r'], "_");
                    let _ = write!(folded, "{}#{}", clean, slot);
                } else { let _ = write!(folded, "slot#{}", slot); }
            }
            let _ = writeln!(folded, " {}", weight);
        }
    }
    *p.folded_profile.lock().unwrap_or_else(|e| e.into_inner()) = folded;
    *p.speedscope_profile.lock().unwrap_or_else(|e| e.into_inner()) = speedscope;
    let mut trace_json = String::new();
    if profiling && !runtime_failed && timing.valid && timing.frames.is_empty() {
        if let Some(mut events) = timing.trace {
            use std::fmt::Write;
            events.sort_by_key(|e| (e.1, std::cmp::Reverse(e.2)));
            trace_json.push_str("{\"traceEvents\":[");
            for (i, (slot, start, duration)) in events.into_iter().enumerate() {
                if i != 0 { trace_json.push(','); }
                let name = profile_names.get(slot).map(String::as_str).unwrap_or("slot");
                let _ = write!(trace_json, "{{\"name\":{},\"cat\":\"fledge\",\"ph\":\"X\",\"pid\":1,\"tid\":1,\"ts\":{}.{:03},\"dur\":{}.{:03}}}", crate::diag::esc(&format!("{name}#{slot}")), timing.clock_origin.saturating_add(start) / 1000, timing.clock_origin.saturating_add(start) % 1000, duration / 1000, duration % 1000);
            }
            extern "C" { fn tn_task_timeline(session: u64, out: *mut FledgeTaskTimeline, capacity: usize) -> usize; }
            if session != 0 {
                let count = unsafe { tn_task_timeline(session, std::ptr::null_mut(), 0) };
                let mut tasks = Vec::<FledgeTaskTimeline>::new();
                if tasks.try_reserve_exact(count).is_ok() {
                    let actual = unsafe { tn_task_timeline(session, tasks.as_mut_ptr(), count) };
                    unsafe { tasks.set_len(actual.min(count)); }
                    for task in tasks {
                        if task.thread == 0 || task.start_ns == 0 || task.end_ns < task.start_ns { continue; }
                        if !trace_json.ends_with('[') { trace_json.push(','); }
                        let duration = task.end_ns - task.start_ns;
                        let _ = write!(trace_json, "{{\"name\":\"spawn#{}\",\"cat\":\"task\",\"ph\":\"X\",\"pid\":1,\"tid\":{},\"ts\":{}.{:03},\"dur\":{}.{:03},\"args\":{{\"parent\":{},\"state\":{}}}}}", task.id, task.thread.saturating_add(1), task.start_ns / 1000, task.start_ns % 1000, duration / 1000, duration % 1000, task.parent, task.state);
                    }
                }
            }
            if session != 0 {
                extern "C" { fn tn_task_function_events(session: u64, out: *mut FledgeWorkerEvent, capacity: usize) -> usize; }
                let count = unsafe { tn_task_function_events(session, std::ptr::null_mut(), 0) };
                let mut worker = Vec::<FledgeWorkerEvent>::new();
                if worker.try_reserve_exact(count).is_ok() {
                    let actual = unsafe { tn_task_function_events(session, worker.as_mut_ptr(), count) };
                    unsafe { worker.set_len(actual.min(count)); }
                    for event in worker {
                        if event.thread == 0 { continue; }
                        if !trace_json.ends_with('[') { trace_json.push(','); }
                        let slot = event.slot as usize;
                        let name = profile_names.get(slot).map(String::as_str).unwrap_or("slot");
                        let _ = write!(trace_json, "{{\"name\":{},\"cat\":\"worker\",\"ph\":\"X\",\"pid\":1,\"tid\":{},\"ts\":{}.{:03},\"dur\":{}.{:03},\"args\":{{\"task\":{},\"exclusive_ns\":{}}}}}", crate::diag::esc(&format!("{name}#{slot}")), event.thread.saturating_add(1), event.start_ns / 1000, event.start_ns % 1000, event.duration_ns / 1000, event.duration_ns % 1000, event.task, event.exclusive_ns);
                    }
                }
            }
            trace_json.push_str("],\"displayTimeUnit\":\"ns\"}");
        }
    }
    *p.trace_profile.lock().unwrap_or_else(|e| e.into_inner()) = trace_json;
    *p.profile_names.lock().unwrap_or_else(|e| e.into_inner()) = profile_names;
    *p.function_times.lock().unwrap_or_else(|e| e.into_inner()) = timing.slots;
    unsafe { fvm_function_profile(std::ptr::null_mut(), 0); }
    *p.function_counts.lock().unwrap_or_else(|e| e.into_inner()) = function_counts;
    let (mut alloc, mut printed) = (0, 0);
    let checkpoints = unsafe { fvm_profile_end() };
    unsafe { tn_profile_end(&mut alloc, &mut printed); }
    *p.last_profile.lock().unwrap_or_else(|e| e.into_inner()) = FledgeProfileStats {
        version: if profiling { 1 } else { 0 }, checkpoints, alloc_bytes: alloc, print_bytes: printed,
    };
    let (_, used) = HOST_CALLS.with(|s| s.replace(old_host_calls));
    p.last_host_calls.store(used, Ordering::Relaxed);
    let (_, spent) = HOST_COST.with(|s| s.replace(old_host_cost));
    p.last_host_cost.store(spent, Ordering::Relaxed);
    unsafe { tn_swap_print_budget(old_print); }
    unsafe { tn_swap_deny_workers(old_workers); }
    let remaining = unsafe { tn_swap_alloc_budget(old_alloc) };
    p.last_alloc_bytes.store(if budget == u64::MAX { 0 } else { budget.saturating_sub(remaining) }, Ordering::Relaxed);
    unsafe { fvm_set_stop(None, std::ptr::null_mut()); }
    let fuel_remaining = unsafe { fvm_swap_fuel(old_fuel) };
    let fuel_initial = configured_fuel;
    *p.last_execution.lock().unwrap_or_else(|e| e.into_inner()) = FledgeExecutionStats {
        version: 1, elapsed_ns, runtime_failed: runtime_failed as u64,
        host_calls: used, host_cost: spent,
        alloc_bytes: if budget == u64::MAX { 0 } else { budget.saturating_sub(remaining) },
        fuel_used: if fuel_initial == u64::MAX { 0 } else { fuel_initial.saturating_sub(fuel_remaining) },
        measured_flags: (if budget != u64::MAX { 1 } else { 0 }) | (if fuel_initial != u64::MAX { 2 } else { 0 }),
    };
    crate::set_caps(None);
    let code = match r {
        Ok(v) => {
            if !result.is_null() {
                if ret == Ty::Str && unsafe { interp::bytes(v) }.len() > p.max_output_bytes.load(Ordering::Relaxed) {
                    unsafe { *result = FledgeValue::none() };
                    give(error_out, error("FDG1222", "string result exceeds output budget"));
                    interp::release(mark);
                    INSIDE.set(false);
                    return 1;
                }
                if owned && ret == Ty::Str {
                    let bytes = unsafe { interp::bytes(v) };
                    let mut r = FledgeValue::none();
                    r.kind = FLEDGE_STR;
                    r.s = bytes.as_ptr().cast();
                    r.len = bytes.len() as i64;
                    let copy = unsafe { fledge_copy_string(&r) };
                    if copy.is_null() {
                        give(error_out, error("FDG0000", "could not allocate owned string result"));
                        unsafe { *result = FledgeValue::none() };
                        interp::release(mark);
                        INSIDE.set(false);
                        return 1;
                    }
                    r.s = copy;
                    unsafe { *result = r };
                } else {
                    let r = from_fledge(v, &ret, &mut p.last.lock().unwrap_or_else(|e| e.into_inner()));
                    unsafe { *result = r };
                }
            }
            0
        }
        Err(e) => {
            // a host function has no line
            let e = e.replace(",\"at\":\"0\"}", "}").replace(",\"line\":0}", "}");
            give(error_out, format!("{{\"ok\":false,\"runtime_error\":{e}}}"));
            101
        }
    };
    // nothing that the call made can be reached any more: Fledge has no global variables
    interp::release(mark);
    INSIDE.set(false);
    code
}

/// Bytes of stack below the caller that calls of `p` may use; 1 MB at first. A call that would need more stops
/// with FDG1009.
#[no_mangle]
pub extern "C" fn fledge_set_stack(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.room.store(usize::try_from(bytes).unwrap_or(usize::MAX), Ordering::Relaxed);
    }
}

/// Versioned resource policy. Apply only while the program is idle.
#[repr(C)]
pub struct FledgeSandboxPolicy {
    pub version: u64,
    pub stack_bytes: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub fuel: u64,
    pub timeout_ms: u64,
    pub alloc_bytes: u64,
    pub deny_workers: u64,
}

/// Returns 1 for invalid policy metadata without modifying the program.
#[no_mangle]
pub unsafe extern "C" fn fledge_set_sandbox_policy(p: *mut Program, policy: *const FledgeSandboxPolicy) -> i32 {
    if p.is_null() || policy.is_null() { return 1; }
    let q = &*policy;
    if q.version != 1 || q.deny_workers > 1 { return 1; }
    fledge_set_stack(p, q.stack_bytes);
    fledge_set_input_limit(p, q.input_bytes);
    fledge_set_output_limit(p, q.output_bytes);
    fledge_set_vm_fuel(p, q.fuel);
    fledge_set_timeout(p, q.timeout_ms);
    fledge_set_alloc_budget(p, q.alloc_bytes);
    fledge_set_deny_workers(p, q.deny_workers as i32);
    0
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FledgeProfileStats {
    pub version: u64,
    pub checkpoints: u64,
    pub alloc_bytes: u64,
    pub print_bytes: u64,
}
#[no_mangle]
pub extern "C" fn fledge_set_profiling(p: *mut Program, enabled: i32) {
    if let Some(p) = unsafe { p.as_ref() } { p.profiling.store(enabled != 0, Ordering::Relaxed); }
}
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_stats(p: *mut Program, out: *mut FledgeProfileStats) -> i32 {
    let Some(p) = p.as_ref() else { return 1 };
    if out.is_null() { return 1; }
    let stats = *p.last_profile.lock().unwrap_or_else(|e| e.into_inner());
    if stats.version == 0 { return 1; }
    out.write(stats);
    0
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FledgeFunctionTime {
    pub completed_calls: u64,
    pub inclusive_ns: u64,
    pub exclusive_ns: u64,
}
struct FunctionTiming {
    trace: Option<Vec<(usize, u64, u64)>>,
    origin: std::time::Instant,
    clock_origin: u64,
    paths: HashMap<Vec<usize>, u64>,
    edges: HashMap<(usize, usize), (u64, u64)>,
    frames: Vec<(usize, std::time::Instant, u64)>,
    slots: Vec<FledgeFunctionTime>,
    valid: bool,
}
extern "C" fn function_event(ctx: *mut c_void, id: usize, enter: i32) {
    let t = unsafe { &mut *ctx.cast::<FunctionTiming>() };
    if !t.valid { return; }
    if enter != 0 {
        if t.frames.try_reserve(1).is_err() { t.valid = false; return; }
        t.frames.push((id, std::time::Instant::now(), 0));
    } else if let Some((id, start, child)) = t.frames.pop() {
        let ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        if let Some(trace) = t.trace.as_mut() {
            if trace.try_reserve(1).is_err() { t.trace = None; } else {
                trace.push((id, start.saturating_duration_since(t.origin).as_nanos().min(u64::MAX as u128) as u64, ns));
            }
        }
        let mut path = Vec::new();
        if path.try_reserve_exact(t.frames.len() + 1).is_err() { t.valid = false; return; }
        path.extend(t.frames.iter().map(|f| f.0));
        path.push(id);
        if !t.paths.contains_key(&path) && t.paths.try_reserve(1).is_err() { t.valid = false; return; }
        let weight = t.paths.entry(path).or_insert(0);
        *weight = weight.saturating_add(ns.saturating_sub(child));
        if let Some(s) = t.slots.get_mut(id) {
            s.completed_calls = s.completed_calls.saturating_add(1);
            s.inclusive_ns = s.inclusive_ns.saturating_add(ns);
            s.exclusive_ns = s.exclusive_ns.saturating_add(ns.saturating_sub(child));
        }
        if let Some(parent) = t.frames.last_mut() {
            parent.2 = parent.2.saturating_add(ns);
            let key = (parent.0, id);
            if !t.edges.contains_key(&key) && t.edges.try_reserve(1).is_err() { t.valid = false; return; }
            let edge = t.edges.entry(key).or_insert((0, 0));
            edge.0 = edge.0.saturating_add(1);
            edge.1 = edge.1.saturating_add(ns);
        }
    } else { t.valid = false; }
}
#[no_mangle]
pub unsafe extern "C" fn fledge_function_times(p: *mut Program, out: *mut FledgeFunctionTime, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let times = p.function_times.lock().unwrap_or_else(|e| e.into_inner());
    if !out.is_null() && capacity != 0 {
        std::ptr::copy_nonoverlapping(times.as_ptr(), out, capacity.min(times.len()));
    }
    times.len()
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FledgeCallEdge {
    pub caller: u64,
    pub callee: u64,
    pub calls: u64,
    pub inclusive_ns: u64,
}
#[no_mangle]
pub unsafe extern "C" fn fledge_call_edges(p: *mut Program, out: *mut FledgeCallEdge, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let edges = p.function_edges.lock().unwrap_or_else(|e| e.into_inner());
    if !out.is_null() && capacity != 0 {
        std::ptr::copy_nonoverlapping(edges.as_ptr(), out, capacity.min(edges.len()));
    }
    edges.len()
}

/// Resolve a slot using the names captured at call entry. Returns required bytes
/// including NUL, or zero for an unknown slot.
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_function_name(p: *mut Program, slot: usize, out: *mut c_char, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let names = p.profile_names.lock().unwrap_or_else(|e| e.into_inner());
    let Some(name) = names.get(slot) else { return 0 };
    let needed = name.len() + 1;
    if !out.is_null() && capacity >= needed {
        std::ptr::copy_nonoverlapping(name.as_ptr(), out.cast::<u8>(), name.len());
        *out.add(name.len()) = 0;
    }
    needed
}

#[repr(C)]
pub struct FledgeTaskProfile {
    pub id: u64,
    pub parent: u64,
    pub state: u64,
    pub elapsed_ns: u64,
    pub alloc_bytes: u64,
    pub print_bytes: u64,
}
/// Query tasks belonging to the last profiled execution, including running tasks.
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_tasks(p: *mut Program, out: *mut FledgeTaskProfile, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let session = p.profile_session.load(Ordering::Acquire);
    if session == 0 { return 0; }
    extern "C" { fn tn_task_profiles(session: u64, out: *mut FledgeTaskProfile, capacity: usize) -> usize; }
    tn_task_profiles(session, out, capacity)
}

#[repr(C)]
pub struct FledgeTaskTimeline {
    pub id: u64,
    pub parent: u64,
    pub thread: u64,
    pub state: u64,
    pub start_ns: u64,
    pub end_ns: u64,
}
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_task_timeline(p: *mut Program, out: *mut FledgeTaskTimeline, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let session = p.profile_session.load(Ordering::Acquire);
    if session == 0 { return 0; }
    extern "C" { fn tn_task_timeline(session: u64, out: *mut FledgeTaskTimeline, capacity: usize) -> usize; }
    tn_task_timeline(session, out, capacity)
}

/// Enable optional chronological function tracing in addition to profiling.
#[no_mangle]
pub extern "C" fn fledge_set_trace_profiling(p: *mut Program, enabled: i32) {
    if let Some(p) = unsafe { p.as_ref() } { p.trace_enabled.store(enabled != 0, Ordering::Relaxed); }
}
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_chrome_trace(p: *mut Program, out: *mut c_char, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let trace = p.trace_profile.lock().unwrap_or_else(|e| e.into_inner());
    if trace.is_empty() { return 0; }
    let needed = trace.len() + 1;
    if !out.is_null() && capacity >= needed {
        std::ptr::copy_nonoverlapping(trace.as_ptr(), out.cast::<u8>(), trace.len());
        *out.add(trace.len()) = 0;
    }
    needed
}

#[repr(C)]
pub struct FledgeTaskVmProfile {
    pub id: u64,
    pub checkpoints: u64,
}
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_task_vm(p: *mut Program, out: *mut FledgeTaskVmProfile, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let session = p.profile_session.load(Ordering::Acquire);
    if session == 0 { return 0; }
    extern "C" { fn tn_task_vm_profiles(session: u64, out: *mut FledgeTaskVmProfile, capacity: usize) -> usize; }
    tn_task_vm_profiles(session, out, capacity)
}

#[repr(C)]
pub struct FledgeWorkerEvent {
    pub task: u64,
    pub thread: u64,
    pub slot: u64,
    pub start_ns: u64,
    pub duration_ns: u64,
    pub exclusive_ns: u64,
}
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_worker_events(p: *mut Program, out: *mut FledgeWorkerEvent, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let session = p.profile_session.load(Ordering::Acquire);
    if session == 0 { return 0; }
    extern "C" { fn tn_task_function_events(session: u64, out: *mut FledgeWorkerEvent, capacity: usize) -> usize; }
    tn_task_function_events(session, out, capacity)
}

/// Discard completed worker event buffers for the last session.
#[no_mangle]
pub extern "C" fn fledge_profile_clear_worker_events(p: *mut Program) -> usize {
    let Some(p) = (unsafe { p.as_ref() }) else { return 0 };
    let session = p.profile_session.load(Ordering::Acquire);
    if session == 0 { return 0; }
    extern "C" { fn tn_task_clear_events(session: u64) -> usize; }
    unsafe { tn_task_clear_events(session) }
}

/// Read structured helper totals. Host must keep program idle during query.
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_group_totals(p: *mut Program, out: *mut u64) -> i32 {
    let Some(p) = p.as_ref() else { return 1 };
    if out.is_null() { return 1; }
    let ctx = p.profile_context.load(Ordering::Acquire) as *mut c_void;
    if ctx.is_null() { return 1; }
    extern "C" { fn tn_profile_group_totals(ctx: *mut c_void, out: *mut u64); }
    tn_profile_group_totals(ctx, out);
    0
}

/// Export sampled Speedscope JSON, weighted by exclusive elapsed nanoseconds.
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_speedscope(p: *mut Program, out: *mut c_char, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let json = p.speedscope_profile.lock().unwrap_or_else(|e| e.into_inner());
    if json.is_empty() { return 0; }
    let needed = json.len() + 1;
    if !out.is_null() && capacity >= needed {
        std::ptr::copy_nonoverlapping(json.as_ptr(), out.cast::<u8>(), json.len());
        *out.add(json.len()) = 0;
    }
    needed
}

/// Folded stacks weighted by exclusive elapsed nanoseconds. Required bytes include NUL.
#[no_mangle]
pub unsafe extern "C" fn fledge_profile_folded(p: *mut Program, out: *mut c_char, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let folded = p.folded_profile.lock().unwrap_or_else(|e| e.into_inner());
    if folded.is_empty() { return 0; }
    let needed = folded.len() + 1;
    if !out.is_null() && capacity >= needed {
        std::ptr::copy_nonoverlapping(folded.as_ptr(), out.cast::<u8>(), folded.len());
        *out.add(folded.len()) = 0;
    }
    needed
}

/// Copy last profiled function entry counts by stable runtime slot.
/// Returns required number of slots; copies at most capacity entries.
#[no_mangle]
pub unsafe extern "C" fn fledge_function_counts(p: *mut Program, out: *mut u64, capacity: usize) -> usize {
    let Some(p) = p.as_ref() else { return 0 };
    let counts = p.function_counts.lock().unwrap_or_else(|e| e.into_inner());
    if !out.is_null() && capacity != 0 {
        std::ptr::copy_nonoverlapping(counts.as_ptr(), out, capacity.min(counts.len()));
    }
    counts.len()
}

/// Coherent snapshot of the last runtime execution (not argument/result conversion).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FledgeExecutionStats {
    pub version: u64,
    pub elapsed_ns: u64,
    pub runtime_failed: u64,
    pub host_calls: u64,
    pub host_cost: u64,
    pub alloc_bytes: u64,
    pub fuel_used: u64,
    pub measured_flags: u64,
}

#[no_mangle]
pub unsafe extern "C" fn fledge_execution_stats(p: *mut Program, out: *mut FledgeExecutionStats) -> i32 {
    let Some(p) = p.as_ref() else { return 1 };
    if out.is_null() { return 1; }
    let snapshot = *p.last_execution.lock().unwrap_or_else(|e| e.into_inner());
    if snapshot.version == 0 { return 1; }
    out.write(snapshot);
    0
}

/// Optional weighted callback budget (currently unit cost per binding).
#[no_mangle]
pub extern "C" fn fledge_set_host_cost_budget(p: *mut Program, units: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.host_cost_budget.store(units, Ordering::Relaxed); }
}
#[no_mangle]
pub extern "C" fn fledge_last_host_cost(p: *mut Program) -> u64 {
    unsafe { p.as_ref() }.map_or(0, |p| p.last_host_cost.load(Ordering::Relaxed))
}

/// Limit native callback attempts on the calling thread.
#[no_mangle]
pub extern "C" fn fledge_set_host_budget(p: *mut Program, calls: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.host_budget.store(calls, Ordering::Relaxed); }
}

/// Number of admitted callback attempts in the last execution.
#[no_mangle]
pub extern "C" fn fledge_last_host_calls(p: *mut Program) -> u64 {
    unsafe { p.as_ref() }.map_or(0, |p| p.last_host_calls.load(Ordering::Relaxed))
}

/// Limit language print bytes per execution, including newlines.
#[no_mangle]
pub extern "C" fn fledge_set_print_budget(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.print_budget.store(bytes, Ordering::Relaxed); }
}

/// Limit returned string bytes before copying into host storage.
#[no_mangle]
pub extern "C" fn fledge_set_output_limit(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.max_output_bytes.store(usize::try_from(bytes).unwrap_or(usize::MAX), Ordering::Relaxed);
    }
}

/// Deny worker-producing language concurrency operations for subsequent calls.
#[no_mangle]
pub extern "C" fn fledge_set_deny_workers(p: *mut Program, deny: i32) {
    if let Some(p) = unsafe { p.as_ref() } { p.deny_workers.store(deny != 0, Ordering::Relaxed); }
}

/// Charged bytes of the last execution with a finite allocation budget.
#[no_mangle]
pub extern "C" fn fledge_last_alloc_bytes(p: *mut Program) -> u64 {
    unsafe { p.as_ref() }.map_or(0, |p| p.last_alloc_bytes.load(Ordering::Relaxed))
}

/// Set cumulative arena allocation budget for execution on the calling thread.
#[no_mangle]
pub extern "C" fn fledge_set_alloc_budget(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.alloc_budget.store(bytes, Ordering::Relaxed); }
}

/// Configure cooperative execution timeout; zero disables.
#[no_mangle]
pub extern "C" fn fledge_set_timeout(p: *mut Program, milliseconds: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.timeout_ms.store(milliseconds, Ordering::Relaxed); }
}

/// Request cancellation of the currently executing call, if any.
#[no_mangle]
pub extern "C" fn fledge_cancel(p: *mut Program) {
    if let Some(p) = unsafe { p.as_ref() } { p.cancel_epoch.fetch_add(1, Ordering::Relaxed); }
}

/// Limit bytecode dispatches on the calling thread only.
#[no_mangle]
pub extern "C" fn fledge_set_vm_fuel(p: *mut Program, fuel: u64) {
    if let Some(p) = unsafe { p.as_ref() } { p.fuel.store(fuel, Ordering::Relaxed); }
}

/// Limit aggregate string input bytes per call; UINT64_MAX disables the limit.
#[no_mangle]
pub extern "C" fn fledge_set_input_limit(p: *mut Program, bytes: u64) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.max_input_bytes.store(if bytes == u64::MAX { usize::MAX } else { usize::try_from(bytes).unwrap_or(usize::MAX - 1).min(usize::MAX - 1) }, Ordering::Relaxed);
    }
}

/// Number of retained function versions, including currently installed code.
/// Diagnostic only; the host must keep the program alive.
#[no_mangle]
pub extern "C" fn fledge_retained_versions(p: *mut Program) -> u64 {
    let Some(p) = (unsafe { p.as_ref() }) else { return 0 };
    let _reload = RELOAD.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { p.code.retained_versions() as u64 }
}

#[no_mangle]
pub extern "C" fn fledge_free(p: *mut Program) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

/// Copy a borrowed string into host-owned storage. The source must remain valid
/// for the duration of this call. Free the copy with fledge_free_string.
#[no_mangle]
pub unsafe extern "C" fn fledge_copy_string(value: *const FledgeValue) -> *mut c_char {
    let Some(v) = value.as_ref() else { return std::ptr::null_mut() };
    if v.kind != FLEDGE_STR || v.len < 0 || v.len >= isize::MAX as i64
        || (v.s.is_null() && v.len != 0) {
        return std::ptr::null_mut();
    }
    let len = v.len as usize;
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(len + 1).is_err() {
        return std::ptr::null_mut();
    }
    if len != 0 {
        bytes.extend_from_slice(std::slice::from_raw_parts(v.s.cast::<u8>(), len));
    }
    bytes.push(0);
    Box::into_raw(bytes.into_boxed_slice()) as *mut u8 as *mut c_char
}

/// Release a copy using its original byte length (excluding the trailing NUL).
#[no_mangle]
pub unsafe extern "C" fn fledge_free_string(s: *mut c_char, len: i64) {
    if !s.is_null() && len >= 0 && len < isize::MAX as i64 {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(s.cast::<u8>(), len as usize + 1)));
    }
}

#[no_mangle]
pub extern "C" fn fledge_free_error(e: *mut c_char) {
    if !e.is_null() {
        drop(unsafe { CString::from_raw(e) });
    }
}


#[cfg(test)]
mod ffi_safety_tests {
    use super::*;

    #[test]
    fn output_limit_rejects_string_and_recovers() {
        let source = CString::new("fn answer() -> str { return \"hello\" }").unwrap();
        let name = CString::new("answer").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        let mut result = FledgeValue::none();
        fledge_set_output_limit(p, 4);
        assert_ne!(fledge_call(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
        assert_ne!(fledge_call_owned(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
        fledge_set_output_limit(p, 5);
        assert_eq!(fledge_call(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
        assert_eq!(result.len, 5);
        fledge_free(p);
    }

    #[test]
    fn fuel_exhaustion_and_recovery() {
        let source = CString::new("fn answer() -> int { return 42 }").unwrap();
        let name = CString::new("answer").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        let mut result = FledgeValue::none();
        fledge_set_vm_fuel(p, 0);
        assert_ne!(fledge_call(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
        fledge_set_vm_fuel(p, u64::MAX);
        assert_eq!(fledge_call(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
        assert_eq!(result.i, 42);
        fledge_free(p);
    }

    #[test]
    fn retained_versions_tracks_reload() {
        let source = CString::new("fn answer() -> int { return 42 }").unwrap();
        let changed = CString::new("fn answer() -> int { return 43 }").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        let before = fledge_retained_versions(p);
        assert!(before > 0);
        assert_eq!(fledge_reload(p, changed.as_ptr(), std::ptr::null_mut()), 0);
        assert!(fledge_retained_versions(p) > before);
        fledge_free(p);
        assert_eq!(fledge_retained_versions(std::ptr::null_mut()), 0);
    }

    #[test]
    fn reload_publishes_new_function_and_preserves_old_on_error() {
        let source = CString::new("fn answer() -> int { return 42 }").unwrap();
        let new_source = CString::new("fn answer() -> int { return 43 }\nfn added() -> int { return 7 }").unwrap();
        let invalid = CString::new("fn").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        assert_eq!(fledge_reload(p, new_source.as_ptr(), std::ptr::null_mut()), 0);
        assert_ne!(fledge_reload(p, invalid.as_ptr(), std::ptr::null_mut()), 0);
        for (name, expected) in [("answer", 43), ("added", 7)] {
            let name = CString::new(name).unwrap();
            let mut result = FledgeValue::none();
            assert_eq!(fledge_call(p, name.as_ptr(), std::ptr::null(), 0, &mut result, std::ptr::null_mut()), 0);
            assert_eq!(result.kind, FLEDGE_INT);
            assert_eq!(result.i, expected);
        }
        fledge_free(p);
    }

    #[test]
    fn owned_call_survives_later_call_and_program_free() {
        let source = CString::new("fn echo(s: str) -> str { return s }").unwrap();
        let name = CString::new("echo").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        let bytes = b"a\0b";
        let mut arg = FledgeValue::none();
        arg.kind = FLEDGE_STR;
        arg.s = bytes.as_ptr().cast();
        arg.len = 3;
        let mut first = FledgeValue::none();
        let mut second = FledgeValue::none();
        assert_eq!(fledge_call_owned(p, name.as_ptr(), &arg, 1, &mut first, std::ptr::null_mut()), 0);
        arg.s = b"xyz".as_ptr().cast();
        assert_eq!(fledge_call(p, name.as_ptr(), &arg, 1, &mut second, std::ptr::null_mut()), 0);
        fledge_free(p);
        unsafe {
            assert_eq!(first.kind, FLEDGE_STR);
            assert_eq!(first.len, 3);
            assert_eq!(std::slice::from_raw_parts(first.s.cast::<u8>(), 4), b"a\0b\0");
            fledge_free_string(first.s as *mut c_char, first.len);
        }
    }

    #[test]
    fn owned_string_preserves_binary_bytes() {
        let mut source = vec![b'a', 0, b'b'];
        let mut v = FledgeValue::none();
        v.kind = FLEDGE_STR;
        v.s = source.as_ptr().cast();
        v.len = source.len() as i64;
        unsafe {
            let copy = fledge_copy_string(&v);
            assert!(!copy.is_null());
            source.fill(0);
            drop(source);
            assert_eq!(std::slice::from_raw_parts(copy.cast::<u8>(), 4), b"a\0b\0");
            fledge_free_string(copy, v.len);
        }
    }

    #[test]
    fn owned_string_rejects_bad_metadata() {
        let mut v = FledgeValue::none();
        unsafe {
            assert!(fledge_copy_string(std::ptr::null()).is_null());
            assert!(fledge_copy_string(&v).is_null());
            v.kind = FLEDGE_STR;
            v.len = 1;
            assert!(fledge_copy_string(&v).is_null());
            v.len = -1;
            assert!(fledge_copy_string(&v).is_null());
            v.len = 0;
            let copy = fledge_copy_string(&v);
            assert!(!copy.is_null());
            assert_eq!(*copy, 0);
            fledge_free_string(copy, 0);
        }
    }

    #[test]
    fn rejects_invalid_string_metadata() {
        let mut v = FledgeValue::none();
        v.kind = FLEDGE_STR;
        v.len = 1;
        assert!(to_fledge(&v, &Ty::Str).is_err());
        v.len = -2;
        assert!(to_fledge(&v, &Ty::Str).is_err());
    }

    #[test]
    fn stack_budget_updates_from_multiple_threads() {
        let source = CString::new("fn answer() -> int { return 42 }").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        let addr = p as usize;
        std::thread::scope(|scope| {
            for i in 0..4 {
                scope.spawn(move || {
                    for _ in 0..1000 {
                        fledge_set_stack(addr as *mut Program, (1 << 20) + i);
                    }
                });
            }
        });
        let budget = unsafe { &*p }.room.load(Ordering::Relaxed);
        assert!(((1 << 20)..=(1 << 20) + 3).contains(&budget));
        fledge_free(p);
    }

    #[test]
    fn rejects_null_callback() {
        let header = CString::new("fn missing() -> int").unwrap();
        assert_eq!(fledge_host(header.as_ptr(), None, std::ptr::null_mut()), 1);
    }

    #[test]
    fn rejects_invalid_argument_metadata() {
        let source = CString::new("fn answer() -> int { return 42 }").unwrap();
        let name = CString::new("answer").unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        for n in [-1, 1] {
            assert_eq!(fledge_call(p, name.as_ptr(), std::ptr::null(), n,
                std::ptr::null_mut(), std::ptr::null_mut()), 1);
        }
        fledge_free(p);
    }
}
