fn dot(a: &[i32], b: &[i32]) -> i32 {
    let mut s = 0i32;
    for (x, y) in a.iter().zip(b) {
        s += x * y; // wraps with -O, stops with -C overflow-checks=on
    }
    s
}
fn main() {
    let n = std::hint::black_box(4096usize);
    let mut a: Vec<i32> = (0..n as i32).map(|i| i % 13).collect();
    let b: Vec<i32> = (0..n as i32).map(|i| i % 7).collect();
    let mut total = 0i64;
    for r in 0..1_000_000i32 {
        a[r as usize & (n - 1)] = r & 15;
        total += dot(&a, &b) as i64;
    }
    println!("{total}");
}
