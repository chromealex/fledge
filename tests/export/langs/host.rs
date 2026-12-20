// The C interface from Rust, with declarations written by hand from geo.h; prints want.txt.
use std::ffi::{c_char, c_void, CStr};

#[repr(C)]
#[derive(Clone, Copy)]
struct Str {
    ptr: *const c_char,
    len: i64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Arr<T> {
    ptr: *mut T,
    len: i64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Body {
    mass: f64,
    pos: Vec3,
    id: i32,
    alive: bool,
    shape: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct FnInt {
    f: extern "C" fn(*mut c_void, i32) -> i32,
    ctx: *mut c_void,
}

extern "C" {
    fn geo_abi_version() -> u32;
    fn add(a: i32, b: i32) -> i32;
    fn mul_long(a: i64, b: i64) -> i64;
    fn mix(a: u64, b: f64, c: f32, d: bool) -> f64;
    fn greet(name: Str) -> Str;
    fn heavier(a: Body, b: Body) -> Body;
    fn scale_all(ps: Arr<Vec3>, k: f32);
    fn parse_pos(s: Str, out: *mut i32) -> i32;
    fn item(xs: Arr<i32>, i: i32) -> i32;
    fn apply(f: FnInt, x: i32) -> i32;
    fn adder(n: i32) -> FnInt;
    fn evens(n: i32) -> Arr<i32>;
    fn geo_keep();
    fn geo_thread_end();
    fn geo_error() -> *const c_char;
}

fn give(s: &str) -> Str {
    Str { ptr: s.as_ptr().cast(), len: s.len() as i64 }
}

// a copy: what Fledge gives lives until the next call on this thread
unsafe fn text(s: Str) -> String {
    String::from_utf8(std::slice::from_raw_parts(s.ptr.cast::<u8>(), s.len as usize).to_vec()).unwrap()
}

unsafe fn error() -> String {
    let e = geo_error();
    if e.is_null() { String::new() } else { CStr::from_ptr(e).to_str().unwrap().to_string() }
}

extern "C" fn next(ctx: *mut c_void, x: i32) -> i32 {
    unsafe { *ctx.cast::<i32>() += x };
    x + 1
}

fn main() {
    unsafe {
        assert_eq!(geo_abi_version(), 1);
        println!("numbers: {} {} {}", add(20, 22), mul_long(3_000_000_000, 2), mix(1, 2.5, 1.0, true));
        let g = text(greet(give("Жук")));
        println!("text: {} {}", g, g.len() - 2);
        let b = Body { mass: 4.0, id: 3, shape: 2, ..Body::default() };
        let h = heavier(b, b);
        println!("struct: {} {} {}", h.id, h.mass, h.shape);
        let mut ps = [Vec3 { x: 1.0, y: 2.0, z: 3.0 }, Vec3 { x: 4.0, y: 5.0, z: 6.0 }];
        scale_all(Arr { ptr: ps.as_mut_ptr(), len: 2 }, 0.5);
        println!("array: {} {} {}", ps[1].x, ps[1].y, ps[1].z);
        let mut out = 0;
        let st = parse_pos(give("17"), &mut out);
        println!("value: {st} {out}");
        let st = parse_pos(give("oops"), &mut out);
        println!("error: {st} {}", error());
        item(Arr { ptr: std::ptr::null_mut(), len: 0 }, 0);
        println!("runtime error: {}", if error().contains("\"FDG1001\"") { "FDG1001" } else { "none" });
        let mut total = 0i32;
        let r = apply(FnInt { f: next, ctx: (&raw mut total).cast() }, 10);
        println!("callback: {r} total {total}");
        let a = adder(100);
        println!("function: {}", (a.f)(a.ctx, 1));
        let x = greet(give("a"));
        geo_keep(); // x stays until geo_thread_end
        let y = greet(give("b"));
        println!("kept: {} {}", text(x), text(y));
        let mut n = 0;
        for _ in 0..500 {
            n += evens(200_000).len;
            geo_keep();
            geo_thread_end();
        }
        println!("freed: {n}");
    }
}
