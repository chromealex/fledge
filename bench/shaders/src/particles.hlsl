// Particles: one step of motion under gravity, with a bounce on the ground.
struct Particle {
    float3 pos;
    float life;
    float3 vel;
    float pad;
};

cbuffer Sim : register(b0) {
    float dt;
    float gravity;
    int n;
};
RWStructuredBuffer<Particle> ps : register(u1);

[numthreads(64, 1, 1)]
void update(uint3 id : SV_DispatchThreadID) {
    int i = int(id.x);
    if (i >= n) {
        return;
    }
    Particle p = ps[i];
    p.vel.y -= gravity * dt;
    p.pos += p.vel * dt;
    if (p.pos.y < 0.0) {
        p.pos.y = -p.pos.y;
        p.vel.y = -p.vel.y * 0.8;
    }
    p.life -= dt;
    ps[i] = p;
}
