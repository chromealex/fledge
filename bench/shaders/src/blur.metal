#include <metal_stdlib>
using namespace metal;

// Gaussian blur, 5 x 5 pixels, of a texture into an image.
constant int R = 2;

static float weight(int d) {
    float x = float(d);
    return exp(-x * x / 2.0f);
}

// workgroup size 8 8 1
kernel void blur(uint3 id [[thread_position_in_grid]],
                 texture2d<float, access::read> src [[texture(0)]],
                 texture2d<float, access::write> dst [[texture(1)]]) {
    int2 dim = int2(src.get_width(), src.get_height());
    int2 p = int2(id.xy);
    if (p.x >= dim.x || p.y >= dim.y) {
        return;
    }
    float4 sum = float4(0.0f);
    float total = 0.0f;
    for (int dy = -R; dy <= R; dy++) {
        for (int dx = -R; dx <= R; dx++) {
            float w = weight(dx) * weight(dy);
            sum += src.read(uint2(clamp(p + int2(dx, dy), int2(0), dim - 1))) * w;
            total += w;
        }
    }
    dst.write(sum / total, uint2(p));
}
