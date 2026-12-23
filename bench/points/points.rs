// A million points as four columns x, y, z, mass, moved K times; see points.fdg.
fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let n = *a.first().unwrap_or(&1_000_000);
    let k = *a.get(1).unwrap_or(&50);
    let (mut x, mut y, mut z, mut m) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut s: i64 = 42;
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        x.push((s % 20000) as f64 / 100.0 - 100.0);
        s = (s * 1103515245 + 12345) % 2147483648;
        y.push((s % 20000) as f64 / 100.0 - 100.0);
        s = (s * 1103515245 + 12345) % 2147483648;
        z.push((s % 1000) as f64 / 100.0);
        m.push(1.0 + (i % 7) as f64);
    }
    let mut near = 0;
    let (mut sx, mut sz, mut sm) = (0.0, 0.0, 0.0);
    for _ in 0..k {
        let mut sy = 0.0;
        (sx, sz, sm) = (0.0, 0.0, 0.0);
        for (((x, y), z), &m) in x.iter_mut().zip(y.iter_mut()).zip(z.iter_mut()).zip(m.iter()) {
            let (x2, y2, z2) = (*x + 0.01 * *y, *y - 0.01 * *x, *z * 0.999 + 0.01);
            (*x, *y, *z) = (x2, y2, z2);
            sx += x2 * m;
            sy += y2 * m;
            sz += z2 * m;
            sm += m;
        }
        let (cx, cy, cz) = (sx / sm, sy / sm, sz / sm);
        for ((x, y), z) in x.iter().zip(y.iter()).zip(z.iter()) {
            let (dx, dy, dz) = (x - cx, y - cy, z - cz);
            if dx * dx + dy * dy + dz * dz < 2500.0 { near += 1; }
        }
    }
    println!("{} {} {}", near, (sx / sm * 1e6) as i32, (sz / sm * 1e6) as i32);
}
