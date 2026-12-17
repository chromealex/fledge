fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut r = csv::Reader::from_path(format!("{dir}/sales.csv")).unwrap();
    let (mut rows, mut qty) = (0, 0i64);
    for rec in r.records() {
        let rec = rec.unwrap();
        rows += 1;
        qty += rec[4].parse::<i64>().unwrap();
    }
    println!("{} {}", rows, qty);
}
