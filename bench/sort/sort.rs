use std::cmp::Reverse;

struct Person {
    id: i32,
    score: i32,
    name: String,
}

fn check(people: &[Person]) -> i64 {
    people.iter().fold(0, |h, p| (h * 31 + p.id as i64) % 1000000007)
}

fn main() {
    let mut people = Vec::new();
    let mut x: i64 = 42;
    for id in 0..std::hint::black_box(1000000) {
        x = (x * 1103515245 + 12345) % 2147483648;
        people.push(Person { id, score: (x / 1024 % 100000) as i32, name: format!("user{}", x % 900000) });
    }
    people.sort_by_key(|p| Reverse(p.score));
    println!("{}", check(&people));
    people.sort_by(|a, b| a.name.cmp(&b.name));
    println!("{}", check(&people));
}
