// crossbeam-channel: a producer sends 400 new Vec<f64> of 1M (moved, as Rust does).
fn main() {
    let (tx, rx) = crossbeam_channel::bounded::<Vec<f64>>(4);
    let n = 1_000_000;
    let t = std::thread::spawn(move || {
        for k in 0..400 {
            let mut buf = vec![0.0f64; n];
            buf[0] = k as f64;
            buf[n - 1] = 1.0;
            tx.send(buf).unwrap();
        }
    });
    let mut total = 0.0;
    for b in rx {
        total += b[0] + b[b.len() - 1];
    }
    t.join().unwrap();
    println!("{}", total as i64);
}
