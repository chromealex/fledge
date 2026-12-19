// Screen-space ambient occlusion: 64 samples in a hemisphere around each pixel, turned by a 4 x 4 noise
// (Sascha Willems, Vulkan examples, ssao.frag, MIT).
struct Camera {
    float4x4 projection;
};

Texture2D positions;
Texture2D normals;
Texture2D noise;
SamplerState smp;
SamplerState repeat;
StructuredBuffer<float4> samples;
ConstantBuffer<Camera> camera;

static const float RADIUS = 0.5;
// against banding
static const float BIAS = 0.025;

[shader("fragment")]
float4 ssao(float2 uv: TEXCOORD0): SV_Target {
    let fragPos = positions.Sample(smp, uv).rgb;
    let normal = normalize(normals.Sample(smp, uv).rgb * 2.0 - 1.0);
    // a random vector from the noise, repeated over the screen
    uint w, h, nw, nh;
    positions.GetDimensions(w, h);
    noise.GetDimensions(nw, nh);
    let noiseUV = float2(float(w) / float(nw), float(h) / float(nh)) * uv;
    let randomVec = noise.Sample(repeat, noiseUV).xyz * 2.0 - 1.0;
    let tangent = normalize(randomVec - normal * dot(randomVec, normal));
    let bitangent = cross(tangent, normal);
    let tbn = float3x3(tangent, bitangent, normal);
    var occlusion = 0.0;
    for (int i = 0; i < 64; i++) {
        let samplePos = fragPos + mul(samples[i].xyz, tbn) * RADIUS;
        var offset = mul(camera.projection, float4(samplePos, 1.0));
        offset.xyz = offset.xyz / offset.w * 0.5 + 0.5;
        let sampleDepth = -positions.Sample(smp, offset.xy).w;
        let rangeCheck = smoothstep(0.0, 1.0, RADIUS / abs(fragPos.z - sampleDepth));
        if (sampleDepth >= samplePos.z + BIAS) {
            occlusion += rangeCheck;
        }
    }
    return float4(1.0 - occlusion / 64.0, 0.0, 0.0, 1.0);
}
