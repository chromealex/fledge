// The first downsample of Bevy's bloom (bloom.wesl; MIT or Apache-2.0): a 13-tap filter (Jimenez, Call of Duty),
// Karis averages of its 5 groups against fireflies, and a soft threshold.
struct Bloom {
    float4 threshold;
    float4 viewport;
    float2 scale;
    float aspect;
};

Texture2D input;
SamplerState s;
ConstantBuffer<Bloom> u;

float3 softThreshold(float3 color) {
    let brightness = max(color.r, max(color.g, color.b));
    var softness = clamp(brightness - u.threshold.y, 0.0, u.threshold.z);
    softness = softness * softness * u.threshold.w;
    let contribution = max(brightness - u.threshold.x, softness) / max(brightness, 0.00001);
    return color * contribution;
}

// 1 / (1 + luma / 4), the luma of Rec. 709
float3 karis(float3 group) {
    return group / (1.0 + dot(group, float3(0.2126, 0.7152, 0.0722)) / 4.0);
}

// a tap off pixels away from uv
float3 at(float2 uv, float2 off) {
    uint2 dim;
    input.GetDimensions(dim.x, dim.y);
    return input.Sample(s, uv + off / float2(dim)).rgb;
}

float3 sample13Tap(float2 uv) {
    let a = at(uv, float2(-2.0, 2.0));
    let b = at(uv, float2(0.0, 2.0));
    let c = at(uv, float2(2.0, 2.0));
    let d = at(uv, float2(-2.0, 0.0));
    let e = input.Sample(s, uv).rgb;
    let f = at(uv, float2(2.0, 0.0));
    let g = at(uv, float2(-2.0, -2.0));
    let h = at(uv, float2(0.0, -2.0));
    let i = at(uv, float2(2.0, -2.0));
    let j = at(uv, float2(-1.0, 1.0));
    let k = at(uv, float2(1.0, 1.0));
    let l = at(uv, float2(-1.0, -1.0));
    let m = at(uv, float2(1.0, -1.0));
    return karis((a + b + d + e) * (0.125 / 4.0)) + karis((b + c + e + f) * (0.125 / 4.0))
        + karis((d + e + g + h) * (0.125 / 4.0)) + karis((e + f + h + i) * (0.125 / 4.0))
        + karis((j + k + l + m) * (0.5 / 4.0));
}

[shader("fragment")]
float4 bloom_down(float2 uv: TEXCOORD0): SV_Target {
    let sampleUV = u.viewport.xy + uv * u.viewport.zw;
    // above 0 against black boxes, below the largest float against NaN
    let c = clamp(sample13Tap(sampleUV), 0.0001, 3.4028235e37);
    return float4(softThreshold(c), 1.0);
}
