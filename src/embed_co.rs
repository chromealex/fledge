//! Coroutines of embedded programs (spec/embedding.md): a call of a Fledge function that runs on a stack of its own
//! and stops whenever a host function calls fledge_yield; the host goes on with the next frame and resumes it later.
//! Game scripts use it to wait for frames or events without any new syntax: `wait(30)` is a host function.
//! The stack switch and the arena of each coroutine are in runtime.c (tn_co_*).
use crate::embed::{self, FledgeValue, Keep, Program, DEPTH, FLEDGE_ERROR, FLEDGE_NONE, FLEDGE_STR};
use crate::interp;
use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::sync::atomic::Ordering::Relaxed;

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_co_new(f: extern "C" fn(*mut c_void), arg: *mut c_void, stack: i64) -> *mut c_void;
    fn tn_co_resume(c: *mut c_void) -> i64;
    fn tn_co_yield(c: *mut c_void);
    fn tn_co_pools(c: *mut c_void) -> i32;
    fn tn_co_free(c: *mut c_void);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    New,
    Suspended,
    Running,
    Done,
}

pub struct Co {
    /// A nested host call may restore the outer file table after a yield.
    files_from: Option<std::sync::Arc<embed::Shape>>,
    p: *const Program,
    f: usize,
    /// the values of the call; texts copied into `own`
    args: Vec<FledgeValue>,
    own: Vec<Vec<u8>>,
    raw: *mut c_void,
    state: State,
    /// calls inside the coroutine while it is stopped (1: its own)
    depth: u32,
    /// the function of the `sort_by` that it is in
    comparing: interp::Comparing,
    /// set by fledge_co_free: the next fledge_yield ends the coroutine with an error
    cancel: bool,
    /// what resume gives in, and what yield or the end gives out, with their texts
    inbox: FledgeValue,
    in_keep: Keep,
    out: FledgeValue,
    out_keep: Keep,
    err: Option<String>,
}

thread_local! {
    /// the coroutine that runs on this thread
    static NOW: Cell<*mut Co> = const { Cell::new(std::ptr::null_mut()) };
}

/// A copy of `v` whose text lives in `keep`.
fn kept(v: &FledgeValue, keep: &mut Keep) -> FledgeValue {
    let mut v = *v;
    if matches!(v.kind, FLEDGE_STR | FLEDGE_ERROR) && !v.s.is_null() {
        let b: Vec<u8> = if v.len >= 0 { unsafe { std::slice::from_raw_parts(v.s as *const u8, v.len as usize) }.to_vec() } else { unsafe { std::ffi::CStr::from_ptr(v.s) }.to_bytes().to_vec() };
        v.len = b.len() as i64;
        v.s = keep.text(&b) as *const c_char;
    }
    v
}

extern "C" fn body(arg: *mut c_void) {
    let co = unsafe { &mut *(arg as *mut Co) };
    let p = unsafe { &*co.p };
    let sig = p.shape().sigs[co.f].clone().unwrap();
    interp::limit_memory(p.memory.load(Relaxed).min(i64::MAX as u64) as i64);
    let mut vals = vec![];
    for (k, (a, t)) in co.args.iter().zip(&sig.params).enumerate() {
        match embed::to_fledge(a, t) {
            Ok(v) => vals.push(v),
            Err(why) => {
                co.err = Some(embed::error("FDG0006", &format!("value {} {why}", k + 1)));
                return;
            }
        }
    }
    let r = embed::run(p, co.f, &vals, &sig.ret, true);
    co.out_keep.clear();
    match r {
        Ok(v) => co.out = embed::from_fledge(v, &sig.ret, &mut co.out_keep, true),
        Err(e) => co.err = Some(format!("{{\"ok\":false,\"runtime_error\":{}}}", embed::no_line(&e))),
    }
    interp::limit_memory(0);
}

/// A coroutine that will call function `name` of `p` with `n` values; it starts at the first fledge_co_resume.
/// Texts are copied; structs and arrays of the host must live as long as the coroutine. Null and the error in
/// `*error` when there is no such function or the values do not fit.
#[no_mangle]
pub extern "C" fn fledge_co_new(p: *mut Program, name: *const c_char, args: *const FledgeValue, n: i32, error_out: *mut *mut c_char) -> *mut Co {
    let Some(pr) = (unsafe { p.as_ref() }) else {
        embed::give(error_out, embed::error("FDG0000", "no program"));
        return std::ptr::null_mut();
    };
    let shape = pr.shape();
    let (f, _, args) = match embed::prepare_call(&shape, name, args, n) {
        Ok(x) => x,
        Err(e) => {
            embed::give(error_out, e);
            return std::ptr::null_mut();
        }
    };
    let mut co = Box::new(Co {
        files_from: None,
        p,
        f,
        args: vec![],
        own: vec![],
        raw: std::ptr::null_mut(),
        state: State::New,
        depth: 1,
        comparing: Default::default(),
        cancel: false,
        inbox: FledgeValue::none(),
        in_keep: Keep::default(),
        out: FledgeValue::none(),
        out_keep: Keep::default(),
        err: None,
    });
    for a in args {
        let mut a = *a;
        if a.kind == FLEDGE_STR && !a.s.is_null() {
            let b: Vec<u8> = if a.len >= 0 { unsafe { std::slice::from_raw_parts(a.s as *const u8, a.len as usize) }.to_vec() } else { unsafe { std::ffi::CStr::from_ptr(a.s) }.to_bytes().to_vec() };
            a.len = b.len() as i64;
            co.own.push(b);
            a.s = co.own.last().unwrap().as_ptr() as *const c_char;
        }
        co.args.push(a);
    }
    let stack = pr.room.load(Relaxed) as i64 + (256 << 10);
    let at = &mut *co as *mut Co as *mut c_void;
    co.raw = unsafe { tn_co_new(body, at, stack) };
    if co.raw.is_null() {
        embed::give(error_out, embed::error("FDG0000", "no memory for the stack of a coroutine"));
        return std::ptr::null_mut();
    }
    Box::into_raw(co)
}

/// Run `co` until it yields or ends. `in_` is what fledge_yield gives inside (none at the first resume). Gives 2
/// when it yielded, with the value of fledge_yield in `*result`; 0 when it ended, with the value of the function;
/// 101 for a runtime error (JSON in `*error`); 1 when it has ended before or runs already.
#[no_mangle]
pub extern "C" fn fledge_co_resume(co: *mut Co, in_: FledgeValue, result: *mut FledgeValue, error_out: *mut *mut c_char) -> i32 {
    let Some(c) = (unsafe { co.as_mut() }) else {
        embed::give(error_out, embed::error("FDG0000", "no coroutine"));
        return 1;
    };
    if matches!(c.state, State::Done | State::Running) {
        embed::give(error_out, embed::error("FDG0000", if c.state == State::Done { "the coroutine has ended" } else { "the coroutine runs already" }));
        return 1;
    }
    let p = unsafe { &*c.p };
    c.in_keep.clear();
    c.inbox = kept(&in_, &mut c.in_keep);
    if c.state == State::New {
        c.files_from = p.shape().latest;
    }
    let version = c.files_from.clone();
    let e = embed::enter(p, version.as_deref().unwrap_or(&p.first));
    let (depth, now) = (DEPTH.get(), NOW.get());
    DEPTH.set(c.depth);
    NOW.set(co);
    c.state = State::Running;
    c.comparing.swap();
    let done = unsafe { tn_co_resume(c.raw) } != 0;
    c.comparing.swap();
    c.depth = DEPTH.get();
    DEPTH.set(depth);
    NOW.set(now);
    embed::leave(e);
    if !done {
        c.state = State::Suspended;
        if !result.is_null() {
            unsafe { *result = c.out };
        }
        return 2;
    }
    c.state = State::Done;
    c.files_from = None;
    if let Some(err) = c.err.take() {
        let code = if err.contains("\"errors\"") { 1 } else { 101 };
        embed::give(error_out, err);
        return code;
    }
    if !result.is_null() {
        unsafe { *result = c.out };
    }
    0
}

pub(crate) fn inside() -> bool {
    !NOW.get().is_null()
}

/// Inside a host function that a coroutine called: stop the coroutine; fledge_co_resume gives `v` to the host.
/// Gives the value of the next fledge_co_resume. Outside a coroutine it gives an error value at once.
#[no_mangle]
pub extern "C" fn fledge_yield(v: FledgeValue) -> FledgeValue {
    let co = NOW.get();
    let Some(c) = (unsafe { co.as_mut() }) else {
        return FledgeValue { kind: FLEDGE_ERROR, s: c"fledge_yield outside a coroutine".as_ptr(), len: -1, ..FledgeValue::none() };
    };
    // A nested call can catch cancellation. Its host must not suspend the
    // outer call again while fledge_co_free is unwinding the stack.
    if c.cancel {
        interp::unhandled(b"the coroutine was freed while it waited");
    }
    if unsafe { tn_co_pools(c.raw) } != 0 {
        interp::unhandled(b"a coroutine cannot wait while a loop or function around it holds Objective-C objects");
    }
    c.out_keep.clear();
    c.out = kept(&v, &mut c.out_keep);
    unsafe { tn_co_yield(c.raw) };
    if c.cancel {
        interp::unhandled(b"the coroutine was freed while it waited");
    }
    c.inbox
}

/// 0: not started, 1: waits in fledge_yield, 2: runs, 3: has ended.
#[no_mangle]
pub extern "C" fn fledge_co_status(co: *mut Co) -> i32 {
    match unsafe { co.as_ref() }.map(|c| c.state) {
        Some(State::New) => 0,
        Some(State::Suspended) => 1,
        Some(State::Running) => 2,
        _ => 3,
    }
}

/// Free `co`. One that waits in fledge_yield ends first: fledge_yield stops it with a runtime error, which skips
/// the rest of the host function that called it.
#[no_mangle]
pub extern "C" fn fledge_co_free(co: *mut Co) {
    let Some(c) = (unsafe { co.as_mut() }) else { return };
    if c.state == State::Running {
        return;
    }
    if c.state == State::Suspended {
        c.cancel = true;
        let mut r = FledgeValue::none();
        let mut e: *mut c_char = std::ptr::null_mut();
        fledge_co_resume(co, FledgeValue { kind: FLEDGE_NONE, ..FledgeValue::none() }, &mut r, &mut e);
        embed::fledge_free_error(e);
    }
    unsafe { tn_co_free(c.raw) };
    drop(unsafe { Box::from_raw(co) });
}
