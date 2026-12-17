// The llm benchmark in Rust: reqwest (blocking) and serde_json, the Anthropic Messages API by hand.
// `client URL calls N` or `client URL stream`; prints the same sum as client.fdg.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};

fn request(c: &reqwest::blocking::Client, url: &str, prompt: &str, stream: bool) -> reqwest::blocking::Response {
    let mut body = json!({
        "model": "claude-opus-5-5",
        "max_tokens": 16000,
        "messages": [{"role": "user", "content": prompt}],
    });
    if stream {
        body["stream"] = json!(true);
    }
    let r = c
        .post(format!("{url}/v1/messages"))
        .header("x-api-key", "bench")
        .header("anthropic-version", "2026-10-21")
        .json(&body)
        .send()
        .expect("request failed");
    if !r.status().is_success() {
        panic!("status {}", r.status());
    }
    r
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let c = reqwest::blocking::Client::builder().timeout(None).build().unwrap();
    if a[1] == "calls" {
        let mut total: i64 = 0;
        for _ in 0..a[2].parse::<i64>().unwrap() {
            let v: Value = request(&c, &a[0], "Say hello.", false).json().unwrap();
            let mut text = String::new();
            for b in v["content"].as_array().unwrap() {
                if b["type"] == "text" {
                    text += b["text"].as_str().unwrap();
                }
            }
            total += text.len() as i64 + v["usage"]["output_tokens"].as_i64().unwrap();
        }
        println!("{total}");
    } else {
        let r = request(&c, &a[0], "Write a long text.", true);
        let (mut text, mut counted, mut out) = (String::new(), 0i64, 0i64);
        for line in BufReader::new(r).lines() {
            let line = line.unwrap();
            let Some(d) = line.strip_prefix("data:") else { continue };
            let v: Value = serde_json::from_str(d.trim()).unwrap();
            match v["type"].as_str().unwrap_or("") {
                "content_block_delta" if v["delta"]["type"] == "text_delta" => {
                    let t = v["delta"]["text"].as_str().unwrap();
                    counted += t.len() as i64;
                    text += t;
                }
                "message_delta" => out = v["usage"]["output_tokens"].as_i64().unwrap_or(0),
                "error" => panic!("{}", v["error"]["message"]),
                _ => {}
            }
        }
        println!("{}", counted + text.len() as i64 + out);
    }
}
