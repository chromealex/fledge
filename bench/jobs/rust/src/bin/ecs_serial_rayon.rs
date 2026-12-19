// rayon, the plain way: the systems one after the other, each over its entities with par_chunks_mut.
use jobs::*;
use rayon::prelude::*;

fn main() {
    let mut cs = components();
    let ss = systems();
    let mut arr = [std::ptr::null_mut(); 16];
    for (k, c) in cs.iter_mut().enumerate() {
        arr[k] = c.as_mut_ptr();
    }
    let p = Ptrs(arr);
    for _ in 0..FRAMES {
        for s in &ss {
            // Safety: a system never reads the component it writes
            let w = unsafe { std::slice::from_raw_parts_mut(p.0[s.w], N) };
            let a = unsafe { std::slice::from_raw_parts(p.0[s.a], N) };
            let b = unsafe { std::slice::from_raw_parts(p.0[s.b], N) };
            w.par_chunks_mut(4096).enumerate().for_each(|(c, ws)| {
                let o = c * 4096;
                for (i, x) in ws.iter_mut().enumerate() {
                    *x = item(*x, a[o + i], b[o + i], s.k);
                }
            });
        }
    }
    println!("{}", checksum(&cs));
}
