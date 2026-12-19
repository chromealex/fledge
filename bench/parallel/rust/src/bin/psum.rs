// psum: sum of the Collatz steps of 1..n, rayon par_iter with sum.
use rayon::prelude::*;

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
    let total: i64 = (1..=n).into_par_iter().map(steps).sum();
    println!("{total}");
}
