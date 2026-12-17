fn main() {
    let n = std::hint::black_box(800usize);
    let a: Vec<f64> = (0..n * n).map(|i| (i % 7) as f64).collect();
    let b: Vec<f64> = (0..n * n).map(|i| (i % 5) as f64).collect();
    let mut c = vec![0.0f64; n * n];
    for i in 0..n {
        let row = &mut c[i * n..(i + 1) * n];
        for k in 0..n {
            let x = a[i * n + k];
            for (c, b) in row.iter_mut().zip(&b[k * n..(k + 1) * n]) {
                *c += x * b;
            }
        }
    }
    println!("{}", c.iter().sum::<f64>() as i64);
}
