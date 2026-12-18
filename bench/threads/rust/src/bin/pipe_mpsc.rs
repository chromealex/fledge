// Producer, 4 workers and a collector over bounded std::sync::mpsc channels. mpsc has one receiver, so the
// workers share it behind a Mutex, as the Rust book does.
use std::sync::{mpsc, Arc, Mutex};

fn mix(x: i32) -> u64 {
    let mut h = x as u64;
    for _ in 0..100 {
        h = h.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    }
    h >> 33
}

fn main() {
    let n: i32 = std::env::args().nth(1).map_or(2_000_000, |a| a.parse().unwrap());
    let (tx, rx) = mpsc::sync_channel::<i32>(1024);
    let (otx, orx) = mpsc::sync_channel::<u64>(1024);
    std::thread::spawn(move || {
        for i in 0..n {
            tx.send(i).unwrap();
        }
    });
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..4 {
        let (rx, otx) = (rx.clone(), otx.clone());
        std::thread::spawn(move || loop {
            let x = rx.lock().unwrap().recv();
            match x {
                Ok(x) => otx.send(mix(x)).unwrap(),
                Err(_) => return,
            }
        });
    }
    let mut total = 0u64;
    for _ in 0..n {
        total = total.wrapping_add(orx.recv().unwrap());
    }
    println!("{total}");
}
