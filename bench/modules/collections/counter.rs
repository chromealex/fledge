use std::collections::HashMap;

fn main() {
    let mut c: HashMap<i32, i32> = HashMap::new();
    let mut x: i64 = 1;
    for _ in 0..5_000_000 {
        x = x * 48271 % 2147483647;
        *c.entry((x % 100_000) as i32).or_insert(0) += 1;
    }
    let mut counts: Vec<i32> = c.values().copied().collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    let mut out = c.len().to_string();
    for n in &counts[..5] {
        out += &format!(" {}", n);
    }
    println!("{}", out);
}
