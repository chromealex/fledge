// NFC of 16 MB of decomposed text; prints the length in bytes.
use unicode_normalization::UnicodeNormalization;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/nfd.txt")).unwrap();
    let nfc: String = text.nfc().collect();
    println!("{}", nfc.len());
}
