// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
use rusqlite::{params, Connection};

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let path = format!("{dir}/insert-rust.db");
    let _ = std::fs::remove_file(&path);
    let mut db = Connection::open(&path).unwrap();
    db.execute("create table users(id integer primary key, name text not null, age int not null, score real not null)", []).unwrap();
    let tx = db.transaction().unwrap();
    {
        let mut st = tx.prepare("insert into users(name, age, score) values(?, ?, ?)").unwrap();
        for i in 0..200000i64 {
            st.execute(params![format!("user{i}"), 18 + i % 72, (i % 10000) as f64 / 100.0]).unwrap();
        }
    }
    tx.commit().unwrap();
    let n: i64 = db.query_row("select count(*) from users", [], |r| r.get(0)).unwrap();
    println!("{n}");
}
