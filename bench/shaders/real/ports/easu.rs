// AMD FidelityFX Super Resolution 1, EASU: edge-adaptive spatial upsampling, in 32-bit floats (ffx_fsr1.h,
// FSR_Pass.glsl; MIT). 12 taps from 4 gathers per channel, a direction and length of the local edge from the
// luma, a Lanczos-like kernel stretched along the edge, the result clamped to the 4 nearest taps.
#![no_std]
use spirv_std::glam::{UVec2, UVec3, UVec4, Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
use spirv_std::{Image, Sampler, spirv};

#[repr(C)]
pub struct Consts {
    con0: UVec4,
    con1: UVec4,
    con2: UVec4,
    con3: UVec4,
    sample: UVec4,
}

fn rcp_lo(a: f32) -> f32 {
    f32::from_bits(0x7ef07ebb - a.to_bits())
}

fn rsq_lo(a: f32) -> f32 {
    f32::from_bits(0x5f347d74 - (a.to_bits() >> 1))
}

fn as_vec2(u: UVec2) -> Vec2 {
    Vec2::new(f32::from_bits(u.x), f32::from_bits(u.y))
}

// the gathers of one 2 x 2 footprint, per channel
struct Quad {
    r: Vec4,
    g: Vec4,
    b: Vec4,
}

impl Quad {
    fn gather(src: &Image2d, smp: Sampler, p: Vec2) -> Self {
        Quad { r: src.gather(smp, p, 0), g: src.gather(smp, p, 1), b: src.gather(smp, p, 2) }
    }

    // luma times 2
    fn luma(&self) -> Vec4 {
        self.b * 0.5 + (self.r * 0.5 + self.g)
    }

    fn color(&self, i: usize) -> Vec3 {
        Vec3::new(self.r.to_array()[i], self.g.to_array()[i], self.b.to_array()[i])
    }
}

// accumulates one tap: off is from the resolve position to the tap
fn tap(acc: &mut Vec4, off: Vec2, dir: Vec2, len: Vec2, lob: f32, clp: f32, c: Vec3) {
    let v = Vec2::new(off.x * dir.x + off.y * dir.y, off.x * -dir.y + off.y * dir.x) * len;
    let d2 = (v.x * v.x + v.y * v.y).min(clp);
    let wb = 2.0 / 5.0 * d2 - 1.0;
    let wa = lob * d2 - 1.0;
    let wb = 25.0 / 16.0 * (wb * wb) - (25.0 / 16.0 - 1.0);
    let w = wb * (wa * wa);
    *acc += (c * w).extend(w);
}

// adds the direction (xy) and length (z) of one of the 4 bilinear corners, weighed by w;
// the luma of the + around it: a above, b left, c centre, d right, e below
fn edge(acc: &mut Vec3, w: f32, la: f32, lb: f32, lc: f32, ld: f32, le: f32) {
    let dir_x = ld - lb;
    let len_x = (dir_x.abs() * rcp_lo((ld - lc).abs().max((lc - lb).abs()))).clamp(0.0, 1.0);
    let dir_y = le - la;
    let len_y = (dir_y.abs() * rcp_lo((le - lc).abs().max((lc - la).abs()))).clamp(0.0, 1.0);
    *acc += Vec3::new(dir_x, dir_y, len_x * len_x) * w;
    acc.z += len_y * len_y * w;
}

fn easu_filter(src: &Image2d, smp: Sampler, ip: UVec2, c: &Consts) -> Vec3 {
    let pp = ip.as_vec2() * as_vec2(c.con0.xy()) + as_vec2(c.con0.zw());
    let fp = pp.floor();
    let pp = pp - fp;
    let p0 = fp * as_vec2(c.con1.xy()) + as_vec2(c.con1.zw());
    //    b c
    //  e f g h
    //  i j k l
    //    n o
    let bczz = Quad::gather(src, smp, p0);
    let ijfe = Quad::gather(src, smp, p0 + as_vec2(c.con2.xy()));
    let klhg = Quad::gather(src, smp, p0 + as_vec2(c.con2.zw()));
    let zzon = Quad::gather(src, smp, p0 + as_vec2(c.con3.xy()));
    let (bl, cl) = (bczz.luma().x, bczz.luma().y);
    let [il, jl, fl, el] = ijfe.luma().to_array();
    let [kl, ll, hl, gl] = klhg.luma().to_array();
    let (ol, nl) = (zzon.luma().z, zzon.luma().w);
    // the direction and length of the edge, bilinear over the 4 corners f g j k
    let mut e = Vec3::ZERO;
    edge(&mut e, (1.0 - pp.x) * (1.0 - pp.y), bl, el, fl, gl, jl);
    edge(&mut e, pp.x * (1.0 - pp.y), cl, fl, gl, hl, kl);
    edge(&mut e, (1.0 - pp.x) * pp.y, fl, il, jl, kl, nl);
    edge(&mut e, pp.x * pp.y, gl, jl, kl, ll, ol);
    let mut dir = e.xy();
    let mut dir_r = dir.x * dir.x + dir.y * dir.y;
    let zro = dir_r < 1.0 / 32768.0;
    dir_r = rsq_lo(dir_r);
    dir_r = if zro { 1.0 } else { dir_r };
    dir.x = if zro { 1.0 } else { dir.x };
    dir *= dir_r;
    let len = e.z * 0.5;
    let len = len * len;
    let stretch = (dir.x * dir.x + dir.y * dir.y) * rcp_lo(dir.x.abs().max(dir.y.abs()));
    let len2 = Vec2::new(1.0 + (stretch - 1.0) * len, 1.0 + -0.5 * len);
    let lob = 0.5 + (1.0 / 4.0 - 0.04 - 0.5) * len;
    let clp = rcp_lo(lob);
    // the 4 nearest taps clamp the result
    let (f, g, j, k) = (ijfe.color(2), klhg.color(3), ijfe.color(1), klhg.color(0));
    let min4 = f.min(g.min(j)).min(k);
    let max4 = f.max(g.max(j)).max(k);
    let mut acc = Vec4::ZERO;
    tap(&mut acc, Vec2::new(0.0, -1.0) - pp, dir, len2, lob, clp, bczz.color(0));
    tap(&mut acc, Vec2::new(1.0, -1.0) - pp, dir, len2, lob, clp, bczz.color(1));
    tap(&mut acc, Vec2::new(-1.0, 1.0) - pp, dir, len2, lob, clp, ijfe.color(0));
    tap(&mut acc, Vec2::new(0.0, 1.0) - pp, dir, len2, lob, clp, j);
    tap(&mut acc, Vec2::new(0.0, 0.0) - pp, dir, len2, lob, clp, f);
    tap(&mut acc, Vec2::new(-1.0, 0.0) - pp, dir, len2, lob, clp, ijfe.color(3));
    tap(&mut acc, Vec2::new(1.0, 1.0) - pp, dir, len2, lob, clp, k);
    tap(&mut acc, Vec2::new(2.0, 1.0) - pp, dir, len2, lob, clp, klhg.color(1));
    tap(&mut acc, Vec2::new(2.0, 0.0) - pp, dir, len2, lob, clp, klhg.color(2));
    tap(&mut acc, Vec2::new(1.0, 0.0) - pp, dir, len2, lob, clp, g);
    tap(&mut acc, Vec2::new(1.0, 2.0) - pp, dir, len2, lob, clp, zzon.color(2));
    tap(&mut acc, Vec2::new(0.0, 2.0) - pp, dir, len2, lob, clp, zzon.color(3));
    max4.min(min4.max(acc.xyz() * (1.0 / acc.w)))
}

#[spirv(compute(threads(64)))]
pub fn easu(
    #[spirv(local_invocation_id)] lid: UVec3,
    #[spirv(workgroup_id)] gid: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] c: &Consts,
    #[spirv(descriptor_set = 0, binding = 1)] src: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] dst: &Image!(2D, format = rgba32f, sampled = false),
    #[spirv(descriptor_set = 0, binding = 3)] smp: &Sampler,
) {
    let a = lid.x;
    let mut p = UVec2::new((a >> 1) & 7, ((a >> 3) & 6) | (a & 1)) + (gid.truncate() << 4);
    // the color of output pixel p, squared if the sample asks (the input is in gamma 2)
    let pixel = |p: UVec2| {
        let mut col = easu_filter(src, *smp, p, c);
        if c.sample.x == 1 {
            col *= col;
        }
        unsafe { dst.write(p, col.extend(1.0)) };
    };
    pixel(p);
    p.x += 8;
    pixel(p);
    p.y += 8;
    pixel(p);
    p.x -= 8;
    pixel(p);
}
