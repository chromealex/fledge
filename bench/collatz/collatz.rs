fn main() {
    let limit = std::hint::black_box(5_000_000i64);
    let (mut best, mut best_n) = (0i64, 0i64);
    for i in 1..limit {
        let (mut n, mut steps) = (i, 0i64);
        while n != 1 {
            n = if n & 1 == 0 { n >> 1 } else { 3 * n + 1 };
            steps += 1;
        }
        if steps > best {
            best = steps;
            best_n = i;
        }
    }
    println!("{best_n}");
}
