// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
static const float PI = 3.14159265;

struct VOut {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
};

cbuffer Light : register(b0) {
    float3 dir;
    float roughness;
    float3 color;
    float metallic;
    float3 albedo;
};

// one triangle that covers the screen
VOut vs(uint i : SV_VertexID) {
    VOut o;
    o.uv = float2((i << 1) & 2, i & 2);
    o.pos = float4(o.uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

float ggx(float nh, float r) {
    float a = r * r;
    float a2 = a * a;
    float d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

float smith(float nv, float nl, float r) {
    float k = (r + 1.0) * (r + 1.0) / 8.0;
    return nv / (nv * (1.0 - k) + k) * (nl / (nl * (1.0 - k) + k));
}

float3 fresnel(float c, float3 f0) {
    return f0 + (1.0 - f0) * pow(1.0 - c, 5.0);
}

float4 fs(VOut v) : SV_Target {
    float2 p = v.uv * 2.0 - 1.0;
    float r2 = dot(p, p);
    if (r2 > 1.0) {
        return float4(0.0, 0.0, 0.0, 1.0);
    }
    float3 n = float3(p, sqrt(1.0 - r2));
    float3 view = float3(0.0, 0.0, 1.0);
    float3 ld = normalize(dir);
    float3 h = normalize(view + ld);
    float nl = max(dot(n, ld), 0.0);
    float nv = max(dot(n, view), 0.001);
    float nh = max(dot(n, h), 0.0);
    float3 f0 = lerp(0.04, albedo, metallic);
    float3 f = fresnel(max(dot(h, view), 0.0), f0);
    float3 spec = f * (ggx(nh, roughness) * smith(nv, nl, roughness) / (4.0 * nv * max(nl, 0.001)));
    float3 kd = (1.0 - f) * (1.0 - metallic);
    float3 c = (kd * albedo / PI + spec) * color * nl + albedo * 0.03;
    float3 mapped = c / (c + 1.0);
    return float4(pow(mapped, 1.0 / 2.2), 1.0);
}
