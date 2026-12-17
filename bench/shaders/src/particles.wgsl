// Particles: one step of motion under gravity, with a bounce on the ground.
struct Particle {
    pos: vec3<f32>,
    life: f32,
    vel: vec3<f32>,
    pad: f32,
}

struct Sim {
    dt: f32,
    gravity: f32,
    n: i32,
}

@group(0) @binding(0) var<uniform> s: Sim;
@group(0) @binding(1) var<storage, read_write> ps: array<Particle>;

@compute @workgroup_size(64)
fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = i32(id.x);
    if (i >= s.n) {
        return;
    }
    var p = ps[i];
    p.vel.y -= s.gravity * s.dt;
    p.pos += p.vel * s.dt;
    if (p.pos.y < 0.0) {
        p.pos.y = -p.pos.y;
        p.vel.y = -p.vel.y * 0.8;
    }
    p.life -= s.dt;
    ps[i] = p;
}
