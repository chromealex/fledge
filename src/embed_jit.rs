//! Machine code for embedded programs (fledge_context_jit): the program goes through the Cranelift backend of
//! `fledge run` (clif.rs) into memory. Each function the host may call gets an entry that takes its values as 64-bit
//! words; each host function that takes fledge_values becomes a small function that passes its values as words to
//! `fledge_jit_host`, which runs the same code as in the interpreter (embed.rs). C functions of the host
//! (fledge_extern) are called directly. Runtime errors come back through tn_catch as in the interpreter; the
//! illegal instructions of failed checks are turned into errors by a handler that leaves other ones to the host.
//! Limits of steps and time and fledge_interrupt need the interpreter: machine code does not count steps.
use crate::ast::{Prog, B};
use crate::embed::{error, of_raw, raw, Native, Sh, Sig, Stop};
use std::sync::atomic::Ordering::Relaxed;
use crate::interp::{Deny, V};
use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, Linkage, Module};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_char;

/// Whether this build can make machine code for embedded programs.
pub const AVAILABLE: bool = cfg!(any(target_arch = "x86_64", target_arch = "aarch64"));

#[allow(clashing_extern_declarations)]
extern "C" {
    fn tn_init_embedded();
    fn tn_embed_traps();
    fn tn_embed_set_traps(t: *const u8) -> *const u8;
    fn tn_embed_keep_traps();
    fn tn_embed_kept(t: *const u8) -> i32;
    fn tn_catch(f: extern "C" fn()) -> *const c_char;
    fn tn_panic(code: i64, line: i64, a: i64, b: i64) -> !;
    fn tn_conc(op: i64, a: i64, b: i64, c: i64, d: i64) -> i64;
}

/// Functions that stop the call: k of caps.rs, NO_PROCESS or NO_THREADS. Machine code calls them in place of
/// what the program may not use; they take whatever it passes and never return.
macro_rules! denied {
    ($($k:literal),*) => { [$({ extern "C" fn d() { unsafe { tn_panic(27, 0, $k, 0) } } d as extern "C" fn() }),*] };
}
const DENIED: [extern "C" fn(); 2] = denied!(0, 1);
/// tn_conc for embedded programs: only the copy of a handler for http.start and the like, which starts no thread
extern "C" fn conc(op: i64, a: i64, b: i64, c: i64, d: i64) -> i64 {
    unsafe {
        match op as i128 == crate::ast::op::HAND {
            true => {
                // not in a handler that gives another one away: its program is kept already, and `tn_traps` is not its table
                if crate::embed::DEPTH.get() > 0 || crate::embed_co::inside() {
                    tn_embed_keep_traps();
                }
                tn_conc(op, a, b, c, d)
            }
            false => tn_panic(27, 0, crate::caps::NO_THREADS, 0),
        }
    }
}
extern "C" {
    static fdg_random_s: u64;
    static fdg_random_on: i32;
    static tn_call_line: i64;
}

pub struct Jit {
    _code: Code,
    /// per function: the address of its entry, or 0
    entries: Vec<usize>,
    /// the table of traps, for tn_set_traps
    traps: *const u8,
}
// The code is made once and only read after.
unsafe impl Send for Jit {}
unsafe impl Sync for Jit {}

/// Cranelift never frees finished code by itself: a host that compiles a script again after each edit would keep it all.
struct Code(Option<JITModule>);
impl Drop for Code {
    fn drop(&mut self) {
        if let Some(m) = self.0.take() {
            unsafe { m.free_memory() };
        }
    }
}

const I: Type = types::I64;

/// `v` of Cranelift type `t` as a 64-bit word (what `of_raw` reads).
fn word(b: &mut FunctionBuilder, v: Value, t: Type) -> Value {
    match t {
        types::I8 | types::I16 => b.ins().uextend(I, v),
        types::I32 => b.ins().sextend(I, v),
        types::F64 => b.ins().bitcast(I, MemFlagsData::new(), v),
        types::F32 => {
            let x = b.ins().bitcast(types::I32, MemFlagsData::new(), v);
            b.ins().uextend(I, x)
        }
        _ => v,
    }
}
/// A word as a value of Cranelift type `t`.
fn unword(b: &mut FunctionBuilder, v: Value, t: Type) -> Value {
    match t {
        types::I8 | types::I16 | types::I32 => b.ins().ireduce(t, v),
        types::F64 => b.ins().bitcast(t, MemFlagsData::new(), v),
        types::F32 => {
            let x = b.ins().ireduce(types::I32, v);
            b.ins().bitcast(t, MemFlagsData::new(), x)
        }
        _ => v,
    }
}

impl Jit {
    /// Machine code for `prog`. `natives`: the host functions that take fledge_values, by function.
    /// `deny`: what the program may not call; those C functions and runtime functions become ones that stop the
    /// call with FDG1027, as in the interpreter.
    pub(crate) fn new(prog: &Prog, natives: &[(usize, Box<Native>)], sigs: &[Option<Sig>], names: &HashMap<String, usize>, deny: &Deny, stop: usize) -> Result<Jit, String> {
        // `stop`: the address of the program's Stop, which loops check
        if !AVAILABLE {
            return Err(error("FDG0000", "this system cannot make machine code for embedded programs"));
        }
        let mut b = JITBuilder::with_isa(crate::jit::isa(false, true), default_libcall_names());
        for (n, f) in crate::jit::SYMS.iter().chain(crate::stdlib::STD_SYMS).chain(crate::jit::WIDE_SYMS) {
            b.symbol(*n, *f as *const u8);
        }
        b.symbol("fdg_random_s", std::ptr::addr_of!(fdg_random_s) as *const u8);
        b.symbol("fdg_random_on", std::ptr::addr_of!(fdg_random_on) as *const u8);
        b.symbol("tn_call_line", std::ptr::addr_of!(tn_call_line) as *const u8);
        b.symbol("fledge_jit_host", fledge_jit_host as *const u8);
        for (&i, &cap) in &deny.funcs {
            if let Some(x) = &prog.funcs[i].ext {
                b.symbol(&x.sym, DENIED[cap as usize] as *const u8);
            }
        }
        for (bi, cap) in &deny.builtins {
            let sym = match bi {
                B::ReadInput => "tn_read_input",
                B::Args => "tn_args",
                B::Conc => {
                    b.symbol("tn_conc", conc as *const u8);
                    continue;
                }
                _ => continue,
            };
            b.symbol(sym, DENIED[*cap as usize] as *const u8);
        }
        // C functions of the host (fledge_extern), of `link` and of the system
        b.symbol_lookup_fn(Box::new(crate::native::lookup));
        let mut code = Code(Some(JITModule::new(b)));
        let m = code.0.as_mut().unwrap();
        let outside: Vec<usize> = natives.iter().map(|n| n.0).collect();
        let c = crate::clif::compile(m, prog, false, None, &outside, (stop, fledge_jit_stopped as *const () as usize));
        let mut ctx = m.make_context();
        let mut fbc = FunctionBuilderContext::new();
        let fc = m.isa().frontend_config();
        // host functions
        let mut hs = m.make_signature();
        hs.params.extend([AbiParam::new(I), AbiParam::new(I)]);
        hs.returns.push(AbiParam::new(I));
        let host = m.declare_function("fledge_jit_host", Linkage::Import, &hs).map_err(|e| error("FDG0000", &e.to_string()))?;
        for (i, n) in natives {
            let s = crate::clif::sig(m.isa(), prog, &prog.funcs[*i]);
            if s.params.len() != n.sig.params.len() {
                return Err(error("FDG0006", &format!("host function `{}` cannot be machine code", prog.funcs[*i].name)));
            }
            ctx.func.signature = s.clone();
            {
                let mut b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
                let blk = b.create_block();
                b.append_block_params_for_function_params(blk);
                b.switch_to_block(blk);
                b.seal_block(blk);
                let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8 * n.sig.params.len().max(1) as u32, 3));
                let ps: Vec<Value> = b.block_params(blk).to_vec();
                for (j, v) in ps.into_iter().enumerate() {
                    let w = word(&mut b, v, s.params[j].value_type);
                    b.ins().stack_store(I, w, slot, 8 * j as i32);
                }
                let at = b.ins().stack_addr(I, slot, 0);
                let me = b.ins().iconst(I, &**n as *const Native as i64);
                let f = m.declare_func_in_func(host, b.func);
                let call = b.ins().call(f, &[me, at]);
                let r = b.inst_results(call)[0];
                match s.returns.first() {
                    Some(t) => {
                        let r = unword(&mut b, r, t.value_type);
                        b.ins().return_(&[r]);
                    }
                    None => {
                        b.ins().return_(&[]);
                    }
                }
                b.finalize(fc.clone());
            }
            m.define_function(c.ids[*i].unwrap(), &mut ctx).map_err(|e| error("FDG0000", &format!("{e:?}")))?;
            m.clear_context(&mut ctx);
        }
        // an entry for each function the host may call: fn(words *const u64, out *mut u64)
        let mut es = m.make_signature();
        es.params.extend([AbiParam::new(I), AbiParam::new(I)]);
        let mut made = vec![];
        for &i in names.values() {
            let (Some(sig), Some(id)) = (&sigs[i], c.ids[i]) else { continue };
            let s = crate::clif::sig(m.isa(), prog, &prog.funcs[i]);
            if s.params.len() != sig.params.len() || s.returns.len() > 1 {
                continue;
            }
            let e = m.declare_anonymous_function(&es).map_err(|e| error("FDG0000", &e.to_string()))?;
            ctx.func.signature = es.clone();
            {
                let mut b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
                let blk = b.create_block();
                b.append_block_params_for_function_params(blk);
                b.switch_to_block(blk);
                b.seal_block(blk);
                let (args, out) = (b.block_params(blk)[0], b.block_params(blk)[1]);
                let mut vs = vec![];
                for (j, p) in s.params.iter().enumerate() {
                    let w = b.ins().load(I, MemFlagsData::trusted(), args, 8 * j as i32);
                    vs.push(unword(&mut b, w, p.value_type));
                }
                let f = m.declare_func_in_func(id, b.func);
                let call = b.ins().call(f, &vs);
                if let Some(t) = s.returns.first() {
                    let r = b.inst_results(call)[0];
                    let w = word(&mut b, r, t.value_type);
                    b.ins().store(MemFlagsData::trusted(), w, out, 0);
                }
                b.ins().return_(&[]);
                b.finalize(fc.clone());
            }
            m.define_function(e, &mut ctx).map_err(|e| error("FDG0000", &format!("{e:?}")))?;
            m.clear_context(&mut ctx);
            made.push((i, e));
        }
        m.finalize_definitions().map_err(|e| error("FDG0000", &e.to_string()))?;
        let mut entries = vec![0; prog.funcs.len()];
        for (i, e) in made {
            entries[i] = m.get_finalized_function(e) as usize;
        }
        let traps = m.get_finalized_data(c.traps).0;
        Ok(Jit { _code: code, entries, traps })
    }

    /// Whether a call has started a server: its threads run this code also after fledge_free.
    pub(crate) fn kept(&self) -> bool {
        unsafe { tn_embed_kept(self.traps) != 0 }
    }

    /// Call function `i` with `vals` (of shapes `params`) inside a call (embed::enter).
    pub(crate) fn call(&self, i: usize, vals: &[V], params: &[Sh], ret: &Sh) -> Result<V, String> {
        let entry = self.entries[i];
        if entry == 0 {
            return Err("{\"code\":\"FDG0006\",\"message\":\"this function has no machine code entry\"}".into());
        }
        let mut small = [0u64; 8];
        let big: Vec<u64>;
        let words: &[u64] = if vals.len() <= small.len() {
            for (k, (v, t)) in vals.iter().zip(params).enumerate() {
                small[k] = raw(*v, t);
            }
            &small[..vals.len()]
        } else {
            big = vals.iter().zip(params).map(|(v, t)| raw(*v, t)).collect();
            &big
        };
        let mut out = 0u64;
        unsafe {
            tn_init_embedded();
            tn_embed_traps();
        }
        let old = unsafe { tn_embed_set_traps(self.traps) };
        let before = JCALL.replace((entry, words.as_ptr(), &mut out));
        let e = unsafe { tn_catch(jit_one) };
        after_call(before);
        unsafe { tn_embed_set_traps(old) };
        if e.is_null() {
            Ok(of_raw(out, ret))
        } else {
            Err(unsafe { std::ffi::CStr::from_ptr(e) }.to_string_lossy().into_owned())
        }
    }
}

thread_local! {
    /// the entry, the words and the place for the result of the call that starts
    static JCALL: Cell<(usize, *const u64, *mut u64)> = const { Cell::new((0, std::ptr::null(), std::ptr::null_mut())) };
}
#[inline(never)] // as `after_call` in interp.rs
fn after_call(before: (usize, *const u64, *mut u64)) {
    JCALL.set(before);
}
extern "C" fn jit_one() {
    let (f, a, o) = JCALL.get();
    let f: extern "C" fn(*const u64, *mut u64) = unsafe { std::mem::transmute(f) };
    f(a, o)
}

/// Machine code calls host function `n` with its values as words at `words`.
extern "C" fn fledge_jit_host(n: *const Native, words: *const u64) -> u64 {
    let n = unsafe { &*n };
    // on the stack: a runtime error in the host function jumps over this frame
    let mut vals = [0 as V; 16];
    let k = n.sig.params.len();
    if k > vals.len() {
        crate::interp::unhandled(b"a host function takes at most 16 values in machine code");
    }
    for (j, t) in n.sig.params.iter().enumerate() {
        vals[j] = of_raw(unsafe { *words.add(j) }, t);
    }
    raw((n.body)(&vals[..k]), &n.sig.ret)
}

/// Loops of machine code call this when the host interrupted the call or its time is up.
extern "C" fn fledge_jit_stopped(s: *const Stop, line: i64) {
    let s = unsafe { &*s };
    if s.stop.load(Relaxed) {
        unsafe { tn_panic(26, line, 0, 0) }
    }
    unsafe { tn_panic(25, line, s.micros.load(Relaxed) as i64, 0) }
}

/// Calls of machine code with a time limit: when each must end, its flags, and a number to take it off again.
struct Watch {
    list: Vec<(std::time::Instant, usize, u64)>,
    next: u64,
    started: bool,
}
static WATCH: std::sync::Mutex<Watch> = std::sync::Mutex::new(Watch { list: vec![], next: 0, started: false });
static WAKE: std::sync::Condvar = std::sync::Condvar::new();

/// Set `s.late` in `micros` microseconds, unless `unwatch` comes first. One thread watches all calls.
pub(crate) fn watch(micros: u64, s: &Stop) -> u64 {
    let mut w = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if !w.started {
        w.started = true;
        std::thread::spawn(watchdog);
    }
    w.next += 1;
    let id = w.next;
    w.list.push((std::time::Instant::now() + std::time::Duration::from_micros(micros), s as *const Stop as usize, id));
    WAKE.notify_one();
    id
}
pub(crate) fn unwatch(id: u64) {
    WATCH.lock().unwrap_or_else(|e| e.into_inner()).list.retain(|x| x.2 != id);
}
fn watchdog() {
    let mut w = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let now = std::time::Instant::now();
        // the Stop of a watched call lives while the call runs, and the call takes itself off before it ends
        w.list.retain(|&(end, s, _)| {
            if end <= now {
                unsafe { &*(s as *const Stop) }.late.store(true, Relaxed);
            }
            end > now
        });
        w = match w.list.iter().map(|x| x.0).min() {
            Some(end) => WAKE.wait_timeout(w, end - now).unwrap_or_else(|e| e.into_inner()).0,
            None => WAKE.wait(w).unwrap_or_else(|e| e.into_inner()),
        };
    }
}
