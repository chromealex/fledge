// Gaussian blur, 5 x 5 pixels, of a texture into an image.
#![no_std]
use spirv_std::glam::{IVec2, UVec2, UVec3, Vec4};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Image, spirv};

const R: i32 = 2;

fn weight(d: i32) -> f32 {
    let x = d as f32;
    (-x * x / 2.0).exp()
}

#[spirv(compute(threads(8, 8)))]
pub fn blur(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(descriptor_set = 0, binding = 0)] src: &Image!(2D, type=f32, sampled),
    #[spirv(descriptor_set = 0, binding = 1)] dst: &Image!(2D, format = rgba32f, sampled = false),
) {
    let dim = src.query_size_lod::<UVec2>(0).as_ivec2();
    let p = id.truncate().as_ivec2();
    if p.x >= dim.x || p.y >= dim.y {
        return;
    }
    let mut sum = Vec4::ZERO;
    let mut total = 0.0;
    for dy in -R..=R {
        for dx in -R..=R {
            let w = weight(dx) * weight(dy);
            sum += src.fetch((p + IVec2::new(dx, dy)).clamp(IVec2::ZERO, dim - 1)) * w;
            total += w;
        }
    }
    unsafe { dst.write(p, sum / total) };
}
