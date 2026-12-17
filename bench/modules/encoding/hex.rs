// Hex of 32 MB and back; prints the length of the text and whether the bytes came back.
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let data = std::fs::read(format!("{dir}/data.bin")).unwrap();
    let text = hex::encode(&data);
    let back = hex::decode(&text).unwrap();
    println!("{}", text.len());
    println!("{}", back == data);
}
