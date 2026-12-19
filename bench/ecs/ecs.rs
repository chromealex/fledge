// The same as ecs.fdg: Vecs of Copy structs, changed in place.
#[derive(Clone, Copy)]
struct V3 { x: f64, y: f64, z: f64 }
#[derive(Clone, Copy)]
struct Transform { pos: V3, #[allow(dead_code)] scale: f64 }
#[derive(Clone, Copy)]
struct Velocity { lin: V3, damp: f64 }

fn update(tr: &mut [Transform], vel: &mut [Velocity], dt: f64) -> i64 {
    let mut bounces = 0;
    for (t, v) in tr.iter_mut().zip(vel.iter_mut()) {
        v.lin.y -= 9.81 * dt;
        let d = v.damp;
        v.lin.x *= d;
        v.lin.z *= d;
        t.pos.x += v.lin.x * dt;
        t.pos.y += v.lin.y * dt;
        t.pos.z += v.lin.z * dt;
        if t.pos.y < 0.0 {
            t.pos.y = -t.pos.y;
            v.lin.y = -v.lin.y * 0.9;
            bounces += 1;
        }
    }
    bounces
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (n, k): (usize, usize) = if a.len() > 2 { (a[1].parse().unwrap(), a[2].parse().unwrap()) } else { (100000, 1000) };
    let mut tr = Vec::with_capacity(n);
    let mut vel = Vec::with_capacity(n);
    let mut s: i64 = 42;
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let x = (s % 20000) as f64 / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        let y = (s % 10000) as f64 / 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        let vx = (s % 2000) as f64 / 100.0 - 10.0;
        tr.push(Transform { pos: V3 { x, y, z: 0.0 }, scale: 1.0 });
        vel.push(Velocity { lin: V3 { x: vx, y: 0.0, z: vx * 0.5 }, damp: 0.999 + (i % 7) as f64 / 10000.0 });
    }
    let mut bounces = 0;
    for _ in 0..k {
        bounces += update(&mut tr, &mut vel, 0.01);
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for t in &tr {
        cx += t.pos.x;
        cy += t.pos.y;
    }
    println!("{} {} {}", bounces, (cx / n as f64 * 1e6) as i64, (cy / n as f64 * 1e6) as i64);
}
