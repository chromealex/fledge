// wcount: words of a file counted with rayon over THREADS chunks, a HashMap per chunk, merged at the end.
use rayon::prelude::*;
use std::collections::HashMap;

fn count(text: &[u8], lo: usize, hi: usize) -> HashMap<&[u8], u64> {
    let mut m = HashMap::new();
    let mut i = lo;
    if i > 0 {
        while i < hi && !text[i - 1].is_ascii_whitespace() {
            i += 1; // the word that starts before lo belongs to the chunk before
        }
    }
    while i < hi {
        if text[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let j = i + text[i..].iter().position(|b| b.is_ascii_whitespace()).unwrap_or(text.len() - i);
        *m.entry(&text[i..j]).or_insert(0) += 1;
        i = j;
    }
    m
}

fn main() {
    let text = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let parts: usize = std::env::var("THREADS").map_or(28, |t| t.parse().unwrap());
    let maps: Vec<_> =
        (0..parts).into_par_iter().map(|p| count(&text, text.len() * p / parts, text.len() * (p + 1) / parts)).collect();
    let mut counts: HashMap<&[u8], u64> = HashMap::new();
    for m in maps {
        for (w, c) in m {
            *counts.entry(w).or_insert(0) += c;
        }
    }
    let words: u64 = counts.values().sum();
    let mut top: Vec<_> = counts.iter().collect();
    top.sort_unstable_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("words {words} distinct {}", counts.len());
    for (w, c) in top.iter().take(10) {
        println!("{} {c}", String::from_utf8_lossy(w));
    }
}
