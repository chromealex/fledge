// Reads a .env file of 200,000 variables (dotenvy); prints their number and the total length of the values.
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut n = 0;
    let mut total = 0;
    for item in dotenvy::from_path_iter(format!("{dir}/app.env")).unwrap() {
        let (_, v) = item.unwrap();
        n += 1;
        total += v.len();
    }
    println!("{} {}", n, total);
}
