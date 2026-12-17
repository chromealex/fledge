// gzip of a 32 MB log and back; prints the size and whether the text came back.
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::io::{Read, Write};

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read(format!("{dir}/log.txt")).unwrap();
    let mut e = GzEncoder::new(Vec::new(), Compression::new(6));
    e.write_all(&text).unwrap();
    let packed = e.finish().unwrap();
    let mut back = Vec::new();
    GzDecoder::new(&packed[..]).read_to_end(&mut back).unwrap();
    println!("{}\n{}", back.len(), back == text);
}
