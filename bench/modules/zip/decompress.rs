// Reads a gzip file of a 32 MB log and counts the requests with status 404.
use flate2::read::GzDecoder;
use std::io::Read;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let packed = std::fs::read(format!("{dir}/log.txt.gz")).unwrap();
    let mut text = String::new();
    GzDecoder::new(&packed[..]).read_to_string(&mut text).unwrap();
    println!("{}\n{}", text.len(), text.matches("\" 404 ").count());
}
