// vector workloads with glam (f32 types Vec3, Mat4, Quat); see vec.fdg. Sums at the end are f64.
use glam::{Mat4, Quat, Vec3};

fn particles(n: usize, steps: usize) {
    let mut pos: Vec<Vec3> = (0..n).map(|i| { let f = i as f32; Vec3::new(f * 0.001, 1.0 + f * 0.0001, -f * 0.002) }).collect();
    let mut vel: Vec<Vec3> = (0..n).map(|i| Vec3::new(1.0, i as f32 * 0.0003, 0.5)).collect();
    let g = Vec3::new(0.0, -9.81, 0.0);
    let dt: f32 = 0.001;
    for _ in 0..steps {
        for i in 0..n {
            let mut v = vel[i] + g * dt;
            v = v - v.normalize_or_zero() * (0.01 * dt * v.dot(v));
            let mut p = pos[i] + v * dt;
            if p.y < 0.0 {
                p = Vec3::new(p.x, -p.y, p.z);
                v = Vec3::new(v.x, -v.y * 0.9, v.z);
            }
            vel[i] = v;
            pos[i] = p;
        }
    }
    let (mut sx, mut sy, mut sz) = (0.0f64, 0.0f64, 0.0f64);
    for p in &pos {
        sx += p.x as f64;
        sy += p.y as f64;
        sz += p.z as f64;
    }
    println!("{} {} {}", (sx * 1000.0) as i64, (sy * 1000.0) as i64, (sz * 1000.0) as i64);
}

fn transform(n: usize, frames: usize) {
    let pts: Vec<Vec3> = (0..n).map(|i| Vec3::new(i as f32 * 0.0001 - 5.0, (i % 100) as f32 * 0.1 - 5.0, (i % 37) as f32 * 0.2 - 3.0)).collect();
    let axis = Vec3::new(0.3, 1.0, 0.2).normalize();
    let proj = Mat4::perspective_rh_gl(1.0, 16.0 / 9.0, 0.1, 100.0);
    let mut acc = 0.0f64;
    for fr in 0..frames {
        let t = fr as f32 * 0.01;
        let model = Mat4::from_translation(Vec3::new(0.0, 0.0, -10.0 - t)) * Mat4::from_quat(Quat::from_axis_angle(axis, t));
        let view = Mat4::look_at_rh(Vec3::new(t, 2.0, 5.0), Vec3::new(0.0, 0.0, -10.0), Vec3::Y);
        let mvp = proj * (view * model);
        for p in &pts {
            let r = mvp.project_point3(*p);
            acc += (r.x + r.y + r.z) as f64;
        }
    }
    println!("{}", (acc * 1000.0) as i64);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (n, m) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    if a[1] == "particles" { particles(n, m) } else { transform(n, m) }
}
