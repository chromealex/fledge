// 50 million floats from 0 to 1; prints a hundred times their mean.
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};

fn main() {
    let mut rng = SmallRng::seed_from_u64(7);
    let n = 50_000_000;
    let mut sum = 0.0f64;
    for _ in 0..n {
        sum += rng.random::<f64>();
    }
    println!("{}", (sum / n as f64 * 100.0 + 0.5) as i64);
}
