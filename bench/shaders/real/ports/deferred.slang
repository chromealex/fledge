// Deferred lighting: six point lights over a G-buffer (Sascha Willems, Vulkan examples, deferred.frag, MIT).
struct Light {
    float4 position;
    float3 color;
    float radius;
};

struct View {
    float4 viewPos;
    int debug;
};

Texture2D position;
Texture2D normals;
Texture2D albedos;
SamplerState smp;
StructuredBuffer<Light> lights;
ConstantBuffer<View> view;

[shader("fragment")]
float4 deferred(float2 uv: TEXCOORD0): SV_Target {
    let fragPos = position.Sample(smp, uv).rgb;
    let normal = normals.Sample(smp, uv).rgb;
    let albedo = albedos.Sample(smp, uv);
    if (view.debug > 0) {
        switch (view.debug) {
        case 1: return float4(fragPos, 1.0);
        case 2: return float4(normal, 1.0);
        case 4: return float4(albedo.aaa, 1.0);
        default: return float4(albedo.rgb, 1.0);
        }
    }
    // no ambient light
    var color = albedo.rgb * 0.0;
    for (int i = 0; i < 6; i++) {
        let toLight = lights[i].position.xyz - fragPos;
        let dist = length(toLight);
        let v = normalize(view.viewPos.xyz - fragPos);
        let l = normalize(toLight);
        let atten = lights[i].radius / (pow(dist, 2.0) + 1.0);
        let n = normalize(normal);
        let diff = lights[i].color * albedo.rgb * max(0.0, dot(n, l)) * atten;
        // the specular strength is in the alpha of the albedo
        let r = reflect(-l, n);
        let spec = lights[i].color * albedo.a * pow(max(0.0, dot(r, v)), 16.0) * atten;
        color += diff + spec;
    }
    return float4(color, 1.0);
}
