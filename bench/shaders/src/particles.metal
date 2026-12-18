#include <metal_stdlib>
using namespace metal;

// Particles: one step of motion under gravity, with a bounce on the ground.
struct Particle {
    packed_float3 pos;
    float life;
    packed_float3 vel;
    float pad;
};

struct Sim {
    float dt;
    float gravity;
    int n;
};

// workgroup size 64 1 1
kernel void update(uint3 id [[thread_position_in_grid]], constant Sim& s [[buffer(0)]],
                   device Particle* ps [[buffer(1)]]) {
    int i = int(id.x);
    if (i >= s.n) {
        return;
    }
    float3 pos = ps[i].pos, vel = ps[i].vel;
    vel.y -= s.gravity * s.dt;
    pos += vel * s.dt;
    if (pos.y < 0.0f) {
        pos.y = -pos.y;
        vel.y = -vel.y * 0.8f;
    }
    ps[i].pos = pos;
    ps[i].vel = vel;
    ps[i].life -= s.dt;
}
