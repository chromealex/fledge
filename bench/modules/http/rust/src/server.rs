// The benchmark server in Rust: axum on tokio. Usage: server PORT THREADS
use axum::{extract::Query, routing::get, Json, Router};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
struct Item {
    id: i64,
    name: String,
    price: f64,
    tags: Vec<String>,
}

async fn hello() -> &'static str {
    "Hello, World!"
}

async fn items(q: Query<HashMap<String, String>>) -> Json<Vec<Item>> {
    let n: i64 = q.get("n").and_then(|s| s.parse().ok()).unwrap_or(10);
    Json((0..n).map(|i| Item { id: i, name: format!("item {i}"), price: i as f64 * 1.5, tags: vec!["a".into(), "b".into()] }).collect())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let port: u16 = a[1].parse().unwrap();
    let threads: usize = a[2].parse().unwrap();
    tokio::runtime::Builder::new_multi_thread().worker_threads(threads).enable_all().build().unwrap().block_on(async move {
        let app = Router::new().route("/", get(hello)).route("/items", get(items));
        let l = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.unwrap();
        axum::serve(l, app).await.unwrap();
    });
}
