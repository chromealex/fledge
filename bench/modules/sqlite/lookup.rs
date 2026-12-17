// 100,000 lookups of a row by its key; prints the sum of the ages found.
use rusqlite::Connection;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let db = Connection::open(format!("{dir}/users.db")).unwrap();
    let mut st = db.prepare("select age from users where id = ?").unwrap();
    let mut ages = 0i64;
    for i in 0..100000i64 {
        let id = 1 + i * 7919 % 200000;
        ages += st.query_row([id], |r| r.get::<_, i64>(0)).unwrap();
    }
    println!("{ages}");
}
