#version 450
// Sascha Willems, Vulkan examples, shaders/glsl/shadowmapping/scene.frag (MIT), with PCF on (enablePCF = 1).
// Adapted to a full-screen pass: the inputs that scene.vert computes per vertex come from a G-buffer here
// (world position, normal, color), computed the way scene.vert does. textureProj and filterPCF are unchanged.

layout (binding = 1) uniform sampler2D shadowMap;
layout (binding = 2) uniform sampler2D samplerPosition;
layout (binding = 3) uniform sampler2D samplerNormal;
layout (binding = 4) uniform sampler2D samplerAlbedo;

layout (binding = 0) uniform UBO
{
	mat4 lightSpace;
	vec4 lightPos;
	vec4 viewPos;
} ubo;

layout (location = 0) in vec2 inUV;

layout (location = 0) out vec4 outFragColor;

#define ambient 0.1

const mat4 biasMat = mat4(
	0.5, 0.0, 0.0, 0.0,
	0.0, 0.5, 0.0, 0.0,
	0.0, 0.0, 1.0, 0.0,
	0.5, 0.5, 0.0, 1.0 );

float textureProj(vec4 shadowCoord, vec2 off)
{
	float shadow = 1.0;
	if ( shadowCoord.z > -1.0 && shadowCoord.z < 1.0 )
	{
		float dist = texture( shadowMap, shadowCoord.st + off ).r;
		if ( shadowCoord.w > 0.0 && dist < shadowCoord.z )
		{
			shadow = ambient;
		}
	}
	return shadow;
}

float filterPCF(vec4 sc)
{
	ivec2 texDim = textureSize(shadowMap, 0);
	float scale = 1.5;
	float dx = scale * 1.0 / float(texDim.x);
	float dy = scale * 1.0 / float(texDim.y);

	float shadowFactor = 0.0;
	int count = 0;
	int range = 1;

	for (int x = -range; x <= range; x++)
	{
		for (int y = -range; y <= range; y++)
		{
			shadowFactor += textureProj(sc, vec2(dx*x, dy*y));
			count++;
		}

	}
	return shadowFactor / count;
}

void main()
{
	// what scene.vert gives
	vec3 pos = texture(samplerPosition, inUV).xyz;
	vec3 inNormal = texture(samplerNormal, inUV).xyz;
	vec3 inColor = texture(samplerAlbedo, inUV).rgb;
	vec3 inLightVec = normalize(ubo.lightPos.xyz - pos);
	vec3 inViewVec = ubo.viewPos.xyz - pos;
	vec4 inShadowCoord = (biasMat * ubo.lightSpace) * vec4(pos, 1.0);

	float shadow = filterPCF(inShadowCoord / inShadowCoord.w);

	vec3 N = normalize(inNormal);
	vec3 L = normalize(inLightVec);
	vec3 V = normalize(inViewVec);
	vec3 R = normalize(-reflect(L, N));
	vec3 diffuse = max(dot(N, L), ambient) * inColor;

	outFragColor = vec4(diffuse * shadow, 1.0);
}
