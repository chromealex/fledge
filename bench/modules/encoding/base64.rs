// Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let data = std::fs::read(format!("{dir}/data.bin")).unwrap();
    let text = STANDARD.encode(&data);
    let back = STANDARD.decode(&text).unwrap();
    println!("{}", text.len());
    println!("{}", back == data);
}
