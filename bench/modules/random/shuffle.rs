// Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
use rand::rngs::SmallRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::SeedableRng;

fn main() {
    let mut rng = SmallRng::seed_from_u64(1);
    let mut items: Vec<i32> = (0..10_000_000).collect();
    for _ in 0..5 {
        items.shuffle(&mut rng);
    }
    let mut picked: i64 = 0;
    for _ in 0..1_000_000 {
        picked += *items.choose(&mut rng).unwrap() as i64;
    }
    println!("{}", items.iter().map(|&x| x as i64).sum::<i64>());
    println!("{}", picked > 0);
}
