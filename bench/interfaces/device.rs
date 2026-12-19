// A slice of the AIVERSE RHI (engine/gfx/Gfx.h): an interface with defaults, two backends, a caller.
use std::collections::BTreeMap;

struct Buffer {
    id: i32,
    size: i32,
}

trait Device {
    fn name(&self) -> String;
    fn create_buffer(&mut self, size: i32) -> Buffer;
    fn destroy_buffer(&mut self, b: Buffer);
    fn max_texture_slots(&self) -> i32 {
        16
    }
    fn supports_texture_views(&self) -> bool {
        false
    }
    fn live_bytes(&self) -> i32;
}

struct CpuDevice {
    next: i32,
    live: BTreeMap<i32, i32>,
}

struct NullDevice {
    made: i32,
}

impl Device for CpuDevice {
    fn name(&self) -> String {
        "cpu".to_string()
    }
    fn create_buffer(&mut self, size: i32) -> Buffer {
        self.next += 1;
        self.live.insert(self.next, size);
        Buffer { id: self.next, size }
    }
    fn destroy_buffer(&mut self, b: Buffer) {
        self.live.remove(&b.id);
    }
    fn supports_texture_views(&self) -> bool {
        true
    }
    fn live_bytes(&self) -> i32 {
        self.live.values().sum()
    }
}

impl Device for NullDevice {
    fn name(&self) -> String {
        "null".to_string()
    }
    fn create_buffer(&mut self, _size: i32) -> Buffer {
        self.made += 1;
        Buffer { id: 0, size: 0 }
    }
    fn destroy_buffer(&mut self, _b: Buffer) {}
    fn max_texture_slots(&self) -> i32 {
        0
    }
    fn live_bytes(&self) -> i32 {
        0
    }
}

fn upload(dev: &mut dyn Device, sizes: &[i32]) -> i32 {
    let mut made = Vec::new();
    for &s in sizes {
        made.push(dev.create_buffer(s));
    }
    let bytes = dev.live_bytes();
    dev.destroy_buffer(made.remove(0));
    bytes
}

fn main() {
    let mut devs: Vec<Box<dyn Device>> = vec![Box::new(CpuDevice { next: 0, live: BTreeMap::new() }), Box::new(NullDevice { made: 0 })];
    for d in devs.iter_mut() {
        let up = upload(d.as_mut(), &[16, 32, 64]);
        println!("{}: {} bytes, {} left, {} slots, views {}", d.name(), up, d.live_bytes(), d.max_texture_slots(), d.supports_texture_views());
    }
}
