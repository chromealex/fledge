// A million points {x, y, z, mass} in a Vec, moved K times; see points.fdg.
#[derive(Clone, Copy)]
struct Point { x: f64, y: f64, z: f64, mass: f64 }

fn moved(p: Point, dt: f64) -> Point { Point { x: p.x + dt * p.y, y: p.y - dt * p.x, z: p.z * 0.999 + dt, mass: p.mass } }
fn weighted(p: Point) -> Point { Point { x: p.x * p.mass, y: p.y * p.mass, z: p.z * p.mass, mass: p.mass } }
fn add(a: Point, b: Point) -> Point { Point { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z, mass: a.mass + b.mass } }
fn dist2(a: Point, b: Point) -> f64 {
    let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
    dx * dx + dy * dy + dz * dz
}

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let n = *a.first().unwrap_or(&1_000_000);
    let k = *a.get(1).unwrap_or(&50);
    let mut pts = Vec::with_capacity(n);
    let mut s: i64 = 42;
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let x = (s % 20000) as f64 / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        let y = (s % 20000) as f64 / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        pts.push(Point { x, y, z: (s % 1000) as f64 / 100.0, mass: 1.0 + (i % 7) as f64 });
    }
    let mut near = 0;
    let mut sum = Point { x: 0.0, y: 0.0, z: 0.0, mass: 0.0 };
    for _ in 0..k {
        sum = Point { x: 0.0, y: 0.0, z: 0.0, mass: 0.0 };
        for q in pts.iter_mut() {
            let p = moved(*q, 0.01);
            *q = p;
            sum = add(sum, weighted(p));
        }
        let c = Point { x: sum.x / sum.mass, y: sum.y / sum.mass, z: sum.z / sum.mass, mass: sum.mass };
        for p in &pts {
            if dist2(*p, c) < 2500.0 { near += 1; }
        }
    }
    println!("{} {} {}", near, (sum.x / sum.mass * 1e6) as i32, (sum.z / sum.mass * 1e6) as i32);
}
