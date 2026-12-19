// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
static const float PI = 3.14159265;

struct VOut {
    float4 pos: SV_Position;
    float2 uv: TEXCOORD0;
};

struct Light {
    float3 dir;
    float roughness;
    float3 color;
    float metallic;
    float3 albedo;
};
ConstantBuffer<Light> light;

// one triangle that covers the screen
[shader("vertex")]
VOut vs(uint i: SV_VertexID) {
    VOut o;
    o.uv = float2((i << 1) & 2, i & 2);
    o.pos = float4(o.uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

float ggx(float nh, float r) {
    let a = r * r;
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

float smith(float nv, float nl, float r) {
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    return nv / (nv * (1.0 - k) + k) * (nl / (nl * (1.0 - k) + k));
}

float3 fresnel(float c, float3 f0) {
    return f0 + (1.0 - f0) * pow(1.0 - c, 5.0);
}

[shader("fragment")]
float4 fs(VOut v): SV_Target {
    let p = v.uv * 2.0 - 1.0;
    let r2 = dot(p, p);
    if (r2 > 1.0) {
        return float4(0.0, 0.0, 0.0, 1.0);
    }
    let n = float3(p, sqrt(1.0 - r2));
    let view = float3(0.0, 0.0, 1.0);
    let ld = normalize(light.dir);
    let h = normalize(view + ld);
    let nl = max(dot(n, ld), 0.0);
    let nv = max(dot(n, view), 0.001);
    let nh = max(dot(n, h), 0.0);
    let f0 = lerp(float3(0.04), light.albedo, light.metallic);
    let f = fresnel(max(dot(h, view), 0.0), f0);
    let spec = f * (ggx(nh, light.roughness) * smith(nv, nl, light.roughness) / (4.0 * nv * max(nl, 0.001)));
    let kd = (1.0 - f) * (1.0 - light.metallic);
    let c = (kd * light.albedo / PI + spec) * light.color * nl + light.albedo * 0.03;
    let mapped = c / (c + 1.0);
    return float4(pow(mapped, 1.0 / 2.2), 1.0);
}
