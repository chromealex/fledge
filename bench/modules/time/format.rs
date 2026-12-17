// Formats a million times in UTC; prints the total length and the last text.
use chrono::DateTime;

fn main() {
    let mut total = 0;
    let mut last = String::new();
    for i in 0..1_000_000i64 {
        let t = 1_700_000_000_000 + i * 7_919_123;
        last = DateTime::from_timestamp_millis(t).unwrap().format("%Y-%m-%dT%H:%M:%S %a %b %j").to_string();
        total += last.len();
    }
    println!("{}", total);
    println!("{}", last);
}
