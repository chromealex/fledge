// The bounded crossbeam channels of pipe.rs.
use crossbeam_channel::bounded;
use std::thread;
use std::time::{Duration, Instant};

fn probe(capacity: usize, size: i32, gap: u64, n: usize) {
    let (send, input) = bounded::<i32>(capacity);
    let (reply, receive) = bounded::<i32>(capacity);
    let worker = thread::spawn(move || {
        let mut i = 0;
        for x in input {
            assert_eq!(x, i);
            i += 1;
            if i % size == 0 {
                reply.send(i).unwrap();
            }
        }
    });
    let mut samples = Vec::new();
    for i in 0..=n as i32 {
        if gap > 0 {
            thread::sleep(Duration::from_millis(gap));
        }
        let start = Instant::now();
        for j in 0..size {
            send.send(i * size + j).unwrap();
        }
        let got = receive.recv().unwrap();
        let elapsed = start.elapsed();
        assert_eq!(got, (i + 1) * size);
        if i > 0 {
            samples.push(elapsed.as_nanos());
        }
    }
    drop(send);
    worker.join().unwrap();
    assert_eq!(samples.len(), n);
    samples.sort_unstable();
    println!(
        "{capacity} {size} {gap} {n} {} {} {}",
        samples[(50 * n - 1) / 100],
        samples[(95 * n - 1) / 100],
        samples[(99 * n - 1) / 100]
    );
}

fn main() {
    println!("capacity messages gap_ms samples p50_ns p95_ns p99_ns");
    probe(1, 1, 0, 5000);
    probe(64, 1, 0, 5000);
    probe(1024, 1, 0, 5000);
    probe(1024, 1, 2, 100);
    probe(64, 32, 0, 500);
    probe(64, 128, 0, 500);
    probe(1024, 32, 0, 500);
    probe(1024, 128, 0, 500);
}
