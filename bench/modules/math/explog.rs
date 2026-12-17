// Powers, logarithms and rounding over 5 million points.
fn main() {
    let mut s = 0.0f64;
    for i in 0..5_000_000 {
        let x = i as f64 * 0.000002;
        s += x.powf(1.5) + (-x).exp() + (x + 1.0).ln() + (x + 1.0).log2() + (x + 1.0).log10() + (x * 3.7).round() + x.ceil() + (-x).trunc();
    }
    println!("{}", s as i64);
}
