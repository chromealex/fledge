// Mandelbrot set: the number of iterations for each pixel.
cbuffer Params : register(b0) {
    int width;
    int height;
    int iters;
};
RWStructuredBuffer<float> output : register(u1);

[numthreads(8, 8, 1)]
void mandel(uint3 id : SV_DispatchThreadID) {
    int x = int(id.x), y = int(id.y);
    if (x >= width || y >= height) {
        return;
    }
    float2 c = float2(float(x) / float(width) * 3.0 - 2.0, float(y) / float(height) * 2.4 - 1.2);
    float2 z = 0.0;
    int n = 0;
    while (n < iters && dot(z, z) < 4.0) {
        z = float2(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        n++;
    }
    output[y * width + x] = float(n);
}
