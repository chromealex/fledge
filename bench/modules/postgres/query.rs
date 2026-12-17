// Reads all 50,000 rows of a table four times; prints the sums of ages, of name lengths and of scores.
use postgres::{Client, NoTls};

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let url = std::fs::read_to_string(format!("{dir}/url.txt")).unwrap();
    let mut db = Client::connect(url.trim(), NoTls).unwrap();
    let st = db.prepare("select id, name, age, score from users").unwrap();
    let (mut ages, mut names, mut score) = (0i64, 0usize, 0.0f64);
    for _ in 0..4 {
        for r in db.query(&st, &[]).unwrap() {
            let name: String = r.get(1);
            let age: i32 = r.get(2);
            let s: f64 = r.get(3);
            names += name.len();
            ages += age as i64;
            score += s;
        }
    }
    println!("{ages}\n{names}\n{}", score as i64);
}
