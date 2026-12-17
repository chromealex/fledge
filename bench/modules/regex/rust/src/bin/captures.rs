use regex::Regex;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let re = Regex::new(r"status=5\d\d took=(\d+)ms").unwrap();
    let (mut count, mut total) = (0, 0i64);
    for c in re.captures_iter(&text) {
        count += 1;
        total += c[1].parse::<i64>().unwrap();
    }
    println!("{} {}", count, total);
}
