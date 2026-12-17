// Walks a tree of 20,000 files (walkdir); prints their number and total size.
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let (mut n, mut total) = (0, 0u64);
    for e in walkdir::WalkDir::new(format!("{dir}/tree")) {
        let e = e.unwrap();
        if e.file_type().is_file() {
            n += 1;
            total += e.metadata().unwrap().len();
        }
    }
    println!("{} {}", n, total);
}
