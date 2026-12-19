// Particles: one step of motion under gravity, with a bounce on the ground.
struct Particle {
    float3 pos;
    float life;
    float3 vel;
    float pad;
};

struct Sim {
    float dt;
    float gravity;
    int n;
};
ConstantBuffer<Sim> sim;
RWStructuredBuffer<Particle> ps;

[shader("compute")]
[numthreads(64, 1, 1)]
void update(uint3 id: SV_DispatchThreadID) {
    let i = int(id.x);
    if (i >= sim.n) {
        return;
    }
    var p = ps[i];
    p.vel.y -= sim.gravity * sim.dt;
    p.pos += p.vel * sim.dt;
    if (p.pos.y < 0.0) {
        p.pos.y = -p.pos.y;
        p.vel.y = -p.vel.y * 0.8;
    }
    p.life -= sim.dt;
    ps[i] = p;
}
