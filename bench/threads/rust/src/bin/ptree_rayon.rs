// Builds binary trees of depth d in parallel and counts their nodes in parallel, rayon::join.
struct Tree {
    kids: Option<Box<(Tree, Tree)>>,
}

fn build(depth: i32) -> Tree {
    if depth == 0 {
        return Tree { kids: None };
    }
    let (a, b) = rayon::join(|| build(depth - 1), || build(depth - 1));
    Tree { kids: Some(Box::new((a, b))) }
}

fn size(t: &Tree) -> i64 {
    match &t.kids {
        None => 1,
        Some(k) => {
            let (a, b) = rayon::join(|| size(&k.0), || size(&k.1));
            1 + a + b
        }
    }
}

fn main() {
    let depth: i32 = std::env::args().nth(1).map_or(20, |a| a.parse().unwrap());
    let mut total = 0;
    for _ in 0..10 {
        total += size(&build(depth));
    }
    println!("{total}");
}
