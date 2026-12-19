// N-body gravity (Sascha Willems, Vulkan examples, computenbody/particle_calculate.comp; MIT): each workgroup of 256
// loads a tile of positions into shared memory and every invocation sums the pull of the tile on its particle.
// Like the original, it steps by the size of the shared array (512) but reads one tile of 256 of each step.
struct Particle {
    float4 pos;
    float4 vel;
};

struct Params {
    float deltaT;
    int particleCount;
    float gravity;
    float power;
    float soften;
};

RWStructuredBuffer<Particle> particles;
ConstantBuffer<Params> p;

static const int SHARED_DATA_SIZE = 512;
static const int GROUP = 256;
groupshared float4 sharedData[SHARED_DATA_SIZE];

[shader("compute")]
[numthreads(GROUP, 1, 1)]
void nbody(uint3 gid: SV_DispatchThreadID, uint3 lid: SV_GroupThreadID) {
    let index = int(gid.x);
    let l = int(lid.x);
    if (index >= p.particleCount) {
        return;
    }
    let position = particles[index].pos;
    var acceleration = float3(0.0);
    for (int i = 0; i < p.particleCount; i += SHARED_DATA_SIZE) {
        sharedData[l] = i + l < p.particleCount ? particles[i + l].pos : float4(0.0);
        GroupMemoryBarrierWithGroupSync();
        for (int j = 0; j < GROUP; j++) {
            let other = sharedData[j];
            let len = other.xyz - position.xyz;
            acceleration += p.gravity * len * other.w / pow(dot(len, len) + p.soften, p.power);
        }
        GroupMemoryBarrierWithGroupSync();
    }
    var vel = particles[index].vel;
    vel.xyz += p.deltaT * acceleration;
    // the position in the color gradient
    vel.w += 0.1 * p.deltaT;
    if (vel.w > 1.0) {
        vel.w -= 1.0;
    }
    particles[index].vel = vel;
}
