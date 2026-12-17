use serde::Deserialize;

#[derive(Deserialize)]
#[allow(dead_code)]
struct Sale {
    id: i32,
    name: String,
    city: String,
    amount: f64,
    qty: i32,
    date: String,
    note: String,
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/sales.csv")).unwrap();
    let mut r = csv::Reader::from_reader(text.as_bytes());
    let sales: Vec<Sale> = r.deserialize().collect::<Result<_, _>>().unwrap();
    let cents: i64 = sales.iter().map(|s| (s.amount * 100.0 + 0.5).floor() as i64).sum();
    let qty: i64 = sales.iter().map(|s| s.qty as i64).sum();
    println!("{} {} {}", sales.len(), cents, qty);
}
