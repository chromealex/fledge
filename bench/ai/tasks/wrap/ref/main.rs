use std::io::{self, Read};

fn justify(words: &[&str], width: usize) -> String {
    let mut lines: Vec<Vec<&str>> = vec![Vec::new()];
    let mut size = 0;
    for &w in words {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && size + 1 + w.len() > width {
            lines.push(Vec::new());
            size = 0;
        }
        let line = lines.last_mut().unwrap();
        size += w.len() + if line.is_empty() { 0 } else { 1 };
        line.push(w);
    }
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if i == lines.len() - 1 || l.len() == 1 {
            out.push(l.join(" "));
            continue;
        }
        let gaps = l.len() - 1;
        let spaces = width - l.iter().map(|w| w.len()).sum::<usize>();
        let mut s = String::new();
        for j in 0..gaps {
            s.push_str(l[j]);
            s.push_str(&" ".repeat(spaces / gaps + usize::from(j < spaces % gaps)));
        }
        s.push_str(l[gaps]);
        out.push(s);
    }
    out.join("\n")
}

fn main() {
    let width: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut paras = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        let ws: Vec<&str> = line.split(|c| c == ' ' || c == '\t' || c == '\r').filter(|w| !w.is_empty()).collect();
        if !ws.is_empty() {
            cur.extend(ws);
        } else if !cur.is_empty() {
            paras.push(justify(&cur, width));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        paras.push(justify(&cur, width));
    }
    if !paras.is_empty() {
        println!("{}", paras.join("\n\n"));
    }
}
