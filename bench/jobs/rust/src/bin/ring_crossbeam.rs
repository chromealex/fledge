// crossbeam-queue ArrayQueue of 4096: 40M f32 samples, one push and one pop each (it has no bulk operations).
use crossbeam_queue::ArrayQueue;
use std::sync::Arc;

fn main() {
    let n = 40_000_000usize;
    let q = Arc::new(ArrayQueue::<f32>::new(4096));
    let p = q.clone();
    let t = std::thread::spawn(move || {
        for i in 0..n {
            let mut x = (i % 100) as f32;
            while let Err(back) = p.push(x) {
                x = back;
            }
        }
    });
    let mut got = 0;
    let mut total: i64 = 0;
    while got < n {
        if let Some(x) = q.pop() {
            total += x as i64;
            got += 1;
        }
    }
    t.join().unwrap();
    println!("{}", total);
}
