// An array of floor(sqrt(i)) for i < n, then its sum; std::thread over equal chunks.
fn main() {
    let n: usize = std::env::args().nth(1).map_or(100_000_000, |a| a.parse().unwrap());
    let threads = std::thread::available_parallelism().map_or(1, |p| p.get());
    let mut out = vec![0i32; n];
    let chunk = n.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (c, part) in out.chunks_mut(chunk).enumerate() {
            s.spawn(move || {
                for (j, x) in part.iter_mut().enumerate() {
                    *x = ((c * chunk + j) as f64).sqrt() as i32;
                }
            });
        }
    });
    let total: i64 = std::thread::scope(|s| {
        let hs: Vec<_> = out.chunks(chunk).map(|part| s.spawn(move || part.iter().map(|&x| x as i64).sum::<i64>())).collect();
        hs.into_iter().map(|h| h.join().unwrap()).sum()
    });
    println!("{total}");
}
