// The http workload in Rust: axum on a tokio multi-thread runtime of THREADS workers. Usage: server PORT
use axum::{routing::get, Router};

async fn hello() -> &'static str {
    "Hello, World!"
}

fn main() {
    let port: u16 = std::env::args().nth(1).unwrap().parse().unwrap();
    let threads: usize = std::env::var("THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(28);
    tokio::runtime::Builder::new_multi_thread().worker_threads(threads).enable_all().build().unwrap().block_on(async move {
        let app = Router::new().route("/", get(hello));
        let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        axum::serve(l, app).await.unwrap();
    });
}
