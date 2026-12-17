// Packs the first 8 MB of a log as 2,000 files of 4 KB into a zip archive, then reads all files back.
use std::io::{Read, Write};
use zip::write::SimpleFileOptions;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read(format!("{dir}/log.txt")).unwrap();
    let path = format!("{dir}/rust.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..2000 {
        w.start_file(format!("logs/part{i}.txt"), opts).unwrap();
        w.write_all(&text[i * 4096..(i + 1) * 4096]).unwrap();
    }
    w.finish().unwrap();
    let mut a = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut total = 0;
    for i in 0..a.len() {
        let mut f = a.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        total += data.len();
    }
    println!("2000\n{total}");
}
