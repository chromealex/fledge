// See gz.fdg. flate2 with its default backend.
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::io::{Read, Write};

fn pack(d: &[u8]) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::new(6));
    e.write_all(d).unwrap();
    e.finish().unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[2]).unwrap();
    if a[1] == "save" {
        return std::fs::write(&a[3], pack(&data)).unwrap();
    }
    let mut n = 0;
    for _ in 0..a[3].parse().unwrap() {
        n = if a[1] == "pack" {
            pack(&data).len()
        } else {
            let mut out = Vec::new();
            GzDecoder::new(&data[..]).read_to_end(&mut out).unwrap();
            out.len()
        };
    }
    println!("{n}");
}
