// Dynamic dispatch: 1e8 calls of area() through Box<dyn Shape> on 1000 shapes of 4 types in a pseudo-random order.
trait Shape {
    fn area(&self) -> f64;
}
struct Circle { r: f64 }
struct Rect { w: f64, h: f64 }
struct Square { a: f64 }
struct Tri { b: f64, h: f64 }
impl Shape for Circle { fn area(&self) -> f64 { 3.14159 * self.r * self.r } }
impl Shape for Rect { fn area(&self) -> f64 { self.w * self.h } }
impl Shape for Square { fn area(&self) -> f64 { self.a * self.a } }
impl Shape for Tri { fn area(&self) -> f64 { 0.5 * self.b * self.h } }

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = Vec::new();
    let mut seed: i64 = 12345;
    for i in 0..1000 {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let x = (i % 10) as f64 + 1.0;
        match seed / 65536 % 4 {
            0 => shapes.push(Box::new(Circle { r: x })),
            1 => shapes.push(Box::new(Rect { w: x, h: 2.0 })),
            2 => shapes.push(Box::new(Square { a: x })),
            _ => shapes.push(Box::new(Tri { b: x, h: 3.0 })),
        }
    }
    let mut total = 0.0;
    for _ in 0..100000 {
        for s in &shapes {
            total += s.area();
        }
    }
    println!("{}", total);
}
