// Shadow mapping with percentage-closer filtering, 3 x 3 taps (Sascha Willems, Vulkan examples,
// shadowmapping/scene.frag, MIT), as a full-screen pass over a G-buffer.
#![no_std]
use spirv_std::glam::{Mat4, UVec2, Vec2, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct Light {
    light_space: Mat4,
    light_pos: Vec4,
    view_pos: Vec4,
}

const AMBIENT: f32 = 0.1;

fn texture_proj(shadow_map: &Image2d, smp: Sampler, coord: Vec4, off: Vec2) -> f32 {
    if coord.z > -1.0 && coord.z < 1.0 {
        let dist = shadow_map.sample(smp, coord.xy() + off).x;
        if coord.w > 0.0 && dist < coord.z {
            return AMBIENT;
        }
    }
    1.0
}

fn filter_pcf(shadow_map: &Image2d, smp: Sampler, coord: Vec4) -> f32 {
    let d = 1.5 / shadow_map.query_size_lod::<UVec2>(0).as_vec2();
    let mut shadow = 0.0;
    for x in -1..=1 {
        for y in -1..=1 {
            shadow += texture_proj(shadow_map, smp, coord, d * Vec2::new(x as f32, y as f32));
        }
    }
    shadow / 9.0
}

#[spirv(fragment)]
pub fn shadow(
    uv: Vec2,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] light: &Light,
    #[spirv(descriptor_set = 0, binding = 1)] shadow_map: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] positions: &Image2d,
    #[spirv(descriptor_set = 0, binding = 3)] normals: &Image2d,
    #[spirv(descriptor_set = 0, binding = 4)] albedos: &Image2d,
    #[spirv(descriptor_set = 0, binding = 5)] smp: &Sampler,
    #[spirv(descriptor_set = 0, binding = 6)] near: &Sampler,
    out: &mut Vec4,
) {
    let pos = positions.sample(*near, uv).xyz();
    let normal = normals.sample(*near, uv).xyz();
    let color = albedos.sample(*near, uv).xyz();
    // from light space to texture coordinates
    let bias = Mat4::from_cols_array(&[0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0]);
    let coord = bias * light.light_space * pos.extend(1.0);
    let shade = filter_pcf(shadow_map, *smp, coord / coord.w);
    let n = normal.normalize();
    // twice: the sample normalizes it in the vertex shader and again per pixel
    let l = (light.light_pos.xyz() - pos).normalize().normalize();
    let diffuse = n.dot(l).max(AMBIENT) * color;
    *out = (diffuse * shade).extend(1.0);
}
