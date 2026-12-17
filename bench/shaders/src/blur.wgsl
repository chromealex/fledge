// Gaussian blur, 5 x 5 pixels, of a texture into an image.
const R = 2;

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba32float, write>;

fn weight(d: i32) -> f32 {
    let x = f32(d);
    return exp(-x * x / 2.0);
}

@compute @workgroup_size(8, 8)
fn blur(@builtin(global_invocation_id) id: vec3<u32>) {
    let dim = vec2<i32>(textureDimensions(src));
    let p = vec2<i32>(id.xy);
    if (p.x >= dim.x || p.y >= dim.y) {
        return;
    }
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var dy = -R; dy <= R; dy++) {
        for (var dx = -R; dx <= R; dx++) {
            let w = weight(dx) * weight(dy);
            sum += textureLoad(src, clamp(p + vec2<i32>(dx, dy), vec2<i32>(0), dim - 1), 0) * w;
            total += w;
        }
    }
    textureStore(dst, p, sum / total);
}
