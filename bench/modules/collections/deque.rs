use std::collections::VecDeque;

fn main() {
    let mut d: VecDeque<i32> = VecDeque::new();
    let mut sum: i64 = 0;
    for i in 0..10_000_000 {
        d.push_back(i);
        if i % 3 == 0 {
            d.push_front(i);
        }
        if i % 2 == 0 {
            sum += d.pop_front().unwrap_or(0) as i64;
        }
        if i % 5 == 0 {
            sum += d.pop_back().unwrap_or(0) as i64;
        }
    }
    println!("{} {}", d.len(), sum);
}
