// Sends N messages to the SMTP server at URL with lettre, over the pooled connection of one transport. Usage: send URL N
use lettre::{Message, SmtpTransport, Transport};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (host, port) = a[1].trim_start_matches("smtp://").split_once(':').unwrap();
    let n: usize = a[2].parse().unwrap();
    let t = SmtpTransport::builder_dangerous(host).port(port.parse().unwrap()).build();
    for i in 0..n {
        let m = Message::builder()
            .from("me@example.com".parse().unwrap())
            .to("you@example.com".parse().unwrap())
            .subject(format!("Report {i}"))
            .body(String::from("Hello,\nthe numbers are in.\n"))
            .unwrap();
        t.send(&m).unwrap();
    }
    println!("{n}");
}
