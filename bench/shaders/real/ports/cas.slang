// AMD FidelityFX Contrast Adaptive Sharpening, the sharpen-only path in 32-bit floats (ffx_cas.h, CAS_Shader.glsl;
// MIT): a 3 x 3 neighbourhood, a sharpening amount from its soft minimum and maximum, a 5-tap filter.
// A workgroup of 64 sharpens 16 x 16 pixels, 4 per invocation.
struct Consts {
    uint4 const0;
    uint4 const1;
};

ConstantBuffer<Consts> c;
Texture2D src;
RWTexture2D<float4> dst;

// the approximations of ffx_a.h, on the bits of a float
float rcpLo(float a) { return asfloat(0x7ef07ebbu - asuint(a)); }
float3 rcpLo(float3 a) { return asfloat(0x7ef07ebbu - asuint(a)); }

float rcpMed(float a) {
    let b = asfloat(0x7ef19fffu - asuint(a));
    return b * (-b * a + 2.0);
}

float sqrtLo(float a) { return asfloat((asuint(a) >> 1) + 0x1fbc4639u); }

float3 min3(float3 x, float3 y, float3 z) { return min(x, min(y, z)); }
float3 max3(float3 x, float3 y, float3 z) { return max(x, max(y, z)); }

float4 casFilter(int2 ip, float peak) {
    //   b
    // d e f
    //   h
    let b = src.Load(int3(ip + int2(0, -1), 0)).rgb;
    let d = src.Load(int3(ip + int2(-1, 0), 0)).rgb;
    let e = src.Load(int3(ip, 0)).rgb;
    let f = src.Load(int3(ip + int2(1, 0), 0)).rgb;
    let h = src.Load(int3(ip + int2(0, 1), 0)).rgb;
    // soft minimum and maximum
    let mn = min3(min3(d, e, f), b, h);
    let mx = max3(max3(d, e, f), b, h);
    let amp = saturate(min(mn, 1.0 - mx) * rcpLo(mx));
    // shaping the amount of sharpening; the filter uses the green weight
    let w = sqrtLo(amp.y) * peak;
    let rcpWeight = rcpMed(1.0 + 4.0 * w);
    return float4(saturate((b * w + d * w + f * w + h * w + e) * rcpWeight), 0.0);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cas(uint3 lid: SV_GroupThreadID, uint3 gid: SV_GroupID) {
    // local xy in a swizzle like a pixel shader's (ARmp8x8)
    let a = lid.x;
    let x = (a >> 1) & 7;
    let y = ((a >> 3) & 6) | (a & 1);
    var p = int2(uint2(x, y) + (gid.xy << 4));
    let peak = asfloat(c.const1.x);
    dst[p] = casFilter(p, peak);
    p.x += 8;
    dst[p] = casFilter(p, peak);
    p.y += 8;
    dst[p] = casFilter(p, peak);
    p.x -= 8;
    dst[p] = casFilter(p, peak);
}
