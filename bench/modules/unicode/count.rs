// Code points, display width and letters of 16 MB of text in nine scripts.
use unicode_width::UnicodeWidthStr;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/text.txt")).unwrap();
    println!("{}", text.chars().count());
    println!("{}", text.width());
    println!("{}", text.chars().filter(|c| c.is_alphabetic()).count());
}
