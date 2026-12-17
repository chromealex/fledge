// Copies a tree of 20,000 files (walkdir and std::fs), counts the copies, and removes them.
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let (from, to) = (format!("{dir}/tree"), format!("{dir}/copy"));
    for e in walkdir::WalkDir::new(&from) {
        let e = e.unwrap();
        let target = Path::new(&to).join(e.path().strip_prefix(&from).unwrap());
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
        } else {
            std::fs::copy(e.path(), &target).unwrap();
        }
    }
    let n = walkdir::WalkDir::new(&to).into_iter().filter(|e| e.as_ref().unwrap().file_type().is_file()).count();
    println!("{}", n);
    std::fs::remove_dir_all(&to).unwrap();
}
