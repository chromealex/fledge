use std::fmt::Write as _;
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut ivs: Vec<(i64, i64)> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut p = l.split_whitespace().map(|x| x.parse::<i64>().unwrap());
            (p.next().unwrap(), p.next().unwrap())
        })
        .collect();
    ivs.sort();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (a, b) in ivs {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let mut out = String::new();
    for (a, b) in &merged {
        writeln!(out, "{} {}", a, b).unwrap();
    }
    let total: i64 = merged.iter().map(|(a, b)| b - a).sum();
    writeln!(out, "total {}", total).unwrap();
    print!("{}", out);
}
