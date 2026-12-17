// Parses a million times with offsets; prints the sum of their seconds.
use chrono::DateTime;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/times.txt")).unwrap();
    let mut sum: i64 = 0;
    for line in text.lines() {
        sum += DateTime::parse_from_str(line, "%Y-%m-%dT%H:%M:%S%z").unwrap().timestamp();
    }
    println!("{}", sum);
}
