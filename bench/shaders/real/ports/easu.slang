// AMD FidelityFX Super Resolution 1, EASU: edge-adaptive spatial upsampling, in 32-bit floats (ffx_fsr1.h,
// FSR_Pass.glsl; MIT). 12 taps from 4 gathers per channel, a direction and length of the local edge from the
// luma, a Lanczos-like kernel stretched along the edge, the result clamped to the 4 nearest taps.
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
SamplerState smp;

float rcpLo(float a) { return asfloat(0x7ef07ebbu - asuint(a)); }
float rsqLo(float a) { return asfloat(0x5f347d74u - (asuint(a) >> 1)); }

// accumulates one tap: off is from the resolve position to the tap
void tap(inout float3 aC, inout float aW, float2 off, float2 dir, float2 len, float lob, float clp, float3 col) {
    let v = float2(off.x * dir.x + off.y * dir.y, off.x * -dir.y + off.y * dir.x) * len;
    let d2 = min(v.x * v.x + v.y * v.y, clp);
    var wB = 2.0 / 5.0 * d2 - 1.0;
    var wA = lob * d2 - 1.0;
    wB *= wB;
    wA *= wA;
    wB = 25.0 / 16.0 * wB - (25.0 / 16.0 - 1.0);
    let w = wB * wA;
    aC += col * w;
    aW += w;
}

// adds the direction and length of one of the 4 bilinear corners, weighed by w;
// the luma of the + around it: a above, b left, c centre, d right, e below
void edge(inout float2 dir, inout float len, float w, float lA, float lB, float lC, float lD, float lE) {
    let dc = lD - lC;
    let cb = lC - lB;
    let dirX = lD - lB;
    var lenX = saturate(abs(dirX) * rcpLo(max(abs(dc), abs(cb))));
    lenX *= lenX;
    let ec = lE - lC;
    let ca = lC - lA;
    let dirY = lE - lA;
    var lenY = saturate(abs(dirY) * rcpLo(max(abs(ec), abs(ca))));
    lenY *= lenY;
    dir += float2(dirX, dirY) * w;
    len += lenX * w;
    len += lenY * w;
}

float3 easuFilter(uint2 ip) {
    var pp = float2(ip) * asfloat(c.con0.xy) + asfloat(c.con0.zw);
    let fp = floor(pp);
    pp -= fp;
    let p0 = fp * asfloat(c.con1.xy) + asfloat(c.con1.zw);
    let p1 = p0 + asfloat(c.con2.xy);
    let p2 = p0 + asfloat(c.con2.zw);
    let p3 = p0 + asfloat(c.con3.xy);
    //    b c
    //  e f g h
    //  i j k l
    //    n o
    let bczzR = src.GatherRed(smp, p0);
    let bczzG = src.GatherGreen(smp, p0);
    let bczzB = src.GatherBlue(smp, p0);
    let ijfeR = src.GatherRed(smp, p1);
    let ijfeG = src.GatherGreen(smp, p1);
    let ijfeB = src.GatherBlue(smp, p1);
    let klhgR = src.GatherRed(smp, p2);
    let klhgG = src.GatherGreen(smp, p2);
    let klhgB = src.GatherBlue(smp, p2);
    let zzonR = src.GatherRed(smp, p3);
    let zzonG = src.GatherGreen(smp, p3);
    let zzonB = src.GatherBlue(smp, p3);
    // luma times 2
    let bczzL = bczzB * 0.5 + (bczzR * 0.5 + bczzG);
    let ijfeL = ijfeB * 0.5 + (ijfeR * 0.5 + ijfeG);
    let klhgL = klhgB * 0.5 + (klhgR * 0.5 + klhgG);
    let zzonL = zzonB * 0.5 + (zzonR * 0.5 + zzonG);
    float bL = bczzL.x, cL = bczzL.y;
    float iL = ijfeL.x, jL = ijfeL.y, fL = ijfeL.z, eL = ijfeL.w;
    float kL = klhgL.x, lL = klhgL.y, hL = klhgL.z, gL = klhgL.w;
    float oL = zzonL.z, nL = zzonL.w;
    // the direction and length of the edge, bilinear over the 4 corners f g j k
    var dir = float2(0.0);
    var len = 0.0;
    edge(dir, len, (1.0 - pp.x) * (1.0 - pp.y), bL, eL, fL, gL, jL);
    edge(dir, len, pp.x * (1.0 - pp.y), cL, fL, gL, hL, kL);
    edge(dir, len, (1.0 - pp.x) * pp.y, fL, iL, jL, kL, nL);
    edge(dir, len, pp.x * pp.y, gL, jL, kL, lL, oL);
    var dirR = dir.x * dir.x + dir.y * dir.y;
    let zro = dirR < 1.0 / 32768.0;
    dirR = rsqLo(dirR);
    dirR = select(zro, 1.0, dirR);
    dir.x = select(zro, 1.0, dir.x);
    dir *= dirR;
    len = len * 0.5;
    len *= len;
    let stretch = (dir.x * dir.x + dir.y * dir.y) * rcpLo(max(abs(dir.x), abs(dir.y)));
    let len2 = float2(1.0 + (stretch - 1.0) * len, 1.0 + -0.5 * len);
    let lob = 0.5 + (1.0 / 4.0 - 0.04 - 0.5) * len;
    let clp = rcpLo(lob);
    // the 4 nearest taps clamp the result
    let f = float3(ijfeR.z, ijfeG.z, ijfeB.z);
    let g = float3(klhgR.w, klhgG.w, klhgB.w);
    let j = float3(ijfeR.y, ijfeG.y, ijfeB.y);
    let k = float3(klhgR.x, klhgG.x, klhgB.x);
    let min4 = min(min(f, min(g, j)), k);
    let max4 = max(max(f, max(g, j)), k);
    var aC = float3(0.0);
    var aW = 0.0;
    tap(aC, aW, float2(0.0, -1.0) - pp, dir, len2, lob, clp, float3(bczzR.x, bczzG.x, bczzB.x));
    tap(aC, aW, float2(1.0, -1.0) - pp, dir, len2, lob, clp, float3(bczzR.y, bczzG.y, bczzB.y));
    tap(aC, aW, float2(-1.0, 1.0) - pp, dir, len2, lob, clp, float3(ijfeR.x, ijfeG.x, ijfeB.x));
    tap(aC, aW, float2(0.0, 1.0) - pp, dir, len2, lob, clp, j);
    tap(aC, aW, float2(0.0, 0.0) - pp, dir, len2, lob, clp, f);
    tap(aC, aW, float2(-1.0, 0.0) - pp, dir, len2, lob, clp, float3(ijfeR.w, ijfeG.w, ijfeB.w));
    tap(aC, aW, float2(1.0, 1.0) - pp, dir, len2, lob, clp, k);
    tap(aC, aW, float2(2.0, 1.0) - pp, dir, len2, lob, clp, float3(klhgR.y, klhgG.y, klhgB.y));
    tap(aC, aW, float2(2.0, 0.0) - pp, dir, len2, lob, clp, float3(klhgR.z, klhgG.z, klhgB.z));
    tap(aC, aW, float2(1.0, 0.0) - pp, dir, len2, lob, clp, g);
    tap(aC, aW, float2(1.0, 2.0) - pp, dir, len2, lob, clp, float3(zzonR.z, zzonG.z, zzonB.z));
    tap(aC, aW, float2(0.0, 2.0) - pp, dir, len2, lob, clp, float3(zzonR.w, zzonG.w, zzonB.w));
    return min(max4, max(min4, aC * (1.0 / aW)));
}

// the color of output pixel p, squared if the sample asks (the input is in gamma 2)
float4 easuPixel(uint2 p) {
    var col = easuFilter(p);
    if (c.sample.x == 1) {
        col *= col;
    }
    return float4(col, 1.0);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void easu(uint3 lid: SV_GroupThreadID, uint3 gid: SV_GroupID) {
    let a = lid.x;
    var p = uint2((a >> 1) & 7, ((a >> 3) & 6) | (a & 1)) + (gid.xy << 4);
    dst[p] = easuPixel(p);
    p.x += 8;
    dst[p] = easuPixel(p);
    p.y += 8;
    dst[p] = easuPixel(p);
    p.x -= 8;
    dst[p] = easuPixel(p);
}
