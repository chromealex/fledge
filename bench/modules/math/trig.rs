// Trigonometry over 5 million points.
fn main() {
    let mut s = 0.0f64;
    for i in 0..5_000_000 {
        let x = i as f64 * 0.000002;
        s += x.sin() * x.cos() + (x * 0.1).tan() + x.atan2(1.0 + x) + x.hypot(2.0) + (x.sin() * 0.5).asin();
    }
    println!("{}", s as i64);
}
