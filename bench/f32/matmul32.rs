// matmul of bench/matmul in f32. Argument: n (default 800).
fn main() {
    let n: usize = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(800);
    let mut a = vec![0f32; n * n];
    let mut b = vec![0f32; n * n];
    let mut c = vec![0f32; n * n];
    for i in 0..n * n {
        a[i] = (i % 7) as f32;
        b[i] = (i % 5) as f32;
    }
    for i in 0..n {
        for k in 0..n {
            let x = a[i * n + k];
            let row = &b[k * n..k * n + n];
            let out = &mut c[i * n..i * n + n];
            for j in 0..n {
                out[j] += x * row[j];
            }
        }
    }
    let sum: f64 = c.iter().map(|&v| v as f64).sum();
    println!("{}", sum as i64);
}
