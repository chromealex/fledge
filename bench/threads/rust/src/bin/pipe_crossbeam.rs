// Producer, 4 workers and a collector over bounded crossbeam channels.
use crossbeam_channel::bounded;

fn mix(x: i32) -> u64 {
    let mut h = x as u64;
    for _ in 0..100 {
        h = h.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    }
    h >> 33
}

fn main() {
    let n: i32 = std::env::args().nth(1).map_or(2_000_000, |a| a.parse().unwrap());
    let (tx, rx) = bounded::<i32>(1024);
    let (otx, orx) = bounded::<u64>(1024);
    std::thread::spawn(move || {
        for i in 0..n {
            tx.send(i).unwrap();
        }
    });
    for _ in 0..4 {
        let (rx, otx) = (rx.clone(), otx.clone());
        std::thread::spawn(move || {
            for x in rx {
                otx.send(mix(x)).unwrap();
            }
        });
    }
    let mut total = 0u64;
    for _ in 0..n {
        total = total.wrapping_add(orx.recv().unwrap());
    }
    println!("{total}");
}
