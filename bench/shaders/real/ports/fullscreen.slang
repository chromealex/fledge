// The vertex shader of every full-screen pass: one triangle over the target, uv from 0 to 1.
struct VOut {
    float4 pos: SV_Position;
    float2 uv: TEXCOORD0;
};

[shader("vertex")]
VOut vs(uint i: SV_VertexID) {
    let uv = float2((i << 1) & 2, i & 2);
    return { float4(uv * 2.0 - 1.0, 0.0, 1.0), uv };
}
