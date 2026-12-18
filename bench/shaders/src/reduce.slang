// Sum of a big array: each invocation adds every m-th value, from its own index on.
struct Params {
    int n;
    int m;
};
ConstantBuffer<Params> params;
StructuredBuffer<float> data;
RWStructuredBuffer<float> output;

[shader("compute")]
[numthreads(64, 1, 1)]
void reduce(uint3 id: SV_DispatchThreadID) {
    let i = int(id.x);
    if (i >= params.m) {
        return;
    }
    var sum = 0.0;
    for (int j = i; j < params.n; j += params.m) {
        sum += data[j];
    }
    output[i] = sum;
}
