// Cloth (Sascha Willems, Vulkan examples, computecloth/cloth.comp; MIT): a grid of particles joined by springs to
// their 8 neighbours, gravity and damping, one Verlet-like step, a sphere to collide with, and the normals.
struct Particle {
    float4 pos;
    float4 vel;
    float4 uv;
    float4 normal;
};

struct Params {
    float deltaT;
    float particleMass;
    float springStiffness;
    float damping;
    float restDistH;
    float restDistV;
    float restDistD;
    float sphereRadius;
    float4 spherePos;
    float4 gravity;
    uint2 particleCount;
};

// the push constant of the sample
struct Push {
    uint calculateNormals;
};

StructuredBuffer<Particle> particle_in;
RWStructuredBuffer<Particle> particle_out;
ConstantBuffer<Params> p;
ConstantBuffer<Push> push;

float3 springForce(float3 p0, float3 p1, float restDist) {
    let dist = p0 - p1;
    return normalize(dist) * p.springStiffness * (length(dist) - restDist);
}

float3 at(uint i) {
    return particle_in[i].pos.xyz;
}

// the normal of a corner of the 4 triangles around pos
float3 corner(float3 a, float3 b, float3 c) {
    return cross(a, b) + cross(b, c);
}

[shader("compute")]
[numthreads(10, 10, 1)]
void cloth(uint3 id: SV_DispatchThreadID) {
    let w = p.particleCount.x;
    let h = p.particleCount.y;
    let x = id.x;
    let y = id.y;
    let index = y * w + x;
    if (index > w * h) {
        return;
    }
    let pos = at(index);
    let vel = particle_in[index].vel.xyz;
    // gravity, then the springs to the neighbours
    var force = p.gravity.xyz * p.particleMass;
    if (x > 0) force += springForce(at(index - 1), pos, p.restDistH);
    if (x < w - 1) force += springForce(at(index + 1), pos, p.restDistH);
    if (y < h - 1) force += springForce(at(index + w), pos, p.restDistV);
    if (y > 0) force += springForce(at(index - w), pos, p.restDistV);
    if (x > 0 && y < h - 1) force += springForce(at(index + w - 1), pos, p.restDistD);
    if (x > 0 && y > 0) force += springForce(at(index - w - 1), pos, p.restDistD);
    if (x < w - 1 && y < h - 1) force += springForce(at(index + w + 1), pos, p.restDistD);
    if (x < w - 1 && y > 0) force += springForce(at(index - w + 1), pos, p.restDistD);
    force += -p.damping * vel;
    // integrate
    let f = force * (1.0 / p.particleMass);
    particle_out[index].pos = float4(pos + vel * p.deltaT + 0.5 * f * p.deltaT * p.deltaT, 1.0);
    particle_out[index].vel = float4(vel + f * p.deltaT, 0.0);
    // out of the sphere, and still
    let sphereDist = particle_out[index].pos.xyz - p.spherePos.xyz;
    if (length(sphereDist) < p.sphereRadius + 0.01) {
        particle_out[index].pos.xyz = p.spherePos.xyz + normalize(sphereDist) * (p.sphereRadius + 0.01);
        particle_out[index].vel = float4(0.0);
    }
    if (push.calculateNormals == 1) {
        var normal = float3(0.0);
        if (y > 0) {
            if (x > 0) normal += corner(at(index - 1) - pos, at(index - w - 1) - pos, at(index - w) - pos);
            if (x < w - 1) normal += corner(at(index - w) - pos, at(index - w + 1) - pos, at(index + 1) - pos);
        }
        if (y < h - 1) {
            if (x > 0) normal += corner(at(index + w) - pos, at(index + w - 1) - pos, at(index - 1) - pos);
            if (x < w - 1) normal += corner(at(index + 1) - pos, at(index + w + 1) - pos, at(index + w) - pos);
        }
        particle_out[index].normal = float4(normalize(normal), 0.0);
    }
}
