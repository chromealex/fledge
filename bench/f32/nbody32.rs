// n-body of bench/nbody in f32. Argument: steps (default 5000000).
#[derive(Clone, Copy)]
struct Body { x: f32, y: f32, z: f32, vx: f32, vy: f32, vz: f32, m: f32 }
impl Body {
    fn new(x: f32, y: f32, z: f32, vx: f32, vy: f32, vz: f32, m: f32) -> Body { Body { x, y, z, vx, vy, vz, m } }
}
fn advance(bodies: &mut [Body; 5], dt: f32) {
    for i in 0..5 {
        let (head, rest) = bodies.split_at_mut(i + 1);
        let a = &mut head[i];
        for b in rest {
            let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
            let d2 = dx * dx + dy * dy + dz * dz;
            let mag = dt / (d2 * d2.sqrt());
            let (mb, ma) = (b.m * mag, a.m * mag);
            a.vx -= dx * mb;
            a.vy -= dy * mb;
            a.vz -= dz * mb;
            b.vx += dx * ma;
            b.vy += dy * ma;
            b.vz += dz * ma;
        }
    }
    for a in bodies {
        a.x += dt * a.vx;
        a.y += dt * a.vy;
        a.z += dt * a.vz;
    }
}
fn energy(bodies: &[Body; 5]) -> f32 {
    let mut e: f32 = 0.0;
    for (i, a) in bodies.iter().enumerate() {
        e += 0.5 * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz);
        for b in &bodies[i + 1..] {
            let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
            e -= a.m * b.m / (dx * dx + dy * dy + dz * dz).sqrt();
        }
    }
    e
}
fn main() {
    let steps: usize = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(5000000);
    let mut b = [
    Body::new(0.0, 0.0, 0.0, -0.00038766341, -0.0032753590, 0.000023935734, 39.478416),
    Body::new(4.8414316, -1.1603200, -0.10362204, 0.6063264, 2.8119867, -0.025218362, 0.037693676),
    Body::new(8.343367, 4.124799, -0.40352342, -1.0107743, 1.8256624, 0.008415761, 0.011286326),
    Body::new(12.894370, -15.111151, -0.22330758, 1.0827910, 0.868713, -0.010832637, 0.0017237241),
    Body::new(15.379697, -25.919315, 0.17925876, 0.97909075, 0.59469900, -0.034755956, 0.002033687),
    ];
    for _ in 0..steps {
        advance(&mut b, 0.01);
    }
    println!("{}", (energy(&b) as f64 * 1000000.0) as i64);
}
