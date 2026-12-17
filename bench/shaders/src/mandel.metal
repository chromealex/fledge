#include <metal_stdlib>
using namespace metal;

// Mandelbrot set: the number of iterations for each pixel.
struct Params {
    int width;
    int height;
    int iters;
};

// workgroup size 8 8 1
kernel void mandel(uint3 id [[thread_position_in_grid]], constant Params& p [[buffer(0)]],
                   device float* out [[buffer(1)]]) {
    int x = int(id.x), y = int(id.y);
    if (x >= p.width || y >= p.height) {
        return;
    }
    float2 c = float2(float(x) / float(p.width) * 3.0f - 2.0f, float(y) / float(p.height) * 2.4f - 1.2f);
    float2 z = float2(0.0f);
    int n = 0;
    while (n < p.iters && dot(z, z) < 4.0f) {
        z = float2(z.x * z.x - z.y * z.y, 2.0f * z.x * z.y) + c;
        n++;
    }
    out[y * p.width + x] = float(n);
}
