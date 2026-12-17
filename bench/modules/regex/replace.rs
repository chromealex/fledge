use regex::Regex;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/log.txt")).unwrap();
    let re = Regex::new(r"\w+@example\.com").unwrap();
    println!("{}", re.replace_all(&text, "<email>").len());
}
