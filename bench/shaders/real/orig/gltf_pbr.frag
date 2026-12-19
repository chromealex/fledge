#version 450
// Khronos glTF Sample Renderer (Apache-2.0), source/Renderer/shaders/pbr.frag at 82d229b, for a metallic-roughness
// material lit by image-based lighting and punctual lights (USE_IBL, USE_PUNCTUAL, MATERIAL_METALLICROUGHNESS,
// ALPHAMODE_OPAQUE, DEBUG_NONE; no other extension), assembled into one file: the branches of main that these
// defines keep (as unifdef gives them) and the functions it calls, copied from brdf.glsl, ibl.glsl, punctual.glsl
// and functions.glsl. The renderer's WebGL uniforms are in two uniform blocks, and the vertex inputs (position,
// normal) and the material's textures come from a G-buffer, as in a deferred pass.

layout(location = 0) in vec2 inUV;
layout(location = 0) out vec4 g_finalColor;

const float M_PI = 3.141592653589793;
#define LIGHT_COUNT 4

struct Light
{
    vec3 direction;
    float range;

    vec3 color;
    float intensity;

    vec3 position;
    float innerConeCos;

    float outerConeCos;
    int type;
};

const int LightType_Directional = 0;
const int LightType_Point = 1;
const int LightType_Spot = 2;

layout(binding = 0) uniform Lights { Light u_Lights[LIGHT_COUNT + 1]; };
layout(binding = 1) uniform Params {
    mat3 u_EnvRotation;
    vec3 u_Camera;
    float u_EnvIntensity;
    vec3 u_UniformEnvironmentColor;
    int u_UseUniformEnvironment;
    vec3 u_EmissiveFactor;
    int u_MipCount;
};

layout(binding = 2) uniform samplerCube u_LambertianEnvSampler;
layout(binding = 3) uniform samplerCube u_GGXEnvSampler;
layout(binding = 4) uniform sampler2D u_GGXLUT;
layout(binding = 5) uniform sampler2D u_Position;
layout(binding = 6) uniform sampler2D u_Normal;
layout(binding = 7) uniform sampler2D u_BaseColor;
layout(binding = 8) uniform sampler2D u_MetallicRoughness;

vec3 v_Position;
vec3 v_Normal;

struct NormalInfo {
    vec3 ng;   // Geometry normal
    vec3 t;    // Geometry tangent
    vec3 b;    // Geometry bitangent
    vec3 n;    // Shading normal
    vec3 ntex; // Normal from texture, scaling is accounted for.
    mat3 tbn;  // Basis that tangent-space normal maps are decoded with, see getNormalInfo.
};

struct MaterialInfo
{
    float ior;
    float perceptualRoughness;      // roughness value, as authored by the model creator (input to shader)
    vec3 f0_dielectric;

    float alphaRoughness;           // roughness mapped to a more linear change in the roughness (proposed by [2])

    float fresnel_w;

    vec3 f90;                       // reflectance color at grazing angle
    vec3 f90_dielectric;
    float metallic;

    vec3 baseColor;

    float specularWeight; // product of specularFactor and specularTexture.a
};

// functions.glsl
float clampedDot(vec3 x, vec3 y)
{
    return clamp(dot(x, y), 0.0, 1.0);
}

// material_info.glsl, getBaseColor and getMetallicRoughnessInfo, with the textures of the G-buffer
vec4 getBaseColor()
{
    return texture(u_BaseColor, inUV);
}

MaterialInfo getMetallicRoughnessInfo(MaterialInfo info)
{
    vec4 mrSample = texture(u_MetallicRoughness, inUV);
    info.perceptualRoughness = mrSample.r;
    info.metallic = mrSample.g;
    return info;
}

// pbr.frag, getNormalInfo without a normal map or tangents
NormalInfo getNormalInfo(vec3 v)
{
    NormalInfo info;
    info.ng = normalize(v_Normal);
    info.n = info.ng;
    return info;
}

// brdf.glsl
vec3 F_Schlick(vec3 f0, vec3 f90, float VdotH)
{
    return f0 + (f90 - f0) * pow(clamp(1.0 - VdotH, 0.0, 1.0), 5.0);
}

float V_GGX(float NdotL, float NdotV, float alphaRoughness)
{
    float alphaRoughnessSq = alphaRoughness * alphaRoughness;

    float GGXV = NdotL * sqrt(NdotV * NdotV * (1.0 - alphaRoughnessSq) + alphaRoughnessSq);
    float GGXL = NdotV * sqrt(NdotL * NdotL * (1.0 - alphaRoughnessSq) + alphaRoughnessSq);

    float GGX = GGXV + GGXL;
    if (GGX > 0.0)
    {
        return 0.5 / GGX;
    }
    return 0.0;
}

float D_GGX(float NdotH, float alphaRoughness)
{
    float alphaRoughnessSq = alphaRoughness * alphaRoughness;
    float f = (NdotH * NdotH) * (alphaRoughnessSq - 1.0) + 1.0;
    return alphaRoughnessSq / (M_PI * f * f);
}

vec3 BRDF_lambertian(vec3 diffuseColor)
{
    return (diffuseColor / M_PI);
}

vec3 BRDF_specularGGX(float alphaRoughness, float NdotL, float NdotV, float NdotH)
{
    float Vis = V_GGX(NdotL, NdotV, alphaRoughness);
    float D = D_GGX(NdotH, alphaRoughness);

    return vec3(Vis * D);
}

// ibl.glsl
vec3 getDiffuseLight(vec3 n)
{
    if (u_UseUniformEnvironment == 1) {
        return u_UniformEnvironmentColor * u_EnvIntensity;
    }
    vec4 textureSample = texture(u_LambertianEnvSampler, u_EnvRotation * n);
    textureSample.rgb *= u_EnvIntensity;
    return textureSample.rgb;
}

vec4 getSpecularSample(vec3 reflection, float lod)
{
    if (u_UseUniformEnvironment == 1) {
        return vec4(u_UniformEnvironmentColor * u_EnvIntensity, 1.0);
    }
    vec4 textureSample = textureLod(u_GGXEnvSampler, u_EnvRotation * reflection, lod);
    textureSample.rgb *= u_EnvIntensity;
    return textureSample;
}

vec3 getIBLGGXFresnel(vec3 n, vec3 v, float roughness, vec3 F0, float specularWeight)
{
    float NdotV = clampedDot(n, v);
    vec2 brdfSamplePoint = clamp(vec2(NdotV, roughness), vec2(0.0, 0.0), vec2(1.0, 1.0));
    vec2 f_ab = texture(u_GGXLUT, brdfSamplePoint).rg;
    vec3 Fr = max(vec3(1.0 - roughness), F0) - F0;
    vec3 k_S = F0 + Fr * pow(1.0 - NdotV, 5.0);
    vec3 FssEss = specularWeight * (k_S * f_ab.x + f_ab.y);

    float Ems = (1.0 - (f_ab.x + f_ab.y));
    vec3 F_avg = specularWeight * (F0 + (1.0 - F0) / 21.0);
    vec3 FmsEms = Ems * FssEss * F_avg / (1.0 - F_avg * Ems);

    return FssEss + FmsEms;
}

vec3 getIBLRadianceGGX(vec3 n, vec3 v, float roughness)
{
    float NdotV = clampedDot(n, v);
    float lod = roughness * float(u_MipCount - 1);
    vec3 reflection = normalize(reflect(-v, n));
    vec4 specularSample = getSpecularSample(reflection, lod);

    vec3 specularLight = specularSample.rgb;

    return specularLight;
}

// punctual.glsl
float getRangeAttenuation(float range, float distance)
{
    if (range <= 0.0)
    {
        // negative range means unlimited
        return 1.0 / pow(distance, 2.0);
    }
    return max(min(1.0 - pow(distance / range, 4.0), 1.0), 0.0) / pow(distance, 2.0);
}

float getSpotAttenuation(vec3 pointToLight, vec3 spotDirection, float outerConeCos, float innerConeCos)
{
    float actualCos = dot(normalize(spotDirection), normalize(-pointToLight));
    if (actualCos > outerConeCos)
    {
        if (actualCos < innerConeCos)
        {
            float angularAttenuation = (actualCos - outerConeCos) / (innerConeCos - outerConeCos);
            return angularAttenuation * angularAttenuation;
        }
        return 1.0;
    }
    return 0.0;
}

vec3 getLighIntensity(Light light, vec3 pointToLight)
{
    float rangeAttenuation = 1.0;
    float spotAttenuation = 1.0;

    if (light.type != LightType_Directional)
    {
        rangeAttenuation = getRangeAttenuation(light.range, length(pointToLight));
    }
    if (light.type == LightType_Spot)
    {
        spotAttenuation = getSpotAttenuation(pointToLight, light.direction, light.outerConeCos, light.innerConeCos);
    }

    return rangeAttenuation * spotAttenuation * light.intensity * light.color;
}

void main()
{
    v_Position = texture(u_Position, inUV).xyz;
    v_Normal = texture(u_Normal, inUV).xyz;

    vec4 baseColor = getBaseColor();
    baseColor.a = 1.0;
    vec3 color = vec3(0);
    vec3 v = normalize(u_Camera - v_Position);
    NormalInfo normalInfo = getNormalInfo(v);
    vec3 n = normalInfo.n;
    float NdotV = clampedDot(n, v);
    MaterialInfo materialInfo;
    materialInfo.baseColor = baseColor.rgb;
    materialInfo.ior = 1.5;
    materialInfo.f0_dielectric = vec3(0.04);
    materialInfo.specularWeight = 1.0;
    materialInfo.f90 = vec3(1.0);
    materialInfo.f90_dielectric = materialInfo.f90;
    materialInfo = getMetallicRoughnessInfo(materialInfo);
    materialInfo.perceptualRoughness = clamp(materialInfo.perceptualRoughness, 0.0, 1.0);
    materialInfo.metallic = clamp(materialInfo.metallic, 0.0, 1.0);
    materialInfo.alphaRoughness = materialInfo.perceptualRoughness * materialInfo.perceptualRoughness;
    vec3 f_specular_dielectric = vec3(0.0);
    vec3 f_specular_metal = vec3(0.0);
    vec3 f_diffuse = vec3(0.0);
    vec3 f_dielectric_brdf_ibl = vec3(0.0);
    vec3 f_metal_brdf_ibl = vec3(0.0);
    vec3 f_emissive = vec3(0.0);
    vec3 clearcoat_brdf = vec3(0.0);
    vec3 f_sheen = vec3(0.0);
    vec3 f_specular_transmission = vec3(0.0);
    vec3 f_diffuse_transmission = vec3(0.0);
    float clearcoatFactor = 0.0;
    vec3 clearcoatFresnel = vec3(0);
    float albedoSheenScaling = 1.0;
    float diffuseTransmissionThickness = 1.0;
    vec3 diffuseTransmissionIBL = vec3(0.0);
    f_diffuse = getDiffuseLight(n) * baseColor.rgb ;
    f_specular_metal = getIBLRadianceGGX(n, v, materialInfo.perceptualRoughness);
    f_specular_dielectric = f_specular_metal;
    vec3 f_metal_fresnel_ibl = getIBLGGXFresnel(n, v, materialInfo.perceptualRoughness, baseColor.rgb, 1.0);
    f_metal_brdf_ibl = f_metal_fresnel_ibl * f_specular_metal;
    vec3 f_dielectric_fresnel_ibl = getIBLGGXFresnel(n, v, materialInfo.perceptualRoughness, materialInfo.f0_dielectric, materialInfo.specularWeight);
    f_dielectric_brdf_ibl = mix(f_diffuse, f_specular_dielectric,  f_dielectric_fresnel_ibl);
    color = mix(f_dielectric_brdf_ibl, f_metal_brdf_ibl, materialInfo.metallic);
    color = f_sheen + color * albedoSheenScaling;
    color = mix(color, clearcoat_brdf, clearcoatFactor * clearcoatFresnel);
    f_diffuse = vec3(0.0);
    f_specular_dielectric = vec3(0.0);
    f_specular_metal = vec3(0.0);
    vec3 f_dielectric_brdf = vec3(0.0);
    vec3 f_metal_brdf = vec3(0.0);
    for (int i = 0; i < LIGHT_COUNT; ++i)
    {
        Light light = u_Lights[i];
        vec3 pointToLight;
        if (light.type != LightType_Directional)
        {
            pointToLight = light.position - v_Position;
        }
        else
        {
            pointToLight = -light.direction;
        }
        vec3 l = normalize(pointToLight);   // Direction from surface point to light
        vec3 h = l + v;
        float hLen = length(h);
        h = hLen > 1e-5 ? h / hLen : n;
        float NdotL = clampedDot(n, l);
        float NdotH = clampedDot(n, h);
        float VdotH = clampedDot(v, h);
        vec3 dielectric_fresnel = F_Schlick(materialInfo.f0_dielectric * materialInfo.specularWeight, materialInfo.f90_dielectric, VdotH);
        vec3 metal_fresnel = F_Schlick(baseColor.rgb, vec3(1.0), VdotH);
        vec3 lightIntensity = getLighIntensity(light, pointToLight);
        vec3 l_diffuse = lightIntensity * NdotL * BRDF_lambertian(baseColor.rgb);
        vec3 l_specular_dielectric = vec3(0.0);
        vec3 l_specular_metal = vec3(0.0);
        vec3 l_dielectric_brdf = vec3(0.0);
        vec3 l_metal_brdf = vec3(0.0);
        vec3 l_clearcoat_brdf = vec3(0.0);
        vec3 l_sheen = vec3(0.0);
        float l_albedoSheenScaling = 1.0;
        vec3 l_diffuse_btdf = vec3(0.0);
        vec3 l_transmission = vec3(0.0);
        vec3 intensity = getLighIntensity(light, pointToLight);
        l_specular_metal = intensity * NdotL * BRDF_specularGGX(materialInfo.alphaRoughness, NdotL, NdotV, NdotH);
        l_specular_dielectric = l_specular_metal;
        l_metal_brdf = metal_fresnel * l_specular_metal;
        l_dielectric_brdf = mix(l_diffuse, l_specular_dielectric, dielectric_fresnel); // Do we need to handle vec3 fresnel here?
        vec3 l_color = mix(l_dielectric_brdf, l_metal_brdf, materialInfo.metallic);
        l_color = l_sheen + l_color * l_albedoSheenScaling;
        l_color = mix(l_color, l_clearcoat_brdf, clearcoatFactor * clearcoatFresnel);
        color += l_color;
    }
    f_emissive = u_EmissiveFactor;
    color = f_emissive * (1.0 - clearcoatFactor * clearcoatFresnel) + color;
    g_finalColor = vec4(color.rgb, baseColor.a);
}
