// Parses 10 MB of JSON into values; prints the number of users, the sum of their ages and the number of tags.
use serde_json::Value;

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/data.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let users = v.as_array().unwrap();
    let ages: i64 = users.iter().map(|u| u["age"].as_i64().unwrap()).sum();
    let tags: usize = users.iter().map(|u| u["tags"].as_array().unwrap().len()).sum();
    println!("{} {} {}", users.len(), ages, tags);
}
