// The glTF reference PBR shading of a metallic-roughness material: image-based light (a diffuse cube, a
// prefiltered specular cube and the split-sum lookup table) and punctual lights (directional, point, spot),
// from the Khronos glTF Sample Renderer (pbr.frag, brdf.glsl, ibl.glsl, punctual.glsl; Apache-2.0),
// as a deferred pass over a G-buffer.
#![no_std]
use core::f32::consts::PI;
use spirv_std::glam::{Mat3A, Vec2, Vec3, Vec3A, Vec4, Vec4Swizzles};
use spirv_std::image::{Cubemap, Image2d};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct Light {
    direction: Vec3,
    range: f32,
    color: Vec3,
    intensity: f32,
    position: Vec3,
    inner_cone_cos: f32,
    outer_cone_cos: f32,
    kind: i32,
    _pad: [i32; 2],
}

#[repr(C)]
pub struct Params {
    env_rotation: Mat3A,
    camera: Vec3,
    env_intensity: f32,
    uniform_env_color: Vec3,
    use_uniform_env: i32,
    emissive: Vec3,
    mip_count: i32,
}

const DIRECTIONAL: i32 = 0;
const SPOT: i32 = 2;
const LIGHT_COUNT: usize = 4;

struct Ibl<'a> {
    p: &'a Params,
    lambertian: &'a Cubemap,
    ggx: &'a Cubemap,
    lut: &'a Image2d,
    smp: Sampler,
}

fn clamped_dot(x: Vec3, y: Vec3) -> f32 {
    x.dot(y).clamp(0.0, 1.0)
}

fn f_schlick(f0: Vec3, f90: Vec3, v_dot_h: f32) -> Vec3 {
    f0 + (f90 - f0) * (1.0 - v_dot_h).clamp(0.0, 1.0).powf(5.0)
}

// the visibility term of the GGX (Smith height-correlated) and the GGX distribution
fn v_ggx(n_dot_l: f32, n_dot_v: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let ggx_v = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).sqrt();
    let ggx_l = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).sqrt();
    let ggx = ggx_v + ggx_l;
    if ggx > 0.0 { 0.5 / ggx } else { 0.0 }
}

fn d_ggx(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let f = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    a2 / (PI * f * f)
}

impl Ibl<'_> {
    fn rotate(&self, v: Vec3) -> Vec3 {
        (self.p.env_rotation * Vec3A::from(v)).into()
    }

    fn diffuse(&self, n: Vec3) -> Vec3 {
        if self.p.use_uniform_env == 1 {
            return self.p.uniform_env_color * self.p.env_intensity;
        }
        let c: Vec4 = self.lambertian.sample(self.smp, self.rotate(n));
        c.xyz() * self.p.env_intensity
    }

    fn radiance_ggx(&self, n: Vec3, v: Vec3, roughness: f32) -> Vec3 {
        let lod = roughness * (self.p.mip_count - 1) as f32;
        let r = (-v).reflect(n).normalize();
        if self.p.use_uniform_env == 1 {
            return self.p.uniform_env_color * self.p.env_intensity;
        }
        let c: Vec4 = self.ggx.sample_by_lod(self.smp, self.rotate(r), lod);
        c.xyz() * self.p.env_intensity
    }

    // roughness-dependent Fresnel with multiple scattering (Fdez-Aguera)
    fn ggx_fresnel(&self, n: Vec3, v: Vec3, roughness: f32, f0: Vec3, specular_weight: f32) -> Vec3 {
        let n_dot_v = clamped_dot(n, v);
        let f_ab = self.lut.sample(self.smp, Vec2::new(n_dot_v, roughness).clamp(Vec2::ZERO, Vec2::ONE)).xy();
        let fr = Vec3::splat(1.0 - roughness).max(f0) - f0;
        let k_s = f0 + fr * (1.0 - n_dot_v).powf(5.0);
        let fss_ess = specular_weight * (k_s * f_ab.x + f_ab.y);
        let ems = 1.0 - (f_ab.x + f_ab.y);
        let f_avg = specular_weight * (f0 + (1.0 - f0) / 21.0);
        let fms_ems = ems * fss_ess * f_avg / (1.0 - f_avg * ems);
        fss_ess + fms_ems
    }
}

fn range_attenuation(range: f32, distance: f32) -> f32 {
    if range <= 0.0 {
        return 1.0 / distance.powf(2.0);
    }
    (1.0 - (distance / range).powf(4.0)).min(1.0).max(0.0) / distance.powf(2.0)
}

fn spot_attenuation(to_light: Vec3, dir: Vec3, outer: f32, inner: f32) -> f32 {
    let actual = dir.normalize().dot((-to_light).normalize());
    if actual > outer {
        if actual < inner {
            let a = (actual - outer) / (inner - outer);
            return a * a;
        }
        return 1.0;
    }
    0.0
}

fn light_intensity(light: &Light, to_light: Vec3) -> Vec3 {
    let range = if light.kind != DIRECTIONAL { range_attenuation(light.range, to_light.length()) } else { 1.0 };
    let spot = if light.kind == SPOT {
        spot_attenuation(to_light, light.direction, light.outer_cone_cos, light.inner_cone_cos)
    } else {
        1.0
    };
    range * spot * light.intensity * light.color
}

#[spirv(fragment)]
pub fn gltf_pbr(
    uv: Vec2,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 0)] lights: &[Light],
    #[spirv(uniform, descriptor_set = 0, binding = 1)] p: &Params,
    #[spirv(descriptor_set = 0, binding = 2)] lambertian: &Cubemap,
    #[spirv(descriptor_set = 0, binding = 3)] ggx: &Cubemap,
    #[spirv(descriptor_set = 0, binding = 4)] lut: &Image2d,
    #[spirv(descriptor_set = 0, binding = 5)] positions: &Image2d,
    #[spirv(descriptor_set = 0, binding = 6)] normals: &Image2d,
    #[spirv(descriptor_set = 0, binding = 7)] base_colors: &Image2d,
    #[spirv(descriptor_set = 0, binding = 8)] metal_rough: &Image2d,
    #[spirv(descriptor_set = 0, binding = 9)] smp: &Sampler,
    out: &mut Vec4,
) {
    let smp = *smp;
    let position = positions.sample(smp, uv).xyz();
    let base = base_colors.sample(smp, uv).xyz();
    let mr: Vec4 = metal_rough.sample(smp, uv);
    let roughness = mr.x.clamp(0.0, 1.0);
    let metallic = mr.y.clamp(0.0, 1.0);
    let alpha = roughness * roughness;
    let f0 = Vec3::splat(0.04);
    let f90 = Vec3::ONE;
    let v = (p.camera - position).normalize();
    let n = normals.sample(smp, uv).xyz().normalize();
    let n_dot_v = clamped_dot(n, v);

    // image-based light
    let ibl = Ibl { p, lambertian, ggx, lut, smp };
    let f_diffuse = ibl.diffuse(n) * base;
    let f_specular = ibl.radiance_ggx(n, v, roughness);
    let metal_ibl = ibl.ggx_fresnel(n, v, roughness, base, 1.0) * f_specular;
    let dielectric_ibl = f_diffuse + (f_specular - f_diffuse) * ibl.ggx_fresnel(n, v, roughness, f0, 1.0);
    let mut color = dielectric_ibl.lerp(metal_ibl, metallic);

    // punctual lights
    for i in 0..LIGHT_COUNT {
        let light = &lights[i];
        let to_light = if light.kind != DIRECTIONAL { light.position - position } else { -light.direction };
        let l = to_light.normalize();
        let h = l + v;
        let h_len = h.length();
        let h = if h_len > 1e-5 { h / h_len } else { n };
        let n_dot_l = clamped_dot(n, l);
        let n_dot_h = clamped_dot(n, h);
        let v_dot_h = clamped_dot(v, h);
        let dielectric_fresnel = f_schlick(f0, f90, v_dot_h);
        let metal_fresnel = f_schlick(base, Vec3::ONE, v_dot_h);
        let l_diffuse = light_intensity(light, to_light) * n_dot_l * (base / PI);
        // computed again, as the renderer does
        let intensity = light_intensity(light, to_light);
        let l_specular = intensity * n_dot_l * (v_ggx(n_dot_l, n_dot_v, alpha) * d_ggx(n_dot_h, alpha));
        let l_dielectric = l_diffuse + (l_specular - l_diffuse) * dielectric_fresnel;
        color += l_dielectric.lerp(metal_fresnel * l_specular, metallic);
    }
    *out = (p.emissive + color).extend(1.0);
}
