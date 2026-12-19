// The upsample of Bevy's bloom (bloom.wesl; MIT or Apache-2.0): a 3 x 3 tent filter (Jimenez, Call of Duty).
#![no_std]
use spirv_std::glam::{UVec2, Vec2, Vec3, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct Bloom {
    threshold: Vec4,
    viewport: Vec4,
    scale: Vec2,
    aspect: f32,
}

#[spirv(fragment)]
pub fn bloom_up(
    uv: Vec2,
    #[spirv(descriptor_set = 0, binding = 0)] input: &Image2d,
    #[spirv(descriptor_set = 0, binding = 1)] s: &Sampler,
    #[spirv(uniform, descriptor_set = 0, binding = 2)] u: &Bloom,
    out: &mut Vec4,
) {
    let d = u.scale / input.query_size_lod::<UVec2>(0).as_vec2();
    let at = |x: f32, y: f32| -> Vec3 { input.sample(*s, Vec2::new(uv.x + x, uv.y + y)).xyz() };
    let (a, b, c) = (at(-d.x, d.y), at(0.0, d.y), at(d.x, d.y));
    let (e, f, g) = (at(-d.x, 0.0), at(0.0, 0.0), at(d.x, 0.0));
    let (h, i, j) = (at(-d.x, -d.y), at(0.0, -d.y), at(d.x, -d.y));
    let col = f * 0.25 + (b + e + g + i) * 0.125 + (a + c + h + j) * 0.0625;
    *out = col.extend(1.0);
}
