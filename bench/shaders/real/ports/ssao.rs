// Screen-space ambient occlusion: 64 samples in a hemisphere around each pixel, turned by a 4 x 4 noise
// (Sascha Willems, Vulkan examples, ssao.frag, MIT).
#![no_std]
use spirv_std::glam::{Mat3, Mat4, UVec2, Vec2, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct Camera {
    projection: Mat4,
}

const RADIUS: f32 = 0.5;
// against banding
const BIAS: f32 = 0.025;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[spirv(fragment)]
pub fn ssao(
    uv: Vec2,
    #[spirv(descriptor_set = 0, binding = 0)] positions: &Image2d,
    #[spirv(descriptor_set = 0, binding = 1)] normals: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] noise: &Image2d,
    #[spirv(descriptor_set = 0, binding = 3)] smp: &Sampler,
    #[spirv(descriptor_set = 0, binding = 4)] repeat: &Sampler,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 5)] samples: &[Vec4],
    #[spirv(uniform, descriptor_set = 0, binding = 6)] camera: &Camera,
    out: &mut Vec4,
) {
    let frag_pos = positions.sample(*smp, uv).xyz();
    let normal = (normals.sample(*smp, uv).xyz() * 2.0 - 1.0).normalize();
    // a random vector from the noise, repeated over the screen
    let tex_dim = positions.query_size_lod::<UVec2>(0).as_vec2();
    let noise_dim = noise.query_size_lod::<UVec2>(0).as_vec2();
    let random_vec = noise.sample(*repeat, tex_dim / noise_dim * uv).xyz() * 2.0 - 1.0;
    let tangent = (random_vec - normal * random_vec.dot(normal)).normalize();
    let bitangent = tangent.cross(normal);
    let tbn = Mat3::from_cols(tangent, bitangent, normal);
    let mut occlusion = 0.0;
    for i in 0..64 {
        let sample_pos = frag_pos + tbn * samples[i].xyz() * RADIUS;
        let offset = camera.projection * sample_pos.extend(1.0);
        let offset = offset.xy() / offset.w * 0.5 + 0.5;
        let sample_depth = -positions.sample(*smp, offset).w;
        let range_check = smoothstep(0.0, 1.0, RADIUS / (frag_pos.z - sample_depth).abs());
        if sample_depth >= sample_pos.z + BIAS {
            occlusion += range_check;
        }
    }
    *out = Vec4::new(1.0 - occlusion / 64.0, 0.0, 0.0, 1.0);
}
