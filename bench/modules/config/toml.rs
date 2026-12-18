// Reads 2.5 MB of TOML into structs (toml + serde); prints the number of servers, the sum of their ports and of their cpus.
use serde::Deserialize;

#[derive(Deserialize)]
#[allow(dead_code)]
struct Limits {
    cpu: i32,
    mem: i32,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct Server {
    name: String,
    ip: String,
    port: i32,
    weight: f64,
    active: bool,
    tags: Vec<String>,
    limits: Limits,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct Fleet {
    title: String,
    version: i32,
    servers: Vec<Server>,
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(format!("{dir}/servers.toml")).unwrap();
    let f: Fleet = toml::from_str(&text).unwrap();
    let ports: i64 = f.servers.iter().map(|s| s.port as i64).sum();
    let cpus: i64 = f.servers.iter().map(|s| s.limits.cpu as i64).sum();
    println!("{} {} {}", f.servers.len(), ports, cpus);
}
