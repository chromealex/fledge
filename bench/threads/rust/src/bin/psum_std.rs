// Sum of Collatz steps of 1..=n, std::thread: items dealt out in blocks from an atomic counter.
use std::sync::atomic::{AtomicI64, Ordering};

fn steps(n: i64) -> i64 {
    let (mut x, mut s) = (n, 0);
    while x != 1 {
        x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 };
        s += 1;
    }
    s
}

fn main() {
    let n: i64 = std::env::args().nth(1).map_or(20_000_000, |a| a.parse().unwrap());
    let threads = std::thread::available_parallelism().map_or(1, |p| p.get());
    let next = AtomicI64::new(1);
    const BLOCK: i64 = 10_000;
    let total: i64 = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut sum = 0;
                    loop {
                        let lo = next.fetch_add(BLOCK, Ordering::Relaxed);
                        if lo > n {
                            return sum;
                        }
                        for i in lo..(lo + BLOCK).min(n + 1) {
                            sum += steps(i);
                        }
                    }
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).sum()
    });
    println!("{total}");
}
