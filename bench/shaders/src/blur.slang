// Gaussian blur, 5 x 5 pixels, of a texture into an image.
Texture2D<float4> src;
RWTexture2D<float4> dst;

static const int R = 2;

float weight(int d) {
    let x = float(d);
    return exp(-x * x / 2.0);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void blur(uint3 id: SV_DispatchThreadID) {
    uint w, h;
    src.GetDimensions(w, h);
    let dim = int2(w, h);
    let p = int2(id.xy);
    if (any(p >= dim)) {
        return;
    }
    var sum = float4(0.0);
    var total = 0.0;
    for (int dy = -R; dy <= R; dy++) {
        for (int dx = -R; dx <= R; dx++) {
            let w = weight(dx) * weight(dy);
            sum += src.Load(int3(clamp(p + int2(dx, dy), 0, dim - 1), 0)) * w;
            total += w;
        }
    }
    dst[p] = sum / total;
}
