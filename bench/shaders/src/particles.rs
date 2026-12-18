// Particles: one step of motion under gravity, with a bounce on the ground.
#![no_std]
use spirv_std::glam::{UVec3, Vec3};
use spirv_std::spirv;

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Particle {
    pos: Vec3,
    life: f32,
    vel: Vec3,
    pad: f32,
}

#[repr(C)]
pub struct Sim {
    dt: f32,
    gravity: f32,
    n: i32,
}

#[spirv(compute(threads(64)))]
pub fn update(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] sim: &Sim,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] ps: &mut [Particle],
) {
    let i = id.x as i32;
    if i >= sim.n {
        return;
    }
    let p = &mut ps[i as usize];
    p.vel.y -= sim.gravity * sim.dt;
    p.pos += p.vel * sim.dt;
    if p.pos.y < 0.0 {
        p.pos.y = -p.pos.y;
        p.vel.y = -p.vel.y * 0.8;
    }
    p.life -= sim.dt;
}
