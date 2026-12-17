// Downloads URL N times with ureq and prints the bytes. Usage: download URL N
use std::io::Read;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    let mut total = 0usize;
    for _ in 0..n {
        let mut b = Vec::new();
        ureq::get(&a[1]).call().unwrap().into_reader().read_to_end(&mut b).unwrap();
        total += b.len();
    }
    println!("{total}");
}
