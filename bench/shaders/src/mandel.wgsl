// Mandelbrot set: the number of iterations for each pixel.
struct Params {
    width: i32,
    height: i32,
    iters: i32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(8, 8)
fn mandel(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = i32(id.x);
    let y = i32(id.y);
    if (x >= p.width || y >= p.height) {
        return;
    }
    let c = vec2<f32>(f32(x) / f32(p.width) * 3.0 - 2.0, f32(y) / f32(p.height) * 2.4 - 1.2);
    var z = vec2<f32>(0.0);
    var n = 0;
    while (n < p.iters && dot(z, z) < 4.0) {
        z = vec2<f32>(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        n++;
    }
    out[y * p.width + x] = f32(n);
}
