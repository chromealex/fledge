// The upsample of Bevy's bloom (bloom.wesl; MIT or Apache-2.0): a 3 x 3 tent filter (Jimenez, Call of Duty).
struct Bloom {
    float4 threshold;
    float4 viewport;
    float2 scale;
    float aspect;
};

Texture2D input;
SamplerState s;
ConstantBuffer<Bloom> u;

[shader("fragment")]
float4 bloom_up(float2 uv: TEXCOORD0): SV_Target {
    uint2 dim;
    input.GetDimensions(dim.x, dim.y);
    let fragSize = u.scale / float2(dim);
    let x = fragSize.x;
    let y = fragSize.y;
    let a = input.Sample(s, float2(uv.x - x, uv.y + y)).rgb;
    let b = input.Sample(s, float2(uv.x, uv.y + y)).rgb;
    let c = input.Sample(s, float2(uv.x + x, uv.y + y)).rgb;
    let d = input.Sample(s, float2(uv.x - x, uv.y)).rgb;
    let e = input.Sample(s, uv).rgb;
    let f = input.Sample(s, float2(uv.x + x, uv.y)).rgb;
    let g = input.Sample(s, float2(uv.x - x, uv.y - y)).rgb;
    let h = input.Sample(s, float2(uv.x, uv.y - y)).rgb;
    let i = input.Sample(s, float2(uv.x + x, uv.y - y)).rgb;
    let col = e * 0.25 + (b + d + f + h) * 0.125 + (a + c + g + i) * 0.0625;
    return float4(col, 1.0);
}
