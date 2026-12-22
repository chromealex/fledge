//! A struct that C returns by value (`extern fn f() -> S`, spec/interop.md): where C puts its fields, and the
//! registers or memory each target returns it in. The C backend leaves this to the C compiler; Cranelift and the
//! interpreter follow it.
use crate::ast::{Prog, Ty};

/// The numbers of a struct as C places them: each with its offset, in the order written, nested structs flattened.
#[derive(Clone, Debug, PartialEq)]
pub struct CStruct {
    pub leaves: Vec<(Ty, i64)>,
    pub size: i64,
    pub align: i64,
}

/// The size and alignment that C gives a field of type `t`.
fn scalar(t: &Ty) -> i64 {
    match t {
        Ty::Bool | Ty::I8 | Ty::U8 => 1,
        Ty::I16 | Ty::U16 => 2,
        Ty::Int | Ty::U32 | Ty::F32 => 4,
        _ => 8, // long, u64, f64, ptr (64-bit targets)
    }
}

/// Struct `s` as C lays it out.
pub fn layout(p: &Prog, s: usize) -> CStruct {
    let mut leaves = vec![];
    let (size, align) = place(p, s, 0, &mut leaves);
    CStruct { leaves, size, align }
}

/// Places the fields of struct `s` at `base`; its size and alignment.
fn place(p: &Prog, s: usize, base: i64, leaves: &mut Vec<(Ty, i64)>) -> (i64, i64) {
    let (mut at, mut align) = (0i64, 1i64);
    for t in &p.structs[s].tys {
        match t {
            Ty::Struct(j) => {
                let mut inner = vec![];
                let (size, a) = place(p, *j, 0, &mut inner);
                at = (at + a - 1) / a * a;
                leaves.extend(inner.into_iter().map(|(t, o)| (t, base + at + o)));
                at += size;
                align = align.max(a);
            }
            t => {
                let n = scalar(t);
                at = (at + n - 1) / n * n;
                leaves.push((t.clone(), base + at));
                at += n;
                align = align.max(n);
            }
        }
    }
    ((at + align - 1) / align * align, align)
}

/// How a target returns a struct.
#[derive(Clone, Debug, PartialEq)]
pub enum Ret {
    /// in registers, a 64-bit word each, in the order of the struct's bytes: `true` a floating-point register
    /// (x86-64 SSE: xmm0, xmm1), `false` an integer register (x0, x1; rax, rdx)
    Words(Vec<bool>),
    /// a homogeneous floating-point aggregate of arm64: `n` values of type `t` (f32 or f64) in v0..v3
    Hfa(Ty, usize),
    /// in memory that the caller gives as a hidden argument (x8 on arm64, the first argument on x86-64)
    Mem,
}

/// The targets that machine code (Cranelift, the interpreter's calls) knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Abi {
    Arm64,
    SysV64,
    Win64,
}

impl Abi {
    /// The target this program runs on.
    pub fn host() -> Option<Abi> {
        if cfg!(target_arch = "aarch64") {
            Some(Abi::Arm64)
        } else if cfg!(all(target_arch = "x86_64", windows)) {
            Some(Abi::Win64)
        } else if cfg!(target_arch = "x86_64") {
            Some(Abi::SysV64)
        } else {
            None
        }
    }
}

/// How `abi` returns struct `c`.
pub fn class(c: &CStruct, abi: Abi) -> Ret {
    let floats = |t: &Ty| matches!(t, Ty::Float | Ty::F32);
    match abi {
        Abi::Arm64 => {
            let first = &c.leaves[0].0;
            if c.leaves.len() <= 4 && floats(first) && c.leaves.iter().all(|l| l.0 == *first) {
                Ret::Hfa(first.clone(), c.leaves.len())
            } else if c.size <= 16 {
                Ret::Words(vec![false; ((c.size + 7) / 8) as usize])
            } else {
                Ret::Mem
            }
        }
        Abi::SysV64 if c.size <= 16 => {
            // each eightbyte is SSE when all its fields are floating-point, else INTEGER
            let n = ((c.size + 7) / 8) as usize;
            Ret::Words((0..n).map(|w| c.leaves.iter().filter(|l| l.1 / 8 == w as i64).all(|l| floats(&l.0))).collect())
        }
        Abi::Win64 if matches!(c.size, 1 | 2 | 4 | 8) => Ret::Words(vec![false]),
        _ => Ret::Mem,
    }
}

/// Bits of leaf `t` at byte `off` of a word: its value as Fledge keeps it in a 64-bit register (sign- or
/// zero-extended integers, bool 0 or 1, f64 bits; f32 as its own 32 bits).
pub fn extract(t: &Ty, word: u64, off: i64) -> u64 {
    let n = scalar(t);
    let b = (off % 8) * 8;
    let raw = if n == 8 { word } else { (word >> b) & ((1u64 << (n * 8)) - 1) };
    match t {
        Ty::I8 => raw as u8 as i8 as i64 as u64,
        Ty::I16 => raw as u16 as i16 as i64 as u64,
        Ty::Int => raw as u32 as i32 as i64 as u64,
        Ty::Bool => (raw != 0) as u64,
        _ => raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(leaves: &[(Ty, i64)], size: i64) -> CStruct {
        CStruct { leaves: leaves.to_vec(), size, align: 8 }
    }
    #[test]
    fn classes() {
        let range = c(&[(Ty::U64, 0), (Ty::U64, 8)], 16);
        let size = c(&[(Ty::Float, 0), (Ty::Float, 8)], 16);
        let rect = c(&[(Ty::Float, 0), (Ty::Float, 8), (Ty::Float, 16), (Ty::Float, 24)], 32);
        let mixed = c(&[(Ty::Float, 0), (Ty::Int, 8)], 16);
        let two_f32 = c(&[(Ty::F32, 0), (Ty::F32, 4)], 8);
        assert_eq!(class(&range, Abi::Arm64), Ret::Words(vec![false, false]));
        assert_eq!(class(&size, Abi::Arm64), Ret::Hfa(Ty::Float, 2));
        assert_eq!(class(&rect, Abi::Arm64), Ret::Hfa(Ty::Float, 4));
        assert_eq!(class(&mixed, Abi::Arm64), Ret::Words(vec![false, false]));
        assert_eq!(class(&range, Abi::SysV64), Ret::Words(vec![false, false]));
        assert_eq!(class(&size, Abi::SysV64), Ret::Words(vec![true, true]));
        assert_eq!(class(&rect, Abi::SysV64), Ret::Mem);
        assert_eq!(class(&mixed, Abi::SysV64), Ret::Words(vec![true, false]));
        assert_eq!(class(&two_f32, Abi::SysV64), Ret::Words(vec![true]));
        assert_eq!(class(&two_f32, Abi::Win64), Ret::Words(vec![false]));
        assert_eq!(class(&range, Abi::Win64), Ret::Mem);
    }
    #[test]
    fn extracts() {
        assert_eq!(extract(&Ty::Int, 0xffff_ffff_0000_0005, 0), 5);
        assert_eq!(extract(&Ty::Int, 0xffff_fffe_0000_0005, 4), (-2i64) as u64);
        assert_eq!(extract(&Ty::U16, 0x0000_0000_00ab_cdef, 2), 0xab);
        assert_eq!(extract(&Ty::Bool, 0x0200, 9), 1);
    }
}
