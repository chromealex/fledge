// N round trips of a message of B bytes to an echo server in the same program (tungstenite, a thread per
// connection). Usage: echo N B
use std::net::TcpListener;
use tungstenite::{accept, connect, Message};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[1].parse().unwrap();
    let msg = "x".repeat(a[2].parse().unwrap());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            std::thread::spawn(move || {
                let s = s.unwrap();
                s.set_nodelay(true).unwrap();
                let mut ws = accept(s).unwrap();
                while let Ok(m) = ws.read() {
                    if m.is_text() || m.is_binary() {
                        if ws.send(m).is_err() {
                            break;
                        }
                    }
                }
            });
        }
    });
    let (mut c, _) = connect(format!("ws://127.0.0.1:{port}/")).unwrap();
    if let tungstenite::stream::MaybeTlsStream::Plain(s) = c.get_mut() {
        s.set_nodelay(true).unwrap();
    }
    let mut bytes = 0usize;
    for _ in 0..n {
        c.send(Message::text(msg.clone())).unwrap();
        bytes += c.read().unwrap().len();
    }
    println!("{bytes}");
}
