// utree: an irregular tree of tasks; rayon::scope spawns a task per child while depth < n - 8, plain recursion below.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

fn fmix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EBCA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2AE35);
    x ^ (x >> 16)
}

/// (nodes, sum of w) of the subtree of node id at depth
fn node(id: u32, depth: u32, n: u32) -> (u64, u64) {
    let h = fmix32(id);
    let w = (0..100).fold(h, |w, r| fmix32(w.wrapping_add(r)));
    let (mut nodes, mut sum) = (1, w as u64);
    if depth < n {
        let kids = (0..h % 5).map(|c| h.wrapping_add(c + 1));
        if depth + 8 < n {
            let (an, asum) = (AtomicU64::new(0), AtomicU64::new(0));
            rayon::scope(|s| {
                for k in kids {
                    let (an, asum) = (&an, &asum);
                    s.spawn(move |_| {
                        let (kn, ks) = node(k, depth + 1, n);
                        an.fetch_add(kn, Relaxed);
                        asum.fetch_add(ks, Relaxed);
                    });
                }
            });
            nodes += an.into_inner();
            sum += asum.into_inner();
        } else {
            for k in kids {
                let (kn, ks) = node(k, depth + 1, n);
                nodes += kn;
                sum += ks;
            }
        }
    }
    (nodes, sum)
}

fn main() {
    let n: u32 = std::env::args().nth(1).map_or(22, |a| a.parse().unwrap());
    let (nodes, sum) = node(1, 0, n);
    println!("nodes {nodes} sum {sum}");
}
