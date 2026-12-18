// generic.fdg in Rust, with generics (monomorphised like Fledge's)
use std::ops::{Add, Mul};

struct Stack<T> {
    items: Vec<T>,
}

fn search<T: PartialOrd + Copy>(a: &[T], x: T) -> i32 {
    let (mut lo, mut hi) = (0usize, a.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if a[mid] < x {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo as i32
}

fn dot<T: Copy + Add<Output = T> + Mul<Output = T>>(a: &[T], b: &[T], zero: T) -> T {
    let mut s = zero;
    for i in 0..a.len() {
        s = s + a[i] * b[i];
    }
    s
}

fn put<T>(s: &mut Stack<T>, x: T) {
    s.items.push(x);
}

fn take<T>(s: &mut Stack<T>) -> Option<T> {
    s.items.pop()
}

fn main() {
    let what = std::env::args().nth(1).unwrap();
    let n = 1000000;
    if what == "search" {
        let ints: Vec<i64> = (0..n).map(|i| i as i64 * 3).collect();
        let floats: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
        let mut r: u64 = 12345;
        let mut found: i64 = 0;
        for _ in 0..1000000 {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let x = (r >> 33) as i64 % (n as i64 * 3);
            found += search(&ints, x) as i64;
            found += search(&floats, x as f64 * 0.25) as i64;
        }
        println!("{found}");
    } else if what == "dot" {
        let fs: Vec<f64> = (0..n).map(|i| (i % 1000) as f64 * 0.5).collect();
        let ls: Vec<i64> = (0..n).map(|i| (i % 1000) as i64).collect();
        let (mut d, mut e) = (0.0f64, 0i64);
        for _ in 0..400 {
            d += dot(&fs, &fs, 0.0);
            e += dot(&ls, &ls, 0);
        }
        println!("{}", d as i64);
        println!("{e}");
    } else {
        let mut s: Stack<i64> = Stack { items: vec![] };
        let mut t: Stack<f64> = Stack { items: vec![] };
        let (mut total, mut ftotal) = (0i64, 0.0f64);
        for i in 0..40000000i64 {
            put(&mut s, i);
            put(&mut t, (i % 100) as f64);
            if i % 3 == 0 {
                total += take(&mut s).unwrap_or(0);
                ftotal += take(&mut t).unwrap_or(0.0);
            }
        }
        while !s.items.is_empty() {
            total += take(&mut s).unwrap_or(0);
            ftotal += take(&mut t).unwrap_or(0.0);
        }
        println!("{total}");
        println!("{}", ftotal as i64);
    }
}
