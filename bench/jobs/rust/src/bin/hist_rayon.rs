// rayon: a histogram of 50M hashed numbers into 1024 AtomicI64 bins.
use rayon::prelude::*;
use std::sync::atomic::{AtomicI64, Ordering};

fn main() {
    let a: Vec<AtomicI64> = (0..1024).map(|_| AtomicI64::new(0)).collect();
    (0..50_000_000i64).into_par_iter().for_each(|i| {
        let h = (i * 2654435761) % 1024;
        a[h as usize].fetch_add(1, Ordering::SeqCst);
    });
    let mut check: i64 = 0;
    for k in 0..1024 {
        check += a[k].load(Ordering::SeqCst) * (k as i64 % 7);
    }
    println!("{}", check);
}
