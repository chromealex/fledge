#include <metal_stdlib>
using namespace metal;

// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
constant float PI = 3.14159265f;

struct VOut {
    float4 pos [[position]];
    float2 uv [[user(locn0)]];
};

struct Light {
    packed_float3 dir;
    float roughness;
    packed_float3 color;
    float metallic;
    packed_float3 albedo;
    float pad;
};

// one triangle that covers the screen
vertex VOut vs(uint i [[vertex_id]]) {
    float2 uv = float2((i << 1) & 2, i & 2);
    return VOut{float4(uv * 2.0f - 1.0f, 0.0f, 1.0f), uv};
}

static float ggx(float nh, float r) {
    float a = r * r;
    float a2 = a * a;
    float d = nh * nh * (a2 - 1.0f) + 1.0f;
    return a2 / (PI * d * d);
}

static float smith(float nv, float nl, float r) {
    float k = (r + 1.0f) * (r + 1.0f) / 8.0f;
    return nv / (nv * (1.0f - k) + k) * (nl / (nl * (1.0f - k) + k));
}

static float3 fresnel(float c, float3 f0) {
    return f0 + (1.0f - f0) * pow(1.0f - c, 5.0f);
}

fragment float4 fs(VOut v [[stage_in]], constant Light& l [[buffer(0)]]) {
    float2 p = v.uv * 2.0f - 1.0f;
    float r2 = dot(p, p);
    if (r2 > 1.0f) {
        return float4(0.0f, 0.0f, 0.0f, 1.0f);
    }
    float3 n = float3(p, sqrt(1.0f - r2));
    float3 view = float3(0.0f, 0.0f, 1.0f);
    float3 ld = normalize(float3(l.dir));
    float3 h = normalize(view + ld);
    float nl = max(dot(n, ld), 0.0f);
    float nv = max(dot(n, view), 0.001f);
    float nh = max(dot(n, h), 0.0f);
    float3 f0 = mix(float3(0.04f), float3(l.albedo), l.metallic);
    float3 f = fresnel(max(dot(h, view), 0.0f), f0);
    float3 spec = f * (ggx(nh, l.roughness) * smith(nv, nl, l.roughness) / (4.0f * nv * max(nl, 0.001f)));
    float3 kd = (1.0f - f) * (1.0f - l.metallic);
    float3 c = (kd * float3(l.albedo) / PI + spec) * float3(l.color) * nl + float3(l.albedo) * 0.03f;
    float3 mapped = c / (c + 1.0f);
    return float4(pow(mapped, float3(1.0f / 2.2f)), 1.0f);
}
