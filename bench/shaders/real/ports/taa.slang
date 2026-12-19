// Bevy's temporal anti-aliasing (taa.wesl; MIT or Apache-2.0), with tone mapping: the history reprojected by the
// motion of the nearest of 5 depths, read with a 5-tap Catmull-Rom filter, clipped towards the 3 x 3 neighbourhood's
// variance box in YCoCg, and blended by a confidence kept in the history's alpha.
struct Output {
    float4 viewTarget: SV_Target0;
    float4 history: SV_Target1;
};

Texture2D view_target;
Texture2D history;
Texture2D motion_vectors;
Texture2D depth;
SamplerState nearest;
SamplerState linear;

// the blend rate without confidence in the history, and the least one
static const float DEFAULT_HISTORY_BLEND_RATE = 0.1;
static const float MIN_HISTORY_BLEND_RATE = 0.015;

float max3(float3 x) {
    return max(x.r, max(x.g, x.b));
}

float3 tonemap(float3 color) {
    return color * (1.0 / (max3(color) + 1.0));
}

float3 reverseTonemap(float3 color) {
    return color * (1.0 / (1.0 - max3(color)));
}

float3 rgbToYCoCg(float3 rgb) {
    let y = rgb.r / 4.0 + rgb.g / 2.0 + rgb.b / 4.0;
    let co = rgb.r / 2.0 - rgb.b / 2.0;
    let cg = -rgb.r / 4.0 + rgb.g / 2.0 - rgb.b / 4.0;
    return float3(y, co, cg);
}

float3 yCoCgToRgb(float3 ycocg) {
    let r = ycocg.x + ycocg.y - ycocg.z;
    let g = ycocg.x + ycocg.z;
    let b = ycocg.x - ycocg.y - ycocg.z;
    return saturate(float3(r, g, b));
}

float3 clipTowardsAabbCenter(float3 historyColor, float3 aabbMin, float3 aabbMax) {
    let pClip = 0.5 * (aabbMax + aabbMin);
    let eClip = 0.5 * (aabbMax - aabbMin) + 0.00000001;
    let vClip = historyColor - pClip;
    let maUnit = max3(abs(vClip / eClip));
    if (maUnit > 1.0) {
        return pClip + vClip / maUnit;
    }
    return historyColor;
}

float3 sampleViewTarget(float2 uv) {
    return rgbToYCoCg(tonemap(view_target.Sample(nearest, uv).rgb));
}

[shader("fragment")]
Output taa(float2 uv: TEXCOORD0) {
    uint2 dim;
    view_target.GetDimensions(dim.x, dim.y);
    let textureSize = float2(dim);
    let texelSize = 1.0 / textureSize;
    let originalColor = view_target.Sample(nearest, uv);
    var currentColor = tonemap(originalColor.rgb);

    // the motion vector of the nearest depth of 5, against ghosting at edges (reversed z: nearest is largest)
    let offset = texelSize * 2.0;
    let dUvTl = uv + float2(-offset.x, offset.y);
    let dUvTr = uv + float2(offset.x, offset.y);
    let dUvBl = uv + float2(-offset.x, -offset.y);
    let dUvBr = uv + float2(offset.x, -offset.y);
    var closestUv = uv;
    let dTl = depth.Sample(nearest, dUvTl).r;
    let dTr = depth.Sample(nearest, dUvTr).r;
    var closestDepth = depth.Sample(nearest, uv).r;
    let dBl = depth.Sample(nearest, dUvBl).r;
    let dBr = depth.Sample(nearest, dUvBr).r;
    if (dTl > closestDepth) {
        closestUv = dUvTl;
        closestDepth = dTl;
    }
    if (dTr > closestDepth) {
        closestUv = dUvTr;
        closestDepth = dTr;
    }
    if (dBl > closestDepth) {
        closestUv = dUvBl;
        closestDepth = dBl;
    }
    if (dBr > closestDepth) {
        closestUv = dUvBr;
    }
    let closestMotionVector = motion_vectors.Sample(nearest, closestUv).rg;
    let historyUv = uv - closestMotionVector;

    // the history by a 5-tap Catmull-Rom filter of bilinear samples
    let samplePosition = historyUv * textureSize;
    let texelCenter = floor(samplePosition - 0.5) + 0.5;
    let f = samplePosition - texelCenter;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (texelCenter - 1.0) * texelSize;
    let t3 = (texelCenter + 2.0) * texelSize;
    let t12 = (texelCenter + w2 / w12) * texelSize;
    var historyColor = history.Sample(linear, float2(t12.x, t0.y)).rgb * w12.x * w0.y;
    historyColor += history.Sample(linear, float2(t0.x, t12.y)).rgb * w0.x * w12.y;
    historyColor += history.Sample(linear, float2(t12.x, t12.y)).rgb * w12.x * w12.y;
    historyColor += history.Sample(linear, float2(t3.x, t12.y)).rgb * w3.x * w12.y;
    historyColor += history.Sample(linear, float2(t12.x, t3.y)).rgb * w12.x * w3.y;

    // the variance box of the 3 x 3 neighbourhood in YCoCg
    let sTl = sampleViewTarget(uv + float2(-texelSize.x, texelSize.y));
    let sTm = sampleViewTarget(uv + float2(0.0, texelSize.y));
    let sTr = sampleViewTarget(uv + float2(texelSize.x, texelSize.y));
    let sMl = sampleViewTarget(uv + float2(-texelSize.x, 0.0));
    let sMm = rgbToYCoCg(currentColor);
    let sMr = sampleViewTarget(uv + float2(texelSize.x, 0.0));
    let sBl = sampleViewTarget(uv + float2(-texelSize.x, -texelSize.y));
    let sBm = sampleViewTarget(uv + float2(0.0, -texelSize.y));
    let sBr = sampleViewTarget(uv + float2(texelSize.x, -texelSize.y));
    let moment1 = sTl + sTm + sTr + sMl + sMm + sMr + sBl + sBm + sBr;
    let moment2 = sTl * sTl + sTm * sTm + sTr * sTr + sMl * sMl + sMm * sMm + sMr * sMr + sBl * sBl + sBm * sBm + sBr * sBr;
    let mean = moment1 / 9.0;
    let variance = moment2 / 9.0 - mean * mean;
    let stdDeviation = sqrt(max(variance, 0.0));
    historyColor = yCoCgToRgb(clipTowardsAabbCenter(rgbToYCoCg(historyColor), mean - stdDeviation, mean + stdDeviation));

    // more confidence while the pixel stays still
    var historyConfidence = history.Sample(nearest, uv).a;
    let pixelMotionVector = abs(closestMotionVector) * textureSize;
    if (pixelMotionVector.x < 0.01 && pixelMotionVector.y < 0.01) {
        historyConfidence += 10.0;
    } else {
        historyConfidence = 1.0;
    }
    var currentColorFactor = clamp(1.0 / historyConfidence, MIN_HISTORY_BLEND_RATE, DEFAULT_HISTORY_BLEND_RATE);
    // none for a history from outside the screen
    if (any(historyUv != saturate(historyUv))) {
        currentColorFactor = 1.0;
        historyConfidence = 1.0;
    }
    currentColor = lerp(historyColor, currentColor, currentColorFactor);
    return { float4(reverseTonemap(currentColor), originalColor.a), float4(currentColor, historyConfidence) };
}
