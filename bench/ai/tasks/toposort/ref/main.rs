use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut deps: HashMap<String, BTreeSet<String>> = HashMap::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let (name, rest) = line.split_once(':').unwrap();
        let name = name.trim().to_string();
        deps.entry(name.clone()).or_default();
        for d in rest.split_whitespace() {
            deps.entry(d.to_string()).or_default();
            deps.get_mut(&name).unwrap().insert(d.to_string());
        }
    }
    let mut users: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut waiting: HashMap<&str, usize> = HashMap::new();
    for (n, ds) in &deps {
        waiting.insert(n, ds.len());
        for d in ds {
            users.entry(d.as_str()).or_default().push(n);
        }
    }
    let mut ready: BinaryHeap<Reverse<&str>> = waiting.iter().filter(|(_, c)| **c == 0).map(|(n, _)| Reverse(*n)).collect();
    let mut order = Vec::new();
    while let Some(Reverse(n)) = ready.pop() {
        order.push(n);
        for u in users.get(n).map(|v| v.as_slice()).unwrap_or(&[]) {
            let c = waiting.get_mut(u).unwrap();
            *c -= 1;
            if *c == 0 {
                ready.push(Reverse(u));
            }
        }
    }
    if order.len() != deps.len() {
        println!("cycle");
    } else if !order.is_empty() {
        println!("{}", order.join("\n"));
    }
}
