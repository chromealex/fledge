// Runs `echo` 1,000 times and keeps what it writes (std::process); prints the total length.
use std::process::Command;

fn main() {
    let mut total = 0;
    for i in 0..1000 {
        total += Command::new("echo").args(["run", &i.to_string()]).output().unwrap().stdout.len();
    }
    println!("{total}");
}
