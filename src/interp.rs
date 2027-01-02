//! Interpreter for `--interpret`: runs a checked program without making machine code, for systems where a JIT
//! may not run. Most functions become bytecode (vm.rs, run by vm.c). The rest, and what bytecode leaves out,
//! becomes Rust closures here: each expression and statement once, before the program starts.
//! Data is laid out in memory as in compiled code, and the built-in functions are those of the runtime in
//! runtime.c, so results, texts of numbers and errors are the same as with `fledge run`.
use crate::ast::*;
use crate::cgen::{fold_op, key_str, text_type};
use crate::fast::{appended, chain, growing, only_reads, scalar, Facts};
#[path = "vm.rs"]
mod vm;
use std::cell::{Cell, UnsafeCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::ffi::{c_char, CString};

/// Every value: an int, long, u64 or bool as a number of its type, a float by its bits, data by its address.
pub type V = i128;
type P = *mut u8;
type E = Box<dyn Fn(&mut M) -> V>;
type S = Box<dyn Fn(&mut M) -> Flow>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Flow {
    Next,
    Break,
    Continue,
    Return,
}

#[allow(improper_ctypes, clashing_extern_declarations)]
extern "C" {
    fn tn_cstr_at(s: P, b: *mut u8, k: i64) -> P;
    fn tn_str_bytes(a: P) -> P;
    fn tn_from_cstr(p: P) -> P;
    fn tn_panic(code: i64, line: i64, a: i64, b: i64) -> !;
    fn tn_tr_enter(f: i64) -> i64;
    fn tn_tr_set(n: i64);
    fn tn_tr_line(line: i64);
    fn tn_assert_cmp(line: i64, l: P, r: P) -> !;
    fn tn_alloc(n: i64) -> P;
    fn tn_concat(a: P, b: P) -> P;
    fn tn_concat_n(v: *const P, n: i64) -> P;
    fn tn_append(s: P, own: i64, x: P) -> P;
    fn tn_streq(a: P, b: P) -> i64;
    fn tn_slice(s: P, a: i64, b: i64, line: i64) -> P;
    fn tn_chr(c: i64, line: i64) -> P;
    fn tn_hash64(k: i64, s: i64) -> i64;
    fn tn_str_int(x: i64) -> P;
    fn tn_str_u64(x: u64) -> P;
    fn tn_str_float(x: f64) -> P;
    fn tn_str_f32(x: f32) -> P;
    fn tn_print_f32(x: f32);
    fn tn_parse_f32(s: P, line: i64) -> f32;
    fn tn_i128_f32(x: i128) -> f32;
    fn tn_u128_f32(x: u128) -> f32;
    fn tn_str_bool(x: i64) -> P;
    fn tn_name(names: P, i: i64) -> P;
    fn tn_print(s: P);
    fn tn_print_int(x: i64);
    fn tn_print_u64(x: u64);
    fn tn_print_float(x: f64);
    fn tn_print_bool(x: i64);
    fn tn_arr_new(n: i64, size: i64, line: i64) -> P;
    fn tn_arr_fill(n: i64, x: *const u8, size: i64, line: i64) -> P;
    fn tn_grow(a: P, size: i64);
    fn tn_args() -> P;
    fn tn_globals(size: i64) -> P;
    fn tn_read_input(line: i64) -> P;
    fn tn_read_file(p: P, line: i64) -> P;
    fn tn_write_file(p: P, t: P, line: i64);
    fn tn_file_exists(p: P, line: i64) -> i64;
    fn tn_snap(name: P, text: P, at: P, line: i64);
    fn tn_exit(code: i64, line: i64);
    fn tn_conc(op: i64, a: i64, b: i64, c: i64, d: i64) -> i64;
    fn tn_set_conc_hook(f: extern "C" fn(*mut u8, i64, i64, i64, i64), stack: i64);
    fn tn_unhandled(m: P, line: i64);
    fn tn_contract(m: P, line: i64, at: i64);
    fn tn_call_at(line: i64);
    fn tn_call_take() -> i64;
    fn tn_parse_int(s: P, t: i64, line: i64) -> i64;
    fn tn_parse_float(s: P, line: i64) -> f64;
    fn tn_is_int(s: P, t: i64) -> i64;
    fn tn_is_float(s: P, line: i64) -> i64;
    fn tn_strcmp(a: P, b: P) -> i64;
    fn tn_find(s: P, x: P) -> i64;
    fn tn_split(s: P, sep: P, line: i64) -> P;
    fn tn_join(a: P, sep: P) -> P;
    fn tn_sort(a: P, kind: i64);
    fn tn_sort_by(a: P, f: extern "C" fn(i64, i64) -> u8, size: i64);
    fn tn_map_new(n: i64) -> P;
    fn tn_map_find(m: P, k: i64, s: i64) -> P;
    fn tn_map_at(m: P, k: i64, s: i64, line: i64) -> P;
    fn tn_map_put(m: P, k: i64, s: i64) -> P;
    fn tn_map_put_made(m: P, k: i64, mark: P) -> P;
    fn tn_map_del(m: P, k: i64, s: i64);
    fn tn_map_keys(m: P, kind: i64, line: i64) -> P;
    fn tn_div_i128(a: i128, b: i128, op: i64, line: i64) -> i128;
    fn tn_div_u128(a: u128, b: u128, op: i64, line: i64) -> u128;
    fn tn_i128_f(x: i128) -> f64;
    fn tn_u128_f(x: u128) -> f64;
    fn tn_str_i128(x: i128) -> P;
    fn tn_str_u128(x: u128) -> P;
    fn tn_no_fit(x: u128, neg: i64, kind: i64, line: i64) -> !;
    fn tn_parse_i128(s: P, line: i64) -> i128;
    fn tn_parse_u128(s: P, line: i64) -> u128;
    fn tn_box(x: i128) -> P;
    fn tn_fold_i128(a: P, op: i64, line: i64) -> i128;
    fn tn_fold_u128(a: P, op: i64, line: i64) -> u128;
    fn tn_index_i128(a: P, x: i128) -> i64;
    fn tn_fold(a: P, op: i64, kind: i64, line: i64) -> i64;
    fn tn_range(a: i64, b: i64, line: i64) -> P;
    fn tn_reverse(a: P, size: i64);
    fn tn_unique(a: P, kind: i64, line: i64) -> P;
    fn tn_index(a: P, x: i64, kind: i64) -> i64;
    fn tn_arr_slice(a: P, i: i64, j: i64, size: i64, kind: i64, line: i64) -> P;
    fn tn_insert(a: P, i: i64, size: i64, line: i64) -> P;
    fn tn_remove_at(a: P, i: i64, size: i64);
    fn tn_replace(s: P, from: P, to: P, line: i64) -> P;
    fn tn_strip(s: P) -> P;
    fn tn_case(s: P, up: i64) -> P;
    fn tn_starts(s: P, p: P) -> i64;
    fn tn_ends(s: P, p: P) -> i64;
    fn tn_arr_copy(a: P, size: i64, line: i64) -> P;
    fn tn_map_copy(m: P, s: i64) -> P;
    fn tn_map_nth_val(m: P, i: i64) -> *mut P;
    fn tn_sort_keys(a: P, size: i64, keys: P, kind: i64);
    fn tn_mark() -> P;
    fn tn_side_enter_f(s: P);
    fn tn_side_round(s: P);
    fn tn_side_exit(s: P);
    fn tn_drop_in(s: P, old: P, shape: *const i32);
    fn tn_keep_new(text: P, s: P) -> P;
    fn tn_release(m: P);
    fn tn_del_in() -> i64;
    fn tn_del_out(i: i64);
    fn tn_del_round(i: i64);
    fn tn_del_close(i: i64);
    fn tn_del_new(s: P, off: i64, kind: i64) -> P;
    fn tn_del(p: P, off: i64, kind: i64, line: i64);
    fn tn_del_opt(p: P, off: i64, kind: i64, line: i64);
    fn tn_del_arr(a: P, size: i64, kind: i64, line: i64);
    fn tn_del_map(m: P, bx: i64, kind: i64, line: i64);
    fn tn_del_alive(x: P, map: i64, line: i64);
    fn tn_del_arr_new(s: P, n: i64, size: i64, kind: i64, line: i64) -> P;
    fn tn_del_arr_fill(n: i64, x: *const u8, size: i64, kind: i64, line: i64) -> P;
    fn tn_del_map_new(s: P, n: i64, kind: i64) -> P;
    fn tn_some(s: P, p: P, off: i64) -> P;
    fn tn_objc_pool();
    fn tn_objc_loop() -> P;
    fn tn_objc_round(rec: P, n: *mut i64);
    fn tn_sorter_new(a: P, size: i64) -> P;
    fn tn_sorter_next(q: P, yes: i64) -> i64;
    fn tn_init();
    fn tn_finish() -> i32;
    fn tn_set_args(argc: i32, argv: *const *const c_char);
    fn tn_try(f: extern "C" fn()) -> *const c_char;
    fn tn_init_embedded();
    fn tn_catch(f: extern "C" fn()) -> *const c_char;
    fn tn_limit_memory(max: i64);
}

/// Runtime error `code` (that of tn_panic) at `line`.
#[cold]
#[inline(never)]
fn fail(code: i64, line: i64, a: i64, b: i64) -> ! {
    unsafe { tn_panic(code, line, a, b) }
}
const OVERFLOW: i64 = 217;

/// How deep calls may go. The interpreter needs more stack per call than machine code, so it runs on a thread
/// with a stack of `STACK` bytes and stops at this depth, with the error that machine code gives.
const DEPTH: usize = 200_000;
/// wasm32 (the playground): the 8 MB of stack that tools/play/build.sh links.
const STACK: usize = if cfg!(target_family = "wasm") { 8 << 20 } else { 1 << 30 };

fn fl(v: V) -> f64 {
    f64::from_bits(v as u64)
}
fn fv(x: f64) -> V {
    x.to_bits() as V
}
fn ptr(v: V) -> P {
    v as usize as P
}
/// A value of type `t` in its usual form, after an operation that may have left other bits.
fn norm(t: &Ty, v: V) -> V {
    match t {
        Ty::Int => v as i32 as V,
        Ty::Long => v as i64 as V,
        Ty::U64 => v as u64 as V,
        _ => v,
    }
}
/// A value as the runtime takes values of any type.
fn bits(v: V) -> i64 {
    v as i64
}

/// Read what is stored as a `t`; gives a `t.val()`.
#[inline]
unsafe fn get(t: &Ty, p: *const u8) -> V {
    use std::ptr::read_unaligned as r;
    match t {
        Ty::I8 => r(p as *const i8) as V,
        Ty::U8 | Ty::Bool | Ty::Enum(_, 1) => r(p) as V,
        Ty::I16 => r(p as *const i16) as V,
        Ty::U16 | Ty::Enum(_, 2) => r(p as *const u16) as V,
        Ty::Int | Ty::Enum(_, 4) => r(p as *const i32) as V,
        Ty::U32 => r(p as *const u32) as V,
        Ty::F32 => fv(r(p as *const f32) as f64),
        Ty::Long => r(p as *const i64) as V,
        Ty::I128 | Ty::U128 => r(p as *const i128),
        t if t.is_pointer() && cfg!(target_pointer_width = "32") => r(p as *const u32) as V, // wasm32 (the playground)
        _ => r(p as *const u64) as V,
    }
}
/// Store a `t.val()` as a `t`.
#[inline]
unsafe fn set(t: &Ty, p: *mut u8, v: V) {
    use std::ptr::write_unaligned as w;
    match t {
        Ty::I8 | Ty::U8 | Ty::Bool | Ty::Enum(_, 1) => w(p, v as u8),
        Ty::I16 | Ty::U16 | Ty::Enum(_, 2) => w(p as *mut u16, v as u16),
        Ty::Int | Ty::U32 | Ty::Enum(_, 4) => w(p as *mut u32, v as u32),
        Ty::F32 => w(p as *mut f32, fl(v) as f32),
        Ty::I128 | Ty::U128 => w(p as *mut i128, v),
        t if t.is_pointer() && cfg!(target_pointer_width = "32") => w(p as *mut u32, v as u32),
        _ => w(p as *mut u64, v as u64),
    }
}
#[inline]
unsafe fn len(x: V) -> i64 {
    *(ptr(x) as *const i32) as i64
}
#[inline]
unsafe fn data(x: V) -> P {
    *(ptr(x).add(8) as *const P)
}
/// How to copy a value struct (values::copies): its size, and where its fields that are value structs or vectors
/// are, which the copy holds copies of. None for other types.
pub(crate) struct Plan {
    size: i64,
    subs: Vec<(usize, Plan)>,
}
pub(crate) fn plan(p: &Prog, t: &Ty) -> Option<Plan> {
    let Ty::Struct(s) = t else { return None };
    let st = &p.structs[*s];
    if !st.by_value && !crate::values::is_vector(&st.name) {
        return None;
    }
    let subs = st.tys.iter().enumerate().filter_map(|(i, t)| Some((st.at.off[i] as usize, plan(p, t)?))).collect();
    Some(Plan { size: st.at.size.max(8), subs })
}
pub(crate) unsafe fn copy_plan(pl: &Plan, x: P) -> P {
    let y = tn_alloc(pl.size);
    std::ptr::copy_nonoverlapping(x as *const u8, y as *mut u8, pl.size as usize);
    for (off, sub) in &pl.subs {
        let at = (y as *mut u8).add(*off) as *mut P;
        if !(*at).is_null() {
            *at = copy_plan(sub, *at);
        }
    }
    y
}
unsafe fn push(x: V, t: &Ty, v: V) {
    let a = ptr(x) as *mut i32;
    let size = t.size();
    if *a == *a.add(1) {
        tn_grow(ptr(x), size);
    }
    let n = *a;
    set(t, data(x).add(n as usize * size as usize), v);
    *a = n + 1;
}
/// The low bits of `v` as a `t`
fn low_bits(t: &Ty, v: V) -> V {
    match t {
        Ty::I8 => v as i8 as V,
        Ty::U8 => v as u8 as V,
        Ty::I16 => v as i16 as V,
        Ty::U16 => v as u16 as V,
        Ty::Int => v as i32 as V,
        Ty::U32 => v as u32 as V,
        Ty::U64 => v as u64 as V,
        _ => v as i64 as V,
    }
}
/// B::Checked on values of type `from`, with a `to` as result.
fn checked(op: i128, from: &Ty, to: &Ty, a: V, b: V, line: i64) -> V {
    let fits = |v: V| match to {
        Ty::Long => v == v as i64 as V,
        Ty::U64 => v == v as u64 as V,
        _ => true,
    };
    if op == CK_CONV {
        let ok = match (from, to) {
            (Ty::U128, Ty::U64) => a as u128 <= u64::MAX as u128,
            (Ty::U128, _) => a >= 0,
            (_, Ty::U128) => a >= 0,
            _ => fits(a),
        };
        if !ok && from.is_128() {
            unsafe { tn_no_fit(a as u128, (*from == Ty::I128 && a < 0) as i64, to.kind(), line) };
        }
        if !ok {
            fail(if *from == Ty::U64 { 117 } else { 17 }, line, a as i64, to.kind());
        }
        return a;
    }
    let r = if *to == Ty::U128 {
        let (a, b) = (a as u128, b as u128);
        match op {
            CK_ADD => a.checked_add(b),
            CK_SUB => a.checked_sub(b),
            _ => a.checked_mul(b),
        }
        .map(|v| v as V)
    } else {
        match op {
            CK_ADD => a.checked_add(b),
            CK_SUB => a.checked_sub(b),
            CK_MUL => a.checked_mul(b),
            _ => a.checked_abs(),
        }
        .filter(|v| fits(*v))
    };
    r.unwrap_or_else(|| fail(OVERFLOW, line, to.kind(), 0))
}
/// Stop when `v` does not fit in a `t`.
#[inline]
fn fit(t: &Ty, v: V, line: i64) {
    let r = t.rg();
    if !matches!(t, Ty::Float | Ty::F32) && r != ANY && (v < r.0 as V || v > r.1 as V) {
        fail(17, line, v as i64, t.kind());
    }
}
/// Read the value of a map entry. An i128 is behind a pointer there.
unsafe fn get_val(t: &Ty, p: P) -> V {
    if t.is_128() {
        get(t, *(p as *const P))
    } else {
        get(t, p)
    }
}
unsafe fn set_val(t: &Ty, p: P, v: V) {
    if t.is_128() {
        *(p as *mut P) = tn_box(v);
    } else {
        set(t, p, v)
    }
}
fn to_str(t: &Ty, v: V, names: P) -> P {
    unsafe {
        match t {
            Ty::Int | Ty::Long => tn_str_int(v as i64),
            Ty::U64 => tn_str_u64(v as u64),
            Ty::I128 => tn_str_i128(v),
            Ty::U128 => tn_str_u128(v as u128),
            Ty::Float => tn_str_float(fl(v)),
            Ty::F32 => tn_str_f32(fl(v) as f32),
            Ty::Bool => tn_str_bool(v as i64),
            Ty::Enum(..) => tn_name(names, v as i64),
            Ty::Arr(_) => tn_str_bytes(ptr(v)),
            _ => ptr(v),
        }
    }
}
fn cmp(op: Op, t: &Ty, a: V, b: V) -> bool {
    use std::cmp::Ordering;
    let o = match t {
        Ty::Str => {
            if matches!(op, Op::Eq | Op::Ne) {
                let same = unsafe { tn_streq(ptr(a), ptr(b)) } != 0;
                return same == (op == Op::Eq);
            }
            unsafe { tn_strcmp(ptr(a), ptr(b)) }.cmp(&0)
        }
        Ty::Float | Ty::F32 => {
            let (x, y) = (fl(a), fl(b));
            return match op {
                Op::Eq => x == y,
                Op::Ne => x != y,
                Op::Lt => x < y,
                Op::Le => x <= y,
                Op::Gt => x > y,
                _ => x >= y,
            };
        }
        Ty::U128 => (a as u128).cmp(&(b as u128)),
        _ => a.cmp(&b),
    };
    match op {
        Op::Eq => o == Ordering::Equal,
        Op::Ne => o != Ordering::Equal,
        Op::Lt => o == Ordering::Less,
        Op::Le => o != Ordering::Greater,
        Op::Gt => o == Ordering::Greater,
        _ => o != Ordering::Less,
    }
}

/// `a op b` for numbers of type `t` and `+` of texts.
fn arith(op: Op, t: &Ty, a: V, b: V, line: i64) -> V {
    match t {
        Ty::Str => return unsafe { tn_concat(ptr(a), ptr(b)) } as usize as V,
        Ty::Float => {
            let (x, y) = (fl(a), fl(b));
            return fv(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                _ => x / y,
            });
        }
        Ty::F32 => {
            let (x, y) = (fl(a) as f32, fl(b) as f32);
            return fv(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                _ => x / y,
            } as f64);
        }
        Ty::I128 | Ty::U128 if matches!(op, Op::Div | Op::Rem) => {
            let rem = (op == Op::Rem) as i64;
            return unsafe { if *t == Ty::I128 { tn_div_i128(a, b, rem, line) } else { tn_div_u128(a as u128, b as u128, rem, line) as V } };
        }
        _ => {}
    }
    if matches!(op, Op::Div | Op::Rem) {
        if b == 0 {
            fail(2, line, 0, 0);
        }
        if b == -1 && *t != Ty::U64 && a == t.rg().0 as V {
            fail(3, line, 0, 0);
        }
    }
    match t {
        Ty::Int => {
            let (x, y) = (a as i32, b as i32);
            let r = match op {
                Op::Add => x.checked_add(y),
                Op::Sub => x.checked_sub(y),
                Op::Mul => x.checked_mul(y),
                Op::Div => Some(x / y),
                Op::Rem => Some(x % y),
                Op::BitAnd => Some(x & y),
                Op::BitOr => Some(x | y),
                Op::BitXor => Some(x ^ y),
                Op::Shl => Some(x.wrapping_shl(b as u32)),
                _ => Some(x.wrapping_shr(b as u32)),
            };
            match r {
                Some(r) => r as V,
                None => fail(OVERFLOW, line, 0, 0),
            }
        }
        Ty::Long | Ty::Bool | Ty::Enum(..) => {
            let (x, y) = (a as i64, b as i64);
            (match op {
                Op::Add => x.wrapping_add(y),
                Op::Sub => x.wrapping_sub(y),
                Op::Mul => x.wrapping_mul(y),
                Op::Div => x / y,
                Op::Rem => x % y,
                Op::BitAnd => x & y,
                Op::BitOr => x | y,
                Op::BitXor => x ^ y,
                Op::Shl => x.wrapping_shl(b as u32),
                _ => x.wrapping_shr(b as u32),
            }) as V
        }
        Ty::U64 => {
            let (x, y) = (a as u64, b as u64);
            (match op {
                Op::Add => x.wrapping_add(y),
                Op::Sub => x.wrapping_sub(y),
                Op::Mul => x.wrapping_mul(y),
                Op::Div => x / y,
                Op::Rem => x % y,
                Op::BitAnd => x & y,
                Op::BitOr => x | y,
                Op::BitXor => x ^ y,
                Op::Shl => x.wrapping_shl(b as u32),
                _ => x.wrapping_shr(b as u32),
            }) as V
        }
        _ => {
            let (x, y) = (a, b);
            match op {
                Op::Add => x.wrapping_add(y),
                Op::Sub => x.wrapping_sub(y),
                Op::Mul => x.wrapping_mul(y),
                Op::BitAnd => x & y,
                Op::BitOr => x | y,
                Op::BitXor => x ^ y,
                Op::Shl => x.wrapping_shl(b as u32),
                _ if *t == Ty::U128 => (x as u128).wrapping_shr(b as u32) as V,
                _ => x.wrapping_shr(b as u32),
            }
        }
    }
}

/// A compiled function.
struct Fun {
    /// Bytecode and tree expressions both hold raw pointers into these blocks.
    _constants: Vec<Constant>,
    nlocals: usize,
    body: S,
    nparams: usize,
    /// the same in bytecode, for calls from bytecode
    code: Option<Box<vm::Code>>,
}

/// The state of a running program: the variables of all active calls.
pub struct M {
    stack: Vec<V>,
    /// the callers of the bytecode functions that run: of this thread, or of one call from outside (`Program::call`),
    /// which may be a coroutine that goes on on another thread
    calls: *mut vm::Calls,
    base: usize,
    ret: V,
    depth: usize,
    /// a `return`, `break` or `continue` in an arm of a `match` that gives a value
    pend: Flow,
    /// the code of each function; hot reload (src/hot.rs) replaces entries while the program runs
    funcs: *const AtomicPtr<Fun>,
    /// the bytecode of each function, or null
    codes: *const *const vm::CCode,
    /// address in the stack of the thread where the program started, and how many bytes below it calls may use
    sp: usize,
    room: usize,
    /// steps left before `refuel` is asked: each call and each loop round takes one (vm.c keeps it in a
    /// register while bytecode runs). Without limits it starts so high that it never runs out.
    pub(crate) fuel: i64,
    /// limits of the call, or null
    gauge: *mut Gauge,
}

/// Limits of one call of an embedded program (embed.rs). The call stops with a runtime error when one is reached.
/// Steps are counted exactly, so the same budget stops at the same place every time; time and `stop` are looked
/// at every `SLICE` steps.
pub struct Gauge {
    /// steps the call may take; u64::MAX: any number
    pub steps: u64,
    /// steps handed to `M::fuel` so far
    given: u64,
    /// when the call must have ended, and its time limit in microseconds for the message
    pub deadline: Option<(std::time::Instant, u64)>,
    /// set from another thread to stop the call
    pub stop: *const std::sync::atomic::AtomicBool,
    /// `M::fuel` when the call ended
    left: i64,
}
const SLICE: u64 = 10_000;
impl Gauge {
    pub fn new(steps: u64, micros: u64, stop: *const std::sync::atomic::AtomicBool) -> Gauge {
        let deadline = (micros > 0).then(|| (std::time::Instant::now() + std::time::Duration::from_micros(micros), micros));
        Gauge { steps: if steps == 0 { u64::MAX } else { steps }, given: 0, deadline, stop, left: 0 }
    }
    /// Steps the call took.
    pub fn used(&self) -> u64 {
        self.given - self.left.max(0) as u64
    }
}

impl M {
    fn blank() -> M {
        M { stack: vec![], calls: CALLS.with(|c| c.get()), base: 0, ret: 0, depth: 0, pend: Flow::Next, funcs: std::ptr::null(), codes: std::ptr::null(), sp: 0, room: 0, fuel: i64::MAX, gauge: std::ptr::null_mut() }
    }
    /// One step of a loop or a call.
    #[inline(always)]
    fn tick(&mut self, line: i64) {
        self.fuel -= 1;
        if self.fuel < 0 {
            self.refuel(line);
        }
    }
    /// The fuel ran out at `line` (0 if not known): give more, or stop the call at a limit.
    #[cold]
    #[inline(never)]
    pub(crate) fn refuel(&mut self, line: i64) {
        let Some(g) = (unsafe { self.gauge.as_mut() }) else {
            self.fuel = i64::MAX;
            return;
        };
        if !g.stop.is_null() && unsafe { &*g.stop }.load(std::sync::atomic::Ordering::Relaxed) {
            fail(26, line, 0, 0);
        }
        if let Some((end, micros)) = g.deadline {
            if std::time::Instant::now() >= end {
                fail(25, line, micros as i64, 0);
            }
        }
        if g.given >= g.steps {
            self.fuel = 0;
            fail(24, line, g.steps as i64, 0);
        }
        // this step takes one of those given now
        let n = SLICE.min(g.steps - g.given);
        g.given += n;
        self.fuel = n as i64 - 1;
    }
    #[inline]
    fn var(&self, id: usize) -> V {
        unsafe { *self.stack.get_unchecked(self.base + id) }
    }
    #[inline]
    fn put(&mut self, id: usize, v: V) {
        let b = self.base;
        unsafe { *self.stack.get_unchecked_mut(b + id) = v }
    }
    /// The code of function `f` now. It lives as long as the program.
    #[inline]
    fn fun<'x>(&self, f: usize) -> &'x Fun {
        unsafe { &*(*self.funcs.add(f)).load(Ordering::Acquire) }
    }
    fn call(&mut self, f: usize, args: &[V]) -> V {
        let base = self.stack.len();
        self.stack.extend_from_slice(args);
        self.enter(f, base)
    }
    /// Call `f` with the `nparams` values from `self.stack[from..]` (registers of bytecode).
    fn call_within(&mut self, f: usize, from: usize) -> V {
        let n = self.fun(f).nparams;
        let base = self.stack.len();
        self.stack.extend_from_within(from..from + n);
        self.enter(f, base)
    }
    /// Push values on the stack, above the variables, for `call_top`: values in a Vec of a closure would leak
    /// when a runtime error jumps over it.
    #[inline]
    fn push_all(&mut self, xs: &[E]) -> usize {
        let at = self.stack.len();
        for x in xs {
            let v = x(self);
            self.stack.push(v);
        }
        at
    }
    /// Call `f` with the values pushed from `at` on.
    fn call_top(&mut self, f: usize, at: usize) -> V {
        self.enter(f, at)
    }
    /// Run `f` with its parameters at `base` and up.
    fn enter(&mut self, f: usize, base: usize) -> V {
        let fun = self.fun(f);
        self.tick(0);
        self.depth += 1;
        let here = &f as *const usize as usize;
        // saturating: a first call may sit above the point `machine` measured from (fat LTO on Windows does that)
        if self.depth > DEPTH || self.sp.saturating_sub(here) > self.room {
            fail(9, 0, 0, 0); // stack overflow, as for machine code
        }
        self.stack.resize(base + fun.nlocals, 0);
        let old = std::mem::replace(&mut self.base, base);
        if crate::trace() {
            let d = unsafe { tn_tr_enter(f as i64) };
            (fun.body)(self);
            unsafe { tn_tr_set(d) };
        } else {
            (fun.body)(self);
        }
        self.base = old;
        self.stack.truncate(base);
        self.depth -= 1;
        self.ret
    }
}

// ---- faster closures for the common cases: operands that are variables or constants, and loads by type ----

/// An operand: a variable and a constant are read without a call.
enum O {
    Var(usize),
    Const(V),
    E(E),
}
impl O {
    fn boxed(self) -> E {
        match self {
            O::Var(id) => Box::new(move |m| m.var(id)),
            O::Const(c) => Box::new(move |_| c),
            O::E(e) => e,
        }
    }
}

/// A closure that computes `$body` from the values `$a` and `$b` of two operands, made for each kind of operand.
macro_rules! pair {
    ($l:expr, $r:expr, |$m:ident, $a:ident, $b:ident| $body:expr) => {{
        match ($l, $r) {
            (O::Var(x), O::Var(y)) => Box::new(move |$m: &mut M| {
                let ($a, $b) = ($m.var(x), $m.var(y));
                $body
            }) as E,
            (O::Var(x), O::Const(c)) => Box::new(move |$m: &mut M| {
                let ($a, $b) = ($m.var(x), c);
                $body
            }) as E,
            (O::E(f), O::Const(c)) => Box::new(move |$m: &mut M| {
                let $a = f($m);
                let $b = c;
                $body
            }) as E,
            (O::E(f), O::Var(y)) => Box::new(move |$m: &mut M| {
                let $a = f($m);
                let $b = $m.var(y);
                $body
            }) as E,
            (O::Var(x), O::E(g)) => Box::new(move |$m: &mut M| {
                let $a = $m.var(x);
                let $b = g($m);
                $body
            }) as E,
            (l, r) => {
                let (f, g) = (l.boxed(), r.boxed());
                Box::new(move |$m: &mut M| {
                    let $a = f($m);
                    let $b = g($m);
                    $body
                }) as E
            }
        }
    }};
}

const ADD: u8 = 0;
const SUB: u8 = 1;
const MUL: u8 = 2;
const DIV: u8 = 3;
const REM: u8 = 4;
const AND: u8 = 5;
const OR: u8 = 6;
const XOR: u8 = 7;
const SHL: u8 = 8;
const SHR: u8 = 9;
const TI32: u8 = 0;
const TI64: u8 = 1;
const TU64: u8 = 2;
const TF64: u8 = 3;
/// an f32, kept as the f64 of the same value
const TF32: u8 = 4;

/// `a op b` for an operation and type known when the closure is made; the same as `arith`.
#[inline(always)]
fn ar<const OP: u8, const T: u8>(a: V, b: V, ln: i64) -> V {
    match T {
        TI32 => {
            let (x, y) = (a as i32, b as i32);
            let r = match OP {
                ADD => x.checked_add(y),
                SUB => x.checked_sub(y),
                MUL => x.checked_mul(y),
                DIV | REM => {
                    if y == 0 {
                        fail(2, ln, 0, 0);
                    }
                    if y == -1 && x == i32::MIN {
                        fail(3, ln, 0, 0);
                    }
                    Some(if OP == DIV { x / y } else { x % y })
                }
                AND => Some(x & y),
                OR => Some(x | y),
                XOR => Some(x ^ y),
                SHL => Some(x.wrapping_shl(b as u32)),
                _ => Some(x.wrapping_shr(b as u32)),
            };
            match r {
                Some(r) => r as V,
                None => fail(OVERFLOW, ln, 0, 0),
            }
        }
        TI64 => {
            let (x, y) = (a as i64, b as i64);
            (match OP {
                ADD => x.wrapping_add(y),
                SUB => x.wrapping_sub(y),
                MUL => x.wrapping_mul(y),
                DIV | REM => {
                    if y == 0 {
                        fail(2, ln, 0, 0);
                    }
                    if y == -1 && x == i64::MIN {
                        fail(3, ln, 0, 0);
                    }
                    if OP == DIV {
                        x / y
                    } else {
                        x % y
                    }
                }
                AND => x & y,
                OR => x | y,
                XOR => x ^ y,
                SHL => x.wrapping_shl(b as u32),
                _ => x.wrapping_shr(b as u32),
            }) as V
        }
        TU64 => {
            let (x, y) = (a as u64, b as u64);
            (match OP {
                ADD => x.wrapping_add(y),
                SUB => x.wrapping_sub(y),
                MUL => x.wrapping_mul(y),
                DIV | REM => {
                    if y == 0 {
                        fail(2, ln, 0, 0);
                    }
                    if OP == DIV {
                        x / y
                    } else {
                        x % y
                    }
                }
                AND => x & y,
                OR => x | y,
                XOR => x ^ y,
                SHL => x.wrapping_shl(b as u32),
                _ => x.wrapping_shr(b as u32),
            }) as V
        }
        TF32 => {
            let (x, y) = (fl(a) as f32, fl(b) as f32);
            fv(match OP {
                ADD => x + y,
                SUB => x - y,
                MUL => x * y,
                _ => x / y,
            } as f64)
        }
        _ => {
            let (x, y) = (fl(a), fl(b));
            fv(match OP {
                ADD => x + y,
                SUB => x - y,
                MUL => x * y,
                _ => x / y,
            })
        }
    }
}

fn op_code(op: Op) -> u8 {
    match op {
        Op::Add => ADD,
        Op::Sub => SUB,
        Op::Mul => MUL,
        Op::Div => DIV,
        Op::Rem => REM,
        Op::BitAnd => AND,
        Op::BitOr => OR,
        Op::BitXor => XOR,
        Op::Shl => SHL,
        _ => SHR,
    }
}

/// `l op r` of type `t`.
fn arith_e(op: Op, t: &Ty, l: O, r: O, ln: i64) -> E {
    macro_rules! ops {
        ($T:expr) => {
            match op_code(op) {
                ADD => pair!(l, r, |m, a, b| ar::<ADD, $T>(a, b, ln)),
                SUB => pair!(l, r, |m, a, b| ar::<SUB, $T>(a, b, ln)),
                MUL => pair!(l, r, |m, a, b| ar::<MUL, $T>(a, b, ln)),
                DIV => pair!(l, r, |m, a, b| ar::<DIV, $T>(a, b, ln)),
                REM if $T < TF64 => pair!(l, r, |m, a, b| ar::<REM, $T>(a, b, ln)),
                AND if $T < TF64 => pair!(l, r, |m, a, b| ar::<AND, $T>(a, b, ln)),
                OR if $T < TF64 => pair!(l, r, |m, a, b| ar::<OR, $T>(a, b, ln)),
                XOR if $T < TF64 => pair!(l, r, |m, a, b| ar::<XOR, $T>(a, b, ln)),
                SHL if $T < TF64 => pair!(l, r, |m, a, b| ar::<SHL, $T>(a, b, ln)),
                SHR if $T < TF64 => pair!(l, r, |m, a, b| ar::<SHR, $T>(a, b, ln)),
                _ => unreachable!(),
            }
        };
    }
    match t {
        Ty::Int => ops!(TI32),
        Ty::Long => ops!(TI64),
        Ty::U64 => ops!(TU64),
        Ty::Float if !matches!(op, Op::Rem) => ops!(TF64),
        Ty::F32 if !matches!(op, Op::Rem) => ops!(TF32),
        _ => {
            let t = t.clone();
            pair!(l, r, |m, a, b| arith(op, &t, a, b, ln))
        }
    }
}

/// `l op r` for a comparison of values of type `t`; gives 0 or 1.
fn cmp_e(op: Op, t: &Ty, l: O, r: O) -> E {
    match t {
        Ty::Int | Ty::Long | Ty::U64 | Ty::Bool | Ty::Enum(..) | Ty::I128 => match op {
            Op::Eq => pair!(l, r, |m, a, b| (a == b) as V),
            Op::Ne => pair!(l, r, |m, a, b| (a != b) as V),
            Op::Lt => pair!(l, r, |m, a, b| (a < b) as V),
            Op::Le => pair!(l, r, |m, a, b| (a <= b) as V),
            Op::Gt => pair!(l, r, |m, a, b| (a > b) as V),
            _ => pair!(l, r, |m, a, b| (a >= b) as V),
        },
        Ty::Float | Ty::F32 => match op {
            Op::Eq => pair!(l, r, |m, a, b| (fl(a) == fl(b)) as V),
            Op::Ne => pair!(l, r, |m, a, b| (fl(a) != fl(b)) as V),
            Op::Lt => pair!(l, r, |m, a, b| (fl(a) < fl(b)) as V),
            Op::Le => pair!(l, r, |m, a, b| (fl(a) <= fl(b)) as V),
            Op::Gt => pair!(l, r, |m, a, b| (fl(a) > fl(b)) as V),
            _ => pair!(l, r, |m, a, b| (fl(a) >= fl(b)) as V),
        },
        _ => {
            let t = t.clone();
            pair!(l, r, |m, a, b| cmp(op, &t, a, b) as V)
        }
    }
}

/// How data of a type is stored, known when the closure is made.
trait Kd: 'static {
    const SIZE: usize;
    unsafe fn ld(p: *const u8) -> V;
    unsafe fn st(p: *mut u8, v: V);
}
macro_rules! kind {
    ($n:ident, $size:expr, |$p:ident| $ld:expr, |$q:ident, $v:ident| $st:expr) => {
        struct $n;
        impl Kd for $n {
            const SIZE: usize = $size;
            #[inline(always)]
            unsafe fn ld($p: *const u8) -> V {
                $ld
            }
            #[inline(always)]
            unsafe fn st($q: *mut u8, $v: V) {
                $st
            }
        }
    };
}
use std::ptr::{read_unaligned as rd, write_unaligned as wr};
kind!(KI8, 1, |p| rd(p as *const i8) as V, |p, v| wr(p, v as u8));
kind!(KU8, 1, |p| rd(p) as V, |p, v| wr(p, v as u8));
kind!(KI16, 2, |p| rd(p as *const i16) as V, |p, v| wr(p as *mut u16, v as u16));
kind!(KU16, 2, |p| rd(p as *const u16) as V, |p, v| wr(p as *mut u16, v as u16));
kind!(KI32, 4, |p| rd(p as *const i32) as V, |p, v| wr(p as *mut u32, v as u32));
kind!(KU32, 4, |p| rd(p as *const u32) as V, |p, v| wr(p as *mut u32, v as u32));
kind!(KF32, 4, |p| fv(rd(p as *const f32) as f64), |p, v| wr(p as *mut f32, fl(v) as f32));
kind!(KI64, 8, |p| rd(p as *const i64) as V, |p, v| wr(p as *mut u64, v as u64));
kind!(KU64, 8, |p| rd(p as *const u64) as V, |p, v| wr(p as *mut u64, v as u64));
kind!(K128, 16, |p| rd(p as *const i128), |p, v| wr(p as *mut i128, v));

/// `$body` with `$K` the kind of `$t`.
macro_rules! by_kind {
    ($t:expr, $K:ident => $body:expr) => {
        match $t {
            Ty::I8 => {
                type $K = KI8;
                $body
            }
            Ty::U8 | Ty::Bool | Ty::Enum(_, 1) => {
                type $K = KU8;
                $body
            }
            Ty::I16 => {
                type $K = KI16;
                $body
            }
            Ty::U16 | Ty::Enum(_, 2) => {
                type $K = KU16;
                $body
            }
            Ty::Int | Ty::Enum(_, 4) => {
                type $K = KI32;
                $body
            }
            Ty::U32 => {
                type $K = KU32;
                $body
            }
            Ty::F32 => {
                type $K = KF32;
                $body
            }
            Ty::Long => {
                type $K = KI64;
                $body
            }
            Ty::I128 | Ty::U128 => {
                type $K = K128;
                $body
            }
            t if t.is_pointer() && cfg!(target_pointer_width = "32") => {
                type $K = KU32;
                $body
            }
            _ => {
                type $K = KU64;
                $body
            }
        }
    };
}

/// Address of item `i` of array `x`, after checking `i`; for items of kind K.
#[inline(always)]
unsafe fn at<K: Kd>(x: V, i: V, line: i64) -> P {
    let n = len(x);
    if (i as u64) >= n as u64 || i < 0 {
        fail(1, line, i as i64, n);
    }
    data(x).add(i as usize * K::SIZE)
}
/// `u.pos + step(u)`, `u.pos.xy = turn(u)`: a call of the prelude of shaders whose later arguments may change the vector
/// that an earlier one names. Its arguments are not copied as those of other functions are.
pub fn late_change(p: &Prog, f: usize, args: &[Expr]) -> bool {
    let vectors = p.funcs[f].name.starts_with("shader_") && p.funcs[f].sp.e == 0;
    let last = if vectors { args.iter().rposition(|x| !x.is_quiet(p)) } else { None };
    last.is_some_and(|k| args[..k].iter().any(shared_vector))
}
/// Whether this argument may be the vector of a field, item or map entry itself, also through `c ? u.at : u.to`. What a call or
/// a literal gives is new, and a variable keeps its value.
fn shared_vector(x: &Expr) -> bool {
    match &x.k {
        EK::Var(..) | EK::Struct(..) | EK::CallFn(..) | EK::Call(_, _, _, Callee::User(_)) => false,
        EK::Call(_, _, _, Callee::Builtin(b)) => !matches!(b, B::Copy | B::Pop | B::Remove),
        _ => true,
    }
}
fn load_item<K: Kd>(a: O, i: O, ln: i64) -> E {
    pair!(a, i, |m, x, i| unsafe { K::ld(at::<K>(x, i, ln)) })
}
fn load_field<K: Kd>(x: O, off: usize) -> E {
    match x {
        O::Var(id) => Box::new(move |m| unsafe { K::ld(ptr(m.var(id)).add(off)) }),
        x => {
            let x = x.boxed();
            Box::new(move |m| unsafe { K::ld(ptr(x(m)).add(off)) })
        }
    }
}

/// A `return`, `break` or `continue` from a `match` inside an expression, which unwinds.
#[cfg(not(target_family = "wasm"))]
struct Leave(Flow);

/// Leave to the `caught` around this.
#[cfg(not(target_family = "wasm"))]
fn leave(to: Flow) -> ! {
    std::panic::panic_any(Leave(to))
}

// wasm32 (the playground): panics do not unwind there, so leaving is a longjmp in src/vm.c.
#[cfg(target_family = "wasm")]
thread_local! {
    static LEFT: Cell<Flow> = const { Cell::new(Flow::Next) };
}
#[cfg(target_family = "wasm")]
extern "C" {
    fn fvm_try(f: extern "C" fn(*mut std::ffi::c_void), a: *mut std::ffi::c_void) -> i32;
    fn fvm_leave() -> !;
}
#[cfg(target_family = "wasm")]
fn leave(to: Flow) -> ! {
    LEFT.set(to);
    unsafe { fvm_leave() }
}
#[cfg(target_family = "wasm")]
fn caught(m: &mut M, body: &S) -> Flow {
    struct Run(*mut M, *const S, Flow);
    extern "C" fn run(a: *mut std::ffi::c_void) {
        let r = unsafe { &mut *(a as *mut Run) };
        r.2 = unsafe { (*r.1)(&mut *r.0) };
    }
    let (base, n, depth) = (m.base, m.stack.len(), m.depth);
    let mut r = Run(m, body, Flow::Next);
    if unsafe { fvm_try(run, &mut r as *mut Run as *mut std::ffi::c_void) } == 0 {
        return r.2;
    }
    (m.base, m.depth) = (base, depth);
    m.stack.truncate(n);
    LEFT.get()
}

/// Run `body`, which may leave by unwinding.
#[cfg(not(target_family = "wasm"))]
fn caught(m: &mut M, body: &S) -> Flow {
    static QUIET: std::sync::Once = std::sync::Once::new();
    QUIET.call_once(|| {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            if !i.payload().is::<Leave>() {
                old(i)
            }
        }));
    });
    let (base, n, depth) = (m.base, m.stack.len(), m.depth);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(m))) {
        Ok(f) => f,
        Err(p) => match p.downcast::<Leave>() {
            Ok(l) => {
                (m.base, m.depth) = (base, depth);
                m.stack.truncate(n);
                l.0
            }
            Err(p) => std::panic::resume_unwind(p),
        },
    }
}

/// Turns the checked program into closures.
struct C<'a> {
    p: &'a Prog,
    facts: Facts,
    /// Only a program that cannot reload may rely on the exact body of a callee.
    fixed_code: bool,
    lits: HashMap<String, Constant>,
    tags: HashMap<usize, Constant>,
    /// Owners for the function being built. Other functions may share the same data.
    constants: Vec<Constant>,
    /// the value of the statement being compiled, where a `match` may leave through `pend`
    top: *const Expr,
    /// number of `match` expressions so far that leave by unwinding
    leaves: usize,
    /// texts that grow in a loop, and the slot that is 1 while nothing else refers to the text, see `tn_append`
    own: HashMap<usize, usize>,
    deny: &'a Deny,
}

/// What an embedded program may not do (embed.rs, caps.rs): for each `extern fn` (by index) and built-in that
/// needs a capability the host did not grant, the number of that capability. A call of one stops with FDG1027.
#[derive(Default)]
pub struct Deny {
    pub funcs: HashMap<usize, i64>,
    pub builtins: Vec<(B, i64)>,
}
impl Deny {
    fn builtin(&self, b: B) -> Option<i64> {
        self.builtins.iter().find(|x| std::mem::discriminant(&x.0) == std::mem::discriminant(&b)).map(|x| x.1)
    }
}

/// Memory that a function or a loop frees: where it began (`tn_mark`), and in a program with `delete` (src/delete.rs)
/// its number for the runtime.
#[derive(Clone, Copy)]
struct Region(P, i64);
impl Region {
    const NONE: Region = Region(std::ptr::null_mut(), -1);
    fn new(del: bool) -> Region {
        unsafe { Region(tn_mark(), if del { tn_del_in() } else { -1 }) }
    }
    /// Frees what was made in it; it goes on.
    fn free(self) {
        unsafe {
            tn_release(self.0);
            if self.1 >= 0 {
                tn_del_round(self.1);
            }
        }
    }
    fn end(self) {
        if self.1 >= 0 {
            unsafe { tn_del_out(self.1) }
        }
    }
}

/// Aligned constant data, with room for a trailing zero.
type Constant = Arc<[u64]>;

fn constant(bytes: &[u8]) -> Constant {
    let mut v = vec![0u64; bytes.len().div_ceil(8) + 1];
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), v.as_mut_ptr() as *mut u8, bytes.len()) };
    v.into()
}

fn block_of(v: Vec<S>) -> S {
    match v.len() {
        0 => Box::new(|_| Flow::Next),
        1 => v.into_iter().next().unwrap(),
        _ => Box::new(move |m| {
            for s in &v {
                let f = s(m);
                if f != Flow::Next {
                    return f;
                }
            }
            Flow::Next
        }),
    }
}

/// For periodic stores, keep the prefix that builds the backing storage
/// and the suffix containing every value that can be read after the loop.
#[derive(Clone, Copy)]
struct LastRounds {
    build: i32,
    keep: i32,
}

fn independent(e: &Expr, id: usize) -> bool {
    // A match with statements may leave before the write or read
    // the old value in an arm body, which `parts` does not visit.
    if matches!(e.k, EK::Var(_, v) if v == id) ||
        matches!(&e.k, EK::Match(m) if m.arms.iter().any(|a| !a.body.is_empty())) { return false; }
    let mut ok = true;
    crate::fast::parts(e, &mut |x| ok = ok && independent(x, id));
    ok
}

impl<'a> C<'a> {
    fn keep(&mut self, data: Constant) -> V {
        let p = data.as_ptr() as usize;
        self.constants.push(data);
        p as V
    }
    fn lit(&mut self, s: &str) -> V {
        let data = self.lits.get(s).cloned().unwrap_or_else(|| {
            let data = constant(&[&(s.len() as i32).to_ne_bytes(), s.as_bytes()].concat());
            self.lits.insert(s.to_string(), data.clone());
            data
        });
        self.keep(data)
    }
    fn tag(&mut self, t: usize) -> V {
        let data = self.tags.entry(t).or_insert_with(|| constant(&(t as i32).to_ne_bytes())).clone();
        self.keep(data)
    }
    fn names(&mut self, t: &Ty) -> P {
        match t {
            Ty::Enum(i, _) => ptr(self.lit(&self.p.enums[*i].names.clone())),
            _ => std::ptr::null_mut(),
        }
    }

    /// Function `i` in bytecode where it can be, else as closures.
    fn compiled(&mut self, i: usize) -> Fun {
        // with --trace every call goes through M::call, which keeps it; bytecode calls stay in vm.c
        if self.p.funcs[i].ext.is_none() && !crate::trace() {
            if let Some(code) = vm::compile(self, i) {
                let c: *const vm::Code = &*code;
                return Fun {
                    _constants: std::mem::take(&mut self.constants),
                    nlocals: code.frame,
                    body: Box::new(move |m| {
                        vm::run(m, unsafe { &*c });
                        Flow::Return
                    }),
                    nparams: self.p.funcs[i].nparams,
                    code: Some(code),
                };
            }
        }
        self.func(i)
    }

    fn func(&mut self, i: usize) -> Fun {
        let f = &self.p.funcs[i];
        if let Some(x) = &f.ext {
            if let Some(&cap) = self.deny.funcs.get(&i) {
                let (n, line) = (f.nparams, f.sp.line as i64);
                return Fun { _constants: vec![], nparams: n, code: None, nlocals: n, body: Box::new(move |_| fail(27, line, cap, 0)) };
            }
            let r = c_ret(self.p, x);
            return ext(x.clone(), f.nparams, f.sp.line as i64, r);
        }
        let mut grow = std::collections::HashSet::new();
        growing(&f.body, false, &mut grow);
        let mut grow: Vec<usize> = grow.into_iter().collect();
        grow.sort();
        let n = f.locals.len().max(f.nparams);
        self.own = grow.iter().enumerate().map(|(k, id)| (*id, n + k)).collect();
        let nlocals = n + grow.len();
        let before = self.leaves;
        let body = self.block(&f.body);
        let body: S = if self.leaves > before { Box::new(move |m| caught(m, &body)) } else { body };
        let body: S = if self.facts.tidy[i] {
            // frees what the call made when it returns, and pops its autorelease pool (spec/modules/objc.md)
            let pool = self.facts.objc(i);
            let del = self.p.has_delete();
            Box::new(move |m| {
                let mark = Region::new(del);
                if pool {
                    unsafe { tn_objc_pool() };
                }
                let r = body(m);
                mark.free();
                mark.end();
                r
            })
        } else {
            body
        };
        Fun { _constants: std::mem::take(&mut self.constants), nlocals, body, nparams: f.nparams, code: None }
    }

    fn block(&mut self, b: &[Stmt]) -> S {
        let v: Vec<S> = b.iter().enumerate().map(|(i, s)| self.stmt(s, &b[..i])).collect();
        block_of(v)
    }

    /// For a loop that can free what each round made: true when it does so.
    fn cleans(&self, cond: Option<&Expr>, body: &[Stmt]) -> bool {
        self.facts.cleans(cond, body)
    }

    /// One string field is the only persistent store. A later round can
    /// read the previous string. LastRounds would release it too early.
    fn text_round(&self, body: &[Stmt]) -> bool {
        use crate::fast::var;
        let [Stmt { k: SK::Assign(l, None, r), .. }, Stmt { k: SK::Assign(total, _, call), .. }] = body else { return false };
        if !self.fixed_code || l.ty != Ty::Str || var(total).is_none() || !matches!(total.ty, Ty::Int | Ty::Long) { return false; }
        let EK::Field(owner, ..) = &l.k else { return false };
        if !matches!(owner.ty, Ty::Struct(_)) || self.p.is_value(&owner.ty) { return false; }
        fn read(x: &Expr) -> bool {
            match &x.k {
                EK::Int(_) | EK::Str(_) | EK::Var(..) => true,
                EK::Field(o, ..) => read(o),
                EK::Index(a, i) => matches!(a.ty, Ty::Arr(_)) && read(a) && read(i),
                EK::Bin(_, a, b) => read(a) && read(b),
                EK::Call(_, _, a, Callee::Builtin(B::Len | B::Slice | B::Str)) => a.iter().all(read),
                _ => false,
            }
        }
        let call = if let EK::Widen(x) = &call.k { x } else { call };
        let EK::Call(_, _, args, Callee::User(id)) = &call.k else { return false };
        let (info, _) = self.facts.info(*id);
        !info.keeps && !info.objc && args.iter().all(|a| var(a).is_some()) && read(owner) && read(r)
    }

    /// The same side arena as compiled loops. Before-loop strings are
    /// borrowed, each later store has its own copy until the next round.
    fn text_loop(&mut self, from: &Expr, end: &Expr, body: &[Stmt], id: usize, ln: i64) -> S {
        let SK::Assign(l, _, r) = &body[0].k else { unreachable!() };
        let EK::Field(owner, _, _, field) = &l.k else { unreachable!() };
        let Ty::Struct(s) = owner.ty else { unreachable!() };
        let off = self.p.structs[s].at.off[*field] as usize;
        let (a, z, item, value, tail) = (self.expr(from), self.expr(end), self.object(owner), self.expr(r), self.stmt(&body[1], &body[..1]));
        let shape = crate::own::shape(self.p, &Ty::Str, &Default::default());
        let del = self.p.has_delete();
        Box::new(move |m| unsafe {
            let (mut i, z) = (a(m), z(m));
            if i >= z { return Flow::Next; }
            let mut slot = [0u64; 18]; // tn_side, as in clif.rs
            let side = slot.as_mut_ptr().cast();
            tn_side_enter_f(side);
            let mark = Region::new(del);
            while i < z {
                m.tick(ln);
                m.put(id, i);
                let place = ptr(item(m)).add(off).cast::<P>();
                let text = ptr(value(m));
                tn_drop_in(side, rd(place), shape.as_ptr());
                wr(place, tn_keep_new(text, side));
                let flow = tail(m);
                debug_assert!(matches!(flow, Flow::Next));
                mark.free();
                tn_side_round(side);
                i += 1;
            }
            tn_side_exit(side);
            mark.end();
            Flow::Next
        })
    }

    /// A parameter may have other names. Before the assignment, permit no
    /// way to reach the previous grid through *any* of them. Afterwards only
    /// scalar values may leave the new grid. As with a local overwrite the
    /// final round (and anything allocated before the loop) must stay alive.
    fn overwrites_grid(&self, body: &[Stmt]) -> bool {
        let [Stmt { k: SK::Assign(l, None, r), .. }, tail @ ..] = body else { return false };
        if tail.is_empty() || !matches!(&l.ty, Ty::Arr(t) if matches!(&**t, Ty::Arr(u) if **u == Ty::Int)) {
            return false;
        }
        let EK::Field(x, _, _, field) = &l.k else { return false };
        let Some(owner) = crate::fast::var(x) else { return false };
        if !matches!(x.ty, Ty::Struct(_)) || self.p.is_value(&x.ty) { return false; }

        // Before the write, only scalar locals and constants. In the tail
        // also allow cells of precisely this field, checking both indices.
        fn number(e: &Expr, grid: Option<(usize, usize)>) -> bool {
            if !matches!(e.ty, Ty::Int | Ty::Bool) { return false; }
            match &e.k {
                EK::Int(_) | EK::Bool(_) | EK::Var(..) => true,
                EK::Bin(_, l, r) => number(l, grid) && number(r, grid),
                EK::Neg(x) | EK::Not(x) | EK::Inv(x) => number(x, grid),
                EK::Index(row, j) => {
                    let EK::Index(rows, i) = &row.k else { return false };
                    let EK::Field(x, _, _, field) = &rows.k else { return false };
                    matches!(grid, Some((id, f)) if f == *field && crate::fast::var(x) == Some(id))
                        && number(i, grid) && number(j, grid)
                }
                _ => false,
            }
        }
        fn fresh(e: &Expr) -> bool {
            match &e.k {
                EK::Array(items) => items.iter().all(fresh),
                EK::Call(_, _, a, Callee::Builtin(B::Array)) => number(&a[0], None) && number(&a[1], None),
                _ => number(e, None),
            }
        }
        // A computed row is lowered to map(array(n, closure), make => make()).
        // Check the actual captures AND the lifted constructor. In particular
        // a pure call could read an alias, and a call in a capture could keep one.
        fn mapped(p: &Prog, e: &Expr) -> bool {
            let EK::Call(_, _, a, Callee::Builtin(B::Map)) = &e.k else { return false };
            let EK::Call(_, _, items, Callee::Builtin(B::Array)) = &a[0].k else { return false };
            let EK::Fun(params, row) = &a[1].k else { return false };
            if !number(&items[0], None) { return false; }
            if number(&items[1], None) { return fresh(row); }
            let EK::Closure(id, captures) = &items[1].k else { return false };
            let EK::Call(_, _, args, Callee::User(target)) = &row.k else { return false };
            if id != target || params.len() != 1 || args.len() != 1 ||
                crate::fast::var(&args[0]) != Some(params[0].2) || !captures.iter().all(fresh) { return false; }
            let f = &p.funcs[*id];
            let [Stmt { k: SK::Return(Some(value)), .. }] = &f.body[..] else { return false };
            let saved = |x: &Expr| matches!(&x.k, EK::Cap(v, _) if crate::fast::var(v) == Some(0));
            match &value.k {
                EK::Array(xs) => xs.iter().all(|x| matches!(x.k, EK::Int(_)) || saved(x)),
                EK::Call(_, _, a, Callee::Builtin(B::Copy)) => saved(&a[0]),
                _ => false,
            }
        }
        let info = self.facts.expr(r);
        if !info.makes || info.keeps || info.objc || !(fresh(r) || mapped(self.p, r)) { return false; }
        let grid = Some((owner, *field));
        tail.iter().all(|s| match &s.k {
            SK::Assign(l, _, r) => number(l, grid) && number(r, grid),
            SK::Assert(x) => number(x, grid),
            _ => false,
        })
    }

    /// A successful loop visits all destinations in its last k rounds.
    /// No access through another name, possible early exit or value kept
    /// elsewhere may make an earlier assignment observable.
    fn last_rounds(&self, body: &[Stmt], before: &[Stmt], from: &Expr, end: &Expr, counter: usize) -> Option<LastRounds> {
        use crate::fast::var;
        if !self.fixed_code || from.ty != Ty::Int || end.ty != Ty::Int || from.rg.0 < 0 { return None; }
        let private = |id, r: &Expr| independent(from, id) && independent(end, id) && independent(r, id)
            && crate::check::global::independent_initializer(self.p, r, &self.facts);
        let period = |index: &Expr| {
            let EK::Bin(Op::Rem, i, divisor) = &index.k else { return None };
            let EK::Int(k) = divisor.k else { return None };
            ((1..=i32::MAX as i128).contains(&k) && var(i) == Some(counter)).then_some(k as i32)
        };

        // Only a discarded remove from the front. During the middle
        // rounds the queue shifts raw slots and never follows their pointers.
        // Its largest push needs k + 1 slots, even for a power of two.
        if let [first, second] = body {
            let SK::Let(.., init, local) = &before.last()?.k else { return None };
            let SK::Expr(Expr { k: EK::Call(_, _, push, Callee::Builtin(B::Push)), .. }) = &first.k else { return None };
            let SK::If(test, yes, no) = &second.k else { return None };
            let EK::Bin(Op::Gt, size, limit) = &test.k else { return None };
            let EK::Call(_, _, len, Callee::Builtin(B::Len)) = &size.k else { return None };
            let EK::Int(k) = limit.k else { return None };
            let [Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, rm, Callee::Builtin(B::Remove)), .. }), .. }] = &yes[..] else { return None };
            if !matches!(&init.k, EK::Array(xs) if xs.is_empty()) || !no.is_empty() ||
                !(1..i32::MAX as i128).contains(&k) || !matches!(rm[1].k, EK::Int(0)) ||
                [push, len, rm].iter().any(|a| var(&a[0]) != Some(*local)) || !private(*local, &push[1]) { return None; }
            return Some(LastRounds { build: k as i32 + 1, keep: k as i32 });
        }

        // A direct call whose entire body is `m[k] = v` of its three parameters stores like that statement
        // (as in `overwrites_local`); the call itself still runs.
        let call;
        let body: &[Stmt] = match body {
            [Stmt { k: SK::Expr(Expr { k: EK::Call(n, nsp, args, Callee::User(g)), sp, .. }), sp: ssp }] => {
                let f = &self.p.funcs[*g];
                let [Stmt { k: SK::Assign(l, None, r), .. }] = f.body.as_slice() else { return None };
                let EK::Index(m, key) = &l.k else { return None };
                if f.nparams != 3 || args.len() != 3 || !matches!(m.ty, Ty::Map(..)) || f.locals[..3] != [m.ty.clone(), key.ty.clone(), r.ty.clone()]
                    || var(m) != Some(0) || var(key) != Some(1) || var(r) != Some(2) { return None; }
                let _ = (n, nsp, sp);
                let place = Expr { k: EK::Index(Box::new(args[0].clone()), Box::new(args[1].clone())), sp: *ssp, ty: l.ty.clone(), paren: false, height: 1, rg: crate::ast::ANY };
                call = [Stmt { k: SK::Assign(place, None, args[2].clone()), sp: *ssp }];
                &call
            }
            _ => body,
        };
        let [Stmt { k: SK::Assign(l, None, r), .. }] = body else { return None };
        // A text key that is a different text for each `i % k`: `str(i % k)`, after a literal or not
        let text_period = |key: &Expr| match &key.k {
            EK::Call(_, _, a, Callee::Builtin(B::Str)) if a[0].ty == Ty::Int => period(&a[0]),
            EK::Bin(Op::Add, x, y) if matches!(x.k, EK::Str(_)) => match &y.k {
                EK::Call(_, _, a, Callee::Builtin(B::Str)) if a[0].ty == Ty::Int => period(&a[0]),
                _ => None,
            },
            _ => None,
        };
        // After one period every key exists. Updating a value in place
        // does not change the map's storage or inspect the previous value.
        if let EK::Index(m, index) = &l.k {
            if matches!(&m.ty, Ty::Map(k, _) if **k == Ty::Int || **k == Ty::Str) {
                let id = var(m)?;
                let k = if index.ty == Ty::Str { text_period(index)? } else { period(index)? };
                let declaration = match before {
                    [.., decl, Stmt { k: SK::Assign(lhs, None, value), .. }]
                        if matches!(&lhs.k, EK::Index(x, key) if var(x) == Some(id) && matches!(key.k, EK::Int(_) | EK::Str(_)))
                            && independent(value, id) => decl,
                    _ => before.last()?,
                };
                if !matches!(&declaration.k, SK::Let(.., init, local) if *local == id && matches!(init.k, EK::Map(_)))
                    || !private(id, r) { return None; }
                return Some(LastRounds { build: k, keep: k });
            }
        }
        let SK::Let(.., init, local) = &before.last()?.k else { return None };

        // For a field or cell we also need the object at a[i % k] to be
        // private. A fresh outer array can still contain borrowed objects.
        // Accept only direct constructors, never names or user calls.
        let fresh = |e: &Expr| matches!(e.k, EK::Struct(..) | EK::Array(_) |
            EK::Call(_, _, _, Callee::Builtin(B::Array | B::Map)));
        let private_items = || match &init.k {
            EK::Array(xs) => xs.iter().all(fresh),
            EK::Call(_, _, args, Callee::Builtin(B::Map)) =>
                matches!(&args[1].k, EK::Fun(_, value) if fresh(value)),
            EK::Call(_, _, args, Callee::Builtin(B::Array)) => fresh(&args[1]),
            _ => false,
        };
        let item = match &l.k {
            EK::Field(x, ..) if !self.p.is_value(&x.ty) && private_items() => x.as_ref(),
            EK::Index(row, col) if matches!(row.k, EK::Index(..)) && matches!(row.ty, Ty::Arr(_))
                && matches!(col.k, EK::Int(_)) && private_items() => row.as_ref(),
            _ => l,
        };
        let EK::Index(a, index) = &item.k else { return None };
        let k = period(index)?;
        if !matches!(a.ty, Ty::Arr(_)) || var(a) != Some(*local) || !fresh(init) || !private(*local, r) { return None; }
        Some(LastRounds { build: 0, keep: k })
    }

    /// A push followed by an optional, discarded pop on a private stack.
    /// Only a round which restores the length and did not grow the backing
    /// store may be released. No initializer or bound may share the stack.
    fn local_stack(&self, body: &[Stmt], prev: Option<&Stmt>, from: &Expr, end: &Expr) -> Option<usize> {
        let [first, second] = body else { return None };
        let SK::Expr(Expr { k: EK::Call(_, _, push, Callee::Builtin(B::Push)), .. }) = &first.k else { return None };
        let SK::If(test, yes, no) = &second.k else { return None };
        let EK::Bin(Op::Gt, size, limit) = &test.k else { return None };
        let EK::Call(_, _, len, Callee::Builtin(B::Len)) = &size.k else { return None };
        let [Stmt { k: SK::Expr(Expr { k: EK::Call(_, _, pop, Callee::Builtin(B::Pop)), .. }), .. }] = &yes[..] else { return None };
        let Some(SK::Let(.., init, id)) = prev.map(|s| &s.k) else { return None };
        if !matches!(&init.k, EK::Array(xs) if xs.is_empty()) || !no.is_empty() ||
            !matches!(limit.k, EK::Int(_) | EK::Var(..)) || limit.ty != Ty::Int ||
            [push, len, pop].iter().any(|a| crate::fast::var(&a[0]) != Some(*id)) ||
            !independent(from, *id) || !independent(end, *id) || !independent(&push[1], *id) { return None; }
        let info = self.facts.expr(&push[1]);
        (info.makes && !info.keeps && !info.objc).then_some(*id)
    }

    /// A counted loop with one unconditional overwrite can release the
    /// preceding round before the next one starts. Keep the final round,
    /// since its result is still reachable through the local after the loop.
    fn overwrites_local(&self, body: &[Stmt], prev: Option<&Stmt>, from: &Expr, end: &Expr) -> bool {
        if body.len() > 1 { return self.overwrites_grid(body); }
        let [s] = body else { return false };
        let (owner, field, ty, r) = match &s.k {
            SK::Assign(l, None, r) => match &l.k {
                EK::Var(..) => (l, false, &l.ty, r),
                EK::Field(x, ..) => (x.as_ref(), true, &l.ty, r),
                _ => return false,
            },
            // A direct call whose entire body is owner.field = value has
            // the same effects. Keep the actual call for traces and errors.
            SK::Expr(Expr { k: EK::Call(_, _, args, Callee::User(g)), .. }) if self.fixed_code => {
                let [owner, value] = args.as_slice() else { return false };
                let f = &self.p.funcs[*g];
                let [Stmt { k: SK::Assign(l, None, r), .. }] = f.body.as_slice() else { return false };
                let EK::Field(x, ..) = &l.k else { return false };
                if f.nparams != 2 || crate::fast::var(x) != Some(0) || crate::fast::var(r) != Some(1) { return false; }
                (owner, true, &l.ty, value)
            }
            _ => return false,
        };
        if !matches!(ty, Ty::Str | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(_, 0)) { return false; }
        if field && matches!(owner.k, EK::Call(_, _, _, Callee::Builtin(B::Globals))) {
            // A store to a mutable global on the main thread. The bounds
            // run once before the mark. No value made in the loop can ever
            // be read through another path before the next overwrite.
            if !self.fixed_code { return false; }
            return crate::check::global::independent_initializer(self.p, r, &self.facts);
        }
        let Some(id) = crate::fast::var(owner) else { return false };
        if field {
            // A fresh struct immediately before this loop has had no chance
            // to escape. The bounds must not give it to another name either.
            let Some(SK::Let(.., init, local)) = prev.map(|s| &s.k) else { return false };
            if !matches!(init.k, EK::Struct(..)) || id != *local || self.p.is_value(&owner.ty)
                || !independent(from, id) || !independent(end, id) { return false; }
        }
        let info = self.facts.expr(r);
        info.makes && !info.keeps && !info.objc && independent(r, id)
    }

    /// An operand; `peek`: only read, as in `peek`.
    fn opnd(&mut self, e: &Expr, peek: bool) -> O {
        match &e.k {
            EK::Var(_, id) if peek || !self.own.contains_key(id) => O::Var(*id),
            EK::Int(_) | EK::Float(_) | EK::Bool(_) => {
                let c = self.expr(e);
                O::Const(c(&mut M::blank()))
            }
            EK::Widen(x) => self.opnd(x, peek),
            _ if peek => O::E(self.peek(e)),
            _ => O::E(self.expr(e)),
        }
    }

    /// The value of an expression that is only read, not kept: a growing text needs no copy there.
    fn peek(&mut self, e: &Expr) -> E {
        match e.k {
            EK::Var(_, id) => Box::new(move |m| m.var(id)),
            _ => self.expr(e),
        }
    }

    /// The value of `e`, to be stored as a `t`.
    fn stored(&mut self, e: &Expr, t: &Ty) -> E {
        let x = self.expr(e);
        if !t.small() {
            return x;
        }
        let (t, ln) = (t.clone(), e.sp.line as i64);
        Box::new(move |m| {
            let v = x(m);
            fit(&t, v, ln);
            v
        })
    }

    /// `old op r`, where old is stored as a `t`; gives a closure from the old value to the new one.
    fn update(&mut self, op: Op, t: &Ty, r: &Expr, ln: i64) -> Box<dyn Fn(&mut M, V) -> V> {
        let rv = self.expr(r);
        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
        let (t, small) = (t.clone(), t.small());
        let left = matches!(r.k, EK::Match(_));
        macro_rules! one {
            (|$old:ident, $v:ident| $x:expr) => {
                Box::new(move |m: &mut M, $old: V| {
                    let $v = rv(m);
                    if left && m.pend != Flow::Next {
                        return $old; // a `match` that leaves
                    }
                    let x = $x;
                    if small {
                        fit(&t, x, ln);
                    }
                    x
                })
            };
        }
        macro_rules! ops {
            ($T:expr) => {
                match op_code(op) {
                    ADD => one!(|a, b| ar::<ADD, $T>(a, b, ln)),
                    SUB => one!(|a, b| ar::<SUB, $T>(a, b, ln)),
                    MUL => one!(|a, b| ar::<MUL, $T>(a, b, ln)),
                    _ => one!(|a, b| arith(op, &ty, a, b, ln)),
                }
            };
        }
        match ty {
            Ty::Int => ops!(TI32),
            Ty::Long => ops!(TI64),
            Ty::Float if matches!(op, Op::Add | Op::Sub | Op::Mul) => ops!(TF64),
            Ty::F32 if matches!(op, Op::Add | Op::Sub | Op::Mul) => ops!(TF32),
            _ => one!(|a, b| arith(op, &ty, a, b, ln)),
        }
    }

    /// A struct whose field is read or written: one that `delete` may have freed is checked first (src/delete.rs).
    fn object(&mut self, x: &Expr) -> E {
        let v = self.expr(x);
        self.live(x, v)
    }
    fn live(&self, x: &Expr, v: E) -> E {
        let Ty::Struct(s) = x.ty else { return v };
        let Some(off) = self.p.mark_at(s, false) else { return v };
        let (at, ln) = (off as usize + 4, x.sp.line as i64);
        Box::new(move |m| {
            let p = v(m);
            if unsafe { *(ptr(p).add(at) as *const i32) } < 0 {
                fail(35, ln, 0, 0);
            }
            p
        })
    }
    fn stmt(&mut self, s: &Stmt, prior: &[Stmt]) -> S {
        let del = self.p.has_delete();
        let prev = prior.last();
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(_, _, _, _, _, e, id) if self.own.contains_key(id) => {
                self.top = e;
                let (x, id, own) = (self.expr(e), *id, self.own[id]);
                Box::new(move |m| {
                    let v = x(m);
                    m.put(id, v);
                    m.put(own, 0);
                    Flow::Next
                })
            }
            SK::Let(_, _, _, _, _, e, id) => {
                self.top = e;
                let (x, id) = (self.expr(e), *id);
                if matches!(e.k, EK::Match(_)) {
                    return Box::new(move |m| {
                        let v = x(m);
                        if m.pend != Flow::Next {
                            return std::mem::replace(&mut m.pend, Flow::Next);
                        }
                        m.put(id, v);
                        Flow::Next
                    });
                }
                Box::new(move |m| {
                    let v = x(m);
                    m.put(id, v);
                    Flow::Next
                })
            }
            SK::Assign(l, op, r) => self.assign(l, *op, r),
            SK::Expr(e) => {
                let x = self.expr(e);
                Box::new(move |m| {
                    x(m);
                    Flow::Next
                })
            }
            SK::If(c, x, y) => {
                let (c, x, y) = (self.expr(c), self.block(x), self.block(y));
                Box::new(move |m| if c(m) != 0 { x(m) } else { y(m) })
            }
            SK::While(c, body) => {
                let ln = s.sp.line as i64;
                let before = self.leaves;
                let clean = self.cleans(Some(c), body);
                let pool = clean && self.facts.objc_body(Some(c), body);
                let (c, body) = (self.expr(c), self.block(body));
                let body: S = if self.leaves > before { Box::new(move |m| caught(m, &body)) } else { body };
                Box::new(move |m| {
                    // the autorelease pool of the loop, in the region around it, drained every 64 rounds (tn_objc_round)
                    let (op, mut oc) = if pool { (unsafe { tn_objc_loop() }, 0i64) } else { (std::ptr::null_mut(), 0) };
                    let mark = if clean { Region::new(del) } else { Region::NONE };
                    while c(m) != 0 {
                        m.tick(ln);
                        if clean {
                            mark.free();
                            if pool {
                                unsafe { tn_objc_round(op, &mut oc) };
                            }
                        }
                        match body(m) {
                            Flow::Return => {
                                mark.end();
                                return Flow::Return;
                            }
                            Flow::Break => break,
                            _ => {}
                        }
                    }
                    if clean {
                        mark.free();
                    }
                    mark.end();
                    Flow::Next
                })
            }
            SK::For(_, _, from, z, body, id) => {
                let ln = s.sp.line as i64;
                if from.ty == Ty::Int && z.ty == Ty::Int && self.text_round(body) {
                    return self.text_loop(from, z, body, *id, ln);
                }
                let before = self.leaves;
                let clean = self.cleans(None, body);
                let period = self.last_rounds(body, prior, from, z, *id);
                let rounds = clean || period.is_some() || self.overwrites_local(body, prev, from, z);
                let stack = if rounds { None } else { self.local_stack(body, prev, from, z) };
                let pool = clean && self.facts.objc_body(None, body);
                let unsigned = from.ty == Ty::U64;
                let (a, z, body, id) = (self.expr(from), self.expr(z), self.block(body), *id);
                let body: S = if self.leaves > before { Box::new(move |m| caught(m, &body)) } else { body };
                let body: S = if let Some(q) = stack {
                    Box::new(move |m| {
                        let a = m.var(q);
                        let n = unsafe { len(a) };
                        // A full stack may allocate a new buffer even when
                        // the element is immediately popped. Keep that round.
                        let spare = n < unsafe { *(ptr(a) as *const i32).add(1) as i64 };
                        let mark = spare.then(|| Region::new(del));
                        let flow = body(m);
                        if let Some(mark) = mark {
                            if flow == Flow::Next && unsafe { len(a) } == n {
                                mark.free();
                            }
                            mark.end();
                        }
                        flow
                    })
                } else { body };
                Box::new(move |m| {
                    let (mut i, z) = (a(m), z(m));
                    // the autorelease pool of the loop, in the region around it, drained every 64 rounds (tn_objc_round)
                    let (op, mut oc) = if pool { (unsafe { tn_objc_loop() }, 0i64) } else { (std::ptr::null_mut(), 0) };
                    let mut mark = if rounds { Region::new(del) } else { Region::NONE };
                    let build_until = period.filter(|p| p.build > 0).map(|p| i + p.build as V);
                    let less = |i: V| if unsigned { (i as u64) < (z as u64) } else { i < z };
                    while less(i) {
                        m.tick(ln);
                        m.put(id, i);
                        // Release the prefix once more before the first retained store.
                        if rounds && period.is_none_or(|p| i <= z - p.keep as V) {
                            if build_until.is_some_and(|last| i <= last) {
                                mark.end();
                                mark = Region::new(del);
                            }
                            mark.free();
                            if pool {
                                unsafe { tn_objc_round(op, &mut oc) };
                            }
                        }
                        match body(m) {
                            Flow::Return => {
                                mark.end();
                                return Flow::Return;
                            }
                            Flow::Break => break,
                            _ => {}
                        }
                        i += 1;
                    }
                    if clean {
                        mark.free();
                    }
                    mark.end();
                    Flow::Next
                })
            }
            SK::Each(_, _, a, body, id) => {
                let ln = s.sp.line as i64;
                let before = self.leaves;
                let clean = self.cleans(None, body);
                let pool = clean && self.facts.objc_body(None, body);
                let t = match &a.ty {
                    Ty::Arr(t) => Some((**t).clone()),
                    _ => None,
                };
                // a value struct: the variable holds a copy, as in compiled code
                let pl = t.as_ref().and_then(|t| plan(self.p, t).filter(|_| matches!(t, Ty::Struct(s) if self.p.structs[*s].by_value)));
                let (x, body, id) = (self.expr(a), self.block(body), *id);
                let body: S = if self.leaves > before { Box::new(move |m| caught(m, &body)) } else { body };
                Box::new(move |m| {
                    let x = x(m);
                    // the autorelease pool of the loop, in the region around it, drained every 64 rounds (tn_objc_round)
                    let (op, mut oc) = if pool { (unsafe { tn_objc_loop() }, 0i64) } else { (std::ptr::null_mut(), 0) };
                    let mark = if clean { Region::new(del) } else { Region::NONE };
                    let mut i = 0;
                    while i < unsafe { len(x) } {
                        m.tick(ln);
                        let mut v = unsafe {
                            match &t {
                                Some(t) => get(t, data(x).add(i as usize * t.size() as usize)),
                                None => *ptr(x).add(4 + i as usize) as V,
                            }
                        };
                        if clean {
                            mark.free();
                            if pool {
                                unsafe { tn_objc_round(op, &mut oc) };
                            }
                        }
                        // after the release: the copy belongs to this round
                        if let Some(pl) = &pl {
                            v = unsafe { copy_plan(pl, ptr(v)) as usize as V };
                        }
                        m.put(id, v);
                        match body(m) {
                            Flow::Return => {
                                mark.end();
                                return Flow::Return;
                            }
                            Flow::Break => break,
                            _ => {}
                        }
                        i += 1;
                    }
                    if clean {
                        mark.free();
                    }
                    mark.end();
                    Flow::Next
                })
            }
            SK::Return(Some(e)) => {
                self.top = e;
                let x = self.expr(e);
                Box::new(move |m| {
                    let v = x(m);
                    if m.pend != Flow::Next {
                        return std::mem::replace(&mut m.pend, Flow::Next);
                    }
                    m.ret = v;
                    Flow::Return
                })
            }
            SK::Return(None) => Box::new(|_| Flow::Return),
            SK::Break => Box::new(|_| Flow::Break),
            SK::Continue => Box::new(|_| Flow::Continue),
            SK::Assert(e) => {
                let ln = s.sp.line as i64;
                if let EK::Bin(op, l, r) = &e.k {
                    if op.is_cmp() {
                        let (op, t, names) = (*op, l.ty.clone(), self.names(&l.ty));
                        let (l, r) = (self.peek(l), self.peek(r));
                        return Box::new(move |m| {
                            let (a, b) = (l(m), r(m));
                            if !cmp(op, &t, a, b) {
                                unsafe { tn_assert_cmp(ln, to_str(&t, a, names), to_str(&t, b, names)) }
                            }
                            Flow::Next
                        });
                    }
                }
                let c = self.expr(e);
                Box::new(move |m| {
                    if c(m) == 0 {
                        fail(8, ln, 0, 0);
                    }
                    Flow::Next
                })
            }
            SK::Match(mt) => {
                let f = self.matching(mt, false);
                Box::new(move |m| f(m).0)
            }
        }
    }

    /// `x.field = r` for a value struct `x`: it lies in an object or an array, and `r` may put another value there. Then the
    /// field of that one is meant, as in compiled code, so `x` is looked up again after `r`. Gives the object, or the item
    /// of an array or a map, that holds `x`, and the offsets from there to `x`. None when `r` cannot do that.
    pub fn value_place<'e>(&self, x: &'e Expr, r: &[Expr]) -> Option<(&'e Expr, Vec<usize>)> {
        let (mut root, mut path) = (x, vec![]);
        while let (EK::Field(y, _, _, i), Some(_)) = (&root.k, self.p.value(&root.ty)) {
            let Ty::Struct(s) = y.ty else { break };
            path.push(self.p.structs[s].at.off[*i] as usize);
            root = y;
        }
        path.reverse();
        let item = matches!(&root.k, EK::Index(..)) && self.p.value(&root.ty).is_some();
        // an object that `r` may delete
        let object = |s: usize| !self.p.structs[s].value && (!path.is_empty() || self.p.mark_at(s, false).is_some());
        (r.iter().any(|x| !x.is_quiet(self.p)) && (item || matches!(root.ty, Ty::Struct(s) if object(s)))).then_some((root, path))
    }

    /// The place of `value_place`: first the two values that find it (an object, or an array or map and its key), then how
    /// they find the value, before `r` and after it.
    fn value_finder(&mut self, (root, path): (&Expr, Vec<usize>), ln: i64) -> (E, Option<E>, impl Fn(V, V) -> P + 'static) {
        let (a, i) = match &root.k {
            EK::Index(a, i) if self.p.value(&root.ty).is_some() => (self.expr(a), Some(self.expr(i))),
            _ => (self.expr(root), None),
        };
        let item = i.is_some();
        let live = if let (Ty::Struct(s), false) = (&root.ty, item) { self.p.mark_at(*s, false) } else { None };
        let live = live.map(|off| (off as usize + 4, root.sp.line as i64));
        let key = match &root.k {
            EK::Index(a, k) if item && matches!(a.ty, Ty::Map(..)) => Some(key_str(&k.ty)),
            _ => None,
        };
        let find = move |a: V, i: V| unsafe {
            let mut p = match key {
                Some(kind) => *(tn_map_at(ptr(a), bits(i), kind, ln) as *const P),
                None if item && cfg!(target_pointer_width = "32") => *(at::<KU32>(a, i, ln) as *const P), // wasm32 (the playground)
                None if item => *(at::<KU64>(a, i, ln) as *const P),
                None => {
                    if let Some((_, ln)) = live.filter(|(at, _)| *(ptr(a).add(*at) as *const i32) < 0) {
                        fail(35, ln, 0, 0);
                    }
                    ptr(a)
                }
            };
            for off in &path {
                p = *(p.add(*off) as *const P);
            }
            p
        };
        (a, i, find)
    }

    /// `root.path.field = r`, see `value_place`.
    fn assign_value(&mut self, place: (&Expr, Vec<usize>), (off, t): (usize, Ty), op: Option<Op>, r: &Expr, ln: i64) -> S {
        let left = matches!(r.k, EK::Match(_));
        let (a, i, find) = self.value_finder(place, ln);
        let new: Box<dyn Fn(&mut M, V) -> V> = match op {
            Some(op) => self.update(op, &t, r, ln),
            None => {
                let v = self.stored(r, &t);
                Box::new(move |m, _| v(m))
            }
        };
        by_kind!(t, K => Box::new(move |m| {
            let (a, i) = (a(m), i.as_ref().map_or(0, |i| i(m)));
            let old = unsafe { K::ld(find(a, i).add(off)) };
            let v = new(m, old);
            if left && m.pend != Flow::Next {
                return std::mem::replace(&mut m.pend, Flow::Next);
            }
            unsafe { K::st(find(a, i).add(off), v) };
            Flow::Next
        }))
    }

    /// A function of the prelude of shaders with an argument that may change what an earlier one reads or where the
    /// first one stores, see `late_change`.
    fn vector_call(&mut self, n: &str, f: usize, args: &[Expr], ln: i64) -> E {
        let stores = ["shader_set_", "shader_put_", "shader_assign_"].iter().any(|x| n.starts_with(x));
        let place = if stores { self.value_place(&args[0], &args[1..]) } else { None };
        if let Some(place) = place {
            let (a, i, find) = self.value_finder(place, ln);
            let rest: Vec<E> = args[1..].iter().map(|x| self.expr(x)).collect();
            return Box::new(move |m| {
                let (a, i) = (a(m), i.as_ref().map_or(0, |i| i(m)));
                find(a, i);
                let mut v = vec![0];
                v.extend(rest.iter().map(|x| x(m)));
                v[0] = find(a, i) as usize as V;
                m.call(f, &v)
            });
        }
        let a: Vec<E> = (0..args.len())
            .map(|k| {
                let x = self.expr(&args[k]);
                let late = args[k + 1..].iter().any(|x| !x.is_quiet(self.p));
                match plan(self.p, &args[k].ty).filter(|_| late && !stores && shared_vector(&args[k])) {
                    Some(pl) => Box::new(move |m: &mut M| unsafe { copy_plan(&pl, ptr(x(m))) as usize as V }) as E,
                    None => x,
                }
            })
            .collect();
        Box::new(move |m| {
            let v: Vec<V> = a.iter().map(|x| x(m)).collect();
            if crate::trace() {
                unsafe { tn_tr_line(ln) };
            }
            m.call(f, &v)
        })
    }

    fn assign(&mut self, l: &Expr, op: Option<Op>, r: &Expr) -> S {
        self.top = r;
        let ln = l.sp.line as i64;
        // a `match` may leave instead of giving a value
        let left = matches!(r.k, EK::Match(_));
        macro_rules! leave {
            ($m:expr) => {
                if left && $m.pend != Flow::Next {
                    return std::mem::replace(&mut $m.pend, Flow::Next);
                }
            };
        }
        match &l.k {
            EK::Var(_, id) if self.own.contains_key(id) => {
                let (id, own) = (*id, self.own[id]);
                let Some(x) = appended(id, op, r) else {
                    let x = self.expr(r);
                    return Box::new(move |m| {
                        let v = x(m);
                        leave!(m);
                        m.put(id, v);
                        m.put(own, 0);
                        Flow::Next
                    });
                };
                // add to the end, in place while nothing else refers to the text
                let parts: Vec<E> = x.iter().map(|x| self.peek(x)).collect();
                Box::new(move |m| {
                    let v: Vec<P> = parts.iter().map(|x| ptr(x(m))).collect();
                    leave!(m);
                    let x = if v.len() == 1 { v[0] } else { unsafe { tn_concat_n(v.as_ptr(), v.len() as i64) } };
                    let s = unsafe { tn_append(ptr(m.var(id)), m.var(own) as i64, x) };
                    m.put(id, s as usize as V);
                    m.put(own, 1);
                    Flow::Next
                })
            }
            EK::Var(_, id) => {
                let id = *id;
                match op {
                    Some(op) if !left => {
                        let ty = if matches!(op, Op::Shl | Op::Shr) { l.ty.val() } else { r.ty.clone() };
                        let x = arith_e(op, &ty, O::Var(id), self.opnd(r, false), ln);
                        Box::new(move |m| {
                            let v = x(m);
                            m.put(id, v);
                            Flow::Next
                        })
                    }
                    Some(op) => {
                        let u = self.update(op, &l.ty, r, ln);
                        Box::new(move |m| {
                            let old = m.var(id);
                            let v = u(m, old);
                            leave!(m);
                            m.put(id, v);
                            Flow::Next
                        })
                    }
                    None => {
                        let x = self.expr(r);
                        Box::new(move |m| {
                            let v = x(m);
                            leave!(m);
                            m.put(id, v);
                            Flow::Next
                        })
                    }
                }
            }
            EK::Field(x, _, _, i) => {
                let Ty::Struct(s) = x.ty else { unreachable!() };
                let (off, t) = (self.p.structs[s].at.off[*i] as usize, self.p.structs[s].tys[*i].clone());
                if let Some(place) = self.value_place(x, std::slice::from_ref(r)) {
                    return self.assign_value(place, (off, t), op, r, ln);
                }
                let x = self.object(x);
                match op {
                    Some(op) => {
                        let u = self.update(op, &t, r, ln);
                        by_kind!(t, K => Box::new(move |m| {
                            let p = unsafe { ptr(x(m)).add(off) };
                            let old = unsafe { K::ld(p) };
                            let v = u(m, old);
                            leave!(m);
                            unsafe { K::st(p, v) };
                            Flow::Next
                        }))
                    }
                    None => {
                        let v = self.stored(r, &t);
                        by_kind!(t, K => Box::new(move |m| {
                            let p = unsafe { ptr(x(m)).add(off) };
                            let v = v(m);
                            leave!(m);
                            unsafe { K::st(p, v) };
                            Flow::Next
                        }))
                    }
                }
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let t = self.p.place(l).clone();
                let ks = key_str(&k.ty);
                let (mv, kv) = (self.expr(a), self.expr(k));
                let (del, ln) = (self.p.deletes_data(&a.ty).is_some(), l.sp.line as i64);
                let made = crate::values::made_key(self.p, a, k, r);
                match op {
                    None if made => {
                        let v = self.stored(r, &t);
                        Box::new(move |m| {
                            let mark = unsafe { tn_mark() };
                            let (mp, k) = (mv(m), kv(m));
                            let v = v(m);
                            leave!(m);
                            unsafe { set_val(&t, tn_map_put_made(ptr(mp), bits(k), mark), v) };
                            Flow::Next
                        })
                    }
                    None => {
                        let v = self.stored(r, &t);
                        Box::new(move |m| {
                            let (mp, k) = (mv(m), kv(m));
                            let v = v(m);
                            leave!(m);
                            if del {
                                unsafe { tn_del_alive(ptr(mp), 1, ln) };
                            }
                            unsafe { set_val(&t, tn_map_put(ptr(mp), bits(k), ks), v) };
                            Flow::Next
                        })
                    }
                    Some(op) => {
                        let simple = r.is_simple();
                        let u = self.update(op, &t, r, ln);
                        let made = made && scalar(&t);
                        Box::new(move |m| {
                            let mark = if made { unsafe { tn_mark() } } else { std::ptr::null_mut() };
                            let (mp, k) = (mv(m), kv(m));
                            let mut p = unsafe { tn_map_at(ptr(mp), bits(k), ks, ln) };
                            let old = unsafe { get_val(&t, p) };
                            let v = u(m, old);
                            leave!(m);
                            if !simple {
                                p = unsafe { tn_map_at(ptr(mp), bits(k), ks, ln) };
                            }
                            unsafe { set_val(&t, p, v) };
                            if made {
                                unsafe { tn_release(mark) }; // the key was there
                            }
                            Flow::Next
                        })
                    }
                }
            }
            EK::Index(a, i) => {
                let t = self.p.place(l).clone();
                let (av, iv) = (self.opnd(a, false).boxed(), self.opnd(i, false).boxed());
                match op {
                    None => {
                        let v = self.stored(r, &t);
                        by_kind!(t, K => Box::new(move |m| {
                            let (a, i) = (av(m), iv(m));
                            let v = v(m);
                            leave!(m);
                            unsafe { K::st(at::<K>(a, i, ln), v) };
                            Flow::Next
                        }))
                    }
                    Some(op) => {
                        let simple = r.is_simple();
                        let u = self.update(op, &t, r, ln);
                        by_kind!(t, K => Box::new(move |m| {
                            let (a, i) = (av(m), iv(m));
                            let mut p = unsafe { at::<K>(a, i, ln) };
                            let old = unsafe { K::ld(p) };
                            let v = u(m, old);
                            leave!(m);
                            if !simple {
                                p = unsafe { at::<K>(a, i, ln) };
                            }
                            unsafe { K::st(p, v) };
                            Flow::Next
                        }))
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    /// A `match`; gives what happened and, when `value`, the value of the arm that ran.
    fn matching(&mut self, mt: &Match, _value: bool) -> Box<dyn Fn(&mut M) -> (Flow, V)> {
        let on = self.expr(&mt.on);
        struct Arm {
            binds: Vec<(Ty, usize, usize)>,
            body: S,
            value: Option<E>,
        }
        let mut arms = vec![];
        for a in &mt.arms {
            let mut binds = vec![];
            for (i, id) in &a.binds {
                let Ty::Enum(e, _) = mt.on.ty else { unreachable!() };
                let Key::Int(k) = a.keys[0] else { unreachable!() };
                let of = &self.p.enums[e].variants[k as usize];
                binds.push((of.tys[*i].clone(), of.at.off[*i] as usize, *id));
            }
            let body = self.block(&a.body);
            let value = a.value.as_ref().map(|v| self.expr(v));
            arms.push(Arm { binds, body, value });
        }
        // which arm to take
        let pick: Box<dyn Fn(V) -> usize> = if mt.on.ty == Ty::Str {
            let mut tests: Vec<(Option<P>, usize)> = vec![];
            for (n, a) in mt.arms.iter().enumerate() {
                if a.rest {
                    tests.push((None, n));
                    break;
                }
                for k in &a.keys {
                    let Key::Str(s) = k else { unreachable!() };
                    tests.push((Some(ptr(self.lit(s))), n));
                }
            }
            let last = mt.arms.len() - 1;
            Box::new(move |x| {
                for (k, n) in &tests {
                    match k {
                        None => return *n,
                        Some(k) if unsafe { tn_streq(ptr(x), *k) } != 0 => return *n,
                        _ => {}
                    }
                }
                last
            })
        } else {
            let last = mt.arms.iter().position(|a| a.rest).unwrap_or(mt.arms.len() - 1);
            let mut keys: Vec<(i64, usize)> = vec![];
            for (n, a) in mt.arms.iter().enumerate().filter(|x| x.0 != last) {
                for k in &a.keys {
                    let Key::Int(k) = k else { unreachable!() };
                    keys.push((*k, n));
                }
            }
            let boxed = matches!(mt.on.ty, Ty::Enum(_, 0));
            let tag = move |x: V| if boxed { unsafe { *(ptr(x) as *const i32) as i64 } } else { x as i64 };
            if keys.len() > 8 {
                let table: HashMap<i64, usize> = keys.into_iter().collect();
                Box::new(move |x| *table.get(&tag(x)).unwrap_or(&last))
            } else {
                Box::new(move |x| {
                    let t = tag(x);
                    keys.iter().find(|k| k.0 == t).map_or(last, |k| k.1)
                })
            }
        };
        Box::new(move |m| {
            let x = on(m);
            let a = &arms[pick(x)];
            for (t, off, id) in &a.binds {
                let v = unsafe { get(t, ptr(x).add(*off)) };
                m.put(*id, v);
            }
            let f = (a.body)(m);
            if f != Flow::Next {
                return (f, 0);
            }
            match &a.value {
                Some(v) => (Flow::Next, v(m)),
                None => (Flow::Next, 0),
            }
        })
    }

    fn expr(&mut self, e: &Expr) -> E {
        let ln = e.sp.line as i64;
        let ty = e.ty.clone();
        match &e.k {
            EK::Int(v) => {
                let v = match e.ty {
                    Ty::Int => *v as i32 as V,
                    Ty::Long => *v as i64 as V,
                    Ty::U64 => *v as u64 as V,
                    _ => *v,
                };
                Box::new(move |_| v)
            }
            EK::Widen(x) => self.expr(x),
            EK::Float(v) => {
                let v = fv(*v);
                Box::new(move |_| v)
            }
            EK::Bool(v) => {
                let v = *v as V;
                Box::new(move |_| v)
            }
            EK::Str(s) => {
                let v = self.lit(s);
                Box::new(move |_| v)
            }
            EK::Variant(_, v, _) if e.ty.is_plain_enum() => {
                let v = *v as V;
                Box::new(move |_| v)
            }
            EK::Variant(_, v, a) if a.is_empty() => {
                let v = self.tag(*v);
                Box::new(move |_| v)
            }
            EK::Variant(i, v, args) if self.p.boxed_in(*i, *v) => {
                let Ty::Struct(s) = self.p.enums[*i].variants[*v].tys[0] else { unreachable!() };
                let (x, off) = (self.expr(&args[0]), self.p.mark_at(s, false).unwrap());
                Box::new(move |m| {
                    let p = ptr(x(m));
                    unsafe { tn_some(std::ptr::null_mut(), p, off) as usize as V }
                })
            }
            EK::Variant(i, v, args) => {
                let of = &self.p.enums[*i].variants[*v];
                let (tys, offs, size, tag) = (of.tys.clone(), of.at.off.clone(), of.at.size, *v as i32);
                let vs: Vec<E> = args.iter().zip(&tys).map(|(x, t)| self.stored(x, t)).collect();
                Box::new(move |m| {
                    let mut vals = [0 as V; 8];
                    let at = m.stack.len();
                    for (k, x) in vs.iter().enumerate() {
                        let v = x(m);
                        if k < 8 {
                            vals[k] = v;
                        } else {
                            m.stack.push(v);
                        }
                    }
                    unsafe {
                        let p = tn_alloc(size);
                        *(p as *mut i32) = tag;
                        for k in 0..vs.len() {
                            set(&tys[k], p.add(offs[k] as usize), if k < 8 { vals[k] } else { m.stack[at + k - 8] });
                        }
                        m.stack.truncate(at);
                        p as usize as V
                    }
                })
            }
            EK::Match(mt) if std::ptr::eq(e, self.top) => {
                // the whole value of a statement, which checks `pend`
                let f = self.matching(mt, true);
                Box::new(move |m| {
                    let (fl, v) = f(m);
                    if fl != Flow::Next {
                        m.pend = fl;
                    }
                    v
                })
            }
            EK::Match(mt) => {
                // inside an expression, as `x?` becomes: leaving unwinds to the loop or call around it
                let f = self.matching(mt, true);
                self.leaves += 1;
                Box::new(move |m| {
                    let (fl, v) = f(m);
                    if fl != Flow::Next {
                        leave(fl);
                    }
                    v
                })
            }
            EK::Var(_, id) => {
                let id = *id;
                match self.own.get(&id) {
                    // the text may be kept, so it must not change any more
                    Some(own) => {
                        let own = *own;
                        Box::new(move |m| {
                            m.put(own, 0);
                            m.var(id)
                        })
                    }
                    None => Box::new(move |m| m.var(id)),
                }
            }
            EK::Neg(x) => {
                let xv = self.expr(x);
                match ty {
                    Ty::Float | Ty::F32 => Box::new(move |m| fv(-fl(xv(m)))),
                    Ty::Int => Box::new(move |m| match (xv(m) as i32).checked_neg() {
                        Some(v) => v as V,
                        None => fail(OVERFLOW, ln, 0, 0),
                    }),
                    _ => Box::new(move |m| norm(&ty, xv(m).wrapping_neg())),
                }
            }
            EK::Not(x) => {
                let x = self.expr(x);
                Box::new(move |m| (x(m) == 0) as V)
            }
            EK::Inv(x) => {
                let x = self.expr(x);
                Box::new(move |m| norm(&ty, !x(m)))
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let (l, r) = (self.expr(l), self.expr(r));
                if *op == Op::And {
                    Box::new(move |m| if l(m) != 0 { r(m) } else { 0 })
                } else {
                    Box::new(move |m| if l(m) != 0 { 1 } else { r(m) })
                }
            }
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                let mut v = vec![];
                chain(e, &mut v);
                let parts: Vec<E> = v.iter().map(|x| self.peek(x)).collect();
                Box::new(move |m| {
                    if parts.len() == 2 {
                        let (a, b) = (parts[0](m), parts[1](m));
                        return unsafe { tn_concat(ptr(a), ptr(b)) } as usize as V;
                    }
                    // the parts on the stack, or in memory of the runtime, which a runtime error frees with the rest
                    unsafe {
                        let mut few = [std::ptr::null_mut::<u8>(); 8];
                        let v = if parts.len() <= 8 { few.as_mut_ptr() } else { tn_alloc(8 * parts.len() as i64) as *mut P };
                        for (k, x) in parts.iter().enumerate() {
                            *v.add(k) = ptr(x(m));
                        }
                        tn_concat_n(v, parts.len() as i64) as usize as V
                    }
                })
            }
            EK::Bin(op, l, r) => {
                let (op, lt) = (*op, l.ty.clone());
                let (l, r) = (self.opnd(l, true), self.opnd(r, true));
                if op.is_cmp() {
                    return cmp_e(op, &lt, l, r);
                }
                arith_e(op, &ty, l, r, ln)
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let (a, i) = (self.peek(a), self.expr(i));
                Box::new(move |m| {
                    let (s, i) = (a(m), i(m));
                    let n = unsafe { len(s) };
                    if i < 0 || i >= n as V {
                        fail(1, ln, i as i64, n);
                    }
                    unsafe { *ptr(s).add(4 + i as usize) as V }
                })
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let (t, ks) = (self.p.place(e).clone(), key_str(&k.ty));
                let (a, k) = (self.expr(a), self.expr(k));
                Box::new(move |m| {
                    let (mp, k) = (a(m), k(m));
                    unsafe { get_val(&t, tn_map_at(ptr(mp), bits(k), ks, ln)) }
                })
            }
            EK::Map(v) => {
                let Ty::Map(kt, vt) = &e.ty else { unreachable!() };
                let (ks, vt) = (key_str(kt), (**vt).clone());
                let vs: Vec<(E, E)> = v.iter().map(|(k, x)| (self.expr(k), self.stored(x, &vt))).collect();
                let del = self.p.deletes_data(&e.ty);
                Box::new(move |m| {
                    let kv: Vec<(V, V)> = vs.iter().map(|(k, x)| (k(m), x(m))).collect();
                    unsafe {
                        let mp = match del {
                            Some(kind) => tn_del_map_new(std::ptr::null_mut(), kv.len() as i64, kind),
                            None => tn_map_new(kv.len() as i64),
                        };
                        for (k, v) in kv {
                            set_val(&vt, tn_map_put(mp, bits(k), ks), v);
                        }
                        mp as usize as V
                    }
                })
            }
            EK::Func(_) | EK::Fun(..) | EK::Known | EK::Huge(_) | EK::Fmt(_) | EK::Generic(..) => unreachable!(),
            // a function value: the index of the function, then the captured values, as in machine code
            EK::Closure(f, caps) if caps.is_empty() => {
                let at = self.keep(Arc::from([*f as u64]));
                Box::new(move |_| at)
            }
            EK::Closure(f, caps) => {
                let (f, env) = (*f as u64, self.p.funcs[*f].env.clone());
                let vs: Vec<(Ty, usize, E)> = caps.iter().enumerate().map(|(i, x)| (x.ty.clone(), env.off[i] as usize, self.expr(x))).collect();
                Box::new(move |m| unsafe {
                    let p = tn_alloc(env.size);
                    *(p as *mut u64) = f;
                    for (t, off, x) in &vs {
                        let v = x(m);
                        set(t, p.add(*off), v);
                    }
                    p as usize as V
                })
            }
            EK::Cap(x, off) => {
                let (x, off, t) = (self.expr(x), *off as usize, e.ty.clone());
                Box::new(move |m| unsafe { get(&t, ptr(x(m)).add(off)) })
            }
            EK::CallFn(g, args) => {
                let g = self.expr(g);
                let a: Vec<E> = args.iter().map(|x| self.expr(x)).collect();
                let tr = crate::trace();
                Box::new(move |m| {
                    let c = g(m);
                    let at = m.stack.len();
                    m.stack.push(c);
                    m.push_all(&a);
                    let f = unsafe { *(ptr(c) as *const u64) } as usize;
                    if tr {
                        unsafe { tn_tr_line(ln) };
                    }
                    m.call_top(f, at)
                })
            }
            EK::Index(a, i) => {
                let t = self.p.place(e).clone();
                let (a, i) = (self.opnd(a, false), self.opnd(i, false));
                by_kind!(t, K => load_item::<K>(a, i, ln))
            }
            EK::Field(x, _, _, i) => {
                let Ty::Struct(s) = x.ty else { unreachable!() };
                let (off, t) = (self.p.structs[s].at.off[*i] as usize, self.p.structs[s].tys[*i].clone());
                let x = if self.p.structs[s].del { O::E(self.object(x)) } else { self.opnd(x, false) };
                by_kind!(t, K => load_field::<K>(x, off))
            }
            EK::Array(v) => {
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                let t = (**t).clone();
                let vs: Vec<E> = v.iter().map(|x| self.stored(x, &t)).collect();
                let del = self.p.deletes_data(&e.ty);
                Box::new(move |m| {
                    let at = m.push_all(&vs);
                    unsafe {
                        let a = match del {
                            Some(kind) => tn_del_arr_new(std::ptr::null_mut(), vs.len() as i64, t.size(), kind, ln),
                            None => tn_arr_new(vs.len() as i64, t.size(), ln),
                        };
                        let d = data(a as usize as V);
                        for (k, v) in m.stack[at..].iter().enumerate() {
                            set(&t, d.add(k * t.size() as usize), *v);
                        }
                        m.stack.truncate(at);
                        a as usize as V
                    }
                })
            }
            EK::Struct(_, inits) => {
                let Ty::Struct(s) = e.ty else { unreachable!() };
                let of = &self.p.structs[s];
                let (size, tys, offs) = (of.at.size.max(8), of.tys.clone(), of.at.off.clone());
                let (del, kind) = (self.p.mark_at(s, false), s as i64);
                let vs: Vec<(usize, E)> = inits.iter().map(|i| (i.idx, self.stored(&i.val, &tys[i.idx]))).collect();
                Box::new(move |m| {
                    // values past the 16th wait on the stack (see push_all)
                    let mut vals = [0 as V; 16];
                    let at = m.stack.len();
                    for (k, (_, x)) in vs.iter().enumerate() {
                        let v = x(m);
                        if k < 16 {
                            vals[k] = v;
                        } else {
                            m.stack.push(v);
                        }
                    }
                    unsafe {
                        let p = match del {
                            Some(off) => tn_del_new(std::ptr::null_mut(), off, kind),
                            None => tn_alloc(size),
                        };
                        for (k, (i, _)) in vs.iter().enumerate() {
                            set(&tys[*i], p.add(offs[*i] as usize), if k < 16 { vals[k] } else { m.stack[at + k - 16] });
                        }
                        m.stack.truncate(at);
                        p as usize as V
                    }
                })
            }
            EK::Call(_, _, _, Callee::User(f)) if self.deny.funcs.contains_key(f) => {
                let cap = self.deny.funcs[f];
                Box::new(move |_| fail(27, ln, cap, 0))
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].ext.is_some() => {
                // as machine code does: a value that does not fit is reported on the line of the call
                let x = self.p.funcs[*f].ext.clone().unwrap();
                let addr = symbol(&x.sym);
                let r = c_ret(self.p, &x);
                let a: Vec<E> = args.iter().map(|x| self.expr(x)).collect();
                Box::new(move |m| {
                    let mut v = [0 as V; 16]; // at most 8 integers and 8 floats, see prepare
                    for (k, e) in a.iter().enumerate() {
                        v[k] = e(m);
                    }
                    call_c(&x, addr, &v[..a.len()], ln, r.as_deref())
                })
            }
            EK::Call(n, _, args, Callee::User(f)) if late_change(self.p, *f, args) => self.vector_call(n, *f, args, ln),
            EK::Call(_, _, args, Callee::User(f)) if crate::trace() => {
                // the same, with the line of the call for traces
                let f = *f;
                let a: Vec<E> = args.iter().map(|x| self.expr(x)).collect();
                Box::new(move |m| {
                    let v: Vec<V> = a.iter().map(|x| x(m)).collect();
                    unsafe { tn_tr_line(ln) };
                    m.call(f, &v)
                })
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                let f = *f;
                let a: Vec<E> = args.iter().map(|x| self.expr(x)).collect();
                match a.len() {
                    0 => Box::new(move |m| m.call(f, &[])),
                    1 => {
                        let x = a.into_iter().next().unwrap();
                        Box::new(move |m| {
                            let v = x(m);
                            m.call(f, &[v])
                        })
                    }
                    2 => {
                        let mut it = a.into_iter();
                        let (x, y) = (it.next().unwrap(), it.next().unwrap());
                        Box::new(move |m| {
                            let v = [x(m), y(m)];
                            m.call(f, &v)
                        })
                    }
                    _ => Box::new(move |m| {
                        let at = m.push_all(&a);
                        m.call_top(f, at)
                    }),
                }
            }
            // the copy of a value struct (values::copies)
            EK::Call(_, _, args, Callee::Builtin(B::Copy)) if matches!(e.ty, Ty::Struct(_)) => {
                let (pl, x) = (plan(self.p, &e.ty).unwrap(), self.expr(&args[0]));
                Box::new(move |m| unsafe { copy_plan(&pl, ptr(x(m))) as usize as V })
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                let x = match matches!(args.get(1), Some(Expr { k: EK::Fun(..), .. })) {
                    true => self.with_fun(*b, &args[0], &args[1], &e.ty, ln),
                    false => self.builtin(*b, args, &e.ty, ln),
                };
                // new arrays and maps of value structs hold copies of their own
                match (b, &e.ty) {
                    (B::Copy, Ty::Map(_, t)) if plan(self.p, t).is_some() => {
                        let pl = plan(self.p, t).unwrap();
                        Box::new(move |m| {
                            let a = x(m);
                            unsafe {
                                for k in 0.. {
                                    let at = tn_map_nth_val(ptr(a), k);
                                    if at.is_null() { break; }
                                    *at = copy_plan(&pl, *at);
                                }
                            }
                            a
                        })
                    }
                    (B::Copy | B::Slice | B::Filter | B::Array, Ty::Arr(t)) if plan(self.p, t).is_some() => {
                        let pl = plan(self.p, t).unwrap();
                        Box::new(move |m| {
                            let a = x(m);
                            unsafe {
                                for k in 0..len(a) as usize {
                                    let at = (data(a) as *mut P).add(k);
                                    *at = copy_plan(&pl, *at);
                                }
                            }
                            a
                        })
                    }
                    _ => x,
                }
            }
            EK::Call(..) => unreachable!(),
        }
    }

    /// A built-in with an inline function, as a loop over the array `a`.
    fn with_fun(&mut self, b: B, a: &Expr, f: &Expr, ty: &Ty, ln: i64) -> E {
        let EK::Fun(ps, body) = &f.k else { unreachable!() };
        let Ty::Arr(t) = &a.ty else { unreachable!() };
        let t = (**t).clone();
        let size = t.size();
        let x = self.expr(a);
        if ps.len() == 2 {
            // sort_by with (a, b) => bool: the runtime gives the pairs to compare
            let (p0, p1) = (ps[0].2, ps[1].2);
            let body = self.expr(body);
            return Box::new(move |m| unsafe {
                let q = tn_sorter_new(ptr(x(m)), size);
                let mut yes = 0;
                while tn_sorter_next(q, yes) != 0 {
                    m.put(p0, get(&t, *(q as *const P)));
                    m.put(p1, get(&t, *(q as *const P).add(1)));
                    yes = (body(m) != 0) as i64;
                }
                0
            });
        }
        let rt = body.ty.clone();
        let out_t = match (b, ty) {
            (B::Filter, _) => t.clone(),
            (B::Map, Ty::Arr(t)) => (**t).clone(),
            _ => rt.clone(),
        };
        let info = self.facts.expr(body);
        let clean = info.pure && info.makes && scalar(&rt);
        let del = self.p.has_delete();
        let var = ps[0].2;
        let body = if b == B::Map { self.stored(body, &out_t) } else { self.expr(body) };
        let sum_t = if b == B::Count { Ty::Long } else { ty.clone() };
        let (out_size, kind) = (out_t.size(), rt.kind());
        Box::new(move |m| unsafe {
            let x = x(m);
            let out = if matches!(b, B::Map | B::Filter | B::SortBy) {
                let o = tn_arr_new(len(x), out_size, ln) as usize as V;
                *(ptr(o) as *mut i32) = 0;
                o
            } else {
                0
            };
            let mut acc: V = match b {
                B::Sum if rt.is_float() => fv(0.0),
                B::All => 1,
                _ => 0,
            };
            let mark = if clean { Region::new(del) } else { Region::NONE };
            let mut i = 0;
            while i < len(x) {
                let item = get(&t, data(x).add(i as usize * size as usize));
                m.put(var, item);
                if clean {
                    mark.free();
                }
                let r = body(m);
                match b {
                    B::Map | B::SortBy => push(out, &out_t, r),
                    B::Filter => {
                        if r != 0 {
                            push(out, &t, item)
                        }
                    }
                    B::Any => {
                        if r != 0 {
                            acc = 1;
                            break;
                        }
                    }
                    B::All => {
                        if r == 0 {
                            acc = 0;
                            break;
                        }
                    }
                    _ => acc = arith(Op::Add, &sum_t, acc, r, ln),
                }
                i += 1;
            }
            if clean {
                mark.free();
            }
            mark.end();
            match b {
                B::SortBy => {
                    tn_sort_keys(ptr(x), size, ptr(out), kind);
                    0
                }
                B::Map | B::Filter => out,
                B::Count => acc as i32 as V,
                _ => acc,
            }
        })
    }

    fn builtin(&mut self, b: B, args: &[Expr], ty: &Ty, ln: i64) -> E {
        if let Some(cap) = self.deny.builtin(b) {
            return Box::new(move |_| fail(27, ln, cap, 0));
        }
        let a: Vec<E> = args
            .iter()
            .enumerate()
            .map(|(i, x)| match x.k {
                EK::Func(_) => Box::new(|_: &mut M| 0),
                _ if only_reads(b, i, args) => self.peek(x),
                _ => self.expr(x),
            })
            .collect();
        let t0 = args.first().map(|x| x.ty.clone()).unwrap_or(Ty::Void);
        let item = match &t0 {
            Ty::Arr(t) => (**t).clone(),
            _ => Ty::Void,
        };
        let ty = ty.clone();
        let mut it = a.into_iter();
        let mut next = move || it.next().unwrap();
        // closures of one, two and three arguments
        macro_rules! one {
            (|$x:ident| $body:expr) => {{
                let f0 = next();
                Box::new(move |m: &mut M| {
                    let $x = f0(m);
                    #[allow(unused_unsafe)]
                    unsafe {
                        $body
                    }
                })
            }};
        }
        macro_rules! two {
            (|$x:ident, $y:ident| $body:expr) => {{
                let (f0, f1) = (next(), next());
                Box::new(move |m: &mut M| {
                    let $x = f0(m);
                    let $y = f1(m);
                    #[allow(unused_unsafe)]
                    unsafe {
                        $body
                    }
                })
            }};
        }
        macro_rules! three {
            (|$x:ident, $y:ident, $z:ident| $body:expr) => {{
                let (f0, f1, f2) = (next(), next(), next());
                Box::new(move |m: &mut M| {
                    let $x = f0(m);
                    let $y = f1(m);
                    let $z = f2(m);
                    #[allow(unused_unsafe)]
                    unsafe {
                        $body
                    }
                })
            }};
        }
        let p = |x: P| x as usize as V;
        let names = self.names(&t0);
        if b == B::Conc {
            // spec/concurrency.md: the operation, then up to four ints and addresses
            let fs: Vec<E> = (0..args.len()).map(|_| next()).collect();
            let truth = ty == Ty::Bool;
            return Box::new(move |m: &mut M| {
                let mut v = [0i64; 5];
                for (k, f) in fs.iter().enumerate() {
                    v[k] = f(m) as i64;
                }
                let r = unsafe { tn_conc(v[0], v[1], v[2], v[3], v[4]) };
                if truth { (r != 0) as V } else { r as V }
            });
        }
        match b {
            B::Print => match t0 {
                Ty::Int | Ty::Long => one!(|x| {
                    tn_print_int(x as i64);
                    0
                }),
                Ty::U64 => one!(|x| {
                    tn_print_u64(x as u64);
                    0
                }),
                Ty::Float => one!(|x| {
                    tn_print_float(fl(x));
                    0
                }),
                Ty::F32 => one!(|x| {
                    tn_print_f32(fl(x) as f32);
                    0
                }),
                Ty::Bool => one!(|x| {
                    tn_print_bool(x as i64);
                    0
                }),
                _ => one!(|x| {
                    tn_print(to_str(&t0, x, names));
                    0
                }),
            },
            B::Str => one!(|x| p(to_str(&t0, x, names))),
            B::Len => one!(|x| len(x) as V),
            B::Push => {
                let ln1 = args[1].sp.line as i64;
                let del = self.p.deletes_data(&args[0].ty).is_some();
                two!(|a, x| {
                    if item.small() {
                        fit(&item, x, ln1);
                    }
                    if del {
                        tn_del_alive(ptr(a), 0, ln);
                    }
                    push(a, &item, x);
                    0
                })
            }
            B::Pop => one!(|a| {
                let n = len(a);
                if n == 0 {
                    fail(4, ln, 0, 0);
                }
                *(ptr(a) as *mut i32) = n as i32 - 1;
                get(&item, data(a).add((n as usize - 1) * item.size() as usize))
            }),
            B::Array => {
                let Ty::Arr(t) = &ty else { unreachable!() };
                let t = (**t).clone();
                let ln1 = args[1].sp.line as i64;
                let del = self.p.deletes_data(&ty);
                two!(|n, x| {
                    if t.small() {
                        fit(&t, x, ln1);
                    }
                    let mut buf = [0u8; 16];
                    set(&t, buf.as_mut_ptr(), x);
                    p(match del {
                        Some(kind) => tn_del_arr_fill(n as i64, buf.as_ptr(), t.size(), kind, ln),
                        None => tn_arr_fill(n as i64, buf.as_ptr(), t.size(), ln),
                    })
                })
            }
            // a bool is 1 or 0
            B::Int | B::Long | B::U64 if t0 == Ty::Bool => one!(|x| (x != 0) as V),
            B::Float | B::F32 if t0 == Ty::Bool => one!(|x| fv((x != 0) as i64 as f64)),
            B::Int | B::Long if t0.is_float() => {
                if ty == Ty::Int {
                    one!(|x| fl(x) as i32 as V)
                } else {
                    one!(|x| fl(x) as i64 as V)
                }
            }
            B::U64 if t0.is_float() => one!(|x| fl(x) as u64 as V),
            // an f32 is kept as the f64 of the same value
            B::Float | B::F32 if t0.is_float() => {
                if b == B::F32 {
                    one!(|x| fv(fl(x) as f32 as f64))
                } else {
                    one!(|x| x)
                }
            }
            B::F32 if t0 == Ty::I128 => one!(|x| fv(tn_i128_f32(x) as f64)),
            B::F32 if t0 == Ty::U128 => one!(|x| fv(tn_u128_f32(x as u128) as f64)),
            B::F32 if t0 == Ty::U64 => one!(|x| fv(x as u64 as f32 as f64)),
            B::F32 if t0.is_integer() => one!(|x| fv(x as i64 as f32 as f64)),
            B::F32 if t0 == Ty::Str => one!(|x| fv(tn_parse_f32(ptr(x), ln) as f64)),
            B::F32 => unreachable!(),
            B::Float if t0 == Ty::I128 => one!(|x| fv(tn_i128_f(x))),
            B::Float if t0 == Ty::U128 => one!(|x| fv(tn_u128_f(x as u128))),
            B::I128 if t0 == Ty::Str => one!(|x| tn_parse_i128(ptr(x), ln)),
            B::U128 if t0 == Ty::Str => one!(|x| tn_parse_u128(ptr(x), ln) as V),
            B::I128 if t0.is_float() => one!(|x| fl(x) as i128),
            B::U128 if t0.is_float() => one!(|x| fl(x) as u128 as V),
            B::I128 | B::U128 => one!(|x| x),
            B::U64 if t0.is_128() => one!(|x| x as u64 as V),
            B::Int | B::Long if t0.is_128() => {
                let unsigned = t0 == Ty::U128;
                one!(|x| {
                    let v = norm(&ty, x);
                    let neg = x < 0;
                    if v != x || (unsigned && neg) {
                        tn_no_fit(x as u128, if unsigned { 0 } else { neg as i64 }, ty.kind(), ln)
                    }
                    v
                })
            }
            B::Float if t0 == Ty::U64 => one!(|x| fv(x as u64 as f64)),
            B::Float if t0.is_integer() => one!(|x| fv(x as i64 as f64)),
            B::Float if t0 == Ty::Str => one!(|x| fv(tn_parse_float(ptr(x), ln))),
            B::Int | B::Long | B::U64 if t0 == Ty::Str => {
                let k = text_type(b);
                one!(|x| norm(&ty, tn_parse_int(ptr(x), k, ln) as V))
            }
            B::Int if t0 != Ty::Int => {
                if t0 == Ty::U64 {
                    one!(|x| {
                        if x as u64 > i32::MAX as u64 {
                            fail(117, ln, x as i64, ty.kind());
                        }
                        x as i32 as V
                    })
                } else {
                    one!(|x| {
                        fit(&Ty::Int, x, ln);
                        x as i32 as V
                    })
                }
            }
            B::Int | B::Long | B::U64 | B::Float => one!(|x| norm(&ty, x)),
            // one rounding to f32 after the f64 square root gives the f32 square root
            B::Sqrt if ty == Ty::F32 => one!(|x| fv((fl(x) as f32).sqrt() as f64)),
            B::Sqrt => one!(|x| fv(fl(x).sqrt())),
            B::Floor => one!(|x| fv(fl(x).floor())),
            B::Slice => {
                // a[i..] has no end
                let open = args.len() == 2;
                let size = item.size();
                let (f0, f1) = (next(), next());
                let f2: E = if open { Box::new(|_| i64::MAX as V) } else { next() };
                let arr = matches!(t0, Ty::Arr(_));
                let kind = self.p.deletes_data(&ty).unwrap_or(-1);
                Box::new(move |m: &mut M| {
                    let (s, x, y) = (f0(m), f1(m) as i64, f2(m) as i64);
                    unsafe { p(if arr { tn_arr_slice(ptr(s), x, y, size, kind, ln) } else { tn_slice(ptr(s), x, y, ln) }) }
                })
            }
            B::Insert => {
                let ln2 = args[2].sp.line as i64;
                let del = self.p.deletes_data(&args[0].ty).is_some();
                three!(|a, i, x| {
                    if item.small() {
                        fit(&item, x, ln2);
                    }
                    if del {
                        tn_del_alive(ptr(a), 0, ln);
                    }
                    set(&item, tn_insert(ptr(a), i as i64, item.size(), ln), x);
                    0
                })
            }
            B::Remove if matches!(t0, Ty::Arr(_)) => two!(|a, i| {
                let n = len(a);
                if i < 0 || i >= n as V {
                    fail(1, ln, i as i64, n);
                }
                let v = get(&item, data(a).add(i as usize * item.size() as usize));
                tn_remove_at(ptr(a), i as i64, item.size());
                v
            }),
            B::Find if matches!(t0, Ty::Arr(_)) => match &item {
                t if t.is_128() => two!(|a, x| tn_index_i128(ptr(a), x) as V),
                t => {
                    let k = t.kind();
                    two!(|a, x| tn_index(ptr(a), bits(x), k) as V)
                }
            },
            B::Chr => one!(|c| p(tn_chr(c as i64, ln))),
            B::Hash => {
                let s = (t0 == Ty::Str) as i64;
                one!(|x| tn_hash64(bits(x), s) as V)
            }
            B::Args => Box::new(move |_| unsafe { p(tn_args()) }),
            B::Globals => {
                let Ty::Struct(s) = ty else { unreachable!() };
                let n = self.p.structs[s].at.size;
                Box::new(move |_| unsafe { p(tn_globals(n)) })
            }
            B::ReadInput => Box::new(move |_| unsafe { p(tn_read_input(ln)) }),
            B::ReadFile => one!(|x| p(tn_read_file(ptr(x), ln))),
            B::FileExists => one!(|x| (tn_file_exists(ptr(x), ln) != 0) as V),
            B::IsInt | B::IsLong => {
                let k = text_type(b);
                one!(|x| (tn_is_int(ptr(x), k) != 0) as V)
            }
            B::IsFloat => one!(|x| (tn_is_float(ptr(x), ln) != 0) as V),
            B::WriteFile => two!(|x, y| {
                tn_write_file(ptr(x), ptr(y), ln);
                0
            }),
            B::Snap => three!(|x, y, z| {
                tn_snap(ptr(x), ptr(y), ptr(z), ln);
                0
            }),
            B::Exit => one!(|c| {
                tn_exit(c as i64, ln);
                0
            }),
            B::Conc => unreachable!(),
            B::Unhandled => one!(|x| {
                tn_unhandled(ptr(x), ln);
                0
            }),
            B::Contract => two!(|x, at| {
                tn_contract(ptr(x), ln, at as i64);
                0
            }),
            B::CallLine => Box::new(|_| unsafe { tn_call_take() } as V),
            B::Line => two!(|l, x| {
                tn_call_at(l as i64);
                x
            }),
            B::Wrap => {
                let t = wrap_to(&args[1]);
                one!(|x| low_bits(&t, x))
            }
            B::Checked => {
                let EK::Int(op) = args[0].k else { unreachable!() };
                let from = args[1].ty.clone();
                if args.len() == 3 {
                    three!(|_o, x, y| checked(op, &from, &ty, x, y, ln))
                } else {
                    two!(|_o, x| checked(op, &from, &ty, x, 0, ln))
                }
            }
            B::Abs if ty.is_float() => one!(|x| fv(fl(x).abs())),
            B::Abs if ty == Ty::Int => one!(|x| match (x as i32).checked_abs() {
                Some(v) => v as V,
                None => fail(OVERFLOW, ln, 0, 0),
            }),
            B::Abs => one!(|x| norm(&ty, x.wrapping_abs())),
            B::Sum | B::Min | B::Max if args.len() == 1 => {
                let (op, kind) = (fold_op(b), item.kind());
                match item {
                    Ty::I128 => one!(|a| tn_fold_i128(ptr(a), op, ln)),
                    Ty::U128 => one!(|a| tn_fold_u128(ptr(a), op, ln) as V),
                    _ => one!(|a| {
                        let r = tn_fold(ptr(a), op, kind, ln);
                        if ty.is_float() {
                            r as u64 as V
                        } else {
                            norm(&ty, r as V)
                        }
                    }),
                }
            }
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum => unreachable!(),
            B::Range => two!(|x, y| p(tn_range(x as i64, y as i64, ln))),
            B::Reverse => {
                let size = item.size();
                one!(|a| {
                    tn_reverse(ptr(a), size);
                    0
                })
            }
            B::Unique => {
                let Ty::Arr(t) = &ty else { unreachable!() };
                let k = t.kind();
                one!(|a| p(tn_unique(ptr(a), k, ln)))
            }
            B::Contains => match &t0 {
                Ty::Arr(t) if t.is_128() => two!(|a, x| (tn_index_i128(ptr(a), x) >= 0) as V),
                Ty::Arr(t) => {
                    let k = t.kind();
                    two!(|a, x| (tn_index(ptr(a), bits(x), k) >= 0) as V)
                }
                _ => two!(|a, x| (tn_find(ptr(a), ptr(x)) >= 0) as V),
            },
            B::StartsWith => two!(|a, x| (tn_starts(ptr(a), ptr(x)) != 0) as V),
            B::EndsWith => two!(|a, x| (tn_ends(ptr(a), ptr(x)) != 0) as V),
            B::Replace => three!(|s, x, y| p(tn_replace(ptr(s), ptr(x), ptr(y), ln))),
            B::Trim => one!(|s| p(tn_strip(ptr(s)))),
            B::Upper | B::Lower => {
                let up = (b == B::Upper) as i64;
                one!(|s| p(tn_case(ptr(s), up)))
            }
            B::Copy => match &ty {
                Ty::Map(k, _) => {
                    let s = key_str(k);
                    one!(|x| p(tn_map_copy(ptr(x), s)))
                }
                Ty::Arr(t) => {
                    let s = t.size();
                    one!(|x| p(tn_arr_copy(ptr(x), s, ln)))
                }
                _ => unreachable!(),
            },
            B::Min | B::Max => {
                let op = if b == B::Min { Op::Lt } else { Op::Gt };
                two!(|x, y| if cmp(op, &ty, y, x) { y } else { x })
            }
            B::Delete if self.p.deletes_data(&args[0].ty).is_some() => {
                let (kind, size) = (self.p.deletes_data(&args[0].ty).unwrap(), item.size());
                let arr = matches!(args[0].ty, Ty::Arr(_));
                one!(|a| {
                    if arr {
                        tn_del_arr(ptr(a), size, kind, ln);
                    } else {
                        tn_del_map(ptr(a), 0, kind, ln); // its boxes may be in variables
                    }
                    0
                })
            }
            B::Delete => {
                let (opt, s) = self.p.deletes_struct(&args[0].ty);
                let (off, kind) = (self.p.mark_at(s, false).unwrap(), s as i64);
                one!(|a| {
                    if opt {
                        tn_del_opt(ptr(a), off, kind, ln);
                    } else {
                        tn_del(ptr(a), off, kind, ln);
                    }
                    0
                })
            }
            B::Sort => {
                let k = item.kind();
                one!(|a| {
                    tn_sort(ptr(a), k);
                    0
                })
            }
            B::SortBy => {
                // a function given by name, which the runtime calls itself
                let EK::Func(f) = args[1].k else { unreachable!() };
                let size = item.size();
                let t = item.clone();
                let x = next();
                Box::new(move |m| {
                    let a = x(m);
                    let old = COMPARE.replace(Some((m as *mut M, f, t.clone())));
                    unsafe { tn_sort_by(ptr(a), compare, size) };
                    Comparing(old).put();
                    0
                })
            }
            B::Split => two!(|s, x| p(tn_split(ptr(s), ptr(x), ln))),
            B::Join => two!(|a, x| p(tn_join(ptr(a), ptr(x)))),
            B::Find => two!(|s, x| tn_find(ptr(s), ptr(x)) as i32 as V),
            B::Has | B::Get | B::Remove => {
                let s = key_str(&args[1].ty);
                let Ty::Map(_, vt) = &t0 else { unreachable!() };
                let vt = (**vt).clone();
                match b {
                    B::Remove => two!(|mp, k| {
                        tn_map_del(ptr(mp), bits(k), s);
                        0
                    }),
                    B::Has => two!(|mp, k| (!tn_map_find(ptr(mp), bits(k), s).is_null()) as V),
                    _ => three!(|mp, k, d| {
                        let at = tn_map_find(ptr(mp), bits(k), s);
                        if at.is_null() {
                            d
                        } else {
                            get_val(&vt, at)
                        }
                    }),
                }
            }
            B::Keys => {
                let Ty::Arr(t) = &ty else { unreachable!() };
                let k = t.kind();
                one!(|x| p(tn_map_keys(ptr(x), k, ln)))
            }
        }
    }
}

thread_local! {
    /// For `sort_by` with a function of two items given by name: the interpreter and that function.
    static COMPARE: Cell<Option<(*mut M, usize, Ty)>> = const { Cell::new(None) };
    static TEST: Cell<Option<(*mut M, usize)>> = const { Cell::new(None) };
    static CALL: Cell<Option<(*mut M, usize, *const V, usize, *mut V)>> = const { Cell::new(None) };
}
/// What `compare` needs, taken from this thread or given to it: each coroutine (embed_co.rs) has its own.
#[derive(Default)]
pub(crate) struct Comparing(Option<(*mut M, usize, Ty)>);
impl Comparing {
    pub(crate) fn swap(&mut self) {
        self.0 = COMPARE.replace(self.0.take());
    }
    #[inline(never)] // as `after_call`
    fn put(self) {
        COMPARE.set(self.0);
    }
}
extern "C" fn compare(a: i64, b: i64) -> u8 {
    let c = COMPARE.take();
    let (m, f, t) = c.clone().unwrap();
    COMPARE.set(c);
    // a 4-byte item comes as an int
    let v = |x: i64| if t.size() == 4 { x as i32 as V } else { norm(&t.val(), x as V) };
    let m = unsafe { &mut *m };
    (m.call(f, &[v(a), v(b)]) != 0) as u8
}
/// The program that runs, for the threads of spec/concurrency.md
static RUNNING: std::sync::atomic::AtomicPtr<Program> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
/// stack of the threads that the runtime starts for `spawn` and `parallel`
const THREAD_STACK: usize = 256 << 20;
thread_local! {
    /// the lowest address of the stack of this thread that calls may use
    static BOTTOM: Cell<usize> = const { Cell::new(0) };
}
/// Calls a closure made by src/conc.rs with `n` values, for the runtime: on another thread, or on this one.
extern "C" fn conc_call(cl: *mut u8, n: i64, a: i64, b: i64, c: i64) {
    let prog = unsafe { &*RUNNING.load(std::sync::atomic::Ordering::Acquire) };
    let here = &n as *const i64 as usize;
    if BOTTOM.get() == 0 {
        BOTTOM.set(here - (THREAD_STACK - (1 << 20)));
    }
    let mut m = prog.machine(here.saturating_sub(BOTTOM.get()));
    // not a first call: bytecode of this thread may be running below (see `top` in src/vm.c)
    m.depth = 2;
    let f = unsafe { *(cl as *const u64) } as usize;
    let args = [cl as usize as V, a as V, b as V, c as V];
    m.call(f, &args[..n as usize + 1]);
}
/// Lets the runtime call closures of this program on its threads.
fn start_threads(prog: &Program) {
    RUNNING.store(prog as *const Program as *mut Program, std::sync::atomic::Ordering::Release);
    unsafe { tn_set_conc_hook(conc_call, THREAD_STACK as i64) };
}
thread_local! {
    /// The value stack of the last call on this thread, kept for the next: an embedded call is often short.
    static SPARE: std::cell::Cell<Vec<V>> = const { std::cell::Cell::new(Vec::new()) };
    static SPARE_CALLS: std::cell::Cell<vm::Calls> = const { std::cell::Cell::new(vm::Calls::new()) };
    static CALLS: std::cell::UnsafeCell<vm::Calls> = const { std::cell::UnsafeCell::new(vm::Calls::new()) };
}
/// The value stack of the last call on this thread, or a new one. Not inlined, so that `machine` stays small.
#[inline(never)]
fn spare() -> Vec<V> {
    let mut stack = SPARE.take();
    if stack.capacity() == 0 {
        stack.reserve(1 << 10);
    }
    stack
}
/// Keeps what the next call on this thread can use. A function of its own: a coroutine (embed_co.rs) may end a call on
/// another thread than it began, and the compiler may keep the address of a thread's value for a whole function.
#[inline(never)]
fn after_call(m: &mut M, mut calls: vm::Calls, bottom: usize) {
    CALL.set(None);
    BOTTOM.set(bottom);
    let mut stack = std::mem::take(&mut m.stack);
    stack.clear();
    SPARE.set(stack);
    calls.top = 0; // after a runtime error it has the calls of that moment
    SPARE_CALLS.set(calls);
}
extern "C" fn one_call() {
    let (m, f, a, n, out) = CALL.get().unwrap();
    unsafe { *out = (*m).call(f, std::slice::from_raw_parts(a, n)) };
}
extern "C" fn one_test() {
    let (m, f) = TEST.get().unwrap();
    unsafe { (*m).call(f, &[]) };
}

/// A program ready to run.
pub struct Program {
    /// the code of each function, which hot reload replaces (src/hot.rs); a table that never moves, with room
    /// for functions that a reload adds
    funcs: Box<[AtomicPtr<Fun>]>,
    /// the bytecode of each function, or null; read by vm.c
    codes: Box<[AtomicPtr<vm::CCode>]>,
    /// Current code and earlier versions that may still have running frames.
    all: UnsafeCell<Vec<Box<Fun>>>,
}
// The table is changed only with atomic stores, and `all` only by `install` and `set_native`, one at a time.
unsafe impl Send for Program {}
unsafe impl Sync for Program {}
impl Program {
    pub fn new(p: &Prog, tests: bool) -> Program {
        Program::with_room(p, tests, p.funcs.len())
    }
    /// The same, with room for `room` functions in all (hot reload adds functions).
    pub fn with_room(p: &Prog, tests: bool, room: usize) -> Program {
        Program::sandboxed(p, tests, room, &Deny::default())
    }
    /// A program that may not do what `deny` lists, with room for `room` functions.
    pub fn sandboxed(p: &Prog, tests: bool, room: usize, deny: &Deny) -> Program {
        Program::build(p, tests, room, deny, false)
    }
    fn build(p: &Prog, tests: bool, room: usize, deny: &Deny, fixed_code: bool) -> Program {
        let copied = crate::values::vector_copies(p);
        let p = copied.as_ref().unwrap_or(p);
        let prog = Program {
            funcs: (0..room.max(p.funcs.len())).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect(),
            codes: (0..room.max(p.funcs.len())).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect(),
            all: UnsafeCell::new(vec![]),
        };
        let mut c = C { p, fixed_code, facts: Facts::interpreted(p, fixed_code), lits: HashMap::new(), tags: HashMap::new(), constants: vec![], own: HashMap::new(), top: std::ptr::null(), leaves: 0, deny };
        for i in 0..p.funcs.len() {
            let f = if p.funcs[i].is_test && !tests { Fun { _constants: vec![], nlocals: 0, body: Box::new(|_| Flow::Next), nparams: 0, code: None } } else { c.compiled(i) };
            unsafe { prog.put(i, f) };
        }
        prog
    }
    /// Make `f` the code of function `i`: its next call runs it.
    /// # Safety
    /// Not at the same time as another `put`.
    unsafe fn put(&self, i: usize, f: Fun) {
        let f = Box::new(f);
        let code = f.code.as_ref().map_or(std::ptr::null(), |c| c.ccode()) as *mut vm::CCode;
        let at = &*f as *const Fun as *mut Fun;
        (*self.all.get()).push(f);
        self.codes[i].store(code, Ordering::Release);
        self.funcs[i].store(at, Ordering::Release);
    }
    /// Discard earlier versions, keeping every slot, even a function no longer callable by name.
    /// # Safety
    /// No running or suspended frames for this program and no concurrent writers.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) unsafe fn discard_replaced(&self) {
        let current: std::collections::HashSet<*const Fun> = self.funcs.iter()
            .map(|slot| slot.load(Ordering::Acquire).cast_const()).filter(|f| !f.is_null()).collect();
        (*self.all.get()).retain(|f| current.contains(&(&**f as *const Fun)));
    }
    /// The number of each function by its bytecode, as vm.c names it (src/profile.rs).
    pub fn numbers(&self) -> HashMap<u64, usize> {
        self.codes.iter().enumerate().map(|(i, c)| (c.load(Ordering::Acquire) as u64, i)).filter(|(c, _)| *c != 0).collect()
    }
    /// How many functions the table has room for.
    pub fn room(&self) -> usize {
        self.funcs.len()
    }
    /// Hot reload: compile functions `which` of `p`, a program numbered like this one (src/hot.rs), and put them
    /// in place while the program may run on other threads. Calls that run finish with the old code. `deny`: what
    /// the new code may not do, as for `sandboxed`.
    /// # Safety
    /// Not at the same time as another `install` or `set_native`.
    pub unsafe fn install(&self, p: &Prog, which: &[usize], deny: &Deny) {
        let copied = crate::values::vector_copies(p);
        let p = copied.as_ref().unwrap_or(p);
        let mut c = C { p, fixed_code: false, facts: Facts::heap(p), lits: HashMap::new(), tags: HashMap::new(), constants: vec![], own: HashMap::new(), top: std::ptr::null(), leaves: 0, deny };
        let made: Vec<(usize, Fun)> = which.iter().map(|&i| (i, c.compiled(i))).collect();
        for (i, f) in made {
            self.put(i, f);
        }
    }
    /// A machine for this program; `room`: bytes of stack below this point that it may use. Inlined: the place
    /// of `room` stands for the stack of the caller, which calls must not be below of.
    #[inline(always)]
    fn machine(&self, room: usize) -> M {
        let sp = &room as *const usize as usize;
        if BOTTOM.get() == 0 {
            BOTTOM.set(sp.saturating_sub(room));
        }
        let stack = spare();
        M { stack, funcs: self.funcs.as_ptr(), codes: self.codes.as_ptr() as *const *const vm::CCode, sp, room, ..M::blank() }
    }
    /// Make function `f`, which takes `n` values, do `body` instead: a function of the host program.
    pub fn set_native(&mut self, f: usize, n: usize, body: Box<dyn Fn(&[V]) -> V>) {
        unsafe { self.set_native_shared(f, n, body) }
    }
    /// The same while the program may run (hot reload of an embedded program).
    /// # Safety
    /// Not at the same time as `install` or another `set_native`.
    pub unsafe fn set_native_shared(&self, f: usize, n: usize, body: Box<dyn Fn(&[V]) -> V>) {
        self.put(
            f,
            Fun {
                _constants: vec![],
                nparams: n,
                code: None,
                nlocals: n,
                body: Box::new(move |m| {
                    // the values stay on the stack: a Vec here would leak when `body` raises a runtime error
                    let b = m.base;
                    m.ret = body(&m.stack[b..b + n]);
                    Flow::Return
                }),
            },
        );
    }
    /// Call function `f` on this thread, which has at least `room` bytes of stack left. Gives its value, or the
    /// JSON of a runtime error. Not for two threads at once: the runtime keeps one error at a time.
    /// `gauge`: its limits, or none.
    pub fn call(&self, f: usize, args: &[V], room: usize, gauge: Option<&mut Gauge>) -> Result<V, String> {
        self.call_with_profile(f, args, room, gauge, None)
    }
    #[inline(always)]
    pub(crate) fn call_with_profile(&self, f: usize, args: &[V], room: usize, gauge: Option<&mut Gauge>, profile: Option<&crate::profile::Embedded>) -> Result<V, String> {
        unsafe { tn_init_embedded() };
        let previous_bottom = BOTTOM.replace(0);
        let mut m = self.machine(room);
        let mut calls = SPARE_CALLS.replace(vm::Calls::new());
        m.calls = &mut calls;
        let g: *mut Gauge = match gauge {
            Some(g) => {
                g.given = SLICE.min(g.steps);
                m.fuel = g.given as i64;
                g
            }
            None => std::ptr::null_mut(),
        };
        m.gauge = g;
        let mut out: V = 0;
        CALL.set(Some((&mut m as *mut M, f, args.as_ptr(), args.len(), &mut out as *mut V)));
        // The profiler may read this call's frames only until they go back to the spare stack.
        let running = profile.map(|p| p.call(f, m.calls.cast()));
        let e = unsafe { tn_catch(one_call) };
        drop(running);
        after_call(&mut m, calls, previous_bottom);
        if let Some(g) = unsafe { g.as_mut() } {
            g.left = m.fuel;
        }
        if e.is_null() {
            Ok(out)
        } else {
            Err(unsafe { std::ffi::CStr::from_ptr(e) }.to_string_lossy().into_owned())
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn shared_literals_follow_the_last_referencing_function() {
    let source = "fn first() -> str { return \"same\" }\nfn second() -> str { return \"same\" }\n";
    let name = "constants.fdg";
    let mut files = crate::modules::Files::read(name, HashMap::from([(name.into(), source.into())])).unwrap();
    let prog = files.front().ok().unwrap();
    let p = Program::new(&prog, false);
    let literal = |i: usize| {
        let f = unsafe { &*p.funcs[i].load(Ordering::Acquire) };
        Arc::downgrade(&f._constants[0])
    };
    let original = literal(0);
    assert!(original.ptr_eq(&literal(1)));
    unsafe {
        p.install(&prog, &[0], &Deny::default());
        p.discard_replaced();
    }
    assert!(original.upgrade().is_some());
    let latest = literal(0);
    unsafe {
        p.install(&prog, &[1], &Deny::default());
        assert!(original.upgrade().is_some());
        p.discard_replaced();
    }
    assert!(original.upgrade().is_none());
    assert!(latest.upgrade().is_some());
    drop(p);
    assert!(latest.upgrade().is_none());
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn discard_only_superseded_functions() {
    let mut p = Program::with_room(&Prog::default(), false, 3);
    let bind = |p: &mut Program, i| {
        let marker = std::sync::Arc::new(1);
        let old = std::sync::Arc::downgrade(&marker);
        p.set_native(i, 0, Box::new(move |_| *marker));
        old
    };
    let first = bind(&mut p, 0);
    let other = bind(&mut p, 2);
    let current = bind(&mut p, 0);
    assert!(first.upgrade().is_some());
    unsafe { p.discard_replaced() };
    assert!(first.upgrade().is_none());
    assert!(other.upgrade().is_some() && current.upgrade().is_some());
    drop(p);
    assert!(other.upgrade().is_none() && current.upgrade().is_none());
}

/// Run `f` on a thread with a stack large enough for deep recursion in the interpreter.
pub fn on_big_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    if cfg!(target_family = "wasm") {
        return f(); // one thread, whose stack the linker sizes (tools/play)
    }
    std::thread::scope(|s| {
        let t = std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, f).unwrap_or_else(|e| crate::die(format!("cannot start the interpreter: {e}")));
        t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

/// `fledge run --interpret`; with `hot`, the main file and the texts of all files, its functions are reloaded when
/// they change (`--hot`, src/hot.rs).
pub fn run(p: &Prog, prog_args: &[CString], time: bool, hot: Option<(&str, crate::hot::Texts)>) {
    let i = crate::need_main(p);
    load(p);
    on_big_stack(|| {
        let t = std::time::Instant::now();
        let room = p.funcs.len() + if hot.is_some() { crate::hot::room().0 } else { 0 };
        let prog = Program::build(p, false, room, &Deny::default(), hot.is_none());
        if time {
            eprintln!("codegen: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
        let mut argv = vec![c"fledge".as_ptr()];
        argv.extend(prog_args.iter().map(|a| a.as_ptr()));
        argv.push(std::ptr::null());
        let t = std::time::Instant::now();
        let mut m = prog.machine(STACK - (1 << 20));
        start_threads(&prog);
        let mut bad = 0;
        std::thread::scope(|s| {
            let (stop, stopped) = std::sync::mpsc::channel::<()>();
            if let Some((file, seen)) = hot {
                crate::hot::started();
                let (prog, cur) = (&prog, p.clone());
                s.spawn(move || crate::hot::watch(file, seen, cur, prog.room(), false, stopped, &mut |plan| unsafe { prog.install(&plan.prog, &plan.install, &Deny::default()) }));
            }
            unsafe {
                tn_init();
                crate::set_files(p);
                crate::set_trace(p);
                tn_set_args(argv.len() as i32 - 1, argv.as_ptr());
                m.call(i, &[]);
                bad = tn_finish();
            }
            drop(stop);
        });
        if time {
            eprintln!("run: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
        }
        if bad != 0 {
            std::process::exit(bad)
        }
    })
}

/// `fledge test --interpret`: runs test `f` of each call of `each`, which gets the error or null.
pub fn test(p: &Prog, each: &mut (dyn FnMut(&mut dyn FnMut(usize) -> *const c_char) + Send)) {
    load(p);
    on_big_stack(|| {
        let prog = Program::build(p, true, p.funcs.len(), &Deny::default(), true);
        let mut m = prog.machine(STACK - (1 << 20));
        start_threads(&prog);
        unsafe { tn_init() };
        crate::set_files(p);
        crate::set_trace(p);
        each(&mut |f| {
            TEST.set(Some((&mut m as *mut M, f)));
            m.stack.clear();
            (m.base, m.depth, m.pend) = (0, 0, Flow::Next);
            unsafe { tn_try(one_test) }
        });
    })
}


// ---- for embed.rs ----

/// Set when a program runs embedded in another (embed.rs): what would end the process gives an error instead.
pub static EMBEDDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A new text with these bytes, in the memory of the runtime.
pub fn text(b: &[u8]) -> V {
    unsafe {
        let p = tn_alloc(4 + b.len() as i64);
        *(p as *mut i32) = b.len() as i32;
        std::ptr::copy_nonoverlapping(b.as_ptr(), p.add(4), b.len());
        p as usize as V
    }
}
/// The bytes of a text.
/// # Safety
/// `v` must be a text, which lives as long as the memory of the call that made it.
pub unsafe fn bytes<'a>(v: V) -> &'a [u8] {
    std::slice::from_raw_parts(ptr(v).add(4), len(v) as usize)
}
/// `n` bytes in the memory of the runtime, freed with the call that made them.
pub fn alloc(n: usize) -> *mut u8 {
    unsafe { tn_alloc(n as i64) }
}
/// Where the memory of the runtime stands, so that `release` can free all that was made after.
pub fn mark() -> usize {
    unsafe { tn_mark() as usize }
}
pub fn release(m: usize) {
    unsafe {
        tn_release(m as P);
        tn_del_close(-1);
    }
}
/// Bytes that this thread may hold from now on, for one call; 0: no limit (see tn_limit_memory).
pub fn limit_memory(max: i64) {
    unsafe { tn_limit_memory(max) }
}
pub fn float(v: V) -> f64 {
    fl(v)
}
pub fn of_float(x: f64) -> V {
    fv(x)
}
/// Stop the program with an unhandled error, as `fail` does.
pub fn unhandled(msg: &[u8]) -> ! {
    raise(text(msg))
}
/// The same with a text made by `text`: nothing of the caller is left to free, as a runtime error skips it.
pub fn raise(msg: V) -> ! {
    unsafe { tn_unhandled(ptr(msg), 0) };
    unreachable!()
}

// ---- C functions of `extern fn` ----

/// Load the libraries and C files of the program, as `fledge run` does; on an error stop like it.
fn load(p: &Prog) {
    if let Err(e) = prepare(p) {
        println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0009\",\"message\":{}}}]}}", crate::diag::esc(&e));
        crate::exit(1)
    }
}

/// Integer and float parameters that go in registers, and 8-byte words on the stack for the rest, in order (the
/// bindings of tools/objc_bindgen.py pass structs to x86-64 that way). Apple's arm64 packs smaller parameters on
/// the stack, so only 8-byte ones may go there (see call_c).
/// Windows: 8 parameters in all, by position (see win_call).
const INT_REGS: usize = if cfg!(target_arch = "x86_64") { 6 } else { 8 };
const FLOAT_REGS: usize = 8;
const STACK_WORDS: usize = 16;

/// Make ready the C functions of the program, before Program::new.
pub fn prepare(p: &Prog) -> Result<(), String> {
    if p.funcs.iter().all(|f| f.ext.is_none()) && p.native.libs.is_empty() && p.native.cfiles.is_empty() {
        return Ok(());
    }
    crate::native::load(p)?;
    for f in &p.funcs {
        let Some(x) = &f.ext else { continue };
        let floats = x.params.iter().filter(|t| matches!(t, Ty::Float | Ty::F32)).count();
        if cfg!(windows) && x.params.len() > 8 {
            return Err(format!("the interpreter calls C functions with at most 8 parameters on Windows; `extern fn {}` has more", f.name));
        }
        let ints = x.params.len() - floats;
        // wasm32: the wrappers of build.rs read 8 integers and 8 floats, and there are no words on a stack
        if cfg!(target_family = "wasm") && (ints > 8 || floats > 8) {
            return Err(format!("the interpreter calls C functions with at most 8 integers and 8 floats in the browser; `extern fn {}` has more", f.name));
        }
        if floats.saturating_sub(FLOAT_REGS) + ints.saturating_sub(INT_REGS) > STACK_WORDS {
            return Err(format!("the interpreter calls C functions with at most {STACK_WORDS} parameters besides those in registers; `extern fn {}` has more", f.name));
        }
    }
    Ok(())
}

/// The address of C function `sym`.
#[cfg(not(target_family = "wasm"))]
fn symbol(sym: &str) -> usize {
    if let Some(s) = crate::stdlib::STD_SYMS.iter().find(|s| s.0 == sym) {
        return s.1 as usize;
    }
    crate::native::lookup(sym).map_or(0, |p| p as usize)
}

/// wasm32 (the playground): a call must have the exact type of the function, so each function of std/*.c has a
/// wrapper that takes the integers and the floats as two arrays (STD_WRAPS, made by build.rs); there is no other C.
#[cfg(target_family = "wasm")]
fn symbol(sym: &str) -> usize {
    crate::stdlib::STD_WRAPS.iter().find(|s| s.0 == sym).map_or(0, |s| s.1 as usize)
}

// Integer and float parameters go in separate registers, in order, on x86-64 and arm64, the rest on the stack; a
// function that takes fewer ignores what it does not read. So four types of call do for every signature: two
// results, with and without words on the stack.
type W = i64;
type D = f64;
#[cfg(target_arch = "x86_64")]
macro_rules! c_fn {
    ($r:ty $(, $s:ty)*) => { unsafe extern "C" fn(W, W, W, W, W, W, D, D, D, D, D, D, D, D $(, $s)*) -> $r };
}
#[cfg(not(target_arch = "x86_64"))]
macro_rules! c_fn {
    ($r:ty $(, $s:ty)*) => { unsafe extern "C" fn(W, W, W, W, W, W, W, W, D, D, D, D, D, D, D, D $(, $s)*) -> $r };
}
/// Call C function `addr` with integers i, floats f and the first `n` words of s on the stack.
unsafe fn c_fn<R>(addr: usize, i: &[i64; 8], f: &[f64; 8], s: &[i64; STACK_WORDS], n: usize) -> R {
    macro_rules! go {
        ($t:ty $(, $s:expr)*) => {{
            let c: $t = std::mem::transmute(addr);
            #[cfg(target_arch = "x86_64")]
            let r = c(i[0], i[1], i[2], i[3], i[4], i[5], f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7] $(, $s)*);
            #[cfg(not(target_arch = "x86_64"))]
            let r = c(i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7], f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7] $(, $s)*);
            r
        }};
    }
    if n == 0 {
        return go!(c_fn!(R));
    }
    go!(c_fn!(R, W, W, W, W, W, W, W, W, W, W, W, W, W, W, W, W), s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], s[11], s[12], s[13], s[14], s[15])
}

/// Windows x64 passes the first four parameters in rcx, rdx, r8, r9 or xmm0 to xmm3 by position and type, and the
/// rest on the stack, where an int and a float look the same. So one type of call for each mix of the first four.
#[cfg(all(windows, target_arch = "x86_64"))]
trait Slot {
    fn of(bits: u64) -> Self;
}
#[cfg(all(windows, target_arch = "x86_64"))]
impl Slot for i64 {
    fn of(bits: u64) -> Self {
        bits as i64
    }
}
#[cfg(all(windows, target_arch = "x86_64"))]
impl Slot for f64 {
    fn of(bits: u64) -> Self {
        f64::from_bits(bits)
    }
}
#[cfg(all(windows, target_arch = "x86_64"))]
unsafe fn call4<A: Slot, B: Slot, C: Slot, D: Slot>(addr: usize, p: &[u64; 8], float_ret: bool) -> u64 {
    let (a, b, c, d) = (A::of(p[0]), B::of(p[1]), C::of(p[2]), D::of(p[3]));
    let rest = [p[4] as i64, p[5] as i64, p[6] as i64, p[7] as i64];
    if float_ret {
        let f: unsafe extern "C" fn(A, B, C, D, i64, i64, i64, i64) -> f64 = std::mem::transmute(addr);
        f(a, b, c, d, rest[0], rest[1], rest[2], rest[3]).to_bits()
    } else {
        let f: unsafe extern "C" fn(A, B, C, D, i64, i64, i64, i64) -> i64 = std::mem::transmute(addr);
        f(a, b, c, d, rest[0], rest[1], rest[2], rest[3]) as u64
    }
}
#[cfg(all(windows, target_arch = "x86_64"))]
unsafe fn win_call(addr: usize, p: &[u64; 8], floats: u8, float_ret: bool) -> u64 {
    type I = i64;
    type F = f64;
    match floats & 15 {
        0 => call4::<I, I, I, I>(addr, p, float_ret),
        1 => call4::<F, I, I, I>(addr, p, float_ret),
        2 => call4::<I, F, I, I>(addr, p, float_ret),
        3 => call4::<F, F, I, I>(addr, p, float_ret),
        4 => call4::<I, I, F, I>(addr, p, float_ret),
        5 => call4::<F, I, F, I>(addr, p, float_ret),
        6 => call4::<I, F, F, I>(addr, p, float_ret),
        7 => call4::<F, F, F, I>(addr, p, float_ret),
        8 => call4::<I, I, I, F>(addr, p, float_ret),
        9 => call4::<F, I, I, F>(addr, p, float_ret),
        10 => call4::<I, F, I, F>(addr, p, float_ret),
        11 => call4::<F, F, I, F>(addr, p, float_ret),
        12 => call4::<I, I, F, F>(addr, p, float_ret),
        13 => call4::<F, I, F, F>(addr, p, float_ret),
        14 => call4::<I, F, F, F>(addr, p, float_ret),
        _ => call4::<F, F, F, F>(addr, p, float_ret),
    }
}

/// A float as a C float sees it: in the low half of the register.
fn as_f32(x: f64) -> f64 {
    f64::from_bits((x as f32).to_bits() as u64)
}

/// The body of an `extern fn` that calls C function `x.sym`.
fn ext(x: Ext, n: usize, line: i64, r: Option<std::sync::Arc<CRet>>) -> Fun {
    let addr = symbol(&x.sym);
    Fun {
        _constants: vec![],
        nparams: n,
        code: None,
        nlocals: n,
        body: Box::new(move |m| {
            let b = m.base;
            m.ret = call_c(&x, addr, &m.stack[b..b + x.params.len()], line, r.as_deref());
            Flow::Return
        }),
    }
}

/// Call C function `x` at `addr` with Fledge values `args`.
/// A struct that C returns by value (src/cret.rs): where its numbers are, and how to make the Fledge struct.
pub struct CRet {
    c: crate::cret::CStruct,
    make: Make,
}
/// The Fledge struct of a `CRet`: a number, the leaf with this index, or a struct of this size with fields; for one
/// that the program deletes (src/delete.rs) where its mark is, and its kind.
enum Make {
    Leaf(usize),
    Struct(usize, Option<(i64, i64)>, Vec<(Ty, usize, Make)>),
}
fn c_ret(p: &Prog, x: &Ext) -> Option<std::sync::Arc<CRet>> {
    let Ty::Struct(s) = x.ret else { return None };
    if !x.by_value {
        return None;
    }
    fn make(p: &Prog, s: usize, n: &mut usize) -> Make {
        let of = &p.structs[s];
        let fs = of.tys.iter().enumerate().map(|(k, t)| {
            let m = match t {
                Ty::Struct(j) => make(p, *j, n),
                _ => {
                    *n += 1;
                    Make::Leaf(*n - 1)
                }
            };
            (t.clone(), of.at.off[k] as usize, m)
        }).collect();
        Make::Struct(of.at.size.max(8) as usize, p.mark_at(s, false).map(|off| (off, s as i64)), fs)
    }
    Some(std::sync::Arc::new(CRet { c: crate::cret::layout(p, s), make: make(p, s, &mut 0) }))
}
/// The Fledge value of `m`, from the bytes of the C struct at `buf` laid out as `c`.
unsafe fn made(m: &Make, c: &crate::cret::CStruct, buf: *const u8) -> V {
    match m {
        Make::Leaf(k) => {
            let (t, off) = &c.leaves[*k];
            let w = std::ptr::read_unaligned(buf.add((*off & !7) as usize) as *const u64);
            let b = crate::cret::extract(t, w, *off);
            match t {
                Ty::Float => fv(f64::from_bits(b)),
                Ty::F32 => fv(f32::from_bits(b as u32) as f64),
                Ty::U64 | Ty::Ptr => b as V,
                _ => b as i64 as V,
            }
        }
        Make::Struct(size, del, fs) => {
            let p = match *del {
                Some((off, kind)) => tn_del_new(std::ptr::null_mut(), off, kind),
                None => tn_alloc(*size as i64),
            };
            for (t, off, f) in fs {
                set(t, p.add(*off), made(f, c, buf));
            }
            p as usize as V
        }
    }
}
/// Call C function `x` at `addr`, which returns struct `r` by value, with integers `i`, floats `f` and the first
/// `ns` words of `stack` (Windows x64: parameters `pos`, `floats` as for `win_call`).
#[allow(unused_variables, unused_mut)]
unsafe fn c_struct(x: &Ext, addr: usize, r: &CRet, i: &[i64; 8], f: &[f64; 8], stack: &[i64; STACK_WORDS], ns: usize, mut pos: [u64; 8], mut floats: u8) -> V {
    use crate::cret::{class, Abi, Ret};
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Big([u64; 64]);
    #[repr(C)]
    struct I1(u64);
    #[repr(C)]
    struct I2(u64, u64);
    #[repr(C)]
    struct IF(u64, f64);
    #[repr(C)]
    struct FI(f64, u64);
    #[repr(C)]
    struct D1(f64);
    #[repr(C)]
    struct D2(f64, f64);
    #[repr(C)]
    struct D3(f64, f64, f64);
    #[repr(C)]
    struct D4(f64, f64, f64, f64);
    #[repr(C)]
    struct S1(f32);
    #[repr(C)]
    struct S2(f32, f32);
    #[repr(C)]
    struct S3(f32, f32, f32);
    #[repr(C)]
    struct S4(f32, f32, f32, f32);
    if r.c.size as usize > std::mem::size_of::<Big>() {
        crate::die(format!("`fledge run --interpret` cannot take a struct of more than 512 bytes from `{}`; use `fledge run` or `fledge build`", x.sym));
    }
    let Some(abi) = Abi::host() else {
        crate::die(format!("`fledge run --interpret` cannot take a struct from `{}` here; use `fledge run` or `fledge build`", x.sym));
    };
    let mut buf = Big([0; 64]);
    let out = buf.0.as_mut_ptr() as *mut u8;
    macro_rules! put {
        ($t:ty) => {{
            let v: $t = c_fn::<$t>(addr, i, f, stack, ns);
            std::ptr::write_unaligned(out as *mut $t, v);
        }};
    }
    match class(&r.c, abi) {
        #[cfg(all(windows, target_arch = "x86_64"))]
        Ret::Words(_) => buf.0[0] = win_call(addr, &pos, floats, false),
        #[cfg(all(windows, target_arch = "x86_64"))]
        _ => {
            // the address of the result goes first, before the parameters
            if x.params.len() >= 8 {
                crate::die(format!("`fledge run --interpret` cannot call `{}`: too many parameters with a struct result; use `fledge run` or `fledge build`", x.sym));
            }
            pos.copy_within(0..7, 1);
            pos[0] = out as u64;
            floats <<= 1;
            win_call(addr, &pos, floats, false);
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        Ret::Words(w) => match w[..] {
            [_] if w[0] => put!(D1),
            [_] => put!(I1),
            [false, false] => put!(I2),
            [false, true] => put!(IF),
            [true, false] => put!(FI),
            _ => put!(D2),
        },
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        Ret::Hfa(t, n) => match (t == Ty::F32, n) {
            (false, 1) => put!(D1),
            (false, 2) => put!(D2),
            (false, 3) => put!(D3),
            (false, _) => put!(D4),
            (true, 1) => put!(S1),
            (true, 2) => put!(S2),
            (true, 3) => put!(S3),
            (true, _) => put!(S4),
        },
        // Rust passes the address of a large result as C does (x8, or the first parameter)
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        Ret::Mem => put!(Big),
    }
    made(&r.make, &r.c, out)
}
fn call_c(x: &Ext, addr: usize, args: &[V], line: i64, r: Option<&CRet>) -> V {
    if x.params.iter().any(|t| matches!(t, Ty::Fn(..))) {
        // C would call machine code at the start of the function value; the interpreter has none
        if EMBEDDED.load(std::sync::atomic::Ordering::Relaxed) {
            let t = text(format!("an embedded program cannot give a function value to C (`{}`)", x.sym).as_bytes());
            raise(t);
        }
        crate::die(format!("`fledge run --interpret` cannot give a function value to C (`{}`; http.serve, jobs, websocket); use `fledge run` or `fledge build`", x.sym));
    }
    if addr == 0 {
        fail(0, line, 0, 0);
    }
    let (mut i, mut f) = ([0i64; 8], [0f64; 8]);
    let (mut ni, mut nf) = (0, 0);
    let (mut stack, mut ns) = ([0i64; STACK_WORDS], 0);
    // Windows: parameters by position, and which of the first four are floats
    let (mut pos, mut floats) = ([0u64; 8], 0u8);
    let mut bufs = [[0u8; 64]; 8];
    let mut big = vec![]; // short texts beyond the 8th parameter
    for (k, t) in x.params.iter().enumerate() {
        let (v, before) = (args[k], ns);
        if matches!(t, Ty::Float | Ty::F32) && k < 4 {
            floats |= 1 << k;
        }
        match t {
            Ty::Float | Ty::F32 => {
                let d = if *t == Ty::F32 { as_f32(fl(v)) } else { fl(v) };
                if nf < FLOAT_REGS {
                    (f[nf], nf) = (d, nf + 1);
                } else {
                    (stack[ns], ns) = (d.to_bits() as i64, ns + 1);
                }
            }
            _ => {
                let word = match t {
                    Ty::Str if crate::inline::in_place(x, k) => ptr(v) as i64 + 4, // the bytes after the length
                    Ty::Str => unsafe {
                        let room = if k < 8 { bufs[k].as_mut_ptr() } else {
                            big.push(Box::new([0u8; 64]));
                            big.last_mut().unwrap().as_mut_ptr()
                        };
                        tn_cstr_at(ptr(v), room, k as i64) as i64
                    }, // large: buffer k
                    Ty::Arr(_) => unsafe { data(v) as i64 },
                    Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 => {
                        fit(t, v, line);
                        v as i64
                    }
                    _ => v as i64,
                };
                if ni < if cfg!(all(windows, target_arch = "x86_64")) { 8 } else { INT_REGS } {
                    (i[ni], ni) = (word, ni + 1);
                } else {
                    (stack[ns], ns) = (word, ns + 1);
                }
            }
        }
        if cfg!(all(target_arch = "aarch64", target_vendor = "apple")) && ns > before && t.size() < 8 {
            crate::die(format!("`fledge run --interpret` cannot call `{}`: a parameter of less than 8 bytes goes on the stack; use `fledge run` or `fledge build`", x.sym));
        }
        if k < 8 && cfg!(all(windows, target_arch = "x86_64")) {
            pos[k] = if matches!(t, Ty::Float | Ty::F32) { f[nf - 1].to_bits() } else { i[ni - 1] as u64 };
        }
    }
    if let Some(r) = r {
        return unsafe { c_struct(x, addr, r, &i, &f, &stack, ns, pos, floats) };
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    let (i, f) = {
        let r = unsafe { win_call(addr, &pos, floats, matches!(x.ret, Ty::Float | Ty::F32)) };
        ([r as i64; 8], [f64::from_bits(r); 8]) // the result, read below as the first of either kind
    };
    #[cfg(target_family = "wasm")]
    let (i, f) = {
        let w: unsafe extern "C" fn(*const i64, *const f64) -> u64 = unsafe { std::mem::transmute(addr) };
        let r = unsafe { w(i.as_ptr(), f.as_ptr()) };
        ([r as i64; 8], [f64::from_bits(r); 8])
    };
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    let _ = (pos, floats);
    unsafe {
        if matches!(x.ret, Ty::Float | Ty::F32) {
            let r = if cfg!(any(all(windows, target_arch = "x86_64"), target_family = "wasm")) { f[0] } else { c_fn::<f64>(addr, &i, &f, &stack, ns) };
            fv(if x.ret == Ty::F32 { f32::from_bits(r.to_bits() as u32) as f64 } else { r })
        } else {
            let r = if cfg!(any(all(windows, target_arch = "x86_64"), target_family = "wasm")) { i[0] } else { c_fn::<i64>(addr, &i, &f, &stack, ns) };
            match x.ret {
                Ty::Void => 0,
                Ty::Int => r as i32 as V,
                Ty::I8 => r as i8 as V,
                Ty::U8 => r as u8 as V,
                Ty::I16 => r as i16 as V,
                Ty::U16 => r as u16 as V,
                Ty::U32 => r as u32 as V,
                Ty::Bool => (r as u8 != 0) as V,
                Ty::Str => tn_from_cstr(r as usize as P) as usize as V,
                Ty::U64 | Ty::Ptr | Ty::Obj => r as u64 as V,
                _ => r as V,
            }
        }
    }
}
