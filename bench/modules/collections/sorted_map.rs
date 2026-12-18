use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<i32, i32> = BTreeMap::new();
    let mut x: i64 = 1;
    for i in 0..500_000 {
        x = x * 48271 % 2147483647;
        m.insert((x % 2_000_000) as i32, i);
    }
    let (mut found, mut sum) = (0, 0i64);
    for _ in 0..500_000 {
        x = x * 48271 % 2147483647;
        if let Some(v) = m.get(&((x % 2_000_000) as i32)) {
            found += 1;
            sum += *v as i64;
        }
    }
    for _ in 0..100_000 {
        x = x * 48271 % 2147483647;
        m.remove(&((x % 2_000_000) as i32));
    }
    let mut inside = 0;
    for _ in 0..10_000 {
        x = x * 48271 % 2147483647;
        let lo = (x % 2_000_000) as i32;
        inside += m.range(lo..lo + 1000).count();
    }
    let (mut check, mut i) = (0i64, 0i64);
    for k in m.keys() {
        i += 1;
        check += *k as i64 * (i % 7);
    }
    println!("{} {} {} {} {}", m.len(), found, sum, inside, check);
}
