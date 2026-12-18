use std::cmp::Reverse;
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<Reverse<i32>> = BinaryHeap::new();
    let mut x: i64 = 1;
    let mut sum: i64 = 0;
    for i in 0..2_000_000 {
        x = x * 48271 % 2147483647;
        h.push(Reverse((x % 1_000_000_000) as i32));
        if i % 2 == 1 {
            sum += h.pop().map_or(0, |r| r.0) as i64;
        }
    }
    let mut prev = -1;
    let mut sorted = true;
    while let Some(Reverse(v)) = h.pop() {
        if v < prev {
            sorted = false;
        }
        prev = v;
        sum += v as i64;
    }
    println!("{} {}", sum, sorted);
}
