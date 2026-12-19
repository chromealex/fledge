// The same with a Rust enum and match: what Fledge makes of an interface value.
enum Shape { Circle(f64), Rect(f64, f64), Square(f64), Tri(f64, f64) }
fn area(s: &Shape) -> f64 {
    match s {
        Shape::Circle(r) => 3.14159 * r * r,
        Shape::Rect(w, h) => w * h,
        Shape::Square(a) => a * a,
        Shape::Tri(b, h) => 0.5 * b * h,
    }
}
fn main() {
    let mut shapes = Vec::new();
    let mut seed: i64 = 12345;
    for i in 0..1000 {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let x = (i % 10) as f64 + 1.0;
        shapes.push(match seed / 65536 % 4 {
            0 => Shape::Circle(x),
            1 => Shape::Rect(x, 2.0),
            2 => Shape::Square(x),
            _ => Shape::Tri(x, 3.0),
        });
    }
    let mut total = 0.0;
    for _ in 0..100000 {
        for s in &shapes {
            total += area(s);
        }
    }
    println!("{}", total);
}
