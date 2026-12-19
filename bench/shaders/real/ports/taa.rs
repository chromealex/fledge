// Bevy's temporal anti-aliasing (taa.wesl; MIT or Apache-2.0), with tone mapping: the history reprojected by the
// motion of the nearest of 5 depths, read with a 5-tap Catmull-Rom filter, clipped towards the 3 x 3 neighbourhood's
// variance box in YCoCg, and blended by a confidence kept in the history's alpha.
#![no_std]
use spirv_std::glam::{UVec2, Vec2, Vec3, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Sampler, spirv};

// the blend rate without confidence in the history, and the least one
const DEFAULT_HISTORY_BLEND_RATE: f32 = 0.1;
const MIN_HISTORY_BLEND_RATE: f32 = 0.015;

fn tonemap(color: Vec3) -> Vec3 {
    color * (1.0 / (color.max_element() + 1.0))
}

fn reverse_tonemap(color: Vec3) -> Vec3 {
    color * (1.0 / (1.0 - color.max_element()))
}

fn rgb_to_ycocg(rgb: Vec3) -> Vec3 {
    let y = rgb.x / 4.0 + rgb.y / 2.0 + rgb.z / 4.0;
    let co = rgb.x / 2.0 - rgb.z / 2.0;
    let cg = -rgb.x / 4.0 + rgb.y / 2.0 - rgb.z / 4.0;
    Vec3::new(y, co, cg)
}

fn ycocg_to_rgb(ycocg: Vec3) -> Vec3 {
    let r = ycocg.x + ycocg.y - ycocg.z;
    let g = ycocg.x + ycocg.z;
    let b = ycocg.x - ycocg.y - ycocg.z;
    Vec3::new(r, g, b).clamp(Vec3::ZERO, Vec3::ONE)
}

fn clip_towards_aabb_center(history_color: Vec3, aabb_min: Vec3, aabb_max: Vec3) -> Vec3 {
    let p_clip = 0.5 * (aabb_max + aabb_min);
    let e_clip = 0.5 * (aabb_max - aabb_min) + 0.00000001;
    let v_clip = history_color - p_clip;
    let ma_unit = (v_clip / e_clip).abs().max_element();
    if ma_unit > 1.0 { p_clip + v_clip / ma_unit } else { history_color }
}

#[spirv(fragment)]
pub fn taa(
    uv: Vec2,
    #[spirv(descriptor_set = 0, binding = 0)] view_target: &Image2d,
    #[spirv(descriptor_set = 0, binding = 1)] history: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] motion_vectors: &Image2d,
    #[spirv(descriptor_set = 0, binding = 3)] depth: &Image2d,
    #[spirv(descriptor_set = 0, binding = 4)] nearest: &Sampler,
    #[spirv(descriptor_set = 0, binding = 5)] linear: &Sampler,
    out_view_target: &mut Vec4,
    out_history: &mut Vec4,
) {
    let texture_size = view_target.query_size_lod::<UVec2>(0).as_vec2();
    let texel_size = 1.0 / texture_size;
    let original_color: Vec4 = view_target.sample(*nearest, uv);
    let current_color = tonemap(original_color.xyz());

    // the motion vector of the nearest depth of 5, against ghosting at edges (reversed z: nearest is largest)
    let offset = texel_size * 2.0;
    let mut closest_uv = uv;
    let mut closest_depth = depth.sample(*nearest, uv).x;
    let mut nearer = |d_uv: Vec2| {
        let d = depth.sample(*nearest, d_uv).x;
        if d > closest_depth {
            closest_uv = d_uv;
            closest_depth = d;
        }
    };
    nearer(uv + Vec2::new(-offset.x, offset.y));
    nearer(uv + Vec2::new(offset.x, offset.y));
    nearer(uv + Vec2::new(-offset.x, -offset.y));
    nearer(uv + Vec2::new(offset.x, -offset.y));
    let closest_motion_vector = motion_vectors.sample(*nearest, closest_uv).xy();
    let history_uv = uv - closest_motion_vector;

    // the history by a 5-tap Catmull-Rom filter of bilinear samples
    let sample_position = history_uv * texture_size;
    let texel_center = (sample_position - 0.5).floor() + 0.5;
    let f = sample_position - texel_center;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (texel_center - 1.0) * texel_size;
    let t3 = (texel_center + 2.0) * texel_size;
    let t12 = (texel_center + w2 / w12) * texel_size;
    let hist = |x: f32, y: f32| -> Vec3 { history.sample(*linear, Vec2::new(x, y)).xyz() };
    let history_color = hist(t12.x, t0.y) * w12.x * w0.y
        + hist(t0.x, t12.y) * w0.x * w12.y
        + hist(t12.x, t12.y) * w12.x * w12.y
        + hist(t3.x, t12.y) * w3.x * w12.y
        + hist(t12.x, t3.y) * w12.x * w3.y;

    // the variance box of the 3 x 3 neighbourhood in YCoCg
    let at = |x: f32, y: f32| -> Vec3 { rgb_to_ycocg(tonemap(view_target.sample(*nearest, uv + Vec2::new(x, y) * texel_size).xyz())) };
    let s = [
        at(-1.0, 1.0),
        at(0.0, 1.0),
        at(1.0, 1.0),
        at(-1.0, 0.0),
        rgb_to_ycocg(current_color),
        at(1.0, 0.0),
        at(-1.0, -1.0),
        at(0.0, -1.0),
        at(1.0, -1.0),
    ];
    let mut moment_1 = Vec3::ZERO;
    let mut moment_2 = Vec3::ZERO;
    for i in 0..9 {
        moment_1 += s[i];
        moment_2 += s[i] * s[i];
    }
    let mean = moment_1 / 9.0;
    let variance = moment_2 / 9.0 - mean * mean;
    let v = variance.max(Vec3::ZERO);
    let std_deviation = Vec3::new(v.x.sqrt(), v.y.sqrt(), v.z.sqrt());
    let history_color = ycocg_to_rgb(clip_towards_aabb_center(rgb_to_ycocg(history_color), mean - std_deviation, mean + std_deviation));

    // more confidence while the pixel stays still
    let pixel_motion_vector = closest_motion_vector.abs() * texture_size;
    let mut history_confidence = history.sample(*nearest, uv).w;
    if pixel_motion_vector.x < 0.01 && pixel_motion_vector.y < 0.01 {
        history_confidence += 10.0;
    } else {
        history_confidence = 1.0;
    }
    let mut current_color_factor = (1.0 / history_confidence).clamp(MIN_HISTORY_BLEND_RATE, DEFAULT_HISTORY_BLEND_RATE);
    // none for a history from outside the screen
    if history_uv != history_uv.clamp(Vec2::ZERO, Vec2::ONE) {
        current_color_factor = 1.0;
        history_confidence = 1.0;
    }
    let current_color = history_color.lerp(current_color, current_color_factor);
    *out_view_target = reverse_tonemap(current_color).extend(original_color.w);
    *out_history = current_color.extend(history_confidence);
}
