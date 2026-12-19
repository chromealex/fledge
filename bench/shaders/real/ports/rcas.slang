// AMD FidelityFX Super Resolution 1, RCAS: robust contrast adaptive sharpening, in 32-bit floats (ffx_fsr1.h,
// FSR_Pass.glsl; MIT). The most negative lobe that does not clip the 3 x 3 cross, per channel, then a 5-tap filter.
struct Consts {
    uint4 con0;
    uint4 con1;
    uint4 con2;
    uint4 con3;
    uint4 sample;
};

ConstantBuffer<Consts> c;
Texture2D src;
RWTexture2D<float4> dst;

static const float RCAS_LIMIT = 0.1875;

float rcpMed(float a) {
    let b = asfloat(0x7ef19fffu - asuint(a));
    return b * (-b * a + 2.0);
}

float3 rcasFilter(int2 p, float sharpness) {
    //   b
    // d e f
    //   h
    let b = src.Load(int3(p + int2(0, -1), 0)).rgb;
    let d = src.Load(int3(p + int2(-1, 0), 0)).rgb;
    let e = src.Load(int3(p, 0)).rgb;
    let f = src.Load(int3(p + int2(1, 0), 0)).rgb;
    let h = src.Load(int3(p + int2(0, 1), 0)).rgb;
    let mn4 = min(min(b, min(d, f)), h);
    let mx4 = max(max(b, max(d, f)), h);
    // the limits of the lobe before the result clips at 0 or 1
    let hitMin = min(mn4, e) * (1.0 / (4.0 * mx4));
    let hitMax = (1.0 - max(mx4, e)) * (1.0 / (4.0 * mn4 - 4.0));
    let lobes = max(-hitMin, hitMax);
    let lobe = max(-RCAS_LIMIT, min(max(lobes.x, max(lobes.y, lobes.z)), 0.0)) * sharpness;
    let rcpL = rcpMed(4.0 * lobe + 1.0);
    return (lobe * b + lobe * d + lobe * h + lobe * f + e) * rcpL;
}

float4 rcasPixel(uint2 p) {
    var col = rcasFilter(int2(p), asfloat(c.con0.x));
    if (c.sample.x == 1) {
        col *= col;
    }
    return float4(col, 1.0);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void rcas(uint3 lid: SV_GroupThreadID, uint3 gid: SV_GroupID) {
    let a = lid.x;
    var p = uint2((a >> 1) & 7, ((a >> 3) & 6) | (a & 1)) + (gid.xy << 4);
    dst[p] = rcasPixel(p);
    p.x += 8;
    dst[p] = rcasPixel(p);
    p.y += 8;
    dst[p] = rcasPixel(p);
    p.x -= 8;
    dst[p] = rcasPixel(p);
}
