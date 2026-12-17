// Builds binary trees of depth d and counts their nodes; std::thread::scope splits the top 4 levels (16 threads),
// below that it is plain recursion.
struct Tree {
    kids: Option<Box<(Tree, Tree)>>,
}

fn build(depth: i32, split: i32) -> Tree {
    if depth == 0 {
        return Tree { kids: None };
    }
    let (a, b) = if split > 0 {
        std::thread::scope(|s| {
            let h = s.spawn(|| build(depth - 1, split - 1));
            let b = build(depth - 1, split - 1);
            (h.join().unwrap(), b)
        })
    } else {
        (build(depth - 1, 0), build(depth - 1, 0))
    };
    Tree { kids: Some(Box::new((a, b))) }
}

fn size(t: &Tree, split: i32) -> i64 {
    match &t.kids {
        None => 1,
        Some(k) if split > 0 => std::thread::scope(|s| {
            let h = s.spawn(|| size(&k.0, split - 1));
            1 + size(&k.1, split - 1) + h.join().unwrap()
        }),
        Some(k) => 1 + size(&k.0, 0) + size(&k.1, 0),
    }
}

fn main() {
    let depth: i32 = std::env::args().nth(1).map_or(20, |a| a.parse().unwrap());
    let mut total = 0;
    for _ in 0..10 {
        total += size(&build(depth, 4), 4);
    }
    println!("{total}");
}
