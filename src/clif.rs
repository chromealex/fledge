//! Fast backend: checked program -> machine code through Cranelift.
//! Used in memory by `fledge run`/`fledge test` and for object files by `fledge build`.
use crate::ast::*;
use crate::cgen::{fold_op, key_str, text_type};
use crate::own::{self, Keep, Target};
use crate::fast::{self, appended, chain, fresh_text, growing, only_reads, scalar, Facts};
use cranelift::codegen::ir::{
    AliasRegion, AliasRegionData, BlockArg, ExtFuncData, ExternalName, FuncRef, GlobalValue, InstructionData, Opcode, SourceLoc,
    UserExternalName,
};
use cranelift::codegen::{isa::TargetIsa, Context};
use cranelift::frontend::Switch;
use cranelift::prelude::*;
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, ModuleDeclarations, ModuleReloc, ModuleRelocTarget};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

type Sig = (&'static str, &'static [Type], Option<Type>);
const I: Type = types::I64;
const F: Type = types::F64;
const W: Type = types::I128;
const F4: Type = types::F32;
#[rustfmt::skip]
pub const RUNTIME: &[Sig] = &[
    ("tn_panic", &[I, I, I, I], None), ("tn_assert_cmp", &[I, I, I], None),
    ("tn_alloc", &[I], Some(I)), ("tn_concat", &[I, I], Some(I)), ("tn_streq", &[I, I], Some(I)),
    ("tn_slice", &[I, I, I, I], Some(I)), ("tn_chr", &[I, I], Some(I)), ("tn_hash64", &[I, I], Some(I)),
    ("tn_str_int", &[I], Some(I)), ("tn_str_u64", &[I], Some(I)), ("tn_print_u64", &[I], None), ("tn_str_float", &[F], Some(I)), ("tn_str_f32", &[F4], Some(I)), ("tn_print_f32", &[F4], None), ("tn_parse_f32", &[I, I], Some(F4)), ("tn_i128_f32", &[W], Some(F4)), ("tn_u128_f32", &[W], Some(F4)), ("tn_str_bool", &[I], Some(I)), ("tn_str_bytes", &[I], Some(I)), ("tn_name", &[I, I], Some(I)),
    ("tn_print", &[I], None), ("tn_print_int", &[I], None), ("tn_print_float", &[F], None), ("tn_print_bool", &[I], None),
    ("tn_arr_new", &[I, I, I], Some(I)), ("tn_arr_fill", &[I, I, I, I], Some(I)), ("tn_grow", &[I, I], None),
    ("tn_args", &[], Some(I)), ("tn_globals", &[I], Some(I)), ("tn_read_input", &[I], Some(I)), ("tn_read_file", &[I, I], Some(I)),
    ("tn_write_file", &[I, I, I], None), ("tn_file_exists", &[I, I], Some(I)), ("tn_snap", &[I, I, I, I], None), ("tn_exit", &[I, I], None), ("tn_unhandled", &[I, I], None), ("tn_contract", &[I, I, I], None),
    ("tn_parse_int", &[I, I, I], Some(I)), ("tn_parse_float", &[I, I], Some(F)), ("tn_is_int", &[I, I], Some(I)), ("tn_is_float", &[I, I], Some(I)),
    ("tn_strcmp", &[I, I], Some(I)), ("tn_find", &[I, I], Some(I)), ("tn_split", &[I, I, I], Some(I)), ("tn_join", &[I, I], Some(I)),
    ("tn_sort", &[I, I], None), ("tn_sort_by", &[I, I, I], None),
    ("tn_map_new", &[I], Some(I)), ("tn_map_find", &[I, I, I], Some(I)), ("tn_map_at", &[I, I, I, I], Some(I)),
    ("tn_map_put", &[I, I, I], Some(I)), ("tn_map_put_made", &[I, I, I], Some(I)), ("tn_map_put_done", &[I, I, I], None), ("tn_map_del", &[I, I, I], None), ("tn_map_keys", &[I, I, I], Some(I)),
    ("tn_over_i128", &[W, W, I, I], Some(W)), ("tn_over_u128", &[W, W, I, I], Some(W)),
    ("tn_div_i128", &[W, W, I, I], Some(W)), ("tn_div_u128", &[W, W, I, I], Some(W)), ("tn_i128_f", &[W], Some(F)), ("tn_u128_f", &[W], Some(F)),
    ("tn_str_i128", &[W], Some(I)), ("tn_str_u128", &[W], Some(I)), ("tn_no_fit", &[W, I, I, I], None), ("tn_box", &[W], Some(I)),
    ("tn_parse_i128", &[I, I], Some(W)), ("tn_parse_u128", &[I, I], Some(W)), ("tn_f2i128", &[F], Some(W)), ("tn_f2u128", &[F], Some(W)),
    ("tn_fold_i128", &[I, I, I], Some(W)), ("tn_fold_u128", &[I, I, I], Some(W)), ("tn_index_i128", &[I, W], Some(I)),
    ("tn_fold", &[I, I, I, I], Some(I)), ("tn_range", &[I, I, I], Some(I)), ("tn_reverse", &[I, I], None),
    ("tn_unique", &[I, I, I], Some(I)), ("tn_index", &[I, I, I], Some(I)), ("tn_replace", &[I, I, I, I], Some(I)), ("tn_strip", &[I], Some(I)),
    ("tn_case", &[I, I], Some(I)), ("tn_starts", &[I, I], Some(I)), ("tn_ends", &[I, I], Some(I)),
    ("tn_arr_copy", &[I, I, I], Some(I)), ("tn_map_copy", &[I, I], Some(I)), ("tn_map_own", &[I, I], Some(I)), ("tn_map_put_box", &[I, I, I, I, I, I], Some(I)), ("tn_sort_keys", &[I, I, I, I], None),
    ("tn_concat_n", &[I, I], Some(I)), ("tn_append", &[I, I, I], Some(I)), ("tn_mark", &[], Some(I)), ("tn_release", &[I], None),
    ("tn_sorter_new", &[I, I], Some(I)), ("tn_sorter_next", &[I, I], Some(I)),
    ("tn_cstr", &[I], Some(I)), ("tn_cstr_in", &[I, I], Some(I)), ("tn_cstr_at", &[I, I, I], Some(I)), ("tn_cstr_reset", &[], None), ("tn_from_cstr", &[I], Some(I)),
    ("tn_arr_slice", &[I, I, I, I, I, I], Some(I)), ("tn_insert", &[I, I, I, I], Some(I)), ("tn_remove_at", &[I, I, I], None),
    ("tn_side_enter", &[I], None), ("tn_side_exit", &[I], None), ("tn_side_drop", &[I], None), ("tn_use", &[I], None), ("tn_unuse", &[I], None),
    ("tn_keep_str", &[I, I], Some(I)), ("tn_append_in", &[I, I, I, I], Some(I)), ("tn_grow_in", &[I, I, I], None),
    ("tn_map_put_in", &[I, I, I, I], Some(I)), ("tn_side_enter_f", &[I], None), ("tn_side_enter_ks", &[I, I, I], None), ("tn_side_round", &[I], None), ("tn_drop_in", &[I, I, I], None), ("tn_map_del_drop", &[I, I, I, I, I], None), ("tn_map_put_ks", &[I, I, I, I, I, I], Some(I)), ("tn_map_del_ks", &[I, I, I, I, I, I], None),
    ("tn_keep_new", &[I, I], Some(I)), ("tn_keep_ks", &[I, I], Some(I)), ("tn_keep_made", &[I, I, I], Some(I)), ("tn_map_put_drop", &[I, I, I, I, I], Some(I)), ("tn_map_new_in", &[I], Some(I)), ("tn_set_in", &[I, I, I, I], Some(I)), ("tn_alloc_in", &[I, I], Some(I)), ("tn_arr_new_in", &[I, I, I, I], Some(I)),
    ("tn_conc", &[I, I, I, I, I], Some(I)), ("tn_objc_pool", &[], None), ("tn_objc_loop", &[], Some(I)), ("tn_objc_round", &[I, I], None), ("tn_objc_take", &[I, I], Some(I)), ("tn_cb_frees", &[I], None), ("tn_cb_hold", &[I, I], None), ("tn_cb_began", &[I], None), ("tn_keep_obj", &[I, I], Some(I)), ("tn_keep_handle", &[I, I], Some(I)),
    ("tn_ks_take", &[], Some(I)), ("tn_ks_set", &[I], None), ("tn_ksd_take", &[], Some(I)), ("tn_ks_set_d", &[I], None), ("tn_ks_pass", &[I, I], None), ("tn_drop_ks", &[I, I, I, I], None), ("tn_drop_rest", &[I, I, I, I, I], None), ("tn_drop_unless", &[I, I], None), ("tn_split_next", &[I, I, I, I], Some(I)), ("tn_split_count", &[I, I, I], Some(I)), ("tn_drop_text", &[I], None), ("tn_strip_own", &[I], Some(I)), ("tn_case_own", &[I, I], Some(I)),
    ("tn_del_in", &[], Some(I)), ("tn_del_out", &[I], None), ("tn_del_round", &[I], None), ("tn_del_new", &[I, I, I], Some(I)),
    ("tn_del", &[I, I, I, I], None), ("tn_del_all", &[I, I, I, I, I], None), ("tn_del_opt", &[I, I, I, I], None), ("tn_some", &[I, I, I], Some(I)),
    ("tn_del_arr", &[I, I, I, I], None), ("tn_del_map", &[I, I, I, I], None), ("tn_del_box", &[I, I], Some(I)), ("tn_del_boxes", &[I, I], Some(I)), ("tn_del_alive", &[I, I, I], None), ("tn_del_arr_new", &[I, I, I, I, I], Some(I)), ("tn_del_arr_fill", &[I, I, I, I, I], Some(I)), ("tn_del_map_new", &[I, I, I], Some(I)),
    ("tn_tr_enter", &[I], Some(I)), ("tn_tr_set", &[I], None), ("tn_tr_line", &[I], None),
];

/// A runtime function that takes or returns an i128.
pub fn wide(n: &str) -> bool {
    RUNTIME.iter().any(|(m, ps, r)| *m == n && (ps.contains(&W) || *r == Some(W)))
}

fn ct(t: &Ty) -> Type {
    match t {
        Ty::Float => F,
        Ty::F32 => F4,
        Ty::Bool | Ty::Enum(_, 1) => types::I8,
        Ty::Enum(_, 2) => types::I16,
        Ty::Int | Ty::Enum(_, 4) => types::I32,
        Ty::I128 | Ty::U128 => W,
        _ => I,
    }
}

pub struct Compiled {
    /// Cranelift id per program function (None when skipped)
    pub ids: Vec<Option<FuncId>>,
    /// table for `tn_set_traps`
    pub traps: DataId,
}

/// Everything the code generator reads. Shared by all worker threads.
struct Env<'a> {
    isa: &'a dyn TargetIsa,
    decls: &'a ModuleDeclarations,
    rt: HashMap<&'static str, FuncId>,
    /// Windows: runtime functions with an i128 have other signatures, see compile()
    win: bool,
    ids: &'a [Option<FuncId>],
    /// the C function of each `extern fn`
    ext: &'a [Option<FuncId>],
    /// The standard modules whose libm imports have known semantics.
    std: Vec<bool>,
    facts: &'a Facts,
    /// bodies of functions that calls inline (see `bodies`), and the program function of each FuncId
    inl: Vec<Option<cranelift::codegen::ir::Function>>,
    by_id: HashMap<u32, usize>,
    /// for `random`: the state of the generator, fdg_random_start and fdg_random_again (see `random`)
    rnd: Option<(DataId, FuncId, FuncId, DataId, FuncId)>,
    /// embedded programs: the address of two flags (interrupted, out of time) that loops check, and of the
    /// function that stops the call; (0, 0) for others
    poll: (usize, usize),
    /// `fledge run --hot` (src/hot.rs): the address of a table with the code of each function, through which
    /// calls go, so that a reload can replace functions. None: direct calls.
    hot: Option<usize>,
    /// tn_call_line of src/runtime.c: the line of a call of a function with `requires` (src/contracts.rs)
    call_line: DataId,
}

/// Machine code of one function, ready to be placed in a module.
struct Code<'a> {
    bytes: Vec<u8>,
    align: u64,
    relocs: Vec<ModuleReloc>,
    /// Literals in order of first use. Relocations name them by position, in namespace `DATA`.
    data: Vec<Lit<'a>>,
    /// where the code can stop: offset, then line and error code
    traps: Vec<(u32, u32)>,
}
/// Constant data in memory.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lit<'a> {
    Str(&'a str),
    /// a variant without values, of an enum in which others have some
    Tag(usize),
    /// a function value without captures: the address of a function
    Fn(usize),
    /// the shape of what a store frees (own::shape)
    Shape(&'a [i32]),
    /// the selector of an Objective-C method name, found on first use (`objc.sel("name")`, see modules.rs)
    Sel(&'a str),
}
/// A shape for `Lit::Shape`, kept for as long as the compiler runs: there are few of them.
fn shape_lit(v: &[i32]) -> &'static [i32] {
    static ALL: std::sync::Mutex<Vec<&'static [i32]>> = std::sync::Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap();
    if let Some(s) = all.iter().find(|s| **s == v) {
        return s;
    }
    let s: &'static [i32] = Box::leak(v.to_vec().into_boxed_slice());
    all.push(s);
    s
}
/// Cranelift uses namespace 0 for functions and 1 for data.
const DATA: u32 = 2;
/// Code of an int overflow, for `stop`. Others are the number of the error.
const OVERFLOW: u8 = 217;

/// Below this many functions, starting threads costs more than it saves; each thread gets this many at least.
const MIN_PARALLEL: usize = 16;

/// Compile everything into `m`. Tests are included only when `tests` is set. `hot`: see `Env::hot`. The functions
/// in `outside` are declared but not defined: the caller defines them (host functions of an embedded program,
/// embed_jit.rs). `poll`: see `Env::poll`.
pub fn compile<M: Module>(m: &mut M, p: &Prog, tests: bool, hot: Option<usize>, outside: &[usize], poll: (usize, usize)) -> Compiled {
    let mut rt = HashMap::new();
    let win = m.isa().default_call_conv() == cranelift::codegen::isa::CallConv::WindowsFastcall;
    for (n, ps, r) in RUNTIME {
        let mut s = m.make_signature();
        if win && wide(n) {
            // Windows: C passes and returns an i128 in its own way, so these functions take it as two halves,
            // and return it through a pointer, the first parameter (the functions that end in _w in runtime.c)
            s.params.extend((*r == Some(W)).then(|| AbiParam::new(I)));
            s.params.extend(ps.iter().flat_map(|t| if *t == W { vec![AbiParam::new(I); 2] } else { vec![AbiParam::new(*t)] }));
            s.returns.extend(r.iter().filter(|t| **t != W).map(|t| AbiParam::new(*t)));
            rt.insert(*n, m.declare_function(&format!("{n}_w"), Linkage::Import, &s).unwrap());
            continue;
        }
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
            Some(m.declare_function(&name, link, &sig(m.isa(), p, f)).unwrap())
        })
        .collect();
    // one import per C name; an `extern fn` that gives the same C function other types (objc_msgSend) calls it
    // through its address with its own signature (see c_call)
    let mut syms: HashMap<&str, FuncId> = HashMap::new();
    let ext: Vec<Option<FuncId>> = p
        .funcs
        .iter()
        .map(|f| {
            let x = f.ext.as_ref()?;
            if let Some(id) = syms.get(x.sym.as_str()) {
                return Some(*id);
            }
            let id = m.declare_function(&x.sym, Linkage::Import, &c_sig(m.isa(), x)).unwrap();
            syms.insert(&x.sym, id);
            Some(id)
        })
        .collect();
    let facts = Facts::new(p).closed_calls(p, hot.is_none());
    let by_id = ids.iter().enumerate().filter_map(|(i, id)| Some((id.as_ref()?.as_u32(), i))).collect();
    let uses = p.funcs.iter().any(|f| f.ext.as_ref().is_some_and(|x| x.sym == "fdg_random_bits"));
    let rnd = uses.then(|| {
        let s = m.declare_data("fdg_random_s", Linkage::Import, true, false).unwrap();
        let mut sig = m.make_signature();
        sig.params.extend([AbiParam::new(I); 3]);
        sig.returns.push(AbiParam::new(I));
        let start = m.declare_function("fdg_random_start", Linkage::Import, &m.make_signature()).unwrap();
        let on = m.declare_data("fdg_random_on", Linkage::Import, true, false).unwrap();
        let mut sig1 = m.make_signature();
        sig1.returns.push(AbiParam::new(I));
        let state = m.declare_function("fdg_random_state", Linkage::Import, &sig1).unwrap();
        (s, start, m.declare_function("fdg_random_again", Linkage::Import, &sig).unwrap(), on, state)
    });
    let call_line = m.declare_data("tn_call_line", Linkage::Import, true, false).unwrap();
    let mut env = Env { isa: m.isa(), decls: m.declarations(), rt, win, ids: &ids, ext: &ext, std: crate::inline::in_std(p), facts: &facts, inl: vec![], by_id, rnd, hot, poll, call_line };
    env.inl = bodies(p, &env);
    let mut codes = generate(p, &env);
    codes.retain(|c| !outside.contains(&c.0));

    // The module is filled on one thread and in source order, so the output does not depend on timing.
    let mut lits: HashMap<Lit, DataId> = HashMap::new();
    let mut traps: Vec<(FuncId, Vec<(u32, u32)>)> = vec![];
    for (i, mut code) in codes {
        let data: Vec<DataId> = code.data.iter().map(|l| *lits.entry(*l).or_insert_with(|| define(m, *l, &ids))).collect();
        for r in &mut code.relocs {
            if let ModuleRelocTarget::User { namespace: DATA, index } = r.name {
                r.name = data[index as usize].into();
            }
        }
        m.define_function_bytes(ids[i].unwrap(), code.align, &code.bytes, &code.relocs).unwrap();
        if !code.traps.is_empty() {
            traps.push((ids[i].unwrap(), code.traps));
        }
    }
    Compiled { ids, traps: trap_table(m, &traps) }
}

/// The table of all traps: the number of functions; address, number of traps and first trap of each function;
/// then all traps as in `Code`. Read by `tn_trap` in runtime.c.
fn trap_table<M: Module>(m: &mut M, all: &[(FuncId, Vec<(u32, u32)>)]) -> DataId {
    let id = m.declare_anonymous_data(false, false).unwrap();
    let mut d = DataDescription::new();
    let mut v = (all.len() as u64).to_ne_bytes().to_vec();
    let mut first = 0;
    for (_, t) in all {
        v.extend([0; 8]); // filled in by the relocation below
        v.extend((t.len() as u32).to_ne_bytes());
        v.extend((first as u32).to_ne_bytes());
        first += t.len();
    }
    for (at, what) in all.iter().flat_map(|x| &x.1) {
        v.extend(at.to_ne_bytes());
        v.extend(what.to_ne_bytes());
    }
    d.define(v.into());
    d.set_align(8);
    for (i, (f, _)) in all.iter().enumerate() {
        let f = m.declare_func_in_data(*f, &mut d);
        d.write_function_addr(8 + 16 * i as u32, f);
    }
    m.define_data(id, &d).unwrap();
    id
}

fn define<M: Module>(m: &mut M, l: Lit, ids: &[Option<FuncId>]) -> DataId {
    let id = m.declare_anonymous_data(matches!(l, Lit::Sel(_)), false).unwrap();
    let mut d = DataDescription::new();
    let v = match l {
        Lit::Str(s) => [&(s.len() as i32).to_ne_bytes(), s.as_bytes()].concat(),
        Lit::Tag(t) => (t as i32).to_ne_bytes().to_vec(),
        Lit::Fn(_) => vec![0; 8], // filled in by the relocation below
        Lit::Shape(v) => v.iter().flat_map(|x| x.to_ne_bytes()).collect(),
        Lit::Sel(_) => vec![0; 8],
    };
    d.define(v.into());
    d.set_align(8);
    if let Lit::Fn(f) = l {
        let f = m.declare_func_in_data(ids[f].unwrap(), &mut d);
        d.write_function_addr(0, f);
    }
    m.define_data(id, &d).unwrap();
    id
}

/// Code of at most this many operations is cheaper to run than to jump around.
const SHORT: usize = 6;

/// True when `e` cannot fail, has no effects and fits in `budget`, so it may run even if its value is not needed.
fn short(e: &Expr, budget: &mut usize) -> bool {
    let ops = match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Var(..) => return true,
        EK::Neg(x) if overflows(Op::Sub, &e.ty, (0, 0), x.rg) => return false,
        EK::Bin(op, l, r) if overflows(*op, &e.ty, l.rg, r.rg) => return false,
        EK::Neg(_) | EK::Not(_) | EK::Inv(_) | EK::Bin(..) => 1,
        EK::Widen(_) => 0,
        _ => return false,
    };
    if *budget < ops {
        return false;
    }
    *budget -= ops;
    match &e.k {
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) => short(x, budget),
        EK::Bin(op, l, r) => !matches!(op, Op::Div | Op::Rem) && l.ty != Ty::Str && short(l, budget) && short(r, budget),
        _ => unreachable!(),
    }
}

/// True when an arm of an `if` only assigns short expressions to local variables. Collects the variables.
fn short_arm(b: &[Stmt], vars: &mut Vec<usize>, budget: &mut usize) -> bool {
    b.iter().all(|s| {
        let SK::Assign(l, op, r) = &s.k else { return false };
        let EK::Var(_, id) = l.k else { return false };
        // choosing between floats needs a jump on x86 anyway
        let ok = match l.ty {
            Ty::Float | Ty::F32 => false,
            Ty::Str => op.is_none(),
            _ => !matches!(op, Some(Op::Div | Op::Rem)) && !op.is_some_and(|op| overflows(op, &l.ty, l.ty.rg(), r.rg)),
        };
        if !vars.contains(&id) {
            vars.push(id);
        }
        let ops = 1 + op.is_some() as usize;
        ok && *budget >= ops && {
            *budget -= ops;
            short(r, budget)
        }
    })
}

/// Looks through a loop body for arrays whose length and data pointer stay the same in every round.
#[derive(Default)]
struct Scan {
    arrays: Vec<usize>,
    /// variables that are assigned or declared inside the loop
    changed: Vec<usize>,
}
impl Scan {
    /// False when something in `b` may resize an array, as far as Cranelift can tell.
    fn block(&mut self, b: &[Stmt]) -> bool {
        b.iter().all(|s| match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(_, _, _, _, _, e, id) => {
                self.changed.push(*id);
                self.expr(e)
            }
            SK::Assign(l, op, r) => {
                if let EK::Var(_, id) = l.k {
                    self.changed.push(id);
                }
                !(op.is_some() && l.ty == Ty::Str) && self.expr(l) && self.expr(r)
            }
            SK::If(c, x, y) => self.expr(c) && self.block(x) && self.block(y),
            SK::While(c, x) => self.expr(c) && self.block(x),
            SK::For(_, _, a, z, x, _) => self.expr(a) && self.expr(z) && self.block(x),
            SK::Each(_, _, a, x, id) => {
                self.changed.push(*id);
                self.expr(a) && self.block(x)
            }
            SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::Return(None) | SK::Break | SK::Continue => true,
            SK::Match(m) => self.matching(m),
        })
    }
    fn matching(&mut self, m: &Match) -> bool {
        // comparing strings is a call
        m.on.ty != Ty::Str
            && self.expr(&m.on)
            && m.arms.iter().all(|a| {
                self.changed.extend(a.binds.iter().map(|b| b.1));
                self.block(&a.body) && a.value.as_ref().is_none_or(|v| self.expr(v))
            })
    }
    fn expr(&mut self, e: &Expr) -> bool {
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) => true,
            EK::Var(_, id) => {
                if matches!(e.ty, Ty::Arr(_)) && !self.arrays.contains(id) {
                    self.arrays.push(*id);
                }
                true
            }
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) => self.expr(x),
            EK::Closure(..) | EK::CallFn(..) | EK::Fmt(_) => false,
            EK::Index(m, _) if matches!(m.ty, Ty::Map(..)) => false, // a call
            EK::Bin(_, l, r) => l.ty != Ty::Str && self.expr(l) && self.expr(r),
            EK::Index(l, r) => self.expr(l) && self.expr(r),
            EK::Call(_, _, a, Callee::Builtin(B::Len | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::F32 | B::Sqrt | B::Floor)) => a.iter().all(|x| self.expr(x)),
            EK::Variant(_, _, a) => a.is_empty(), // others allocate
            EK::Match(m) => self.matching(m),
            EK::Call(..) | EK::Array(_) | EK::Struct(..) | EK::Map(_) | EK::Func(_) | EK::Fun(..) | EK::Known | EK::Huge(_) | EK::Generic(..) => false,
        }
    }
}

/// Compile all functions, on several threads when there are enough of them. The result is in source order.
fn generate<'a>(p: &'a Prog, env: &Env) -> Vec<(usize, Code<'a>)> {
    let todo: Vec<usize> = (0..env.ids.len()).filter(|i| env.ids[*i].is_some()).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let (mut ctx, mut fb) = (Context::new(), FunctionBuilderContext::new());
        let mut done = vec![];
        while let Some(i) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((*i, function(env, p, *i, &mut ctx, &mut fb)));
        }
        done
    };
    // a thread for each MIN_PARALLEL functions at most: a thread costs its start and memory of its own (malloc
    // gives each thread its own regions), more than compiling a few small functions
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(todo.len() / MIN_PARALLEL).max(1);
    let mut codes = std::thread::scope(|s| {
        // This thread works too. The stack is as large as the usual main one: nested expressions need it.
        let spawn = |_| std::thread::Builder::new().stack_size(8 << 20).spawn_scoped(s, work).ok();
        let others: Vec<_> = (1..threads).filter_map(spawn).collect();
        let mut codes = work();
        for t in others {
            codes.extend(t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        codes
    });
    codes.sort_unstable_by_key(|c| c.0);
    codes
}

/// Small functions of standard modules, such as random.int, as Cranelift IR for calls to inline: those that
/// cannot trap, whose line would be lost, and use no literals or alias regions, which are the caller's own.
fn bodies(p: &Prog, env: &Env) -> Vec<Option<cranelift::codegen::ir::Function>> {
    let (mut ctx, mut fb) = (Context::new(), FunctionBuilderContext::new());
    (0..p.funcs.len())
        .map(|i| {
            if env.ids[i].is_none() || !crate::inline::leaf(p, &env.std, i) {
                return None;
            }
            ctx.clear();
            ctx.func.signature = sig(env.isa, p, &p.funcs[i]);
            let b = FunctionBuilder::new(&mut ctx.func, &mut fb);
            let mut g = G { tr: None, b, env, p, data: vec![], data_refs: HashMap::new(), refs: HashMap::new(), vars: vec![], vv: vec![], own: HashMap::new(), mark: None, frees: env.facts.makes(i), loops: vec![], counters: vec![], keep: own::plan(p, &env.facts, &p.funcs[i], i).hot(env.hot.is_some()), svs: HashMap::new(), sides: vec![], keep_to: None, ks: None, ksd: None, pools: HashMap::new(), regions: HashMap::new(), open: vec![], rp: None, rmain: false };
            g.func(&p.funcs[i], env.facts.tidy[i]);
            let plain = g.data.is_empty() && g.mark.is_none() && g.keep.loops.is_empty();
            g.b.finalize(env.isa.frontend_config());
            let f = &ctx.func;
            let safe = f.layout.blocks().flat_map(|b| f.layout.block_insts(b)).all(|x| {
                let d = &f.dfg.insts[x];
                // `trap user1` ends code that cannot be reached and has no line (see `function`)
                let unreachable = d.opcode() == Opcode::Trap && d.trap_code() == Some(TrapCode::unwrap_user(1));
                unreachable || !d.opcode().can_trap() && d.trap_code().is_none() && d.memflags_trap_code(&f.dfg).is_none() && d.alias_region(&f.dfg).is_none()
            });
            (plain && safe).then(|| ctx.func.clone())
        })
        .collect()
}

/// After inlining: the functions put in place of their calls (random.int) find the state of `random` again, with a
/// call of fdg_random_state in the loop where they are; it is the one that f found when it started (`at`, from the
/// call `m`), as the state of a thread stays where it is.
fn same_state(f: &mut cranelift::codegen::ir::Function, state: FuncId, at: Value, m: Value) {
    let mut found = vec![];
    for b in f.layout.blocks() {
        for x in f.layout.block_insts(b) {
            if let InstructionData::Call { func_ref, .. } = f.dfg.insts[x] {
                let is_state = matches!(&f.dfg.ext_funcs[func_ref].name, ExternalName::User(r)
                    if f.params.user_named_funcs()[*r].namespace == 0 && f.params.user_named_funcs()[*r].index == state.as_u32());
                if is_state && f.dfg.inst_results(x)[0] != m {
                    found.push(x);
                }
            }
        }
    }
    for x in found {
        let r = f.dfg.inst_results(x)[0];
        f.layout.remove_inst(x);
        f.dfg.clear_results(x);
        f.dfg.change_to_alias(r, at);
    }
}

/// Does f draw from `random` (random.bits, f64 or int, which `random` makes code here), also in a standard function that
/// is put in place of its call (`bodies`)?
fn draws(p: &Prog, std: &[bool], f: &Func) -> bool {
    const SYMS: [&str; 3] = ["fdg_random_bits", "fdg_random_float", "fdg_random_int"];
    let direct = |g: &Func| g.ext.as_ref().is_some_and(|x| SYMS.contains(&x.sym.as_str()));
    let mut found = false;
    crate::lint::walk(&f.body, &mut |n| {
        if let crate::lint::Node::Expr(Expr { k: EK::Call(_, _, _, Callee::User(j)), .. }) = n {
            let g = &p.funcs[*j];
            if direct(g) {
                found = true;
            } else if !found && crate::inline::leaf(p, std, *j) {
                crate::lint::walk(&g.body, &mut |m| {
                    if let crate::lint::Node::Expr(Expr { k: EK::Call(_, _, _, Callee::User(k)), .. }) = m {
                        found |= direct(&p.funcs[*k]);
                    }
                });
            }
        }
    });
    found
}

/// Inlines calls of the functions that `bodies` gave.
struct Inliner<'e, 'a>(&'e Env<'a>);
impl cranelift::codegen::inline::Inline for Inliner<'_, '_> {
    fn inline(&mut self, caller: &cranelift::codegen::ir::Function, _: cranelift::codegen::ir::Inst, _: Opcode, callee: FuncRef, _: &[Value]) -> cranelift::codegen::inline::InlineCommand<'_> {
        use cranelift::codegen::inline::InlineCommand;
        if let ExternalName::User(r) = &caller.dfg.ext_funcs[callee].name {
            let n = &caller.params.user_named_funcs()[*r];
            if let Some(f) = (n.namespace == 0).then(|| self.0.by_id.get(&n.index)).flatten().and_then(|i| self.0.inl[*i].as_ref()) {
                return InlineCommand::Inline { callee: std::borrow::Cow::Borrowed(f), visit_callee: true };
                // its calls too: they are leaves
            }
        }
        InlineCommand::KeepCall
    }
}

/// Cranelift's object writer supports ARM64 COFF ADDR64, but not GOT or ADRP/ADD relocations.
/// Non-PIC and far symbol references select ADDR64. Include function pointers and the trap tables.
pub fn far_symbols(ctx: &mut Context) {
    for gv in ctx.func.global_values.values_mut() {
        if let GlobalValueData::Symbol { colocated, .. } = gv {
            *colocated = false;
        }
    }
    for f in ctx.func.dfg.ext_funcs.values_mut() {
        f.colocated = false;
    }
}

// Exercise ARM64 COFF on arm Macs and Linux too. Taking the address of a local
// function and of a local constant forces both kinds of symbol references.
#[cfg(all(test, target_arch = "aarch64"))]
#[test]
fn arm64_coff_symbols() {
    use cranelift_object::{ObjectBuilder, ObjectModule};
    let isa = cranelift::codegen::isa::lookup("aarch64-pc-windows-gnullvm".parse().unwrap()).unwrap()
        .finish(settings::Flags::new(settings::builder())).unwrap();
    let mut m = ObjectModule::new(ObjectBuilder::new(isa, "arm64", cranelift_module::default_libcall_names()).unwrap());
    let mut ctx = m.make_context();
    let mut sig = m.make_signature();
    sig.params.extend([AbiParam::new(I), AbiParam::new(I)]);
    let user = m.declare_function("user", Linkage::Import, &sig).unwrap();
    let id = m.declare_function("entry", Linkage::Export, &ctx.func.signature).unwrap();
    let table = m.declare_data("table", Linkage::Local, false, false).unwrap();
    let mut desc = DataDescription::new();
    desc.define_zeroinit(8);
    m.define_data(table, &desc).unwrap();
    let mut fb = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let block = b.create_block();
    b.switch_to_block(block);
    b.seal_block(block);
    let callee = m.declare_func_in_func(user, b.func);
    let f = m.declare_func_in_func(id, b.func);
    let g = m.declare_data_in_func(table, b.func);
    let func = b.ins().func_addr(I, f);
    let data = b.ins().symbol_value(I, g);
    b.ins().call(callee, &[func, data]);
    b.ins().return_(&[]);
    b.finalize(m.target_config());
    far_symbols(&mut ctx);
    m.define_function(id, &mut ctx).unwrap();
    let bytes = m.finish().emit().unwrap();
    assert_eq!(&bytes[..2], &0xaa64u16.to_le_bytes());
}

fn function<'a>(env: &Env, p: &'a Prog, i: usize, ctx: &mut Context, fb: &mut FunctionBuilderContext) -> Code<'a> {
    let f = &p.funcs[i];
    ctx.clear();
    ctx.func.signature = sig(env.isa, p, f);
    let b = FunctionBuilder::new(&mut ctx.func, fb);
    let mut g = G { tr: None, b, env, p, data: vec![], data_refs: HashMap::new(), refs: HashMap::new(), vars: vec![], vv: vec![], own: HashMap::new(), mark: None, frees: env.facts.makes(i), loops: vec![], counters: vec![], keep: if f.ext.is_some() { Keep::default() } else { own::plan(p, &env.facts, f, i).hot(env.hot.is_some()) }, svs: HashMap::new(), sides: vec![], keep_to: None, ks: None, ksd: None, pools: HashMap::new(), regions: HashMap::new(), open: vec![], rp: None, rmain: false };
    if f.ext.is_some() {
        g.wrapper(i);
    } else {
        g.func(f, env.facts.tidy[i]);
    }
    let (data, rp) = (g.data, g.rp);
    g.b.finalize(env.isa.frontend_config());
    if env.inl.iter().any(|f| f.is_some()) {
        let _ = ctx.inline(Inliner(env));
        if let (Some((_, at, m)), Some((.., state))) = (rp, env.rnd) {
            same_state(&mut ctx.func, state, at, m);
        }
    }
    if cfg!(all(windows, target_arch = "aarch64")) {
        far_symbols(ctx);
    }
    if let Err(e) = ctx.compile(env.isa, &mut Default::default()) {
        panic!("internal compiler error in `{}`: {:?}", f.name, e.inner);
    }
    let buf = &ctx.compiled_code().unwrap().buffer;
    let lines = buf.get_srclocs_sorted();
    let trap = |t: &cranelift::codegen::MachTrap| {
        let code = t.code.as_raw().get() as u32;
        let l = lines[..lines.partition_point(|l| l.start <= t.offset)].last()?;
        (code > 1).then(|| (t.offset, l.loc.as_abs().bits() & 0xFF_FFFF | code << 24))
    };
    if crate::profile::on() {
        crate::profile::made(crate::profile::Made {
            i,
            size: buf.data().len(),
            frame: buf.frame_layout().map_or(0, |l| l.frame_to_fp_offset),
            lines: lines.iter().map(|l| (l.start, l.loc.as_abs().bits())).collect(),
            rets: buf.call_sites().map(|c| c.ret_addr).collect(),
        });
    }
    let id = FuncId::from_u32(0); // only used for relocations against a label, which we never create
    Code {
        bytes: buf.data().to_vec(),
        align: buf.min_alignment as u64,
        traps: buf.traps().iter().filter_map(trap).collect(),
        relocs: buf.relocs().iter().map(|r| ModuleReloc::from_mach_reloc(r, &ctx.func, id)).collect(),
        data,
    }
}

/// The signature of a C function as C compilers see it.
fn c_sig(isa: &dyn TargetIsa, x: &Ext) -> Signature {
    let p = |t: &Ty| match t {
        Ty::Int | Ty::U32 => AbiParam::new(types::I32),
        Ty::Float => AbiParam::new(F),
        Ty::F32 => AbiParam::new(types::F32),
        Ty::Bool | Ty::U8 => AbiParam::new(types::I8).uext(),
        Ty::I8 => AbiParam::new(types::I8).sext(),
        Ty::I16 => AbiParam::new(types::I16).sext(),
        Ty::U16 => AbiParam::new(types::I16).uext(),
        _ => AbiParam::new(I),
    };
    let mut s = Signature::new(isa.default_call_conv());
    s.params.extend(x.params.iter().map(p));
    if x.ret != Ty::Void {
        s.returns.push(p(&x.ret));
    }
    s
}

pub fn sig(isa: &dyn TargetIsa, p: &Prog, f: &Func) -> Signature {
    let mut s = Signature::new(isa.default_call_conv());
    s.params.extend(f.locals[..f.nparams].iter().flat_map(|t| abi(p, t)).map(AbiParam::new));
    if f.ret_ty != Ty::Void {
        s.returns.extend(abi(p, &f.ret_ty).into_iter().map(AbiParam::new));
    }
    s
}

/// Cranelift types of a `t` in a signature, a variable or a block: one per leaf of a value struct (spec/values.md).
fn abi(p: &Prog, t: &Ty) -> Vec<Type> {
    match p.is_value(t) {
        true => leaves(p, t).iter().map(|l| ct(&l.0.val())).collect(),
        false => vec![ct(t)],
    }
}

/// The numbers in a value struct, in the order of its fields and theirs: how each is stored, and where.
/// For a value enum: the tag, then the values of every variant, in order.
fn leaves(p: &Prog, t: &Ty) -> Vec<(Ty, i32)> {
    let mut v = vec![];
    let mut add = |tys: &[Ty], off: &[i32]| {
        for (i, t) in tys.iter().enumerate() {
            match p.is_value(t) {
                true => v.extend(leaves(p, t).into_iter().map(|(t, o)| (t, o + off[i]))),
                false => v.push((t.clone(), off[i])),
            }
        }
    };
    match t {
        Ty::Struct(s) => add(&p.structs[*s].tys, &p.structs[*s].vat.off),
        Ty::Enum(e, 0) => {
            add(&[Ty::Int], &[0]);
            for x in &p.enums[*e].variants {
                add(&x.tys, &x.vat.off);
            }
        }
        _ => unreachable!("not a value"),
    }
    v
}

/// The leaves of value `f` of variant `k` of value enum `e`, as positions in its `leaves`.
fn variant_leaves(p: &Prog, e: usize, k: usize, f: usize) -> std::ops::Range<usize> {
    let n = |t: &Ty| if p.is_value(t) { leaves(p, t).len() } else { 1 };
    let vs = &p.enums[e].variants;
    let start: usize = 1 + vs[..k].iter().flat_map(|v| &v.tys).map(n).sum::<usize>() + vs[k].tys[..f].iter().map(n).sum::<usize>();
    start..start + n(&vs[k].tys[f])
}

/// The leaves of field `f` of value struct `s`, as positions in `leaves(p, s)`.
fn field_leaves(p: &Prog, s: usize, f: usize) -> std::ops::Range<usize> {
    let st = &p.structs[s];
    let n = |t: &Ty| if p.is_value(t) { leaves(p, t).len() } else { 1 };
    let start: usize = st.tys[..f].iter().map(n).sum();
    start..start + n(&st.tys[f])
}

/// Where a value struct is: in variables, or in memory that may move (an item of an array, found again with its
/// checked index; offset in the item, type of the item), or in memory that stays (a field of a shared struct), or in a
/// map (map, key, type of the key, the value found; offset in the value).
#[derive(Clone)]
enum Place {
    Vars(Vec<Variable>),
    Item(Value, Value, i32, Ty),
    Mem(Mem, Value, i32),
    Entry(Value, Value, Ty, Value, i32),
}

/// Kinds of memory that never overlap, so that writing an item does not make Cranelift reload a length.
#[derive(Clone, Copy)]
enum Mem {
    Header,
    Item,
    Field,
    /// tag and values of a variant, which are written only when it is created
    Variant,
    StrLen,
}
impl Mem {
    fn flags(self) -> MemFlagsData {
        let f = MemFlagsData::trusted();
        match self {
            Mem::StrLen => f.with_readonly(true).with_can_move(true), // strings never change
            _ => f.with_alias_region(Some(AliasRegion::from_u32(self as u32))),
        }
    }
}

/// The int local n whose square this statement always computes. Only direct operands, never
/// a short-circuited expression. A normal continuation means that multiplication did not trap.
fn checked_square(s: &Stmt) -> Option<usize> {
    let square = match &s.k {
        SK::Let(.., e, _) => match &e.k {
            EK::Call(_, _, args, Callee::Builtin(B::Array)) => args.first()?,
            _ => e,
        },
        SK::For(_, _, _, z, ..) => z,
        _ => return None,
    };
    let EK::Bin(Op::Mul, a, b) = &square.k else { return None };
    let n = fast::var(a)?;
    (square.ty == Ty::Int && a.ty == Ty::Int && b.ty == Ty::Int && fast::var(b) == Some(n)).then_some(n)
}

/// A local int is never aliased. Reject any write, even on a different path or a later iteration.
fn writes_int(s: &Stmt, id: usize) -> bool {
    matches!(&s.k, SK::Assign(l, ..) if fast::var(l) == Some(id))
        || fast::declares(s).any(|x| x == id)
        || fast::blocks(s).into_iter().flatten().any(|x| writes_int(x, id))
}

/// A single masked update may carry only its low word around a for loop.
/// Every read of the accumulator flows through wrapping +, - or *, whose
/// low bits depend only on low bits. Calls (including checked arithmetic),
/// shifts, other statements and assignments to the loop index do not qualify.
fn word_update(body: &[Stmt], index: usize) -> Option<(usize, &Expr, u32)> {
    fn valid(e: &Expr, id: usize, reads: &mut bool) -> bool {
        if !matches!(e.ty, Ty::Long | Ty::U64) { return false }
        match &e.k {
            EK::Int(_) => true,
            EK::Var(_, i) => { *reads |= *i == id; true }
            EK::Widen(x) => x.ty == Ty::Int && matches!(x.k, EK::Var(..)),
            EK::Bin(Op::Add | Op::Sub | Op::Mul, l, r) => valid(l, id, reads) && valid(r, id, reads),
            _ => false,
        }
    }
    let [Stmt { k: SK::Assign(l, None, r), .. }] = body else { return None };
    let id = fast::var(l)?;
    if id == index || l.ty != r.ty || !matches!(l.ty, Ty::Long | Ty::U64) { return None }
    let EK::Bin(Op::BitAnd, a, b) = &r.k else { return None };
    let (mask, x) = match (&a.k, &b.k) {
        (EK::Int(m), _) => (*m, b),
        (_, EK::Int(m)) => (*m, a),
        _ => return None,
    };
    let mask = u32::try_from(mask).ok()?;
    let mut reads = false;
    (valid(x, id, &mut reads) && reads).then_some((id, x, mask))
}

struct G<'b, 'a> {
    /// with --trace: the depth of tn_tr to go back to when the function returns (spec/debugging.md)
    tr: Option<Variable>,
    b: FunctionBuilder<'b>,
    env: &'b Env<'b>,
    p: &'a Prog,
    data: Vec<Lit<'a>>,
    data_refs: HashMap<Lit<'a>, GlobalValue>,
    refs: HashMap<FuncId, FuncRef>,
    vars: Vec<Variable>,
    /// the variables of the leaves of each local that is a value struct (spec/values.md); empty for others
    vv: Vec<Vec<Variable>>,
    /// for texts that grow in a loop: 1 while nothing else refers to the text, see `tn_append`
    own: HashMap<usize, Variable>,
    /// set when the function frees what it made
    mark: Option<Value>,
    /// some of the texts it makes are freed before it ends
    frees: bool,
    /// (continue target, break target)
    loops: Vec<(Block, Block)>,
    /// (loop variable, limit) of enclosing int loops with 0 <= variable < limit and limit² in int.
    counters: Vec<(usize, usize)>,
    /// loops that keep values in older data (own.rs), and the address of the saved arena of each
    keep: Keep,
    svs: HashMap<usize, Value>,
    /// the saved arenas of the keep loops around the current statement, outermost first
    sides: Vec<Value>,
    /// for the next struct, array or enum literal: the keep loop whose older arena it is made in
    keep_to: Option<Target>,
    /// the arena from the caller (own::Target::Outer), in a function that takes one
    ks: Option<Variable>,
    /// with `ks`, when this function may free there (`Keep::kdrops`): the caller lets it
    ksd: Option<Variable>,
    /// marks of loops whose rounds get an autorelease pool (objc.id, spec/modules/objc.md)
    pools: HashMap<Value, (Value, Value)>,
    /// In a program with `delete` (src/delete.rs): the region (tn_del_in) of each mark, and those of the loops around
    /// this place, the outermost first
    regions: HashMap<Value, Value>,
    open: Vec<Value>,
    /// the state of `random` for this thread, in a function that draws (see `random`): the variable, its value from
    /// the start of the function and the call of C there
    rp: Option<(Variable, Value, Value)>,
    /// in `main`, whose thread keeps fdg_random_s (runtime.c, tn_mt_now): no need to find it
    rmain: bool,
}

impl<'a> G<'_, 'a> {
    // C wrappers also load the item pointer from an array header.
    fn entry(&mut self) -> Block {
        let entry = self.b.create_block();
        self.b.append_block_params_for_function_params(entry);
        self.b.switch_to_block(entry);
        self.b.seal_block(entry);
        for (m, name) in [(Mem::Header, "header"), (Mem::Item, "item"), (Mem::Field, "field"), (Mem::Variant, "variant")] {
            let r = self.b.func.dfg.alias_regions.insert(AliasRegionData { user_id: m as u32, description: name.into() });
            debug_assert_eq!(r.as_u32(), m as u32);
        }
        entry
    }
    fn func(&mut self, f: &'a Func, tidy: bool) {
        // which function it is: its place in the list, without going through the list for each function
        let at = (f as *const Func as usize).wrapping_sub(self.p.funcs.as_ptr() as usize) / std::mem::size_of::<Func>();
        let at = self.p.funcs.get(at).filter(|g| std::ptr::eq(*g, f)).map(|_| at);
        let entry = self.entry();
        for t in &f.locals {
            let v = self.b.declare_var(ct(t));
            self.vars.push(v);
            let leaves = if self.p.is_value(t) { abi(self.p, t).into_iter().map(|ty| self.b.declare_var(ty)).collect() } else { vec![] };
            self.vv.push(leaves);
        }
        if let (Some((_, start, _, _, _)), true) = (self.env.rnd, f.is_test || f.name == "main") {
            let r = self.fref(start); // the generator of `random`, see `random`
            self.b.ins().call(r, &[]);
        }
        // (not in a standard function put in place of its calls, see `same_state`)
        let leaf = at.is_some_and(|i| crate::inline::leaf(self.p, &self.env.std, i));
        self.rmain = f.name == "main" && !f.is_test;
        if let (Some((sd, ..)), true) = (self.env.rnd, self.rmain) {
            // for the functions put in place of their calls (`same_state`)
            let gs = self.data_gv(sd);
            let at = self.b.ins().symbol_value(I, gs);
            let v = self.b.declare_var(I);
            self.b.def_var(v, at);
            self.rp = Some((v, at, at));
        }
        if let (Some((sd, _, _, on, state)), true) = (self.env.rnd, !self.rmain && !leaf && draws(self.p, &self.env.std, f)) {
            // Where the state of this thread is, found once here: it stays there while the thread runs. With one
            // thread it is fdg_random_s; else C finds it. Not in a loop, where a call would take registers.
            let fl = MemFlagsData::trusted();
            let (other, done) = (self.b.create_block(), self.b.create_block());
            let at = self.b.append_block_param(done, I);
            let go = self.data_gv(on);
            let go = self.b.ins().symbol_value(I, go);
            let go = self.b.ins().load(types::I32, fl, go, 0);
            let one = self.b.ins().icmp_imm_u(IntCC::Equal, go, 1);
            let gs = self.data_gv(sd);
            let st = self.b.ins().symbol_value(I, gs);
            self.b.ins().brif(one, done, &[BlockArg::Value(st)], other, &[]);
            self.b.switch_to_block(other);
            self.b.seal_block(other);
            self.b.set_cold_block(other);
            let r = self.fref(state);
            let c = self.b.ins().call(r, &[]);
            let m = self.b.inst_results(c)[0];
            self.b.ins().jump(done, &[BlockArg::Value(m)]);
            self.b.switch_to_block(done);
            self.b.seal_block(done);
            let v = self.b.declare_var(I);
            self.b.def_var(v, at);
            self.rp = Some((v, at, m));
        }
        let ps = self.b.block_params(entry).to_vec();
        let mut k = 0;
        for i in 0..f.nparams {
            let n = self.vv[i].len().max(1);
            self.def_local(i, ps[k..k + n].to_vec());
            k += n;
        }
        if self.keep.takes {
            let v = self.b.declare_var(I);
            let x = self.rt("tn_ks_take", &[]).unwrap();
            self.b.def_var(v, x);
            self.ks = Some(v);
            if !self.keep.kdrops.is_empty() {
                // whether the caller lets this function free what it replaces there (tn_drop_ks)
                let d = self.b.declare_var(I);
                let x = self.rt("tn_ksd_take", &[]).unwrap();
                self.b.def_var(d, x);
                self.ksd = Some(d);
            }
        }
        if tidy {
            self.mark = self.new_mark();
            // a function that takes Objective-C objects: an autorelease pool that its region pops
            if at.is_some_and(|i| self.env.facts.objc(i)) {
                self.rt("tn_objc_pool", &[]);
            }
        }
        // a callback of Objective-C: see fast::Back
        if let Some(back) = at.map(|i| self.env.facts.back(i).clone()) {
            for k in back.takes {
                let (o, no) = (self.b.use_var(self.vars[k]), self.b.ins().iconst(I, 0));
                self.rt("tn_objc_take", &[o, no]);
            }
            for k in &back.holds {
                let (me, o) = (self.b.use_var(self.vars[0]), self.b.use_var(self.vars[*k]));
                self.rt("tn_cb_hold", &[me, o]);
            }
            if back.frees || !back.holds.is_empty() {
                let me = self.b.use_var(self.vars[0]);
                self.rt(if back.frees { "tn_cb_frees" } else { "tn_cb_began" }, &[me]);
            }
        }
        if crate::trace() {
            let me = at.unwrap_or(0);
            let n = self.b.ins().iconst(I, me as i64);
            let d = self.rt("tn_tr_enter", &[n]).unwrap();
            let v = self.b.declare_var(I);
            self.b.def_var(v, d);
            self.tr = Some(v);
        }
        let mut grow = HashSet::new();
        growing(&f.body, false, &mut grow);
        grow.extend(self.keep.texts.iter().copied());
        for id in grow {
            let v = self.b.declare_var(I);
            self.own.insert(id, v);
            self.set_own(id, 0);
        }
        self.block(&f.body);
        self.keep.check(&f.name);
        if f.ret_ty == Ty::Void {
            self.finish();
            self.untrace();
            self.b.ins().return_(&[]);
        } else {
            self.b.ins().trap(TrapCode::unwrap_user(1)); // the checker proved this is unreachable
        }
    }
    /// Before a return: the call leaves the stack of tn_tr.
    fn untrace(&mut self) {
        if let Some(v) = self.tr {
            let d = self.b.use_var(v);
            self.rt("tn_tr_set", &[d]);
        }
    }
    /// Before a call: its line, for traces.
    fn trace_line(&mut self, line: usize) {
        if self.tr.is_some() {
            let l = self.b.ins().iconst(I, line as i64);
            self.rt("tn_tr_line", &[l]);
        }
    }
    /// The Fledge function of an `extern fn`, for when it is passed by name.
    fn wrapper(&mut self, i: usize) {
        let f = &self.p.funcs[i];
        let entry = self.entry();
        let a = self.b.block_params(entry).to_vec();
        if f.ext.as_ref().is_some_and(|x| x.by_value) {
            let r = self.c_struct(i, &a, &vec![ANY; a.len()], f.sp.line);
            self.b.ins().return_(&r);
            return;
        }
        let r = self.c_call(i, &a, &vec![ANY; a.len()], f.sp.line);
        self.b.ins().return_(&r.into_iter().collect::<Vec<_>>());
    }
    /// Call the C function of `extern fn` number `i` with Fledge values `a`, whose ranges are `rg`.
    fn c_call(&mut self, i: usize, a: &[Value], rg: &[Rg], line: usize) -> Option<Value> {
        let x = self.p.funcs[i].ext.as_ref().unwrap();
        let c = self.c_args(x, a, rg, line);
        self.c_call_rest(i, c)
    }
    /// The values that C gets for Fledge values `a` (ranges `rg`) of the parameters of `x`.
    fn c_args(&mut self, x: &Ext, a: &[Value], rg: &[Rg], line: usize) -> Vec<Value> {
        let mut c = Vec::with_capacity(a.len());
        for (k, t) in x.params.iter().enumerate() {
            let v = a[k];
            c.push(match t {
                Ty::Str if crate::inline::in_place(x, k) => self.b.ins().iadd_imm_s(v, 4), // the bytes after the length
                Ty::Str => {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 64, 3));
                    let b = self.b.ins().stack_addr(I, slot, 0);
                    let k = self.b.ins().iconst(I, k as i64);
                    self.rt("tn_cstr_at", &[v, b, k]).unwrap() // a large text goes to buffer k
                }
                Ty::Arr(_) => self.load(Mem::Header, I, v, 8), // the address of the items; they stay in place during the call
                Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 => {
                    self.fit(v, rg[k], t, line);
                    let to = if t.size() == 1 { types::I8 } else if t.size() == 2 { types::I16 } else { types::I32 };
                    self.b.ins().ireduce(to, v)
                }
                _ => v,
            });
        }
        c
    }
    /// The C function of `extern fn` `i`, which returns a struct by value (src/cret.rs): the leaves of the Fledge
    /// value struct, or the address of a new struct in the current region.
    fn c_struct(&mut self, i: usize, a: &[Value], rg: &[Rg], line: usize) -> Vec<Value> {
        use crate::cret::{class, layout, Abi, Ret};
        let x = self.p.funcs[i].ext.as_ref().unwrap();
        let Ty::Struct(s) = x.ret else { unreachable!() };
        let mut c = self.c_args(x, a, rg, line);
        let triple = self.env.isa.triple().to_string();
        let abi = if triple.starts_with("aarch64") || triple.starts_with("arm64") {
            Abi::Arm64
        } else if triple.contains("windows") {
            Abi::Win64
        } else {
            Abi::SysV64
        };
        let cs = layout(self.p, s);
        let ret = class(&cs, abi);
        let words = match &ret {
            Ret::Words(w) => w.len() as i64,
            Ret::Hfa(..) => 4,
            Ret::Mem => 0,
        };
        let size = cs.size.max(words * 8).max(8) as u32;
        let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, size, 3));
        let buf = self.b.ins().stack_addr(I, slot, 0);
        let mut mine = c_sig(self.env.isa, x);
        mine.returns.clear();
        match &ret {
            Ret::Words(w) => mine.returns.extend(w.iter().map(|f| AbiParam::new(if *f { F } else { I }))),
            Ret::Hfa(t, n) => mine.returns.extend((0..*n).map(|_| AbiParam::new(ct(t)))),
            Ret::Mem => {
                mine.params.insert(0, AbiParam::special(I, cranelift::codegen::ir::ArgumentPurpose::StructReturn));
                c.insert(0, buf);
            }
        }
        let id = self.env.ext[i].unwrap();
        let r = self.fref(id);
        let at = self.b.ins().func_addr(I, r);
        let sg = self.b.import_signature(mine);
        let call = self.b.ins().call_indirect(sg, at, &c);
        let rs = self.b.inst_results(call).to_vec();
        // the registers into the buffer, laid out as the struct (an HFA keeps its values next to each other)
        let step = match &ret {
            Ret::Hfa(t, _) => t.size() as i32,
            _ => 8,
        };
        for (k, v) in rs.into_iter().enumerate() {
            self.b.ins().store(MemFlagsData::trusted(), v, buf, k as i32 * step);
        }
        let mut leaves = cs.leaves.iter().map(|(t, off)| self.get(Mem::Field, t, buf, *off as i32)).collect::<Vec<_>>().into_iter();
        self.from_c(s, &mut leaves)
    }
    /// The Fledge value of struct `s` from its C leaves in order: the leaves of a value struct, else a new struct.
    fn from_c(&mut self, s: usize, vs: &mut std::vec::IntoIter<Value>) -> Vec<Value> {
        let of = &self.p.structs[s];
        if self.p.is_value(&Ty::Struct(s)) {
            let n = leaves(self.p, &Ty::Struct(s)).len();
            return vs.take(n).collect();
        }
        let p = if let Some(off) = self.p.mark_at(s, true) {
            let (side, off, kind) = (self.side(None), self.int(off), self.int(s as i64));
            self.rt("tn_del_new", &[side, off, kind]).unwrap()
        } else {
            let n = self.int(of.vat.size.max(8));
            self.alloc(n, None)
        };
        for (k, t) in of.tys.iter().enumerate() {
            let v = match t {
                Ty::Struct(j) => self.from_c(*j, vs),
                _ => vec![vs.next().unwrap()],
            };
            self.put_at(Mem::Field, t, &v, p, of.vat.off[k]);
        }
        vec![p]
    }
    /// The call of `c_call` once C has its arguments `c`.
    fn c_call_rest(&mut self, i: usize, c: Vec<Value>) -> Option<Value> {
        let x = self.p.funcs[i].ext.as_ref().unwrap();
        if self.env.std[i] && crate::inline::libm(x) {
            match x.sym.as_str() {
                "ceil" | "ceilf" => return Some(self.b.ins().ceil(c[0])),
                "trunc" | "truncf" => return Some(self.b.ins().trunc(c[0])),
                _ => {}
            }
        }
        if let Some(v) = self.random(&x.sym, &c) {
            return v;
        }
        let id = self.env.ext[i].unwrap();
        let r = self.fref(id);
        let mine = c_sig(self.env.isa, x);
        let call = if self.env.decls.get_function_decl(id).signature == mine {
            // The same pure libm call on the same SSA value in this block already has a result.
            // Bound the search even for generated functions with very large blocks.
            if self.env.std[i] && crate::inline::pure(x) {
                let dfg = &self.b.func.dfg;
                for inst in self.b.func.layout.block_insts(self.b.current_block().unwrap()).rev().take(32) {
                    if let InstructionData::Call { func_ref, .. } = dfg.insts[inst] {
                        if func_ref == r && dfg.inst_args(inst) == c.as_slice() {
                            return Some(dfg.inst_results(inst)[0]);
                        }
                    }
                }
            }
            self.b.ins().call(r, &c)
        } else {
            let at = self.b.ins().func_addr(I, r);
            let s = self.b.import_signature(mine);
            self.b.ins().call_indirect(s, at, &c)
        };
        let v = self.b.inst_results(call).first().copied()?;
        Some(match x.ret {
            Ty::Str => self.rt("tn_from_cstr", &[v]).unwrap(),
            Ty::Bool => self.b.ins().icmp_imm_u(IntCC::NotEqual, v, 0),
            Ty::I8 | Ty::I16 => self.b.ins().sextend(types::I32, v),
            Ty::U8 | Ty::U16 => self.b.ins().uextend(types::I32, v),
            Ty::U32 => self.b.ins().uextend(I, v),
            _ => v,
        })
    }
    /// random.bits, random.float and random.int as code here instead of a call of std/random.c: one step of
    /// xoshiro256 on the state in std/random.c (`**`, for doubles `+`), the same numbers. The state is seeded when main or a test starts
    /// (see `func`); C draws again for random.int, which is rare (Lemire's method). No call in the common case keeps
    /// Cranelift from saving the variables of a loop around it. The state is that of this thread: fdg_random_s in
    /// main, else found when the function starts (`rp`, see `func` and `same_state`).
    fn random(&mut self, sym: &str, a: &[Value]) -> Option<Option<Value>> {
        let what = ["fdg_random_bits", "fdg_random_float", "fdg_random_int"].iter().position(|x| *x == sym)?;
        let (sd, _, again_fn, _, state) = self.env.rnd?;
        let fl = MemFlagsData::trusted();
        let st = if self.rmain {
            let gs = self.data_gv(sd);
            self.b.ins().symbol_value(I, gs)
        } else if let Some((v, ..)) = self.rp {
            self.b.use_var(v)
        } else {
            // a function put in place of its calls (random.int): the caller has the state (`same_state`)
            let f = self.fref(state);
            let c = self.b.ins().call(f, &[]);
            self.b.inst_results(c)[0]
        };
        let s: Vec<Value> = (0..4).map(|k| self.b.ins().load(I, fl, st, 8 * k)).collect();
        let r = if what == 1 {
            // xoshiro256+ for doubles, which take its upper 53 bits only
            self.b.ins().iadd(s[0], s[3])
        } else {
            let x = self.b.ins().imul_imm_u(s[1], 5);
            let x = self.b.ins().rotl_imm_u(x, 7);
            self.b.ins().imul_imm_u(x, 9)
        };
        let t = self.b.ins().ishl_imm_u(s[1], 17);
        let s2 = self.b.ins().bxor(s[2], s[0]);
        let s3 = self.b.ins().bxor(s[3], s[1]);
        let s1 = self.b.ins().bxor(s[1], s2);
        let s0 = self.b.ins().bxor(s[0], s3);
        let s2 = self.b.ins().bxor(s2, t);
        let s3 = self.b.ins().rotl_imm_u(s3, 45);
        for (k, v) in [s0, s1, s2, s3].into_iter().enumerate() {
            self.b.ins().store(fl, v, st, 8 * k as i32);
        }
        let v = match what {
            0 => r,
            1 => {
                let x = self.b.ins().ushr_imm_u(r, 11);
                let x = self.b.ins().fcvt_from_uint(F, x);
                let k = self.b.ins().f64const(1.0 / (1u64 << 53) as f64);
                self.b.ins().fmul(x, k)
            }
            _ => {
                let (lo, hi) = (self.b.ins().sextend(I, a[0]), self.b.ins().sextend(I, a[1]));
                let n = self.b.ins().isub(hi, lo);
                let n = self.b.ins().iadd_imm_s(n, 1); // 1 to 2^32: never 0
                let (again, ok) = (self.b.create_block(), self.b.create_block());
                let m = self.b.ins().imul(r, n);
                let h = self.b.ins().umulhi(r, n);
                let low = self.b.ins().icmp(IntCC::UnsignedLessThan, m, n);
                let res = self.b.append_block_param(ok, I);
                self.b.ins().brif(low, again, &[], ok, &[BlockArg::Value(h)]);
                // m below 2^64 mod n would make some numbers more likely: C checks and draws again
                self.b.switch_to_block(again);
                self.b.seal_block(again);
                self.b.set_cold_block(again);
                let f = self.fref(again_fn);
                let c = self.b.ins().call(f, &[m, h, n]);
                let h2 = self.b.inst_results(c)[0];
                self.b.ins().jump(ok, &[BlockArg::Value(h2)]);
                self.b.switch_to_block(ok);
                self.b.seal_block(ok);
                let v = self.b.ins().iadd(lo, res);
                self.b.ins().ireduce(types::I32, v)
            }
        };
        Some(Some(v))
    }
    /// The address of data of another object file, as `Module::declare_data_in_func` gives it.
    fn data_gv(&mut self, id: DataId) -> GlobalValue {
        let d = self.env.decls.get_data_decl(id);
        let (colocated, tls) = (d.linkage.is_final(), d.tls);
        let name = self.b.func.declare_imported_user_function(UserExternalName { namespace: 1, index: id.as_u32() });
        self.b.create_global_value(GlobalValueData::Symbol { name: ExternalName::user(name), offset: 0.into(), colocated, tls })
    }
    /// After a terminator: following code is unreachable but still needs a block.
    fn dead(&mut self) {
        let n = self.b.create_block();
        self.b.switch_to_block(n);
        self.b.seal_block(n);
    }
    /// For a loop that can free what each round made: the mark for `release` at the start of a round and after the loop
    /// The second value is the saved arena of a keep loop (own.rs), which `exit` leaves after the loop.
    fn cleaner(&mut self, s: &Stmt, cond: Option<&Expr>, body: &[Stmt]) -> (Option<Value>, Option<Value>) {
        let pool = self.loop_pool(s, cond, body);
        if let Some(k) = self.keep.of_loop(s) {
            let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 144, 3)); // a tn_side
            let sv = self.b.ins().stack_addr(I, slot, 0);
            if self.keep.over.contains(&k) {
                let ks = self.b.use_var(self.ks.unwrap());
                let ksd = match self.ksd {
                    Some(d) => self.b.use_var(d),
                    None => self.b.ins().iconst(I, 0),
                };
                self.rt("tn_side_enter_ks", &[sv, ks, ksd]);
            } else {
                self.rt(if self.keep.reuse.contains(&k) { "tn_side_enter_f" } else { "tn_side_enter" }, &[sv]);
            }
            self.svs.insert(k, sv);
            self.sides.push(sv);
            let m = self.loop_mark();
            self.pool(m, pool);
            return (m, Some(sv));
        }
        let split = matches!(&s.k, SK::Each(_, _, a, ..) if crate::own::lazy_split(a));
        let m = if self.env.facts.cleans_making(cond, body, split) { self.loop_mark() } else { None };
        self.pool(m, pool);
        (m, None)
    }
    /// A loop that frees its rounds and takes Objective-C objects: an autorelease pool in the region around it, made
    /// before the side arena and the mark of the loop, and drained every 64 rounds (tn_objc_round, see `round`)
    fn loop_pool(&mut self, s: &Stmt, cond: Option<&Expr>, body: &[Stmt]) -> Option<(Value, Value)> {
        if !self.env.facts.objc_body(cond, body) {
            return None;
        }
        let split = matches!(&s.k, SK::Each(_, _, a, ..) if crate::own::lazy_split(a));
        if self.keep.of_loop(s).is_none() && !self.env.facts.cleans_making(cond, body, split) {
            return None;
        }
        let rec = self.rt("tn_objc_loop", &[]).unwrap();
        let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let n = self.b.ins().stack_addr(I, slot, 0);
        let zero = self.b.ins().iconst(I, 0);
        self.b.ins().store(MemFlagsData::trusted(), zero, n, 0);
        Some((rec, n))
    }
    fn pool(&mut self, mark: Option<Value>, pool: Option<(Value, Value)>) {
        if let (Some(m), Some(p)) = (mark, pool) {
            self.pools.insert(m, p);
        }
    }
    /// Before a `return` inside keep loops (see the same in cgen.rs): a returned text is copied below them and they
    /// leave their side arenas; with a returned array or struct the side arenas become part of the current arena.
    fn leave_sides(&mut self, s: &Stmt, t: &Ty, v: &mut [Value]) {
        let Some(&outer) = self.sides.first() else { return };
        if !self.keep.exits.contains(&(s as *const Stmt)) {
            self.rt("tn_side_drop", &[outer]);
            return;
        }
        if *t == Ty::Str {
            v[0] = self.rt("tn_keep_str", &[v[0], outer]).unwrap();
        }
        for sv in self.sides.clone().into_iter().rev() {
            self.rt("tn_side_exit", &[sv]);
        }
    }
    /// The saved arena that a target stands for (null: the current arena)
    fn sv(&mut self, t: Target) -> Value {
        match t {
            Target::Loop(k) => self.svs[&k],
            Target::Outer => self.b.use_var(self.ks.unwrap()),
            Target::OuterOr(k) => {
                let (ks, sv) = (self.b.use_var(self.ks.unwrap()), self.svs[&k]);
                self.b.ins().select(ks, ks, sv)
            }
        }
    }
    /// Before call `e` of a function that takes the arena of its caller: which one, and whether it may free there
    fn lend(&mut self, e: &Expr, t: Target) {
        let sv = self.sv(t);
        match (self.keep.lets_drop(e), t) {
            (true, Target::Loop(_)) => self.rt("tn_ks_set_d", &[sv]),
            (true, _) => {
                let leave = self.leave(t);
                self.rt("tn_ks_pass", &[sv, leave])
            }
            _ => self.rt("tn_ks_set", &[sv]),
        };
    }
    /// The start of a round: what the last one made is freed, and a keep loop that frees reuses memory
    fn round(&mut self, s: &Stmt, mark: Option<Value>, sv: Option<Value>) {
        self.release(mark);
        if let Some(&(rec, n)) = mark.and_then(|m| self.pools.get(&m)) {
            self.rt("tn_objc_round", &[rec, n]);
        }
        let sv = sv.filter(|sv| self.svs.iter().any(|(k, v)| v == sv && self.keep.frees(Target::Loop(*k))));
        // and the keep loops around this one that free what its rounds replaced
        let inner: Vec<Value> = self.keep.of_round(s).iter().map(|k| self.svs[k]).collect();
        for sv in sv.into_iter().chain(inner) {
            // tn_side_round when something was freed (the field np of tn_side)
            let np = self.b.ins().load(I, MemFlagsData::trusted(), sv, 64);
            let (call, next) = (self.b.create_block(), self.b.create_block());
            self.b.set_cold_block(call);
            self.b.ins().brif(np, call, &[], next, &[]);
            self.b.switch_to_block(call);
            self.b.seal_block(call);
            self.rt("tn_side_round", &[sv]);
            self.b.ins().jump(next, &[]);
            self.b.switch_to_block(next);
            self.b.seal_block(next);
        }
    }
    /// Before a store that puts a filtered array back in its place: frees the items of `old` that are not in `new` (`Keep::rest`)
    fn drop_rest(&mut self, s: &Stmt, keep: Option<Target>, old: Value, new: Value) {
        if let (Some(t), Some(d)) = (keep, self.keep.of_rest(s)) {
            let (d, sv) = (self.literal(Lit::Shape(shape_lit(d))), self.sv(t));
            let leave = if self.keep.asks_leave(t) { self.leave(t) } else { self.int(1) };
            self.rt("tn_drop_rest", &[sv, leave, old, new, d]);
        }
    }
    /// Before a store that frees what it replaces (own.rs): frees `old`
    fn drop_old(&mut self, s: &Stmt, keep: Option<Target>, old: Value) {
        if let (Some(t), Some(d)) = (keep, self.keep.of_drop(s)) {
            let d = self.literal(Lit::Shape(shape_lit(d)));
            let sv = self.sv(t);
            self.drop_at(t, sv, old, d);
        }
    }
    fn drop_at(&mut self, t: Target, sv: Value, old: Value, d: Value) {
        if self.keep.asks_leave(t) {
            let leave = self.leave(t);
            self.rt("tn_drop_ks", &[sv, leave, old, d]);
        } else {
            self.rt("tn_drop_in", &[sv, old, d]);
        }
    }
    /// May a store into the arena `t` that this function took from its caller free there? (`Keep::asks_leave`)
    fn leave(&mut self, t: Target) -> Value {
        let ksd = match self.ksd {
            Some(d) => self.b.use_var(d),
            None => self.int(0),
        };
        if t == Target::Outer {
            return ksd;
        }
        let (ks, own) = (self.b.use_var(self.ks.unwrap()), self.int(1));
        self.b.ins().select(ks, ksd, own)
    }
    fn exit(&mut self, mark: Option<Value>, sv: Option<Value>) {
        if let Some(sv) = sv {
            self.sides.pop();
            self.rt("tn_side_exit", &[sv]);
        }
        if mark.is_some_and(|m| self.regions.contains_key(&m)) {
            self.end_region(mark);
            self.open.pop();
        }
    }
    /// A value stored into data of the arena below keep loop `t`
    fn kept(&mut self, e: &'a Expr, ty: &Ty, t: Target) -> Value {
        if let Some(d) = self.keep.of_made(e) {
            let d = shape_lit(d);
            let v = self.stored(e, ty);
            let d = self.literal(Lit::Shape(d));
            let sv = self.sv(t);
            return self.rt("tn_keep_made", &[v, sv, d]).unwrap();
        }
        if matches!(e.k, EK::Struct(..) | EK::Array(_) | EK::Map(_)) || matches!(e.k, EK::Closure(_, ref a) if !a.is_empty()) || matches!(e.k, EK::Variant(_, _, ref a) if !a.is_empty() && !e.ty.is_plain_enum()) {
            self.keep_to = Some(t);
        }
        let v = self.stored(e, ty);
        self.keep_to = None;
        if e.ty == Ty::Str && matches!(e.k, EK::Str(_)) {
            // a literal is never freed, so it needs no copy
            let sv = self.sv(t);
            return self.rt("tn_keep_str", &[v, sv]).unwrap();
        }
        self.keep_str(v, &e.ty, Some(t))
    }
    fn value(&mut self, e: &'a Expr, ty: &Ty, keep: Option<Target>) -> Value {
        match keep {
            Some(t) => self.kept(e, ty, t),
            None => self.stored(e, ty),
        }
    }
    fn keep_str(&mut self, v: Value, ty: &Ty, keep: Option<Target>) -> Value {
        match keep {
            // an object gets a reference of the older arena (spec/modules/objc.md)
            Some(t) if *ty == Ty::Obj => {
                let sv = self.sv(t);
                self.rt("tn_keep_obj", &[v, sv]).unwrap()
            }
            Some(t) if ty.counted() => {
                let sv = self.sv(t);
                self.rt("tn_keep_handle", &[v, sv]).unwrap()
            }
            Some(t) if *ty == Ty::Str => {
                let sv = self.sv(t);
                self.rt(self.keep.text(t), &[v, sv]).unwrap()
            }
            _ => v,
        }
    }
    /// Memory of `n` bytes, in the older arena of keep loop `to` if there is one
    fn alloc(&mut self, n: Value, to: Option<Target>) -> Value {
        match to {
            Some(t) => {
                let sv = self.sv(t);
                self.rt("tn_alloc_in", &[sv, n]).unwrap()
            }
            None => self.rt("tn_alloc", &[n]).unwrap(),
        }
    }
    fn release(&mut self, mark: Option<Value>) {
        if let Some(m) = mark {
            self.rt("tn_release", &[m]);
            if let Some(&r) = self.regions.get(&m) {
                self.rt("tn_del_round", &[r]);
            }
        }
    }
    /// `tn_mark`, and the region that begins there in a program with `delete`
    fn new_mark(&mut self) -> Option<Value> {
        let m = self.rt("tn_mark", &[]);
        if self.p.has_delete() {
            let r = self.rt("tn_del_in", &[]).unwrap();
            self.regions.insert(m.unwrap(), r);
        }
        m
    }
    /// The same for a loop, until `exit`
    fn loop_mark(&mut self) -> Option<Value> {
        let m = self.new_mark();
        self.open.extend(self.regions.get(&m.unwrap()));
        m
    }
    fn end_region(&mut self, mark: Option<Value>) {
        if let Some(&r) = mark.and_then(|m| self.regions.get(&m)) {
            self.rt("tn_del_out", &[r]);
        }
    }
    /// The function returns: its region ends, or if it has none, those of the loops around this place.
    fn finish(&mut self) {
        match (self.mark, self.open.first()) {
            (Some(m), _) => {
                self.rt("tn_release", &[m]);
                self.end_region(Some(m));
            }
            (None, Some(&r)) => {
                self.rt("tn_del_out", &[r]);
            }
            _ => {}
        }
    }
    /// A struct whose field is read or written: one that `delete` may have freed is checked first (src/delete.rs).
    fn object(&mut self, x: &'a Expr) -> Value {
        let v = self.expr(x);
        self.alive(x, v);
        v
    }
    /// Stops when the object `v`, the value of `x`, was deleted.
    fn alive(&mut self, x: &Expr, v: Value) {
        if let Ty::Struct(s) = x.ty {
            if let Some(off) = self.p.mark_at(s, true) {
                let mark = self.load(Mem::Field, types::I32, v, off as i32 + 4);
                let gone = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, mark, 0);
                self.guard(gone, 35, x.sp.line, None, None);
            }
        }
    }
    /// The arena that `to` stands for, or null: the current one
    fn side(&mut self, to: Option<Target>) -> Value {
        match to {
            Some(t) => self.sv(t),
            None => self.int(0),
        }
    }
    fn set_own(&mut self, id: usize, v: i64) {
        if let Some(o) = self.own.get(&id).copied() {
            let v = self.int(v);
            self.b.def_var(o, v);
        }
    }
    /// The value of an expression that is only read, not kept: a growing text needs no copy there.
    fn peek(&mut self, e: &'a Expr) -> Value {
        match e.k {
            EK::Var(_, id) => self.b.use_var(self.vars[id]),
            _ => self.expr(e),
        }
    }
    fn concat(&mut self, v: &[Value]) -> Value {
        match v {
            [x] => *x,
            [a, b] => self.rt("tn_concat", &[*a, *b]).unwrap(),
            _ => {
                let s = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8 * v.len() as u32, 3));
                let p = self.b.ins().stack_addr(I, s, 0);
                for (i, x) in v.iter().enumerate() {
                    self.b.ins().store(MemFlagsData::trusted(), *x, p, 8 * i as i32);
                }
                let n = self.int(v.len() as i64);
                self.rt("tn_concat_n", &[p, n]).unwrap()
            }
        }
    }
    fn int(&mut self, v: i64) -> Value {
        self.b.ins().iconst(I, v)
    }
    fn fref(&mut self, id: FuncId) -> FuncRef {
        if let Some(r) = self.refs.get(&id) {
            return *r;
        }
        let r = self.declare(id);
        self.refs.insert(id, r);
        r
    }
    /// A call of function `f` of the program: direct, or with `--hot` through the table of `Env::hot`.
    fn call_user(&mut self, f: usize, a: &[Value]) -> cranelift::codegen::ir::Inst {
        let r = self.fref(self.env.ids[f].unwrap());
        // small functions of standard modules, which do not change, stay direct calls that Cranelift inlines
        let Some(table) = self.env.hot.filter(|_| self.env.inl.get(f).is_none_or(|x| x.is_none())) else { return self.b.ins().call(r, a) };
        let sig = self.b.func.dfg.ext_funcs[r].signature;
        let at = self.b.ins().iconst(I, (table + 8 * f) as i64);
        let code = self.b.ins().load(I, MemFlagsData::trusted(), at, 0);
        self.b.ins().call_indirect(sig, code, a)
    }
    /// `u8x16_shuffle(v, idx)` of the simd module on ARM64: one table lookup (`tbl`) of the 16 lanes, which the
    /// module's code does with a call of `v[i]` per lane. An index past 15 calls the module's code, which stops with
    /// its error of the first such lane.
    fn shuffle(&mut self, f: usize, a: &[Value]) -> Option<Vec<Value>> {
        let func = &self.p.funcs[f];
        if func.name != "u8x16_shuffle" || self.p.std_at(func.sp) != Some("simd") || a.len() != 32 {
            return None;
        }
        if self.env.isa.name() != "aarch64" {
            return None;
        }
        let fl = MemFlagsData::trusted();
        let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 32, 4));
        let at = self.b.ins().stack_addr(I, slot, 0);
        for (i, v) in a.iter().enumerate() {
            self.b.ins().istore8(fl, *v, at, i as i32);
        }
        let v = self.b.ins().load(types::I8X16, fl, at, 0);
        let idx = self.b.ins().load(types::I8X16, fl, at, 16);
        let most = self.b.ins().iconst(types::I8, 15);
        let most = self.b.ins().splat(types::I8X16, most);
        let past = self.b.ins().icmp(IntCC::UnsignedGreaterThan, idx, most);
        let past = self.b.ins().vany_true(past);
        let (slow, fast, join) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
        let lane = ct(&Ty::U8.val());
        for _ in 0..16 {
            self.b.append_block_param(join, lane);
        }
        self.b.set_cold_block(slow);
        self.b.ins().brif(past, slow, &[], fast, &[]);
        self.b.switch_to_block(slow);
        self.b.seal_block(slow);
        let c = self.call_user(f, a);
        let r: Vec<BlockArg> = self.b.inst_results(c).iter().map(|x| BlockArg::Value(*x)).collect();
        self.b.ins().jump(join, &r);
        self.b.switch_to_block(fast);
        self.b.seal_block(fast);
        let out = self.b.ins().swizzle(v, idx);
        self.b.ins().store(fl, out, at, 0);
        let r: Vec<BlockArg> = (0..16).map(|i| BlockArg::Value(self.b.ins().uload8(lane, fl, at, i))).collect();
        self.b.ins().jump(join, &r);
        self.b.switch_to_block(join);
        self.b.seal_block(join);
        Some(self.b.block_params(join).to_vec())
    }
    /// Same as `Module::declare_func_in_func`, which needs the module itself.
    fn declare(&mut self, id: FuncId) -> FuncRef {
        let d = self.env.decls.get_function_decl(id);
        let signature = self.b.func.import_signature(d.signature.clone());
        let name = self.b.func.declare_imported_user_function(UserExternalName { namespace: 0, index: id.as_u32() });
        let name = ExternalName::user(name);
        self.b.func.import_function(ExtFuncData { name, signature, colocated: d.linkage.is_final(), patchable: false })
    }
    fn rt(&mut self, n: &str, a: &[Value]) -> Option<Value> {
        let r = self.fref(self.env.rt[n]);
        if self.env.win && wide(n) {
            // see compile(): i128 as two halves, an i128 result through memory
            let ret = RUNTIME.iter().any(|(m, _, r)| *m == n && *r == Some(W));
            let slot = ret.then(|| self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 4)));
            let out = slot.map(|s| self.b.ins().stack_addr(I, s, 0));
            let mut args: Vec<Value> = out.into_iter().collect();
            for &v in a {
                if self.b.func.dfg.value_type(v) == W {
                    let (lo, hi) = self.b.ins().isplit(v);
                    args.extend([lo, hi]);
                } else {
                    args.push(v);
                }
            }
            let c = self.b.ins().call(r, &args);
            return match out {
                Some(p) => Some(self.b.ins().load(W, MemFlagsData::trusted(), p, 0)),
                None => self.b.inst_results(c).first().copied(),
            };
        }
        let c = self.b.ins().call(r, a);
        self.b.inst_results(c).first().copied()
    }
    fn load(&mut self, m: Mem, t: Type, p: Value, off: i32) -> Value {
        // Cranelift may delay reading a length that never changes until after the text was freed
        let m = if matches!(m, Mem::StrLen) && self.frees { Mem::Header } else { m };
        self.b.ins().load(t, m.flags(), p, off)
    }
    fn store(&mut self, m: Mem, v: Value, p: Value, off: i32) {
        self.b.ins().store(m.flags(), v, p, off);
    }
    /// Read what is stored as a `t`; gives a `t.val()`.
    fn get(&mut self, m: Mem, t: &Ty, p: Value, off: i32) -> Value {
        if self.p.is_value(t) {
            let vs = self.vload(m, t, p, off);
            return self.boxed(t, &vs, None);
        }
        let (f, i) = (m.flags(), types::I32);
        match t {
            Ty::I8 => self.b.ins().sload8(i, f, p, off),
            Ty::U8 => self.b.ins().uload8(i, f, p, off),
            Ty::I16 => self.b.ins().sload16(i, f, p, off),
            Ty::U16 => self.b.ins().uload16(i, f, p, off),
            Ty::U32 => self.b.ins().uload32(f, p, off),
            _ => self.load(m, ct(t), p, off),
        }
    }
    /// Store a `t.val()`, or a long that fits, as a `t`.
    fn set(&mut self, m: Mem, t: &Ty, v: Value, p: Value, off: i32) {
        if self.p.is_value(t) {
            let vs = self.vload(Mem::Item, t, v, 0);
            return self.vstore(m, t, &vs, p, off);
        }
        let f = m.flags();
        match t {
            Ty::I8 | Ty::U8 => self.b.ins().istore8(f, v, p, off),
            Ty::I16 | Ty::U16 => self.b.ins().istore16(f, v, p, off),
            Ty::U32 => self.b.ins().istore32(f, v, p, off),
            _ => self.b.ins().store(f, v, p, off),
        };
    }
    /// Bytes of a `t` in an array or a field.
    fn size(&self, t: &Ty) -> i64 {
        match (self.p.value(t), self.p.venum(t)) {
            (Some(s), _) => self.p.structs[s].vat.size,
            (_, Some(e)) => self.p.enums[e].vat.size,
            _ => t.size(),
        }
    }
    fn vload(&mut self, m: Mem, t: &Ty, p: Value, off: i32) -> Vec<Value> {
        let l = leaves(self.p, t);
        l.iter().map(|(t, o)| self.get(m, t, p, off + o)).collect()
    }
    fn vstore(&mut self, m: Mem, t: &Ty, vs: &[Value], p: Value, off: i32) {
        let l = leaves(self.p, t);
        for ((t, o), v) in l.iter().zip(vs) {
            self.set(m, t, *v, p, off + o);
        }
    }
    /// A copy of a value struct on the heap, where a single value is needed: in a map or a closure, or for code
    /// that does not know value structs. In the older arena of keep loop `to` if there is one.
    fn boxed(&mut self, t: &Ty, vs: &[Value], to: Option<Target>) -> Value {
        let n = self.int(self.size(t).max(8));
        let p = self.alloc(n, to);
        self.vstore(Mem::Item, t, vs, p, 0);
        p
    }
    /// The same for a value of `map`, whose boxes `delete` gives back
    fn boxed_in(&mut self, map: &Ty, t: &Ty, vs: &[Value], to: Option<Target>) -> Value {
        let n = self.p.deletes_boxes(map);
        if n == 0 {
            return self.boxed(t, vs, to);
        }
        let (sv, n) = (self.side(to), self.int(n));
        let p = self.rt("tn_del_box", &[sv, n]).unwrap();
        self.vstore(Mem::Item, t, vs, p, 0);
        p
    }
    /// A `t` in memory: the leaves of a value struct, else one value.
    fn get_at(&mut self, m: Mem, t: &Ty, p: Value, off: i32) -> Vec<Value> {
        match self.p.is_value(t) {
            true => self.vload(m, t, p, off),
            false => vec![self.get(m, t, p, off)],
        }
    }
    fn put_at(&mut self, m: Mem, t: &Ty, vs: &[Value], p: Value, off: i32) {
        match self.p.is_value(t) {
            true => self.vstore(m, t, vs, p, off),
            false => self.set(m, t, vs[0], p, off),
        }
    }
    /// Set local `id` to `vs`: the leaves of a value struct, else one value.
    fn def_local(&mut self, id: usize, vs: Vec<Value>) {
        if self.vv[id].is_empty() {
            self.b.def_var(self.vars[id], vs[0]);
        } else {
            for (x, v) in self.vv[id].clone().into_iter().zip(vs) {
                self.b.def_var(x, v);
            }
        }
    }
    /// The value of `e`: the leaves of a value struct, else one value.
    fn ev(&mut self, e: &'a Expr) -> Vec<Value> {
        match self.p.is_value(&e.ty) {
            true => self.vexpr(e),
            false => vec![self.expr(e)],
        }
    }
    /// The same for a value that will be stored as a `t`.
    fn evs(&mut self, e: &'a Expr, t: &Ty) -> Vec<Value> {
        match self.p.is_value(&e.ty) {
            true => self.vexpr(e),
            false => {
                // a leaf has the type that reading the field gives, which may be narrower than `e`
                let v = self.stored(e, t);
                vec![self.narrowed(v, t)]
            }
        }
    }
    /// `v` in the register type of a `t`, in which it fits: a long may be stored in a u16, for one.
    fn narrowed(&mut self, v: Value, t: &Ty) -> Value {
        let want = ct(&t.val());
        let have = self.b.func.dfg.value_type(v);
        match (have.is_int() && want.is_int(), have.bits().cmp(&want.bits())) {
            (true, std::cmp::Ordering::Greater) => self.b.ins().ireduce(want, v),
            (true, std::cmp::Ordering::Less) => self.b.ins().uextend(want, v),
            _ => v,
        }
    }
    /// Find a place to assign to; see `Place`.
    fn place(&mut self, e: &'a Expr) -> Place {
        match &e.k {
            EK::Var(_, id) => Place::Vars(self.vv[*id].clone()),
            EK::Field(x, _, _, i) => match self.p.value(&x.ty) {
                Some(s) => {
                    let pl = self.place(x);
                    self.sub(pl, s, *i)
                }
                None => {
                    let x = self.object(x);
                    let (off, _) = self.field(e, *i);
                    Place::Mem(Mem::Field, x, off)
                }
            },
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let p = self.map_at(m, kv, &k.ty, e.sp.line);
                let b = self.load(Mem::Item, I, p, 0);
                Place::Entry(m, kv, k.ty.clone(), b, 0)
            }
            EK::Index(a, i) => {
                let t = self.p.place(e).clone();
                let av = self.expr(a);
                let iv = self.expr(i);
                let iv = self.index(Mem::Header, av, iv, e.sp.line);
                Place::Item(av, iv, 0, t)
            }
            _ => unreachable!("not a place"),
        }
    }
    /// Field `f` of value struct `s` at place `pl`.
    fn sub(&mut self, pl: Place, s: usize, f: usize) -> Place {
        let off = self.p.structs[s].vat.off[f];
        match pl {
            Place::Vars(v) => Place::Vars(v[field_leaves(self.p, s, f)].to_vec()),
            Place::Item(a, i, o, t) => Place::Item(a, i, o + off, t),
            Place::Mem(m, p, o) => Place::Mem(m, p, o + off),
            Place::Entry(m, k, t, b, o) => Place::Entry(m, k, t, b, o + off),
        }
    }
    /// The place `pl` of `l` after `r` ran, which may have removed the item or the key, put another value there, or
    /// deleted the object.
    fn again(&mut self, pl: Place, l: &Expr, r: &Expr, line: usize) -> Place {
        match pl {
            Place::Mem(m, p, o) if !r.is_quiet(self.p) => {
                let mut l = l;
                while let EK::Field(x, ..) = &l.k {
                    if self.p.value(&x.ty).is_none() {
                        self.alive(x, p);
                        break;
                    }
                    l = x;
                }
                Place::Mem(m, p, o)
            }
            Place::Item(a, i, o, t) if !r.is_quiet(self.p) => {
                let i = self.index(Mem::Header, a, i, line);
                Place::Item(a, i, o, t)
            }
            Place::Entry(m, k, t, _, o) if !r.is_quiet(self.p) => {
                let p = self.map_at(m, k, &t, line);
                let b = self.load(Mem::Item, I, p, 0);
                Place::Entry(m, k, t, b, o)
            }
            pl => pl,
        }
    }
    /// Memory of a place, found again for an item.
    fn mem_of(&mut self, pl: &Place) -> (Mem, Value, i32) {
        match pl {
            Place::Item(a, i, o, t) => {
                let p = self.slot(*a, *i, t);
                (Mem::Item, p, *o)
            }
            Place::Mem(m, p, o) => (*m, *p, *o),
            Place::Entry(_, _, _, b, o) => (Mem::Item, *b, *o),
            Place::Vars(_) => unreachable!(),
        }
    }
    /// Store a `t` (leaves of a value struct, else one value) at a place.
    fn put(&mut self, pl: &Place, t: &Ty, vs: &[Value]) {
        if let Place::Vars(v) = pl {
            for (x, y) in v.iter().zip(vs) {
                self.b.def_var(*x, *y);
            }
            return;
        }
        let (m, p, o) = self.mem_of(pl);
        self.put_at(m, t, vs, p, o);
    }
    fn take(&mut self, pl: &Place, t: &Ty) -> Vec<Value> {
        if let Place::Vars(v) = pl {
            return v.iter().map(|x| self.b.use_var(*x)).collect();
        }
        let (m, p, o) = self.mem_of(pl);
        self.get_at(m, t, p, o)
    }
    /// Stop when `v`, with values in `rg`, does not fit in a `t`.
    fn fit(&mut self, v: Value, rg: Rg, t: &Ty, line: usize) {
        let to = t.rg();
        if !matches!(t, Ty::Float | Ty::F32) && !within(rg, to) {
            let x = if to.0 == 0 { v } else { self.b.ins().iadd_imm_s(v, -to.0) };
            let bad = self.b.ins().icmp_imm_u(IntCC::UnsignedGreaterThan, x, to.1 - to.0);
            let k = self.int(t.kind());
            self.guard(bad, 17, line, Some(v), Some(k));
        }
    }
    /// The value of `e`, which will be stored as a `t`.
    fn stored(&mut self, e: &'a Expr, t: &Ty) -> Value {
        let v = self.expr(e);
        if t.small() {
            self.fit(v, e.rg, t, e.sp.line);
        }
        v
    }
    /// An int, bool or enum as 64 bits.
    fn wide(&mut self, v: Value) -> Value {
        match self.b.func.dfg.value_type(v) {
            I | F => v,
            types::I32 => self.b.ins().sextend(I, v),
            _ => self.b.ins().uextend(I, v),
        }
    }
    /// The length of an array, map or str, as 64 bits.
    fn len(&mut self, m: Mem, x: Value) -> Value {
        let n = self.load(m, types::I32, x, 0);
        self.b.ins().uextend(I, n)
    }
    fn set_len(&mut self, x: Value, n: Value) {
        let n = self.b.ins().ireduce(types::I32, n);
        self.store(Mem::Header, n, x, 0);
    }
    /// Stop with a runtime error when `bad` is true. This is a trap, which costs less than a call:
    /// the signal handler of the runtime finds the code and line in a table, see `trap_table`.
    fn stop(&mut self, bad: Value, code: u8, line: usize) {
        self.b.set_srcloc(SourceLoc::new(line as u32));
        self.b.ins().trapnz(bad, TrapCode::unwrap_user(code));
    }
    /// Each round of a loop of an embedded program: when the host stopped the call (fledge_interrupt) or its time
    /// is up, call the function at `poll.1` with the flags and the line; it does not return (embed_jit.rs).
    fn poll(&mut self, line: usize) {
        let (flags, stopped) = self.env.poll;
        if flags == 0 {
            return;
        }
        let at = self.int(flags as i64);
        let set = self.b.ins().load(types::I16, MemFlagsData::trusted(), at, 0);
        let (fail, ok) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(fail);
        self.b.ins().brif(set, fail, &[], ok, &[]);
        self.b.switch_to_block(fail);
        self.b.seal_block(fail);
        let (f, l) = (self.int(stopped as i64), self.int(line as i64));
        let mut sig = Signature::new(self.env.isa.default_call_conv());
        sig.params.extend([AbiParam::new(I), AbiParam::new(I)]);
        let sig = self.b.import_signature(sig);
        self.b.ins().call_indirect(sig, f, &[at, l]);
        self.b.ins().trap(TrapCode::unwrap_user(1));
        self.b.switch_to_block(ok);
        self.b.seal_block(ok);
    }
    /// The same with values for the message.
    fn guard(&mut self, bad: Value, code: i64, line: usize, a: Option<Value>, b: Option<Value>) {
        let (fail, ok) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(fail);
        self.b.ins().brif(bad, fail, &[], ok, &[]);
        self.b.switch_to_block(fail);
        self.b.seal_block(fail);
        let (c, l, z) = (self.int(code), self.int(line as i64), self.int(0));
        let (a, b) = (self.wide(a.unwrap_or(z)), self.wide(b.unwrap_or(z)));
        self.rt("tn_panic", &[c, l, a, b]);
        self.b.ins().trap(TrapCode::unwrap_user(1));
        self.b.switch_to_block(ok);
        self.b.seal_block(ok);
    }
    /// Check index `i` of `x`, an int or long, and give it as 64 bits.
    fn index(&mut self, m: Mem, x: Value, i: Value, line: usize) -> Value {
        let mut len = self.load(m, types::I32, x, 0);
        let long = self.b.func.dfg.value_type(i) == I;
        if long {
            len = self.b.ins().uextend(I, len);
        }
        let bad = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, i, len);
        self.guard(bad, 1, line, Some(i), Some(len));
        if long { i } else { self.b.ins().uextend(I, i) }
    }
    fn item(&mut self, a: Value, i: Value, t: &Ty, line: usize) -> Value {
        let i = self.index(Mem::Header, a, i, line);
        self.slot(a, i, t)
    }
    fn slot(&mut self, a: Value, i: Value, t: &Ty) -> Value {
        let data = self.load(Mem::Header, I, a, 8);
        self.nth(data, i, t)
    }
    fn nth(&mut self, data: Value, i: Value, t: &Ty) -> Value {
        let size = self.size(t);
        let off = if size.count_ones() == 1 {
            let k = size.trailing_zeros() as i64;
            if k == 0 {
                i
            } else {
                self.b.ins().ishl_imm_s(i, k)
            }
        } else {
            self.b.ins().imul_imm_s(i, size)
        };
        self.b.ins().iadd(data, off)
    }
    /// Before something is added to `x`, an array or map of type `t`: was it deleted?
    fn undeleted(&mut self, t: &Ty, x: Value, ln: usize) {
        if self.p.deletes_data(t).is_some() {
            let (map, l) = (self.int(matches!(t, Ty::Map(..)) as i64), self.int(ln as i64));
            self.rt("tn_del_alive", &[x, map, l]);
        }
    }
    /// Add `v` to the end of `x`, an array of `t`.
    fn push(&mut self, x: Value, t: &Ty, v: &[Value]) {
        self.push_in(x, t, v, None)
    }
    /// The same; new room comes from the older arena of a keep loop when `sv` is its saved arena.
    fn push_in(&mut self, x: Value, t: &Ty, v: &[Value], sv: Option<Value>) {
        let len = self.room(x, t, sv);
        let i = self.b.ins().uextend(I, len);
        let p = self.slot(x, i, t);
        self.put_at(Mem::Item, t, v, p, 0);
        let n = self.b.ins().iadd_imm_s(len, 1);
        self.store(Mem::Header, n, x, 0);
    }
    /// Room for one more item in array x, in the arena below sv; gives its length.
    fn room(&mut self, x: Value, t: &Ty, sv: Option<Value>) -> Value {
        let len = self.load(Mem::Header, types::I32, x, 0);
        let cap = self.load(Mem::Header, types::I32, x, 4);
        let (grow, ok) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(grow);
        let full = self.b.ins().icmp(IntCC::Equal, len, cap);
        self.b.ins().brif(full, grow, &[], ok, &[]);
        self.b.switch_to_block(grow);
        self.b.seal_block(grow);
        let s = self.int(self.size(t));
        match sv {
            Some(sv) => self.rt("tn_grow_in", &[x, s, sv]),
            None => self.rt("tn_grow", &[x, s]),
        };
        self.b.ins().jump(ok, &[]);
        self.b.switch_to_block(ok);
        self.b.seal_block(ok);
        len
    }

    /// Address of the value of a key, which must exist.
    fn map_at(&mut self, m: Value, k: Value, kt: &Ty, line: usize) -> Value {
        let (s, l) = (self.int(key_str(kt)), self.int(line as i64));
        let k = self.bits(kt, k);
        self.rt("tn_map_at", &[m, k, s, l]).unwrap()
    }
    fn map_put(&mut self, m: Value, k: Value, kt: &Ty, v: Value, vt: &Ty) {
        let s = self.int(key_str(kt));
        let k = self.bits(kt, k);
        let p = self.rt("tn_map_put", &[m, k, s]).unwrap();
        self.set_val(vt, v, p);
    }

    /// Read the value of a map entry. An i128 is behind a pointer there.
    fn get_val(&mut self, t: &Ty, p: Value) -> Value {
        if self.p.is_value(t) {
            let b = self.load(Mem::Item, I, p, 0);
            let vs = self.vload(Mem::Item, t, b, 0);
            return self.boxed(t, &vs, None);
        }
        if !t.is_128() {
            return self.get(Mem::Item, t, p, 0);
        }
        let p = self.load(Mem::Item, I, p, 0);
        self.load(Mem::Item, W, p, 0)
    }
    fn set_val(&mut self, t: &Ty, v: Value, p: Value) {
        if self.p.is_value(t) {
            return self.store(Mem::Item, v, p, 0); // a box of its own
        }
        if !t.is_128() {
            return self.set(Mem::Item, t, v, p, 0);
        }
        let v = self.rt("tn_box", &[v]).unwrap();
        self.store(Mem::Item, v, p, 0);
    }

    fn block(&mut self, b: &'a [Stmt]) {
        // A square proved in one branch never reaches a sibling or the code after the branch.
        let mut square = None;
        for s in b {
            let outer = self.counters.len();
            if let SK::For(_, _, start, limit, body, id) = &s.k {
                if let Some(n) = fast::var(limit) {
                    if start.ty == Ty::Int && limit.ty == Ty::Int && matches!(start.k, EK::Int(0))
                        && (square == Some(n) || self.counters.iter().any(|&(_, bound)| bound == n))
                        && !body.iter().any(|x| writes_int(x, n) || writes_int(x, *id))
                    {
                        self.counters.push((*id, n));
                    }
                }
            }
            self.stmt(s);
            self.counters.truncate(outer);
            square = checked_square(s).or(square).filter(|&n| !writes_int(s, n));
        }
    }

    /// The largest product is (n-1)*n and the largest sum is n²-1. Neither can overflow.
    /// This proof says nothing about the actual array length. Its bounds check stays.
    fn linear_index(&mut self, l: &'a Expr, r: &'a Expr) -> Option<Value> {
        let EK::Bin(Op::Mul, i, n) = &l.k else { return None };
        if [l, i, n, r].iter().any(|x| x.ty != Ty::Int) { return None }
        let limit = fast::var(n)?;
        if !self.counters.contains(&(fast::var(i)?, limit)) || !self.counters.contains(&(fast::var(r)?, limit)) {
            return None;
        }
        let (i, n, j) = (self.peek(i), self.peek(n), self.peek(r));
        let product = self.b.ins().imul(i, n);
        Some(self.b.ins().iadd(product, j))
    }
    fn stmt(&mut self, s: &'a Stmt) {
        if crate::profile::on() {
            self.b.set_srcloc(SourceLoc::new(s.sp.line as u32));
        }
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(_, _, _, _, _, e, id) => {
                let v = match self.keep.of_let(s, *id) {
                    Some(t) => vec![self.kept(e, &e.ty, t)], // see `born` in own.rs
                    None => self.ev(e),
                };
                self.def_local(*id, v);
                self.set_own(*id, 0);
            }
            SK::Assign(l, op, r) if self.p.is_value(&l.ty) || matches!(&l.k, EK::Field(x, ..) if self.p.value(&x.ty).is_some()) => {
                self.assign_value(s, l, *op, r);
            }
            SK::Assign(l, op, r) => {
                let ln = l.sp.line;
                let keep = self.keep.of_store(s);
                match &l.k {
                    EK::Var(_, id) if self.own.contains_key(id) => {
                        let Some(x) = appended(*id, *op, r) else {
                            if let (Some(t), None) = (keep, op) {
                                let v = self.expr(r);
                                let (old, own, sv) = (self.b.use_var(self.vars[*id]), self.b.use_var(self.own[id]), self.sv(t));
                                let v = self.rt("tn_set_in", &[old, own, v, sv]).unwrap();
                                self.b.def_var(self.vars[*id], v);
                                self.set_own(*id, 1);
                                return;
                            }
                            let v = self.value(r, &l.ty, keep);
                            self.b.def_var(self.vars[*id], v);
                            self.set_own(*id, 0);
                            return;
                        };
                        let mut v: Vec<Value> = x.iter().map(|x| self.peek(x)).collect();
                        if v.len() > 1 {
                            v = vec![self.concat(&v)]; // one call for the variable, which may also be one of the pieces
                        }
                        let (old, own) = (self.b.use_var(self.vars[*id]), self.b.use_var(self.own[id]));
                        let v = match keep {
                            Some(t) => {
                                let sv = self.sv(t);
                                self.rt("tn_append_in", &[old, own, v[0], sv]).unwrap()
                            }
                            None => self.rt("tn_append", &[old, own, v[0]]).unwrap(),
                        };
                        self.b.def_var(self.vars[*id], v);
                        self.set_own(*id, 1);
                    }
                    EK::Var(_, id) => {
                        let v = match op {
                            Some(op) => {
                                let old = self.b.use_var(self.vars[*id]);
                                let v = self.update(*op, &l.ty, old, r, ln, l.rg);
                                self.keep_str(v, &l.ty, keep)
                            }
                            None => self.value(r, &l.ty, keep),
                        };
                        if self.keep.of_drop(s).is_some() {
                            let old = self.b.use_var(self.vars[*id]);
                            self.drop_old(s, keep, old);
                        }
                        self.b.def_var(self.vars[*id], v);
                    }
                    EK::Field(of, _, _, i) => {
                        let x = self.object(of);
                        let (off, t) = self.field(l, *i);
                        let v = match op {
                            Some(op) => {
                                let old = self.get(Mem::Field, t, x, off);
                                let v = self.update(*op, t, old, r, ln, t.rg());
                                self.keep_str(v, t, keep)
                            }
                            None => self.value(r, t, keep),
                        };
                        if !r.is_quiet(self.p) {
                            self.alive(of, x);
                        }
                        if self.keep.of_drop(s).is_some() {
                            let old = self.get(Mem::Field, t, x, off);
                            self.drop_rest(s, keep, old, v);
                            self.drop_old(s, keep, old);
                        }
                        self.set(Mem::Field, t, v, x, off);
                    }
                    EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                        let t = self.p.place(l);
                        let mark = if keep.is_none() && crate::values::made_key(self.p, a, k, r) { self.rt("tn_mark", &[]) } else { None };
                        let m = self.expr(a);
                        let kv = self.expr(k);
                        let Some(op) = op else {
                            self.undeleted(&a.ty, m, ln);
                            let v = self.value(r, t, keep);
                            match keep {
                                // in a function that took the caller's arena: freed only when the caller lets it
                                Some(to) if self.keep.asks_leave(to) && self.keep.of_drop(s).is_some() => {
                                    let (sk, kb, sv) = (self.int(key_str(&k.ty)), self.bits(&k.ty, kv), self.sv(to));
                                    let d = self.literal(Lit::Shape(shape_lit(self.keep.of_drop(s).unwrap())));
                                    let ksd = self.leave(to);
                                    let p = self.rt("tn_map_put_ks", &[m, kb, sk, sv, ksd, d]).unwrap();
                                    self.set_val(t, v, p);
                                }
                                Some(to) if self.keep.frees(to) && !self.keep.asks_leave(to) => {
                                    let (sk, kb, sv) = (self.int(key_str(&k.ty)), self.bits(&k.ty, kv), self.sv(to));
                                    let d = match self.keep.of_drop(s) {
                                        Some(d) => self.literal(Lit::Shape(shape_lit(d))),
                                        None => self.int(0),
                                    };
                                    let p = self.rt("tn_map_put_drop", &[m, kb, sk, sv, d]).unwrap();
                                    self.set_val(t, v, p);
                                }
                                Some(to) => {
                                    let (sk, kb, sv) = (self.int(key_str(&k.ty)), self.bits(&k.ty, kv), self.sv(to));
                                    let p = self.rt("tn_map_put_in", &[m, kb, sk, sv]).unwrap();
                                    self.set_val(t, v, p);
                                }
                                None => match mark {
                                    Some(mark) => {
                                        let p = self.rt("tn_map_put_made", &[m, kv, mark]).unwrap();
                                        self.set_val(t, v, p);
                                    }
                                    None => self.map_put(m, kv, &k.ty, v, t),
                                },
                            }
                            return;
                        };
                        let mut p = self.map_at(m, kv, &k.ty, ln);
                        let old = self.get_val(t, p);
                        let v = self.update(*op, t, old, r, ln, t.rg());
                        let v = self.keep_str(v, t, keep);
                        if !r.is_simple() {
                            // the map may have changed in between
                            p = self.map_at(m, kv, &k.ty, ln);
                        }
                        if self.keep.of_drop(s).is_some() {
                            let old = self.load(Mem::Item, I, p, 0);
                            self.drop_old(s, keep, old);
                        }
                        self.set_val(t, v, p);
                        if let Some(mark) = mark.filter(|_| scalar(t)) {
                            self.rt("tn_release", &[mark]); // the key was there
                        }
                    }
                    EK::Index(a, i) => {
                        let t = self.p.place(l);
                        let a = self.expr(a);
                        let i = self.expr(i);
                        let v = match op {
                            Some(op) => {
                                let p = self.item(a, i, t, ln);
                                let old = self.get(Mem::Item, t, p, 0);
                                let v = self.update(*op, t, old, r, ln, t.rg());
                                let v = self.keep_str(v, t, keep);
                                if r.is_simple() {
                                    // nothing ran in between, so the array did not move
                                    if self.keep.of_drop(s).is_some() {
                                        self.drop_old(s, keep, old);
                                    }
                                    self.set(Mem::Item, t, v, p, 0);
                                    return;
                                }
                                v
                            }
                            None => self.value(r, t, keep),
                        };
                        let p = self.item(a, i, t, ln);
                        if self.keep.of_drop(s).is_some() {
                            let old = self.get(Mem::Item, t, p, 0);
                            self.drop_rest(s, keep, old, v);
                            self.drop_old(s, keep, old);
                        }
                        self.set(Mem::Item, t, v, p, 0);
                    }
                    _ => unreachable!(),
                }
            }
            SK::Expr(e) => {
                self.expr_opt(e);
            }
            SK::If(c, x, y) => {
                let c = self.expr(c);
                let mut vars = vec![];
                let budget = &mut { SHORT };
                let kept = x.iter().chain(y.iter()).any(|s| self.keep.stores.contains_key(&(s as *const Stmt))); // those need their own code
                if !kept && short_arm(x, &mut vars, budget) && short_arm(y, &mut vars, budget) && vars.iter().all(|v| self.vv[*v].is_empty()) {
                    self.select(c, x, y, &vars);
                    return;
                }
                let (t, e, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                if crate::fast::stops(x) {
                    self.b.set_cold_block(t); // a false contract (src/contracts.rs)
                }
                self.b.ins().brif(c, t, &[], e, &[]);
                for (blk, body) in [(t, x), (e, y)] {
                    self.b.switch_to_block(blk);
                    self.b.seal_block(blk);
                    if blk == e {
                        if let Some(&(v, arena, _)) = self.keep.discard.get(&(s as *const Stmt)) {
                            let old = self.b.use_var(self.vars[v]);
                            self.drop_old(s, Some(arena), old);
                        }
                    }
                    self.block(body);
                    self.b.ins().jump(end, &[]);
                }
                self.b.switch_to_block(end);
                self.b.seal_block(end);
            }
            SK::While(c, body) => {
                self.preload(body);
                let (mark, sv) = self.cleaner(s, Some(c), body);
                let (inner, next, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                // A short condition is tested before the loop and again at its end, which saves a jump per round.
                let twice = short(c, &mut { SHORT });
                if !twice {
                    self.b.ins().jump(next, &[]);
                    self.b.switch_to_block(next);
                    self.poll(s.sp.line);
                }
                let v = self.expr(c);
                self.b.ins().brif(v, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                if !twice {
                    self.b.seal_block(inner);
                }
                self.round(s, mark, sv);
                self.loops.push((next, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(next, &[]);
                self.b.seal_block(next);
                if twice {
                    self.b.switch_to_block(next);
                    self.poll(s.sp.line);
                    let v = self.expr(c);
                    self.b.ins().brif(v, inner, &[], end, &[]);
                    self.b.seal_block(inner);
                }
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                self.release(mark);
                self.exit(mark, sv);
            }
            SK::For(_, _, from, z, body, id) => {
                let a = self.expr(from);
                let z = self.expr(z);
                self.preload(body);
                let (mark, sv) = self.cleaner(s, None, body);
                let var = self.vars[*id];
                self.b.def_var(var, a);
                let (inner, next, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                let word = if self.tr.is_some() || crate::profile::on() { None } else { word_update(body, *id) };
                let word = word.map(|(id, x, mask)| {
                    let tmp = self.b.declare_var(types::I32);
                    let init = self.b.use_var(self.vars[id]);
                    let lo = self.b.ins().ireduce(types::I32, init);
                    self.b.def_var(tmp, lo);
                    (id, x, mask, tmp, self.b.create_block())
                });
                let less = if from.ty == Ty::U64 { IntCC::UnsignedLessThan } else { IntCC::SignedLessThan };
                let c = self.b.ins().icmp(less, a, z);
                self.b.ins().brif(c, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.round(s, mark, sv);
                self.loops.push((next, end));
                if let Some((id, x, mask, tmp, _)) = word {
                    let old = self.b.use_var(tmp);
                    let lo = self.low(x, Some((id, old)));
                    let v = self.b.ins().band_imm_u(lo, mask as i64);
                    self.b.def_var(tmp, v);
                } else {
                    self.block(body);
                }
                self.loops.pop();
                self.b.ins().jump(next, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
                self.poll(s.sp.line);
                let i = self.b.use_var(var);
                let i = self.b.ins().iadd_imm_s(i, 1);
                self.b.def_var(var, i);
                let c = self.b.ins().icmp(less, i, z);
                self.b.ins().brif(c, inner, &[], word.map_or(end, |w| w.4), &[]);
                self.b.seal_block(inner);
                // Only a nonempty loop overwrites the original high bits.
                if let Some((id, _, _, tmp, done)) = word {
                    self.b.switch_to_block(done);
                    self.b.seal_block(done);
                    let lo = self.b.use_var(tmp);
                    let v = self.b.ins().uextend(I, lo);
                    self.b.def_var(self.vars[id], v);
                    self.b.ins().jump(end, &[]);
                }
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                self.release(mark);
                self.exit(mark, sv);
            }
            SK::Each(_, _, a, body, id) if crate::own::lazy_split(a) => {
                // the pieces one by one, without the array (see the same in cgen.rs)
                let EK::Call(_, _, args, _) = &a.k else { unreachable!() };
                let x = self.expr(&args[0]);
                let sep = self.expr(&args[1]);
                self.preload(body);
                let (mark, sv) = self.cleaner(s, None, body);
                let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
                let at = self.b.ins().stack_addr(I, slot, 0);
                let z = self.int(0);
                self.b.ins().store(MemFlagsData::trusted(), z, at, 0);
                let (head, inner, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                self.release(mark);
                let l = self.int(a.sp.line as i64);
                let at = self.b.ins().stack_addr(I, slot, 0);
                let p = self.rt("tn_split_next", &[x, sep, at, l]).unwrap();
                self.b.ins().brif(p, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                self.def_local(*id, vec![p]);
                self.loops.push((head, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(head, &[]);
                self.b.seal_block(head);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                self.release(mark);
                self.exit(mark, sv);
                if fresh_text(&args[0]) {
                    self.rt("tn_drop_text", &[x]);
                }
            }
            SK::Each(_, _, a, body, id) => {
                let x = self.expr(a);
                self.preload(body);
                let (mark, sv) = self.cleaner(s, None, body);
                let i = self.b.declare_var(I);
                let z = self.int(0);
                self.b.def_var(i, z);
                let (head, inner, next, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let iv = self.b.use_var(i);
                let len = self.len(Mem::Header, x); // again on every round: the body may push
                let c = self.b.ins().icmp(IntCC::SignedLessThan, iv, len);
                self.b.ins().brif(c, inner, &[], end, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                let v = match &a.ty {
                    Ty::Arr(t) => {
                        let p = self.slot(x, iv, t);
                        self.get_at(Mem::Item, t, p, 0)
                    }
                    _ => {
                        let p = self.b.ins().iadd(x, iv);
                        vec![self.b.ins().uload8(types::I32, MemFlagsData::trusted(), p, 4)]
                    }
                };
                self.def_local(*id, v);
                self.round(s, mark, sv);
                self.loops.push((next, end));
                self.block(body);
                self.loops.pop();
                self.b.ins().jump(next, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
                self.poll(s.sp.line);
                let iv = self.b.use_var(i);
                let iv = self.b.ins().iadd_imm_s(iv, 1);
                self.b.def_var(i, iv);
                self.b.ins().jump(head, &[]);
                self.b.seal_block(head);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                self.release(mark);
                self.exit(mark, sv);
            }
            SK::Return(e) => {
                match e {
                    Some(e) => {
                        if let Some(&k) = self.keep.below.get(&(s as *const Stmt)) {
                            self.keep_to = Some(Target::Loop(k));
                        }
                        let mut v = self.ev(e);
                        self.keep_to = None;
                        self.leave_sides(s, &e.ty, &mut v);
                        self.finish();
                        self.untrace();
                        self.b.ins().return_(&v);
                    }
                    None => {
                        self.leave_sides(s, &Ty::Void, &mut vec![]);
                        self.finish();
                        self.untrace();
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
                        let (a, b) = (self.peek(l), self.peek(r));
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
                self.stop(bad, 8, ln);
            }
            SK::Match(m) => {
                self.matching(m, None);
            }
        }
    }

    /// Returns the value of the arm that ran when `ty` is the type of the value (the leaves of a value struct).
    fn matching(&mut self, m: &'a Match, ty: Option<&Ty>) -> Vec<Value> {
        // a value enum: its leaves, the tag first
        let xs = if self.p.venum(&m.on.ty).is_some() { self.vexpr(&m.on) } else { vec![] };
        let x = if xs.is_empty() { self.expr(&m.on) } else { xs[0] };
        let end = self.b.create_block();
        let out: Vec<Value> = ty.map_or(vec![], |t| abi(self.p, t).into_iter().map(|c| self.b.append_block_param(end, c)).collect());
        let blocks: Vec<Block> = m.arms.iter().map(|_| self.b.create_block()).collect();
        if m.on.ty == Ty::Str {
            // the length first, here: most keys have another one, and need no call of tn_streq
            let len = self.load(Mem::StrLen, types::I32, x, 0);
            for (a, to) in m.arms.iter().zip(&blocks) {
                for k in a.keys.iter().filter(|_| !a.rest) {
                    let Key::Str(s) = k else { unreachable!() };
                    let (bytes, next) = (s.len() as i64, self.b.create_block());
                    let fits = self.b.ins().icmp_imm_u(IntCC::Equal, len, bytes);
                    let call = self.b.create_block();
                    self.b.ins().brif(fits, call, &[], next, &[]);
                    self.b.switch_to_block(call);
                    self.b.seal_block(call);
                    let s = self.literal(Lit::Str(s));
                    let same = self.rt("tn_streq", &[x, s]).unwrap();
                    self.b.ins().brif(same, *to, &[], next, &[]);
                    self.b.switch_to_block(next);
                    self.b.seal_block(next);
                }
                if a.rest {
                    self.b.ins().jump(*to, &[]);
                }
            }
        } else {
            let v = match m.on.ty {
                // 32 bits are enough for a tag and save a check before the jump table
                Ty::Enum(_, 1) => self.b.ins().uextend(types::I32, x),
                Ty::Enum(_, 2) => self.b.ins().uextend(types::I32, x),
                Ty::Enum(_, 0) if !xs.is_empty() => x,
                Ty::Enum(_, 0) => self.load(Mem::Variant, types::I32, x, 0),
                _ => x,
            };
            // all cases are covered, so without `_` the last arm needs no test
            let last = m.arms.iter().position(|a| a.rest).unwrap_or(m.arms.len() - 1);
            let mut s = Switch::new();
            for (a, to) in m.arms.iter().zip(&blocks).filter(|x| *x.1 != blocks[last]) {
                for k in &a.keys {
                    let Key::Int(k) = k else { unreachable!() };
                    s.set_entry(if m.on.ty == Ty::Int { *k as u32 as u128 } else { *k as u64 as u128 }, *to);
                }
            }
            s.emit(&mut self.b, v, blocks[last]);
        }
        for (a, blk) in m.arms.iter().zip(blocks) {
            self.b.switch_to_block(blk);
            self.b.seal_block(blk);
            for (i, id) in &a.binds {
                let var = self.vars[*id];
                let Ty::Enum(e, _) = m.on.ty else { unreachable!() };
                let Key::Int(k) = a.keys[0] else { unreachable!() };
                let of = &self.p.enums[e].variants[k as usize];
                let v = if xs.is_empty() { self.get_at(Mem::Variant, &of.tys[*i], x, of.vat.off[*i]) } else { xs[variant_leaves(self.p, e, k as usize, *i)].to_vec() };
                let _ = var;
                self.def_local(*id, v);
            }
            self.block(&a.body);
            match (&a.value, ty) {
                (Some(e), _) => {
                    let v: Vec<BlockArg> = self.ev(e).into_iter().map(BlockArg::from).collect();
                    self.b.ins().jump(end, &v);
                }
                (None, None) => {
                    self.b.ins().jump(end, &[]);
                }
                (None, Some(_)) => {
                    self.b.ins().trap(TrapCode::unwrap_user(1)); // the checker proved this is unreachable
                }
            }
        }
        self.b.switch_to_block(end);
        self.b.seal_block(end);
        out
    }
    /// Address of constant data.
    fn literal(&mut self, l: Lit<'a>) -> Value {
        let g = match self.data_refs.get(&l) {
            Some(g) => *g,
            None => {
                let index = self.data.len() as u32;
                self.data.push(l);
                let name = self.b.func.declare_imported_user_function(UserExternalName { namespace: DATA, index });
                let name = ExternalName::user(name);
                let g = self.b.create_global_value(GlobalValueData::Symbol { name, offset: 0.into(), colocated: true, tls: false });
                self.data_refs.insert(l, g);
                g
            }
        };
        self.b.ins().symbol_value(I, g)
    }

    /// Read array headers before a loop, so that Cranelift can reuse them inside it.
    /// This is only a hint: a load that turns out to be useless is removed.
    fn preload(&mut self, body: &[Stmt]) {
        let mut s = Scan::default();
        if s.block(body) {
            for id in s.arrays.iter().filter(|id| !s.changed.contains(id)) {
                let a = self.b.use_var(self.vars[*id]);
                self.load(Mem::Header, types::I32, a, 0);
                self.load(Mem::Header, I, a, 8);
            }
        }
    }
    /// `if` without a jump: run both arms, then pick the values of the variables they assign.
    fn select(&mut self, c: Value, x: &'a [Stmt], y: &'a [Stmt], vars: &[usize]) {
        let before = self.read(vars);
        self.block(x);
        let then = self.read(vars);
        for (id, v) in vars.iter().zip(before) {
            self.b.def_var(self.vars[*id], v);
        }
        self.block(y);
        let other = self.read(vars);
        for (id, (t, e)) in vars.iter().zip(then.into_iter().zip(other)) {
            let v = self.b.ins().select(c, t, e);
            self.b.def_var(self.vars[*id], v);
        }
    }
    fn read(&mut self, vars: &[usize]) -> Vec<Value> {
        vars.iter().map(|id| self.b.use_var(self.vars[*id])).collect()
    }

    fn to_str(&mut self, t: &Ty, v: Value) -> Value {
        match t {
            Ty::Int | Ty::Long => {
                let v = self.wide(v);
                self.rt("tn_str_int", &[v]).unwrap()
            }
            Ty::U64 => self.rt("tn_str_u64", &[v]).unwrap(),
            Ty::I128 => self.rt("tn_str_i128", &[v]).unwrap(),
            Ty::U128 => self.rt("tn_str_u128", &[v]).unwrap(),
            Ty::Float => self.rt("tn_str_float", &[v]).unwrap(),
            Ty::F32 => self.rt("tn_str_f32", &[v]).unwrap(),
            Ty::Bool => {
                let v = self.b.ins().uextend(I, v);
                self.rt("tn_str_bool", &[v]).unwrap()
            }
            Ty::Arr(_) => self.rt("tn_str_bytes", &[v]).unwrap(),
            Ty::Enum(i, _) => {
                let names = self.literal(Lit::Str(&self.p.enums[*i].names));
                let v = self.bits(t, v);
                self.rt("tn_name", &[names, v]).unwrap()
            }
            _ => v,
        }
    }
    fn cmp(&mut self, op: Op, t: &Ty, a: Value, b: Value) -> Value {
        match t {
            Ty::Str if !matches!(op, Op::Eq | Op::Ne) => {
                let r = self.rt("tn_strcmp", &[a, b]).unwrap();
                let z = self.int(0);
                self.cmp(op, &Ty::Long, r, z)
            }
            Ty::Str => {
                let r = self.rt("tn_streq", &[a, b]).unwrap();
                self.b.ins().icmp_imm_s(if op == Op::Eq { IntCC::NotEqual } else { IntCC::Equal }, r, 0)
            }
            Ty::Float | Ty::F32 => {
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
                self.b.ins().icmp(if t.unsigned() { c.unsigned() } else { c }, a, b)
            }
        }
    }
    fn constant(&self, v: Value) -> Option<i64> {
        let dfg = &self.b.func.dfg;
        match dfg.insts[dfg.value_def(v).inst()?] {
            // Cranelift keeps the immediate of a narrow iconst zero-extended: -1 of an i32 is 0xFFFFFFFF
            InstructionData::UnaryImm { opcode: Opcode::Iconst, imm } => {
                let bits = dfg.value_type(v).bits();
                Some(if bits < 64 { (imm.bits() << (64 - bits)) >> (64 - bits) } else { imm.bits() })
            }
            _ => None,
        }
    }
    /// Divide by a positive power of two using constant shifts of the two words.
    /// Cranelift can lower a shift of the whole i128 as a variable shift.
    fn wide_div_pow2(&mut self, a: Value, b: Value, unsigned: bool) -> Option<Value> {
        let dfg = &self.b.func.dfg;
        let InstructionData::Binary { opcode: Opcode::Iconcat, args: [lo, hi] } = dfg.insts[dfg.value_def(b).inst()?] else {
            return None;
        };
        let d = (self.constant(hi)? as u128) << 64 | self.constant(lo)? as u64 as u128;
        if !d.is_power_of_two() || !unsigned && d > i128::MAX as u128 {
            return None;
        }
        let k = d.trailing_zeros() as i64;
        if k == 0 {
            return Some(a);
        }
        // A signed shift rounds down. Add d-1 only to negative dividends to round toward zero.
        let sum = if unsigned {
            a
        } else {
            let (_, hi) = self.b.ins().isplit(a);
            let sign = self.b.ins().sshr_imm_u(hi, 63);
            let lo = self.b.ins().band_imm_u(sign, (d - 1) as i64);
            let hi = self.b.ins().band_imm_u(sign, ((d - 1) >> 64) as i64);
            let bias = self.b.ins().iconcat(lo, hi);
            self.b.ins().iadd(a, bias)
        };
        let (lo, hi) = self.b.ins().isplit(sum);
        let shift = |g: &mut Self, k| if unsigned { g.b.ins().ushr_imm_u(hi, k) } else { g.b.ins().sshr_imm_u(hi, k) };
        let (lo, hi) = if k < 64 {
            let lo = self.b.ins().ushr_imm_u(lo, k);
            let carry = self.b.ins().ishl_imm_u(hi, 64 - k);
            (self.b.ins().bor(lo, carry), shift(self, k))
        } else {
            (shift(self, k - 64), if unsigned { self.int(0) } else { shift(self, 63) })
        };
        Some(self.b.ins().iconcat(lo, hi))
    }
    /// `old op r`, where `old` is stored as a `t`.
    /// `old op= r` of a place of type `t` that holds `lr` (src/loop_ranges.rs)
    fn update(&mut self, op: Op, t: &Ty, old: Value, r: &'a Expr, ln: usize, lr: Rg) -> Value {
        let v = self.expr(r);
        // `+= x` of a small type is computed as a long when x is one
        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
        let old = if ty == Ty::Long { self.wide(old) } else { old };
        let x = self.arith(op, &ty, old, v, lr, r.rg, ln);
        if t.small() {
            self.fit(x, op_range(op, &ty, lr, r.rg), t, ln);
        }
        x
    }
    /// The low 32 bits of a long or u64, with an optional loop-carried word.
    fn low(&mut self, e: &'a Expr, word: Option<(usize, Value)>) -> Value {
        match &e.k {
            EK::Var(_, i) if word.is_some_and(|(id, _)| id == *i) => word.unwrap().1,
            EK::Int(v) => self.b.ins().iconst(types::I32, *v as i32 as i64),
            EK::Widen(x) if x.ty == Ty::Int => self.expr(x),
            EK::Bin(op @ (Op::Add | Op::Sub | Op::Mul), l, r) if matches!(e.ty, Ty::Long | Ty::U64) => {
                let (a, b) = (self.low(l, word), self.low(r, word));
                // as a u64, which has no check
                self.arith(*op, &Ty::U64, a, b, ANY, ANY, 0)
            }
            _ => {
                let v = self.expr(e);
                self.b.ins().ireduce(types::I32, v)
            }
        }
    }
    /// B::Wrap: the low bits of `x` as a `t`
    fn wrap(&mut self, x: &'a Expr, t: &Ty) -> Value {
        if matches!(t, Ty::Long | Ty::U32) {
            let v = self.expr(x);
            let v = if x.ty.is_128() { self.b.ins().ireduce(I, v) } else { v };
            return if *t == Ty::U32 { self.b.ins().band_imm_u(v, u32::MAX as i64) } else { v };
        }
        let v = match x.ty {
            Ty::Int => self.expr(x),
            Ty::Long => self.low(x, None),
            _ => {
                let v = self.expr(x);
                self.b.ins().ireduce(types::I32, v)
            }
        };
        match t {
            Ty::I8 | Ty::I16 => {
                let v = self.b.ins().ireduce(if *t == Ty::I8 { types::I8 } else { types::I16 }, v);
                self.b.ins().sextend(types::I32, v)
            }
            Ty::U8 => self.b.ins().band_imm_u(v, 255),
            Ty::U16 => self.b.ins().band_imm_u(v, 65535),
            _ => v,
        }
    }
    /// B::Checked: arithmetic that stops when the result does not fit in a `ty`.
    fn checked(&mut self, args: &[Expr], a: &[Value], ty: &Ty, ln: usize) -> Value {
        let EK::Int(op) = args[0].k else { unreachable!() };
        let z = if ty.is_128() || args[1].ty.is_128() { self.zero_128() } else { self.int(0) };
        let kind = self.int(ty.kind());
        let x = a[1];
        if op == CK_CONV {
            let from = &args[1].ty;
            if from.is_128() {
                let (lo, hi) = self.b.ins().isplit(x);
                let neg = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, hi, 0);
                let bad = if *ty == Ty::U64 { self.b.ins().icmp_imm_s(IntCC::NotEqual, hi, 0) } else { neg };
                let (fail, ok) = (self.b.create_block(), self.b.create_block());
                self.b.set_cold_block(fail);
                self.b.ins().brif(bad, fail, &[], ok, &[]);
                self.b.switch_to_block(fail);
                self.b.seal_block(fail);
                let neg = if *from == Ty::U128 { self.int(0) } else { self.b.ins().uextend(I, neg) };
                let l = self.int(ln as i64);
                self.rt("tn_no_fit", &[x, neg, kind, l]);
                self.b.ins().trap(TrapCode::unwrap_user(1));
                self.b.switch_to_block(ok);
                self.b.seal_block(ok);
                return if *ty == Ty::U64 { lo } else { x };
            }
            // a long as a u64, or a u64 as a long: above the half
            let x = self.wide(x);
            let bad = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, x, 0);
            self.guard(bad, if *from == Ty::U64 { 117 } else { 17 }, ln, Some(x), Some(kind));
            return x;
        }
        if op == CK_ABS {
            let neg = self.b.ins().icmp(IntCC::SignedLessThan, x, z);
            let y = self.b.ins().isub(z, x);
            let v = self.b.ins().select(neg, y, x);
            let bad = self.b.ins().icmp(IntCC::SignedLessThan, v, z);
            self.guard(bad, OVERFLOW as i64, ln, Some(kind), None);
            return v;
        }
        let y = a[2];
        if ty.is_128() {
            let (o, l) = (self.int(op as i64), self.int(ln as i64));
            return self.rt(if *ty == Ty::I128 { "tn_over_i128" } else { "tn_over_u128" }, &[x, y, o, l]).unwrap();
        }
        let i = self.b.ins();
        let v = match op {
            CK_ADD => i.iadd(x, y),
            CK_SUB => i.isub(x, y),
            _ => i.imul(x, y),
        };
        let bad = match (op, ty) {
            (CK_ADD, Ty::U64) => self.b.ins().icmp(IntCC::UnsignedLessThan, v, x),
            (CK_SUB, Ty::U64) => self.b.ins().icmp(IntCC::UnsignedLessThan, x, y),
            (_, Ty::U64) => {
                let hi = self.b.ins().umulhi(x, y);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, hi, 0)
            }
            (CK_ADD | CK_SUB, _) => {
                // the sign of the result is wrong
                let p = self.b.ins().bxor(x, v);
                let q = if op == CK_ADD { self.b.ins().bxor(y, v) } else { self.b.ins().bxor(x, y) };
                let p = self.b.ins().band(p, q);
                self.b.ins().icmp_imm_s(IntCC::SignedLessThan, p, 0)
            }
            _ => {
                let hi = self.b.ins().smulhi(x, y);
                let sign = self.b.ins().sshr_imm_u(v, 63);
                self.b.ins().icmp(IntCC::NotEqual, hi, sign)
            }
        };
        self.guard(bad, OVERFLOW as i64, ln, Some(kind), None);
        v
    }
    fn arith(&mut self, op: Op, t: &Ty, a: Value, b: Value, ra: Rg, rb: Rg, ln: usize) -> Value {
        match t {
            Ty::Str => return self.rt("tn_concat", &[a, b]).unwrap(),
            Ty::Float | Ty::F32 => {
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
        if t.is_128() && matches!(op, Op::Div | Op::Rem) {
            if op == Op::Div {
                if let Some(q) = self.wide_div_pow2(a, b, t.unsigned()) {
                    return q;
                }
            }
            let (o, l) = (self.int((op == Op::Rem) as i64), self.int(ln as i64));
            return self.rt(if *t == Ty::I128 { "tn_div_i128" } else { "tn_div_u128" }, &[a, b, o, l]).unwrap();
        }
        if matches!(op, Op::Div | Op::Rem) {
            // most divisors are literals, which need no check
            let known = self.constant(b);
            let least = t.rg().0;
            if known.map_or(within((0, 0), rb), |d| d == 0) {
                let z = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
                self.stop(z, 2, ln);
            }
            if known.map_or(within((-1, -1), rb), |d| d == -1) && ra.0 == least && *t != Ty::U64 {
                let m = self.b.ins().icmp_imm_s(IntCC::Equal, b, -1);
                let n = self.b.ins().icmp_imm_s(IntCC::Equal, a, least);
                let o = self.b.ins().band(m, n);
                self.stop(o, 3, ln);
            }
        }
        if op == Op::Mul && overflows(op, t, ra, rb) {
            // in steps without side effects, which Cranelift moves out of a loop that does not change a and b;
            // smul_overflow would stay in it. The stop stays here, so an error comes when it always came.
            let (x, y) = (self.b.ins().sextend(types::I64, a), self.b.ins().sextend(types::I64, b));
            let p = self.b.ins().imul(x, y);
            let v = self.b.ins().ireduce(types::I32, p);
            let w = self.b.ins().sextend(types::I64, v);
            let bad = self.b.ins().icmp(IntCC::NotEqual, w, p);
            self.stop(bad, OVERFLOW, ln);
            return v;
        }
        if overflows(op, t, ra, rb) {
            let i = self.b.ins();
            let (v, bad) = match op {
                Op::Add => i.sadd_overflow(a, b),
                Op::Sub => i.ssub_overflow(a, b),
                _ => i.smul_overflow(a, b),
            };
            self.stop(bad, OVERFLOW, ln);
            return v;
        }
        // x * 3, 5, 9 or 17 as x + (x << k): one shifted add instead of a slower multiply
        if op == Op::Mul && !t.is_128() {
            let (k, x) = match (self.constant(a), self.constant(b)) {
                (_, Some(k)) => (k, a),
                (Some(k), _) => (k, b),
                _ => (0, a),
            };
            if matches!(k, 3 | 5 | 9 | 17) {
                let s = self.b.ins().ishl_imm_u(x, (k - 1).trailing_zeros() as i64);
                return self.b.ins().iadd(x, s);
            }
        }
        let i = self.b.ins();
        match op {
            Op::Add => i.iadd(a, b),
            Op::Sub => i.isub(a, b),
            Op::Mul => i.imul(a, b),
            Op::Div if *t == Ty::U64 => i.udiv(a, b),
            Op::Rem if *t == Ty::U64 => i.urem(a, b),
            Op::Div => i.sdiv(a, b),
            Op::Rem => i.srem(a, b),
            Op::BitAnd => i.band(a, b),
            Op::BitOr => i.bor(a, b),
            Op::BitXor => i.bxor(a, b),
            Op::Shl => i.ishl(a, b),
            Op::Shr if t.unsigned() => i.ushr(a, b),
            Op::Shr => i.sshr(a, b),
            _ => unreachable!(),
        }
    }

    fn expr(&mut self, e: &'a Expr) -> Value {
        self.expr_opt(e).expect("value")
    }
    fn expr_opt(&mut self, e: &'a Expr) -> Option<Value> {
        // a value struct as one value is a box of its own (see `boxed`)
        if self.p.is_value(&e.ty) {
            if matches!(&e.k, EK::Index(a, _) if matches!(a.ty, Ty::Map(..))) || matches!(e.k, EK::Call(_, _, _, Callee::Builtin(b)) if b != B::Copy) {
                return self.expr_raw(e);
            }
            let vs = self.vexpr(e);
            return Some(self.boxed(&e.ty, &vs, None));
        }
        self.expr_raw(e)
    }
    /// The leaves of `e`, a value struct (spec/values.md).
    fn vexpr(&mut self, e: &'a Expr) -> Vec<Value> {
        let ty = &e.ty;
        let ln = e.sp.line;
        match &e.k {
            EK::Var(_, id) => self.vv[*id].clone().into_iter().map(|v| self.b.use_var(v)).collect(),
            EK::Struct(_, inits) => {
                self.keep_to = None; // nothing to allocate
                let Ty::Struct(s) = e.ty else { unreachable!() };
                let tys = &self.p.structs[s].tys;
                let mut fs: Vec<Vec<Value>> = vec![vec![]; tys.len()];
                for i in inits {
                    fs[i.idx] = self.evs(&i.val, &tys[i.idx]);
                }
                fs.concat()
            }
            EK::Field(x, _, _, i) => match self.p.value(&x.ty) {
                Some(xs) => {
                    let vs = self.vexpr(x);
                    vs[field_leaves(self.p, xs, *i)].to_vec()
                }
                None => {
                    let p = self.object(x);
                    let (off, _) = self.field(e, *i);
                    self.vload(Mem::Field, ty, p, off)
                }
            },
            EK::Variant(en, v, args) => {
                self.keep_to = None; // nothing to allocate
                let mut out = vec![self.b.ins().iconst(types::I32, *v as i64)];
                for (k, x) in self.p.enums[*en].variants.iter().enumerate() {
                    if k == *v {
                        for (a, t) in args.iter().zip(&x.tys) {
                            out.extend(self.evs(a, t));
                        }
                        continue;
                    }
                    // the values of other variants: zeros
                    for t in &x.tys {
                        let ls: Vec<Ty> = if self.p.is_value(t) { leaves(self.p, t).into_iter().map(|l| l.0).collect() } else { vec![t.clone()] };
                        for l in ls {
                            let z = match ct(&l.val()) {
                                types::F64 => self.b.ins().f64const(0.0),
                                types::F32 => self.b.ins().f32const(0.0),
                                W => self.zero_128(), // arm64 has no constant of this size
                                c => self.b.ins().iconst(c, 0),
                            };
                            out.push(z);
                        }
                    }
                }
                out
            }
            EK::Index(a, i) if !matches!(a.ty, Ty::Map(..)) => {
                let t = self.p.place(e);
                let a = self.expr(a);
                let i = self.expr(i);
                let p = self.item(a, i, t, ln);
                self.vload(Mem::Item, ty, p, 0)
            }
            EK::Cap(x, off) => {
                let p = self.expr(x);
                let b = self.load(Mem::Field, I, p, *off);
                self.vload(Mem::Item, ty, b, 0)
            }
            EK::Match(m) => self.matching(m, Some(&e.ty)),
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].ext.as_ref().is_some_and(|x| x.by_value) => {
                let a: Vec<Value> = args.iter().map(|x| self.expr(x)).collect();
                let rg: Vec<Rg> = args.iter().map(|x| x.rg).collect();
                self.c_struct(*f, &a, &rg, ln)
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].name.starts_with("shader_copy_") => self.vexpr(&args[0]),
            // the copy of a value struct (values::copies): values are copies anyway
            EK::Call(_, _, args, Callee::Builtin(B::Copy)) => self.vexpr(&args[0]),
            EK::Call(_, _, args, Callee::User(f)) => {
                let a: Vec<Value> = args.iter().flat_map(|x| self.ev(x)).collect();
                if let Some(v) = self.shuffle(*f, &a) {
                    return v;
                }
                if let Some(t) = self.keep.of_call(e) {
                    self.lend(e, t);
                }
                self.trace_line(e.sp.line);
                let c = self.call_user(*f, &a);
                self.b.inst_results(c).to_vec()
            }
            EK::CallFn(..) => self.call_fn(e),
            EK::Call(_, _, _, Callee::Builtin(B::Pop)) | EK::Call(_, _, _, Callee::Builtin(B::Remove)) if matches!(e.k, EK::Call(_, _, ref a, _) if matches!(a[0].ty, Ty::Arr(_))) => {
                let EK::Call(_, _, args, Callee::Builtin(b)) = &e.k else { unreachable!() };
                let x = self.expr(&args[0]);
                if *b == B::Pop {
                    let len = self.load(Mem::Header, types::I32, x, 0);
                    let bad = self.b.ins().icmp_imm_s(IntCC::Equal, len, 0);
                    self.stop(bad, 4, ln);
                    let n = self.b.ins().iadd_imm_s(len, -1);
                    self.store(Mem::Header, n, x, 0);
                    let n = self.b.ins().uextend(I, n);
                    let p = self.slot(x, n, &e.ty);
                    return self.vload(Mem::Item, ty, p, 0);
                }
                let i = self.expr(&args[1]);
                let i = self.index(Mem::Header, x, i, ln);
                let p = self.slot(x, i, &e.ty);
                let v = self.vload(Mem::Item, ty, p, 0);
                let size = self.int(self.size(&e.ty));
                self.rt("tn_remove_at", &[x, i, size]);
                v
            }
            _ => {
                // a map value or a built-in: a box
                let b = self.expr_raw(e).unwrap();
                self.vload(Mem::Item, ty, b, 0)
            }
        }
    }
    /// Store a value struct into a place: a variable, a field, an item or a map value.
    fn assign_value(&mut self, s: &'a Stmt, l: &'a Expr, op: Option<Op>, r: &'a Expr) {
        let ln = l.sp.line;
        let t = self.p.place(l).clone();
        if self.p.is_value(&t) {
            match &l.k {
                EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                    let keep = self.keep.of_store(s);
                    let mark = if keep.is_none() && op.is_none() && crate::values::made_box(self.p, a, k, r) { self.rt("tn_mark", &[]) } else { None };
                    let m = self.expr(a);
                    let kv = self.expr(k);
                    let vs = self.vexpr(r);
                    self.undeleted(&a.ty, m, ln);
                    let len = mark.map(|_| self.load(Mem::Header, types::I32, m, 0));
                    // over the value that is there (tn_map_put_box)
                    let frees = keep.is_some_and(|t| self.keep.frees(t) && !self.keep.asks_leave(t));
                    let how = frees as i64 + 2 * (self.p.deletes_boxes(&a.ty) != 0) as i64;
                    let (kb, sk, n) = (self.bits(&k.ty, kv), self.int(key_str(&k.ty)), self.int(crate::own::box_size(self.p, &t)));
                    let (sv, how) = (self.side(keep), self.int(how));
                    let b = self.rt("tn_map_put_box", &[m, kb, sk, n, sv, how]).unwrap();
                    self.vstore(Mem::Item, &t, &vs, b, 0);
                    if let (Some(mark), Some(len)) = (mark, len) {
                        let len = self.b.ins().uextend(I, len);
                        self.rt("tn_map_put_done", &[m, len, mark]);
                    }
                }
                EK::Index(a, i) => {
                    // the value first, then the check, as for other items
                    let a = self.expr(a);
                    let i = self.expr(i);
                    let vs = self.vexpr(r);
                    let p = self.item(a, i, &t, ln);
                    self.vstore(Mem::Item, &t, &vs, p, 0);
                }
                _ => {
                    let pl = self.place(l);
                    let vs = self.vexpr(r);
                    let pl = self.again(pl, l, r, ln);
                    self.put(&pl, &t, &vs);
                }
            }
            return;
        }
        // a number in a value struct
        let pl = self.place(l);
        let v = match op {
            Some(op) => {
                let old = self.take(&pl, &t)[0];
                self.update(op, &t, old, r, ln, t.rg())
            }
            None => self.stored(r, &t),
        };
        let v = self.narrowed(v, &t);
        let pl = self.again(pl, l, r, ln);
        self.put(&pl, &t, &[v]);
    }
    /// The prelude functions that change a vector or matrix in place (shader/lower.rs): code here changes the
    /// place itself. True when `f` is one of them.
    fn in_place(&mut self, f: usize, args: &'a [Expr]) -> bool {
        let Some(rest) = self.p.funcs[f].name.strip_prefix("shader_") else {
            return false;
        };
        let Some(si) = args.first().and_then(|a| self.p.value(&a.ty)) else {
            return false;
        };
        let st = &self.p.structs[si];
        let lane = |c: char| st.fields.iter().position(|x| x.0 == c.to_string()).unwrap();
        if rest.starts_with("assign_") {
            let pl = self.place(&args[0]);
            let vs = self.vexpr(&args[1]);
            let pl = self.again(pl, &args[0], &args[1], args[0].sp.line);
            self.put(&pl, &args[0].ty, &vs);
        } else if rest.starts_with("set_") {
            let lanes: Vec<usize> = rest.rsplit('_').next().unwrap().chars().map(lane).collect();
            let pl = self.place(&args[0]);
            let vs = self.ev(&args[1]);
            let pl = self.again(pl, &args[0], &args[1], args[0].sp.line);
            for (k, f) in lanes.into_iter().enumerate() {
                let x = pl.clone();
                let p = self.sub(x, si, f);
                self.put(&p, &st.tys[f], &vs[k..k + 1]);
            }
        } else if rest.starts_with("put_") {
            let fs: Vec<usize> = "xyzw".chars().take(st.tys.len()).map(lane).collect();
            let pl = self.place(&args[0]);
            let mut i = self.expr(&args[1]);
            // lane args[2] of the column args[1]: the lanes of all columns, counted on
            if rest.starts_with("put_lane_") {
                let j = self.expr(&args[2]);
                i = self.b.ins().imul_imm_s(i, fs.len() as i64);
                i = self.b.ins().iadd(i, j);
            }
            let vs = self.ev(args.last().unwrap());
            let after = args[1..].iter().find(|x| !x.is_quiet(self.p)).unwrap_or(&args[1]);
            let pl = self.again(pl, &args[0], after, args[0].sp.line);
            let mut to: Vec<_> = fs.iter().map(|f| (self.sub(pl.clone(), si, *f), &st.tys[*f])).collect();
            if rest.starts_with("put_lane_") {
                let sv = self.p.value(&st.tys[0]).unwrap();
                let vt = &self.p.structs[sv];
                let ls: Vec<usize> = "xyzw".chars().take(fs.len()).map(|c| vt.fields.iter().position(|x| x.0 == c.to_string()).unwrap()).collect();
                to = to.into_iter().flat_map(|(p, _)| ls.iter().map(move |l| (p.clone(), *l))).map(|(p, l)| (self.sub(p, sv, l), &vt.tys[l])).collect();
            }
            let end = self.b.create_block();
            let n = to.len();
            for (k, (p, t)) in to.into_iter().enumerate() {
                let last = k + 1 == n;
                let next = self.b.create_block();
                if !last {
                    let (yes, c) = (self.b.create_block(), self.b.ins().icmp_imm_s(IntCC::Equal, i, k as i64));
                    self.b.ins().brif(c, yes, &[], next, &[]);
                    self.b.switch_to_block(yes);
                    self.b.seal_block(yes);
                }
                self.put(&p, t, &vs);
                self.b.ins().jump(end, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
            }
            self.b.ins().jump(end, &[]);
            self.b.switch_to_block(end);
            self.b.seal_block(end);
        } else {
            return false;
        }
        true
    }
    fn call_fn(&mut self, e: &'a Expr) -> Vec<Value> {
        let EK::CallFn(g, args) = &e.k else { unreachable!() };
        let Ty::Fn(ps, r) = &g.ty else { unreachable!() };
        let p = self.expr(g);
        let mut a = vec![p];
        a.extend(args.iter().flat_map(|x| self.ev(x)));
        let code = self.load(Mem::Field, I, p, 0);
        let mut s = Signature::new(self.env.isa.default_call_conv());
        s.params.push(AbiParam::new(I));
        s.params.extend(ps.iter().flat_map(|t| abi(self.p, t)).map(AbiParam::new));
        if **r != Ty::Void {
            s.returns.extend(abi(self.p, r).into_iter().map(AbiParam::new));
        }
        let s = self.b.import_signature(s);
        self.trace_line(g.sp.line);
        let c = self.b.ins().call_indirect(s, code, &a);
        self.b.inst_results(c).to_vec()
    }
    fn expr_raw(&mut self, e: &'a Expr) -> Option<Value> {
        let ln = e.sp.line;
        Some(match &e.k {
            EK::Int(v) if e.ty.is_128() => {
                let (lo, hi) = (self.int(*v as i64), self.int((*v >> 64) as i64));
                self.b.ins().iconcat(lo, hi)
            }
            EK::Int(v) => self.b.ins().iconst(ct(&e.ty), if e.ty == Ty::Int { *v as u32 as i64 } else { *v as i64 }),
            EK::Widen(x) => {
                let v = self.expr(x);
                if x.ty == Ty::U64 { self.b.ins().uextend(W, v) } else { self.b.ins().sextend(ct(&e.ty), v) }
            }
            EK::Float(v) if e.ty == Ty::F32 => self.b.ins().f32const(*v as f32),
            EK::Float(v) => self.b.ins().f64const(*v),
            EK::Bool(v) => self.b.ins().iconst(types::I8, *v as i64),
            EK::Str(s) => self.literal(Lit::Str(s)),
            EK::Variant(_, v, _) if e.ty.is_plain_enum() => self.b.ins().iconst(ct(&e.ty), *v as i64),
            EK::Variant(_, v, a) if a.is_empty() => self.literal(Lit::Tag(*v)),
            EK::Variant(i, v, args) => {
                let to = self.keep_to.take();
                let of = &self.p.enums[*i].variants[*v];
                let vs: Vec<Vec<Value>> = args.iter().zip(&of.tys).map(|(x, t)| if self.p.is_value(t) { self.vexpr(x) } else { vec![self.value(x, t, to)] }).collect();
                if self.p.boxed_in(*i, *v) {
                    let Ty::Struct(s) = of.tys[0] else { unreachable!() };
                    let (side, off) = (self.side(to), self.int(self.p.mark_at(s, true).unwrap()));
                    return self.rt("tn_some", &[side, vs[0][0], off]);
                }
                let (n, tag) = (self.int(of.vat.size), self.b.ins().iconst(types::I32, *v as i64));
                let p = self.alloc(n, to);
                self.store(Mem::Variant, tag, p, 0);
                for (i, v) in vs.into_iter().enumerate() {
                    self.put_at(Mem::Variant, &of.tys[i], &v, p, of.vat.off[i]);
                }
                p
            }
            EK::Match(m) => return self.matching(m, Some(&e.ty)).first().copied(),
            EK::Var(_, id) => {
                self.set_own(*id, 0); // the text may be kept, so it must not change any more
                self.b.use_var(self.vars[*id])
            }
            EK::Neg(x) => {
                let v = self.expr(x);
                if x.ty.is_float() {
                    self.b.ins().fneg(v)
                } else if overflows(Op::Sub, &e.ty, (0, 0), x.rg) {
                    let z = self.b.ins().iconst(types::I32, 0);
                    self.arith(Op::Sub, &e.ty, z, v, (0, 0), x.rg, ln)
                } else if e.ty.is_128() {
                    let z = self.zero_128();
                    self.b.ins().isub(z, v)
                } else {
                    self.b.ins().ineg(v)
                }
            }
            EK::Not(x) => {
                let v = self.expr(x);
                self.b.ins().icmp_imm_s(IntCC::Equal, v, 0)
            }
            EK::Inv(x) => {
                let v = self.expr(x);
                self.b.ins().bnot(v)
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                if short(r, &mut { SHORT }) {
                    let r = self.expr(r);
                    return Some(if *op == Op::And { self.b.ins().band(l, r) } else { self.b.ins().bor(l, r) });
                }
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
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                let mut v = vec![];
                chain(e, &mut v);
                let v: Vec<Value> = v.iter().map(|x| self.peek(x)).collect();
                self.concat(&v)
            }
            EK::Bin(op, l, r) => {
                if *op == Op::Add && e.ty == Ty::Int && !self.counters.is_empty() {
                    if let Some(v) = self.linear_index(l, r) { return Some(v) }
                }
                let a = self.peek(l);
                let b = self.peek(r);
                if op.is_cmp() { self.cmp(*op, &l.ty, a, b) } else { self.arith(*op, &e.ty, a, b, l.rg, r.rg, ln) }
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let a = self.peek(a);
                let i = self.expr(i);
                let i = self.index(Mem::StrLen, a, i, ln);
                let p = self.b.ins().iadd(a, i);
                self.b.ins().uload8(types::I32, MemFlagsData::trusted(), p, 4)
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let p = self.map_at(m, kv, &k.ty, ln);
                self.get_val(self.p.place(e), p)
            }
            EK::Map(v) => {
                let keep = self.keep_to.take();
                let to = keep.map(|t| self.sv(t));
                let Ty::Map(kt, vt) = &e.ty else { unreachable!() };
                let vs: Vec<(Value, Value)> = v
                    .iter()
                    .map(|(k, x)| {
                        let k = self.expr(k);
                        let x = match self.p.is_value(vt) {
                            true => {
                                let vs = self.vexpr(x);
                                self.boxed_in(&e.ty, vt, &vs, keep)
                            }
                            false => self.stored(x, vt),
                        };
                        (k, x)
                    })
                    .collect();
                let n = self.int(vs.len() as i64);
                let m = match to {
                    _ if self.p.deletes_data(&e.ty).is_some() => {
                        let (side, kind) = (to.unwrap_or_else(|| self.int(0)), self.int(self.p.deletes_data(&e.ty).unwrap()));
                        self.rt("tn_del_map_new", &[side, n, kind]).unwrap()
                    }
                    Some(sv) if vs.is_empty() => self.rt("tn_map_new_in", &[sv]).unwrap(),
                    Some(sv) => {
                        self.rt("tn_use", &[sv]);
                        let m = self.rt("tn_map_new", &[n]).unwrap();
                        self.rt("tn_unuse", &[sv]);
                        m
                    }
                    None => self.rt("tn_map_new", &[n]).unwrap(),
                };
                for (k, x) in vs {
                    self.map_put(m, k, kt, x, vt);
                }
                m
            }
            EK::Func(f) => {
                let r = self.fref(self.env.ids[*f].unwrap());
                self.b.ins().func_addr(I, r)
            }
            EK::Fun(..) | EK::Known | EK::Huge(_) | EK::Fmt(_) | EK::Generic(..) => unreachable!(),
            EK::Closure(f, caps) if caps.is_empty() => self.literal(Lit::Fn(*f)),
            EK::Closure(f, caps) => {
                let env = &self.p.funcs[*f].env;
                let to = self.keep_to.take();
                let vs: Vec<Value> = caps.iter().map(|x| self.value(x, &x.ty, to)).collect();
                let n = self.int(env.size);
                let p = self.alloc(n, to);
                let r = self.fref(self.env.ids[*f].unwrap());
                let code = self.b.ins().func_addr(I, r);
                self.store(Mem::Field, code, p, 0);
                for (i, v) in vs.into_iter().enumerate() {
                    if self.p.is_value(&caps[i].ty) {
                        self.store(Mem::Field, v, p, env.off[i]); // a box of its own
                    } else {
                        self.set(Mem::Field, &caps[i].ty, v, p, env.off[i]);
                    }
                }
                p
            }
            EK::Cap(x, off) => {
                let p = self.expr(x);
                self.get(Mem::Field, &e.ty, p, *off)
            }
            EK::CallFn(..) => return self.call_fn(e).first().copied(),
            EK::Index(a, i) => {
                let t = self.p.place(e);
                let a = self.expr(a);
                let i = self.expr(i);
                let p = self.item(a, i, t, ln);
                self.get(Mem::Item, t, p, 0)
            }
            EK::Field(x, _, _, i) if self.p.value(&x.ty).is_some() => {
                // a number in a value struct: no memory
                let vs = self.vexpr(x);
                vs[field_leaves(self.p, self.p.value(&x.ty).unwrap(), *i).start]
            }
            EK::Field(x, _, _, i) => {
                let x = self.object(x);
                let (off, t) = self.field(e, *i);
                self.get(Mem::Field, t, x, off)
            }
            EK::Array(v) => {
                let to = self.keep_to.take();
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                let vs: Vec<Vec<Value>> = v.iter().map(|x| if self.p.is_value(t) { self.vexpr(x) } else { vec![self.value(x, t, to)] }).collect();
                let (n, s, l) = (self.int(vs.len() as i64), self.int(self.size(t)), self.int(ln as i64));
                let a = match to {
                    _ if self.p.deletes_data(&e.ty).is_some() => {
                        let (side, kind) = (self.side(to), self.int(self.p.deletes_data(&e.ty).unwrap()));
                        self.rt("tn_del_arr_new", &[side, n, s, kind, l]).unwrap()
                    }
                    Some(k) => {
                        let sv = self.sv(k);
                        self.rt("tn_arr_new_in", &[sv, n, s, l]).unwrap()
                    }
                    None => self.rt("tn_arr_new", &[n, s, l]).unwrap(),
                };
                if !vs.is_empty() {
                    let d = self.load(Mem::Header, I, a, 8);
                    for (i, v) in vs.iter().enumerate() {
                        let off = (i as i64 * self.size(t)) as i32;
                        self.put_at(Mem::Item, t, v, d, off);
                    }
                }
                a
            }
            EK::Struct(_, inits) => {
                let to = self.keep_to.take();
                let Ty::Struct(s) = e.ty else { unreachable!() };
                let of = &self.p.structs[s];
                let vs: Vec<(usize, Vec<Value>)> =
                    inits.iter().map(|i| (i.idx, if self.p.is_value(&of.tys[i.idx]) { self.vexpr(&i.val) } else { vec![self.value(&i.val, &of.tys[i.idx], to)] })).collect();
                let p = match self.p.mark_at(s, true) {
                    Some(off) => {
                        let (side, off, kind) = (self.side(to), self.int(off), self.int(s as i64));
                        self.rt("tn_del_new", &[side, off, kind]).unwrap()
                    }
                    None => {
                        let n = self.int(of.vat.size.max(8));
                        self.alloc(n, to)
                    }
                };
                for (i, v) in vs {
                    self.put_at(Mem::Field, &of.tys[i], &v, p, of.vat.off[i]);
                }
                p
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].ext.as_ref().is_some_and(|x| x.by_value) => {
                let a: Vec<Value> = args.iter().map(|x| self.expr(x)).collect();
                let rg: Vec<Rg> = args.iter().map(|x| x.rg).collect();
                return Some(self.c_struct(*f, &a, &rg, ln)[0]);
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].ext.is_some() => {
                let a: Vec<Value> = args.iter().map(|x| self.expr(x)).collect();
                let rg: Vec<Rg> = args.iter().map(|x| x.rg).collect();
                return self.c_call(*f, &a, &rg, ln);
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].name == crate::modules::SEL_LITERAL && matches!(args[0].k, EK::Str(_)) => {
                // a selector reference: one slot per name, filled by the first call
                let EK::Str(name) = &args[0].k else { unreachable!() };
                let slot = self.literal(Lit::Sel(name));
                let fl = MemFlagsData::trusted();
                let v = self.b.ins().load(I, fl, slot, 0);
                let (slow, join) = (self.b.create_block(), self.b.create_block());
                self.b.append_block_param(join, I);
                self.b.set_cold_block(slow);
                self.b.ins().brif(v, join, &[BlockArg::Value(v)], slow, &[]);
                self.b.switch_to_block(slow);
                self.b.seal_block(slow);
                let a: Vec<Value> = args.iter().flat_map(|x| self.ev(x)).collect();
                let r = self.fref(self.env.ids[*f].unwrap());
                let c = self.b.ins().call(r, &a);
                let got = self.b.inst_results(c)[0];
                self.b.ins().store(fl, got, slot, 0);
                self.b.ins().jump(join, &[BlockArg::Value(got)]);
                self.b.switch_to_block(join);
                self.b.seal_block(join);
                return Some(self.b.block_params(join)[0]);
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                if self.in_place(*f, args) {
                    // a value struct holds no pointers: the arena that own.rs planned for the call is not needed
                    self.keep.of_call(e);
                    return None;
                }
                let a: Vec<Value> = args.iter().flat_map(|x| self.ev(x)).collect();
                if let Some(t) = self.keep.of_call(e) {
                    self.lend(e, t);
                }
                self.trace_line(e.sp.line);
                let c = self.call_user(*f, &a);
                return self.b.inst_results(c).first().copied();
            }
            EK::Call(_, _, args, Callee::Builtin(b)) if matches!(args.get(1), Some(Expr { k: EK::Fun(..), .. })) => {
                return self.with_fun(*b, &args[0], &args[1], &e.ty, ln);
            }
            EK::Call(_, _, args, Callee::Builtin(B::Push)) if self.keep.of_push(e).is_some() => {
                // a push into an array older than the round: the value is kept, and new room comes from that arena
                let k = self.keep.of_push(e).unwrap();
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let x = self.expr(&args[0]);
                let v = if self.p.is_value(t) { self.vexpr(&args[1]) } else { vec![self.kept(&args[1], t, k)] };
                let sv = self.sv(k);
                self.undeleted(&args[0].ty, x, ln);
                self.push_in(x, t, &v, Some(sv));
                return None;
            }
            EK::Call(_, _, args, Callee::Builtin(B::Insert)) if self.keep.of_push(e).is_some() => {
                let k = self.keep.of_push(e).unwrap();
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let (x, i) = (self.expr(&args[0]), self.expr(&args[1]));
                let v = if self.p.is_value(t) { self.vexpr(&args[2]) } else { vec![self.kept(&args[2], t, k)] };
                let (sv, i) = (self.sv(k), self.wide(i));
                self.undeleted(&args[0].ty, x, ln);
                self.room(x, t, Some(sv));
                let (s, l) = (self.int(self.size(t)), self.int(ln as i64));
                let p = self.rt("tn_insert", &[x, i, s, l]).unwrap(); // there is room
                self.put_at(Mem::Item, t, &v, p, 0);
                return None;
            }
            EK::Call(_, _, args, Callee::Builtin(B::Push)) if matches!(&args[0].ty, Ty::Arr(t) if self.p.is_value(t)) => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let x = self.expr(&args[0]);
                let v = self.vexpr(&args[1]);
                self.undeleted(&args[0].ty, x, ln);
                self.push(x, t, &v);
                return None;
            }
            EK::Call(_, _, args, Callee::Builtin(B::SortBy)) if matches!(&args[0].ty, Ty::Arr(t) if self.p.is_value(t)) => {
                self.sort_values(args);
                return None;
            }
            EK::Call(_, _, args, Callee::Builtin(B::Wrap)) => self.wrap(&args[0], &wrap_to(&args[1])),
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                if let (B::Len, Some(EK::Call(_, _, sa, Callee::Builtin(B::Split)))) = (b, args.first().map(|x| &x.k)) {
                    // `len(split(s, sep))` counts the separators (tn_split_count): no piece is made
                    let x = self.expr(&sa[0]);
                    let sep = self.expr(&sa[1]);
                    let l = self.int(args[0].sp.line as i64);
                    let n = self.rt("tn_split_count", &[x, sep, l]).unwrap();
                    return Some(self.b.ins().ireduce(types::I32, n));
                }
                let a: Vec<Value> = args.iter().enumerate().map(|(i, x)| if only_reads(*b, i, args) { self.peek(x) } else { self.expr(x) }).collect();
                if matches!(b, B::Split | B::Trim | B::Replace | B::Upper | B::Lower) && fresh_text(&args[0]) {
                    // a long text that only this call sees (see the same in cgen.rs): changed in its own buffer, or
                    // freed after the call
                    match b {
                        B::Trim => return self.rt("tn_strip_own", &a),
                        B::Upper | B::Lower => {
                            let up = self.int((*b == B::Upper) as i64);
                            return self.rt("tn_case_own", &[a[0], up]);
                        }
                        _ => {}
                    }
                    let r = self.builtin(*b, args, &a, &e.ty, ln);
                    self.rt("tn_drop_unless", &[a[0], r.unwrap()]);
                    return r;
                }
                let Some((t, d)) = self.keep.of_take(e) else { return self.builtin(*b, args, &a, &e.ty, ln) };
                // frees what it takes out (own.rs)
                let d = if d.is_empty() { self.int(0) } else { self.literal(Lit::Shape(shape_lit(d))) };
                let sv = self.sv(t);
                if let Ty::Map(k, _) = &args[0].ty {
                    let s = self.int(key_str(k));
                    let k = self.bits(k, a[1]);
                    if self.keep.asks_leave(t) {
                        // in a function that took the caller's arena: freed only when the caller lets it
                        let ksd = self.leave(t);
                        return self.rt("tn_map_del_ks", &[a[0], k, s, sv, ksd, d]);
                    }
                    return self.rt("tn_map_del_drop", &[a[0], k, s, sv, d]);
                }
                let v = self.builtin(*b, args, &a, &e.ty, ln).unwrap();
                self.drop_at(t, sv, v, d);
                return Some(v);
            }
            EK::Call(..) => unreachable!(),
        })
    }

    /// sort_by on an array of value structs with a function: the runtime gives the pairs to compare, as for an
    /// inline function.
    fn sort_values(&mut self, args: &'a [Expr]) {
        let Ty::Arr(t) = &args[0].ty else { unreachable!() };
        let x = self.expr(&args[0]);
        let g = match &args[1].k {
            EK::Func(_) => None,
            _ => Some(self.expr(&args[1])),
        };
        let zero = self.int(0);
        let (head, inner, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
        let s = self.int(self.size(t));
        let q = self.rt("tn_sorter_new", &[x, s]).unwrap();
        let yes = self.b.append_block_param(head, I);
        self.b.ins().jump(head, &[BlockArg::from(zero)]);
        self.b.switch_to_block(head);
        let more = self.rt("tn_sorter_next", &[q, yes]).unwrap();
        self.b.ins().brif(more, inner, &[], end, &[]);
        self.b.switch_to_block(inner);
        self.b.seal_block(inner);
        let mut a = vec![];
        for k in 0..2 {
            let at = self.load(Mem::Item, I, q, k * 8);
            a.extend(self.get_at(Mem::Item, t, at, 0));
        }
        let r = match (&args[1].k, g) {
            (EK::Func(f), _) => {
                let c = self.call_user(*f, &a);
                self.b.inst_results(c)[0]
            }
            (_, Some(g)) => {
                let code = self.load(Mem::Field, I, g, 0);
                let mut s = Signature::new(self.env.isa.default_call_conv());
                s.params.push(AbiParam::new(I));
                s.params.extend(a.iter().map(|v| AbiParam::new(self.b.func.dfg.value_type(*v))));
                s.returns.push(AbiParam::new(types::I8));
                let s = self.b.import_signature(s);
                a.insert(0, g);
                let c = self.b.ins().call_indirect(s, code, &a);
                self.b.inst_results(c)[0]
            }
            _ => unreachable!(),
        };
        let r = self.b.ins().uextend(I, r);
        self.b.ins().jump(head, &[BlockArg::from(r)]);
        self.b.seal_block(head);
        self.b.switch_to_block(end);
        self.b.seal_block(end);
    }
    /// Position of a[1] in the array a[0], or -1, as 64 bits.
    fn index_of(&mut self, at: &Ty, xt: &Ty, a: &[Value]) -> Value {
        let Ty::Arr(t) = at else { unreachable!() };
        if t.is_128() {
            return self.rt("tn_index_i128", a).unwrap();
        }
        let (x, k) = (self.bits(xt, a[1]), self.int(t.kind()));
        self.rt("tn_index", &[a[0], x, k]).unwrap()
    }
    /// A value as the runtime takes values of any type.
    fn bits(&mut self, t: &Ty, v: Value) -> Value {
        match t {
            Ty::Float => self.b.ins().bitcast(I, MemFlagsData::new(), v),
            // the runtime takes an f32 as the f64 of the same value
            Ty::F32 => {
                let v = self.b.ins().fpromote(F, v);
                self.b.ins().bitcast(I, MemFlagsData::new(), v)
            }
            _ => self.wide(v),
        }
    }
    /// Offset and type of field `i` of a struct, where `e` is `struct.field`.
    fn field(&self, e: &Expr, i: usize) -> (i32, &'a Ty) {
        let EK::Field(x, ..) = &e.k else { unreachable!() };
        let Ty::Struct(s) = x.ty else { unreachable!() };
        let s = &self.p.structs[s];
        (s.vat.off[i], &s.tys[i])
    }
    fn zero_128(&mut self) -> Value {
        let z = self.int(0);
        self.b.ins().iconcat(z, z)
    }
    /// The address of `v` in the stack frame, stored as a `t`.
    fn spill(&mut self, t: &Ty, v: Value) -> Value {
        let s = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, self.size(t) as u32, 3));
        let p = self.b.ins().stack_addr(I, s, 0);
        self.set(Mem::Item, t, v, p, 0);
        p
    }
    /// A built-in with an inline function, as a loop over the array `a`.
    fn with_fun(&mut self, b: B, a: &'a Expr, f: &'a Expr, ty: &Ty, ln: usize) -> Option<Value> {
        let EK::Fun(ps, body) = &f.k else { unreachable!() };
        let Ty::Arr(t) = &a.ty else { unreachable!() };
        let x = self.expr(a);
        let var = self.vars[ps[0].2];
        let (zero, one) = (self.int(0), self.int(1));
        let (head, inner, end) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
        if ps.len() == 2 {
            // sort_by with (a, b) => bool: the runtime gives the pairs to compare
            let s = self.int(self.size(t));
            let q = self.rt("tn_sorter_new", &[x, s]).unwrap();
            let yes = self.b.append_block_param(head, I);
            self.b.ins().jump(head, &[BlockArg::from(zero)]);
            self.b.switch_to_block(head);
            let more = self.rt("tn_sorter_next", &[q, yes]).unwrap();
            self.b.ins().brif(more, inner, &[], end, &[]);
            self.b.switch_to_block(inner);
            self.b.seal_block(inner);
            for (k, p) in ps.iter().enumerate() {
                let at = self.load(Mem::Item, I, q, k as i32 * 8);
                let v = self.get_at(Mem::Item, t, at, 0);
                self.def_local(p.2, v);
            }
            let r = self.expr(body);
            let r = self.b.ins().uextend(I, r);
            self.b.ins().jump(head, &[BlockArg::from(r)]);
            self.b.seal_block(head);
            self.b.switch_to_block(end);
            self.b.seal_block(end);
            return None;
        }
        let rt = &body.ty;
        // how the items of the result are stored
        let out_t = match (b, ty) {
            (B::Filter, _) => &**t,
            (B::Map, Ty::Arr(t)) => t,
            _ => rt,
        };
        // A simple body cannot change the array, so its length and data are read only once,
        // and the result needs no checks for free space.
        let info = self.env.facts.expr(body);
        let fixed = (body.is_simple() || info.pure).then(|| (self.len(Mem::Header, x), self.load(Mem::Header, I, x, 8)));
        // the result: an array, a number or a bool
        let out = matches!(b, B::Map | B::Filter | B::SortBy).then(|| {
            let (s, l) = (self.int(self.size(out_t)), self.int(ln as i64));
            let n = self.len(Mem::Header, x);
            let o = self.rt("tn_arr_new", &[n, s, l]).unwrap();
            if fixed.is_none() || b == B::Filter {
                self.set_len(o, zero);
            }
            o
        });
        let data = out.map(|o| self.load(Mem::Header, I, o, 8)); // moves when the array grows, so only for `fixed`
        let acc = self.b.declare_var(if b == B::Sum { ct(rt) } else if matches!(b, B::Any | B::All) { types::I8 } else { I });
        let v = match b {
            B::Sum if *rt == Ty::Float => self.b.ins().f64const(0.0),
            B::Sum if *rt == Ty::F32 => self.b.ins().f32const(0.0),
            B::Sum if rt.is_128() => self.zero_128(),
            B::Any | B::All => self.b.ins().iconst(types::I8, (b == B::All) as i64),
            _ => zero, // the sum of an int or long is a long
        };
        self.b.def_var(acc, v);

        // what one item needed can be freed, unless it is the result
        let mark = if info.pure && info.makes && scalar(rt) { self.new_mark() } else { None };
        let i = self.b.append_block_param(head, I);
        self.b.ins().jump(head, &[BlockArg::from(zero)]);
        self.b.switch_to_block(head);
        let len = match fixed {
            Some(f) => f.0,
            None => self.len(Mem::Header, x),
        };
        let c = self.b.ins().icmp(IntCC::SignedLessThan, i, len);
        self.b.ins().brif(c, inner, &[], end, &[]);
        self.b.switch_to_block(inner);
        self.b.seal_block(inner);
        let p = match fixed {
            Some(f) => self.nth(f.1, i, t),
            None => self.slot(x, i, t),
        };
        let item = self.get_at(Mem::Item, t, p, 0);
        let _ = var;
        self.def_local(ps[0].2, item.clone());
        self.release(mark);
        let rv = if b == B::Map { self.evs(body, out_t) } else { vec![] };
        let r = if b == B::Map { rv[0] } else { self.expr(body) };
        match b {
            B::Map | B::SortBy => {
                let rv = if b == B::Map { rv } else { vec![r] };
                if fixed.is_some() {
                    let p = self.nth(data.unwrap(), i, out_t);
                    self.put_at(Mem::Item, out_t, &rv, p, 0);
                } else {
                    self.push(out.unwrap(), out_t, &rv);
                }
            }
            B::Filter => {
                if fixed.is_some() {
                    let n = self.b.use_var(acc);
                    let p = self.nth(data.unwrap(), n, t);
                    self.put_at(Mem::Item, t, &item, p, 0);
                    let r = self.b.ins().uextend(I, r);
                    let n = self.b.ins().iadd(n, r);
                    self.b.def_var(acc, n);
                } else {
                    let (keep, next) = (self.b.create_block(), self.b.create_block());
                    self.b.ins().brif(r, keep, &[], next, &[]);
                    self.b.switch_to_block(keep);
                    self.b.seal_block(keep);
                    self.push(out.unwrap(), t, &item);
                    self.b.ins().jump(next, &[]);
                    self.b.switch_to_block(next);
                    self.b.seal_block(next);
                }
            }
            B::Any | B::All => {
                self.b.def_var(acc, r);
                let next = self.b.create_block();
                let (yes, no) = if b == B::Any { (end, next) } else { (next, end) };
                self.b.ins().brif(r, yes, &[], no, &[]);
                self.b.switch_to_block(next);
                self.b.seal_block(next);
            }
            _ => {
                let old = self.b.use_var(acc);
                let r = if b == B::Count { self.b.ins().uextend(I, r) } else { r };
                let v = self.arith(Op::Add, &if b == B::Count { Ty::Long } else { ty.clone() }, old, r, ANY, ANY, ln);
                self.b.def_var(acc, v);
            }
        }
        let i = self.b.ins().iadd(i, one);
        self.b.ins().jump(head, &[BlockArg::from(i)]);
        self.b.seal_block(head);
        self.b.switch_to_block(end);
        self.b.seal_block(end);
        self.release(mark);
        self.end_region(mark);
        match (b, out) {
            (B::SortBy, Some(o)) => {
                let (s, k) = (self.int(self.size(t)), self.int(rt.kind()));
                self.rt("tn_sort_keys", &[x, s, o, k])
            }
            (_, Some(o)) => {
                if b == B::Filter && fixed.is_some() {
                    let n = self.b.use_var(acc);
                    self.set_len(o, n);
                }
                Some(o)
            }
            (B::Count, _) => {
                let n = self.b.use_var(acc);
                Some(self.b.ins().ireduce(types::I32, n))
            }
            _ => Some(self.b.use_var(acc)),
        }
    }

    fn builtin(&mut self, b: B, args: &[Expr], a: &[Value], ty: &Ty, ln: usize) -> Option<Value> {
        Some(match b {
            B::Print => {
                let (f, v) = match args[0].ty {
                    Ty::Int | Ty::Long => ("tn_print_int", self.wide(a[0])),
                    Ty::U64 => ("tn_print_u64", a[0]),
                    Ty::Float => ("tn_print_float", a[0]),
                    Ty::F32 => ("tn_print_f32", a[0]),
                    Ty::Bool => ("tn_print_bool", self.b.ins().uextend(I, a[0])),
                    _ => ("tn_print", self.to_str(&args[0].ty, a[0])),
                };
                return self.rt(f, &[v]);
            }
            B::Str => self.to_str(&args[0].ty, a[0]),
            B::Len => self.load(if args[0].ty == Ty::Str { Mem::StrLen } else { Mem::Header }, types::I32, a[0], 0),
            B::Push => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                if t.small() {
                    self.fit(a[1], args[1].rg, t, args[1].sp.line);
                }
                self.undeleted(&args[0].ty, a[0], ln);
                self.push(a[0], t, &[a[1]]);
                return None;
            }
            B::Pop => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let len = self.load(Mem::Header, types::I32, a[0], 0);
                let bad = self.b.ins().icmp_imm_s(IntCC::Equal, len, 0);
                self.stop(bad, 4, ln);
                let n = self.b.ins().iadd_imm_s(len, -1);
                self.store(Mem::Header, n, a[0], 0);
                let n = self.b.ins().uextend(I, n);
                let p = self.slot(a[0], n, t);
                self.get(Mem::Item, t, p, 0)
            }
            B::Array => {
                let Ty::Arr(t) = ty else { unreachable!() };
                if t.small() {
                    self.fit(a[1], args[1].rg, t, args[1].sp.line);
                }
                let x = self.spill(t, a[1]);
                let (n, s, l) = (self.wide(a[0]), self.int(self.size(t)), self.int(ln as i64));
                match self.p.deletes_data(ty) {
                    Some(kind) => {
                        let kind = self.int(kind);
                        self.rt("tn_del_arr_fill", &[n, x, s, kind, l]).unwrap()
                    }
                    None => self.rt("tn_arr_fill", &[n, x, s, l]).unwrap(),
                }
            }
            // a bool is 1 or 0
            B::Int | B::Long | B::U64 | B::Float | B::F32 if args[0].ty == Ty::Bool => {
                let w = self.b.ins().uextend(if b == B::Int { types::I32 } else { I }, a[0]);
                match b {
                    B::Float => self.b.ins().fcvt_from_uint(F, w),
                    B::F32 => self.b.ins().fcvt_from_uint(F4, w),
                    _ => w,
                }
            }
            B::Int | B::Long if args[0].ty.is_float() => self.b.ins().fcvt_to_sint_sat(ct(ty), a[0]),
            B::U64 if args[0].ty.is_float() => self.b.ins().fcvt_to_uint_sat(I, a[0]),
            B::Float if args[0].ty == Ty::F32 => self.b.ins().fpromote(F, a[0]),
            B::F32 if args[0].ty == Ty::Float => self.b.ins().fdemote(F4, a[0]),
            B::F32 if args[0].ty == Ty::F32 => a[0],
            B::F32 if args[0].ty.is_128() => self.rt(if args[0].ty == Ty::I128 { "tn_i128_f32" } else { "tn_u128_f32" }, a).unwrap(),
            B::F32 if args[0].ty == Ty::U64 => self.b.ins().fcvt_from_uint(F4, a[0]),
            B::F32 if args[0].ty.is_integer() => self.b.ins().fcvt_from_sint(F4, a[0]),
            B::F32 => {
                let l = self.int(ln as i64);
                self.rt("tn_parse_f32", &[a[0], l]).unwrap()
            }
            B::Float if args[0].ty.is_128() => self.rt(if args[0].ty == Ty::I128 { "tn_i128_f" } else { "tn_u128_f" }, a).unwrap(),
            B::I128 | B::U128 if args[0].ty.is_128() => a[0],
            B::I128 | B::U128 if args[0].ty == Ty::Str => {
                let l = self.int(ln as i64);
                self.rt(if b == B::I128 { "tn_parse_i128" } else { "tn_parse_u128" }, &[a[0], l]).unwrap()
            }
            B::I128 | B::U128 if args[0].ty.is_float() => {
                let x = if args[0].ty == Ty::F32 { self.b.ins().fpromote(F, a[0]) } else { a[0] };
                self.rt(if b == B::I128 { "tn_f2i128" } else { "tn_f2u128" }, &[x]).unwrap()
            }
            B::I128 | B::U128 => self.b.ins().uextend(W, a[0]), // a u64 or a bool; others were widened
            B::U64 if args[0].ty.is_128() => self.b.ins().ireduce(I, a[0]),
            B::Int | B::Long if args[0].ty.is_128() => {
                let of = &args[0].ty;
                let v = self.b.ins().ireduce(ct(ty), a[0]);
                let same = self.b.ins().sextend(W, v);
                let mut bad = self.b.ins().icmp(IntCC::NotEqual, same, a[0]);
                let z = self.int(0);
                let (_, hi) = self.b.ins().isplit(a[0]);
                let neg = self.b.ins().icmp(IntCC::SignedLessThan, hi, z);
                if *of == Ty::U128 {
                    bad = self.b.ins().bor(bad, neg);
                }
                let (fail, ok) = (self.b.create_block(), self.b.create_block());
                self.b.set_cold_block(fail);
                self.b.ins().brif(bad, fail, &[], ok, &[]);
                self.b.switch_to_block(fail);
                self.b.seal_block(fail);
                let neg = if *of == Ty::U128 { z } else { self.b.ins().uextend(I, neg) };
                let (k, l) = (self.int(ty.kind()), self.int(ln as i64));
                self.rt("tn_no_fit", &[a[0], neg, k, l]);
                self.b.ins().trap(TrapCode::unwrap_user(1));
                self.b.switch_to_block(ok);
                self.b.seal_block(ok);
                v
            }
            B::Float if args[0].ty == Ty::U64 => self.b.ins().fcvt_from_uint(F, a[0]),
            B::Float if args[0].ty.is_integer() => self.b.ins().fcvt_from_sint(F, a[0]),
            B::Float if args[0].ty == Ty::Str => {
                let l = self.int(ln as i64);
                self.rt("tn_parse_float", &[a[0], l]).unwrap()
            }
            B::Int | B::Long | B::U64 if args[0].ty == Ty::Str => {
                let (t, l) = (self.int(text_type(b)), self.int(ln as i64));
                let v = self.rt("tn_parse_int", &[a[0], t, l]).unwrap();
                if b == B::Int { self.b.ins().ireduce(types::I32, v) } else { v }
            }
            B::Int if args[0].ty != Ty::Int => {
                if args[0].ty == Ty::U64 {
                    let bad = self.b.ins().icmp_imm_u(IntCC::UnsignedGreaterThan, a[0], i32::MAX as i64);
                    let k = self.int(ty.kind());
                    self.guard(bad, 117, ln, Some(a[0]), Some(k));
                } else {
                    self.fit(a[0], args[0].rg, ty, ln);
                }
                self.b.ins().ireduce(types::I32, a[0])
            }
            B::Int | B::Long | B::U64 | B::Float => a[0],
            B::Sqrt => self.b.ins().sqrt(a[0]),
            B::Floor => self.b.ins().floor(a[0]),
            B::Slice => {
                let l = self.int(ln as i64);
                let x = self.wide(a[1]);
                let y = if a.len() > 2 { self.wide(a[2]) } else { self.int(i64::MAX) }; // a[i..]
                match &args[0].ty {
                    Ty::Arr(t) => {
                        let (s, kind) = (self.int(self.size(t)), self.int(self.p.deletes_data(ty).unwrap_or(-1)));
                        self.rt("tn_arr_slice", &[a[0], x, y, s, kind, l]).unwrap()
                    }
                    _ => self.rt("tn_slice", &[a[0], x, y, l]).unwrap(),
                }
            }
            B::Insert => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                if t.small() {
                    self.fit(a[2], args[2].rg, t, args[2].sp.line);
                }
                let (i, s, l) = (self.wide(a[1]), self.int(self.size(t)), self.int(ln as i64));
                self.undeleted(&args[0].ty, a[0], ln);
                let p = self.rt("tn_insert", &[a[0], i, s, l]).unwrap();
                self.set(Mem::Item, t, a[2], p, 0);
                return None;
            }
            B::Remove if matches!(args[0].ty, Ty::Arr(_)) => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let i = self.index(Mem::Header, a[0], a[1], ln);
                let p = self.slot(a[0], i, t);
                let v = self.get(Mem::Item, t, p, 0);
                let s = self.int(self.size(t));
                self.rt("tn_remove_at", &[a[0], i, s]);
                v
            }
            B::Find if matches!(args[0].ty, Ty::Arr(_)) => {
                let p = self.index_of(&args[0].ty, &args[1].ty, a);
                self.b.ins().ireduce(types::I32, p)
            }
            B::Chr => {
                let l = self.int(ln as i64);
                let c = self.wide(a[0]);
                self.rt("tn_chr", &[c, l]).unwrap()
            }
            B::Hash => {
                let s = self.int((args[0].ty == Ty::Str) as i64);
                let x = self.wide(a[0]);
                self.rt("tn_hash64", &[x, s]).unwrap()
            }
            B::Args => self.rt("tn_args", &[]).unwrap(),
            B::Globals => {
                let Ty::Struct(s) = ty else { unreachable!() };
                let n = self.int(self.p.structs[*s].vat.size.max(self.p.structs[*s].at.size));
                self.rt("tn_globals", &[n]).unwrap()
            }
            B::ReadInput => {
                let l = self.int(ln as i64);
                self.rt("tn_read_input", &[l]).unwrap()
            }
            B::ReadFile => {
                let l = self.int(ln as i64);
                self.rt("tn_read_file", &[a[0], l]).unwrap()
            }
            B::FileExists | B::IsInt | B::IsLong | B::IsFloat => {
                let l = self.int(ln as i64);
                let r = match b {
                    B::FileExists => self.rt("tn_file_exists", &[a[0], l]),
                    B::IsInt | B::IsLong => {
                        let t = self.int(text_type(b));
                        self.rt("tn_is_int", &[a[0], t])
                    }
                    _ => self.rt("tn_is_float", &[a[0], l]),
                };
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r.unwrap(), 0)
            }
            B::WriteFile => {
                let l = self.int(ln as i64);
                return self.rt("tn_write_file", &[a[0], a[1], l]);
            }
            B::Snap => {
                let l = self.int(ln as i64);
                return self.rt("tn_snap", &[a[0], a[1], a[2], l]);
            }
            B::Exit => {
                let l = self.int(ln as i64);
                let c = self.wide(a[0]);
                return self.rt("tn_exit", &[c, l]);
            }
            B::Conc => {
                // spec/concurrency.md: the operation, then up to four ints and addresses
                let mut v: Vec<Value> = a.iter().map(|x| self.wide(*x)).collect();
                while v.len() < 5 {
                    v.push(self.int(0));
                }
                // A scalar receive in the runtime library need not parse a descriptor
                // for each message. Keep the optional and all argument evaluations.
                if let (EK::Int(op::RECV), Ty::Enum(w, 0)) = (&args[0].k, ty) {
                    let some = &self.p.enums[*w].variants[0];
                    let (size, off) = (some.vat.size, i64::from(some.vat.off[0]));
                    let t = &some.tys[0];
                    if matches!(t, Ty::Int | Ty::Long | Ty::U64) && off >= 4 && size - off == t.size() {
                        v[2] = self.int(size);
                        v[4] = self.int(off);
                    }
                }
                let r = self.rt("tn_conc", &v).unwrap();
                match ty {
                    Ty::Void => return None,
                    Ty::Bool => self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0),
                    _ => r,
                }
            }
            B::Unhandled => {
                let l = self.int(ln as i64);
                return self.rt("tn_unhandled", &[a[0], l]);
            }
            B::Contract => {
                let l = self.int(ln as i64);
                return self.rt("tn_contract", &[a[0], l, a[1]]);
            }
            // a load and two stores instead of calls: functions with `requires` stay as fast as without
            B::CallLine | B::Line => {
                let fl = MemFlagsData::trusted();
                let gv = self.data_gv(self.env.call_line);
                let at = self.b.ins().symbol_value(I, gv);
                if b == B::Line {
                    self.b.ins().store(fl, a[0], at, 0);
                    return Some(a[1]);
                }
                let v = self.b.ins().load(I, fl, at, 0);
                let zero = self.int(0);
                self.b.ins().store(fl, zero, at, 0);
                v
            }
            B::Wrap => unreachable!(), // in `expr`
            B::Checked => self.checked(args, a, ty, ln),
            B::Abs if ty.is_float() => self.b.ins().fabs(a[0]),
            B::Abs if *ty == Ty::I128 => {
                let z = self.zero_128();
                let neg = self.b.ins().icmp(IntCC::SignedLessThan, a[0], z);
                let x = self.b.ins().isub(z, a[0]);
                self.b.ins().select(neg, x, a[0])
            }
            B::Abs => {
                if overflows(Op::Sub, ty, (0, 0), args[0].rg) {
                    let bad = self.b.ins().icmp_imm_s(IntCC::Equal, a[0], i32::MIN as i64);
                    self.stop(bad, OVERFLOW, ln);
                }
                self.b.ins().iabs(a[0])
            }
            B::Sum | B::Min | B::Max if args.len() == 1 => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let (op, k, l) = (self.int(fold_op(b)), self.int(t.kind()), self.int(ln as i64));
                if t.is_128() {
                    return self.rt(if **t == Ty::I128 { "tn_fold_i128" } else { "tn_fold_u128" }, &[a[0], op, l]);
                }
                let r = self.rt("tn_fold", &[a[0], op, k, l]).unwrap();
                match ty {
                    Ty::Float => self.b.ins().bitcast(F, MemFlagsData::new(), r),
                    Ty::F32 => {
                        let r = self.b.ins().bitcast(F, MemFlagsData::new(), r);
                        self.b.ins().fdemote(F4, r)
                    }
                    Ty::Int => self.b.ins().ireduce(types::I32, r),
                    _ => r,
                }
            }
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum => unreachable!(),
            B::Range => {
                let l = self.int(ln as i64);
                let (x, y) = (self.wide(a[0]), self.wide(a[1]));
                self.rt("tn_range", &[x, y, l]).unwrap()
            }
            B::Reverse => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let s = self.int(self.size(t));
                return self.rt("tn_reverse", &[a[0], s]);
            }
            B::Unique => {
                let Ty::Arr(t) = ty else { unreachable!() };
                let (s, l) = (self.int(t.kind()), self.int(ln as i64));
                self.rt("tn_unique", &[a[0], s, l]).unwrap()
            }
            B::Contains | B::StartsWith | B::EndsWith => {
                let r = match (b, &args[0].ty) {
                    (B::Contains, Ty::Arr(_)) => {
                        let p = self.index_of(&args[0].ty, &args[1].ty, a);
                        return Some(self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, p, 0));
                    }
                    (B::Contains, _) => {
                        let p = self.rt("tn_find", a).unwrap();
                        return Some(self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, p, 0));
                    }
                    (B::StartsWith, _) => self.rt("tn_starts", a),
                    _ => self.rt("tn_ends", a),
                };
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r.unwrap(), 0)
            }
            B::Replace => {
                let l = self.int(ln as i64);
                self.rt("tn_replace", &[a[0], a[1], a[2], l]).unwrap()
            }
            B::Trim => self.rt("tn_strip", a).unwrap(),
            B::Upper | B::Lower => {
                let up = self.int((b == B::Upper) as i64);
                self.rt("tn_case", &[a[0], up]).unwrap()
            }
            B::Copy => match ty {
                Ty::Map(k, t) => {
                    let s = self.int(key_str(k));
                    let m = self.rt("tn_map_copy", &[a[0], s]).unwrap();
                    match self.p.deletes_boxes(&args[0].ty) {
                        // value structs of its own
                        0 if self.p.is_value(t) => {
                            let n = self.int(crate::own::box_size(self.p, t));
                            self.rt("tn_map_own", &[m, n]).unwrap()
                        }
                        0 => m,
                        b => {
                            let b = self.int(b);
                            self.rt("tn_del_boxes", &[m, b]).unwrap()
                        }
                    }
                }
                Ty::Arr(t) => {
                    let (s, l) = (self.int(self.size(t)), self.int(ln as i64));
                    self.rt("tn_arr_copy", &[a[0], s, l]).unwrap()
                }
                _ => unreachable!(),
            },
            B::Min | B::Max => {
                let c = self.cmp(if b == B::Min { Op::Lt } else { Op::Gt }, ty, a[1], a[0]);
                self.b.ins().select(c, a[1], a[0])
            }
            B::Delete if self.p.deletes_data(&args[0].ty).is_some() => {
                let (kind, l) = (self.int(self.p.deletes_data(&args[0].ty).unwrap()), self.int(ln as i64));
                return match &args[0].ty {
                    Ty::Arr(t) => {
                        let s = self.int(self.size(t));
                        self.rt("tn_del_arr", &[a[0], s, kind, l])
                    }
                    t => {
                        let b = self.int(self.p.deletes_boxes(t));
                        self.rt("tn_del_map", &[a[0], b, kind, l])
                    }
                };
            }
            B::Delete if args.len() == 2 => {
                let (opt, s) = self.p.deletes_struct(&args[0].ty);
                let (d, opt, l) = (self.literal(Lit::Shape(shape_lit(&crate::linear::shape(self.p, s)))), self.int(opt as i64), self.int(ln as i64));
                return self.rt("tn_del_all", &[a[0], opt, a[1], d, l]);
            }
            B::Delete => {
                let (opt, s) = self.p.deletes_struct(&args[0].ty);
                let (off, kind, l) = (self.int(self.p.mark_at(s, true).unwrap()), self.int(s as i64), self.int(ln as i64));
                return self.rt(if opt { "tn_del_opt" } else { "tn_del" }, &[a[0], off, kind, l]);
            }
            B::Sort => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let k = self.int(t.kind());
                return self.rt("tn_sort", &[a[0], k]);
            }
            B::SortBy => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let s = self.int(self.size(t));
                return self.rt("tn_sort_by", &[a[0], a[1], s]);
            }
            B::Split => {
                let l = self.int(ln as i64);
                self.rt("tn_split", &[a[0], a[1], l]).unwrap()
            }
            B::Join => self.rt("tn_join", a).unwrap(),
            B::Find => {
                let p = self.rt("tn_find", a).unwrap();
                self.b.ins().ireduce(types::I32, p)
            }
            B::Has | B::Get | B::Remove => {
                let s = self.int(key_str(&args[1].ty));
                let k = self.bits(&args[1].ty, a[1]);
                if b == B::Remove {
                    return self.rt("tn_map_del", &[a[0], k, s]);
                }
                let p = self.rt("tn_map_find", &[a[0], k, s]).unwrap();
                if b == B::Has {
                    return Some(self.b.ins().icmp_imm_s(IntCC::NotEqual, p, 0));
                }
                let (hit, end) = (self.b.create_block(), self.b.create_block());
                let out = self.b.append_block_param(end, ct(ty));
                self.b.ins().brif(p, hit, &[], end, &[BlockArg::from(a[2])]);
                self.b.switch_to_block(hit);
                self.b.seal_block(hit);
                let Ty::Map(_, t) = &args[0].ty else { unreachable!() };
                let v = self.get_val(t, p);
                self.b.ins().jump(end, &[BlockArg::from(v)]);
                self.b.switch_to_block(end);
                self.b.seal_block(end);
                out
            }
            B::Keys => {
                let Ty::Arr(t) = ty else { unreachable!() };
                let (k, l) = (self.int(t.kind()), self.int(ln as i64));
                self.rt("tn_map_keys", &[a[0], k, l]).unwrap()
            }
        })
    }
}
