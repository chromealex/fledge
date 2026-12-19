// Cloth (Sascha Willems, Vulkan examples, computecloth/cloth.comp; MIT): a grid of particles joined by springs to
// their 8 neighbours, gravity and damping, one Verlet-like step, a sphere to collide with, and the normals.
#![no_std]
use spirv_std::glam::{IVec2, UVec3, Vec3, Vec4, Vec4Swizzles};
use spirv_std::spirv;

#[repr(C)]
pub struct Particle {
    pos: Vec4,
    vel: Vec4,
    uv: Vec4,
    normal: Vec4,
}

#[repr(C)]
pub struct Params {
    delta_t: f32,
    particle_mass: f32,
    spring_stiffness: f32,
    damping: f32,
    rest_dist_h: f32,
    rest_dist_v: f32,
    rest_dist_d: f32,
    sphere_radius: f32,
    sphere_pos: Vec4,
    gravity: Vec4,
    particle_count: IVec2,
}

// the push constant of the sample
#[repr(C)]
pub struct Push {
    calculate_normals: u32,
}

fn spring_force(p: &Params, p0: Vec3, p1: Vec3, rest_dist: f32) -> Vec3 {
    let dist = p0 - p1;
    dist.normalize() * p.spring_stiffness * (dist.length() - rest_dist)
}

// the normal of a corner of the 4 triangles around pos
fn corner(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    a.cross(b) + b.cross(c)
}

#[spirv(compute(threads(10, 10)))]
pub fn cloth(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 0)] particle_in: &[Particle],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] particle_out: &mut [Particle],
    #[spirv(uniform, descriptor_set = 0, binding = 2)] p: &Params,
    #[spirv(uniform, descriptor_set = 0, binding = 3)] push: &Push,
) {
    let (w, h) = (p.particle_count.x, p.particle_count.y);
    let (x, y) = (id.x as i32, id.y as i32);
    let index = y * w + x;
    if index > w * h {
        return;
    }
    let at = |i: i32| particle_in[i as usize].pos.xyz();
    let pos = at(index);
    let vel = particle_in[index as usize].vel.xyz();
    // gravity, then the springs to the neighbours
    let mut force = p.gravity.xyz() * p.particle_mass;
    if x > 0 {
        force += spring_force(p, at(index - 1), pos, p.rest_dist_h);
    }
    if x < w - 1 {
        force += spring_force(p, at(index + 1), pos, p.rest_dist_h);
    }
    if y < h - 1 {
        force += spring_force(p, at(index + w), pos, p.rest_dist_v);
    }
    if y > 0 {
        force += spring_force(p, at(index - w), pos, p.rest_dist_v);
    }
    if x > 0 && y < h - 1 {
        force += spring_force(p, at(index + w - 1), pos, p.rest_dist_d);
    }
    if x > 0 && y > 0 {
        force += spring_force(p, at(index - w - 1), pos, p.rest_dist_d);
    }
    if x < w - 1 && y < h - 1 {
        force += spring_force(p, at(index + w + 1), pos, p.rest_dist_d);
    }
    if x < w - 1 && y > 0 {
        force += spring_force(p, at(index - w + 1), pos, p.rest_dist_d);
    }
    force += -p.damping * vel;
    // integrate
    let f = force * (1.0 / p.particle_mass);
    let mut new_pos = pos + vel * p.delta_t + 0.5 * f * p.delta_t * p.delta_t;
    let mut new_vel = vel + f * p.delta_t;
    // out of the sphere, and still
    let sphere_dist = new_pos - p.sphere_pos.xyz();
    if sphere_dist.length() < p.sphere_radius + 0.01 {
        new_pos = p.sphere_pos.xyz() + sphere_dist.normalize() * (p.sphere_radius + 0.01);
        new_vel = Vec3::ZERO;
    }
    let out = &mut particle_out[index as usize];
    out.pos = new_pos.extend(1.0);
    out.vel = new_vel.extend(0.0);
    if push.calculate_normals == 1 {
        let mut normal = Vec3::ZERO;
        if y > 0 {
            if x > 0 {
                normal += corner(at(index - 1) - pos, at(index - w - 1) - pos, at(index - w) - pos);
            }
            if x < w - 1 {
                normal += corner(at(index - w) - pos, at(index - w + 1) - pos, at(index + 1) - pos);
            }
        }
        if y < h - 1 {
            if x > 0 {
                normal += corner(at(index + w) - pos, at(index + w - 1) - pos, at(index - 1) - pos);
            }
            if x < w - 1 {
                normal += corner(at(index + 1) - pos, at(index + w + 1) - pos, at(index + w) - pos);
            }
        }
        out.normal = normal.normalize().extend(0.0);
    }
}
