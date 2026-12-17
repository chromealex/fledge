// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
use rusqlite::Connection;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let db = Connection::open(format!("{dir}/users.db")).unwrap();
    let (mut ages, mut names, mut score) = (0i64, 0usize, 0.0f64);
    for _ in 0..5 {
        let mut st = db.prepare_cached("select id, name, age, score from users").unwrap();
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, f64>(3)?))).unwrap();
        for r in rows {
            let (_, name, age, s) = r.unwrap();
            names += name.len();
            ages += age;
            score += s;
        }
    }
    println!("{ages}\n{names}\n{}", score as i64);
}
