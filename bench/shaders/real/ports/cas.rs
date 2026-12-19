// AMD FidelityFX Contrast Adaptive Sharpening, the sharpen-only path in 32-bit floats (ffx_cas.h, CAS_Shader.glsl;
// MIT): a 3 x 3 neighbourhood, a sharpening amount from its soft minimum and maximum, a 5-tap filter.
// A workgroup of 64 sharpens 16 x 16 pixels, 4 per invocation.
#![no_std]
use spirv_std::glam::{IVec2, UVec3, UVec4, Vec3, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
use spirv_std::{Image, spirv};

#[repr(C)]
pub struct Consts {
    const0: UVec4,
    const1: UVec4,
}

// the approximations of ffx_a.h, on the bits of a float
fn rcp_lo(a: f32) -> f32 {
    f32::from_bits(0x7ef07ebb - a.to_bits())
}

fn rcp_med(a: f32) -> f32 {
    let b = f32::from_bits(0x7ef19fff - a.to_bits());
    b * (-b * a + 2.0)
}

fn sqrt_lo(a: f32) -> f32 {
    f32::from_bits((a.to_bits() >> 1) + 0x1fbc4639)
}

fn cas_filter(src: &Image2d, ip: IVec2, peak: f32) -> Vec4 {
    let at = |x: i32, y: i32| -> Vec3 { src.fetch(ip + IVec2::new(x, y)).xyz() };
    //   b
    // d e f
    //   h
    let b = at(0, -1);
    let d = at(-1, 0);
    let e = at(0, 0);
    let f = at(1, 0);
    let h = at(0, 1);
    // soft minimum and maximum
    let mn = d.min(e.min(f)).min(b.min(h));
    let mx = d.max(e.max(f)).max(b.max(h));
    let rcp_m = Vec3::new(rcp_lo(mx.x), rcp_lo(mx.y), rcp_lo(mx.z));
    let amp = (mn.min(1.0 - mx) * rcp_m).clamp(Vec3::ZERO, Vec3::ONE);
    // shaping the amount of sharpening; the filter uses the green weight
    let w = sqrt_lo(amp.y) * peak;
    let rcp_weight = rcp_med(1.0 + 4.0 * w);
    ((b * w + d * w + f * w + h * w + e) * rcp_weight).clamp(Vec3::ZERO, Vec3::ONE).extend(0.0)
}

#[spirv(compute(threads(64)))]
pub fn cas(
    #[spirv(local_invocation_id)] lid: UVec3,
    #[spirv(workgroup_id)] gid: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] c: &Consts,
    #[spirv(descriptor_set = 0, binding = 1)] src: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] dst: &Image!(2D, format = rgba32f, sampled = false),
) {
    // local xy in a swizzle like a pixel shader's (ARmp8x8)
    let a = lid.x;
    let x = (a >> 1) & 7;
    let y = ((a >> 3) & 6) | (a & 1);
    let mut p = IVec2::new((x + (gid.x << 4)) as i32, (y + (gid.y << 4)) as i32);
    let peak = f32::from_bits(c.const1.x);
    let sharpen = |p: IVec2| unsafe { dst.write(p, cas_filter(src, p, peak)) };
    sharpen(p);
    p.x += 8;
    sharpen(p);
    p.y += 8;
    sharpen(p);
    p.x -= 8;
    sharpen(p);
}
