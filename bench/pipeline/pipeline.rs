fn main() {
    let xs: Vec<i64> = (0..std::hint::black_box(5000000)).map(|i| i * 7919 % 1000003).collect();
    let mut total = 0;
    for r in 1..21 {
        let low = r * 40000;
        total += xs.iter().filter(|x| **x > low).map(|x| x * r % 1000).sum::<i64>();
    }
    println!("{total}");
}
