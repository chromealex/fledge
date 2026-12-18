// Runs `cat` on a 20 MB file 10 times and keeps its output (std::process); prints the total length.
use std::process::Command;

fn main() {
    let file = format!("{}/big.txt", std::env::args().nth(1).unwrap());
    let mut total = 0;
    for _ in 0..10 {
        total += Command::new("cat").arg(&file).output().unwrap().stdout.len();
    }
    println!("{total}");
}
