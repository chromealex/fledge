//! The C embedding API of libfledge: compile Fledge source, call its functions with numbers, texts, structs and
//! arrays of the host, and let it call functions of the host. Declared in include/fledge.h, described in
//! spec/embedding.md. Programs run in the interpreter, or as machine code (embed_jit.rs) when the host asks.
//! A context holds host functions, host types and the capabilities the host grants (caps.rs); a program has its
//! limits: memory, steps, time and stack for each call, and can be stopped from another thread.
//! Host types (fledge_type) are structs with the layout C gives them, so Fledge reads and writes the host's own
//! memory; arrays of the host are seen in place. Handles (fledge_handle_type) wrap host objects with a destructor.
//! Coroutines (embed_co.rs) let a call stop in a host function and go on later.
use crate::ast::{Layout, Prog, Ty, B};
use crate::caps::{self, Item};
use crate::interp::{self, Deny, Gauge, V};
use crate::modules::Files;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

pub const FLEDGE_NONE: i32 = 0;
pub const FLEDGE_INT: i32 = 1;
pub const FLEDGE_FLOAT: i32 = 2;
pub const FLEDGE_BOOL: i32 = 3;
pub const FLEDGE_STR: i32 = 4;
pub const FLEDGE_ERROR: i32 = 5;
pub const FLEDGE_STRUCT: i32 = 6;
pub const FLEDGE_ARRAY: i32 = 7;
pub const FLEDGE_HANDLE: i32 = 8;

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
    pub(crate) fn none() -> FledgeValue {
        FledgeValue { kind: FLEDGE_NONE, i: 0, f: 0.0, s: std::ptr::null(), len: 0 }
    }
}

pub type HostFn = extern "C" fn(user: *mut c_void, args: *const FledgeValue, n: i32) -> FledgeValue;
pub type Dtor = extern "C" fn(p: *mut c_void);

#[derive(Clone)]
enum HostKind {
    /// a function that takes and gives fledge_values
    Values(HostFn, usize),
    /// a C function with the types of an `extern fn`: its symbol
    C(String),
}
#[derive(Clone)]
struct Host {
    header: String,
    name: String,
    kind: HostKind,
}
/// A type of the host: a struct laid out as C does, or a handle.
#[derive(Clone)]
struct HostType {
    name: String,
    /// its Fledge declaration
    decl: String,
    /// C layout of the fields in their order: offset of each, size, alignment; none for a handle
    layout: Option<(Vec<i32>, i64, i64)>,
    /// for a handle: its number in HANDLES.types
    handle: Option<u32>,
}
/// Host functions, types and capabilities for the programs compiled in it. The functions without a context use DEFAULT.
pub struct Context {
    hosts: Mutex<Vec<Host>>,
    types: Mutex<Vec<HostType>>,
    /// what the host grants (spec/permissions.md): nothing until fledge_allow
    caps: Mutex<Vec<Item>>,
    /// programs compiled from now on run as machine code
    jit: AtomicBool,
}
static DEFAULT: Context = Context { hosts: Mutex::new(vec![]), types: Mutex::new(vec![]), caps: Mutex::new(vec![]), jit: AtomicBool::new(false) };
fn context<'a>(c: *const Context) -> &'a Context {
    unsafe { c.as_ref() }.unwrap_or(&DEFAULT)
}
/// The runtime keeps one error at a time, so one call runs at a time; a host function may call again on its thread.
static ONE: Mutex<()> = Mutex::new(());
thread_local! {
    /// calls of embedded programs that run on this thread, one inside the other
    pub(crate) static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// How a value of a parameter or result crosses: its type as the API sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Sh {
    Void,
    Int,
    Long,
    F64,
    F32,
    Bool,
    Str,
    /// a host struct of this many bytes, given by its address
    Struct(usize),
    /// a handle of type number .0
    Handle(u32),
    /// an array: of numbers of .0 bytes (Num), texts or host structs
    Arr(Box<Sh>),
    /// an item of an array: a number of this many bytes
    Num(usize),
}
/// Parameters and result of a function whose types cross.
#[derive(Clone)]
pub(crate) struct Sig {
    pub params: Vec<Sh>,
    pub ret: Sh,
}

/// What stops a call from outside: fledge_interrupt, and for machine code the watchdog of time limits. Loops of
/// machine code read both flags as one 16-bit word.
#[repr(C)]
pub(crate) struct Stop {
    pub(crate) stop: AtomicBool,
    pub(crate) late: AtomicBool,
    pub(crate) micros: AtomicU64,
}

/// Calls take `&Program`: fledge_interrupt may come from another thread while one runs.
pub struct Program {
    /// Calls before the first reload borrow the original shape without a lock.
    pub(crate) first: Box<Shape>,
    /// A running call holds its own reference. Never hold the lock while calling the host.
    latest: OnceLock<Mutex<Arc<Shape>>>,
    /// Calls on coroutine stacks, including calls through a different program's host.
    on_stack: AtomicU64,
    pub(crate) code: interp::Program,
    /// machine code, when the context asked for it
    pub(crate) jit: Option<crate::embed_jit::Jit>,
    /// the values the last call gave, until the next call
    last: Mutex<Keep>,
    // Calls run one at a time under ONE. Scalar returns need no lock on an empty Keep.
    has_copy: AtomicBool,
    /// bytes of stack a call may use
    pub(crate) room: AtomicU64,
    /// limits of each call, 0 for none: bytes of memory, steps, microseconds
    pub(crate) memory: AtomicU64,
    pub(crate) steps: AtomicU64,
    pub(crate) micros: AtomicU64,
    /// set by fledge_set_interruptible: the interpreter counts steps, so that fledge_interrupt can stop a call
    interruptible: AtomicBool,
    /// set by fledge_interrupt; cleared when a call starts
    /// boxed: machine code reads it at a fixed address (clif.rs `poll`)
    pub(crate) stop: Box<Stop>,
    /// steps that the last call took
    pub(crate) used: AtomicU64,
    /// host functions called from machine code, at fixed addresses
    #[allow(dead_code)]
    pub(crate) natives: Vec<Box<Native>>,
    /// the host functions, types and capabilities of its context when it was compiled; fledge_reload keeps them
    hosts: Vec<Host>,
    types: Vec<HostType>,
    caps: Vec<Item>,
    /// set by fledge_set_profiling
    profile: crate::profile::Embedded,
}

/// What fledge_reload replaces.
pub(crate) struct Shape {
    /// An address can be reused after a reload. LAST_FN must distinguish those versions.
    id: u64,
    pub(crate) prog: Prog,
    pub(crate) names: HashMap<String, usize>,
    /// per function: its types, when they cross
    pub(crate) sigs: Vec<Option<Sig>>,
    /// for runtime errors: the lines and names of its files (Prog::files), if there are several
    files: Option<CString>,
}
impl Shape {
    fn new(prog: Prog, names: HashMap<String, usize>, sigs: Vec<Option<Sig>>) -> Box<Shape> {
        let files = (!prog.files.is_empty()).then(|| CString::new(prog.files.as_str()).unwrap_or_default());
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Box::new(Shape { id: NEXT.fetch_add(1, Relaxed), prog, names, sigs, files })
    }
}
pub(crate) struct Snapshot<'a> {
    first: &'a Shape,
    pub(crate) latest: Option<Arc<Shape>>,
}
impl std::ops::Deref for Snapshot<'_> {
    type Target = Shape;
    fn deref(&self) -> &Shape {
        self.latest.as_deref().unwrap_or(self.first)
    }
}
impl Program {
    pub(crate) fn shape(&self) -> Snapshot<'_> {
        let latest = self.latest.get().map(|m| m.lock().unwrap_or_else(|e| e.into_inner()).clone());
        Snapshot { first: &self.first, latest }
    }
}

/// A host function as the interpreter and the machine code call it.
pub(crate) struct Native {
    pub sig: Sig,
    pub body: Box<dyn Fn(&[V]) -> V>,
}

pub(crate) fn error(code: &str, msg: &str) -> String {
    format!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", crate::diag::esc(msg))
}
pub(crate) fn give(out: *mut *mut c_char, e: String) {
    if !out.is_null() {
        unsafe { *out = CString::new(e).unwrap_or_default().into_raw() };
    }
}
pub(crate) unsafe fn text<'a>(s: *const c_char) -> &'a str {
    if s.is_null() {
        ""
    } else {
        CStr::from_ptr(s).to_str().unwrap_or("")
    }
}

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_view_add(p: *const u8, n: i64);
    fn tn_views_mark(outer: i32) -> i64;
    fn tn_embed_trim();
    fn tn_views_release(m: i64);
    fn tn_embed_recycle();
    fn tn_swap_files(t: *const c_char) -> *const c_char;
}

/// Memory that holds what Fledge gives the host until the next call: texts, structs and arrays copied out of the
/// memory of the call, which is freed when it returns.
#[derive(Default)]
pub(crate) struct Keep {
    bufs: Vec<Box<[u64]>>,
}
impl Keep {
    /// `n` bytes, 8-aligned, that stay until `clear`.
    fn room(&mut self, n: usize) -> *mut u8 {
        let b = vec![0u64; n.div_ceil(8).max(1)].into_boxed_slice();
        self.bufs.push(b);
        self.bufs.last_mut().unwrap().as_mut_ptr() as *mut u8
    }
    pub(crate) fn text(&mut self, b: &[u8]) -> *mut u8 {
        self.bytes(b)
    }
    fn bytes(&mut self, b: &[u8]) -> *mut u8 {
        let p = self.room(b.len() + 1);
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len()) };
        p
    }
    pub(crate) fn clear(&mut self) {
        self.bufs.clear();
    }
}

/// Bytes of an int, a long, ... as an item of an array or a field.
fn num_size(t: &Ty) -> Option<usize> {
    Some(match t {
        Ty::Bool | Ty::I8 | Ty::U8 => 1,
        Ty::I16 | Ty::U16 => 2,
        Ty::Int | Ty::U32 | Ty::F32 => 4,
        Ty::Long | Ty::U64 | Ty::Float | Ty::Ptr => 8,
        _ => return None,
    })
}
/// How `t` crosses, or none. `kinds`: per struct of the program, what the host made it.
fn shape(t: &Ty, kinds: &[Option<Sh>], item: bool) -> Option<Sh> {
    if item {
        return match t {
            Ty::Str => Some(Sh::Str),
            Ty::Struct(i) => kinds[*i].clone().filter(|k| matches!(k, Sh::Struct(_))),
            t => num_size(t).map(Sh::Num),
        };
    }
    Some(match t {
        Ty::Void => Sh::Void,
        Ty::Int => Sh::Int,
        Ty::Long => Sh::Long,
        Ty::Float => Sh::F64,
        Ty::F32 => Sh::F32,
        Ty::Bool => Sh::Bool,
        Ty::Str => Sh::Str,
        Ty::Struct(i) => kinds[*i].clone()?,
        Ty::Arr(x) => Sh::Arr(Box::new(shape(x, kinds, true)?)),
        _ => return None,
    })
}
fn sig_of(p: &Prog, f: usize, kinds: &[Option<Sh>]) -> Option<Sig> {
    let f = &p.funcs[f];
    let params = f.locals[..f.nparams].iter().map(|t| shape(t, kinds, false).filter(|s| *s != Sh::Void)).collect::<Option<Vec<Sh>>>()?;
    Some(Sig { params, ret: shape(&f.ret_ty, kinds, false)? })
}

unsafe fn rd<T: Copy>(p: *const u8) -> T {
    std::ptr::read_unaligned(p as *const T)
}
unsafe fn wr<T>(p: *mut u8, x: T) {
    std::ptr::write_unaligned(p as *mut T, x)
}
/// A new array of the runtime whose items are at `items`.
fn array(n: usize, items: *const u8) -> V {
    let a = interp::alloc(16);
    unsafe {
        wr(a, n as i32);
        wr(a.add(4), n as i32);
        wr(a.add(8), items);
    }
    a as usize as V
}

/// A Fledge value of shape `t` from a host value. Structs and arrays of the host are used in place.
pub(crate) fn to_fledge(v: &FledgeValue, t: &Sh) -> Result<V, &'static str> {
    Ok(match (t, v.kind) {
        (Sh::Int, FLEDGE_INT) if i32::try_from(v.i).is_ok() => v.i as V,
        (Sh::Int, FLEDGE_INT) => return Err("does not fit in int"),
        (Sh::Long, FLEDGE_INT) => v.i as V,
        (Sh::F64, FLEDGE_FLOAT) => interp::of_float(v.f),
        (Sh::F64, FLEDGE_INT) => interp::of_float(v.i as f64),
        (Sh::F32, FLEDGE_FLOAT) => interp::of_float(v.f as f32 as f64),
        (Sh::F32, FLEDGE_INT) => interp::of_float(v.i as f32 as f64),
        (Sh::Bool, FLEDGE_BOOL | FLEDGE_INT) => (v.i != 0) as V,
        (Sh::Str, FLEDGE_STR) => {
            if v.len < -1 || v.len > i32::MAX as i64 {
                return Err("has a bad length");
            }
            if v.len > 0 && v.s.is_null() {
                return Err("has a length but no text");
            }
            interp::text(str_bytes(v.s, v.len))
        }
        (Sh::Struct(_), FLEDGE_STRUCT) if !v.s.is_null() => v.s as usize as V,
        (Sh::Struct(_), FLEDGE_STRUCT) => return Err("is a null struct"),
        (Sh::Handle(tid), FLEDGE_HANDLE) => {
            if handle_ptr(v.i, *tid).is_none() {
                return Err("is not a live handle of its type");
            }
            let b = interp::alloc(8);
            unsafe { wr(b, v.i) };
            b as usize as V
        }
        (Sh::Arr(item), FLEDGE_ARRAY) => {
            let n = usize::try_from(v.len).ok().filter(|n| *n <= i32::MAX as usize).ok_or("has a bad length")?;
            if n > 0 && v.s.is_null() {
                return Err("has no items");
            }
            let s = v.s as *const u8;
            match &**item {
                Sh::Num(size) => {
                    unsafe { tn_view_add(s, (n * size) as i64) };
                    array(n, s)
                }
                Sh::Struct(size) => {
                    // the structs stay where they are; the array holds their addresses, as Fledge keeps structs
                    if v.i == 1 {
                        unsafe { tn_view_add(s, (n * 8) as i64) };
                        array(n, s)
                    } else {
                        let t = interp::alloc(n * 8);
                        for k in 0..n {
                            unsafe { wr(t.add(k * 8), s.add(k * size)) };
                        }
                        array(n, t)
                    }
                }
                Sh::Str => {
                    let t = interp::alloc(n * 8);
                    for k in 0..n {
                        let c: *const c_char = unsafe { rd(s.add(k * 8)) };
                        unsafe { wr(t.add(k * 8), interp::text(str_bytes(c, -1)) as usize) };
                    }
                    array(n, t)
                }
                _ => return Err("has the wrong kind"),
            }
        }
        (Sh::Void, _) => 0,
        _ => return Err("has the wrong kind"),
    })
}
fn str_bytes<'a>(s: *const c_char, len: i64) -> &'a [u8] {
    if s.is_null() {
        &[]
    } else if len >= 0 {
        unsafe { std::slice::from_raw_parts(s as *const u8, len as usize) }
    } else {
        unsafe { CStr::from_ptr(s).to_bytes() }
    }
}
/// Scalar results fit in the host value itself. They never borrow from Keep.
#[inline]
fn scalar(v: V, t: &Sh) -> Option<FledgeValue> {
    let mut r = FledgeValue::none();
    let at = v as usize as *const u8;
    match t {
        Sh::Int | Sh::Long => (r.kind, r.i) = (FLEDGE_INT, v as i64),
        Sh::F64 | Sh::F32 => (r.kind, r.f) = (FLEDGE_FLOAT, interp::float(v)),
        Sh::Bool => (r.kind, r.i) = (FLEDGE_BOOL, v as i64),
        Sh::Handle(_) => (r.kind, r.i) = (FLEDGE_HANDLE, unsafe { rd::<i64>(at) }),
        Sh::Void | Sh::Num(_) => {}
        Sh::Str | Sh::Struct(_) | Sh::Arr(_) => return None,
    }
    Some(r)
}
/// A host value from a Fledge value of shape `t`. `copy`: into `keep`, for a value that outlives the call (a
/// result); else structs and arrays are given in place (arguments of a host function). Texts are always copied.
pub(crate) fn from_fledge(v: V, t: &Sh, keep: &mut Keep, copy: bool) -> FledgeValue {
    if let Some(r) = scalar(v, t) {
        return r;
    }
    let mut r = FledgeValue::none();
    let at = v as usize as *const u8;
    match t {
        Sh::Str => {
            let b = unsafe { interp::bytes(v) };
            // a NUL inside stays: `len` counts all bytes
            (r.kind, r.s, r.len) = (FLEDGE_STR, keep.bytes(b) as *const c_char, b.len() as i64);
        }
        Sh::Struct(size) => {
            let s = if copy {
                let p = keep.room(*size);
                unsafe { std::ptr::copy_nonoverlapping(at, p, *size) };
                p as *const u8
            } else {
                at
            };
            (r.kind, r.s) = (FLEDGE_STRUCT, s as *const c_char);
        }
        Sh::Arr(item) => {
            let n = unsafe { rd::<i32>(at) } as usize;
            let items: *const u8 = unsafe { rd(at.add(8)) };
            r.kind = FLEDGE_ARRAY;
            r.len = n as i64;
            r.s = match &**item {
                Sh::Num(size) if copy => {
                    let p = keep.room(n * size);
                    unsafe { std::ptr::copy_nonoverlapping(items, p, n * size) };
                    p as *const c_char
                }
                Sh::Num(_) => items as *const c_char,
                Sh::Struct(size) if copy => {
                    let p = keep.room(n * size);
                    for k in 0..n {
                        unsafe { std::ptr::copy_nonoverlapping(rd::<*const u8>(items.add(k * 8)), p.add(k * size), *size) };
                    }
                    p as *const c_char
                }
                Sh::Struct(_) => {
                    r.i = 1; // the addresses of the structs
                    items as *const c_char
                }
                Sh::Str => {
                    r.i = 1;
                    let p = keep.room(n * 8);
                    for k in 0..n {
                        let s = unsafe { interp::bytes(rd::<usize>(items.add(k * 8)) as V) };
                        unsafe { wr(p.add(k * 8), keep.bytes(s)) };
                    }
                    p as *const c_char
                }
                _ => std::ptr::null(),
            };
        }
        _ => unreachable!(),
    }
    r
}

/// A Fledge value from what machine code passes for shape `t` in 64 bits (embed_jit.rs).
pub(crate) fn of_raw(x: u64, t: &Sh) -> V {
    match t {
        Sh::Int => x as i32 as V,
        Sh::Long => x as i64 as V,
        Sh::F32 => interp::of_float(f32::from_bits(x as u32) as f64),
        Sh::Bool => (x & 0xff != 0) as V,
        _ => x as V,
    }
}
/// What machine code takes for shape `t` in 64 bits.
pub(crate) fn raw(v: V, t: &Sh) -> u64 {
    match t {
        Sh::Int => v as i32 as i64 as u64,
        Sh::F32 => (interp::float(v) as f32).to_bits() as u64,
        _ => v as u64,
    }
}

// ---- handles ----

struct Slot {
    gen: u32,
    live: bool,
    ptr: usize,
    tid: u32,
}
#[derive(Default)]
struct Handles {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// name and destructor of each handle type
    types: Vec<(String, Option<Dtor>)>,
    /// handles that end with the outermost call that runs
    temps: Vec<i64>,
}
static HANDLES: Mutex<Handles> = Mutex::new(Handles { slots: vec![], free: vec![], types: vec![], temps: vec![] });
fn handles() -> std::sync::MutexGuard<'static, Handles> {
    HANDLES.lock().unwrap_or_else(|e| e.into_inner())
}
fn handle_ptr(id: i64, tid: u32) -> Option<usize> {
    let h = handles();
    let s = h.slots.get(((id & 0xffff_ffff) as usize).checked_sub(1)?)?;
    (s.live && s.gen == (id >> 32) as u32 && s.tid == tid).then_some(s.ptr)
}
fn type_id(name: &str) -> Option<u32> {
    handles().types.iter().position(|t| t.0 == name).map(|i| i as u32)
}
fn new_handle(ty: *const c_char, p: *mut c_void, temp: bool) -> FledgeValue {
    let Some(tid) = type_id(unsafe { text(ty) }) else { return fledge_error_value(c"no such handle type") };
    let mut h = handles();
    let i = match h.free.pop() {
        Some(i) => i as usize,
        None => {
            h.slots.push(Slot { gen: 0, live: false, ptr: 0, tid: 0 });
            h.slots.len() - 1
        }
    };
    let s = &mut h.slots[i];
    s.gen = s.gen.wrapping_add(1);
    (s.live, s.ptr, s.tid) = (true, p as usize, tid);
    let id = ((s.gen as i64) << 32) | (i as i64 + 1);
    if temp {
        h.temps.push(id);
        NTEMPS.store(h.temps.len(), Relaxed);
    }
    FledgeValue { kind: FLEDGE_HANDLE, i: id, ..FledgeValue::none() }
}
fn fledge_error_value(m: &'static CStr) -> FledgeValue {
    FledgeValue { kind: FLEDGE_ERROR, s: m.as_ptr(), len: -1, ..FledgeValue::none() }
}
/// End handle `id`: its destructor runs, outside the lock.
fn end_handle(id: i64) {
    let ended = {
        let mut h = handles();
        let Some(i) = ((id & 0xffff_ffff) as usize).checked_sub(1) else { return };
        match h.slots.get_mut(i) {
            Some(s) if s.live && s.gen == (id >> 32) as u32 => {
                s.live = false;
                let (p, t) = (s.ptr, s.tid);
                h.free.push(i as u32);
                h.types[t as usize].1.map(|d| (d, p))
            }
            _ => None,
        }
    };
    if let Some((d, p)) = ended {
        d(p as *mut c_void);
    }
}
/// The number of temporary handles, read without the lock: most calls make none.
static NTEMPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub(crate) fn temps_mark() -> usize {
    NTEMPS.load(Relaxed)
}
pub(crate) fn temps_end(m: usize) {
    if NTEMPS.load(Relaxed) <= m {
        return;
    }
    let ids: Vec<i64> = {
        let mut h = handles();
        let at = m.min(h.temps.len());
        let ids = h.temps.split_off(at);
        NTEMPS.store(h.temps.len(), Relaxed);
        ids
    };
    for id in ids.into_iter().rev() {
        end_handle(id);
    }
}

/// A handle type for programs compiled in `c` from now on: Fledge sees `struct NAME { handle: long }`. `dtor`
/// (may be null) gets the pointer of each handle of the type when it ends. Gives 0, or 1 for a bad name.
#[no_mangle]
pub extern "C" fn fledge_handle_type(c: *mut Context, name: *const c_char, dtor: Option<Dtor>) -> i32 {
    let name = unsafe { text(name) }.trim().to_string();
    if !is_name(&name) {
        return 1;
    }
    let tid = {
        let mut h = handles();
        match h.types.iter().position(|t| t.0 == name) {
            Some(i) => {
                h.types[i].1 = dtor;
                i as u32
            }
            None => {
                h.types.push((name.clone(), dtor));
                h.types.len() as u32 - 1
            }
        }
    };
    let decl = format!("struct {name} {{\n    handle: long\n}}");
    let mut types = context(c).types.lock().unwrap_or_else(|e| e.into_inner());
    types.retain(|t| t.name != name);
    types.push(HostType { name, decl, layout: None, handle: Some(tid) });
    0
}
/// A new handle of type `ty` for `p`, which lives until fledge_handle_free.
#[no_mangle]
pub extern "C" fn fledge_handle(ty: *const c_char, p: *mut c_void) -> FledgeValue {
    new_handle(ty, p, false)
}
/// The same for a handle that ends (and its destructor runs) when the outermost call that runs now returns.
#[no_mangle]
pub extern "C" fn fledge_handle_temp(ty: *const c_char, p: *mut c_void) -> FledgeValue {
    new_handle(ty, p, true)
}
/// The pointer of handle `v` when it is a live handle of type `ty`, else null.
#[no_mangle]
pub extern "C" fn fledge_handle_get(v: FledgeValue, ty: *const c_char) -> *mut c_void {
    if v.kind != FLEDGE_HANDLE {
        return std::ptr::null_mut();
    }
    type_id(unsafe { text(ty) }).and_then(|t| handle_ptr(v.i, t)).map_or(std::ptr::null_mut(), |p| p as *mut c_void)
}
/// End handle `v`: its destructor runs now; Fledge code that still has it gets an error when it gives it back.
#[no_mangle]
pub extern "C" fn fledge_handle_free(v: FledgeValue) {
    if v.kind == FLEDGE_HANDLE {
        end_handle(v.i);
    }
}

fn is_name(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
/// C size and alignment of a field type of a host struct.
fn c_field(t: &str) -> Option<i64> {
    Some(match t {
        "bool" | "i8" | "u8" | "byte" | "sbyte" => 1,
        "i16" | "u16" | "short" | "ushort" => 2,
        "int" | "i32" | "u32" | "uint" | "f32" | "float" => 4,
        "long" | "i64" | "u64" | "ulong" | "f64" | "double" | "ptr" => 8,
        _ => return None,
    })
}
/// Name and fields of `struct NAME { a: T, b, c: U }` (fields may also be on lines of their own).
fn parse_struct(decl: &str) -> Option<(String, Vec<(String, String)>)> {
    let rest = decl.trim().strip_prefix("struct")?;
    let (head, body) = rest.split_once('{')?;
    let body = body.trim_end().strip_suffix('}')?;
    let name = head.trim().to_string();
    if !is_name(&name) || body.contains(['{', '}']) {
        return None;
    }
    let mut fields = vec![];
    let mut names: Vec<String> = vec![];
    for part in body.split([',', '\n', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once(':') {
            Some((n, t)) => {
                names.push(n.trim().to_string());
                let t = t.trim().to_string();
                for n in names.drain(..) {
                    if !is_name(&n) {
                        return None;
                    }
                    fields.push((n, t.clone()));
                }
            }
            None => names.push(part.to_string()),
        }
    }
    (names.is_empty() && !fields.is_empty()).then_some((name, fields))
}
/// A struct of the host for programs compiled in `c` from now on, such as
/// `struct Unit { x: f32, z: f32, hp: int, alive: bool }`, with numbers and bools as fields. Fledge places the
/// fields as C does, in their order, so a pointer to the host's own struct is the Fledge value. Gives its size in
/// bytes (compare it with sizeof), or -1 when `decl` is not such a struct.
#[no_mangle]
pub extern "C" fn fledge_type(c: *mut Context, decl: *const c_char) -> i64 {
    let Some((name, fields)) = parse_struct(unsafe { text(decl) }) else { return -1 };
    let mut off = vec![];
    let (mut size, mut align) = (0i64, 1i64);
    for (_, t) in &fields {
        let Some(s) = c_field(t) else { return -1 };
        size = (size + s - 1) / s * s;
        off.push(size as i32);
        size += s;
        align = align.max(s);
    }
    size = (size + align - 1) / align * align;
    let body: String = fields.iter().map(|(n, t)| format!("    {n}: {t}\n")).collect();
    let decl = format!("struct {name} {{\n{body}}}");
    let mut types = context(c).types.lock().unwrap_or_else(|e| e.into_inner());
    types.retain(|t| t.name != name);
    types.push(HostType { name, decl, layout: Some((off, size, align)), handle: None });
    size
}

/// Add a function of the host, for programs compiled from now on. `header` is its Fledge header, such as
/// `fn clamp(x: int, lo: int, hi: int) -> int`. Gives 0, or 1 when the header is not one.
#[no_mangle]
pub extern "C" fn fledge_host(header: *const c_char, f: Option<HostFn>, user: *mut c_void) -> i32 {
    fledge_context_host(std::ptr::null_mut(), header, f, user)
}

/// A new context: no host functions, no capabilities.
#[no_mangle]
pub extern "C" fn fledge_context_new() -> *mut Context {
    Box::into_raw(Box::new(Context { hosts: Mutex::new(vec![]), types: Mutex::new(vec![]), caps: Mutex::new(vec![]), jit: AtomicBool::new(std::env::var_os("FLEDGE_EMBED_JIT").is_some_and(|v| v == "1")) }))
}
/// Programs compiled in `c` keep working after it is freed.
#[no_mangle]
pub extern "C" fn fledge_context_free(c: *mut Context) {
    if !c.is_null() {
        drop(unsafe { Box::from_raw(c) });
    }
}
/// Grant capabilities to programs compiled in `c` (null: the default context) from now on (EXPERIMENTAL,
/// spec/permissions.md): a list such as `net:api.example.com,read:./data`, `all`, or `none` (the start). Replaces
/// the earlier grant. Gives 0, or 1 and the reason as JSON in `*error` when the list is not one.
#[no_mangle]
pub extern "C" fn fledge_allow(c: *mut Context, names: *const c_char, error: *mut *mut c_char) -> i32 {
    match caps::parse(unsafe { text(names) }, true) {
        Ok(v) => {
            *context(c).caps.lock().unwrap_or_else(|e| e.into_inner()) = v;
            0
        }
        Err((m, _, _)) => {
            give(error, self::error("FDG0002", &m));
            1
        }
    }
}
/// Programs compiled in `c` from now on run as machine code (on: 1) or in the interpreter (0, at first).
/// Gives 0, or 1 when this system cannot make machine code.
#[no_mangle]
pub extern "C" fn fledge_context_jit(c: *mut Context, on: i32) -> i32 {
    if on != 0 && !crate::embed_jit::AVAILABLE {
        return 1;
    }
    context(c).jit.store(on != 0, Relaxed);
    0
}
fn header_name(header: &str) -> Option<String> {
    let rest = header.strip_prefix("fn ")?;
    let name: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    (!name.is_empty() && header.contains('(') && !header.contains('{') && !header.contains('\n')).then_some(name)
}
fn add_host(c: *mut Context, header: *const c_char, kind: HostKind) -> i32 {
    let header = unsafe { text(header) }.trim().to_string();
    let Some(name) = header_name(&header) else { return 1 };
    let mut hosts = context(c).hosts.lock().unwrap_or_else(|e| e.into_inner());
    hosts.retain(|h| h.name != name);
    hosts.push(Host { header, name, kind });
    0
}
/// fledge_host for context `c` (null: the default context).
#[no_mangle]
pub extern "C" fn fledge_context_host(c: *mut Context, header: *const c_char, f: Option<HostFn>, user: *mut c_void) -> i32 {
    let Some(f) = f else { return 1 };
    add_host(c, header, HostKind::Values(f, user as usize))
}
static SYMS: AtomicU64 = AtomicU64::new(0);
/// A C function of the host that Fledge calls directly, as an `extern fn` with this header: numbers, bool, str
/// (const char *), arrays (pointers to the items), ptr and host structs (pointers) as spec/modules/c.md says.
/// Gives 0, or 1 when the header is not one.
#[no_mangle]
pub extern "C" fn fledge_extern(c: *mut Context, header: *const c_char, f: *const c_void) -> i32 {
    let h = unsafe { text(header) }.trim();
    let Some(name) = header_name(h) else { return 1 };
    if f.is_null() {
        return 1;
    }
    let sym = format!("__fledge_x{}_{name}", SYMS.fetch_add(1, Relaxed));
    crate::native::register(&sym, f as *const u8);
    add_host(c, header, HostKind::C(sym))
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

/// The program of `src` with the host types and functions added and checked, what it may not do with the
/// capabilities `granted`, and the shape of each struct that the host makes.
fn front(src: &str, hosts: &[Host], types: &[HostType], granted: &[Item]) -> Result<(Prog, Deny, Vec<Option<Sh>>), String> {
    // a `use` of a file of the program needs the whole of `read`: its path is not checked against `read:PATH`
    let reads = granted.iter().any(|i| i.bits & caps::READ != 0 && i.arg.is_none());
    let have = granted.iter().fold(0, |a, i| a | i.bits);
    interp::EMBEDDED.store(true, Relaxed);
    // host types first; each host function stands in the program with a body that the interpreter replaces, or
    // as an `extern fn` of the host's C function
    let mut all = src.to_string();
    let prelude = all.len();
    for t in types {
        all += &format!("\n{}\n", t.decl);
        // a field that the program may change: never a value struct (spec/values.md), so it stays where the host has it
        let f = t.decl.split_once('{').and_then(|x| x.1.split(':').next()).map(str::trim).unwrap_or("handle");
        all += &format!("\nfn __fledge_keep_{}(v: {}) {{\n    v.{f} = v.{f}\n}}\n", t.name, t.name);
    }
    for h in hosts {
        if let HostKind::C(sym) = &h.kind {
            all += &format!("\nextern {} = \"{sym}\"\n", h.header);
            continue;
        }
        let ret = h.header.rsplit_once("->").map(|x| x.1.trim()).filter(|_| h.header.rfind(')') < h.header.rfind("->"));
        let value = match ret {
            None => String::new(),
            Some("int" | "long") => "0".into(),
            Some("f64" | "double") => "0.0".into(),
            Some("f32" | "float") => "f32(0)".into(),
            Some("bool") => "false".into(),
            Some("str") => "\"\"".into(),
            Some(t) if t.starts_with('[') => "[]".into(),
            Some(t) if types.iter().any(|x| x.name == t) => format!("abort_host_{t}()"),
            Some(t) => return Err(error("FDG0006", &format!("host function `{}` gives {t}; host functions take and give int, long, f64, f32, bool, str, host types and arrays", h.name))),
        };
        all += &format!("\n{} {{\n    return {value}\n}}\n", h.header);
    }
    // a host function that gives a host struct needs a value of it to stand in the program: one that is never made
    for t in types {
        if hosts.iter().any(|h| matches!(h.kind, HostKind::Values(..)) && h.header.rsplit_once("->").is_some_and(|x| x.1.trim() == t.name)) {
            all += &format!("\nfn abort_host_{n}() -> {n} {{\n    let xs: [{n}] = []\n    return xs[0]\n}}\n", n = t.name);
        }
    }
    let name = "embedded.fdg";
    let denied = |m: &str| error("FDG0018", &format!("`use {m}` reads a file, which needs `read`; the host does not grant this program (fledge_allow)"));
    // files of the program besides the source come from the disk: refused before anything is read
    if !reads {
        for l in src.lines() {
            let Some(rest) = l.trim_start().strip_prefix("use ") else { continue };
            let m = rest.split_whitespace().next().unwrap_or("");
            if crate::stdlib::get(m).is_none() {
                return Err(denied(m));
            }
        }
    }
    // Without unrestricted read, resolve standard modules in memory. The host
    // working directory and its package lock do not belong to this program.
    let mut files = if reads {
        Files::read(name, HashMap::from([(name.to_string(), all)])).map_err(|e| error("FDG0000", &e))?
    } else {
        Files::in_memory(name, all, HashMap::new())
    };
    if !reads {
        if let Some(f) = files.all.iter().skip(1).find(|f| !f.std) {
            return Err(denied(&f.path));
        }
    }
    // the host decides what the program may do; `allow` lines of the program grant nothing here
    if granted.iter().any(|i| i.name == "all") {
        files.caps.declared = None;
    } else {
        files.caps.host = Some(granted.to_vec());
        files.caps.host_at = Some(files.all[0].base + prelude);
    }
    let mut prog = files.front().map_err(|e| crate::diag::report(&files, &e))?;
    if !prog.globals.is_empty() {
        // they are set before `main`, which does not run here, and the memory of a call is freed when it ends
        return Err(error("FDG0017", "an embedded program cannot have module-level `var` or `let` yet: keep the state in a struct or array of the host"));
    }
    // what `caps::check` does not refuse and the runtime does not check
    let mut deny = Deny::default();
    for (i, f) in prog.funcs.iter().enumerate() {
        let Some(x) = &f.ext else { continue };
        let file = &files.all[files.at(f.sp.s)];
        if file.std && caps::embed_denies_c(&file.path, &x.sym, have) {
            deny.funcs.insert(i, caps::NO_PROCESS);
        }
    }
    for b in [B::ReadInput, B::Args, B::Conc] {
        if let Some(why) = caps::embed_denies(b, have) {
            deny.builtins.push((b, why));
        }
    }
    // host structs: the layout of C, and the shape of each struct of the program that the host made
    let mut kinds: Vec<Option<Sh>> = vec![None; prog.structs.len()];
    for t in types {
        let Some(i) = prog.structs.iter().position(|s| s.name == t.name) else { continue };
        let s = &mut prog.structs[i];
        match (&t.layout, t.handle) {
            (Some((off, size, align)), _) => {
                let l = Layout { off: off.clone(), order: (0..off.len()).collect(), size: *size, align: *align };
                (s.at, s.vat, s.value) = (l.clone(), l, false);
                kinds[i] = Some(Sh::Struct(*size as usize));
            }
            (None, Some(tid)) => kinds[i] = Some(Sh::Handle(tid)),
            _ => {}
        }
    }
    interp::prepare(&prog).map_err(|e| error("FDG0009", &e))?;
    Ok((prog, deny, kinds))
}

/// Functions callable by name; not those in `gone` (removed by a reload, whose code stays). A function of the source
/// goes before one of the same name in a module, wherever a reload put them.
fn names_of(prog: &Prog, gone: &[usize]) -> HashMap<String, usize> {
    let mut names = HashMap::new();
    let own = |i: &usize| prog.homes.get(*i).is_some_and(|h| h.is_empty());
    for i in (0..prog.funcs.len()).filter(own).chain((0..prog.funcs.len()).filter(|i| !own(i))) {
        let f = &prog.funcs[i];
        if !f.is_test && !f.name.starts_with("__fledge_keep_") && !f.name.starts_with("abort_host_") && !gone.contains(&i) {
            names.entry(f.name.clone()).or_insert(i);
        }
    }
    names
}

/// The host functions that take and give values: the index of each in `prog`, and its code.
fn natives(names: &HashMap<String, usize>, sigs: &[Option<Sig>], hosts: &[Host]) -> Result<Vec<(usize, Box<Native>)>, String> {
    let mut out = vec![];
    for h in hosts {
        let HostKind::Values(f, user) = h.kind else { continue };
        let i = names[&h.name];
        let Some(sig) = sigs[i].clone() else {
            return Err(error("FDG0006", &format!("host function `{}`: host functions take and give int, long, f64, f32, bool, str, host types and arrays of them", h.name)));
        };
        let body = native(h.name.clone(), f, user, sig.clone());
        out.push((i, Box::new(Native { sig, body })));
    }
    Ok(out)
}

/// Room for functions that fledge_reload adds.
const ROOM: usize = 1024;

fn compile(cx: &Context, src: &str) -> Result<Program, String> {
    let hosts = cx.hosts.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let types = cx.types.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let caps = cx.caps.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let jit = cx.jit.load(Relaxed);
    let (prog, deny, kinds) = front(src, &hosts, &types, &caps)?;
    let names = names_of(&prog, &[]);
    let sigs: Vec<Option<Sig>> = (0..prog.funcs.len()).map(|i| sig_of(&prog, i, &kinds)).collect();
    let mut code = interp::Program::sandboxed(&prog, false, prog.funcs.len() + ROOM, &deny);
    let natives = natives(&names, &sigs, &hosts)?;
    for (i, n) in &natives {
        let n: *const Native = &**n;
        // the Native lives in the program as long as the code
        code.set_native(*i, unsafe { &*n }.sig.params.len(), Box::new(move |a| (unsafe { &*n }.body)(a)));
    }
    let stop = Box::new(Stop { stop: AtomicBool::new(false), late: AtomicBool::new(false), micros: AtomicU64::new(0) });
    let jit = if jit { Some(crate::embed_jit::Jit::new(&prog, &natives, &sigs, &names, &deny, &*stop as *const Stop as usize)?) } else { None };
    let zero = || AtomicU64::new(0);
    let shape = Shape::new(prog, names, sigs);
    Ok(Program {
        first: shape,
        latest: OnceLock::new(),
        on_stack: zero(),
        profile: Default::default(),
        code,
        jit,
        last: Mutex::new(Keep::default()),
        has_copy: AtomicBool::new(false),
        room: AtomicU64::new(1 << 20),
        memory: zero(),
        steps: zero(),
        micros: zero(),
        interruptible: AtomicBool::new(false),
        stop,
        used: zero(),
        natives: natives.into_iter().map(|n| n.1).collect(),
        hosts,
        types,
        caps,
    })
}

/// Only one fledge_reload at a time.
static RELOAD: Mutex<()> = Mutex::new(());

/// EXPERIMENTAL (spec/hot.md): replace the functions of `p` with those of `source`, also while a call runs (for
/// example from a host function); running calls finish with the old code, later calls of each function take the
/// new one. Gives 0; 1 with JSON in `*error` when `source` has errors; 2 when the change needs a new program
/// (types or headers changed, or `p` is machine code), with the reason as JSON. On 1 and 2, `p` stays as it was.
/// The host functions, types and capabilities stay those the program was compiled with.
#[no_mangle]
pub extern "C" fn fledge_reload(p: *mut Program, source: *const c_char, error_out: *mut *mut c_char) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else {
        give(error_out, error("FDG0000", "no program"));
        return 1;
    };
    let _one = RELOAD.lock().unwrap_or_else(|e| e.into_inner());
    let (new, deny, kinds) = match front(unsafe { text(source) }, &p.hosts, &p.types, &p.caps) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    if p.jit.is_some() {
        give(error_out, "{\"ok\":false,\"restart\":{\"what\":\"program\",\"why\":\"machine code is not reloaded: compile the program again\"}}".into());
        return 2;
    }
    let mut plan = match crate::hot::plan(&p.shape().prog, new, p.code.room(), false) {
        Ok(plan) => plan,
        Err((why, _)) => {
            give(error_out, format!("{{\"ok\":false,\"restart\":{why}}}"));
            return 2;
        }
    };
    let names = names_of(&plan.prog, &plan.gone);
    let sigs: Vec<Option<Sig>> = (0..plan.prog.funcs.len()).map(|i| sig_of(&plan.prog, i, &kinds)).collect();
    let natives = match natives(&names, &sigs, &p.hosts) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    plan.install.retain(|i| !natives.iter().any(|n| n.0 == *i));
    unsafe {
        p.code.install(&plan.prog, &plan.install, &deny);
        for (i, n) in natives {
            p.code.set_native_shared(i, n.sig.params.len(), n.body);
        }
    }
    // A host may reload from inside a call. Never wait for that call here.
    // ONE also serializes yields. A suspended stack can contain calls of several programs.
    if let Ok(_idle) = ONE.try_lock() {
        if p.on_stack.load(Relaxed) == 0 && !p.profile.has_samples() {
            // No frame can use a previous function. RELOAD excludes other writers.
            unsafe { p.code.discard_replaced() };
        }
    }
    let shape = Arc::from(Shape::new(plan.prog, names, sigs));
    if let Some(m) = p.latest.get() {
        let old = std::mem::replace(&mut *m.lock().unwrap_or_else(|e| e.into_inner()), shape);
        drop(old);
    } else {
        // RELOAD serializes writers, including the first one.
        assert!(p.latest.set(Mutex::new(shape)).is_ok());
    }
    0
}

fn host_result(r: FledgeValue, ret: &Sh, name: &str) -> Result<V, V> {
    if r.kind == FLEDGE_ERROR {
        Err(interp::text(if r.s.is_null() { b"error" } else { unsafe { CStr::from_ptr(r.s) }.to_bytes() }))
    } else {
        to_fledge(&r, ret).map_err(|why| interp::text(format!("host function `{name}` gave a value that {why}").as_bytes()))
    }
}

/// A short list of scalar arguments needs no scratch buffers or copies of the arguments.
fn scalar_host<const N: usize>(name: String, f: HostFn, user: usize, sig: Sig) -> Box<dyn Fn(&[V]) -> V> {
    Box::new(move |args| {
        let vals: [FledgeValue; N] = std::array::from_fn(|i| scalar(args[i], &sig.params[i]).unwrap());
        let r = f(user as *mut c_void, vals.as_ptr(), N as i32);
        match host_result(r, &sig.ret, &name) {
            Ok(v) => v,
            Err(msg) => interp::raise(msg),
        }
    })
}

/// The code of host function `name`, which takes and gives values as `sig` says.
fn native(name: String, f: HostFn, user: usize, sig: Sig) -> Box<dyn Fn(&[V]) -> V> {
    if sig.params.iter().all(|t| matches!(t, Sh::Int | Sh::Long | Sh::F32 | Sh::F64 | Sh::Bool | Sh::Handle(_))) {
        match sig.params.len() {
            0 => return scalar_host::<0>(name, f, user, sig),
            1 => return scalar_host::<1>(name, f, user, sig),
            2 => return scalar_host::<2>(name, f, user, sig),
            3 => return scalar_host::<3>(name, f, user, sig),
            4 => return scalar_host::<4>(name, f, user, sig),
            _ => {}
        }
    }
    Box::new(move |args| {
        let mut keep = Keep::default();
        let mut small = [FledgeValue::none(); 8];
        let mut big = vec![];
        let vals: &mut [FledgeValue] = if args.len() <= small.len() { &mut small[..args.len()] } else { big.resize(args.len(), FledgeValue::none()); &mut big };
        // A callback can return one of its text arguments. Keep every copy through to_fledge.
        let mut bytes = [0u8; 128];
        let mut room = bytes.as_mut_slice();
        for (k, (v, t)) in args.iter().zip(&sig.params).enumerate() {
            if let Some(value) = scalar(*v, t) {
                vals[k] = value;
            } else if let Sh::Str = t {
                let b = unsafe { interp::bytes(*v) };
                let s = if b.len() < room.len() {
                    let (buf, tail) = room.split_at_mut(b.len() + 1);
                    room = tail;
                    buf[..b.len()].copy_from_slice(b);
                    buf.as_ptr()
                } else {
                    keep.bytes(b).cast_const()
                };
                vals[k] = FledgeValue { kind: FLEDGE_STR, s: s.cast(), len: b.len() as i64, ..FledgeValue::none() };
            } else {
                vals[k] = from_fledge(*v, t, &mut keep, false);
            }
        }
        let r = f(user as *mut c_void, vals.as_ptr(), vals.len() as i32);
        // an error jumps over this frame: free what it holds first, and make the message in memory of the
        // runtime, which the call frees
        let out = host_result(r, &sig.ret, &name);
        drop((keep, big));
        match out {
            Ok(v) => v,
            Err(msg) => interp::raise(msg),
        }
    })
}

thread_local! {
    /// The functions of the program (its Shape, another one after a reload) and the function of the last call on this
    /// thread (see prepare_call).
    static LAST_FN: std::cell::Cell<(u64, usize)> = const { std::cell::Cell::new((0, 0)) };
}
/// What a call needs to start: the function and its values, checked. Gives the error code and JSON otherwise.
pub(crate) fn prepare_call<'a>(shape: &'a Shape, name: *const c_char, args: *const FledgeValue, n: i32) -> Result<(usize, &'a Sig, &'a [FledgeValue]), String> {
    if n < 0 || n > 0 && args.is_null() {
        return Err(error("FDG0006", &format!("the call gives {n} values{}", if n < 0 { "" } else { ", but no address of them" })));
    }
    let args: &[FledgeValue] = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(args, n as usize) } };
    // a host calls the same function many times in a row: the last one found on this thread is checked first
    let (ls, li) = LAST_FN.get();
    let i = if ls == shape.id && li < shape.prog.funcs.len() && !name.is_null() && unsafe { CStr::from_ptr(name) }.to_bytes() == shape.prog.funcs[li].name.as_bytes() {
        li
    } else {
        let name = unsafe { text(name) };
        let Some(&i) = shape.names.get(name) else {
            return Err(error("FDG0005", &format!("there is no function `{name}`")));
        };
        LAST_FN.set((shape.id, i));
        i
    };
    let name = shape.prog.funcs[i].name.as_str();
    let f = &shape.prog.funcs[i];
    if args.len() != f.nparams {
        return Err(error("FDG0006", &format!("`{name}` takes {} values, not {}", f.nparams, args.len())));
    }
    let Some(sig) = &shape.sigs[i] else {
        return Err(error("FDG0006", &format!("`{name}` takes or gives a type other than int, long, f64, f32, bool, str, host types and arrays of them")));
    };
    Ok((i, sig, args))
}

/// Run function `i` of `p` with `vals` on this thread, in the interpreter or as machine code, with the limits of
/// `p`. Must be inside a call (`enter`). `co`: in a coroutine, whose time stops while it waits, so no time limit.
pub(crate) fn run(p: &Program, i: usize, vals: &[V], ret: &Sh, co: bool) -> Result<V, String> {
    let micros = if co { 0 } else { p.micros.load(Relaxed) };
    let steps = p.steps.load(Relaxed);
    // the interpreter counts steps only with a limit of steps or time, or for fledge_interrupt: else it runs the
    // code that does not count, at full speed (machine code checks a flag instead, which costs nothing measurable)
    let mut gauge = (steps > 0 || micros > 0 || p.interruptible.load(Relaxed)).then(|| Gauge::new(steps, micros, &p.stop.stop));
    // A coroutine can wait in a nested host call, then resume on another thread.
    // Count each program on that stack until its own interpreter returns. ONE
    // serializes the updates and the check in fledge_reload, also across resumes.
    let can_wait = co || crate::embed_co::inside();
    if can_wait {
        p.on_stack.fetch_add(1, Relaxed);
    }
    let r = match &p.jit {
        Some(j) => {
            // machine code counts no time: a watchdog thread sets `late`, which its loops check
            p.stop.micros.store(micros, Relaxed);
            let w = (micros > 0).then(|| crate::embed_jit::watch(micros, &p.stop));
            let r = j.call(i, vals, &p.first.sigs[i].as_ref().unwrap().params, ret);
            if let Some(w) = w {
                crate::embed_jit::unwatch(w);
            }
            r
        }
        None if p.profile.on() && !co => profiled(p, i, vals, gauge.as_mut()),
        None => p.code.call(i, vals, p.room.load(Relaxed) as usize, gauge.as_mut()),
    };
    if can_wait {
        p.on_stack.fetch_sub(1, Relaxed);
    }
    p.used.store(gauge.map_or(0, |g| g.used()), Relaxed);
    r
}

/// The same with fledge_set_profiling on; out of line, so that calls without it only read the flag.
#[cold]
#[inline(never)]
fn profiled(p: &Program, i: usize, vals: &[V], gauge: Option<&mut Gauge>) -> Result<V, String> {
    p.code.call_with_profile(i, vals, p.room.load(Relaxed) as usize, gauge, Some(&p.profile))
}

/// A call starts on this thread: the outermost one waits for other threads and sets the limits of `p`.
pub(crate) struct Enter<'a> {
    /// Keep the file table installed in tn_swap_files alive until leave restores its caller.
    _shape: &'a Shape,
    one: Option<std::sync::MutexGuard<'static, ()>>,
    mark: usize,
    views: i64,
    temps: Option<usize>,
    /// the capabilities of the program around this call
    caps: Option<Option<String>>,
    /// the table of the files of the program around this call
    files: *const c_char,
}
/// The capabilities the runtime checks now (crate::set_caps), so that calls of one program in a row set them once.
static CAPS: Mutex<Option<String>> = Mutex::new(None);
/// Set them; gives those before when they differ.
fn swap_caps(new: &Option<String>) -> Option<Option<String>> {
    let mut now = CAPS.lock().unwrap_or_else(|e| e.into_inner());
    if *now == *new {
        return None;
    }
    crate::set_caps(new.as_deref());
    Some(std::mem::replace(&mut now, new.clone()))
}
pub(crate) fn enter<'a>(p: &Program, shape: &'a Shape) -> Enter<'a> {
    let outer = DEPTH.get() == 0;
    let one = outer.then(|| ONE.lock().unwrap_or_else(|e| e.into_inner()));
    DEPTH.set(DEPTH.get() + 1);
    let temps = outer.then(temps_mark);
    if outer {
        p.stop.stop.store(false, Relaxed);
        p.stop.late.store(false, Relaxed);
        interp::limit_memory(p.memory.load(Relaxed).min(i64::MAX as u64) as i64);
    }
    let caps = swap_caps(&shape.prog.caps);
    let files = unsafe { tn_swap_files(shape.files.as_ref().map_or(std::ptr::null(), |f| f.as_ptr())) };
    Enter { _shape: shape, one, caps, files, mark: interp::mark(), views: unsafe { tn_views_mark(i32::from(outer)) }, temps }
}
/// The call ends: nothing that it made can be reached any more, as Fledge has no global variables.
#[inline(never)] // as `after_call` in interp.rs
pub(crate) fn leave(e: Enter<'_>) {
    interp::release(e.mark);
    unsafe { tn_views_release(e.views) };
    unsafe { tn_swap_files(e.files) };
    if let (None, Some(c)) = (&e.one, &e.caps) {
        swap_caps(c); // back to the program whose host function made this call
    }
    if e.one.is_some() {
        interp::limit_memory(0);
        unsafe { tn_embed_recycle() };
    }
    DEPTH.set(DEPTH.get() - 1);
    if let Some(m) = e.temps {
        temps_end(m);
    }
    drop(e.one);
}

/// Call function `name` of `p` with `n` values. Gives 0 and the value in `*result`; 1 when there is no such
/// function or the values do not fit its parameters; 101 for a runtime error. Errors are JSON in `*error`.
/// A host function may call again, also the same program.
#[no_mangle]
pub extern "C" fn fledge_call(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    call(p, name, args, n, result, error_out, false)
}
/// fledge_call for a function that gives a text: `*result` has a copy that belongs to the host, also after later
/// calls (of any thread) and fledge_free. Free it with fledge_free_string. Other results have no memory of their
/// own; a struct or an array is refused before the call (1).
#[no_mangle]
pub extern "C" fn fledge_call_owned(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    call(p, name, args, n, result, error_out, true)
}
fn call(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, result: *mut FledgeValue, error_out: *mut *mut c_char, owned: bool) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else {
        give(error_out, error("FDG0000", "no program"));
        return 1;
    };
    let shape = p.shape();
    let (i, sig, args) = match prepare_call(&shape, name, args, n) {
        Ok(x) => x,
        Err(e) => {
            give(error_out, e);
            return 1;
        }
    };
    if owned && matches!(sig.ret, Sh::Struct(_) | Sh::Arr(_)) {
        give(error_out, error("FDG0006", &format!("`{}` gives a struct or an array, which fledge_call_owned does not copy; use fledge_call", unsafe { text(name) })));
        return 1;
    }
    let e = enter(p, &shape);
    let mut small = [0 as V; 8];
    let mut big = vec![];
    let vals: &mut [V] = if args.len() <= small.len() { &mut small[..args.len()] } else { big.resize(args.len(), 0); &mut big };
    for (k, (a, t)) in args.iter().zip(&sig.params).enumerate() {
        match to_fledge(a, t) {
            Ok(v) => vals[k] = v,
            Err(why) => {
                leave(e);
                give(error_out, error("FDG0006", &format!("value {} of `{}` {why}", k + 1, unsafe { text(name) })));
                return 1;
            }
        }
    }
    let r = run(p, i, vals, &sig.ret, false);
    let code = match (&r, owned && sig.ret == Sh::Str && !result.is_null()) {
        (Ok(v), true) => {
            unsafe { *result = own(interp::bytes(*v)) };
            0
        }
        _ => finish(p, r, &sig.ret, result, error_out),
    };
    leave(e);
    code
}
/// A text with a 0 byte after it that belongs to the host.
fn own(b: &[u8]) -> FledgeValue {
    let s: Box<[u8]> = b.iter().copied().chain([0]).collect();
    FledgeValue { kind: FLEDGE_STR, s: Box::into_raw(s) as *const c_char, len: b.len() as i64, ..FledgeValue::none() }
}
/// Free the text of a result of fledge_call_owned: its `s` and `len`. Does nothing for null.
#[no_mangle]
pub extern "C" fn fledge_free_string(s: *const c_char, len: i64) {
    if !s.is_null() && len >= 0 {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(s as *mut u8, len as usize + 1)) });
    }
}
/// A runtime error without a line (from a host function or a limit) does not give line 0.
pub(crate) fn no_line(e: &str) -> String {
    e.replace(",\"at\":\"0\"}", "}").replace(",\"line\":0}", "}")
}
/// Give the result of a call to the host: 0 and the value, or 101 and the error.
pub(crate) fn finish(p: &Program, r: Result<V, String>, ret: &Sh, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    match r {
        Ok(v) => {
            if !result.is_null() {
                if !p.has_copy.load(Relaxed) {
                    if let Some(r) = scalar(v, ret) {
                        unsafe { *result = r };
                        return 0;
                    }
                }
                let r = {
                    let mut last = p.last.lock().unwrap_or_else(|e| e.into_inner());
                    last.clear();
                    let value = from_fledge(v, ret, &mut last, true);
                    p.has_copy.store(!last.bufs.is_empty(), Relaxed);
                    value
                };
                unsafe { *result = r };
            }
            0
        }
        Err(e) => {
            // a host function has no line
            let e = no_line(&e);
            give(error_out, format!("{{\"ok\":false,\"runtime_error\":{e}}}"));
            101
        }
    }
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
/// Whether calls of `p` in the interpreter can be stopped by fledge_interrupt (0 at first). They then count
/// steps, as with a limit of steps or time, which costs a little speed. Machine code can always be stopped.
#[no_mangle]
pub extern "C" fn fledge_set_interruptible(p: *mut Program, on: i32) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.interruptible.store(on != 0, Relaxed);
    }
}
/// Stop the call of `p` that runs now, from any thread; it ends with FDG1026. Does nothing when none runs, or
/// when an interpreted call counts no steps: no limit of steps or time, and not fledge_set_interruptible.
#[no_mangle]
pub extern "C" fn fledge_interrupt(p: *mut Program) {
    if let Some(p) = unsafe { p.as_ref() } {
        p.stop.stop.store(true, Relaxed);
    }
}
/// Steps that the last call of `p` took; 0 when it counted none (see fledge_interrupt).
#[no_mangle]
pub extern "C" fn fledge_steps(p: *mut Program) -> u64 {
    unsafe { p.as_ref() }.map_or(0, |p| p.used.load(Relaxed))
}
/// 1 when `p` runs as machine code, 0 in the interpreter.
#[no_mangle]
pub extern "C" fn fledge_is_jit(p: *mut Program) -> i32 {
    unsafe { p.as_ref() }.is_some_and(|p| p.jit.is_some()) as i32
}

/// EXPERIMENTAL: measure where calls of `p` spend their time (spec/profile.md), starting with an empty profile, or
/// stop. Gives 0, or 1 when it cannot: for machine code, or on this system.
#[no_mangle]
pub extern "C" fn fledge_set_profiling(p: *mut Program, on: i32) -> i32 {
    match unsafe { p.as_ref() } {
        Some(p) if on == 0 || crate::profile::WORKS && p.jit.is_none() => {
            p.profile.set(on != 0);
            0
        }
        _ => 1,
    }
}
/// The profile as folded stacks with nanoseconds. Gives the bytes it needs with the final 0, or 0 when there is
/// none; copies it to `out` only when `capacity` is enough.
#[no_mangle]
pub extern "C" fn fledge_profile_folded(p: *mut Program, out: *mut c_char, capacity: usize) -> usize {
    profile_text(p, out, capacity, false)
}
/// The same for speedscope.app.
#[no_mangle]
pub extern "C" fn fledge_profile_speedscope(p: *mut Program, out: *mut c_char, capacity: usize) -> usize {
    profile_text(p, out, capacity, true)
}
fn profile_text(p: *mut Program, out: *mut c_char, capacity: usize, scope: bool) -> usize {
    let Some(p) = (unsafe { p.as_ref() }) else { return 0 };
    let numbers = p.code.numbers();
    let funcs = &p.shape().prog.funcs;
    let t = p.profile.text(&|i| funcs.get(i).map_or("?".into(), |f| f.name.clone()), &|c| numbers.get(&c).copied(), scope);
    if t.is_empty() {
        return 0;
    }
    if !out.is_null() && capacity > t.len() {
        unsafe {
            std::ptr::copy_nonoverlapping(t.as_ptr(), out as *mut u8, t.len());
            *out.add(t.len()) = 0;
        }
    }
    t.len() + 1
}

#[no_mangle]
pub extern "C" fn fledge_free(p: *mut Program) {
    if !p.is_null() {
        LAST_FN.set((0, 0));
        let program = unsafe { Box::from_raw(p) };
        if program.jit.as_ref().is_some_and(|j| j.kept()) {
            // the threads of its server also read `stop` and `natives`
            Box::leak(program);
        } else {
            drop(program);
        }
        // A host can free another program from a callback. Never wait for its own call.
        if let Ok(_idle) = ONE.try_lock() {
            unsafe { tn_embed_trim() };
        }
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
    fn array_loops_keep_counted_steps() {
        let p = program("fn turn(n: int) -> int {
    let a = array(n, false)
    let yes = true
    let step = long(2)
    var k = long(1)
    while k<n {
        a[k] = yes
        k += step
    }
    var s = 0
    for i in 0..n {
        if a[i] {
            s += i
        }
    }
    return s
}");
        let arg = FledgeValue { kind: FLEDGE_INT, i: 10, ..FledgeValue::none() };
        // One call, six tests of the while condition and ten for increments.
        for limit in 1..=18 {
            fledge_set_steps(p, limit);
            let (code, message) = fails(p, c"turn", &arg, 1);
            if limit < 17 {
                assert_eq!(code, 101);
                assert!(message.contains("FDG1024"), "{message}");
            } else {
                assert_eq!(code, 0);
            }
            assert_eq!(fledge_steps(p), limit.min(17));
        }
        fledge_free(p);
    }

    fn program(source: &str) -> *mut Program {
        let source = CString::new(source).unwrap();
        let p = fledge_compile(source.as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        p
    }
    fn str_value(b: &[u8]) -> FledgeValue {
        FledgeValue { kind: FLEDGE_STR, s: b.as_ptr().cast(), len: b.len() as i64, ..FledgeValue::none() }
    }
    /// The code of fledge_call, and the error.
    fn fails(p: *mut Program, name: &CStr, args: *const FledgeValue, n: i32) -> (i32, String) {
        let mut e: *mut c_char = std::ptr::null_mut();
        let code = fledge_call(p, name.as_ptr(), args, n, std::ptr::null_mut(), &mut e);
        let m = unsafe { text(e) }.to_string();
        fledge_free_error(e);
        (code, m)
    }

    #[test]
    fn reload_keeps_metadata_only_while_used() {
        let p = program("fn answer() -> int { return 1 }");
        let reload = |src: &CStr| fledge_reload(p, src.as_ptr(), std::ptr::null_mut());
        assert_eq!(reload(c"fn answer() -> int { return 2 }"), 0);
        let running = unsafe { &*p }.shape();
        let old = Arc::downgrade(running.latest.as_ref().unwrap());
        assert_eq!(fails(p, c"answer", std::ptr::null(), 0).0, 0);
        assert_eq!(reload(c"fn other() -> int { return 3 }"), 0);
        assert!(running.names.contains_key("answer"));
        assert_eq!(old.strong_count(), 1);
        drop(running);
        assert!(old.upgrade().is_none());
        for i in 0..32 {
            let src = CString::new(format!("fn other() -> int {{ return {i} }}")).unwrap();
            assert_eq!(reload(&src), 0);
            assert_eq!(fails(p, c"answer", std::ptr::null(), 0).0, 1);
        }
        fledge_free(p);
    }

    #[test]
    fn cancelled_nested_call_cannot_wait_again() {
        use crate::embed_co::{fledge_co_free, fledge_co_new, fledge_co_resume, fledge_yield};
        use std::ptr::null_mut;
        extern "C" fn wait(_: *mut c_void, _: *const FledgeValue, _: i32) -> FledgeValue {
            fledge_yield(FledgeValue::none())
        }
        extern "C" fn bridge(inner: *mut c_void, _: *const FledgeValue, _: i32) -> FledgeValue {
            if fledge_call(inner.cast(), c"pause".as_ptr(), null_mut(), 0, null_mut(), null_mut()) != 0 {
                fledge_yield(FledgeValue::none());
            }
            FledgeValue::none()
        }
        let c = fledge_context_new();
        fledge_context_jit(c, 0);
        assert_eq!(fledge_context_host(c, c"fn sleep_frame()".as_ptr(), Some(wait), null_mut()), 0);
        let b = fledge_context_compile(c, c"fn pause() { sleep_frame() }".as_ptr(), null_mut());
        assert!(!b.is_null());
        assert_eq!(fledge_context_host(c, c"fn bridge()".as_ptr(), Some(bridge), b.cast()), 0);
        let a = fledge_context_compile(c, c"fn task() { bridge() }".as_ptr(), null_mut());
        assert!(!a.is_null());
        let co = fledge_co_new(a, c"task".as_ptr(), null_mut(), 0, null_mut());
        assert!(!co.is_null());
        assert_eq!(fledge_co_resume(co, FledgeValue::none(), null_mut(), null_mut()), 2);
        let active = |p: *mut Program| unsafe { &*p }.on_stack.load(Relaxed);
        assert_eq!((active(a), active(b)), (1, 1));
        fledge_co_free(co);
        assert_eq!((active(a), active(b)), (0, 0));
        fledge_free(a);
        fledge_free(b);
        fledge_context_free(c);
    }

    #[test]
    fn rejects_invalid_argument_metadata() {
        let p = program("fn answer() -> int { return 42 }\nfn one(x: int) -> int { return x }");
        assert_eq!(fails(p, c"answer", std::ptr::null(), -1).0, 1);
        let (code, m) = fails(p, c"one", std::ptr::null(), 1);
        assert!(code == 1 && m.contains("no address"), "{m}");
        assert_eq!(fails(p, c"answer", std::ptr::null(), 0).0, 0);
        assert_eq!(fails(std::ptr::null_mut(), c"answer", std::ptr::null(), 0).0, 1);
        let mut e: *mut c_char = std::ptr::null_mut();
        assert_eq!(fledge_call(p, std::ptr::null(), std::ptr::null(), 0, std::ptr::null_mut(), &mut e), 1);
        fledge_free_error(e);
        fledge_free(p);
    }

    #[test]
    fn rejects_invalid_string_metadata() {
        let p = program("fn size(s: str) -> int { return len(s) }");
        for (s, len) in [(std::ptr::null(), 1), (c"abc".as_ptr(), -2), (c"abc".as_ptr(), i64::MIN), (c"abc".as_ptr(), i32::MAX as i64 + 1)] {
            let v = FledgeValue { kind: FLEDGE_STR, s, len, ..FledgeValue::none() };
            let (code, m) = fails(p, c"size", &v, 1);
            assert!(code == 1 && m.contains("value 1 of `size` has a"), "{m}");
        }
        // an empty text needs no address
        let v = FledgeValue { kind: FLEDGE_STR, ..FledgeValue::none() };
        assert_eq!(fails(p, c"size", &v, 1).0, 0);
        fledge_free(p);
    }

    #[test]
    fn rejects_invalid_text_of_a_host_function() {
        extern "C" fn bad(_: *mut c_void, _: *const FledgeValue, _: i32) -> FledgeValue {
            FledgeValue { kind: FLEDGE_STR, len: 5, ..FledgeValue::none() }
        }
        let c = fledge_context_new();
        assert_eq!(fledge_context_host(c, c"fn bad() -> str".as_ptr(), Some(bad), std::ptr::null_mut()), 0);
        let p = fledge_context_compile(c, c"fn f() -> int { return len(bad()) }".as_ptr(), std::ptr::null_mut());
        assert!(!p.is_null());
        assert_eq!(fails(p, c"f", std::ptr::null(), 0).0, 101);
        fledge_free(p);
        fledge_context_free(c);
    }

    #[test]
    fn scalar_callback_arities() {
        extern "C" fn add(_: *mut c_void, args: *const FledgeValue, n: i32) -> FledgeValue {
            let args = unsafe { std::slice::from_raw_parts(args, n as usize) };
            FledgeValue { kind: FLEDGE_INT, i: args.iter().map(|v| v.i).sum(), ..FledgeValue::none() }
        }
        let args = [-17, 7, 0, 3, 5, 6, 9, 1, 8];
        for n in 0..=args.len() {
            let sig = Sig { params: vec![Sh::Int; n], ret: Sh::Int };
            let f = native("add".into(), add, 0, sig);
            assert_eq!(f(&args[..n]), args[..n].iter().sum());
        }
    }

    #[test]
    fn host_can_return_a_text_argument_with_interior_zeros() {
        extern "C" fn pick(_: *mut c_void, args: *const FledgeValue, n: i32) -> FledgeValue {
            if n != 2 {
                return FledgeValue::none();
            }
            let a = unsafe { std::slice::from_raw_parts(args, 2) };
            for v in a {
                if v.kind != FLEDGE_STR || v.s.is_null() || unsafe { *v.s.add(v.len as usize) } != 0 {
                    return FledgeValue::none();
                }
            }
            if str_bytes(a[0].s, a[0].len) != b"a\0b" {
                return FledgeValue::none();
            }
            a[1]
        }
        let c = fledge_context_new();
        let null = std::ptr::null_mut;
        assert_eq!(fledge_context_host(c, c"fn pick(a: str, b: str) -> str".as_ptr(), Some(pick), std::ptr::null_mut()), 0);
        let source = c"fn echo(a: str, b: str) -> str { return pick(a, b) }";
        for jit in 0..=i32::from(crate::embed_jit::AVAILABLE) {
            assert_eq!(fledge_context_jit(c, jit), 0);
            let p = fledge_context_compile(c, source.as_ptr(), null());
            assert!(!p.is_null());
            for n in [0, 3, 123, 124, 512] {
                let bytes = b"x\0y".repeat(171);
                let args = [str_value(b"a\0b"), str_value(&bytes[..n])];
                let mut v = FledgeValue::none();
                assert_eq!(fledge_call(p, c"echo".as_ptr(), args.as_ptr(), 2, &mut v, null()), 0);
                assert_eq!(v.kind, FLEDGE_STR);
                assert_eq!(str_bytes(v.s, v.len), &bytes[..n]);
            }
            fledge_free(p);
        }
        fledge_context_free(c);
    }

    #[test]
    fn rejects_null_callback() {
        assert_eq!(fledge_host(c"fn missing() -> int".as_ptr(), None, std::ptr::null_mut()), 1);
        let c = fledge_context_new();
        assert_eq!(fledge_context_host(c, c"fn missing() -> int".as_ptr(), None, std::ptr::null_mut()), 1);
        fledge_context_free(c);
    }

    #[test]
    fn owned_text_survives_later_calls_and_the_program() {
        let p = program("fn echo(s: str) -> str { return s }\nfn list() -> [int] { return [1] }\nfn two() -> int { return 2 }");
        let (mut first, mut later) = (FledgeValue::none(), FledgeValue::none());
        let null = std::ptr::null_mut;
        assert_eq!(fledge_call_owned(p, c"echo".as_ptr(), &str_value(b"a\0b"), 1, &mut first, null()), 0);
        assert_eq!(fledge_call(p, c"echo".as_ptr(), &str_value(b"xyz"), 1, &mut later, null()), 0);
        assert_eq!(fledge_call_owned(p, c"two".as_ptr(), std::ptr::null(), 0, &mut later, null()), 0);
        assert_eq!((later.kind, later.i), (FLEDGE_INT, 2));
        assert_eq!(fledge_call_owned(p, c"list".as_ptr(), std::ptr::null(), 0, &mut later, null()), 1);
        assert_eq!(fledge_call_owned(p, c"echo".as_ptr(), &str_value(b"x"), 1, std::ptr::null_mut(), null()), 0);
        fledge_free(p);
        assert_eq!((first.kind, first.len), (FLEDGE_STR, 3));
        assert_eq!(unsafe { std::slice::from_raw_parts(first.s.cast::<u8>(), 4) }, b"a\0b\0");
        fledge_free_string(first.s, first.len);
        fledge_free_string(std::ptr::null(), 0);
    }

    #[test]
    fn scalar_calls_release_the_previous_result_copy() {
        let p = program("fn echo(s: str) -> str { return s }\nfn list() -> [int] { return [1] }\nfn two() -> int { return 2 }");
        let (mut text, mut result) = (FledgeValue::none(), FledgeValue::none());
        let null = std::ptr::null_mut;
        let has_copy = || {
            let prog = unsafe { &*p };
            let live = !prog.last.lock().unwrap().bufs.is_empty();
            assert_eq!(live, prog.has_copy.load(Relaxed));
            live
        };
        assert_eq!(fledge_call(p, c"echo".as_ptr(), &str_value(b"a\0b"), 1, &mut text, null()), 0);
        assert!(has_copy());
        assert_eq!(unsafe { std::slice::from_raw_parts(text.s.cast::<u8>(), 4) }, b"a\0b\0");
        for _ in 0..2 {
            assert_eq!(fledge_call(p, c"two".as_ptr(), std::ptr::null(), 0, &mut result, null()), 0);
            assert_eq!((result.kind, result.i), (FLEDGE_INT, 2));
            assert!(!has_copy());
        }
        assert_eq!(fledge_call(p, c"list".as_ptr(), std::ptr::null(), 0, &mut result, null()), 0);
        assert!(has_copy());
        assert_eq!((result.kind, result.len), (FLEDGE_ARRAY, 1));
        assert_eq!(unsafe { *result.s.cast::<i32>() }, 1);
        assert_eq!(fledge_call_owned(p, c"two".as_ptr(), std::ptr::null(), 0, &mut result, null()), 0);
        assert!(!has_copy());
        fledge_free(p);
    }

    #[test]
    fn stack_budget_updates_from_several_threads() {
        let p = program("fn answer() -> int { return 42 }");
        let at = p as usize;
        std::thread::scope(|s| {
            for i in 0..4 {
                s.spawn(move || (0..1000).for_each(|_| fledge_set_stack(at as *mut Program, (1 << 20) + i)));
            }
        });
        assert!(((1 << 20)..(1 << 20) + 4).contains(&unsafe { &*p }.room.load(Relaxed)));
        assert_eq!(fails(p, c"answer", std::ptr::null(), 0).0, 0);
        fledge_free(p);
    }
}
