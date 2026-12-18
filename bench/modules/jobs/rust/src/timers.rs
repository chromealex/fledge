// N tasks, due after 0 to 99 ms, on one tokio thread; waits for all. Usage: timers N
use std::time::Duration;

fn main() {
    let n: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    rt.block_on(async {
        let mut hs = Vec::with_capacity(n as usize);
        for i in 0..n {
            hs.push(tokio::spawn(async move { tokio::time::sleep(Duration::from_millis(i % 100)).await }));
        }
        for h in hs {
            h.await.unwrap();
        }
    });
    println!("{n}");
}
