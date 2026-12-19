// Bevy's tone mapping pass (tonemapping.wesl, tonemapping_frag.wesl; MIT or Apache-2.0): sectional color grading
// of shadows, midtones and highlights, the fitted ACES curve (Stephen Hill), saturation, and a deband dither.
#![no_std]
use spirv_std::glam::{Mat3, Mat3A, Vec2, Vec3, Vec4, Vec4Swizzles};
use spirv_std::image::Image2d;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::{Sampler, spirv};

#[repr(C)]
pub struct ColorGrading {
    balance: Mat3A,
    saturation: Vec3,
    _pad0: f32,
    contrast: Vec3,
    _pad1: f32,
    gamma: Vec3,
    _pad2: f32,
    gain: Vec3,
    _pad3: f32,
    lift: Vec3,
    _pad4: f32,
    midtone_range: Vec2,
    exposure: f32,
    hue: f32,
    post_saturation: f32,
}

// half the crossfade between shadows, midtones and highlights
const LEVEL_MARGIN: f32 = 0.1;
const LEVEL_MARGIN_DIV: f32 = 5.0;

fn luminance(v: Vec3) -> f32 {
    v.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

fn powsafe(color: Vec3, power: f32) -> Vec3 {
    color.abs().powf(power) * color.signum()
}

fn sectional_color_grading(color: Vec3, g: &ColorGrading) -> Vec3 {
    let level = (color.x + color.y + color.z) / 3.0;
    // how much of a shadow (x), midtone (y), highlight (z) the color is
    let mid = g.midtone_range;
    let levels = if level < mid.x - LEVEL_MARGIN {
        Vec3::X
    } else if level < mid.x + LEVEL_MARGIN {
        let y = (level - mid.x) * LEVEL_MARGIN_DIV + 0.5;
        Vec3::new(1.0 - y, y, 0.0)
    } else if level < mid.y - LEVEL_MARGIN {
        Vec3::Y
    } else if level < mid.y + LEVEL_MARGIN {
        let z = (level - mid.y) * LEVEL_MARGIN_DIV + 0.5;
        Vec3::new(0.0, 1.0 - z, z)
    } else {
        Vec3::Z
    };
    let contrast = levels.dot(g.contrast);
    let saturation = levels.dot(g.saturation);
    let gamma = levels.dot(g.gamma);
    let gain = levels.dot(g.gain);
    let lift = levels.dot(g.lift);
    let luma = luminance(color);
    let color = luma + saturation * (color - luma);
    let color = 0.5 + (color - 0.5) * contrast;
    // the ASC CDL: (i * gain + lift) ^ (1 / gamma), then the exposure
    let color = powsafe(color * gain + lift, 1.0 / gamma);
    let color = color * powsafe(Vec3::splat(2.0), g.exposure);
    color.max(Vec3::ZERO)
}

fn rrt_and_odt_fit(v: Vec3) -> Vec3 {
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    a / b
}

fn aces_fitted(color: Vec3) -> Vec3 {
    // sRGB => XYZ => D65_2_D60 => AP1 => RRT_SAT (rows)
    let rgb_to_rrt = Mat3::from_cols_array(&[0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777]).transpose();
    // ODT_SAT => XYZ => D60_2_D65 => sRGB (rows)
    let odt_to_rgb = Mat3::from_cols_array(&[1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602]).transpose();
    (odt_to_rgb * rrt_and_odt_fit(rgb_to_rrt * color)).clamp(Vec3::ZERO, Vec3::ONE)
}

fn screen_space_dither(frag_coord: Vec2) -> Vec3 {
    let dither = (Vec3::splat(Vec2::new(171.0, 231.0).dot(frag_coord)) / Vec3::new(103.0, 71.0, 97.0)).fract_gl();
    (dither - 0.5) / 255.0
}

#[spirv(fragment)]
pub fn tonemap(
    #[spirv(frag_coord)] pos: Vec4,
    uv: Vec2,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] g: &ColorGrading,
    #[spirv(descriptor_set = 0, binding = 1)] hdr: &Image2d,
    #[spirv(descriptor_set = 0, binding = 2)] s: &Sampler,
    out: &mut Vec4,
) {
    let hdr_color: Vec4 = hdr.sample(*s, uv);
    let color = sectional_color_grading(hdr_color.xyz().max(Vec3::ZERO), g);
    let color = aces_fitted(color);
    let color = Vec3::splat(luminance(color)).lerp(color, g.post_saturation);
    // dither in gamma 2.2, against banding
    let color = powsafe(color, 1.0 / 2.2) + screen_space_dither(pos.xy());
    *out = powsafe(color, 2.2).extend(hdr_color.w);
}
