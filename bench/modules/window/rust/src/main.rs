// window workloads in Rust on an RGBA framebuffer, with the same drawing rules as Fledge's; see draw.fdg.
// (minifb and pixels show such a buffer; drawing into it is left to code like this.)
const W: i32 = 1280;
const H: i32 = 720;

struct Fb(Vec<u8>);

impl Fb {
    fn put(&mut self, x: i32, y: i32, c: u32) {
        let i = ((y * W + x) * 4) as usize;
        self.0[i..i + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: i32) {
        let (x0, y0, x1, y1) = (x.max(0), y.max(0), (x + w).min(W), (y + h).min(H));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let c = c as u32;
        let q = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
        for r in y0..y1 {
            let row = &mut self.0[((r * W + x0) * 4) as usize..((r * W + x1) * 4) as usize];
            for p in row.chunks_exact_mut(4) {
                p.copy_from_slice(&q);
            }
        }
    }
    fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: i32) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut e = dx + dy;
        loop {
            if x0 >= 0 && y0 >= 0 && x0 < W && y0 < H {
                self.put(x0, y0, c as u32);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * e;
            if e2 >= dy {
                e += dy;
                x0 += sx;
            }
            if e2 <= dx {
                e += dx;
                y0 += sy;
            }
        }
    }
    fn circle(&mut self, cx: i32, cy: i32, r: i32, c: i32) {
        for dy in -r..=r {
            let mut dx = 0;
            while (dx + 1) * (dx + 1) + dy * dy <= r * r {
                dx += 1;
            }
            if cy + dy >= 0 && cy + dy < H {
                self.rect(cx - dx, cy + dy, 2 * dx + 1, 1, c);
            }
        }
    }
    fn blit(&mut self, src: &[u8], sw: i32, sh: i32, x: i32, y: i32) {
        for sy in 0..sh {
            if y + sy < 0 || y + sy >= H {
                continue;
            }
            for sx in 0..sw {
                if x + sx < 0 || x + sx >= W {
                    continue;
                }
                let s = &src[((sy * sw + sx) * 4) as usize..][..4];
                let di = (((y + sy) * W + x + sx) * 4) as usize;
                let d = &mut self.0[di..di + 4];
                let (a, na) = (s[3] as u32, 255 - s[3] as u32);
                if a == 255 {
                    d.copy_from_slice(s);
                } else if a > 0 {
                    for k in 0..3 {
                        d[k] = ((s[k] as u32 * a + d[k] as u32 * na + 127) / 255) as u8;
                    }
                    d[3] = (a + (d[3] as u32 * na + 127) / 255) as u8;
                }
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let frames: i32 = a[2].parse().unwrap();
    let mut fb = Fb(vec![0; (W * H * 4) as usize]);
    let mut sprite = vec![0u8; 32 * 32 * 4];
    for y in 0..32 {
        for x in 0..32 {
            sprite[(y * 32 + x) * 4..][..4].copy_from_slice(&[(x * 8) as u8, (y * 8) as u8, 0x80, ((x + y) * 4) as u8]);
        }
    }
    for f in 0..frames {
        fb.rect(0, 0, W, H, 0x102030);
        if a[1] == "shapes" {
            for i in 0..300 {
                fb.rect((i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20, 10 + i % 90, 8 + i % 60, i * 0x10101 + f);
            }
            for i in 0..100 {
                fb.line((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720, 0xFFFFFF - i);
            }
            for i in 0..50 {
                fb.circle((i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30, 0x00FF00 + i * 3);
            }
        } else {
            for i in 0..400 {
                fb.blit(&sprite, 32, 32, (i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16);
            }
        }
    }
    let s = fb.0.iter().fold(0u64, |s, &b| (s * 31 + b as u64) & 0xFF_FFFF_FFFF);
    println!("{s}");
}
