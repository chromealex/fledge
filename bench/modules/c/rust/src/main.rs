// Call overhead of C functions: `calls add N` or `calls text N`
use std::ffi::{c_char, CString};

extern "C" {
    fn add(a: i64, b: i64) -> i64;
    fn text_len(s: *const c_char) -> i64;
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: i64 = a[1].parse().unwrap();
    let mut s = 0i64;
    if a[0] == "add" {
        for i in 0..n {
            s = unsafe { add(s, i) };
        }
    } else {
        let t = String::from("hello, fledge");
        for _ in 0..n {
            let c = CString::new(t.as_str()).unwrap(); // a Rust string has no zero byte at its end
            s += unsafe { text_len(c.as_ptr()) };
        }
    }
    println!("{s}");
}
