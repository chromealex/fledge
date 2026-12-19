// psort: n numbers fmix32(i) >> 1 made with par_iter, sorted with rayon's par_sort_unstable.
use rayon::prelude::*;

fn fmix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EBCA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2AE35);
    x ^ (x >> 16)
}

fn main() {
    let n: usize = std::env::args().nth(1).map_or(50_000_000, |a| a.parse().unwrap());
    let mut a: Vec<u32> = (0..n as u32).into_par_iter().map(|i| fmix32(i) >> 1).collect();
    a.par_sort_unstable();
    let sum: u64 = a.par_iter().map(|&x| x as u64).sum();
    println!("{sum} {} {} {} {} {}", a[0], a[n / 4], a[n / 2], a[3 * n / 4], a[n - 1]);
}
