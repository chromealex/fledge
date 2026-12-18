// A lit sphere: physically based shading (GGX, Smith, Schlick) in a fragment shader.
const PI = 3.14159265;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

struct Light {
    dir: vec3<f32>,
    roughness: f32,
    color: vec3<f32>,
    metallic: f32,
    albedo: vec3<f32>,
}

@group(0) @binding(0) var<uniform> l: Light;

// one triangle that covers the screen
@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return VOut(vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

fn ggx(nh: f32, r: f32) -> f32 {
    let a = r * r;
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn smith(nv: f32, nl: f32, r: f32) -> f32 {
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    return nv / (nv * (1.0 - k) + k) * (nl / (nl * (1.0 - k) + k));
}

fn fresnel(c: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (1.0 - f0) * pow(1.0 - c, 5.0);
}

@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {
    let p = v.uv * 2.0 - 1.0;
    let r2 = dot(p, p);
    if (r2 > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let n = vec3<f32>(p, sqrt(1.0 - r2));
    let view = vec3<f32>(0.0, 0.0, 1.0);
    let ld = normalize(l.dir);
    let h = normalize(view + ld);
    let nl = max(dot(n, ld), 0.0);
    let nv = max(dot(n, view), 0.001);
    let nh = max(dot(n, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), l.albedo, l.metallic);
    let f = fresnel(max(dot(h, view), 0.0), f0);
    let spec = f * (ggx(nh, l.roughness) * smith(nv, nl, l.roughness) / (4.0 * nv * max(nl, 0.001)));
    let kd = (1.0 - f) * (1.0 - l.metallic);
    let c = (kd * l.albedo / PI + spec) * l.color * nl + l.albedo * 0.03;
    let mapped = c / (c + 1.0);
    return vec4<f32>(pow(mapped, vec3<f32>(1.0 / 2.2)), 1.0);
}
