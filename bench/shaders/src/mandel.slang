// Mandelbrot set: the number of iterations for each pixel.
struct Params {
    int width;
    int height;
    int iters;
};
ConstantBuffer<Params> params;
RWStructuredBuffer<float> output;

[shader("compute")]
[numthreads(8, 8, 1)]
void mandel(uint3 id: SV_DispatchThreadID) {
    let x = int(id.x);
    let y = int(id.y);
    if (x >= params.width || y >= params.height) {
        return;
    }
    let c = float2(float(x) / float(params.width) * 3.0 - 2.0, float(y) / float(params.height) * 2.4 - 1.2);
    var z = float2(0.0);
    var n = 0;
    while (n < params.iters && dot(z, z) < 4.0) {
        z = float2(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        n++;
    }
    output[y * params.width + x] = float(n);
}
