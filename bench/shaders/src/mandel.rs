// Mandelbrot set: the number of iterations for each pixel.
#![no_std]
use spirv_std::glam::{UVec3, Vec2};
use spirv_std::spirv;

#[repr(C)]
pub struct Params {
    width: i32,
    height: i32,
    iters: i32,
}

#[spirv(compute(threads(8, 8)))]
pub fn mandel(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] params: &Params,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] output: &mut [f32],
) {
    let (x, y) = (id.x as i32, id.y as i32);
    if x >= params.width || y >= params.height {
        return;
    }
    let c = Vec2::new(x as f32 / params.width as f32 * 3.0 - 2.0, y as f32 / params.height as f32 * 2.4 - 1.2);
    let mut z = Vec2::ZERO;
    let mut n = 0;
    while n < params.iters && z.dot(z) < 4.0 {
        z = Vec2::new(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        n += 1;
    }
    output[(y * params.width + x) as usize] = n as f32;
}
