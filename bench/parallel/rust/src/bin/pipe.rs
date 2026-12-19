// pipe: a producer, THREADS workers and the collector (main) over bounded crossbeam channels of 1024.
use crossbeam_channel::bounded;

fn mix(x: u32) -> u32 {
    let mut h = x;
    for _ in 0..100 {
        h = h.wrapping_mul(1664525).wrapping_add(1013904223);
    }
    h
}

fn main() {
    let n: u32 = std::env::args().nth(1).map_or(2_000_000, |a| a.parse().unwrap());
    let threads: usize = std::env::var("THREADS").map_or(28, |t| t.parse().unwrap());
    let (tx, rx) = bounded::<u32>(1024);
    let (otx, orx) = bounded::<u32>(1024);
    std::thread::spawn(move || {
        for i in 0..n {
            tx.send(i).unwrap();
        }
    });
    for _ in 0..threads {
        let (rx, otx) = (rx.clone(), otx.clone());
        std::thread::spawn(move || {
            for x in rx {
                otx.send(mix(x)).unwrap();
            }
        });
    }
    let total: u64 = (0..n).map(|_| orx.recv().unwrap() as u64).sum();
    println!("{total}");
}
