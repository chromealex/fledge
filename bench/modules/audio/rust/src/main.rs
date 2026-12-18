// audio workloads in Rust with plain loops over f32 samples; see snd.fdg. (Rust's audio crates, such as rodio
// and cpal, play sound but leave making and mixing samples to such loops.)
const RATE: usize = 44100;

fn tone(n: usize, freq: f64, shape: usize) -> Vec<f32> {
    let step = freq / RATE as f64;
    let mut ph = 0.0f64;
    (0..n)
        .map(|_| {
            let v = match shape {
                1 => if ph < 0.5 { 1.0 } else { -1.0 },
                2 => 2.0 * ph - 1.0,
                3 => if ph < 0.5 { 4.0 * ph - 1.0 } else { 3.0 - 4.0 * ph },
                _ => (2.0 * std::f64::consts::PI * ph).sin(),
            };
            ph += step;
            ph -= ph.floor();
            v as f32
        })
        .collect()
}

fn total(s: &[f32]) -> i64 {
    let mut t = 0.0f64;
    for &x in s {
        t += x as f64;
    }
    (t * 1000.0) as i64
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    if a[1] == "tones" {
        let t: i64 = (0..n).map(|i| total(&tone(RATE, 100.0 + (i % 50) as f64 * 10.0, i % 4))).sum();
        println!("{t}");
        return;
    }
    let parts: Vec<Vec<f32>> = (0..8).map(|i| tone(RATE, 220.0 + i as f64 * 55.0, i % 4)).collect();
    let frames = RATE * 60;
    let mut track = vec![0.0f32; frames * 2];
    for i in 0..n {
        let at = ((i % 59) as f64 + (i % 7) as f64 * 0.1) * RATE as f64;
        let at = (at + 0.5).floor() as usize;
        let src = &parts[i % 8];
        let end = src.len().min(frames - at);
        for (f, &x) in src[..end].iter().enumerate() {
            track[(at + f) * 2] += x * 0.01;
            track[(at + f) * 2 + 1] += x * 0.01;
        }
    }
    for x in track.iter_mut() {
        *x *= 0.5;
    }
    println!("{}", total(&track));
}
