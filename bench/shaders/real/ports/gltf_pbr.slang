// The glTF reference PBR shading of a metallic-roughness material: image-based light (a diffuse cube, a
// prefiltered specular cube and the split-sum lookup table) and punctual lights (directional, point, spot),
// from the Khronos glTF Sample Renderer (pbr.frag, brdf.glsl, ibl.glsl, punctual.glsl; Apache-2.0),
// as a deferred pass over a G-buffer.
enum LightType {
    Directional = 0,
    Point = 1,
    Spot = 2,
};

struct Light {
    float3 direction;
    float range;
    float3 color;
    float intensity;
    float3 position;
    float innerConeCos;
    float outerConeCos;
    LightType type;
};

struct Params {
    float3x3 envRotation;
    float3 camera;
    float envIntensity;
    float3 uniformEnvColor;
    int useUniformEnv;
    float3 emissive;
    int mipCount;
};

StructuredBuffer<Light> lights;
ConstantBuffer<Params> p;
TextureCube lambertian;
TextureCube ggx;
Texture2D lut;
Texture2D positions;
Texture2D normals;
Texture2D base_colors;
Texture2D metal_rough;
SamplerState smp;

static const int LIGHT_COUNT = 4;
static const float PI = 3.141592653589793;

float clampedDot(float3 x, float3 y) {
    return saturate(dot(x, y));
}

float3 fSchlick(float3 f0, float3 f90, float vDotH) {
    return f0 + (f90 - f0) * pow(saturate(1.0 - vDotH), 5.0);
}

// the visibility term of the GGX (Smith height-correlated) and the GGX distribution
float vGGX(float nDotL, float nDotV, float alpha) {
    let a2 = alpha * alpha;
    let ggxV = nDotL * sqrt(nDotV * nDotV * (1.0 - a2) + a2);
    let ggxL = nDotV * sqrt(nDotL * nDotL * (1.0 - a2) + a2);
    let g = ggxV + ggxL;
    return g > 0.0 ? 0.5 / g : 0.0;
}

float dGGX(float nDotH, float alpha) {
    let a2 = alpha * alpha;
    let f = nDotH * nDotH * (a2 - 1.0) + 1.0;
    return a2 / (PI * f * f);
}

float3 diffuseLight(float3 n) {
    if (p.useUniformEnv == 1) {
        return p.uniformEnvColor * p.envIntensity;
    }
    return lambertian.Sample(smp, mul(p.envRotation, n)).rgb * p.envIntensity;
}

float3 iblRadianceGGX(float3 n, float3 v, float roughness) {
    let lod = roughness * float(p.mipCount - 1);
    let r = normalize(reflect(-v, n));
    if (p.useUniformEnv == 1) {
        return p.uniformEnvColor * p.envIntensity;
    }
    return ggx.SampleLevel(smp, mul(p.envRotation, r), lod).rgb * p.envIntensity;
}

// roughness-dependent Fresnel with multiple scattering (Fdez-Aguera)
float3 iblGGXFresnel(float3 n, float3 v, float roughness, float3 f0, float specularWeight) {
    let nDotV = clampedDot(n, v);
    let fAB = lut.Sample(smp, saturate(float2(nDotV, roughness))).rg;
    let fr = max(1.0 - roughness, f0) - f0;
    let kS = f0 + fr * pow(1.0 - nDotV, 5.0);
    let fssEss = specularWeight * (kS * fAB.x + fAB.y);
    let ems = 1.0 - (fAB.x + fAB.y);
    let fAvg = specularWeight * (f0 + (1.0 - f0) / 21.0);
    let fmsEms = ems * fssEss * fAvg / (1.0 - fAvg * ems);
    return fssEss + fmsEms;
}

float rangeAttenuation(float range, float distance) {
    if (range <= 0.0) {
        return 1.0 / pow(distance, 2.0);
    }
    return max(min(1.0 - pow(distance / range, 4.0), 1.0), 0.0) / pow(distance, 2.0);
}

float spotAttenuation(float3 toLight, float3 dir, float outer, float inner) {
    let actual = dot(normalize(dir), normalize(-toLight));
    if (actual > outer) {
        if (actual < inner) {
            let a = (actual - outer) / (inner - outer);
            return a * a;
        }
        return 1.0;
    }
    return 0.0;
}

float3 lightIntensity(Light light, float3 toLight) {
    var range = 1.0;
    var spot = 1.0;
    if (light.type != LightType.Directional) {
        range = rangeAttenuation(light.range, length(toLight));
    }
    if (light.type == LightType.Spot) {
        spot = spotAttenuation(toLight, light.direction, light.outerConeCos, light.innerConeCos);
    }
    return range * spot * light.intensity * light.color;
}

[shader("fragment")]
float4 gltf_pbr(float2 uv: TEXCOORD0): SV_Target {
    let position = positions.Sample(smp, uv).xyz;
    let base = base_colors.Sample(smp, uv).rgb;
    let mr = metal_rough.Sample(smp, uv);
    let roughness = saturate(mr.r);
    let metallic = saturate(mr.g);
    let alpha = roughness * roughness;
    let f0 = float3(0.04);
    let f90 = float3(1.0);
    let v = normalize(p.camera - position);
    let n = normalize(normals.Sample(smp, uv).xyz);
    let nDotV = clampedDot(n, v);

    // image-based light
    let fDiffuse = diffuseLight(n) * base;
    let fSpecular = iblRadianceGGX(n, v, roughness);
    let metalIbl = iblGGXFresnel(n, v, roughness, base, 1.0) * fSpecular;
    let dielectricIbl = lerp(fDiffuse, fSpecular, iblGGXFresnel(n, v, roughness, f0, 1.0));
    var color = lerp(dielectricIbl, metalIbl, metallic);

    // punctual lights
    for (int i = 0; i < LIGHT_COUNT; i++) {
        let light = lights[i];
        let toLight = light.type != LightType.Directional ? light.position - position : -light.direction;
        let l = normalize(toLight);
        var h = l + v;
        let hLen = length(h);
        h = select(hLen > 1e-5, h / hLen, n);
        let nDotL = clampedDot(n, l);
        let nDotH = clampedDot(n, h);
        let vDotH = clampedDot(v, h);
        let dielectricFresnel = fSchlick(f0, f90, vDotH);
        let metalFresnel = fSchlick(base, float3(1.0), vDotH);
        let lDiffuse = lightIntensity(light, toLight) * nDotL * (base / PI);
        // computed again, as the renderer does
        let intensity = lightIntensity(light, toLight);
        let lSpecular = intensity * nDotL * float3(vGGX(nDotL, nDotV, alpha) * dGGX(nDotH, alpha));
        let lDielectric = lerp(lDiffuse, lSpecular, dielectricFresnel);
        color += lerp(lDielectric, metalFresnel * lSpecular, metallic);
    }
    return float4(p.emissive + color, 1.0);
}
