#version 450
// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 color;
layout(binding = 0) uniform Light {
    vec3 dir;
    float roughness;
    vec3 light;
    float metallic;
    vec3 albedo;
} l;

const float PI = 3.14159265;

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

vec3 fresnel(float c, vec3 f0) {
    return f0 + (1.0 - f0) * pow(1.0 - c, 5.0);
}

void main() {
    vec2 p = uv * 2.0 - 1.0;
    float r2 = dot(p, p);
    if (r2 > 1.0) {
        color = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    vec3 n = vec3(p, sqrt(1.0 - r2));
    vec3 view = vec3(0.0, 0.0, 1.0);
    vec3 ld = normalize(l.dir);
    vec3 h = normalize(view + ld);
    float nl = max(dot(n, ld), 0.0);
    float nv = max(dot(n, view), 0.001);
    float nh = max(dot(n, h), 0.0);
    vec3 f0 = mix(vec3(0.04), l.albedo, l.metallic);
    vec3 f = fresnel(max(dot(h, view), 0.0), f0);
    vec3 spec = f * (ggx(nh, l.roughness) * smith(nv, nl, l.roughness) / (4.0 * nv * max(nl, 0.001)));
    vec3 kd = (1.0 - f) * (1.0 - l.metallic);
    vec3 c = (kd * l.albedo / PI + spec) * l.light * nl + l.albedo * 0.03;
    vec3 mapped = c / (c + 1.0);
    color = vec4(pow(mapped, vec3(1.0 / 2.2)), 1.0);
}
