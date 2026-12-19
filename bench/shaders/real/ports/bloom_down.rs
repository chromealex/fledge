// The first downsample of Bevy's bloom (bloom.wesl; MIT or Apache-2.0): a 13-tap filter (Jimenez, Call of Duty),
// Karis averages of its 5 groups against fireflies, and a soft threshold.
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

fn soft_threshold(u: &Bloom, color: Vec3) -> Vec3 {
    let brightness = color.max_element();
    let softness = (brightness - u.threshold.y).clamp(0.0, u.threshold.z);
    let softness = softness * softness * u.threshold.w;
    let contribution = (brightness - u.threshold.x).max(softness) / brightness.max(0.00001);
    color * contribution
}

// 1 / (1 + luma / 4), the luma of Rec. 709
fn karis(group: Vec3) -> Vec3 {
    group * (1.0 / (1.0 + group.dot(Vec3::new(0.2126, 0.7152, 0.0722)) / 4.0))
}

fn sample_13_tap(t: &Image2d, s: Sampler, uv: Vec2) -> Vec3 {
    let px = 1.0 / t.query_size_lod::<UVec2>(0).as_vec2();
    let at = |x: f32, y: f32| -> Vec3 { t.sample(s, uv + Vec2::new(x, y) * px).xyz() };
    let (a, b, c) = (at(-2.0, 2.0), at(0.0, 2.0), at(2.0, 2.0));
    let (d, e, f) = (at(-2.0, 0.0), at(0.0, 0.0), at(2.0, 0.0));
    let (g, h, i) = (at(-2.0, -2.0), at(0.0, -2.0), at(2.0, -2.0));
    let (j, k, l, m) = (at(-1.0, 1.0), at(1.0, 1.0), at(-1.0, -1.0), at(1.0, -1.0));
    karis((a + b + d + e) * (0.125 / 4.0))
        + karis((b + c + e + f) * (0.125 / 4.0))
        + karis((d + e + g + h) * (0.125 / 4.0))
        + karis((e + f + h + i) * (0.125 / 4.0))
        + karis((j + k + l + m) * (0.5 / 4.0))
}

#[spirv(fragment)]
pub fn bloom_down(
    uv: Vec2,
    #[spirv(descriptor_set = 0, binding = 0)] input: &Image2d,
    #[spirv(descriptor_set = 0, binding = 1)] s: &Sampler,
    #[spirv(uniform, descriptor_set = 0, binding = 2)] u: &Bloom,
    out: &mut Vec4,
) {
    let sample_uv = u.viewport.xy() + uv * u.viewport.zw();
    // above 0 against black boxes, below the largest float against NaN
    let c = sample_13_tap(input, *s, sample_uv).clamp(Vec3::splat(0.0001), Vec3::splat(3.4028235e37));
    *out = soft_threshold(u, c).extend(1.0);
}
