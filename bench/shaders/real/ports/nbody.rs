// N-body gravity (Sascha Willems, Vulkan examples, computenbody/particle_calculate.comp; MIT): each workgroup of 256
// loads a tile of positions into shared memory and every invocation sums the pull of the tile on its particle.
// Like the original, it steps by the size of the shared array (512) but reads one tile of 256 of each step.
#![no_std]
use spirv_std::arch::workgroup_memory_barrier_with_group_sync;
use spirv_std::glam::{UVec3, Vec3, Vec4, Vec4Swizzles};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::spirv;

#[repr(C)]
pub struct Particle {
    pos: Vec4,
    vel: Vec4,
}

#[repr(C)]
pub struct Params {
    delta_t: f32,
    particle_count: i32,
    gravity: f32,
    power: f32,
    soften: f32,
}

const SHARED_DATA_SIZE: usize = 512;
const GROUP: usize = 256;

#[spirv(compute(threads(256)))]
pub fn nbody(
    #[spirv(global_invocation_id)] gid: UVec3,
    #[spirv(local_invocation_id)] lid: UVec3,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 0)] particles: &mut [Particle],
    #[spirv(uniform, descriptor_set = 0, binding = 1)] p: &Params,
    #[spirv(workgroup)] shared: &mut [Vec4; SHARED_DATA_SIZE],
) {
    let index = gid.x as usize;
    let l = lid.x as usize;
    let count = p.particle_count as usize;
    if index >= count {
        return;
    }
    let position = particles[index].pos;
    let mut acceleration = Vec3::ZERO;
    let mut i = 0;
    while i < count {
        shared[l] = if i + l < count { particles[i + l].pos } else { Vec4::ZERO };
        unsafe { workgroup_memory_barrier_with_group_sync() };
        for j in 0..GROUP {
            let other = shared[j];
            let len = other.xyz() - position.xyz();
            acceleration += p.gravity * len * other.w / (len.dot(len) + p.soften).powf(p.power);
        }
        unsafe { workgroup_memory_barrier_with_group_sync() };
        i += SHARED_DATA_SIZE;
    }
    let vel = &mut particles[index].vel;
    *vel = (vel.xyz() + p.delta_t * acceleration).extend(vel.w + 0.1 * p.delta_t);
    // the position in the color gradient
    if vel.w > 1.0 {
        vel.w -= 1.0;
    }
}
