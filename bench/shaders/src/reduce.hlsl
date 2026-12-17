// Sum of a big array: each invocation adds every m-th value, from its own index on.
cbuffer Params : register(b0) {
    int n;
    int m;
};
StructuredBuffer<float> data : register(t1);
RWStructuredBuffer<float> output : register(u2);

[numthreads(64, 1, 1)]
void reduce(uint3 id : SV_DispatchThreadID) {
    int i = int(id.x);
    if (i >= m) {
        return;
    }
    float sum = 0.0;
    for (int j = i; j < n; j += m) {
        sum += data[j];
    }
    output[i] = sum;
}
