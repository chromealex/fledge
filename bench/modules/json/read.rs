// Reads 10 MB of JSON straight into structs; prints the number of users, the sum of their ages and the number of tags.
use serde::Deserialize;

#[derive(Deserialize)]
#[allow(dead_code)]
struct Address {
    city: String,
    zip: String,
    line: String,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct User {
    id: i64,
    name: String,
    email: String,
    age: i32,
    score: f64,
    active: bool,
    tags: Vec<String>,
    address: Address,
    note: Option<String>,
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/data.json")).unwrap();
    let users: Vec<User> = serde_json::from_str(&text).unwrap();
    let ages: i64 = users.iter().map(|u| u.age as i64).sum();
    let tags: usize = users.iter().map(|u| u.tags.len()).sum();
    println!("{} {} {}", users.len(), ages, tags);
}
