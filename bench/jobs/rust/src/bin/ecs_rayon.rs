// rayon: the systems in waves (a system runs in the first wave after all it waits for), the systems of a wave
// at the same time, each over its entities with par_chunks_mut.
use jobs::*;
use rayon::prelude::*;

fn main() {
    let mut cs = components();
    let ss = systems();
    let ds = deps(&ss);
    let mut level = vec![0usize; ss.len()];
    for j in 0..ss.len() {
        level[j] = ds[j].iter().map(|&i| level[i] + 1).max().unwrap_or(0);
    }
    let waves: Vec<Vec<usize>> = (0..=*level.iter().max().unwrap()).map(|l| (0..ss.len()).filter(|&j| level[j] == l).collect()).collect();
    let mut arr = [std::ptr::null_mut(); 16];
    for (k, c) in cs.iter_mut().enumerate() {
        arr[k] = c.as_mut_ptr();
    }
    let p = Ptrs(arr);
    for _ in 0..FRAMES {
        for wave in &waves {
            wave.par_iter().for_each(|&s| {
                let s = &ss[s];
                let p = p;
                // Safety: systems of a wave write different components and read none that another writes
                let w = unsafe { std::slice::from_raw_parts_mut(p.0[s.w], N) };
                let a = unsafe { std::slice::from_raw_parts(p.0[s.a], N) };
                let b = unsafe { std::slice::from_raw_parts(p.0[s.b], N) };
                w.par_chunks_mut(4096).enumerate().for_each(|(c, ws)| {
                    let o = c * 4096;
                    for (i, x) in ws.iter_mut().enumerate() {
                        *x = item(*x, a[o + i], b[o + i], s.k);
                    }
                });
            });
        }
    }
    println!("{}", checksum(&cs));
}
