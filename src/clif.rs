//! Fast backend: checked program -> machine code through Cranelift.
//! Used in memory by `fledge run`/`fledge test` and for object files by `fledge build`.
use crate::ast::*;
use crate::cgen::{size, sort_kind};
use cranelift::codegen::ir::{BlockArg, FuncRef};
use cranelift::prelude::*;
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module};
use std::collections::HashMap;

type Sig = (&'static str, &'static [Type], Option<Type>);
const I: Type = types::I64;
const F: Type = types::F64;
#[rustfmt::skip]
pub const RUNTIME: &[Sig] = &[
    ("tn_panic", &[I, I, I, I], None), ("tn_assert_cmp", &[I, I, I], None),
    ("tn_alloc", &[I], Some(I)), ("tn_concat", &[I, I], Some(I)), ("tn_streq", &[I, I], Some(I)),
    ("tn_slice", &[I, I, I, I], Some(I)), ("tn_chr", &[I, I], Some(I)),
    ("tn_str_int", &[I], Some(I)), ("tn_str_float", &[F], Some(I)), ("tn_str_bool", &[I], Some(I)),
    ("tn_print", &[I], None), ("tn_print_int", &[I], None), ("tn_print_float", &[F], None), ("tn_print_bool", &[I], None),
    ("tn_arr_new", &[I, I, I], Some(I)), ("tn_arr_fill", &[I, I, I, I], Some(I)), ("tn_grow", &[I, I], None),
    ("tn_args", &[], Some(I)), ("tn_read_input", &[I], Some(I)), ("tn_read_file", &[I, I], Some(I)),
    ("tn_write_file", &[I, I, I], None), ("tn_file_exists", &[I, I], Some(I)), ("tn_exit", &[I, I], None),
    ("tn_parse_int", &[I, I], Some(I)), ("tn_parse_float", &[I, I], Some(F)), ("tn_is_int", &[I], Some(I)), ("tn_is_float", &[I, I], Some(I)),
    ("tn_strcmp", &[I, I], Some(I)), ("tn_find", &[I, I], Some(I)), ("tn_split", &[I, I, I], Some(I)), ("tn_join", &[I, I], Some(I)),
    ("tn_sort", &[I, I], None), ("tn_sort_by", &[I, I], None),
    ("tn_map_new", &[I], Some(I)), ("tn_map_find", &[I, I, I], Some(I)), ("tn_map_at", &[I, I, I, I], Some(I)),
    ("tn_map_put", &[I, I, I], Some(I)), ("tn_map_del", &[I, I, I], None), ("tn_map_keys", &[I, I], Some(I)),
];

fn ct(t: &Ty) -> Type {
    match t {
        Ty::Float => F,
        Ty::Bool => types::I8,
        _ => I,
    }
}

pub struct Compiled {
    /// Cranelift id per program function (None when skipped)
    pub ids: Vec<Option<FuncId>>,
}

/// Compile everything into `m`. Tests are included only when `tests` is set.
pub fn compile<M: Module>(m: &mut M, p: &Prog, tests: bool) -> Compiled {
    let mut rt = HashMap::new();
    for (n, ps, r) in RUNTIME {
        let mut s = m.make_signature();
        s.params.extend(ps.iter().map(|t| AbiParam::new(*t)));
        s.returns.extend(r.iter().map(|t| AbiParam::new(*t)));
        rt.insert(*n, m.declare_function(n, Linkage::Import, &s).unwrap());
    }
    let ids: Vec<Option<FuncId>> = p
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| {
            if f.is_test && !tests {
                return None;
            }
            let main = f.name == "main" && !f.is_test;
            let name = if main { "fledge_main".to_string() } else { format!("fn{i}") };
            let link = if main { Linkage::Export } else { Linkage::Local };
            Some(m.declare_function(&name, link, &sig(m, f)).unwrap())
        })
        .collect();
    let mut ctx = m.make_context();
    let mut fb = FunctionBuilderContext::new();
    let mut strs = HashMap::new();
    for (i, f) in p.funcs.iter().enumerate() {
        let Some(id) = ids[i] else { continue };
        ctx.func.signature = sig(m, f);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fb);
        let mut g = G { b, m, p, rt: &rt, ids: &ids, strs: &mut strs, refs: HashMap::new(), vars: vec![], loops: vec![] };
        g.func(f);
        let cfg = g.m.target_config();
        g.b.finalize(cfg);
        m.define_function(id, &mut ctx).unwrap_or_else(|e| panic!("internal compiler error in `{}`: {e:?}", f.name));
        m.clear_context(&mut ctx);
    }
    Compiled { ids }
}

fn sig<M: Module>(m: &M, f: &Func) -> Signature {
    let mut s = m.make_signature();
    s.params.extend(f.locals[..f.nparams].iter().map(|t| AbiParam::new(ct(t))));
    if f.ret_ty != Ty::Void {
        s.returns.push(AbiParam::new(ct(&f.ret_ty)));
    }
    s
}

struct G<'a, M: Module> {
    b: FunctionBuilder<'a>,
    m: &'a mut M,
    p: &'a Prog,
    rt: &'a HashMap<&'static str, FuncId>,
    ids: &'a [Option<FuncId>],
    strs: &'a mut HashMap<String, DataId>,
    refs: HashMap<FuncId, FuncRef>,
    vars: Vec<Variable>,
    /// (continue target, break target)
    loops: Vec<(Block, Block)>,
}

impl<M: Module> G<'_, M> {
    fn func(&mut self, f: &Func) {
        let entry = self.b.create_block();
        self.b.append_block_params_for_function_params(entry);
        self.b.switch_to_block(entry);
        self.b.seal_block(entry);
        for t in &f.locals {
            let v = self.b.declare_var(ct(t));
            self.vars.push(v);
        }
        for i in 0..f.nparams {
            let v = self.b.block_params(entry)[i];
            self.b.def_var(self.vars[i], v);
        }
        self.block(&f.body);
        if f.ret_ty == Ty::Void {
            self.b.ins().return_(&[]);
        } else {
            self.b.ins().trap(TrapCode::unwrap_user(1)); // the checker proved this is unreachable
        }
    }
    /// After a terminator: following code is unreachable but still needs a block.
    fn dead(&mut self) {
        let n = self.b.create_block();
        self.b.switch_to_block(n);
        self.b.seal_block(n);
    }
    fn int(&mut self, v: i64) -> Value {
        self.b.ins().iconst(I, v)
    }
    fn fref(&mut self, id: FuncId) -> FuncRef {
        if let Some(r) = self.refs.get(&id) {
            return *r;
        }
        let r = self.m.declare_func_in_func(id, self.b.func);
        self.refs.insert(id, r);
        r
    }
    fn rt(&mut self, n: &str, a: &[Value]) -> Option<Value> {
        let r = self.fref(self.rt[n]);
        let c = self.b.ins().call(r, a);
        self.b.inst_results(c).first().copied()
    }
    fn load(&mut self, t: Type, p: Value, off: i32) -> Value {
        self.b.ins().load(t, MemFlagsData::trusted(), p, off)
    }
    fn store(&mut self, v: Value, p: Value, off: i32) {
        self.b.ins().store(MemFlagsData::trusted(), v, p, off);
    }
    /// Stop with a runtime error when `bad` is true.
    fn guard(&mut self, bad: Value, code: i64, line: usize, a: Option<Value>, b: Option<Value>) {
        let (fail, ok) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(fail);
        self.b.ins().brif(bad, fail, &[], ok, &[]);
        self.b.switch_to_block(fail);
        self.b.seal_block(fail);
        let (c, l, z) = (self.int(code), self.int(line as i64), self.int(0));
        self.rt("tn_panic", &[c, l, a.unwrap_or(z), b.unwrap_or(z)]);
        self.b.ins().trap(TrapCode::unwrap_user(1));
        self.b.switch_to_block(ok);
        self.b.seal_block(ok);
    }
    fn item(&mut self, a: Value, i: Value, t: &Ty, line: usize) -> Value {
        let len = self.load(I, a, 0);
        let bad = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, i, len);
        self.guard(bad, 1, line, Some(i), Some(len));
        self.slot(a, i, t)
    }
    fn slot(&mut self, a: Value, i: Value, t: &Ty) -> Value {
        let data = self.load(I, a, 16);
        let off = if size(t) == 1 { i } else { self.b.ins().ishl_imm_s(i, 3) };
        self.b.ins().iadd(data, off)
    }

    /// Address of the value of a key, which must exist.
    fn map_at(&mut self, m: Value, k: Value, kt: &Ty, line: usize) -> Value {
        let (s, l) = (self.int((*kt == Ty::Str) as i64), self.int(line as i64));
        self.rt("tn_map_at", &[m, k, s, l]).unwrap()
    }
    fn map_put(&mut self, m: Value, k: Value, kt: &Ty, v: Value) {
        let s = self.int((*kt == Ty::Str) as i64);
        let p = self.rt("tn_map_put", &[m, k, s]).unwrap();
        self.store(v, p, 0);
    }

    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.k {
            SK::Let(_, _, _, _, _, e, id) => {
                let v = self.expr(e);
                self.b.def_var(self.vars[*id], v);
            }
            SK::Assign(l, op, r) => {
                let ln = l.sp.line;
                match &l.k {
                    EK::Var(_, id) => {
                        let v = match op {
                            Some(op) => {
                                let old = self.b.use_var(self.vars[*id]);
                                let r = self.expr(r);
                                self.arith(*op, &l.ty, old, r, ln)
                            }
                            None => self.expr(r),
                        };
                        self.b.def_var(self.vars[*id], v);
                    }
                    EK::Field(x, _, _, i) => {
                        let x = self.expr(x);
                        let off = *i as i32 * 8;
                        let v = match op {
                            Some(op) => {
                                let old = self.load(ct(&l.ty), x, off);
                                let r = self.expr(r);
                                self.arith(*op, &l.ty, old, r, ln)
                            }
                            None => self.expr(r),
                        };
                        self.store(v, x, off);
                    }
                    EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                        let m = self.expr(a);
                        let kv = self.expr(k);
                        let Some(op) = op else {
                            let v = self.expr(r);
                            self.map_put(m, kv, &k.ty, v);
                            return;
                        };
                        let mut p = self.map_at(m, kv, &k.ty, ln);
                        let old = self.load(ct(&l.ty), p, 0);
                        let rv = self.expr(r);
                        let v = self.arith(*op, &l.ty, old, rv, ln);
                        if !r.is_simple() {
                            // the map may have changed in between
                            p = self.map_at(m, kv, &k.ty, ln);
                        }
                        self.store(v, p, 0);
                    }
                    EK::Index(a, i) => {
                        let a = self.expr(a);
                        let i = self.expr(i);
                        let v = match op {
                            Some(op) => {
                                let p = self.item(a, i, &l.ty, ln);
                                let old = self.load(ct(&l.ty), p, 0);
                                let simple = r.is_simple();
                                let r = self.expr(r);
                                let v = self.arith(*op, &l.ty, old, r, ln);
                                if simple {
                                    // nothing ran in between, so the array did not move
                                    self.store(v, p, 0);
                                    return;
                                }
                                v
                            }
                            None => self.expr(r),
                        };
                        let p = self.item(a, i, &l.ty, ln);
                        self.store(v, p, 0);
                    }
                    _ => unreachable!(),
                }
            }
            SK::Expr(e) => {
                self.expr_opt(e);
            }
            SK::If(c, x, y) => {
                let c = self.expr(c);
                let (t, e, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().brif(c, t, &[], e, &[]);
                for (blk, body) in [(t, x), (e, y)] {
                    self.b.switch_to_block(blk);
                    self.b.seal_block(blk);
                    self.block(body);
                    self.b.ins().jump(end, &[]);
                }
                self.b.switch_to_block(end);
                self.b.seal_block(end);
            }
            SK::While(c, body) => {
                let (head, inner, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let c = self.expr(c);
                self.b.ins().brif(c, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                self.loops.push((head, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(head, &[]);
                self.b.seal_block(head);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
            }
            SK::For(_, _, a, z, body, id) => {
                let a = self.expr(a);
                let z = self.expr(z);
                let var = self.vars[*id];
                self.b.def_var(var, a);
                let (head, inner, next, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let i = self.b.use_var(var);
                let c = self.b.ins().icmp(IntCC::SignedLessThan, i, z);
                self.b.ins().brif(c, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                self.loops.push((next, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(next, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
                let i = self.b.use_var(var);
                let i = self.b.ins().iadd_imm_s(i, 1);
                self.b.def_var(var, i);
                self.b.ins().jump(head, &[]);
                self.b.seal_block(head);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
            }
            SK::Each(_, _, a, body, id) => {
                let x = self.expr(a);
                let i = self.b.declare_var(I);
                let z = self.int(0);
                self.b.def_var(i, z);
                let (head, inner, next, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let iv = self.b.use_var(i);
                let len = self.load(I, x, 0); // again on every round: the body may push
                let c = self.b.ins().icmp(IntCC::SignedLessThan, iv, len);
                self.b.ins().brif(c, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                let v = match &a.ty {
                    Ty::Arr(t) => {
                        let p = self.slot(x, iv, t);
                        self.load(ct(t), p, 0)
                    }
                    _ => {
                        let p = self.b.ins().iadd(x, iv);
                        self.b.ins().uload8(I, MemFlagsData::trusted(), p, 8)
                    }
                };
                self.b.def_var(self.vars[*id], v);
                self.loops.push((next, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(next, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
                let iv = self.b.use_var(i);
                let iv = self.b.ins().iadd_imm_s(iv, 1);
                self.b.def_var(i, iv);
                self.b.ins().jump(head, &[]);
                self.b.seal_block(head);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
            }
            SK::Return(e) => {
                match e {
                    Some(e) => {
                        let v = self.expr(e);
                        self.b.ins().return_(&[v]);
                    }
                    None => {
                        self.b.ins().return_(&[]);
                    }
                }
                self.dead();
            }
            SK::Break | SK::Continue => {
                let (c, b) = *self.loops.last().unwrap();
                self.b.ins().jump(if matches!(s.k, SK::Break) { b } else { c }, &[]);
                self.dead();
            }
            SK::Assert(e) => {
                let ln = s.sp.line;
                if let EK::Bin(op, l, r) = &e.k {
                    if op.is_cmp() {
                        let (a, b) = (self.expr(l), self.expr(r));
                        let c = self.cmp(*op, &l.ty, a, b);
                        let (fail, ok) = (self.b.create_block(), self.b.create_block());
                        self.b.set_cold_block(fail);
                        self.b.ins().brif(c, ok, &[], fail, &[]);
                        self.b.switch_to_block(fail);
                        self.b.seal_block(fail);
                        let (a, b) = (self.to_str(&l.ty, a), self.to_str(&l.ty, b));
                        let l = self.int(ln as i64);
                        self.rt("tn_assert_cmp", &[l, a, b]);
                        self.b.ins().trap(TrapCode::unwrap_user(1));
                        self.b.switch_to_block(ok);
                        self.b.seal_block(ok);
                        return;
                    }
                }
                let c = self.expr(e);
                let bad = self.b.ins().icmp_imm_s(IntCC::Equal, c, 0);
                self.guard(bad, 8, ln, None, None);
            }
        }
    }

    fn to_str(&mut self, t: &Ty, v: Value) -> Value {
        match t {
            Ty::Int => self.rt("tn_str_int", &[v]).unwrap(),
            Ty::Float => self.rt("tn_str_float", &[v]).unwrap(),
            Ty::Bool => {
                let v = self.b.ins().uextend(I, v);
                self.rt("tn_str_bool", &[v]).unwrap()
            }
            _ => v,
        }
    }
    fn cmp(&mut self, op: Op, t: &Ty, a: Value, b: Value) -> Value {
        match t {
            Ty::Str if !matches!(op, Op::Eq | Op::Ne) => {
                let r = self.rt("tn_strcmp", &[a, b]).unwrap();
                let z = self.int(0);
                self.cmp(op, &Ty::Int, r, z)
            }
            Ty::Str => {
                let r = self.rt("tn_streq", &[a, b]).unwrap();
                self.b.ins().icmp_imm_s(if op == Op::Eq { IntCC::NotEqual } else { IntCC::Equal }, r, 0)
            }
            Ty::Float => {
                let c = match op {
                    Op::Eq => FloatCC::Equal,
                    Op::Ne => FloatCC::NotEqual,
                    Op::Lt => FloatCC::LessThan,
                    Op::Le => FloatCC::LessThanOrEqual,
                    Op::Gt => FloatCC::GreaterThan,
                    _ => FloatCC::GreaterThanOrEqual,
                };
                self.b.ins().fcmp(c, a, b)
            }
            _ => {
                let c = match op {
                    Op::Eq => IntCC::Equal,
                    Op::Ne => IntCC::NotEqual,
                    Op::Lt => IntCC::SignedLessThan,
                    Op::Le => IntCC::SignedLessThanOrEqual,
                    Op::Gt => IntCC::SignedGreaterThan,
                    _ => IntCC::SignedGreaterThanOrEqual,
                };
                self.b.ins().icmp(c, a, b)
            }
        }
    }
    fn arith(&mut self, op: Op, t: &Ty, a: Value, b: Value, ln: usize) -> Value {
        match t {
            Ty::Str => return self.rt("tn_concat", &[a, b]).unwrap(),
            Ty::Float => {
                let i = self.b.ins();
                return match op {
                    Op::Add => i.fadd(a, b),
                    Op::Sub => i.fsub(a, b),
                    Op::Mul => i.fmul(a, b),
                    _ => i.fdiv(a, b),
                };
            }
            _ => {}
        }
        if matches!(op, Op::Div | Op::Rem) {
            let z = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
            self.guard(z, 2, ln, None, None);
            let m = self.b.ins().icmp_imm_s(IntCC::Equal, b, -1);
            let n = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
            let o = self.b.ins().band(m, n);
            self.guard(o, 3, ln, None, None);
        }
        let i = self.b.ins();
        match op {
            Op::Add => i.iadd(a, b),
            Op::Sub => i.isub(a, b),
            Op::Mul => i.imul(a, b),
            Op::Div => i.sdiv(a, b),
            Op::Rem => i.srem(a, b),
            Op::BitAnd => i.band(a, b),
            Op::BitOr => i.bor(a, b),
            Op::BitXor => i.bxor(a, b),
            Op::Shl => i.ishl(a, b),
            Op::Shr => i.sshr(a, b),
            _ => unreachable!(),
        }
    }

    fn expr(&mut self, e: &Expr) -> Value {
        self.expr_opt(e).expect("value")
    }
    fn expr_opt(&mut self, e: &Expr) -> Option<Value> {
        let ln = e.sp.line;
        Some(match &e.k {
            EK::Int(v) => self.int(*v),
            EK::Float(v) => self.b.ins().f64const(*v),
            EK::Bool(v) => self.b.ins().iconst(types::I8, *v as i64),
            EK::Str(s) => {
                let id = match self.strs.get(s) {
                    Some(id) => *id,
                    None => {
                        let id = self.m.declare_anonymous_data(false, false).unwrap();
                        let mut d = DataDescription::new();
                        let mut v = (s.len() as i64).to_ne_bytes().to_vec();
                        v.extend(s.bytes());
                        d.define(v.into());
                        d.set_align(8);
                        self.m.define_data(id, &d).unwrap();
                        self.strs.insert(s.clone(), id);
                        id
                    }
                };
                let g = self.m.declare_data_in_func(id, self.b.func);
                self.b.ins().symbol_value(I, g)
            }
            EK::Var(_, id) => self.b.use_var(self.vars[*id]),
            EK::Neg(x) => {
                let v = self.expr(x);
                if x.ty == Ty::Float { self.b.ins().fneg(v) } else { self.b.ins().ineg(v) }
            }
            EK::Not(x) => {
                let v = self.expr(x);
                self.b.ins().icmp_imm_s(IntCC::Equal, v, 0)
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                let (rhs, end) = (self.b.create_block(), self.b.create_block());
                let out = self.b.append_block_param(end, types::I8);
                if *op == Op::And {
                    self.b.ins().brif(l, rhs, &[], end, &[BlockArg::from(l)]);
                } else {
                    self.b.ins().brif(l, end, &[BlockArg::from(l)], rhs, &[]);
                }
                self.b.switch_to_block(rhs);
                self.b.seal_block(rhs);
                let r = self.expr(r);
                self.b.ins().jump(end, &[BlockArg::from(r)]);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                out
            }
            EK::Bin(op, l, r) => {
                let a = self.expr(l);
                let b = self.expr(r);
                if op.is_cmp() { self.cmp(*op, &l.ty, a, b) } else { self.arith(*op, &e.ty, a, b, ln) }
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let a = self.expr(a);
                let i = self.expr(i);
                let len = self.load(I, a, 0);
                let bad = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, i, len);
                self.guard(bad, 1, ln, Some(i), Some(len));
                let p = self.b.ins().iadd(a, i);
                self.b.ins().uload8(I, MemFlagsData::trusted(), p, 8)
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let p = self.map_at(m, kv, &k.ty, ln);
                self.load(ct(&e.ty), p, 0)
            }
            EK::Map(v) => {
                let Ty::Map(kt, _) = &e.ty else { unreachable!() };
                let vs: Vec<(Value, Value)> = v.iter().map(|(k, x)| (self.expr(k), self.expr(x))).collect();
                let n = self.int(vs.len() as i64);
                let m = self.rt("tn_map_new", &[n]).unwrap();
                for (k, x) in vs {
                    self.map_put(m, k, kt, x);
                }
                m
            }
            EK::Func(f) => {
                let r = self.fref(self.ids[*f].unwrap());
                self.b.ins().func_addr(I, r)
            }
            EK::Inv(_) => unreachable!(),
            EK::Index(a, i) => {
                let a = self.expr(a);
                let i = self.expr(i);
                let p = self.item(a, i, &e.ty, ln);
                self.load(ct(&e.ty), p, 0)
            }
            EK::Field(x, _, _, i) => {
                let x = self.expr(x);
                self.load(ct(&e.ty), x, *i as i32 * 8)
            }
            EK::Array(v) => {
                let vs: Vec<Value> = v.iter().map(|x| self.expr(x)).collect();
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                let (n, s, l) = (self.int(vs.len() as i64), self.int(size(t)), self.int(ln as i64));
                let a = self.rt("tn_arr_new", &[n, s, l]).unwrap();
                if !vs.is_empty() {
                    let d = self.load(I, a, 16);
                    for (i, v) in vs.iter().enumerate() {
                        self.store(*v, d, (i as i64 * size(t)) as i32);
                    }
                }
                a
            }
            EK::Struct(_, inits) => {
                let vs: Vec<(usize, Value)> = inits.iter().map(|i| (i.idx, self.expr(&i.val))).collect();
                let n = self.int(8 * vs.len().max(1) as i64);
                let p = self.rt("tn_alloc", &[n]).unwrap();
                for (i, v) in vs {
                    self.store(v, p, i as i32 * 8);
                }
                p
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                let a: Vec<Value> = args.iter().map(|x| self.expr(x)).collect();
                let r = self.fref(self.ids[*f].unwrap());
                let c = self.b.ins().call(r, &a);
                return self.b.inst_results(c).first().copied();
            }
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                let a: Vec<Value> = args.iter().map(|x| self.expr(x)).collect();
                return self.builtin(*b, args, &a, &e.ty, ln);
            }
            EK::Call(..) => unreachable!(),
        })
    }

    fn builtin(&mut self, b: B, args: &[Expr], a: &[Value], ty: &Ty, ln: usize) -> Option<Value> {
        let _ = self.p;
        Some(match b {
            B::Print => {
                let (f, v) = match args[0].ty {
                    Ty::Int => ("tn_print_int", a[0]),
                    Ty::Float => ("tn_print_float", a[0]),
                    Ty::Bool => ("tn_print_bool", self.b.ins().uextend(I, a[0])),
                    _ => ("tn_print", a[0]),
                };
                return self.rt(f, &[v]);
            }
            B::Str => self.to_str(&args[0].ty, a[0]),
            B::Len => self.load(I, a[0], 0),
            B::Push => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let x = a[0];
                let len = self.load(I, x, 0);
                let cap = self.load(I, x, 8);
                let (grow, ok) = (self.b.create_block(), self.b.create_block());
                self.b.set_cold_block(grow);
                let full = self.b.ins().icmp(IntCC::Equal, len, cap);
                self.b.ins().brif(full, grow, &[], ok, &[]);
                self.b.switch_to_block(grow);
                self.b.seal_block(grow);
                let s = self.int(size(t));
                self.rt("tn_grow", &[x, s]);
                self.b.ins().jump(ok, &[]);
                self.b.switch_to_block(ok);
                self.b.seal_block(ok);
                let p = self.slot(x, len, t);
                self.store(a[1], p, 0);
                let n = self.b.ins().iadd_imm_s(len, 1);
                self.store(n, x, 0);
                return None;
            }
            B::Pop => {
                let len = self.load(I, a[0], 0);
                let bad = self.b.ins().icmp_imm_s(IntCC::Equal, len, 0);
                self.guard(bad, 4, ln, None, None);
                let n = self.b.ins().iadd_imm_s(len, -1);
                self.store(n, a[0], 0);
                let p = self.slot(a[0], n, ty);
                self.load(ct(ty), p, 0)
            }
            B::Array => {
                let Ty::Arr(t) = ty else { unreachable!() };
                let bits = match **t {
                    Ty::Float => self.b.ins().bitcast(I, MemFlagsData::new(), a[1]),
                    Ty::Bool => self.b.ins().uextend(I, a[1]),
                    _ => a[1],
                };
                let (s, l) = (self.int(size(t)), self.int(ln as i64));
                self.rt("tn_arr_fill", &[a[0], bits, s, l]).unwrap()
            }
            B::Int if args[0].ty == Ty::Float => self.b.ins().fcvt_to_sint_sat(I, a[0]),
            B::Float if args[0].ty == Ty::Int => self.b.ins().fcvt_from_sint(F, a[0]),
            B::Int | B::Float if args[0].ty == Ty::Str => {
                let l = self.int(ln as i64);
                self.rt(if b == B::Int { "tn_parse_int" } else { "tn_parse_float" }, &[a[0], l]).unwrap()
            }
            B::Int | B::Float => a[0],
            B::Sqrt => self.b.ins().sqrt(a[0]),
            B::Floor => self.b.ins().floor(a[0]),
            B::Slice => {
                let l = self.int(ln as i64);
                self.rt("tn_slice", &[a[0], a[1], a[2], l]).unwrap()
            }
            B::Chr => {
                let l = self.int(ln as i64);
                self.rt("tn_chr", &[a[0], l]).unwrap()
            }
            B::Args => self.rt("tn_args", &[]).unwrap(),
            B::ReadInput => {
                let l = self.int(ln as i64);
                self.rt("tn_read_input", &[l]).unwrap()
            }
            B::ReadFile => {
                let l = self.int(ln as i64);
                self.rt("tn_read_file", &[a[0], l]).unwrap()
            }
            B::FileExists | B::IsInt | B::IsFloat => {
                let l = self.int(ln as i64);
                let r = match b {
                    B::FileExists => self.rt("tn_file_exists", &[a[0], l]),
                    B::IsInt => self.rt("tn_is_int", &[a[0]]),
                    _ => self.rt("tn_is_float", &[a[0], l]),
                };
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r.unwrap(), 0)
            }
            B::WriteFile => {
                let l = self.int(ln as i64);
                return self.rt("tn_write_file", &[a[0], a[1], l]);
            }
            B::Exit => {
                let l = self.int(ln as i64);
                return self.rt("tn_exit", &[a[0], l]);
            }
            B::Abs => if *ty == Ty::Float { self.b.ins().fabs(a[0]) } else { self.b.ins().iabs(a[0]) },
            B::Min | B::Max => {
                let c = self.cmp(if b == B::Min { Op::Lt } else { Op::Gt }, ty, a[1], a[0]);
                self.b.ins().select(c, a[1], a[0])
            }
            B::Sort => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let k = self.int(sort_kind(t));
                return self.rt("tn_sort", &[a[0], k]);
            }
            B::SortBy => return self.rt("tn_sort_by", a),
            B::Split => {
                let l = self.int(ln as i64);
                self.rt("tn_split", &[a[0], a[1], l]).unwrap()
            }
            B::Join => self.rt("tn_join", a).unwrap(),
            B::Find => self.rt("tn_find", a).unwrap(),
            B::Has | B::Get | B::Remove => {
                let s = self.int((args[1].ty == Ty::Str) as i64);
                if b == B::Remove {
                    return self.rt("tn_map_del", &[a[0], a[1], s]);
                }
                let p = self.rt("tn_map_find", &[a[0], a[1], s]).unwrap();
                if b == B::Has {
                    return Some(self.b.ins().icmp_imm_s(IntCC::NotEqual, p, 0));
                }
                let (hit, end) = (self.b.create_block(), self.b.create_block());
                let out = self.b.append_block_param(end, ct(ty));
                self.b.ins().brif(p, hit, &[], end, &[BlockArg::from(a[2])]);
                self.b.switch_to_block(hit);
                self.b.seal_block(hit);
                let v = self.load(ct(ty), p, 0);
                self.b.ins().jump(end, &[BlockArg::from(v)]);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                out
            }
            B::Keys => {
                let l = self.int(ln as i64);
                self.rt("tn_map_keys", &[a[0], l]).unwrap()
            }
        })
    }
}
