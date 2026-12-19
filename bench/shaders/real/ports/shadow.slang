// Shadow mapping with percentage-closer filtering, 3 x 3 taps (Sascha Willems, Vulkan examples,
// shadowmapping/scene.frag, MIT), as a full-screen pass over a G-buffer.
struct Light {
    float4x4 lightSpace;
    float4 lightPos;
    float4 viewPos;
};

ConstantBuffer<Light> light;
Texture2D shadow_map;
Texture2D positions;
Texture2D normals;
Texture2D albedos;
SamplerState smp;
SamplerState near;

static const float AMBIENT = 0.1;

float textureProj(float4 coord, float2 off) {
    if (coord.z > -1.0 && coord.z < 1.0) {
        let dist = shadow_map.Sample(smp, coord.xy + off).r;
        if (coord.w > 0.0 && dist < coord.z) {
            return AMBIENT;
        }
    }
    return 1.0;
}

float filterPCF(float4 coord) {
    uint w, h;
    shadow_map.GetDimensions(w, h);
    let d = 1.5 / float2(w, h);
    var shadow = 0.0;
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            shadow += textureProj(coord, d * float2(x, y));
        }
    }
    return shadow / 9.0;
}

[shader("fragment")]
float4 shadow(float2 uv: TEXCOORD0): SV_Target {
    let pos = positions.Sample(near, uv).xyz;
    let normal = normals.Sample(near, uv).xyz;
    let color = albedos.Sample(near, uv).rgb;
    // from light space to texture coordinates
    let bias = float4x4(0.5, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0);
    let coord = mul(mul(bias, light.lightSpace), float4(pos, 1.0));
    let shade = filterPCF(coord / coord.w);
    let n = normalize(normal);
    // twice: the sample normalizes it in the vertex shader and again per pixel
    let l = normalize(normalize(light.lightPos.xyz - pos));
    let diffuse = max(dot(n, l), AMBIENT) * color;
    return float4(diffuse * shade, 1.0);
}
