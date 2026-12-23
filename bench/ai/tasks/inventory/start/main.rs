use std::collections::BTreeMap;
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut stock: BTreeMap<String, i64> = BTreeMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        let (cmd, item, n) = (parts[0], parts[1], parts[2].parse::<i64>().unwrap());
        match cmd {
            "add" => *stock.entry(item.to_string()).or_insert(0) += n,
            "remove" => {
                let have = stock.get(item).copied().unwrap_or(0);
                if have < n {
                    println!("error: not enough {}", item);
                } else {
                    stock.insert(item.to_string(), have - n);
                }
            }
            _ => {}
        }
    }
    for (item, n) in &stock {
        if *n > 0 {
            println!("{} {}", item, n);
        }
    }
}
