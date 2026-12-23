//! Bytecode for the interpreter. Each function becomes a list of typed instructions on registers: the
//! variables of the function, then temporaries. Fledge is statically typed, so every instruction knows the
//! types of its operands and no value carries a type at run time. Calls between such functions take no
//! memory but the registers of the callee, right above those of the caller.
//!
//! What is rare or large (texts, maps, most built-ins, complex matches) stays a closure of the tree interpreter in
//! interp.rs, which runs on the same registers: an instruction calls it. A function where a `match` inside an
//! expression may leave (`x?`) is a closure as a whole.
use super::*;
use crate::fast::only_reads;

type R = u16;

/// How data is stored, for loads and stores.
const KI8: u8 = 0;
const KU8: u8 = 1;
const KI16: u8 = 2;
const KU16: u8 = 3;
const KI32: u8 = 4;
const KU32: u8 = 5;
const KF32: u8 = 6;
const KI64: u8 = 7;
const KU64: u8 = 8;
const K128: u8 = 9;
/// a byte of a text, in `for c in text`
const KSTR: u8 = 10;

fn kind(t: &Ty) -> u8 {
    match t {
        Ty::I8 => KI8,
        Ty::U8 | Ty::Bool | Ty::Enum(_, 1) => KU8,
        Ty::I16 => KI16,
        Ty::U16 | Ty::Enum(_, 2) => KU16,
        Ty::Int | Ty::Enum(_, 4) => KI32,
        Ty::U32 => KU32,
        Ty::F32 => KF32,
        Ty::Long => KI64,
        Ty::I128 | Ty::U128 => K128,
        t if t.is_pointer() && cfg!(target_pointer_width = "32") => KU32, // wasm32 (the playground)
        _ => KU64,
    }
}
/// Comparisons, in the order of `Op`'s.
const EQ: u8 = 0;
const NE: u8 = 1;
const LT: u8 = 2;
const LE: u8 = 3;
const GT: u8 = 4;
const GE: u8 = 5;
fn cmp_code(op: Op) -> u8 {
    match op {
        Op::Eq => EQ,
        Op::Ne => NE,
        Op::Lt => LT,
        Op::Le => LE,
        Op::Gt => GT,
        _ => GE,
    }
}
/// not (a op b), for integers
fn negate(c: u8) -> u8 {
    [NE, EQ, GE, GT, LE, LT][c as usize]
}
/// An instruction. Registers come first, the one written first of all; `u32`s are jump targets and indexes.
#[derive(Clone, Copy, Debug)]
enum I {
    Mov(R, R),
    K(R, u32),
    /// the text in this variable may be kept elsewhere: it must not grow in place any more
    Zero(R),
    // int: overflow stops the program
    AddI(R, R, R),
    SubI(R, R, R),
    MulI(R, R, R),
    AddIK(R, R, i32),
    // long, and int where the checker knows that nothing overflows
    AddL(R, R, R),
    SubL(R, R, R),
    MulL(R, R, R),
    AddLK(R, R, i32),
    AddF(R, R, R),
    SubF(R, R, R),
    MulF(R, R, R),
    DivF(R, R, R),
    /// any other operation, by `arith` on type number u16
    Ar(R, R, R, Op, u16),
    /// a op b of integers, bool or enums: 0 or 1
    CmpI(R, R, R, u8),
    CmpIK(R, R, i32, u8),
    CmpF(R, R, R, u8),
    /// any other comparison, by `cmp`
    Cmp(R, R, R, Op, u16),
    Not(R, R),
    NegI(R, R),
    NegF(R, R),
    /// -x of another type
    Neg(R, R, u16),
    J(u32),
    Jz(R, u32),
    Jnz(R, u32),
    /// jump if a op b, integers
    JEq(R, R, u32),
    JNe(R, R, u32),
    JLt(R, R, u32),
    JLe(R, R, u32),
    JGt(R, R, u32),
    JGe(R, R, u32),
    JEqK(R, i32, u32),
    JNeK(R, i32, u32),
    JLtK(R, i32, u32),
    JLeK(R, i32, u32),
    JGtK(R, i32, u32),
    JGeK(R, i32, u32),
    /// Jump if the boxed enum's tag differs from the first arm's tag.
    JTagNe(R, i32, u32),
    /// jump if a op b, floats, and if not a op b
    JFEq(R, R, u32),
    JFNe(R, R, u32),
    JFLt(R, R, u32),
    JFLe(R, R, u32),
    JFGt(R, R, u32),
    JFGe(R, R, u32),
    JFNEq(R, R, u32),
    JFNNe(R, R, u32),
    JFNLt(R, R, u32),
    JFNLe(R, R, u32),
    JFNGt(R, R, u32),
    JFNGe(R, R, u32),
    /// the end of a `for i in a..b` round: add 1 to the counter, and jump if it is still below the end
    For(R, R, u32),
    /// `for x in items`: the next item into the variable, or jump when there is none
    Next(R, R, R, u8, u32),
    /// load field: register, struct, offset, kind
    LdF(R, R, u32, u8),
    LdF64(R, R, u32),
    /// store field: struct, offset, value
    StF(R, u32, R, u8),
    StF64(R, u32, R),
    /// load item: register, array, index, kind
    LdX(R, R, R, u8),
    LdX64(R, R, R),
    StX(R, R, R, u8),
    StX64(R, R, R),
    /// a byte of a text
    LdB(R, R, R),
    Len(R, R),
    Sqrt(R, R),
    Hash(R, R, bool),
    IToF(R, R),
    /// stop unless the value fits in type u16
    Fit(R, u16),
    /// call function u32 with the arguments from register R on; the value goes to the second R
    Call(u32, R, R),
    Ret(R),
    Ret0,
    /// expression number u32 of the tree interpreter
    Ex(R, u32),
    /// statement number u32 of the tree interpreter, and where `break` and `continue` in it go
    St(u32, u32, u32),
    /// true: also a region for `delete` (src/delete.rs)
    Mark(R, bool),
    /// stops when the struct was deleted: its mark lies at this offset
    Live(R, u32),
    /// frees what a loop round made; true: the next round takes Objective-C objects and gets an autorelease pool
    /// frees what was made since the mark, and more: see REL_POOL in vm.c
    Rel(R, u8),
    /// d = a * b + register c, long or int that cannot overflow
    MulAddL(R, R, R, R),
    MulLK(R, R, i32),
    ToInt(R, R),
    /// a = b rounded to an f32: f32 values are kept as the f64 of the same value
    RoundF(R, R),
    /// text a += b, in place while register c is 1
    Append(R, R, R),
    /// float op with a field: opcode, register, register b, struct c, offset (register op field, or the other way)
    FOpF(u8, R, R, R, u32),
    /// float op of two fields: opcode, register, struct, offset, struct, offset
    FOpFF(u8, R, R, u16, R, u16),
    /// d = a * b + c, floats
    MulAddF(R, R, R, R),
    /// jump if a & k is 0, or is not
    JAndZ(R, i32, u32),
    JAndNz(R, i32, u32),
    /// new memory of i32 bytes
    New(R, i32),
    /// new array: register, items, bytes an item
    NewA(R, i32, u32),
    /// item i32 of a new array: array, index, value, kind
    SetA(R, i32, R, u8),
    /// division and remainder: opcode, then registers; with a constant other than 0 and -1
    Div(u8, R, R, R),
    DivK(u8, R, R, i32),
    AndL(R, R, R),
    OrL(R, R, R),
    XorL(R, R, R),
    AndLK(R, R, i32),
    /// shift by a constant; true for int
    ShrK(R, R, i32, bool),
    ShlK(R, R, i32, bool),
    /// array[i] += value, floats
    AddFX(R, R, R),
    /// struct.field += value and -= value, floats: struct, offset, value
    AddFF(R, u32, R),
    SubFF(R, u32, R),
}

/// A function in bytecode.
pub(super) struct Code {
    ops: Vec<I>,
    ins: Vec<Ins>,
    c: CCode,
    lines: Vec<u32>,
    consts: Vec<V>,
    tys: Vec<Ty>,
    exprs: Vec<E>,
    stmts: Vec<S>,
    /// registers
    pub frame: usize,
}

const NONE: u32 = u32::MAX;

impl Code {
    pub(super) fn ccode(&self) -> *const CCode {
        &self.c
    }
}

struct Loop {
    breaks: Vec<usize>,
    conts: Vec<usize>,
}

/// Compiles one function.
struct Bc<'c, 'a> {
    c: &'c mut C<'a>,
    code: Code,
    top: usize,
    loops: Vec<Loop>,
    line: u32,
    /// something it cannot do: the function stays a closure
    no: bool,
    /// registers below this are variables
    nlocals: usize,
}

/// What `I::Rel` does besides freeing: the same as in vm.c
const REL_POOL: u8 = 1;
const REL_ROUND: u8 = 2;
const REL_OUT: u8 = 4;

/// Bytecode for function `i`, or None where the tree interpreter must run it.
pub(super) fn compile(c: &mut C, i: usize) -> Option<Box<Code>> {
    if std::env::var_os("FLEDGE_TREE").is_some() {
        return None;
    }
    assert_eq!(unsafe { fvm_nops() }, o::COUNT, "vm.c and vm.rs have other instructions");
    let p = c.p;
    let f = &p.funcs[i];
    let mut grow = std::collections::HashSet::new();
    growing(&f.body, false, &mut grow);
    let mut grow: Vec<usize> = grow.into_iter().collect();
    grow.sort();
    let n = f.locals.len().max(f.nparams);
    c.own = grow.iter().enumerate().map(|(k, id)| (*id, n + k)).collect();
    // A program with `delete` keeps the number of a function's region behind the variables, see tidy_in in vm.c: the
    // registers after those are also the first ones of the functions it calls.
    let region = n + grow.len();
    let nlocals = region + p.has_delete() as usize;
    let before = c.leaves;
    let tidy = c.facts.tidy[i];
    let mut b = Bc {
        c,
        code: Code {
            ops: vec![],
            ins: vec![],
            c: CCode { ops: std::ptr::null(), lines: std::ptr::null(), consts: std::ptr::null(), frame: 0, tidy: 0, rust: std::ptr::null() },
            lines: vec![],
            consts: vec![],
            tys: vec![],
            exprs: vec![],
            stmts: vec![],
            frame: nlocals,
        },
        top: nlocals,
        loops: vec![],
        line: f.sp.line as u32,
        no: false,
        nlocals,
    };
    b.block(&p.funcs[i].body);
    b.emit(I::Ret0);
    // the function has a region for `delete`, or ends those of its loops
    let del = p.has_delete() && (tidy || b.code.ops.iter().any(|x| matches!(x, I::Mark(..))));
    if b.no || b.c.leaves > before || b.code.frame > R::MAX as usize - 8 {
        return None;
    }
    let mut code = Box::new(b.code);
    code.ins = lower(&code.ops);
    let more = ((tidy && c.facts.objc(i)) as u64) << 1 | ((tidy && del) as u64) << 2 | ((!tidy && del) as u64) << 3;
    let tidy = tidy as u64 | more | if more != 0 { (region as u64) << 8 } else { 0 };
    code.c = CCode { ops: code.ins.as_ptr(), lines: code.lines.as_ptr(), consts: code.consts.as_ptr(), frame: code.frame as u64, tidy, rust: &*code };
    if std::env::var_os("FLEDGE_DUMP").is_some() {
        eprintln!("fn {} ({} registers, {} bytes an instruction)", p.funcs[i].name, code.frame, std::mem::size_of::<I>());
        for (k, op) in code.ops.iter().enumerate() {
            eprintln!("  {k:4} {op:?}");
        }
    }
    Some(code)
}

impl<'c, 'a> Bc<'c, 'a> {
    fn emit(&mut self, op: I) -> usize {
        self.code.ops.push(op);
        self.code.lines.push(self.line);
        self.code.ops.len() - 1
    }
    fn here(&self) -> u32 {
        self.code.ops.len() as u32
    }
    fn tmp(&mut self) -> R {
        let r = self.top;
        self.top += 1;
        self.code.frame = self.code.frame.max(self.top);
        r as R
    }
    fn konst(&mut self, v: V) -> u32 {
        self.code.consts.push(v);
        self.code.consts.len() as u32 - 1
    }
    fn ty(&mut self, t: &Ty) -> u16 {
        if let Some(i) = self.code.tys.iter().position(|x| x == t) {
            return i as u16;
        }
        self.code.tys.push(t.clone());
        self.code.tys.len() as u16 - 1
    }
    /// Point jump `at` to `to`.
    fn patch(&mut self, at: usize, to: u32) {
        match &mut self.code.ops[at] {
            I::J(t) | I::Jz(_, t) | I::Jnz(_, t) | I::For(_, _, t) | I::Next(_, _, _, _, t) | I::JAndZ(_, _, t) | I::JAndNz(_, _, t) => *t = to,
            I::JEq(_, _, t) | I::JNe(_, _, t) | I::JLt(_, _, t) | I::JLe(_, _, t) | I::JGt(_, _, t) | I::JGe(_, _, t) => *t = to,
            I::JEqK(_, _, t) | I::JNeK(_, _, t) | I::JLtK(_, _, t) | I::JLeK(_, _, t) | I::JGtK(_, _, t) | I::JGeK(_, _, t) => *t = to,
            I::JTagNe(_, _, t) => *t = to,
            I::JFEq(_, _, t) | I::JFNe(_, _, t) | I::JFLt(_, _, t) | I::JFLe(_, _, t) | I::JFGt(_, _, t) | I::JFGe(_, _, t) => *t = to,
            I::JFNEq(_, _, t) | I::JFNNe(_, _, t) | I::JFNLt(_, _, t) | I::JFNLe(_, _, t) | I::JFNGt(_, _, t) | I::JFNGe(_, _, t) => *t = to,
            _ => unreachable!(),
        }
    }
    fn patch_all(&mut self, v: Vec<usize>, to: u32) {
        for at in v {
            self.patch(at, to);
        }
    }

    /// A closure of the tree interpreter for expression `e`, whose value goes to `d`.
    fn fallback(&mut self, e: &Expr, d: R) {
        let x = self.c.expr(e);
        self.code.exprs.push(x);
        self.emit(I::Ex(d, self.code.exprs.len() as u32 - 1));
    }
    /// A constant, if `e` is one.
    fn constant(&mut self, e: &Expr) -> Option<V> {
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) => {}
            EK::Variant(_, _, a) if a.is_empty() => {}
            EK::Widen(x) => return self.constant(x),
            _ => return None,
        }
        let x = self.c.expr(e);
        Some(x(&mut M::blank()))
    }
    /// An int constant that fits in 32 bits.
    fn small(&mut self, e: &Expr) -> Option<i32> {
        if !matches!(e.ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) && !e.ty.is_plain_enum() {
            return None;
        }
        self.constant(e).and_then(|v| i32::try_from(v).ok())
    }
    fn var(&self, e: &Expr) -> Option<R> {
        match &e.k {
            EK::Var(_, id) => Some(*id as R),
            EK::Widen(x) => self.var(x),
            _ => None,
        }
    }

    /// The register with the value of `e`: `d`, or a new one, or that of a variable.
    fn ex(&mut self, e: &Expr, d: Option<R>) -> R {
        self.ex_as(e, d, false)
    }
    /// The same; `peek`: the value is only read, so a growing text may stay growing.
    fn ex_as(&mut self, e: &Expr, d: Option<R>, peek: bool) -> R {
        let line = std::mem::replace(&mut self.line, e.sp.line as u32);
        let r = self.ex_in(e, d, peek);
        self.line = line;
        r
    }
    fn into(&mut self, d: Option<R>) -> R {
        d.unwrap_or_else(|| self.tmp())
    }
    fn ex_in(&mut self, e: &Expr, d: Option<R>, peek: bool) -> R {
        if let Some(v) = self.constant(e) {
            let d = self.into(d);
            let k = self.konst(v);
            self.emit(I::K(d, k));
            return d;
        }
        match &e.k {
            EK::Widen(x) => self.ex_as(x, d, peek),
            EK::Var(_, id) => {
                let id = *id as R;
                if !peek {
                    if let Some(own) = self.c.own.get(&(id as usize)) {
                        let own = *own as R;
                        self.emit(I::Zero(own));
                    }
                }
                match d {
                    Some(d) if d != id => {
                        self.emit(I::Mov(d, id));
                        d
                    }
                    _ => id,
                }
            }
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
            EK::Bin(Op::And | Op::Or, ..) => {
                // the value is written twice, so not straight into a variable that the right side may read
                let t = self.tmp();
                let one = self.konst(1);
                let zero = self.konst(0);
                let EK::Bin(op, ..) = &e.k else { unreachable!() };
                let yes = *op == Op::Or;
                let taken = self.cond(e, yes);
                self.emit(I::K(t, if yes { zero } else { one }));
                let j = self.emit(I::J(NONE));
                let h = self.here();
                self.patch_all(taken, h);
                self.emit(I::K(t, if yes { one } else { zero }));
                let h = self.here();
                self.patch(j, h);
                match d {
                    Some(d) => {
                        self.emit(I::Mov(d, t));
                        d
                    }
                    None => t,
                }
            }
            EK::Bin(op, l, r) if op.is_cmp() => {
                let (op, lt) = (*op, l.ty.clone());
                let a = self.ex_as(l, None, true);
                let int = matches!(lt, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool | Ty::Enum(..) | Ty::I128);
                if int {
                    if let Some(k) = self.small(r) {
                        let d = self.into(d);
                        self.emit(I::CmpIK(d, a, k, cmp_code(op)));
                        return d;
                    }
                }
                let b = self.ex_as(r, None, true);
                let d = self.into(d);
                if int {
                    self.emit(I::CmpI(d, a, b, cmp_code(op)));
                } else if lt.is_float() {
                    self.emit(I::CmpF(d, a, b, cmp_code(op)));
                } else {
                    let t = self.ty(&lt);
                    self.emit(I::Cmp(d, a, b, op, t));
                }
                d
            }
            EK::Bin(op, l, r) => {
                let op = *op;
                let ty = e.ty.clone();
                // the checker knows the range of an int: then it cannot overflow
                let fits = wraps(e);
                if op == Op::Add && (ty == Ty::Long || fits) {
                    // a * b + c in one instruction
                    let mul = |x: &Expr| match &x.k {
                        EK::Bin(Op::Mul, a, b) => (x.ty == Ty::Long || wraps(x)) && a.is_simple() && b.is_simple() && !matches!(a.k, EK::Int(_)) && !matches!(b.k, EK::Int(_)),
                        _ => false,
                    };
                    if mul(l) || mul(r) {
                        let (m, c, first) = if mul(l) { (l, r, false) } else { (r, l, true) };
                        let EK::Bin(_, x, y) = &m.k else { unreachable!() };
                        let c0 = if first { Some(self.ex_as(c, None, true)) } else { None };
                        let (x, y) = (self.ex_as(x, None, true), self.ex_as(y, None, true));
                        let c = match c0 {
                            Some(c) => c,
                            None => self.ex_as(c, None, true),
                        };
                        let d = self.into(d);
                        self.emit(I::MulAddL(d, x, y, c));
                        return d;
                    }
                }
                if ty == Ty::F32 && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                    // in f64, then rounded once: the same as in f32
                    let (a, b) = (self.ex_as(l, None, true), self.ex_as(r, None, true));
                    let d = self.into(d);
                    self.emit([I::AddF(d, a, b), I::SubF(d, a, b), I::MulF(d, a, b), I::DivF(d, a, b)][op as usize - Op::Add as usize]);
                    self.emit(I::RoundF(d, d));
                    return d;
                }
                if ty == Ty::Float && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
                    if let Some(r) = self.float_op(op, l, r, d) {
                        return r;
                    }
                }
                let a = self.ex_as(l, None, true);
                if matches!(ty, Ty::Int | Ty::Long) && matches!(op, Op::Add | Op::Sub) {
                    if let Some(k) = self.small(r) {
                        if let Some(k) = if op == Op::Add { Some(k) } else { k.checked_neg() } {
                            let d = self.into(d);
                            self.emit(if ty == Ty::Long || fits { I::AddLK(d, a, k) } else { I::AddIK(d, a, k) });
                            return d;
                        }
                    }
                }
                if let Some(k) = self.small(r) {
                    let int = ty == Ty::Int;
                    let i = match (op, &ty) {
                        (Op::Mul, Ty::Int | Ty::Long) if ty == Ty::Long || fits => Some(I::MulLK(0, a, k)),
                        (Op::BitAnd, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) if k >= 0 || ty != Ty::U64 => Some(I::AndLK(0, a, k)),
                        (Op::Shr, Ty::Int | Ty::Long) => Some(I::ShrK(0, a, k, int)),
                        (Op::Div, Ty::Int | Ty::Long) if k != 0 && k != -1 => Some(I::DivK(if int { o::DIVIK } else { o::DIVLK }, 0, a, k)),
                        (Op::Rem, Ty::Int | Ty::Long) if k != 0 && k != -1 => Some(I::DivK(if int { o::REMIK } else { o::REMLK }, 0, a, k)),
                        (Op::Shl, Ty::Int | Ty::Long) => Some(I::ShlK(0, a, k, int)),
                        _ => None,
                    };
                    if let Some(i) = i {
                        let d = self.into(d);
                        self.emit(match i {
                            I::MulLK(_, a, k) => I::MulLK(d, a, k),
                            I::AndLK(_, a, k) => I::AndLK(d, a, k),
                            I::ShrK(_, a, k, x) => I::ShrK(d, a, k, x),
                            I::ShlK(_, a, k, x) => I::ShlK(d, a, k, x),
                            I::DivK(op, _, a, k) => I::DivK(op, d, a, k),
                            _ => unreachable!(),
                        });
                        return d;
                    }
                }
                let b = self.ex_as(r, None, true);
                let d = self.into(d);
                let long = ty == Ty::Long || fits;
                let op = match (op, &ty) {
                    (Op::Div, Ty::Int) => I::Div(o::DIVI, d, a, b),
                    (Op::Rem, Ty::Int) => I::Div(o::REMI, d, a, b),
                    (Op::Div, Ty::Long) => I::Div(o::DIVL, d, a, b),
                    (Op::Rem, Ty::Long) => I::Div(o::REML, d, a, b),
                    (Op::BitAnd, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) => I::AndL(d, a, b),
                    (Op::BitOr, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) => I::OrL(d, a, b),
                    (Op::BitXor, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) => I::XorL(d, a, b),
                    (Op::Add, Ty::Int | Ty::Long) if long => I::AddL(d, a, b),
                    (Op::Sub, Ty::Int | Ty::Long) if long => I::SubL(d, a, b),
                    (Op::Mul, Ty::Int | Ty::Long) if long => I::MulL(d, a, b),
                    (Op::Add, Ty::Int) => I::AddI(d, a, b),
                    (Op::Sub, Ty::Int) => I::SubI(d, a, b),
                    (Op::Mul, Ty::Int) => I::MulI(d, a, b),
                    (Op::Add, Ty::Float) => I::AddF(d, a, b),
                    (Op::Sub, Ty::Float) => I::SubF(d, a, b),
                    (Op::Mul, Ty::Float) => I::MulF(d, a, b),
                    (Op::Div, Ty::Float) => I::DivF(d, a, b),
                    _ => {
                        let t = self.ty(&ty);
                        I::Ar(d, a, b, op, t)
                    }
                };
                self.emit(op);
                d
            }
            EK::Not(x) => {
                let a = self.ex(x, None);
                let d = self.into(d);
                self.emit(I::Not(d, a));
                d
            }
            EK::Neg(x) => {
                let a = self.ex(x, None);
                let d = self.into(d);
                match e.ty {
                    Ty::Int => self.emit(I::NegI(d, a)),
                    Ty::Float | Ty::F32 => self.emit(I::NegF(d, a)),
                    _ => {
                        let t = self.ty(&e.ty);
                        self.emit(I::Neg(d, a, t))
                    }
                };
                d
            }
            EK::Field(x, _, _, i) => {
                let Ty::Struct(s) = x.ty else { unreachable!() };
                let (off, t) = (self.c.p.structs[s].at.off[*i], kind(&self.c.p.structs[s].tys[*i]));
                let a = self.object(x);
                let d = self.into(d);
                self.emit(if t == KU64 { I::LdF64(d, a, off as u32) } else { I::LdF(d, a, off as u32, t) });
                d
            }
            // places that `delete` gave back: tn_del_new, tn_some, tn_del_arr_new and tn_del_map_new
            EK::Array(_) | EK::Map(_) if self.c.p.deletes_data(&e.ty).is_some() => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
            EK::Struct(..) if matches!(e.ty, Ty::Struct(s) if self.c.p.structs[s].del) => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
            EK::Variant(i, v, _) if self.c.p.boxed_in(*i, *v) => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
            EK::Struct(_, inits) => {
                let Ty::Struct(st) = e.ty else { unreachable!() };
                let of = &self.c.p.structs[st];
                let (size, tys, offs) = (of.at.size.max(8), of.tys.clone(), of.at.off.clone());
                let vals: Vec<(usize, R)> = inits
                    .iter()
                    .map(|i| {
                        let t = self.tmp();
                        let v = self.ex(&i.val, Some(t));
                        self.fit(v, &tys[i.idx], i.val.sp.line as u32);
                        (i.idx, v)
                    })
                    .collect();
                let d = self.into(d);
                self.emit(I::New(d, size as i32));
                for (i, v) in vals {
                    let k = kind(&tys[i]);
                    self.emit(if k == KU64 { I::StF64(d, offs[i] as u32, v) } else { I::StF(d, offs[i] as u32, v, k) });
                }
                d
            }
            EK::Variant(i, v, args) if !e.ty.is_plain_enum() && !args.is_empty() => {
                let of = &self.c.p.enums[*i].variants[*v];
                let (tys, offs, size, tag) = (of.tys.clone(), of.at.off.clone(), of.at.size, *v as V);
                let vals: Vec<R> = args
                    .iter()
                    .zip(&tys)
                    .map(|(x, t)| {
                        let r = self.tmp();
                        let v = self.ex(x, Some(r));
                        self.fit(v, t, x.sp.line as u32);
                        v
                    })
                    .collect();
                let d = self.into(d);
                self.emit(I::New(d, size as i32));
                let t = self.tmp();
                let k = self.konst(tag);
                self.emit(I::K(t, k));
                self.emit(I::StF(d, 0, t, KI32));
                for (n, v) in vals.into_iter().enumerate() {
                    let k = kind(&tys[n]);
                    self.emit(if k == KU64 { I::StF64(d, offs[n] as u32, v) } else { I::StF(d, offs[n] as u32, v, k) });
                }
                d
            }
            EK::Array(v) if v.len() < 1 << 20 => {
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                let t = (**t).clone();
                let vals: Vec<R> = v
                    .iter()
                    .map(|x| {
                        let r = self.tmp();
                        let v = self.ex(x, Some(r));
                        self.fit(v, &t, x.sp.line as u32);
                        v
                    })
                    .collect();
                let d = self.into(d);
                self.emit(I::NewA(d, vals.len() as i32, t.size() as u32));
                let k = kind(&t);
                for (n, v) in vals.into_iter().enumerate() {
                    self.emit(I::SetA(d, n as i32, v, k));
                }
                d
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let (a, i) = (self.ex_as(a, None, true), self.ex(i, None));
                let d = self.into(d);
                self.emit(I::LdB(d, a, i));
                d
            }
            EK::Index(a, _) if matches!(a.ty, Ty::Map(..)) => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
            EK::Index(a, i) => {
                let t = kind(self.c.p.place(e));
                let (a, i) = (self.ex(a, None), self.ex(i, None));
                let d = self.into(d);
                self.emit(if t == KU64 { I::LdX64(d, a, i) } else { I::LdX(d, a, i, t) });
                d
            }
            EK::Call(_, _, args, Callee::User(f)) if self.c.p.funcs[*f].ext.is_none() => {
                let f = *f;
                let base = self.top as R;
                self.top += args.len();
                self.code.frame = self.code.frame.max(self.top);
                for (k, x) in args.iter().enumerate() {
                    self.ex(x, Some(base + k as R));
                }
                let d = d.unwrap_or(base);
                self.emit(I::Call(f as u32, base, d));
                self.top = base as usize + if d == base { 1 } else { 0 };
                self.code.frame = self.code.frame.max(self.top);
                d
            }
            EK::Call(_, _, args, Callee::Builtin(B::Wrap)) if matches!(args[0].ty, Ty::Int | Ty::Long) && matches!(wrap_to(&args[1]), Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::Int) => {
                let a = self.ex_as(&args[0], None, true);
                let d = self.into(d);
                match wrap_to(&args[1]) {
                    Ty::U8 => self.emit(I::AndLK(d, a, 255)),
                    Ty::U16 => self.emit(I::AndLK(d, a, 65535)),
                    Ty::Int => self.emit(I::ShlK(d, a, 0, true)),
                    t => {
                        let k = if t == Ty::I8 { 24 } else { 16 };
                        self.emit(I::ShlK(d, a, k, true));
                        self.emit(I::ShrK(d, d, k, true))
                    }
                };
                d
            }
            EK::Call(_, _, args, Callee::Builtin(b)) if args.len() == 1 && self.native(*b, &args[0], &e.ty) => {
                let a = self.ex_as(&args[0], None, true);
                let d = self.into(d);
                self.emit(match (b, &args[0].ty) {
                    (B::Len, _) => I::Len(d, a),
                    (B::Sqrt, _) => I::Sqrt(d, a),
                    (B::Hash, t) => I::Hash(d, a, *t == Ty::Str),
                    (B::Int, Ty::Long) => I::ToInt(d, a),
                    (B::Int | B::Long, _) => I::Mov(d, a),
                    _ => I::IToF(d, a),
                });
                d
            }
            EK::Call(name, sp, args, callee) if !args.iter().any(|x| matches!(x.k, EK::Func(_) | EK::Fun(..))) => {
                // the arguments in registers, then the closure of the tree interpreter reads them there
                let b = match callee {
                    Callee::Builtin(b) => Some(*b),
                    _ => None,
                };
                let mut fake = vec![];
                for (k, x) in args.iter().enumerate() {
                    if matches!((b, &x.k), (Some(B::Wrap | B::Checked), EK::Int(_))) {
                        fake.push(x.clone()); // the type or the operation
                        continue;
                    }
                    let peek = b.is_some_and(|b| only_reads(b, k, args));
                    let r = if self.var(x).is_some() && peek {
                        self.var(x).unwrap()
                    } else {
                        let t = self.tmp();
                        self.ex_as(x, Some(t), peek)
                    };
                    fake.push(Expr { k: EK::Var(String::new(), r as usize), sp: x.sp, ty: x.ty.clone(), paren: false, height: 0, rg: x.rg });
                }
                let call = Expr { k: EK::Call(name.clone(), *sp, fake, *callee), sp: e.sp, ty: e.ty.clone(), paren: false, height: 0, rg: e.rg };
                let d = self.into(d);
                self.fallback(&call, d);
                d
            }
            _ => {
                let d = self.into(d);
                self.fallback(e, d);
                d
            }
        }
    }
    /// A float field: its struct and offset.
    fn field(&mut self, e: &Expr) -> Option<(R, u32)> {
        let EK::Field(x, _, _, i) = &e.k else { return None };
        let Ty::Struct(s) = x.ty else { return None };
        if self.c.p.structs[s].tys[*i] != Ty::Float {
            return None;
        }
        let off = self.c.p.structs[s].at.off[*i] as u32;
        let x = self.object(x);
        Some((x, off))
    }
    /// `l op r` of floats with fields as operands, or a * b + c.
    fn float_op(&mut self, op: Op, l: &Expr, r: &Expr, d: Option<R>) -> Option<R> {
        let field = |e: &Expr| matches!(&e.k, EK::Field(x, ..) if x.is_simple()) && e.ty == Ty::Float;
        let n = match op {
            Op::Add => 0,
            Op::Sub => 1,
            Op::Mul => 2,
            _ => 3,
        };
        if field(l) && field(r) {
            let (x, ox) = self.field(l)?;
            let (y, oy) = self.field(r)?;
            if ox < 1 << 16 && oy < 1 << 16 {
                let d = self.into(d);
                self.emit(I::FOpFF(o::ADDFFF + n, d, x, ox as u16, y, oy as u16));
                return Some(d);
            }
            let (a, b) = (self.tmp(), self.tmp());
            self.emit(I::LdF64(a, x, ox));
            self.emit(I::LdF64(b, y, oy));
            let d = self.into(d);
            self.emit([I::AddF(d, a, b), I::SubF(d, a, b), I::MulF(d, a, b), I::DivF(d, a, b)][n as usize]);
            return Some(d);
        }
        if field(r) && l.is_simple() {
            let a = self.ex_as(l, None, true);
            let (y, oy) = self.field(r)?;
            let d = self.into(d);
            self.emit(I::FOpF(o::ADDFRF + n, d, a, y, oy));
            return Some(d);
        }
        if field(l) && r.is_simple() && matches!(op, Op::Sub | Op::Div | Op::Add | Op::Mul) {
            let (x, ox) = self.field(l)?;
            let b = self.ex_as(r, None, true);
            let d = self.into(d);
            // field op register: sub and div have their own; add and mul turn around
            let code = match op {
                Op::Sub => o::ADDFRF + 4,
                Op::Div => o::ADDFRF + 5,
                _ => o::ADDFRF + n,
            };
            self.emit(I::FOpF(code, d, b, x, ox));
            return Some(d);
        }
        if op == Op::Add {
            let mul = |x: &Expr| matches!(&x.k, EK::Bin(Op::Mul, ..)) && x.ty == Ty::Float;
            if mul(l) {
                let EK::Bin(_, x, y) = &l.k else { unreachable!() };
                let (x, y) = (self.ex_as(x, None, true), self.ex_as(y, None, true));
                let c = self.ex_as(r, None, true);
                let d = self.into(d);
                self.emit(I::MulAddF(d, x, y, c));
                return Some(d);
            }
        }
        None
    }

    /// Built-ins with an instruction of their own.
    fn native(&self, b: B, a: &Expr, _ty: &Ty) -> bool {
        match b {
            B::Len => matches!(a.ty, Ty::Arr(_) | Ty::Str),
            B::Sqrt => a.ty == Ty::Float,
            B::Hash => matches!(a.ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Str) || a.ty.is_plain_enum(),
            B::Float => matches!(a.ty, Ty::Int | Ty::Long),
            B::Int => matches!(a.ty, Ty::Int | Ty::Long),
            B::Long => matches!(a.ty, Ty::Int | Ty::Long),
            _ => false,
        }
    }

    /// Jumps taken when `e` is `want`; the code falls through otherwise.
    fn cond(&mut self, e: &Expr, want: bool) -> Vec<usize> {
        let line = std::mem::replace(&mut self.line, e.sp.line as u32);
        let top = self.top;
        let r = self.cond_in(e, want);
        self.top = top;
        self.line = line;
        r
    }
    fn cond_in(&mut self, e: &Expr, want: bool) -> Vec<usize> {
        match &e.k {
            EK::Bool(b) if *b == want => vec![self.emit(I::J(NONE))],
            EK::Bool(_) => vec![],
            EK::Not(x) => self.cond(x, !want),
            EK::Bin(Op::And, l, r) => {
                if want {
                    let no = self.cond(l, false);
                    let yes = self.cond(r, true);
                    let h = self.here();
                    self.patch_all(no, h);
                    yes
                } else {
                    let mut no = self.cond(l, false);
                    no.extend(self.cond(r, false));
                    no
                }
            }
            EK::Bin(Op::Or, l, r) => {
                if want {
                    let mut yes = self.cond(l, true);
                    yes.extend(self.cond(r, true));
                    yes
                } else {
                    let yes = self.cond(l, true);
                    let no = self.cond(r, false);
                    let h = self.here();
                    self.patch_all(yes, h);
                    no
                }
            }
            EK::Bin(op @ (Op::Eq | Op::Ne), l, r) if matches!(&l.k, EK::Bin(Op::BitAnd, _, m) if matches!(m.k, EK::Int(k) if (0..=i32::MAX as i128).contains(&k))) && matches!(r.k, EK::Int(0)) => {
                // (x & k) == 0
                let EK::Bin(_, x, m) = &l.k else { unreachable!() };
                let EK::Int(k) = m.k else { unreachable!() };
                let a = self.ex_as(x, None, true);
                let zero = (*op == Op::Eq) == want;
                vec![self.emit(if zero { I::JAndZ(a, k as i32, NONE) } else { I::JAndNz(a, k as i32, NONE) })]
            }
            EK::Bin(op, l, r) if op.is_cmp() && matches!(l.ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool | Ty::Enum(..) | Ty::I128) => {
                let c = if want { cmp_code(*op) } else { negate(cmp_code(*op)) };
                let a = self.ex_as(l, None, true);
                if let Some(k) = self.small(r) {
                    return vec![self.emit(jik(c, a, k, NONE))];
                }
                let b = self.ex_as(r, None, true);
                vec![self.emit(ji(c, a, b, NONE))]
            }
            EK::Bin(op, l, r) if op.is_cmp() && l.ty.is_float() => {
                let a = self.ex_as(l, None, true);
                let b = self.ex_as(r, None, true);
                vec![self.emit(jf(cmp_code(*op), !want, a, b))]
            }
            _ => {
                let r = self.ex(e, None);
                vec![self.emit(if want { I::Jnz(r, NONE) } else { I::Jz(r, NONE) })]
            }
        }
    }

    fn block(&mut self, b: &[Stmt]) {
        for (i, s) in b.iter().enumerate() {
            if self.no {
                return;
            }
            let top = self.top;
            self.line = s.sp.line as u32;
            self.stmt(s, &b[..i]);
            self.top = top;
        }
    }

    /// A statement of the tree interpreter.
    fn tree(&mut self, s: &Stmt) {
        let x = self.c.stmt(s, &[]);
        self.code.stmts.push(x);
        let i = self.code.stmts.len() as u32 - 1;
        let at = self.emit(I::St(i, NONE, NONE));
        if let Some(l) = self.loops.last_mut() {
            l.breaks.push(at);
            l.conts.push(at);
        }
    }

    /// Two explicit variants, including both arms of an if let. Read the
    /// discriminant once and load only the selected variant's fields.
    fn two_arms(&mut self, m: &Match, returning: bool) -> bool {
        let Ty::Enum(en, 0) = m.on.ty else { return false };
        let [first, second] = m.arms.as_slice() else { return false };
        let ([Key::Int(a)], [Key::Int(b)]) = (first.keys.as_slice(), second.keys.as_slice()) else { return false };
        if self.c.p.enums[en].variants.len() != 2 || m.arms.iter().any(|arm| arm.rest) {
            return false;
        }
        // A direct return of a local or bool cannot leave the match before the return.
        if returning {
            if !m.arms.iter().all(|arm| arm.body.is_empty() && matches!(arm.value.as_ref().map(|e| &e.k), Some(EK::Var(..) | EK::Bool(_)))) {
                return false;
            }
        } else if m.arms.iter().any(|arm| arm.value.is_some()) {
            return false;
        }
        let on = self.ex(&m.on, None);
        let other = self.emit(I::JTagNe(on, *a as i32, NONE));
        self.variant_body(first, en, *a as usize, on);
        if returning {
            self.patch(other, self.here());
            self.variant_body(second, en, *b as usize, on);
        } else if second.body.is_empty() {
            self.patch(other, self.here());
        } else {
            let end = self.emit(I::J(NONE));
            self.patch(other, self.here());
            self.variant_body(second, en, *b as usize, on);
            self.patch(end, self.here());
        }
        true
    }

    fn variant_body(&mut self, arm: &Arm, en: usize, k: usize, on: R) {
        for &(pos, id) in &arm.binds {
            let v = &self.c.p.enums[en].variants[k];
            let off = v.at.off[pos] as u32;
            let ty = kind(&v.tys[pos]);
            let d = id as R;
            self.emit(if ty == KU64 { I::LdF64(d, on, off) } else { I::LdF(d, on, off, ty) });
        }
        self.block(&arm.body);
        if let Some(value) = &arm.value {
            let r = self.ex(value, None);
            self.emit(I::Ret(r));
        }
    }

    fn stmt(&mut self, s: &Stmt, prior: &[Stmt]) {
        let prev = prior.last();
        let leaves = |e: &Expr| matches!(e.k, EK::Match(_));
        match &s.k {
            SK::Let(_, _, _, _, _, e, id) if !leaves(e) => {
                self.ex(e, Some(*id as R));
                if let Some(own) = self.c.own.get(id) {
                    let own = *own as R;
                    self.emit(I::Zero(own));
                }
            }
            SK::Assign(l, op, r) if !leaves(r) => self.assign(s, l, *op, r),
            SK::Expr(e) if !leaves(e) => {
                self.ex(e, None);
            }
            SK::Match(m) if self.two_arms(m, false) => {}
            SK::Return(Some(Expr { k: EK::Match(m), .. })) if self.two_arms(m, true) => {}
            SK::If(c, x, y) => {
                let no = self.cond(c, false);
                self.block(x);
                if y.is_empty() {
                    let h = self.here();
                    self.patch_all(no, h);
                } else {
                    let j = self.emit(I::J(NONE));
                    let h = self.here();
                    self.patch_all(no, h);
                    self.block(y);
                    let h = self.here();
                    self.patch(j, h);
                }
            }
            SK::While(c, body) => {
                let clean = self.c.cleans(Some(c), body);
                let pool = clean && self.c.facts.objc_body(Some(c), body);
                let mark = self.mark(clean);
                let j = self.emit(I::J(NONE));
                let start = self.here();
                self.release(mark, pool);
                self.loops.push(Loop { breaks: vec![], conts: vec![] });
                self.block(body);
                let l = self.loops.pop().unwrap();
                let check = self.here();
                self.patch(j, check);
                let yes = self.cond(c, true);
                self.patch_all(yes, start);
                self.end_loop(l, check, mark);
            }
            SK::For(_, _, from, z, body, _) if from.ty == Ty::Int && z.ty == Ty::Int && self.c.text_round(body) => self.tree(s),
            // rounds with marks of their own: only the tree interpreter ends their regions for `delete`
            SK::For(_, _, from, z, body, id) if self.c.p.has_delete() && (self.c.last_rounds(body, prior, from, z, *id).is_some() || self.c.local_stack(body, prev, from, z).is_some() || self.c.overwrites_local(body, prev, from, z)) => self.tree(s),
            SK::For(_, _, from, z, body, id) => {
                let clean = self.c.cleans(None, body);
                let pool = clean && self.c.facts.objc_body(None, body);
                let period = self.c.last_rounds(body, prior, from, z, *id);
                let rounds = clean || period.is_some() || self.c.overwrites_local(body, prev, from, z);
                let stack = if rounds { None } else { self.c.local_stack(body, prev, from, z) };
                // the loop variable cannot change in the body, so it is the counter
                let i = *id as R;
                self.ex(from, Some(i));
                let z = self.ex(z, None);
                let end = if (z as usize) < self.nlocals {
                    // a variable that the body may change
                    let end = self.tmp();
                    self.emit(I::Mov(end, z));
                    end
                } else {
                    z
                };
                let mark = self.mark(rounds);
                // Both operands are int. Compute end - period as long even for
                // an empty range ending at the smallest int.
                let build_until = period.filter(|p| p.build > 0).map(|p| {
                    let last = self.tmp();
                    self.emit(I::AddLK(last, i, p.build));
                    last
                });
                let retain_from = period.map(|p| {
                    let first = self.tmp();
                    self.emit(I::AddLK(first, end, -p.keep));
                    first
                });
                let skip = self.emit(I::JGe(i, end, NONE));
                let start = self.here();
                let keep = retain_from.map(|first| self.emit(I::JGt(i, first, NONE)));
                // Advance the mark while the backing store can still grow.
                if let (Some(last), Some(m)) = (build_until, mark) {
                    let ready = self.emit(I::JGt(i, last, NONE));
                    self.emit(I::Mark(m, false));
                    self.patch(ready, self.here());
                }
                self.release(mark, pool);
                if let Some(j) = keep { self.patch(j, self.here()); }
                self.loops.push(Loop { breaks: vec![], conts: vec![] });
                // The stack keeps its buffer on pop. Save its old length
                // and capacity (the second i32 of tn_arr) across the body.
                let saved = stack.map(|q| {
                    let (n, cap, mark) = (self.tmp(), self.tmp(), self.tmp());
                    self.emit(I::Len(n, q as R));
                    self.emit(I::LdF(cap, q as R, 4, kind(&Ty::Int)));
                    self.emit(I::Mark(mark, false));
                    (q as R, n, cap, mark)
                });
                self.block(body);
                if let Some((q, n, cap, mark)) = saved {
                    let after = self.tmp();
                    let full = self.emit(I::JGe(n, cap, NONE));
                    self.emit(I::Len(after, q));
                    let kept = self.emit(I::JNe(n, after, NONE));
                    self.emit(I::Rel(mark, 0));
                    self.patch(full, self.here());
                    self.patch(kept, self.here());
                }
                let l = self.loops.pop().unwrap();
                let next = self.here();
                self.emit(I::For(i, end, start));
                let mut l = l;
                l.breaks.push(skip);
                self.end_loop(l, next, mark.filter(|_| clean));
            }
            // over value structs: the tree interpreter copies each item
            SK::Each(_, _, a, body, id) if !matches!(&a.ty, Ty::Arr(t) if matches!(**t, Ty::Struct(s) if self.c.p.structs[s].by_value)) => {
                let clean = self.c.cleans(None, body);
                let pool = clean && self.c.facts.objc_body(None, body);
                let k = match &a.ty {
                    Ty::Arr(t) => kind(t),
                    _ => KSTR,
                };
                let x = self.tmp();
                self.ex(a, Some(x));
                let i = self.tmp();
                let zero = self.konst(0);
                self.emit(I::K(i, zero));
                let mark = self.mark(clean);
                let start = self.here();
                let next = self.emit(I::Next(*id as R, x, i, k, NONE));
                self.release(mark, pool);
                self.loops.push(Loop { breaks: vec![], conts: vec![] });
                self.block(body);
                let mut l = self.loops.pop().unwrap();
                self.emit(I::J(start));
                l.breaks.push(next);
                self.end_loop(l, start, mark);
            }
            SK::Return(Some(e)) if !leaves(e) => {
                let r = self.ex(e, None);
                self.emit(I::Ret(r));
            }
            SK::Return(None) => {
                self.emit(I::Ret0);
            }
            SK::Break | SK::Continue => {
                let at = self.emit(I::J(NONE));
                match self.loops.last_mut() {
                    Some(l) if matches!(s.k, SK::Break) => l.breaks.push(at),
                    Some(l) => l.conts.push(at),
                    None => self.no = true,
                }
            }
            _ => self.tree(s),
        }
    }
    fn mark(&mut self, clean: bool) -> Option<R> {
        clean.then(|| {
            let r = self.tmp();
            self.emit(I::Mark(r, self.c.p.has_delete()));
            r
        })
    }
    fn release(&mut self, mark: Option<R>, pool: bool) {
        if let Some(r) = mark {
            let round = if self.c.p.has_delete() { REL_ROUND } else { 0 };
            self.emit(I::Rel(r, pool as u8 * REL_POOL | round));
        }
    }
    /// After the loop: `break` goes here, `continue` to `cont`.
    fn end_loop(&mut self, l: Loop, cont: u32, mark: Option<R>) {
        let end = self.here();
        for at in l.breaks {
            if let I::St(_, b, _) = &mut self.code.ops[at] {
                *b = end;
            } else {
                self.patch(at, end);
            }
        }
        for at in l.conts {
            if let I::St(_, _, c) = &mut self.code.ops[at] {
                *c = cont;
            } else {
                self.patch(at, cont);
            }
        }
        if let Some(r) = mark {
            self.emit(I::Rel(r, if self.c.p.has_delete() { REL_OUT } else { 0 }));
        }
    }
    /// The register of a struct whose field is read or written; `delete` may have freed it (src/delete.rs)
    fn object(&mut self, x: &Expr) -> R {
        let r = self.ex(x, None);
        if let Ty::Struct(s) = x.ty {
            if let Some(off) = self.c.p.mark_at(s, false) {
                let line = std::mem::replace(&mut self.line, x.sp.line as u32);
                self.emit(I::Live(r, off as u32 + 4));
                self.line = line;
            }
        }
        r
    }

    fn assign(&mut self, s: &Stmt, l: &Expr, op: Option<Op>, r: &Expr) {
        let line = l.sp.line as u32;
        match &l.k {
            EK::Var(_, id) if self.c.own.contains_key(id) => {
                // a text that grows: in place while nothing else refers to it, see tn_append
                let (id, own) = (*id, self.c.own[id] as R);
                match appended(id, op, r) {
                    Some(parts) if parts.len() == 1 => {
                        let v = self.ex_as(parts[0], None, true);
                        self.line = line;
                        self.emit(I::Append(id as R, v, own));
                    }
                    Some(_) => self.tree(s),
                    None => {
                        self.ex(r, Some(id as R));
                        self.emit(I::Zero(own));
                    }
                }
            }
            EK::Var(_, id) => {
                let id = *id as R;
                match op {
                    None => {
                        self.ex(r, Some(id));
                    }
                    Some(op) => {
                        let ty = if matches!(op, Op::Shl | Op::Shr) { l.ty.val() } else { r.ty.clone() };
                        self.update(id, id, op, &ty, r, line);
                    }
                }
            }
            EK::Field(x, _, _, i) => {
                let Ty::Struct(st) = x.ty else { unreachable!() };
                let (off, t) = (self.c.p.structs[st].at.off[*i] as u32, self.c.p.structs[st].tys[*i].clone());
                let k = kind(&t);
                let x = self.object(x);
                if let (Some(op @ (Op::Add | Op::Sub)), Ty::Float, Ty::Float) = (op, &t, &r.ty) {
                    let v = self.ex_as(r, None, true);
                    self.line = line;
                    self.emit(if op == Op::Add { I::AddFF(x, off, v) } else { I::SubFF(x, off, v) });
                    return;
                }
                let v = match op {
                    None => self.stored(r, &t),
                    Some(op) => {
                        let old = self.tmp();
                        self.emit(if k == KU64 { I::LdF64(old, x, off) } else { I::LdF(old, x, off, k) });
                        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
                        self.update(old, old, op, &ty, r, line);
                        self.fit(old, &t, line);
                        old
                    }
                };
                self.line = line;
                self.emit(if k == KU64 { I::StF64(x, off, v) } else { I::StF(x, off, v, k) });
            }
            EK::Index(a, i) if !matches!(a.ty, Ty::Map(..)) => {
                let t = self.c.p.place(l).clone();
                let k = kind(&t);
                let (a, i) = (self.ex(a, None), self.ex(i, None));
                if let (Some(Op::Add), Ty::Float, Ty::Float) = (op, &t, &r.ty) {
                    if !pure(r) {
                        // the index is checked before the value is made, as in machine code
                        let old = self.tmp();
                        self.line = line;
                        self.emit(I::LdX64(old, a, i));
                    }
                    let v = self.ex_as(r, None, true);
                    self.line = line;
                    self.emit(I::AddFX(a, i, v));
                    return;
                }
                let v = match op {
                    None => self.stored(r, &t),
                    Some(op) => {
                        let old = self.tmp();
                        self.line = line;
                        self.emit(if k == KU64 { I::LdX64(old, a, i) } else { I::LdX(old, a, i, k) });
                        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
                        self.update(old, old, op, &ty, r, line);
                        self.fit(old, &t, line);
                        old
                    }
                };
                self.line = line;
                self.emit(if k == KU64 { I::StX64(a, i, v) } else { I::StX(a, i, v, k) });
            }
            _ => self.tree(s),
        }
    }
    /// `d = old op r`, all of type `ty`.
    fn update(&mut self, d: R, old: R, op: Op, ty: &Ty, r: &Expr, line: u32) {
        if matches!(ty, Ty::Int | Ty::Long) && matches!(op, Op::Add | Op::Sub) {
            if let Some(k) = self.small(r).and_then(|k| if op == Op::Add { Some(k) } else { k.checked_neg() }) {
                self.line = line;
                self.emit(if *ty == Ty::Long { I::AddLK(d, old, k) } else { I::AddIK(d, old, k) });
                return;
            }
        }
        if matches!(ty, Ty::Int | Ty::Long) && matches!(op, Op::Div | Op::Rem) {
            if let Some(k) = self.small(r).filter(|k| *k != 0 && *k != -1) {
                let int = *ty == Ty::Int;
                let code = match op {
                    Op::Div if int => o::DIVIK,
                    Op::Div => o::DIVLK,
                    _ if int => o::REMIK,
                    _ => o::REMLK,
                };
                self.line = line;
                self.emit(I::DivK(code, d, old, k));
                return;
            }
        }
        let b = self.ex_as(r, None, true);
        self.line = line;
        let i = match (op, ty) {
            (Op::Add, Ty::Long) => I::AddL(d, old, b),
            (Op::Div, Ty::Int) => I::Div(o::DIVI, d, old, b),
            (Op::Rem, Ty::Int) => I::Div(o::REMI, d, old, b),
            (Op::Div, Ty::Long) => I::Div(o::DIVL, d, old, b),
            (Op::Rem, Ty::Long) => I::Div(o::REML, d, old, b),
            (Op::Sub, Ty::Long) => I::SubL(d, old, b),
            (Op::Mul, Ty::Long) => I::MulL(d, old, b),
            (Op::Add, Ty::Int) => I::AddI(d, old, b),
            (Op::Sub, Ty::Int) => I::SubI(d, old, b),
            (Op::Mul, Ty::Int) => I::MulI(d, old, b),
            (Op::Add, Ty::Float) => I::AddF(d, old, b),
            (Op::Sub, Ty::Float) => I::SubF(d, old, b),
            (Op::Mul, Ty::Float) => I::MulF(d, old, b),
            (Op::Div, Ty::Float) => I::DivF(d, old, b),
            _ => {
                let t = self.ty(ty);
                I::Ar(d, old, b, op, t)
            }
        };
        self.emit(i);
    }
    /// The value of `e` to be stored as a `t`.
    fn stored(&mut self, e: &Expr, t: &Ty) -> R {
        let v = self.ex(e, None);
        self.fit(v, t, e.sp.line as u32);
        v
    }
    fn fit(&mut self, v: R, t: &Ty, line: u32) {
        if t.small() && !matches!(t, Ty::F32) {
            let t = self.ty(t);
            let old = std::mem::replace(&mut self.line, line);
            self.emit(I::Fit(v, t));
            self.line = old;
        }
    }
}

/// Making the value of `e` cannot stop the program.
fn pure(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Var(..) => true,
        EK::Widen(x) | EK::Neg(x) if e.ty == Ty::Float => pure(x),
        EK::Field(x, ..) => pure(x),
        EK::Bin(Op::Add | Op::Sub | Op::Mul | Op::Div, l, r) if e.ty == Ty::Float => pure(l) && pure(r),
        _ => false,
    }
}

/// An int whose range the checker knows to fit, or a long: arithmetic on it cannot overflow.
fn wraps(e: &Expr) -> bool {
    match &e.k {
        _ if e.ty == Ty::Long => true,
        EK::Bin(op, l, r) if e.ty == Ty::Int => !overflows(*op, &e.ty, l.rg, r.rg),
        _ => false,
    }
}

fn ji(c: u8, a: R, b: R, t: u32) -> I {
    [I::JEq(a, b, t), I::JNe(a, b, t), I::JLt(a, b, t), I::JLe(a, b, t), I::JGt(a, b, t), I::JGe(a, b, t)][c as usize]
}
fn jik(c: u8, a: R, b: i32, t: u32) -> I {
    [I::JEqK(a, b, t), I::JNeK(a, b, t), I::JLtK(a, b, t), I::JLeK(a, b, t), I::JGtK(a, b, t), I::JGeK(a, b, t)][c as usize]
}
fn jf(c: u8, neg: bool, a: R, b: R) -> I {
    let t = NONE;
    if neg {
        [I::JFNEq(a, b, t), I::JFNNe(a, b, t), I::JFNLt(a, b, t), I::JFNLe(a, b, t), I::JFNGt(a, b, t), I::JFNGe(a, b, t)][c as usize]
    } else {
        [I::JFEq(a, b, t), I::JFNe(a, b, t), I::JFLt(a, b, t), I::JFLe(a, b, t), I::JFGt(a, b, t), I::JFGe(a, b, t)][c as usize]
    }
}
// ---- running: the loop is fvm_exec in vm.c ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Ins {
    op: u8,
    k: u8,
    a: u16,
    b: u16,
    c: u16,
    i: i32,
    t: u32,
}
/// What vm.c sees of a `Code`.
#[repr(C)]
pub(super) struct CCode {
    ops: *const Ins,
    lines: *const u32,
    consts: *const V,
    frame: u64,
    tidy: u64,
    rust: *const Code,
}
#[repr(C)]
struct Env {
    m: *mut M,
    codes: *const *const CCode,
    st: *mut V,
    len: usize,
    depth: i64,
    ex: extern "C" fn(&mut Env, *const CCode, u32, usize) -> V,
    stmt: extern "C" fn(&mut Env, *const CCode, u32, usize) -> i32,
    call: extern "C" fn(&mut Env, u32, usize) -> V,
    grow: extern "C" fn(&mut Env, usize),
    slow: extern "C" fn(&mut Env, *const CCode, usize, V, V) -> V,
    ret: V,
    /// the step counter of the call, `M::fuel`, and what to do when it runs out
    fuel: *mut i64,
    refuel: extern "C" fn(&mut Env, i64),
    calls: *mut Calls,
}
/// The callers of the bytecode functions that run (vm_frames in vm.c).
#[repr(C)]
pub(super) struct Calls {
    frames: *mut u8,
    cap: usize,
    pub(super) top: usize,
    fuel: i64,
}
impl Calls {
    pub(super) const fn new() -> Calls {
        Calls { frames: std::ptr::null_mut(), cap: 0, top: 0, fuel: 0 }
    }
}
impl Drop for Calls {
    fn drop(&mut self) {
        unsafe { fvm_frames_free(self) }
    }
}
#[allow(improper_ctypes)]
extern "C" {
    fn fvm_frames_free(f: *mut Calls);
    fn fvm_exec(e: &mut Env, c: *const CCode, base: usize) -> V;
    /// the same, counting steps for limits (see vm_loop.h)
    fn fvm_exec_counted(e: &mut Env, c: *const CCode, base: usize) -> V;
    fn fvm_nops() -> i64;
}

/// Opcodes, in the order of FVM_OPS in vm.c.
#[allow(dead_code)]
mod o {
    pub const MOV: u8 = 0;
    pub const K: u8 = 1;
    pub const ZERO: u8 = 2;
    pub const ADDI: u8 = 3;
    pub const SUBI: u8 = 4;
    pub const MULI: u8 = 5;
    pub const ADDIK: u8 = 6;
    pub const ADDL: u8 = 7;
    pub const SUBL: u8 = 8;
    pub const MULL: u8 = 9;
    pub const ADDLK: u8 = 10;
    pub const MULADDL: u8 = 11;
    pub const ANDL: u8 = 12;
    pub const ORL: u8 = 13;
    pub const XORL: u8 = 14;
    pub const ANDLK: u8 = 15;
    pub const SHRK: u8 = 16;
    pub const SHLK: u8 = 17;
    pub const ADDF: u8 = 18;
    pub const SUBF: u8 = 19;
    pub const MULF: u8 = 20;
    pub const DIVF: u8 = 21;
    pub const SLOW: u8 = 22;
    pub const CMPI: u8 = 23;
    pub const CMPIK: u8 = 24;
    pub const CMPF: u8 = 25;
    pub const NOT: u8 = 26;
    pub const NEGI: u8 = 27;
    pub const NEGF: u8 = 28;
    pub const J: u8 = 29;
    pub const JZ: u8 = 30;
    pub const JNZ: u8 = 31;
    pub const JEQ: u8 = 32;
    pub const JEQK: u8 = 38;
    pub const JFEQ: u8 = 44;
    pub const JFNEQ: u8 = 50;
    pub const FOR: u8 = 56;
    pub const NEXT: u8 = 57;
    pub const LDF: u8 = 58;
    pub const LDF64: u8 = 59;
    pub const STF: u8 = 60;
    pub const STF64: u8 = 61;
    pub const LDX: u8 = 62;
    pub const LDX64: u8 = 63;
    pub const STX: u8 = 64;
    pub const STX64: u8 = 65;
    pub const LDB: u8 = 66;
    pub const LEN: u8 = 67;
    pub const SQRT: u8 = 68;
    pub const ITOF: u8 = 69;
    pub const CALL: u8 = 70;
    pub const RET: u8 = 71;
    pub const RET0: u8 = 72;
    pub const EX: u8 = 73;
    pub const ST: u8 = 74;
    pub const MARK: u8 = 75;
    pub const REL: u8 = 76;
    pub const ADDFX: u8 = 77;
    pub const ADDFF: u8 = 78;
    pub const SUBFF: u8 = 79;
    pub const MULLK: u8 = 80;
    pub const DIVL: u8 = 81;
    pub const REML: u8 = 82;
    pub const DIVI: u8 = 83;
    pub const REMI: u8 = 84;
    pub const DIVLK: u8 = 85;
    pub const REMLK: u8 = 86;
    pub const DIVIK: u8 = 87;
    pub const REMIK: u8 = 88;
    pub const NEW: u8 = 89;
    pub const NEWA: u8 = 90;
    pub const SETA: u8 = 91;
    pub const ADDFRF: u8 = 92;
    pub const ADDFFF: u8 = 98;
    pub const MULADDF: u8 = 102;
    pub const JANDZ: u8 = 103;
    pub const JANDNZ: u8 = 104;
    pub const APPEND: u8 = 105;
    pub const TOINT: u8 = 106;
    pub const ROUNDF: u8 = 107;
    pub const HASH: u8 = 108;
    pub const JTAGNE: u8 = 109;
    pub const JTAGNE64: u8 = 110;
    pub const MOV2: u8 = 111;
    pub const STSTRIDE: u8 = 112;
    pub const FORFILTER: u8 = 113;
    pub const LIVE: u8 = 114;
    pub const COUNT: i64 = 115;
    // opcode + 128 marks a jump back (lower)
    const _: () = assert!(COUNT <= 128);
}
/// What SLOW does.
const S_AR: u8 = 0;
const S_CMP: u8 = 1;
const S_NEG: u8 = 2;
const S_FIT: u8 = 3;
const OPS: [Op; 18] = [Op::Or, Op::And, Op::Eq, Op::Ne, Op::Lt, Op::Le, Op::Gt, Op::Ge, Op::BitOr, Op::BitXor, Op::BitAnd, Op::Shl, Op::Shr, Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem];

fn lower(ops: &[I]) -> Vec<Ins> {
    let n = |op: u8| Ins { op, ..Default::default() };
    let abc = |op: u8, a: R, b: R, c: R| Ins { op, a, b, c, ..Default::default() };
    let abi = |op: u8, a: R, b: R, i: i32| Ins { op, a, b, i, ..Default::default() };
    let jmp = |op: u8, a: R, b: R, t: u32| Ins { op, a, b, t, ..Default::default() };
    let jk = |op: u8, a: R, i: i32, t: u32| Ins { op, a, i, t, ..Default::default() };
    let slow = |k: u8, a: R, b: R, c: R, ty: u16, op: Op| Ins { op: o::SLOW, k, a, b, c, i: ty as i32, t: OPS.iter().position(|x| *x == op).unwrap() as u32 };
    let mut ins: Vec<Ins> = ops
        .iter()
        .map(|op| match *op {
            I::Mov(a, b) => abc(o::MOV, a, b, 0),
            I::K(a, k) => jmp(o::K, a, 0, k),
            I::Zero(a) => abc(o::ZERO, a, 0, 0),
            I::AddI(a, b, c) => abc(o::ADDI, a, b, c),
            I::SubI(a, b, c) => abc(o::SUBI, a, b, c),
            I::MulI(a, b, c) => abc(o::MULI, a, b, c),
            I::AddIK(a, b, k) => abi(o::ADDIK, a, b, k),
            I::AddL(a, b, c) => abc(o::ADDL, a, b, c),
            I::SubL(a, b, c) => abc(o::SUBL, a, b, c),
            I::MulL(a, b, c) => abc(o::MULL, a, b, c),
            I::AddLK(a, b, k) => abi(o::ADDLK, a, b, k),
            I::MulAddL(a, b, c, d) => Ins { op: o::MULADDL, a, b, c, i: d as i32, ..Default::default() },
            I::AndL(a, b, c) => abc(o::ANDL, a, b, c),
            I::MulLK(a, b, k) => abi(o::MULLK, a, b, k),
            I::ToInt(a, b) => abc(o::TOINT, a, b, 0),
            I::RoundF(a, b) => abc(o::ROUNDF, a, b, 0),
            I::Append(a, b, c) => abc(o::APPEND, a, b, c),
            I::FOpF(op, a, b, c, off) => Ins { op, a, b, c, i: off as i32, ..Default::default() },
            I::FOpFF(op, a, b, ob, c, oc) => Ins { op, a, b, c, i: (ob as u32 | (oc as u32) << 16) as i32, ..Default::default() },
            I::MulAddF(a, b, c, d) => Ins { op: o::MULADDF, a, b, c, i: d as i32, ..Default::default() },
            I::JAndZ(a, k, t) => jk(o::JANDZ, a, k, t),
            I::JAndNz(a, k, t) => jk(o::JANDNZ, a, k, t),
            I::New(a, n) => abi(o::NEW, a, 0, n),
            I::NewA(a, n, size) => Ins { op: o::NEWA, a, i: n, t: size, ..Default::default() },
            I::SetA(a, i, b, k) => Ins { op: o::SETA, k, a, b, i, ..Default::default() },
            I::Div(op, a, b, c) => abc(op, a, b, c),
            I::DivK(op, a, b, k) => abi(op, a, b, k),
            I::OrL(a, b, c) => abc(o::ORL, a, b, c),
            I::XorL(a, b, c) => abc(o::XORL, a, b, c),
            I::AndLK(a, b, k) => abi(o::ANDLK, a, b, k),
            I::ShrK(a, b, k, int) => Ins { op: o::SHRK, k: int as u8, a, b, i: k, ..Default::default() },
            I::ShlK(a, b, k, int) => Ins { op: o::SHLK, k: int as u8, a, b, i: k, ..Default::default() },
            I::AddF(a, b, c) => abc(o::ADDF, a, b, c),
            I::SubF(a, b, c) => abc(o::SUBF, a, b, c),
            I::MulF(a, b, c) => abc(o::MULF, a, b, c),
            I::DivF(a, b, c) => abc(o::DIVF, a, b, c),
            I::Ar(a, b, c, op, t) => slow(S_AR, a, b, c, t, op),
            I::Cmp(a, b, c, op, t) => slow(S_CMP, a, b, c, t, op),
            I::Neg(a, b, t) => slow(S_NEG, a, b, 0, t, Op::Sub),
            I::Fit(a, t) => slow(S_FIT, 0, a, 0, t, Op::Sub),
            I::CmpI(a, b, c, k) => Ins { op: o::CMPI, k, a, b, c, ..Default::default() },
            I::CmpIK(a, b, i, k) => Ins { op: o::CMPIK, k, a, b, i, ..Default::default() },
            I::CmpF(a, b, c, k) => Ins { op: o::CMPF, k, a, b, c, ..Default::default() },
            I::Not(a, b) => abc(o::NOT, a, b, 0),
            I::NegI(a, b) => abc(o::NEGI, a, b, 0),
            I::NegF(a, b) => abc(o::NEGF, a, b, 0),
            I::J(t) => jmp(o::J, 0, 0, t),
            I::Jz(a, t) => jmp(o::JZ, a, 0, t),
            I::Jnz(a, t) => jmp(o::JNZ, a, 0, t),
            I::JEq(a, b, t) => jmp(o::JEQ, a, b, t),
            I::JNe(a, b, t) => jmp(o::JEQ + 1, a, b, t),
            I::JLt(a, b, t) => jmp(o::JEQ + 2, a, b, t),
            I::JLe(a, b, t) => jmp(o::JEQ + 3, a, b, t),
            I::JGt(a, b, t) => jmp(o::JEQ + 4, a, b, t),
            I::JGe(a, b, t) => jmp(o::JEQ + 5, a, b, t),
            I::JEqK(a, i, t) => jk(o::JEQK, a, i, t),
            I::JNeK(a, i, t) => jk(o::JEQK + 1, a, i, t),
            I::JLtK(a, i, t) => jk(o::JEQK + 2, a, i, t),
            I::JLeK(a, i, t) => jk(o::JEQK + 3, a, i, t),
            I::JGtK(a, i, t) => jk(o::JEQK + 4, a, i, t),
            I::JGeK(a, i, t) => jk(o::JEQK + 5, a, i, t),
            I::JTagNe(a, i, t) => jk(o::JTAGNE, a, i, t),
            I::JFEq(a, b, t) => jmp(o::JFEQ, a, b, t),
            I::JFNe(a, b, t) => jmp(o::JFEQ + 1, a, b, t),
            I::JFLt(a, b, t) => jmp(o::JFEQ + 2, a, b, t),
            I::JFLe(a, b, t) => jmp(o::JFEQ + 3, a, b, t),
            I::JFGt(a, b, t) => jmp(o::JFEQ + 4, a, b, t),
            I::JFGe(a, b, t) => jmp(o::JFEQ + 5, a, b, t),
            I::JFNEq(a, b, t) => jmp(o::JFNEQ, a, b, t),
            I::JFNNe(a, b, t) => jmp(o::JFNEQ + 1, a, b, t),
            I::JFNLt(a, b, t) => jmp(o::JFNEQ + 2, a, b, t),
            I::JFNLe(a, b, t) => jmp(o::JFNEQ + 3, a, b, t),
            I::JFNGt(a, b, t) => jmp(o::JFNEQ + 4, a, b, t),
            I::JFNGe(a, b, t) => jmp(o::JFNEQ + 5, a, b, t),
            I::For(a, b, t) => jmp(o::FOR, a, b, t),
            I::Next(a, b, c, k, t) => Ins { op: o::NEXT, k, a, b, c, t, ..Default::default() },
            I::LdF(a, b, off, k) => Ins { op: o::LDF, k, a, b, i: off as i32, ..Default::default() },
            I::LdF64(a, b, off) => abi(o::LDF64, a, b, off as i32),
            I::StF(a, off, b, k) => Ins { op: o::STF, k, a, b, i: off as i32, ..Default::default() },
            I::StF64(a, off, b) => abi(o::STF64, a, b, off as i32),
            I::AddFF(a, off, b) => abi(o::ADDFF, a, b, off as i32),
            I::SubFF(a, off, b) => abi(o::SUBFF, a, b, off as i32),
            I::LdX(a, b, c, k) => Ins { op: o::LDX, k, a, b, c, ..Default::default() },
            I::LdX64(a, b, c) => abc(o::LDX64, a, b, c),
            I::StX(a, b, c, k) => Ins { op: o::STX, k, a, b, c, ..Default::default() },
            I::StX64(a, b, c) => abc(o::STX64, a, b, c),
            I::AddFX(a, b, c) => abc(o::ADDFX, a, b, c),
            I::LdB(a, b, c) => abc(o::LDB, a, b, c),
            I::Len(a, b) => abc(o::LEN, a, b, 0),
            I::Sqrt(a, b) => abc(o::SQRT, a, b, 0),
            I::Hash(a, b, string) => abc(o::HASH, a, b, string as R),
            I::IToF(a, b) => abc(o::ITOF, a, b, 0),
            I::Call(f, b, a) => jmp(o::CALL, a, b, f),
            I::Ret(a) => abc(o::RET, a, 0, 0),
            I::Ret0 => n(o::RET0),
            I::Ex(a, x) => jmp(o::EX, a, 0, x),
            I::St(x, brk, cont) => Ins { op: o::ST, a: 0, b: cont as u16, c: (cont >> 16) as u16, i: brk as i32, t: x, k: 0 },
            I::Mark(a, del) => abc(o::MARK, a, del as R, 0),
            I::Live(a, off) => abi(o::LIVE, a, 0, off as i32),
            I::Rel(a, more) => abc(o::REL, a, more as R, 0),
        })
        .collect();
    for (pc, (op, x)) in ops.iter().zip(&mut ins).enumerate() {
        // Keep both instructions addressable. Fuse only the edge that visits both.
        match *op {
            I::Mov(..) => {
                if let Some(&I::Mov(d, s)) = ops.get(pc + 1) {
                    x.op = o::MOV2;
                    x.c = d;
                    x.i = i32::from(s);
                }
            }
            // Store a fixed value at each index, then add a step and test the bound.
            // Keep the add and branch available for other entries and for counted execution.
            I::StX(arr, idx, val, _) => {
                if let [I::AddL(dst, src, step), I::JLt(test, end, target), ..] = &ops[pc + 1..] {
                    if *target as usize == pc && idx == *dst && idx == *src && idx == *test && ![arr, val, *step, *end].contains(&idx) {
                        x.op = o::STSTRIDE;
                        x.i = i32::from(*step);
                        x.t = u32::from(*end);
                    }
                }
            }
            // A for loop whose first branch skips the current item. The load may not
            // overwrite the counter, bound or array used in the next round.
            I::For(idx, end, start) if (start as usize) < pc => {
                if let [I::LdX(dst, arr, sub, _), I::Jz(test, skip), ..] = &ops[start as usize..pc] {
                    if *skip as usize == pc && *sub == idx && dst == test && ![idx, end, *arr].contains(dst) && idx != end && idx != *arr {
                        x.op = o::FORFILTER;
                    }
                }
            }
            I::JTagNe(a, _, t) if t as usize > pc => {
                if let Some(&I::LdF64(d, b, off)) = ops.get(t as usize) {
                    if a == b && off <= u16::MAX as u32 {
                        x.op = o::JTAGNE64;
                        x.b = d;
                        x.c = off as u16;
                        x.t += 1;
                    }
                }
            }
            _ => {}
        }
        // The counted loop takes a step on each backwards jump.
        let jump = matches!(
            op,
            I::J(_) | I::For(..) | I::Jz(..) | I::Jnz(..) | I::JAndZ(..) | I::JAndNz(..) | I::JEq(..) | I::JNe(..) | I::JLt(..) | I::JLe(..) | I::JGt(..) | I::JGe(..)
                | I::JEqK(..) | I::JNeK(..) | I::JLtK(..) | I::JLeK(..) | I::JGtK(..) | I::JGeK(..) | I::JTagNe(..) | I::JFEq(..) | I::JFNe(..) | I::JFLt(..) | I::JFLe(..)
                | I::JFGt(..) | I::JFGe(..) | I::JFNEq(..) | I::JFNNe(..) | I::JFNLt(..) | I::JFNLe(..) | I::JFNGt(..) | I::JFNGe(..)
        );
        if jump && x.t as usize <= pc {
            x.op += 128;
        }
    }
    ins
}

#[test]
fn array_loops_keep_targets_and_reject_aliases() {
    let store = |arr, val, step, end| lower(&[I::J(3), I::StX(arr, 2, val, KI32), I::AddL(2, 2, step), I::JLt(2, end, 1), I::Ret(2)]);
    let code = store(1, 3, 4, 5);
    assert_eq!((code[0].t, code[1].op, code[1].i, code[1].t), (3, o::STSTRIDE, 4, 5));
    assert_eq!((code[2].op, code[3].op, code[3].t), (o::ADDL, 128 + o::JEQ + 2, 1));
    for args in [(2, 3, 4, 5), (1, 2, 4, 5), (1, 3, 2, 5), (1, 3, 4, 2)] {
        assert_eq!(store(args.0, args.1, args.2, args.3)[1].op, o::STX);
    }
    let code = lower(&[I::StX(1, 2, 3, KU8), I::AddI(2, 2, 4), I::JLt(2, 5, 0), I::Ret(2)]);
    assert_eq!(code[0].op, o::STX);

    let filter = |dst, idx, end, arr, skip| lower(&[I::LdX(dst, arr, idx, KU8), I::Jz(dst, skip), I::Mov(6, idx), I::For(idx, end, 0), I::Ret(6)]);
    let code = filter(1, 2, 3, 4, 3);
    assert_eq!((code[0].op, code[1].op, code[1].t, code[3].op, code[3].t), (o::LDX, o::JZ, 3, 128 + o::FORFILTER, 0));
    for args in [(2, 2, 3, 4, 3), (3, 2, 3, 4, 3), (4, 2, 3, 4, 3), (1, 2, 2, 4, 3), (1, 2, 3, 2, 3), (1, 2, 3, 4, 4)] {
        assert_eq!(filter(args.0, args.1, args.2, args.3, args.4)[3].op, 128 + o::FOR);
    }
}

#[test]
fn fused_ops_keep_jump_targets() {
    // An entry at the second move must still execute just that move.
    let code = lower(&[I::J(2), I::Mov(3, 1), I::Mov(4, 3), I::Ret(4)]);
    assert_eq!(code[0].t, 2);
    assert_eq!((code[1].op, code[1].a, code[1].b, code[1].c, code[1].i), (o::MOV2, 3, 1, 4, 3));
    assert_eq!((code[2].op, code[2].a, code[2].b), (o::MOV, 4, 3));

    // Only the forward edge may skip the load. The offset must fit in c.
    let pair = |base, offset| lower(&[I::JTagNe(2, 1, 2), I::Ret0, I::LdF64(5, base, offset), I::Ret(5)]);
    let code = pair(2, 65535);
    assert_eq!((code[0].op, code[0].b, code[0].c, code[0].t), (o::JTAGNE64, 5, 65535, 3));
    assert_eq!(code[2].op, o::LDF64);
    assert_eq!(pair(3, 8)[0].op, o::JTAGNE);
    assert_eq!(pair(2, 65536)[0].op, o::JTAGNE);
    let code = lower(&[I::LdF64(5, 2, 8), I::JTagNe(2, 1, 0), I::Ret0]);
    assert_eq!(code[1].op, 128 + o::JTAGNE);
}

fn code_of<'x>(c: *const CCode) -> &'x Code {
    unsafe { &*(*c).rust }
}
/// Where the registers of `m` are now.
fn sync(e: &mut Env) {
    let m = unsafe { &mut *e.m };
    e.st = m.stack.as_mut_ptr();
    e.len = m.stack.len();
}
extern "C" fn cb_ex(e: &mut Env, c: *const CCode, idx: u32, base: usize) -> V {
    let m = unsafe { &mut *e.m };
    (m.base, m.depth) = (base, e.depth as usize);
    let v = (code_of(c).exprs[idx as usize])(m);
    sync(e);
    v
}
extern "C" fn cb_stmt(e: &mut Env, c: *const CCode, idx: u32, base: usize) -> i32 {
    let m = unsafe { &mut *e.m };
    (m.base, m.depth) = (base, e.depth as usize);
    let f = (code_of(c).stmts[idx as usize])(m);
    e.ret = m.ret;
    sync(e);
    match f {
        Flow::Next => 0,
        Flow::Break => 1,
        Flow::Continue => 2,
        Flow::Return => 3,
    }
}
extern "C" fn cb_call(e: &mut Env, f: u32, args: usize) -> V {
    let m = unsafe { &mut *e.m };
    m.depth = e.depth as usize;
    let v = m.call_within(f as usize, args);
    sync(e);
    v
}
extern "C" fn cb_refuel(e: &mut Env, line: i64) {
    let m = unsafe { &mut *e.m };
    m.refuel(line);
}
extern "C" fn cb_grow(e: &mut Env, need: usize) {
    let m = unsafe { &mut *e.m };
    if m.stack.len() < need {
        m.stack.resize(need + 256, 0);
    }
    sync(e);
}
extern "C" fn cb_slow(e: &mut Env, c: *const CCode, pc: usize, a: V, b: V) -> V {
    let code = code_of(c);
    let ins = &code.ins[pc];
    let (t, line) = (&code.tys[ins.i as usize], code.lines[pc] as i64);
    let v = match ins.k {
        S_AR => arith(OPS[ins.t as usize], t, a, b, line),
        S_CMP => cmp(OPS[ins.t as usize], t, a, b) as V,
        S_NEG if t.is_float() => fv(-fl(a)),
        S_NEG => norm(t, a.wrapping_neg()),
        _ => {
            fit(t, a, line);
            0
        }
    };
    let _ = e;
    v
}

/// Run a function whose registers start at `m.base`; its value goes to `m.ret`.
pub(super) fn run(m: &mut M, c: &Code) {
    let mut e = Env {
        m,
        codes: m.codes,
        st: m.stack.as_mut_ptr(),
        len: m.stack.len(),
        depth: m.depth as i64,
        ex: cb_ex,
        stmt: cb_stmt,
        call: cb_call,
        grow: cb_grow,
        slow: cb_slow,
        ret: 0,
        fuel: &mut m.fuel,
        refuel: cb_refuel,
        calls: m.calls,
    };
    let (base, depth) = (m.base, m.depth);
    // only a call with limits counts steps: without them bytecode runs as fast as before
    let counted = !m.gauge.is_null();
    let v = unsafe { if counted { fvm_exec_counted(&mut e, &c.c, base) } else { fvm_exec(&mut e, &c.c, base) } };
    let m = unsafe { &mut *e.m };
    // callbacks set m.depth to the depth of the bytecode calls of that moment; this call is back at its own
    (m.base, m.ret, m.depth) = (base, v, depth);
}
