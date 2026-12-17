use std::collections::HashMap;

fn word(mut n: i32) -> String {
    let mut s = String::new();
    loop {
        s.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
        if n == 0 {
            return s;
        }
    }
}

fn main() {
    let mut words = Vec::new();
    let mut x: i64 = 42;
    for _ in 0..std::hint::black_box(3000000) {
        x = (x * 1103515245 + 12345) % 2147483648;
        words.push(word(((x / 64 % 300) * (x / 65536 % 300)) as i32));
    }
    let text = words.join(" ");

    let mut counts: HashMap<&str, i32> = HashMap::new();
    for w in text.split(' ') {
        *counts.entry(w).or_insert(0) += 1;
    }
    let mut top: Vec<(&str, i32)> = counts.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    println!("{}", top.len());
    for (w, n) in &top[..10] {
        println!("{w} {n}");
    }
}
