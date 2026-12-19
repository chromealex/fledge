// Written by hand, beside the MSL of lights.fdg: the same layout, names and indices (spec/shaders.md).
#include <metal_stdlib>
using namespace metal;

struct Light {
    packed_float3 pos;
    float power;
    packed_float3 color;
    uint on;
};

struct Varyings {
    float4 pos [[position]];
    float2 uv [[user(locn0)]];
    float4 tint [[user(locn1)]];
};

// workgroup size 4 1 1
kernel void total(uint3 id [[thread_position_in_grid]], device const Light* lights [[buffer(0)]], device float* out [[buffer(1)]]) {
    Light l = lights[id.x];
    out[id.x] = l.pos[0] + l.pos[1] + l.pos[2] + l.power * 10.0f + l.color[1] * 100.0f + float(l.on) * 1000.0f;
}

fragment float4 fs(Varyings v [[stage_in]]) {
    return float4(v.uv, v.tint.g, v.tint.b);
}
