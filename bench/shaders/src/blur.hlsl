// Gaussian blur, 5 x 5 pixels, of a texture into an image.
Texture2D<float4> src : register(t0);
RWTexture2D<float4> dst : register(u1);

static const int R = 2;

float weight(int d) {
    float x = float(d);
    return exp(-x * x / 2.0);
}

[numthreads(8, 8, 1)]
void blur(uint3 id : SV_DispatchThreadID) {
    uint w0, h0;
    src.GetDimensions(w0, h0);
    int2 dim = int2(w0, h0);
    int2 p = int2(id.xy);
    if (p.x >= dim.x || p.y >= dim.y) {
        return;
    }
    float4 sum = 0.0;
    float total = 0.0;
    for (int dy = -R; dy <= R; dy++) {
        for (int dx = -R; dx <= R; dx++) {
            float w = weight(dx) * weight(dy);
            sum += src.Load(int3(clamp(p + int2(dx, dy), 0, dim - 1), 0)) * w;
            total += w;
        }
    }
    dst[p] = sum / total;
}
