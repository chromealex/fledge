use std::collections::HashMap;
use std::io::{self, Read, Write};

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut text = Vec::new();
    io::stdin().read_to_end(&mut text).unwrap();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for w in text.split(|c| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()) {
        let w = String::from_utf8(w.to_ascii_lowercase()).unwrap();
        *counts.entry(w).or_insert(0) += 1;
    }
    let mut es: Vec<_> = counts.into_iter().collect();
    es.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out = io::stdout().lock();
    for (w, c) in es.iter().take(n) {
        writeln!(out, "{} {}", w, c).unwrap();
    }
}
