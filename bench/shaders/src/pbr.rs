// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
#![no_std]
use core::f32::consts::PI;
use spirv_std::glam::{Vec2, Vec3, Vec4};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::spirv;

#[repr(C)]
pub struct Light {
    dir: Vec3,
    roughness: f32,
    color: Vec3,
    metallic: f32,
    albedo: Vec3,
}

// one triangle that covers the screen
#[spirv(vertex)]
pub fn vs(#[spirv(vertex_index)] i: u32, #[spirv(position)] pos: &mut Vec4, uv: &mut Vec2) {
    *uv = Vec2::new(((i << 1) & 2) as f32, (i & 2) as f32);
    *pos = (*uv * 2.0 - 1.0).extend(0.0).extend(1.0);
}

fn ggx(nh: f32, r: f32) -> f32 {
    let a = r * r;
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d)
}

fn smith(nv: f32, nl: f32, r: f32) -> f32 {
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    nv / (nv * (1.0 - k) + k) * (nl / (nl * (1.0 - k) + k))
}

fn fresnel(c: f32, f0: Vec3) -> Vec3 {
    f0 + (1.0 - f0) * (1.0 - c).powf(5.0)
}

#[spirv(fragment)]
pub fn fs(uv: Vec2, #[spirv(uniform, descriptor_set = 0, binding = 0)] light: &Light, out: &mut Vec4) {
    let p = uv * 2.0 - 1.0;
    let r2 = p.dot(p);
    if r2 > 1.0 {
        *out = Vec4::new(0.0, 0.0, 0.0, 1.0);
        return;
    }
    let n = p.extend((1.0 - r2).sqrt());
    let view = Vec3::Z;
    let ld = light.dir.normalize();
    let h = (view + ld).normalize();
    let nl = n.dot(ld).max(0.0);
    let nv = n.dot(view).max(0.001);
    let nh = n.dot(h).max(0.0);
    let f0 = Vec3::splat(0.04).lerp(light.albedo, light.metallic);
    let f = fresnel(h.dot(view).max(0.0), f0);
    let spec = f * (ggx(nh, light.roughness) * smith(nv, nl, light.roughness) / (4.0 * nv * nl.max(0.001)));
    let kd = (1.0 - f) * (1.0 - light.metallic);
    let c = (kd * light.albedo / PI + spec) * light.color * nl + light.albedo * 0.03;
    let mapped = c / (c + 1.0);
    *out = mapped.powf(1.0 / 2.2).extend(1.0);
}
