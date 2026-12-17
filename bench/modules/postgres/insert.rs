// 20,000 inserts with parameters in one transaction; prints the count.
use postgres::{Client, NoTls};

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let url = std::fs::read_to_string(format!("{dir}/url.txt")).unwrap();
    let mut db = Client::connect(url.trim(), NoTls).unwrap();
    db.batch_execute("drop table if exists insert_rust; create table insert_rust(id serial primary key, name text, age int, score float8)").unwrap();
    let mut tx = db.transaction().unwrap();
    let st = tx.prepare("insert into insert_rust(name, age, score) values($1, $2, $3)").unwrap();
    for i in 0..20000i32 {
        tx.execute(&st, &[&format!("user{i}"), &(18 + i % 72), &((i % 10000) as f64 / 100.0)]).unwrap();
    }
    tx.commit().unwrap();
    let n: i64 = db.query_one("select count(*) from insert_rust", &[]).unwrap().get(0);
    println!("{n}");
}
