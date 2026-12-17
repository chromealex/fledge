// Sum of a big array: each invocation adds every m-th value, from its own index on.
struct Params {
    n: i32,
    m: i32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> data: array<f32>;
@group(0) @binding(2) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(64)
fn reduce(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = i32(id.x);
    if (i >= p.m) {
        return;
    }
    var sum = 0.0;
    for (var j = i; j < p.n; j += p.m) {
        sum += data[j];
    }
    out[i] = sum;
}
