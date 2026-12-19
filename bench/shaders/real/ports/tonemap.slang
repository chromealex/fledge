// Bevy's tone mapping pass (tonemapping.wesl, tonemapping_frag.wesl; MIT or Apache-2.0): sectional color grading
// of shadows, midtones and highlights, the fitted ACES curve (Stephen Hill), saturation, and a deband dither.
struct ColorGrading {
    float3x3 balance;
    float3 saturation;
    float3 contrast;
    float3 gamma;
    float3 gain;
    float3 lift;
    float2 midtoneRange;
    float exposure;
    float hue;
    float postSaturation;
};

ConstantBuffer<ColorGrading> g;
Texture2D hdr;
SamplerState s;

// half the crossfade between shadows, midtones and highlights
static const float LEVEL_MARGIN = 0.1;
static const float LEVEL_MARGIN_DIV = 5.0;

float luminance(float3 v) {
    return dot(v, float3(0.2126, 0.7152, 0.0722));
}

float3 powsafe(float3 color, float power) {
    return pow(abs(color), power) * sign(color);
}

float3 sectionalColorGrading(float3 color) {
    let level = (color.r + color.g + color.b) / 3.0;
    // how much of a shadow (x), midtone (y), highlight (z) the color is
    var levels = float3(0.0);
    let mid = g.midtoneRange;
    if (level < mid.x - LEVEL_MARGIN) {
        levels.x = 1.0;
    } else if (level < mid.x + LEVEL_MARGIN) {
        levels.y = (level - mid.x) * LEVEL_MARGIN_DIV + 0.5;
        levels.x = 1.0 - levels.y;
    } else if (level < mid.y - LEVEL_MARGIN) {
        levels.y = 1.0;
    } else if (level < mid.y + LEVEL_MARGIN) {
        levels.z = (level - mid.y) * LEVEL_MARGIN_DIV + 0.5;
        levels.y = 1.0 - levels.z;
    } else {
        levels.z = 1.0;
    }
    let contrast = dot(levels, g.contrast);
    let saturation = dot(levels, g.saturation);
    let gamma = dot(levels, g.gamma);
    let gain = dot(levels, g.gain);
    let lift = dot(levels, g.lift);
    let luma = luminance(color);
    color = luma + saturation * (color - luma);
    color = 0.5 + (color - 0.5) * contrast;
    // the ASC CDL: (i * gain + lift) ^ (1 / gamma), then the exposure
    color = powsafe(color * gain + lift, 1.0 / gamma);
    color = color * powsafe(float3(2.0), g.exposure);
    return max(color, 0.0);
}

float3 rrtAndOdtFit(float3 v) {
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

float3 acesFitted(float3 color) {
    // sRGB => XYZ => D65_2_D60 => AP1 => RRT_SAT
    let rgbToRrt = float3x3(0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777);
    // ODT_SAT => XYZ => D60_2_D65 => sRGB
    let odtToRgb = float3x3(1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602);
    return saturate(mul(odtToRgb, rrtAndOdtFit(mul(rgbToRrt, color))));
}

float3 screenSpaceDither(float2 fragCoord) {
    let dither = frac(dot(float2(171.0, 231.0), fragCoord) / float3(103.0, 71.0, 97.0));
    return (dither - 0.5) / 255.0;
}

[shader("fragment")]
float4 tonemap(float4 pos: SV_Position, float2 uv: TEXCOORD0): SV_Target {
    let hdrColor = hdr.Sample(s, uv);
    var color = sectionalColorGrading(max(hdrColor.rgb, 0.0));
    color = acesFitted(color);
    color = lerp(luminance(color), color, g.postSaturation);
    // dither in gamma 2.2, against banding
    color = powsafe(color, 1.0 / 2.2);
    color += screenSpaceDither(pos.xy);
    color = powsafe(color, 2.2);
    return float4(color, hdrColor.a);
}
