// An array of floor(sqrt(i)) for i < n, then its sum; rayon.
use rayon::prelude::*;

fn main() {
    let n: usize = std::env::args().nth(1).map_or(100_000_000, |a| a.parse().unwrap());
    let out: Vec<i32> = (0..n).into_par_iter().map(|i| (i as f64).sqrt() as i32).collect();
    let total: i64 = out.par_iter().map(|&x| x as i64).sum();
    println!("{total}");
}
