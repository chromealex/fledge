// See cells.fdg. The csv crate.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let mut out = String::new();
    for _ in 0..a[2].parse().unwrap() {
        let mut r = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(text.as_bytes());
        let rows: Vec<csv::StringRecord> = r.records().collect::<Result<_, _>>().unwrap();
        let fields: usize = rows.iter().map(|r| r.len()).sum();
        let bytes: usize = rows.iter().flat_map(|r| r.iter()).map(|f| f.len()).sum();
        out = format!("{} {} {}", rows.len(), fields, bytes);
    }
    println!("{out}");
}
