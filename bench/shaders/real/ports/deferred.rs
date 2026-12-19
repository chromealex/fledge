// Deferred lighting: six point lights over a G-buffer (Sascha Willems, Vulkan examples, deferred.frag, MIT).
#![no_std]
use spirv_std::glam::{Vec2, Vec3, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct Light {
    position: Vec4,
    color: Vec3,
    radius: f32,
}

#[repr(C)]
pub struct View {
    view_pos: Vec4,
    debug: i32,
}

#[spirv(fragment)]
pub fn deferred(
    uv: Vec2,
    #[spirv(descriptor_set = 0, binding = 0)] position: &Image2d,
    #[spirv(descriptor_set = 0, binding = 1)] normals: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] albedos: &Image2d,
    #[spirv(descriptor_set = 0, binding = 3)] smp: &Sampler,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 4)] lights: &[Light],
    #[spirv(uniform, descriptor_set = 0, binding = 5)] view: &View,
    out: &mut Vec4,
) {
    let frag_pos = position.sample(*smp, uv).xyz();
    let normal = normals.sample(*smp, uv).xyz();
    let albedo: Vec4 = albedos.sample(*smp, uv);
    if view.debug > 0 {
        let c = match view.debug {
            1 => frag_pos,
            2 => normal,
            4 => Vec3::splat(albedo.w),
            _ => albedo.xyz(),
        };
        *out = c.extend(1.0);
        return;
    }
    // no ambient light
    let mut color = albedo.xyz() * 0.0;
    for i in 0..6 {
        let light = &lights[i];
        let to_light = light.position.xyz() - frag_pos;
        let dist = to_light.length();
        let v = (view.view_pos.xyz() - frag_pos).normalize();
        let l = to_light.normalize();
        let atten = light.radius / (dist.powf(2.0) + 1.0);
        let n = normal.normalize();
        let diff = light.color * albedo.xyz() * n.dot(l).max(0.0) * atten;
        // the specular strength is in the alpha of the albedo
        let r = (-l).reflect(n);
        let spec = light.color * albedo.w * r.dot(v).max(0.0).powf(16.0) * atten;
        color += diff + spec;
    }
    *out = color.extend(1.0);
}
