// Fixed point with operators (AIVERSE Fixed: Q47.16 in i64, rounded 128-bit multiply): 1e8 steps of x = x * a + b.
use std::ops::{Add, Mul};

#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Fixed { raw: i64 }
impl Add for Fixed { type Output = Fixed; fn add(self, o: Fixed) -> Fixed { Fixed { raw: self.raw.wrapping_add(o.raw) } } }
impl Mul for Fixed {
    type Output = Fixed;
    fn mul(self, o: Fixed) -> Fixed { Fixed { raw: ((self.raw as i128 * o.raw as i128 + 32768) >> 16) as i64 } }
}

fn main() {
    let (a, b, lim) = (Fixed { raw: 65530 }, Fixed { raw: 66 }, Fixed { raw: 65536 * 1000 });
    let mut x = Fixed { raw: 65536 };
    let mut n = 0;
    for _ in 0..100000000 {
        x = x * a + b;
        if lim < x { n += 1; }
    }
    println!("{}\n{}", x.raw, n);
}
