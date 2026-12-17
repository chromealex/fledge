use std::fmt::Write;

fn main() {
    let mut csv = String::new();
    let mut x: i64 = 42;
    for i in 0..std::hint::black_box(1000000) {
        x = (x * 1103515245 + 12345) % 2147483648;
        writeln!(csv, "{i},item{},{}", x % 5000, x / 5000 % 1000).unwrap();
    }
    println!("{}", csv.len());

    let mut total = 0;
    let mut out: Vec<String> = Vec::new();
    for line in csv.trim().split('\n') {
        let cells: Vec<&str> = line.split(',').collect();
        let price: i64 = cells[2].parse().unwrap();
        if price >= 100 {
            total += price;
            out.push(cells[1].to_ascii_uppercase() + "=" + cells[2]);
        }
    }
    let result = out.join(";");
    println!("{total}");
    println!("{}", result.len());
    println!("{}", &result[..60]);
}
