// 20,000 lookups of a row by its key; prints the sum of the ages found.
use postgres::{Client, NoTls};

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let url = std::fs::read_to_string(format!("{dir}/url.txt")).unwrap();
    let mut db = Client::connect(url.trim(), NoTls).unwrap();
    let st = db.prepare("select age from users where id = $1").unwrap();
    let mut ages = 0i64;
    for i in 0..20000i32 {
        let id = 1 + i * 7919 % 50000;
        let age: i32 = db.query_one(&st, &[&id]).unwrap().get(0);
        ages += age as i64;
    }
    println!("{ages}");
}
