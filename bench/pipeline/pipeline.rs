fn main() {
    let xs: Vec<i32> = (0..std::hint::black_box(5000000)).map(|i| (i as i64 * 7919 % 1000003) as i32).collect();
    let mut total: i64 = 0;
    for r in 1..21 {
        let low = r * 40000;
        total += xs.iter().filter(|x| **x > low).map(|x| (x * r % 1000) as i64).sum::<i64>();
    }
    println!("{total}");
}
