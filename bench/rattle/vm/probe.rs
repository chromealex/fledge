// Does this machine run the x86-64 that Rattle's compiler writes? It targets x86-64-v3, ends a panic with ud2
// (SIGILL) and a stack overflow with int3 (SIGTRAP). `probe` checks each instruction set by its result; `probe ill`
// and `probe trap` die by those signals.
use std::arch::asm;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("ill") => unsafe { asm!("ud2", options(noreturn)) },
        Some("trap") => unsafe { asm!("int3") },
        _ => {}
    }
    let mut bad = 0;
    let mut check = |name: &str, seen: bool, ok: bool| {
        println!("{name:6} cpuid {} result {}", if seen { "yes" } else { "no " }, if ok { "right" } else { "WRONG" });
        bad += !ok as i32;
    };
    unsafe {
        let (a, b) = ([1u32, 2, 3, 4, 5, 6, 7, u32::MAX], [10u32, 20, 30, 40, 50, 60, 70, 1]);
        let mut c = [0u32; 8];
        asm!("vmovdqu ymm0, [{a}]", "vpaddd ymm0, ymm0, [{b}]", "vmovdqu [{c}], ymm0", a = in(reg) &a, b = in(reg) &b, c = in(reg) &mut c, out("xmm0") _);
        check("avx2", is_x86_feature_detected!("avx2"), c == [11, 22, 33, 44, 55, 66, 77, 0]);

        let (f, mut g) = ([1.5f64, -2.0, 0.5, 8.0], [0f64; 4]);
        asm!("vmovupd ymm0, [{a}]", "vmulpd ymm0, ymm0, ymm0", "vmovupd [{c}], ymm0", a = in(reg) &f, c = in(reg) &mut g, out("xmm0") _);
        check("avx", is_x86_feature_detected!("avx"), g == [2.25, 4.0, 0.25, 64.0]);

        let (x, y, mut z) = (3.0f64, 4.0f64, 0.5f64);
        asm!("vfmadd231sd {z}, {x}, {y}", x = in(xmm_reg) x, y = in(xmm_reg) y, z = inout(xmm_reg) z);
        check("fma", is_x86_feature_detected!("fma"), z == 12.5);

        let mut h: [f32; 4] = [1.0, -2.5, 0.25, 100.0];
        asm!("vmovups {x}, [{h}]", "vcvtps2ph {x}, {x}, 0", "vcvtph2ps {x}, {x}", "vmovups [{h}], {x}", h = in(reg) &mut h, x = out(xmm_reg) _);
        check("f16c", is_x86_feature_detected!("f16c"), h == [1.0, -2.5, 0.25, 100.0]);

        let r: u64;
        asm!("andn {r}, {a}, {b}", r = out(reg) r, a = in(reg) 0xf0u64, b = in(reg) 0xffu64);
        check("bmi1", is_x86_feature_detected!("bmi1"), r == 0x0f);
        let r: u64;
        asm!("pext {r}, {a}, {b}", r = out(reg) r, a = in(reg) 0xabcdu64, b = in(reg) 0xf0f0u64);
        check("bmi2", is_x86_feature_detected!("bmi2"), r == 0xac);
        let r: u64;
        asm!("lzcnt {r}, {a}", r = out(reg) r, a = in(reg) 1u64);
        check("lzcnt", is_x86_feature_detected!("lzcnt"), r == 63);
        let v = 0x0102030405060708u64;
        let r: u64;
        asm!("movbe {r}, [{p}]", r = out(reg) r, p = in(reg) &v);
        check("movbe", is_x86_feature_detected!("movbe"), r == v.swap_bytes());
    }
    // many threads that wait for each other, as the compiler's pool does
    let n = std::sync::Mutex::new(0);
    std::thread::scope(|s| {
        for _ in 0..32 {
            s.spawn(|| (0..1000).for_each(|_| *n.lock().unwrap() += 1));
        }
    });
    check("thread", true, n.into_inner().unwrap() == 32000);
    std::process::exit(bad);
}
