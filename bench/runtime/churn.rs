// see churn.fdg
struct Node {
    id: i32,
    name: String,
    next: Vec<i32>,
}

fn work(t: i32, n: i32) -> i64 {
    let mut live: Vec<Box<Node>> = (0..1000).map(|i| Box::new(Node { id: i, name: String::new(), next: vec![] })).collect();
    let mut total = 0i64;
    for i in 0..n {
        let at = (i as i64 * 7 % 1000) as usize;
        let x = &live[at];
        total += x.id as i64 + x.name.len() as i64 + x.next.len() as i64;
        live[at] = Box::new(Node { id: i % 1000 + t, name: format!("node {}", i % 1000), next: vec![i, t, 3, 4] });
    }
    total
}

fn main() {
    let threads: i32 = std::env::args().nth(1).unwrap().parse().unwrap();
    let hs: Vec<_> = (0..threads).map(|t| std::thread::spawn(move || work(t, 20_000_000))).collect();
    println!("{}", hs.into_iter().map(|h| h.join().unwrap()).sum::<i64>());
}
