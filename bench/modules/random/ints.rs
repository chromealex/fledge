// 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};

fn main() {
    let mut rng = SmallRng::seed_from_u64(42);
    let n: i64 = 50_000_000;
    let mut sum: i64 = 0;
    for _ in 0..n {
        sum += rng.random_range(1..=100i32) as i64;
    }
    println!("{}", (sum * 10 + n / 2) / n);
}
