// Sum of a big array: each invocation adds every m-th value, from its own index on.
#![no_std]
use spirv_std::glam::UVec3;
use spirv_std::spirv;

#[repr(C)]
pub struct Params {
    n: i32,
    m: i32,
}

#[spirv(compute(threads(64)))]
pub fn reduce(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] params: &Params,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] data: &[f32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] output: &mut [f32],
) {
    let i = id.x as i32;
    if i >= params.m {
        return;
    }
    let mut sum = 0.0;
    let mut j = i;
    while j < params.n {
        sum += data[j as usize];
        j += params.m;
    }
    output[i as usize] = sum;
}
