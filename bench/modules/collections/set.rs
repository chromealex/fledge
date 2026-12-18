// std HashSet (SipHash, the default hasher)
use std::collections::HashSet;

fn main() {
    let mut s: HashSet<i32> = HashSet::new();
    let mut x: i64 = 1;
    for _ in 0..2_000_000 {
        x = x * 48271 % 2147483647;
        s.insert((x % 1_000_000) as i32);
    }
    let mut hits = 0;
    for _ in 0..2_000_000 {
        x = x * 48271 % 2147483647;
        if s.contains(&((x % 1_000_000) as i32)) {
            hits += 1;
        }
    }
    for _ in 0..500_000 {
        x = x * 48271 % 2147483647;
        s.remove(&((x % 1_000_000) as i32));
    }
    println!("{} {}", s.len(), hits);
}
