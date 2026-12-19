// pmap: n slots of floor(sqrt(i)) filled in parallel, then their parallel sum; rayon.
use rayon::prelude::*;

fn main() {
    let n: usize = std::env::args().nth(1).map_or(100_000_000, |a| a.parse().unwrap());
    let mut out = vec![0i32; n];
    out.par_iter_mut().enumerate().for_each(|(i, x)| *x = (i as f64).sqrt() as i32);
    let total: i64 = out.par_iter().map(|&x| x as i64).sum();
    println!("{total}");
}
