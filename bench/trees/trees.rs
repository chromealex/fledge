struct Tree {
    kids: Option<Box<(Tree, Tree)>>,
}

fn build(depth: i32) -> Tree {
    if depth == 0 {
        return Tree { kids: None };
    }
    Tree { kids: Some(Box::new((build(depth - 1), build(depth - 1)))) }
}

fn size(t: &Tree) -> i32 {
    match &t.kids {
        None => 1,
        Some(k) => 1 + size(&k.0) + size(&k.1),
    }
}

fn main() {
    let top = std::hint::black_box(16);
    let long = build(top);
    let mut depth = 4;
    while depth <= top {
        let rounds = 1 << (top - depth + 4);
        let total: i32 = (0..rounds).map(|_| size(&build(depth))).sum();
        println!("{rounds} trees of depth {depth}: {total}");
        depth += 4;
    }
    println!("{}", size(&long));
}
