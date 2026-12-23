use std::collections::BTreeMap;
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut stock: BTreeMap<String, i64> = BTreeMap::new();
    let mut done: Vec<(String, i64)> = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "report" => {
                let left: Vec<i64> = stock.values().copied().filter(|n| *n > 0).collect();
                println!("report: {} items, {} units", left.len(), left.iter().sum::<i64>());
                continue;
            }
            "undo" => {
                match done.pop() {
                    Some((item, n)) => *stock.get_mut(&item).unwrap() -= n,
                    None => println!("error: nothing to undo"),
                }
                continue;
            }
            _ => {}
        }
        let (cmd, item, n) = (parts[0], parts[1], parts[2].parse::<i64>().unwrap());
        match cmd {
            "add" => {
                *stock.entry(item.to_string()).or_insert(0) += n;
                done.push((item.to_string(), n));
            }
            "remove" => {
                let have = stock.get(item).copied().unwrap_or(0);
                if have < n {
                    println!("error: not enough {}", item);
                } else {
                    stock.insert(item.to_string(), have - n);
                    done.push((item.to_string(), -n));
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
