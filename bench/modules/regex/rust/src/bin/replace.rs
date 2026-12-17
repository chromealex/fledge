use regex::Regex;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let re = Regex::new(r"\w+@example\.com").unwrap();
    println!("{}", re.replace_all(&text, "<email>").len());
}
