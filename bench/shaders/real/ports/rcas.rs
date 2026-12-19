// AMD FidelityFX Super Resolution 1, RCAS: robust contrast adaptive sharpening, in 32-bit floats (ffx_fsr1.h,
// FSR_Pass.glsl; MIT). The most negative lobe that does not clip the 3 x 3 cross, per channel, then a 5-tap filter.
#![no_std]
use spirv_std::glam::{IVec2, UVec2, UVec3, UVec4, Vec3, Vec4Swizzles};
use spirv_std::image::Image2d;
use spirv_std::{Image, spirv};

#[repr(C)]
pub struct Consts {
    con0: UVec4,
    con1: UVec4,
    con2: UVec4,
    con3: UVec4,
    sample: UVec4,
}

const RCAS_LIMIT: f32 = 0.1875;

fn rcp_med(a: f32) -> f32 {
    let b = f32::from_bits(0x7ef19fff - a.to_bits());
    b * (-b * a + 2.0)
}

fn rcas_filter(src: &Image2d, p: IVec2, sharpness: f32) -> Vec3 {
    let at = |x: i32, y: i32| -> Vec3 { src.fetch(p + IVec2::new(x, y)).xyz() };
    //   b
    // d e f
    //   h
    let b = at(0, -1);
    let d = at(-1, 0);
    let e = at(0, 0);
    let f = at(1, 0);
    let h = at(0, 1);
    let mn4 = b.min(d.min(f)).min(h);
    let mx4 = b.max(d.max(f)).max(h);
    // the limits of the lobe before the result clips at 0 or 1
    let hit_min = mn4.min(e) * (1.0 / (4.0 * mx4));
    let hit_max = (1.0 - mx4.max(e)) * (1.0 / (4.0 * mn4 - 4.0));
    let lobes = (-hit_min).max(hit_max);
    let lobe = (-RCAS_LIMIT).max(lobes.max_element().min(0.0)) * sharpness;
    let rcp_l = rcp_med(4.0 * lobe + 1.0);
    (lobe * b + lobe * d + lobe * h + lobe * f + e) * rcp_l
}

#[spirv(compute(threads(64)))]
pub fn rcas(
    #[spirv(local_invocation_id)] lid: UVec3,
    #[spirv(workgroup_id)] gid: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] c: &Consts,
    #[spirv(descriptor_set = 0, binding = 1)] src: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] dst: &Image!(2D, format = rgba32f, sampled = false),
) {
    let a = lid.x;
    let mut p = UVec2::new((a >> 1) & 7, ((a >> 3) & 6) | (a & 1)) + (gid.truncate() << 4);
    let pixel = |p: UVec2| {
        let mut col = rcas_filter(src, p.as_ivec2(), f32::from_bits(c.con0.x));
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
