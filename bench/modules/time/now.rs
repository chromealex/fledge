// Reads the wall clock and the monotonic clock 10 million times each.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let mut recent = 0;
    let mut ok = 0;
    let mut last = Instant::now();
    for _ in 0..10_000_000 {
        if SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() > 1_600_000_000_000 {
            recent += 1;
        }
        let m = Instant::now();
        if m >= last {
            ok += 1;
        }
        last = m;
    }
    println!("{}", recent);
    println!("{}", ok);
}
