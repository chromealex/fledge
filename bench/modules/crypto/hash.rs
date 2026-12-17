// SHA-256 and BLAKE2b of 64 MB, four times; prints the hashes.
use blake2::{digest::consts::U32, Blake2b, Digest};
use sha2::Sha256;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let data = std::fs::read(format!("{dir}/data.bin")).unwrap();
    let (mut a, mut b) = (String::new(), String::new());
    for _ in 0..4 {
        a = hex(&Sha256::digest(&data));
        b = hex(&Blake2b::<U32>::digest(&data));
    }
    println!("{a}\n{b}");
}
