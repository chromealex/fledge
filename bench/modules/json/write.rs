// Reads 10 MB of JSON into structs and writes them back as compact JSON; prints its size in bytes.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Address {
    city: String,
    zip: String,
    line: String,
}

#[derive(Deserialize, Serialize)]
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
    println!("{}", serde_json::to_string(&users).unwrap().len());
}
