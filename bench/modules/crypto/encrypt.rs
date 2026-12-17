// XChaCha20-Poly1305: 64 MB encrypted and decrypted in pieces of 1 MB; prints the bytes that came back.
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use chacha20poly1305::XChaCha20Poly1305;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let data = std::fs::read(format!("{dir}/data.bin")).unwrap();
    let key = XChaCha20Poly1305::generate_key(&mut OsRng);
    let c = XChaCha20Poly1305::new(&key);
    let mut back = 0usize;
    for part in data.chunks(1 << 20) {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut boxed = nonce.to_vec();
        boxed.extend(c.encrypt(&nonce, part).unwrap());
        let (n, ct) = boxed.split_at(24);
        if c.decrypt(n.into(), ct).unwrap() == part {
            back += part.len();
        }
    }
    println!("{back}");
}
