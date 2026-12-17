#include <metal_stdlib>
using namespace metal;

// Sum of a big array: each invocation adds every m-th value, from its own index on.
struct Params {
    int n;
    int m;
};

// workgroup size 64 1 1
kernel void reduce(uint3 id [[thread_position_in_grid]], constant Params& p [[buffer(0)]],
                   const device float* data [[buffer(1)]], device float* out [[buffer(2)]]) {
    int i = int(id.x);
    if (i >= p.m) {
        return;
    }
    float sum = 0.0f;
    for (int j = i; j < p.n; j += p.m) {
        sum += data[j];
    }
    out[i] = sum;
}
