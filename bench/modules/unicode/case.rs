// Upper and lower case of 16 MB of text in nine scripts; prints the lengths in bytes.
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/text.txt")).unwrap();
    let up = text.to_uppercase();
    let lo = text.to_lowercase();
    println!("{}", up.len());
    println!("{}", lo.len());
}
