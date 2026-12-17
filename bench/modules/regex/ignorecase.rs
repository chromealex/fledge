use regex::Regex;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/log.txt")).unwrap();
    let re = Regex::new(r"(?i)timeout|refused").unwrap();
    println!("{}", re.find_iter(&text).count());
}
