//! The ECS frame of bench/jobs/ecs.fdg: 64 systems over 100k entities, 16 components of f64.
pub const N: usize = 100_000;
pub const SYSTEMS: usize = 64;
pub const FRAMES: usize = 200;

pub struct Sys {
    pub w: usize,
    pub a: usize,
    pub b: usize,
    pub k: f64,
}

pub fn components() -> Vec<Vec<f64>> {
    (0..16).map(|c| (0..N).map(|i| ((i * (c + 1)) % 1000) as f64 / 1000.0).collect()).collect()
}

pub fn systems() -> Vec<Sys> {
    (0..SYSTEMS)
        .map(|s| {
            let w = s % 16;
            let mut a = (s * 7 + 3) % 16;
            let mut b = (s * 5 + 11) % 16;
            if a == w {
                a = (a + 1) % 16;
            }
            if b == w {
                b = (b + 2) % 16;
            }
            Sys { w, a, b, k: 1.0 + s as f64 / 64.0 }
        })
        .collect()
}

/// Earlier systems that system j must wait for: one of the two writes what the other touches.
pub fn deps(ss: &[Sys]) -> Vec<Vec<usize>> {
    (0..ss.len())
        .map(|j| {
            let t = &ss[j];
            (0..j)
                .filter(|&i| {
                    let s = &ss[i];
                    s.w == t.w || s.w == t.a || s.w == t.b || t.w == s.a || t.w == s.b
                })
                .collect()
        })
        .collect()
}

/// One item of a system.
#[inline(always)]
pub fn item(w: f64, a: f64, b: f64, k: f64) -> f64 {
    w * 0.99 + a * 0.01 * k - b * 0.005 + 0.001
}

pub fn checksum(cs: &[Vec<f64>]) -> i64 {
    let mut total = 0.0;
    for c in cs {
        for x in c {
            total += x;
        }
    }
    (total * 1000.0) as i64
}

/// The components as raw pointers, so that systems that touch different components run at the same time.
#[derive(Clone, Copy)]
pub struct Ptrs(pub [*mut f64; 16]);
unsafe impl Send for Ptrs {}
unsafe impl Sync for Ptrs {}
