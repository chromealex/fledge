//! Turns vector types, operators, swizzles and the shader built-ins into structs and calls of the prelude
//! (prelude.rs), so that the ordinary checker and backends run them. Checks on the way that functions which
//! run on the GPU use only what a GPU has.
use super::*;
use crate::diag::{Diag, Span};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Calls `fe` on every expression and `ft` on every type written in `s`.
pub fn walk_stmt(s: &Stmt, fe: &mut dyn FnMut(&Expr), ft: &mut dyn FnMut(&TyEx)) {
    let block = |b: &Vec<Stmt>, fe: &mut dyn FnMut(&Expr), ft: &mut dyn FnMut(&TyEx)| b.iter().for_each(|s| walk_stmt(s, fe, ft));
    match &s.k {
        SK::Let(_, _, _, _, t, v, _) => {
            if let Some(t) = t {
                ft(t);
            }
            walk_expr(v, fe);
        }
        SK::Assign(a, _, b) => {
            walk_expr(a, fe);
            walk_expr(b, fe);
        }
        SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => walk_expr(e, fe),
        SK::If(c, a, b) => {
            walk_expr(c, fe);
            block(a, fe, ft);
            block(b, fe, ft);
        }
        SK::While(c, b) | SK::Each(_, _, c, b, _) => {
            walk_expr(c, fe);
            block(b, fe, ft);
        }
        SK::For(_, _, a, b, body, _) => {
            walk_expr(a, fe);
            walk_expr(b, fe);
            block(body, fe, ft);
        }
        SK::Match(m) => {
            walk_expr(&m.on, fe);
            for a in &m.arms {
                block(&a.body, fe, ft);
                if let Some(v) = &a.value {
                    walk_expr(v, fe);
                }
            }
        }
        SK::Return(None) | SK::Break | SK::Continue => {}
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                walk_expr(a, fe);
                walk_expr(b, fe);
                block(body, fe, ft);
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| walk_expr(&l.e, fe)),
            Conc::Lock { m, body, .. } => {
                walk_expr(m, fe);
                block(body, fe, ft);
            }
        },
    }
}
pub fn walk_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.k {
        EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Field(x, ..) | EK::Fun(_, x) => walk_expr(x, f),
        EK::Bin(_, a, b) | EK::Index(a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        EK::Call(_, _, v, _) | EK::Array(v) | EK::Variant(_, _, v) | EK::Fmt(v) => v.iter().for_each(|x| walk_expr(x, f)),
        EK::CallFn(x, v) => {
            walk_expr(x, f);
            v.iter().for_each(|x| walk_expr(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|x| walk_expr(&x.val, f)),
        EK::Map(v) => v.iter().for_each(|(a, b)| {
            walk_expr(a, f);
            walk_expr(b, f)
        }),
        EK::Match(m) => {
            walk_expr(&m.on, f);
            for a in &m.arms {
                for s in &a.body {
                    walk_stmt(s, f, &mut |_| {});
                }
                if let Some(v) = &a.value {
                    walk_expr(v, f);
                }
            }
        }
        _ => {}
    }
}

/// Shader attributes and where they may stand.
pub const STAGES: &[&str] = &["vertex", "fragment", "compute"];
pub const BUILTINS_IN: &[(&str, &str)] = &[
    ("vertex_index", "vertex"),
    ("instance_index", "vertex"),
    ("position", "fragment"),
    ("front_facing", "fragment"),
    ("global_invocation_id", "compute"),
    ("local_invocation_id", "compute"),
    ("workgroup_id", "compute"),
    ("num_workgroups", "compute"),
    ("local_invocation_index", "compute"),
    ("subgroup_invocation_id", "compute"),
    ("subgroup_size", "compute"),
];

/// Built-in functions of shaders: name, and how they treat their arguments.
#[derive(Clone, Copy, PartialEq)]
pub enum Fk {
    /// lane by lane, floats only; scalars are spread over the lanes of a vector argument
    Float,
    /// lane by lane, float, int or u32
    Num,
    /// gives a float: dot, length, distance
    Reduce,
    /// gives the vector type: normalize, cross, reflect, refract, faceforward
    Geo,
    /// transpose, determinant
    Mat,
    Select,
}
pub const FUNCS: &[(&str, usize, Fk)] = &[
    ("sin", 1, Fk::Float), ("cos", 1, Fk::Float), ("tan", 1, Fk::Float), ("asin", 1, Fk::Float), ("acos", 1, Fk::Float),
    ("atan", 1, Fk::Float), ("sinh", 1, Fk::Float), ("cosh", 1, Fk::Float), ("tanh", 1, Fk::Float), ("exp", 1, Fk::Float),
    ("exp2", 1, Fk::Float), ("log", 1, Fk::Float), ("log2", 1, Fk::Float), ("sqrt", 1, Fk::Float), ("inversesqrt", 1, Fk::Float),
    ("floor", 1, Fk::Float), ("ceil", 1, Fk::Float), ("fract", 1, Fk::Float), ("round", 1, Fk::Float), ("trunc", 1, Fk::Float),
    ("radians", 1, Fk::Float), ("degrees", 1, Fk::Float), ("saturate", 1, Fk::Float), ("pow", 2, Fk::Float), ("atan2", 2, Fk::Float),
    ("step", 2, Fk::Float), ("mix", 3, Fk::Float), ("smoothstep", 3, Fk::Float), ("fma", 3, Fk::Float),
    ("abs", 1, Fk::Num), ("sign", 1, Fk::Num), ("min", 2, Fk::Num), ("max", 2, Fk::Num), ("clamp", 3, Fk::Num),
    ("dot", 2, Fk::Reduce), ("length", 1, Fk::Reduce), ("distance", 2, Fk::Reduce),
    ("normalize", 1, Fk::Geo), ("cross", 2, Fk::Geo), ("reflect", 2, Fk::Geo), ("refract", 3, Fk::Geo), ("faceforward", 3, Fk::Geo),
    ("transpose", 1, Fk::Mat), ("determinant", 1, Fk::Mat), ("select", 3, Fk::Select),
];
/// Texture functions: sample(t, s, uv), load(t, xy), store(img, xy, color), size(t).
pub const TEX: &[(&str, usize)] = &[("sample", 3), ("load", 2), ("store", 3), ("size", 1)];
/// Functions of the GPU itself: Fledge name, short name in the prelude (`shader_x_SHORT_types`), arguments.
/// On the CPU an invocation is alone: barriers do nothing, a subgroup has one lane.
pub const INTR: &[(&str, &str, usize)] = &[
    ("barrier", "barrier", 0), ("storage_barrier", "sbarrier", 0),
    ("subgroup_add", "sgadd", 1), ("subgroup_inclusive_add", "sgincl", 1), ("subgroup_exclusive_add", "sgexcl", 1),
    ("subgroup_min", "sgmin", 1), ("subgroup_max", "sgmax", 1), ("subgroup_shuffle", "sgshuffle", 2), ("subgroup_broadcast", "sgbcast", 2),
    ("bitcast_float", "bcf", 1), ("bitcast_u32", "bcu", 1), ("bitcast_int", "bci", 1),
    ("count_ones", "popc", 1), ("count_leading_zeros", "clz", 1), ("count_trailing_zeros", "ctz", 1), ("reverse_bits", "rev", 1),
    ("gather", "gather", 4), ("sample_level", "lod", 4),
];
/// Fledge built-ins that also run on the GPU.
const GPU_BUILTINS: &[&str] = &["int", "float", "f32", "sqrt", "floor", "abs", "min", "max"];

fn op_name(op: Op) -> Option<&'static str> {
    Some(match op {
        Op::Add => "add",
        Op::Sub => "sub",
        Op::Mul => "mul",
        Op::Div => "div",
        Op::Rem => "rem",
        _ => return None,
    })
}

/// The type of `a op b` for vectors and matrices.
pub fn vec_op(op: Op, a: &G, b: &G) -> Result<G, String> {
    let bad = || Err(format!("`{}` does not work on {} and {}", op_sym(op), a.name(), b.name()));
    if op == Op::Rem && (a.kind() == Some(S::F) || b.kind() == Some(S::F)) {
        return Err("`%` works on integers only; for floats write x - y * floor(x / y)".into());
    }
    match (a, b) {
        (G::V(S::B, _), _) | (_, G::V(S::B, _)) => bad(),
        (G::V(s, n), G::V(t, m)) if s == t && (n == m || *n == 1 || *m == 1) => Ok(G::V(*s, *n.max(m))),
        (G::M(n), G::V(S::F, m)) if n == m && op == Op::Mul => Ok(b.clone()),
        (G::V(S::F, m), G::M(n)) if n == m && op == Op::Mul => Ok(a.clone()),
        (G::M(n), G::M(m)) if n == m && matches!(op, Op::Mul | Op::Add | Op::Sub) => Ok(a.clone()),
        (G::M(_), G::V(S::F, 1)) | (G::V(S::F, 1), G::M(_)) if op == Op::Mul => Ok(if a.is_scalar() { b.clone() } else { a.clone() }),
        _ => bad(),
    }
}
pub fn op_sym(op: Op) -> &'static str {
    match op {
        Op::Or => "||",
        Op::And => "&&",
        Op::Eq => "==",
        Op::Ne => "!=",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::BitAnd => "&",
        Op::Shl => "<<",
        Op::Shr => ">>",
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
    }
}

/// Lane names of a swizzle as x, y, z, w; None if `s` is none.
pub fn swizzle(s: &str, n: u8) -> Option<String> {
    let sets = ["xyzw", "rgba"];
    let set = sets.iter().find(|set| s.chars().all(|c| set.contains(c)))?;
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    s.chars()
        .map(|c| {
            let i = set.find(c).unwrap();
            (i < n as usize).then(|| "xyzw".as_bytes()[i] as char)
        })
        .collect()
}

fn mk(k: EK, sp: Span) -> Expr {
    let height = match &k {
        EK::Call(_, _, v, _) => 1 + v.iter().map(|x| x.height).max().unwrap_or(0),
        _ => 1,
    };
    Expr { k, sp, ty: Ty::Err, paren: false, height, rg: ANY }
}
fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, mk(EK::Bool(false), e.sp))
}
fn is_place(e: &Expr) -> bool {
    matches!(e.k, EK::Var(..) | EK::Field(..) | EK::Index(..))
}
fn root(e: &Expr) -> Option<&str> {
    match &e.k {
        EK::Var(n, _) => Some(n),
        EK::Field(x, ..) | EK::Index(x, _) => root(x),
        _ => None,
    }
}

enum Place {
    Plain(G),
    /// a swizzle of more than one lane: base type, lanes as xyzw
    Swz(G, String),
    /// an item of a vector or column of a matrix: base type
    At(G),
}

pub struct Lower<'a> {
    /// fields of each struct by its key: its name, or `file.Name` when another file has a struct of that name
    pub structs: HashMap<String, Vec<(String, G)>>,
    /// key in `structs` of each struct: by file and name
    skeys: HashMap<(usize, String), String>,
    /// the file that a file calls `name` in its `use` lines
    uses: &'a dyn Fn(usize, &str) -> Option<usize>,
    /// by file and name
    funcs: HashMap<(usize, String), (Vec<G>, G, bool)>,
    /// file of each function
    file: usize,
    consts: HashMap<String, G>,
    scopes: Vec<HashMap<String, G>>,
    params: HashSet<String>,
    gpu: bool,
    /// depth of inline functions, whose parameters have no types before checking
    in_fun: usize,
    /// where the entry points start
    entries: HashSet<usize>,
    ret: G,
    pub need: BTreeSet<String>,
    pub errs: Vec<Diag>,
}

/// The same after `lower`, which writes u32 variables as long: in GPU code a long is a u32.
pub fn g_in(t: &TyEx, structs: &HashMap<String, Vec<(String, G)>>, lowered: bool) -> G {
    if let (TyEx::Name(n, _), true) = (t, lowered) {
        if n == "long" {
            return U1;
        }
    }
    match t {
        TyEx::Name(n, _) => {
            // a struct of another file: shapes.Circle
            let n = n.rsplit('.').next().unwrap();
            G::builtin(n).or_else(|| structs.contains_key(n).then(|| G::St(n.to_string()))).unwrap_or(G::Other)
        }
        TyEx::Arr(t) => G::Buf(Box::new(g_in(t, structs, lowered))),
        _ => G::Other,
    }
}

/// Lowers `p` in place. Gives the errors found. `uses(file, name)`: the file that `file` calls `name`;
/// `label(file)`: a short name of a file, for the keys of structs whose name is in more than one file.
pub fn lower(p: &mut Prog, file_of: &dyn Fn(usize) -> usize, uses: &dyn Fn(usize, &str) -> Option<usize>, label: &dyn Fn(usize) -> String) -> Vec<Diag> {
    let mut l = Lower {
        structs: HashMap::new(),
        skeys: HashMap::new(),
        uses,
        funcs: HashMap::new(),
        file: 0,
        in_fun: 0,
        consts: HashMap::new(),
        scopes: vec![],
        params: HashSet::new(),
        gpu: false,
        entries: p.funcs.iter().filter(|f| p.attrs.iter().any(|a| a.on == f.sp && STAGES.contains(&a.name.as_str()))).map(|f| f.sp.s).collect(),
        ret: G::Void,
        need: BTreeSet::new(),
        errs: vec![],
    };
    for s in &p.structs {
        if VEC_NAMES.contains(&s.name.as_str()) {
            l.errs.push(Diag::new("FDG0004", s.sp, format!("`{}` is a built-in type of shaders; choose another name", s.name)));
        }
    }
    // a struct is known by its file and name: two files may each have a `Body`
    let mut files_of: HashMap<&str, HashSet<usize>> = HashMap::new();
    for s in &p.structs {
        files_of.entry(s.name.as_str()).or_default().insert(file_of(s.sp.s));
    }
    for s in &p.structs {
        let f = file_of(s.sp.s);
        let key = if files_of[s.name.as_str()].len() == 1 { s.name.clone() } else { format!("{}.{}", label(f), s.name) };
        l.skeys.insert((f, s.name.clone()), key.clone());
        l.structs.insert(key, vec![]);
    }
    for s in &p.structs {
        l.file = file_of(s.sp.s);
        let fs: Vec<(String, G)> = s.fields.iter().map(|f| (f.0.clone(), l.g(&f.2))).collect();
        let key = l.skeys[&(l.file, s.name.clone())].clone();
        l.structs.insert(key, fs);
    }
    for f in p.funcs.iter().filter(|f| !f.is_test) {
        l.file = file_of(f.sp.s);
        let ps = f.params.iter().map(|x| l.g(&x.2)).collect();
        let r = f.ret.as_ref().map_or(G::Void, |t| l.g(t));
        l.funcs.entry((l.file, f.name.clone())).or_insert((ps, r, f.ext.is_some()));
    }
    l.file = 0;
    for c in &p.consts {
        let g = match (&c.ty, &c.val.k) {
            (Some(t), _) => {
                l.file = file_of(c.sp.s);
                l.g(t)
            }
            (None, EK::Float(_)) => F1,
            (None, EK::Int(_)) => I1,
            (None, EK::Bool(_)) => B1,
            _ => G::Other,
        };
        l.consts.insert(c.name.clone(), g);
    }
    let gpu = l.reachable(p, file_of);
    for e in crate::shader::emit::entries(p, &l.structs, false) {
        if let Err(d) = e {
            l.errs.push(d);
        }
    }
    l.errs.extend(super::layout::check(p, &l.structs));
    for (i, f) in p.funcs.iter_mut().enumerate() {
        l.file = file_of(f.sp.s);
        l.func(f, gpu.contains(&i));
    }
    let src = super::prelude::source(&l.need, &l.structs);
    match crate::lexer::lex_from(&src, 0, 1) {
        Ok(mut t) => {
            // the prelude belongs to the main file, which starts at 0 (names.rs lets all files see it)
            for x in &mut t {
                x.sp = Span { s: 0, e: 0, line: 1 };
            }
            let mut ps = crate::parser::Parser::new(t);
            let pre = ps.program();
            if let Some(d) = ps.errs.first() {
                panic!("shader prelude: {}\n{src}", d.msg);
            }
            p.structs.extend(pre.structs);
            p.funcs.extend(pre.funcs);
        }
        Err(d) => panic!("shader prelude: {}", d.msg),
    }
    l.errs
}

impl Lower<'_> {
    /// The key in `structs` of the struct `n` as the current file writes it: `Body`, or `shapes.Body` of a
    /// file it uses.
    fn skey(&self, n: &str) -> Option<String> {
        let (file, name) = match n.split_once('.') {
            Some((m, x)) => ((self.uses)(self.file, m)?, x),
            None => (self.file, n),
        };
        if let Some(k) = self.skeys.get(&(file, name.to_string())) {
            return Some(k.clone());
        }
        // a struct of the prelude, or of a file whose `use` is missing (the checker reports it)
        self.structs.contains_key(name).then(|| name.to_string())
    }
    /// The type a written type stands for in the current file.
    fn g(&self, t: &TyEx) -> G {
        match t {
            TyEx::Name(n, _) => G::builtin(n.rsplit('.').next().unwrap()).or_else(|| self.skey(n).map(G::St)).unwrap_or(G::Other),
            TyEx::Arr(t) => G::Buf(Box::new(self.g(t))),
            _ => G::Other,
        }
    }
    fn err(&mut self, code: &'static str, sp: Span, m: impl Into<String>) {
        self.errs.push(Diag::new(code, sp, m));
    }
    /// Something a GPU cannot do, in a function that runs there.
    fn no_gpu(&mut self, sp: Span, what: &str) {
        if self.gpu {
            self.err("FDG0013", sp, format!("{what} cannot run on the GPU, and this function runs there (spec/shaders.md)"));
        }
    }

    /// Functions that run on the GPU: the entry points and all they call. Reports recursion.
    fn reachable(&mut self, p: &Prog, file_of: &dyn Fn(usize) -> usize) -> HashSet<usize> {
        let idx: HashMap<(usize, &str), usize> = p.funcs.iter().enumerate().filter(|f| !f.1.is_test).map(|(i, f)| ((file_of(f.sp.s), f.name.as_str()), i)).collect();
        let mut out = HashSet::new();
        let entries: Vec<usize> = p.funcs.iter().enumerate().filter(|(_, f)| p.attrs.iter().any(|a| a.on == f.sp && STAGES.contains(&a.name.as_str()))).map(|x| x.0).collect();
        fn visit(p: &Prog, i: usize, idx: &HashMap<(usize, &str), usize>, file_of: &dyn Fn(usize) -> usize, stack: &mut Vec<usize>, out: &mut HashSet<usize>, errs: &mut Vec<Diag>) {
            stack.push(i);
            out.insert(i);
            let mut calls = vec![];
            let file = file_of(p.funcs[i].sp.s);
            for s in &p.funcs[i].body {
                walk_stmt(s, &mut |e| {
                    if let EK::Call(n, sp, ..) = &e.k {
                        if let Some(&j) = idx.get(&(file, n.as_str())) {
                            calls.push((j, *sp));
                        }
                    }
                }, &mut |_| {});
            }
            for (j, sp) in calls {
                if stack.contains(&j) {
                    errs.push(Diag::new("FDG0013", sp, format!("`{}` calls itself through this call; a GPU has no recursion: use a loop", p.funcs[j].name)));
                } else if !out.contains(&j) {
                    visit(p, j, idx, file_of, stack, out, errs);
                }
            }
            stack.pop();
        }
        for e in entries {
            visit(p, e, &idx, file_of, &mut vec![], &mut out, &mut self.errs);
        }
        out
    }

    fn func(&mut self, f: &mut Func, gpu: bool) {
        self.gpu = gpu;
        self.scopes = vec![HashMap::new()];
        self.params.clear();
        if gpu && f.ext.is_some() {
            self.err("FDG0013", f.sp, "a C function cannot run on the GPU");
        }
        // buffers only as parameters of entry points
        let entry = gpu && self.entries.contains(&f.sp.s);
        for i in 0..f.params.len() {
            let g = self.ty(&mut f.params[i].2, entry);
            if gpu && !entry && g == G::Img {
                self.err("FDG0013", f.params[i].1, "an image2d is a parameter of an entry point only (WGSL passes no storage texture to a function); return the color and store it there");
            }
            self.params.insert(f.params[i].0.clone());
            self.scopes[0].insert(f.params[i].0.clone(), g);
        }
        self.ret = match &mut f.ret {
            Some(t) => self.ty(t, false),
            None => G::Void,
        };
        let mut body = std::mem::take(&mut f.body);
        self.block(&mut body);
        f.body = body;
    }

    /// The type of a written type; makes a u32 variable a long, and reports types the GPU lacks.
    fn ty(&mut self, t: &mut TyEx, buf: bool) -> G {
        let g = self.g(t);
        if self.gpu {
            let bad = match (&g, &*t) {
                (_, TyEx::Name(n, _)) if n == "long" => Some("a long; GPUs have 32-bit integers: int or u32"),
                (G::Other, _) => Some("this type"),
                (G::Buf(i), _) if !buf || !matches!(**i, G::V(..) | G::M(_) | G::St(_)) => Some("an array, except a parameter of an entry point,"),
                (G::St(k), _) if k.contains('.') => Some("a struct whose name a struct of another file has too (rename one)"),
                (G::Buf(i), _) if matches!(&**i, G::St(k) if k.contains('.')) => Some("a struct whose name a struct of another file has too (rename one)"),
                _ => None,
            };
            if let Some(m) = bad {
                let sp = match &*t {
                    TyEx::Name(_, sp) | TyEx::Map(_, sp, _) | TyEx::Opt(_, sp) | TyEx::Res(_, _, sp) => *sp,
                    TyEx::Arr(x) => match &**x {
                        TyEx::Name(_, sp) => *sp,
                        _ => Span::default(),
                    },
                    TyEx::Fn(..) => Span::default(),
                    TyEx::Gen(_, sp, _) => *sp,
                };
                self.no_gpu(sp, &format!("{m} `{}`", crate::parser::show_ty(t)));
            }
        }
        if let TyEx::Name(n, sp) = t {
            if n == "u32" {
                *t = TyEx::Name("long".into(), *sp);
            }
        }
        g
    }

    /// Return type of the function `n` seen from the current file, and whether it is C. A function of another
    /// file (shapes.area) is found by its name if all functions of that name in other files agree.
    fn func_of(&self, n: &str) -> Option<(G, bool)> {
        if let Some(f) = self.funcs.get(&(self.file, n.to_string())) {
            return Some((f.1.clone(), f.2));
        }
        let (m, short) = n.split_once('.')?;
        if let Some(f) = (self.uses)(self.file, m).and_then(|file| self.funcs.get(&(file, short.to_string()))) {
            return Some((f.1.clone(), f.2));
        }
        let all: Vec<_> = self.funcs.iter().filter(|((f, x), _)| *f != self.file && x == short).map(|(_, v)| v).collect();
        let first = all.first()?;
        all.iter().all(|v| v.1 == first.1).then(|| (first.1.clone(), first.2))
    }

    fn look(&self, n: &str) -> G {
        for s in self.scopes.iter().rev() {
            if let Some(g) = s.get(n) {
                return g.clone();
            }
        }
        self.consts.get(n).cloned().unwrap_or(G::Other)
    }

    fn block(&mut self, b: &mut [Stmt]) {
        self.scopes.push(HashMap::new());
        for s in b.iter_mut() {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    fn call(&mut self, name: String, sp: Span, args: Vec<Expr>) -> Expr {
        self.need.insert(name.clone());
        mk(EK::Call(name, sp, args, Callee::Unresolved), sp)
    }

    /// Copies a vector, matrix, or in GPU code a struct, that is read from a variable, field or item, since
    /// these are values on a GPU but shared on the CPU.
    fn copy(&mut self, e: &mut Expr, t: &G) {
        if is_place(e) && (t.is_value() || (self.gpu && matches!(t, G::St(_)))) {
            let x = take(e);
            *e = self.call(format!("shader_copy_{}", t.name()), x.sp, vec![x]);
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.k {
            SK::Let(name, _, _, _, t, v, _) => {
                let tv = self.ex(v);
                let g = match t {
                    Some(t) => {
                        let g = self.ty(t, false);
                        if (g.is_value() || tv.is_value()) && tv != G::Other && g != tv && !(tv == I1 && g == U1) {
                            self.err("FDG0006", v.sp, format!("this is a {}, not a {}", tv.name(), g.name()));
                        }
                        g
                    }
                    None => {
                        // a float of GPU code is an f32, also `var total = 0.0`, as on the GPU
                        if self.gpu && tv == F1 {
                            *t = Some(TyEx::Name("f32".into(), v.sp));
                        }
                        tv
                    }
                };
                if self.gpu && matches!(g, G::Buf(_) | G::Tex | G::Cube | G::Img | G::Smp) && !private_array(v) {
                    self.err("FDG0013", v.sp, "on the GPU, a buffer or texture is used by the name of its parameter only");
                }
                self.copy(v, &g);
                let n = name.clone();
                self.scopes.last_mut().unwrap().insert(n, g);
            }
            SK::Assign(place, op, val) => {
                let tv = self.ex(val);
                if !matches!(place.k, EK::Var(..)) {
                    if let Some(r) = root(place) {
                        let t = self.look(r);
                        if self.params.contains(r) && ((self.gpu && !matches!(t, G::Buf(_))) || t.is_value()) {
                            let m = if t.is_value() { "a vector or matrix" } else { "read-only, also its parts, in GPU code" };
                            self.err("FDG0007", place.sp, format!("`{r}` is a parameter: {m}; copy it into a var"));
                        }
                    }
                }
                match self.place(place) {
                    Place::Plain(t) => {
                        if let Some(o) = *op {
                            if t.is_value() || tv.is_value() || t == U1 {
                                let (e, _) = self.bin(o, place.clone(), t.clone(), take(val), tv, val.sp);
                                *val = e;
                                *op = None;
                            }
                        } else {
                            if (t.is_value() || tv.is_value()) && t != tv && t != G::Other && tv != G::Other {
                                self.err("FDG0006", val.sp, format!("this is a {}, not a {}", tv.name(), t.name()));
                            }
                            // a vector is copied into the one there, which belongs to this place only
                            let into = match &place.k {
                                EK::Var(..) | EK::Field(..) => true,
                                EK::Index(a, _) => matches!(root(a).map(|r| self.look(r)), Some(G::Buf(_))) && matches!(a.k, EK::Var(..)),
                                _ => false,
                            };
                            if t.is_value() && t == tv && into {
                                let (pl, v) = (take(place), take(val));
                                let c = self.call(format!("shader_assign_{}", t.name()), s.sp, vec![pl, v]);
                                s.k = SK::Expr(c);
                                return;
                            }
                            self.copy(val, &t);
                        }
                    }
                    Place::Swz(bt, lanes) => {
                        let EK::Field(base, ..) = take(place).k else { unreachable!() };
                        let lt = bt.with(bt.kind().unwrap());
                        let lt = G::V(lt.kind().unwrap(), lanes.len() as u8);
                        let mut v = take(val);
                        if let Some(o) = *op {
                            let cur = self.call(format!("shader_swz_{}_{lanes}", bt.name()), base.sp, vec![(*base).clone()]);
                            v = self.bin(o, cur, lt.clone(), v, tv.clone(), s.sp).0;
                        } else if tv != lt && tv != G::Other {
                            self.err("FDG0006", v.sp, format!("this is a {}, not a {}", tv.name(), lt.name()));
                        }
                        let c = self.call(format!("shader_set_{}_{lanes}", bt.name()), s.sp, vec![*base, v]);
                        s.k = SK::Expr(c);
                    }
                    Place::At(bt) => {
                        let EK::Index(base, i) = take(place).k else { unreachable!() };
                        let it = match &bt {
                            G::M(n) => G::V(S::F, *n),
                            t => G::V(t.kind().unwrap(), 1),
                        };
                        let mut v = take(val);
                        if let Some(o) = *op {
                            let cur = self.call(format!("shader_at_{}", bt.name()), base.sp, vec![(*base).clone(), (*i).clone()]);
                            v = self.bin(o, cur, it.clone(), v, tv, s.sp).0;
                        }
                        let c = self.call(format!("shader_put_{}", bt.name()), s.sp, vec![*base, *i, v]);
                        s.k = SK::Expr(c);
                    }
                }
            }
            SK::Expr(e) => {
                self.ex(e);
            }
            SK::If(c, a, b) => {
                self.ex(c);
                self.block(a);
                self.block(b);
            }
            SK::While(c, b) => {
                self.ex(c);
                self.block(b);
            }
            SK::For(n, _, a, b, body, _) => {
                let (ta, tb) = (self.ex(a), self.ex(b));
                let t = if ta == U1 || tb == U1 { U1 } else if ta == I1 || tb == I1 { I1 } else { G::Other };
                self.scopes.push(HashMap::from([(n.clone(), t)]));
                self.block(body);
                self.scopes.pop();
            }
            SK::Each(n, _, it, body, _) => {
                let t = match self.ex(it) {
                    G::Buf(t) => *t,
                    _ => G::Other,
                };
                self.no_gpu(s.sp, "`for x in items`");
                self.scopes.push(HashMap::from([(n.clone(), t)]));
                self.block(body);
                self.scopes.pop();
            }
            SK::Return(Some(e)) => {
                let t = self.ex(e);
                let r = self.ret.clone();
                if (t.is_value() || r.is_value()) && t != r && t != G::Other && r != G::Other {
                    self.err("FDG0006", e.sp, format!("this is a {}, but the function returns {}", t.name(), r.name()));
                }
                self.copy(e, &t);
            }
            SK::Return(None) | SK::Break | SK::Continue => {}
            SK::Assert(e) => {
                self.no_gpu(s.sp, "`assert`");
                self.ex(e);
            }
            SK::Match(m) => {
                self.no_gpu(s.sp, "`match` and `if let`");
                self.matching(m);
            }
            SK::Conc(c) => {
                self.no_gpu(s.sp, "`parallel` and `lock`");
                match &mut **c {
                    Conc::For { name, a, b, body, .. } => {
                        self.ex(a);
                        self.ex(b);
                        self.scopes.push(HashMap::from([(name.clone(), G::Other)]));
                        self.block(body);
                        self.scopes.pop();
                    }
                    Conc::Block { lines, .. } => lines.iter_mut().for_each(|l| {
                        self.ex(&mut l.e);
                    }),
                    Conc::Lock { m, name, body, .. } => {
                        self.ex(m);
                        self.scopes.push(HashMap::from([(name.clone(), G::Other)]));
                        self.block(body);
                        self.scopes.pop();
                    }
                }
            }
        }
    }

    fn matching(&mut self, m: &mut Match) {
        self.ex(&mut m.on);
        for a in &mut m.arms {
            let mut sc = HashMap::new();
            for p in &a.pats {
                if let PK::Name(_, _, _, Some(ns)) = &p.k {
                    for (n, _) in ns {
                        sc.insert(n.clone(), G::Other);
                    }
                }
            }
            self.scopes.push(sc);
            self.block(&mut a.body);
            if let Some(v) = &mut a.value {
                self.ex(v);
            }
            self.scopes.pop();
        }
    }

    /// The left side of an assignment.
    fn place(&mut self, e: &mut Expr) -> Place {
        match &mut e.k {
            EK::Field(x, name, nsp, _) => {
                let t = self.ex(x);
                match &t {
                    G::V(_, n @ 2..) => match swizzle(name, *n) {
                        Some(l) if l.len() == 1 => {
                            *name = l;
                            Place::Plain(G::V(t.kind().unwrap(), 1))
                        }
                        Some(l) => {
                            if has_repeats(&l) {
                                self.err("FDG0007", *nsp, "a swizzle with a repeated lane cannot be assigned");
                            }
                            Place::Swz(t, l)
                        }
                        None => {
                            self.bad_lane(&t, name, *nsp);
                            Place::Plain(G::Other)
                        }
                    },
                    G::St(s) => Place::Plain(self.field_ty(s, name)),
                    _ => Place::Plain(G::Other),
                }
            }
            EK::Index(a, i) => {
                let t = self.ex(a);
                self.ex(i);
                match t {
                    G::Buf(t) => Place::Plain(*t),
                    t @ (G::V(_, 2..) | G::M(_)) if lit_index(i, t.lanes()).is_some() => {
                        let k = lit_index(i, t.lanes()).unwrap();
                        let EK::Index(a, _) = take(e).k else { unreachable!() };
                        let sp = e.sp;
                        *e = mk(EK::Field(a, LANES[k].into(), sp, 0), sp);
                        Place::Plain(item(&t))
                    }
                    t @ (G::V(_, 2..) | G::M(_)) => Place::At(t),
                    _ => Place::Plain(G::Other),
                }
            }
            _ => Place::Plain(self.ex(e)),
        }
    }

    fn field_ty(&self, s: &str, f: &str) -> G {
        self.structs.get(s).and_then(|fs| fs.iter().find(|x| x.0 == f)).map_or(G::Other, |x| x.1.clone())
    }
    fn bad_lane(&mut self, t: &G, name: &str, sp: Span) {
        let lanes = &"xyzw"[..t.lanes() as usize];
        self.err("FDG0005", sp, format!("a {} has no `{name}`; its lanes are {}, read together as in v.{}", t.name(), lanes.chars().map(String::from).collect::<Vec<_>>().join(", "), &lanes[..2]));
    }

    /// `a op b` for typed, lowered operands.
    fn bin(&mut self, op: Op, a: Expr, ta: G, b: Expr, tb: G, sp: Span) -> (Expr, G) {
        let lit = |e: &Expr| matches!(e.k, EK::Int(_));
        // an integer literal takes the integer kind of the other side
        let (ta, tb) = match (&ta, &tb) {
            (G::V(S::U, _), G::V(S::I, 1)) if lit(&b) => (ta.clone(), U1),
            (G::V(S::I, 1), G::V(S::U, _)) if lit(&a) => (U1, tb.clone()),
            _ => (ta, tb),
        };
        let vector = |t: &G| matches!(t, G::V(_, 2..) | G::M(_));
        if self.in_fun > 0 && !matches!(op, Op::And | Op::Or) && ((ta == G::Other && vector(&tb)) || (tb == G::Other && vector(&ta))) {
            let t = if vector(&ta) { &ta } else { &tb };
            self.err("FDG0006", sp, format!("an operator on a {} with a parameter of an inline function: its type is not known here; call a function with typed parameters, as in fn plus(v: {}) -> {}", t.name(), t.name(), t.name()));
            return (mk(EK::Known, sp), G::Other);
        }
        if ta == G::Other || tb == G::Other || matches!(op, Op::And | Op::Or) || (ta.is_scalar() && tb.is_scalar()) {
            let t = if op.is_cmp() || matches!(op, Op::And | Op::Or) {
                B1
            } else if ta == G::Other || tb == G::Other {
                G::Other
            } else if ta == U1 || tb == U1 {
                U1
            } else {
                ta.clone()
            };
            let e = mk(EK::Bin(op, Box::new(a), Box::new(b)), sp);
            if t == U1 && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Shl) {
                return (self.call("shader_u32".into(), sp, vec![e]), t);
            }
            return (e, t);
        }
        if op.is_cmp() {
            self.err("FDG0006", sp, format!("`{}` does not compare vectors; compare their lanes: a.x {} b.x", op_sym(op), op_sym(op)));
            return (mk(EK::Known, sp), G::Other);
        }
        let r = match vec_op(op, &ta, &tb) {
            Ok(r) => r,
            Err(m) => {
                let mut d = Diag::new("FDG0006", sp, m);
                // `v * 2` for `v * 2.0`
                for (e, t, o) in [(&a, &ta, &tb), (&b, &tb, &ta)] {
                    if let (EK::Int(v), true, Some(S::F)) = (&e.k, *t == I1, o.kind()) {
                        d = d.fix(e.sp.s, e.sp.e, format!("{v}.0"));
                    }
                }
                self.errs.push(d);
                return (mk(EK::Known, sp), G::Other);
            }
        };
        let Some(name) = op_name(op) else {
            self.err("FDG0006", sp, format!("`{}` does not work on {} and {}", op_sym(op), ta.name(), tb.name()));
            return (mk(EK::Known, sp), G::Other);
        };
        (self.call(format!("shader_{name}_{}_{}", ta.name(), tb.name()), sp, vec![a, b]), r)
    }

    /// Types and lowers `e`; gives its type.
    pub fn ex(&mut self, e: &mut Expr) -> G {
        let sp = e.sp;
        match &mut e.k {
            EK::Int(_) | EK::Huge(_) => I1,
            EK::Float(_) => F1,
            EK::Bool(_) => B1,
            EK::Str(_) => {
                self.no_gpu(sp, "a str");
                G::Other
            }
            EK::Var(n, _) => {
                let g = self.look(n);
                if self.gpu && g == G::Other {
                    if self.func_of(n).is_some() {
                        self.no_gpu(sp, "a function as a value");
                    }
                }
                g
            }
            EK::Bin(..) => {
                let EK::Bin(op, mut a, mut b) = take(e).k else { unreachable!() };
                let (ta, tb) = (self.ex(&mut a), self.ex(&mut b));
                let (x, t) = self.bin(op, *a, ta, *b, tb, sp);
                let paren = x.paren;
                *e = x;
                e.paren = paren;
                t
            }
            EK::Neg(a) => {
                let t = self.ex(a);
                if t.is_value() {
                    let x = take(a);
                    *e = self.call(format!("shader_neg_{}", t.name()), sp, vec![x]);
                }
                t
            }
            EK::Not(a) => {
                self.ex(a);
                B1
            }
            EK::Inv(a) | EK::Widen(a) => self.ex(a),
            EK::Call(..) => self.call_ex(e),
            EK::Index(a, i) => {
                let t = self.ex(a);
                self.ex(i);
                match t {
                    // outside GPU code an item of a [u32] is a long, as everywhere (SPEC.md), not a u32 that wraps
                    G::Buf(t) if *t == U1 && !self.gpu => G::Other,
                    G::Buf(t) => *t,
                    // v[1] is v.y, m[3] the field of the column
                    G::V(_, 2..) | G::M(_) if lit_index(i, t.lanes()).is_some() => {
                        let k = lit_index(i, t.lanes()).unwrap();
                        let EK::Index(a, _) = take(e).k else { unreachable!() };
                        *e = mk(EK::Field(a, LANES[k].into(), sp, 0), sp);
                        item(&t)
                    }
                    G::V(_, 2..) | G::M(_) => {
                        let EK::Index(a, i) = take(e).k else { unreachable!() };
                        *e = self.call(format!("shader_at_{}", t.name()), sp, vec![*a, *i]);
                        if let G::M(n) = t {
                            G::V(S::F, n)
                        } else {
                            G::V(t.kind().unwrap(), 1)
                        }
                    }
                    _ => {
                        self.no_gpu(sp, "this index");
                        G::Other
                    }
                }
            }
            EK::Field(x, name, nsp, _) => {
                let t = self.ex(x);
                match &t {
                    G::V(s, n @ 2..) => match swizzle(name, *n) {
                        Some(l) if l.len() == 1 => {
                            *name = l;
                            G::V(*s, 1)
                        }
                        Some(l) => {
                            let s = *s;
                            let EK::Field(x, ..) = take(e).k else { unreachable!() };
                            let k = l.len() as u8;
                            *e = self.call(format!("shader_swz_{}_{l}", t.name()), sp, vec![*x]);
                            G::V(s, k)
                        }
                        None => {
                            let (name, nsp) = (name.clone(), *nsp);
                            self.bad_lane(&t, &name, nsp);
                            *e = mk(EK::Known, sp);
                            G::Other
                        }
                    },
                    G::M(_) => {
                        let nsp = *nsp;
                        self.err("FDG0005", nsp, "a matrix has no fields; m[0] is its first column");
                        G::Other
                    }
                    G::St(s) => {
                        let s = s.clone();
                        // the same for a u32 field
                        Some(self.field_ty(&s, name)).filter(|t| *t != U1 || self.gpu).unwrap_or(G::Other)
                    }
                    _ => G::Other,
                }
            }
            EK::Array(v) => {
                self.no_gpu(sp, "an array");
                let mut first = G::Other;
                for (k, x) in v.iter_mut().enumerate() {
                    let t = self.ex(x);
                    self.copy(x, &t);
                    if k == 0 {
                        first = t;
                    }
                }
                G::Buf(Box::new(first))
            }
            EK::Struct(n, inits) => {
                let n = n.clone();
                let g = G::builtin(&n).unwrap_or_else(|| G::St(self.skey(&n).unwrap_or(n.clone())));
                for x in inits.iter_mut() {
                    let t = self.ex(&mut x.val);
                    self.copy(&mut x.val, &t);
                }
                if let G::V(_, k) = g {
                    // vec3 { x: 1.0, ... }: same as vec3(1.0, ...)
                    let mut args = vec![];
                    for lane in "xyzw".chars().take(k as usize) {
                        match inits.iter().position(|i| i.name == lane.to_string()) {
                            Some(i) => args.push(inits.remove(i).val),
                            None => {
                                self.err("FDG0005", sp, format!("write {}(...) with {k} lanes", g.name()));
                                return g;
                            }
                        }
                    }
                    let names: Vec<String> = (0..k).map(|_| G::V(g.kind().unwrap(), 1).name()).collect();
                    *e = self.call(format!("shader_new_{}_{}", g.name(), names.join("_")), sp, args);
                }
                g
            }
            EK::Map(v) => {
                self.no_gpu(sp, "a map");
                for (a, b) in v.iter_mut() {
                    self.ex(a);
                    self.ex(b);
                }
                G::Other
            }
            EK::Fun(ps, body) => {
                self.no_gpu(sp, "an inline function");
                let sc = ps.iter().map(|p| (p.0.clone(), G::Other)).collect();
                self.scopes.push(sc);
                self.in_fun += 1;
                self.ex(body);
                self.in_fun -= 1;
                self.scopes.pop();
                G::Other
            }
            EK::Match(m) => {
                self.no_gpu(sp, "`match`");
                self.matching(m);
                G::Other
            }
            EK::CallFn(f, args) => {
                self.no_gpu(sp, "a call of a function value");
                self.ex(f);
                for a in args.iter_mut() {
                    self.ex(a);
                }
                G::Other
            }
            EK::Fmt(v) => {
                // its texts are strings, which say that they cannot run on the GPU
                for x in v.iter_mut() {
                    self.ex(x);
                }
                G::Other
            }
            _ => G::Other,
        }
    }

    fn call_ex(&mut self, e: &mut Expr) -> G {
        let before = self.errs.len();
        let had = matches!(&e.k, EK::Call(_, _, a, _) if !a.is_empty());
        let g = self.call_inner(e);
        // after an error, the checker should not report the same call again
        if self.errs.len() > before && had && matches!(&e.k, EK::Call(_, _, a, _) if a.is_empty()) {
            *e = mk(EK::Known, e.sp);
        }
        g
    }

    fn call_inner(&mut self, e: &mut Expr) -> G {
        let sp = e.sp;
        let EK::Call(name, nsp, args, _) = &mut e.k else { unreachable!() };
        let (name, nsp) = (name.clone(), *nsp);
        let mut ts: Vec<G> = args.iter_mut().map(|a| self.ex(a)).collect();
        if let Some((r, ext)) = self.func_of(&name) {
            if ext {
                self.no_gpu(nsp, "a C function");
            }
            return r;
        }
        let lit = |e: &Expr| matches!(e.k, EK::Int(_));
        let args = std::mem::take(args);
        let mut rewrite = |l: &mut Self, helper: String, args: Vec<Expr>| {
            *e = l.call(helper, sp, args);
        };
        if let Some(g) = G::builtin(&name).filter(|g| !g.is_scalar() || name == "u32") {
            match &g {
                G::Tex | G::Cube | G::Img | G::Smp => {
                    self.no_gpu(nsp, "making a texture or sampler");
                    let want: &[G] = match g {
                        G::Tex | G::Cube => &[I1, I1, G::Buf(Box::new(F1))],
                        G::Img => &[I1, I1],
                        _ => &[B1],
                    };
                    let mut args = args;
                    // sampler(linear) is sampler(linear, false): clamp to the edge
                    if g == G::Smp && args.len() == 1 {
                        args.push(mk(EK::Bool(false), sp));
                    }
                    if args.len() != want.len() + (g == G::Smp) as usize {
                        self.err("FDG0006", sp, match g {
                            G::Tex => "texture2d(width, height, rgba) takes the size and 4 floats per pixel, row by row",
                            G::Cube => "texturecube(size, levels, rgba) takes the size of a face, the number of mip levels, and 4 floats per pixel: for each level the faces +x, -x, +y, -y, +z, -z, row by row",
                            G::Img => "image2d(width, height) takes the size",
                            _ => "sampler(linear) takes a bool: true for linear filtering, false for the nearest pixel; sampler(linear, true) repeats the texture",
                        });
                        return g;
                    }
                    rewrite(self, format!("shader_mk_{}", g.name()), args);
                    return g;
                }
                G::V(S::U, 1) => {
                    if args.len() != 1 || !matches!(ts[0], G::V(_, 1)) {
                        self.err("FDG0006", sp, "u32(x) takes one number");
                        return U1;
                    }
                    let t = if lit(&args[0]) { I1 } else { ts[0].clone() };
                    rewrite(self, format!("shader_cvt_u32_{}", t.name()), args);
                    return U1;
                }
                G::V(s, n) => {
                    let total: u32 = ts.iter().map(|t| t.lanes() as u32).sum();
                    let ok = ts.iter().all(|t| matches!(t, G::V(..))) && (total == *n as u32 || (ts.len() == 1 && (ts[0].is_scalar() || ts[0].lanes() == *n)));
                    if !ok {
                        let m = if ts.iter().any(|t| *t == G::Other) { "arguments of a vector are numbers and vectors".to_string() } else { format!("{name} needs {n} numbers in all, or one for every lane; these give {total}") };
                        self.err("FDG0006", sp, m);
                        return g;
                    }
                    for (t, a) in ts.iter_mut().zip(&args) {
                        if lit(a) && *s == S::U {
                            *t = U1;
                        }
                    }
                    let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    rewrite(self, format!("shader_new_{name}_{}", names.join("_")), args);
                    return g;
                }
                G::M(n) => {
                    let n = *n;
                    let cols = ts.len() == n as usize && ts.iter().all(|t| *t == G::V(S::F, n));
                    let diag = ts.len() == 1 && ts[0] == F1;
                    let all = ts.len() == (n * n) as usize && ts.iter().all(|t| *t == F1);
                    if !(cols || diag || all) {
                        self.err("FDG0006", sp, format!("{name} takes {n} columns of vec{n}, {} floats column by column, or one float for the diagonal", n * n));
                        return g;
                    }
                    let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    rewrite(self, format!("shader_new_{name}_{}", names.join("_")), args);
                    return g;
                }
                _ => {}
            }
        }
        if let Some(&(_, short, n)) = INTR.iter().find(|f| f.0 == name) {
            if args.len() != n {
                self.err("FDG0006", sp, format!("{name} takes {n} argument{}", if n == 1 { "" } else { "s" }));
                return G::Other;
            }
            let Some(r) = self.intr_ty(&name, &mut ts, &args, sp) else { return G::Other };
            let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
            let helper = if names.is_empty() { format!("shader_x_{short}") } else { format!("shader_x_{short}_{}", names.join("_")) };
            rewrite(self, helper, args);
            return r;
        }
        if let Some(&(_, n, k)) = FUNCS.iter().find(|f| f.0 == name) {
            if ts.is_empty() || ts.iter().any(|t| !matches!(t, G::V(..) | G::M(_))) {
                // not shader types, as max(array): Fledge's built-in, or the checker reports it
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
                return if ts.iter().all(|t| t.is_scalar()) && !ts.is_empty() { ts[0].clone() } else { G::Other };
            }
            if args.len() != n {
                self.err("FDG0006", sp, format!("{name} takes {n} argument{}", if n == 1 { "" } else { "s" }));
                return G::Other;
            }
            if ts.iter().any(|t| *t == G::Other) {
                // not a shader type: leave it to the checker
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
                return G::Other;
            }
            let r = match self.func_ty(&name, k, &mut ts, &args, sp) {
                Some(r) => r,
                None => return G::Other,
            };
            // Fledge's own built-ins do these
            let plain = ts.iter().all(|t| t.is_scalar()) && matches!(name.as_str(), "abs" | "min" | "max" | "sqrt" | "floor");
            if plain {
                if let EK::Call(_, _, a, _) = &mut e.k {
                    *a = args;
                }
                return r;
            }
            let names: Vec<String> = ts.iter().map(|t| t.name()).collect();
            rewrite(self, format!("shader_fn_{name}_{}", names.join("_")), args);
            return r;
        }
        // sample(t, s, uv, ivec2(dx, dy)): a constant offset in texels, as MSL and WGSL take it
        if name == "sample" && args.len() == 4 && ts.first() == Some(&G::Tex) {
            if ts[1..3] != [G::Smp, G::V(S::F, 2)] || ts[3] != G::V(S::I, 2) || const_offset(&args[3]).is_none() {
                self.err("FDG0006", sp, "sample(texture2d, sampler, vec2, offset): the offset is ivec2(dx, dy) of integer literals from -8 to 7");
                return G::Other;
            }
            rewrite(self, "shader_tex_sampleoff_texture2d".into(), args);
            return G::V(S::F, 4);
        }
        if let Some(&(_, n)) = TEX.iter().find(|f| f.0 == name) {
            let want: Vec<G> = match name.as_str() {
                "sample" if ts.first() == Some(&G::Cube) => vec![G::Cube, G::Smp, G::V(S::F, 3)],
                "sample" => vec![G::Tex, G::Smp, G::V(S::F, 2)],
                "load" => vec![if ts.first() == Some(&G::Img) { G::Img } else { G::Tex }, G::V(S::I, 2)],
                "store" => vec![G::Img, G::V(S::I, 2), G::V(S::F, 4)],
                _ => vec![if ts.first() == Some(&G::Img) { G::Img } else { G::Tex }],
            };
            if args.len() != n || ts != want {
                let got: Vec<String> = ts.iter().map(|t| t.name()).collect();
                let w: Vec<String> = want.iter().map(|t| t.name()).collect();
                self.err("FDG0006", sp, format!("{name} takes ({}), not ({})", w.join(", "), got.join(", ")));
                return G::Other;
            }
            if self.gpu && name == "load" && ts[0] == G::Img {
                self.err("FDG0013", sp, "on the GPU an image2d is only written with store; read a texture2d");
            }
            let helper = format!("shader_tex_{name}_{}", ts[0].name());
            rewrite(self, helper, args);
            return match name.as_str() {
                "store" => G::Void,
                "size" => G::V(S::I, 2),
                _ => G::V(S::F, 4),
            };
        }
        // in GPU code, array(N, v) with a literal N is an array of the invocation: a local of N items
        if self.gpu && name == "array" && args.len() == 2 && matches!(args[0].k, EK::Int(n) if (1..=4096).contains(&n)) && matches!(ts[1], G::V(S::F | S::I | S::U, _)) {
            let t = ts[1].clone();
            if t.is_value() {
                rewrite(self, format!("shader_fill_{}", t.name()), args);
            } else if let EK::Call(_, _, a, _) = &mut e.k {
                *a = args;
            }
            return G::Buf(Box::new(t));
        }
        // copies of a vector for each item
        if name == "array" && args.len() == 2 && ts[1].is_value() {
            let t = ts[1].clone();
            rewrite(self, format!("shader_fill_{}", t.name()), args);
            self.no_gpu(nsp, "`array`");
            return G::Buf(Box::new(t));
        }
        let mut args = args;
        if name == "push" && args.len() == 2 {
            let t = ts[1].clone();
            self.copy(&mut args[1], &t);
        }
        // Fledge's own built-ins
        if self.gpu && !GPU_BUILTINS.contains(&name.as_str()) {
            let m = match name.as_str() {
                "?" | "??" => "`?` and `??`".to_string(),
                "print" => "`print`".into(),
                "len" => "`len` of a buffer; pass its size in a uniform".into(),
                n if crate::ast::BUILTINS.iter().any(|b| b.0 == n) => format!("`{n}`"),
                n => format!("`{n}`, which is not a function of this file,"),
            };
            self.no_gpu(nsp, &m);
        }
        if let EK::Call(_, _, a, _) = &mut e.k {
            *a = args;
        }
        match name.as_str() {
            "int" | "len" => I1,
            "float" | "f32" | "sqrt" | "floor" => F1,
            "abs" | "min" | "max" => ts.first().cloned().unwrap_or(G::Other),
            _ => G::Other,
        }
    }

    /// Checks the arguments of a function of the GPU (INTR) and gives its type. Integer literals become the
    /// type the function needs.
    fn intr_ty(&mut self, name: &str, ts: &mut [G], args: &[Expr], sp: Span) -> Option<G> {
        let lit = |i: usize| matches!(args[i].k, EK::Int(_));
        let fail = |l: &mut Self, m: String| {
            l.err("FDG0006", sp, m);
            None
        };
        let int_like = |t: &G| matches!(t, G::V(S::I | S::U, _));
        match name {
            "barrier" | "storage_barrier" => Some(G::Void),
            "subgroup_shuffle" | "subgroup_broadcast" => {
                if !matches!(ts[0], G::V(S::F | S::I | S::U, _)) || !matches!(ts[1], G::V(S::I | S::U, 1)) {
                    return fail(self, format!("{name}(value, lane): a number or vector, and the lane as an int or u32"));
                }
                if lit(1) {
                    ts[1] = U1;
                }
                Some(ts[0].clone())
            }
            n if n.starts_with("subgroup_") => {
                if !matches!(ts[0], G::V(S::F | S::I | S::U, _)) {
                    return fail(self, format!("{name} takes a number or a vector of numbers"));
                }
                Some(ts[0].clone())
            }
            "bitcast_float" | "bitcast_u32" | "bitcast_int" => {
                let to = match name {
                    "bitcast_float" => S::F,
                    "bitcast_u32" => S::U,
                    _ => S::I,
                };
                if lit(0) || !matches!(ts[0], G::V(S::F | S::I | S::U, _)) {
                    return fail(self, format!("{name} takes a variable or expression of 32 bits: a float, int or u32, or a vector of them"));
                }
                Some(ts[0].with(to))
            }
            "count_ones" | "count_leading_zeros" | "count_trailing_zeros" | "reverse_bits" => {
                if !int_like(&ts[0]) || lit(0) {
                    return fail(self, format!("{name} takes an int or u32 that is not a literal, or a vector of them"));
                }
                Some(ts[0].clone())
            }
            "gather" => {
                let c = match args[3].k {
                    EK::Int(c) if (0..4).contains(&c) => c,
                    _ => -1,
                };
                if ts[..3] != [G::Tex, G::Smp, G::V(S::F, 2)] || c < 0 {
                    return fail(self, "gather(t, s, uv, c) takes a texture2d, a sampler, a vec2 and the lane 0 to 3 as a literal; it gives that lane of the 4 pixels a linear sample would mix".into());
                }
                Some(G::V(S::F, 4))
            }
            _ => {
                let want = match ts[0] {
                    G::Cube => [G::Cube, G::Smp, G::V(S::F, 3), F1],
                    _ => [G::Tex, G::Smp, G::V(S::F, 2), F1],
                };
                if let EK::Int(v) = args[3].k {
                    let d = Diag::new("FDG0006", args[3].sp, format!("the level is a float: write {v}.0")).fix(args[3].sp.s, args[3].sp.e, format!("{v}.0"));
                    self.errs.push(d);
                    return None;
                }
                if ts[..] != want[..] {
                    return fail(self, "sample_level(t, s, uv, level) takes a texture2d, a sampler, a vec2 and a float, or a texturecube, a sampler, a vec3 direction and a float".into());
                }
                Some(G::V(S::F, 4))
            }
        }
    }

    /// Checks the arguments of a built-in function of kind `k` and gives its type. May change the types of
    /// integer literals to u32 or report them as floats.
    fn func_ty(&mut self, name: &str, k: Fk, ts: &mut [G], args: &[Expr], sp: Span) -> Option<G> {
        let wide = ts.iter().max_by_key(|t| t.lanes()).cloned().unwrap();
        let kind = ts.iter().zip(args).find(|(_, a)| !matches!(a.k, EK::Int(_))).and_then(|(t, _)| t.kind()).unwrap_or(S::I);
        let fail = |l: &mut Self, m: String| {
            l.err("FDG0006", sp, m);
            None
        };
        match k {
            Fk::Float | Fk::Num => {
                for (t, a) in ts.iter_mut().zip(args) {
                    if !matches!(t, G::V(..)) || (t.lanes() != 1 && t.lanes() != wide.lanes()) {
                        return fail(self, format!("{name} takes numbers or vectors of one size"));
                    }
                    if let EK::Int(v) = a.k {
                        if kind == S::F || k == Fk::Float {
                            let d = Diag::new("FDG0006", a.sp, format!("{name} takes floats: write {v}.0")).fix(a.sp.s, a.sp.e, format!("{v}.0"));
                            self.errs.push(d);
                            return None;
                        }
                        if kind == S::U {
                            *t = U1;
                        }
                    }
                }
                let s = ts[0].kind().unwrap();
                if ts.iter().any(|t| t.kind() != Some(s)) || s == S::B || (k == Fk::Float && s != S::F) || (name == "abs" && s == S::U) {
                    let all: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    return fail(self, format!("{name} does not take ({})", all.join(", ")));
                }
                if name == "step" && ts[1].lanes() < ts[0].lanes() {
                    return fail(self, "step(edge, x): the edge may be one float for a vector x, not the other way round".into());
                }
                Some(G::V(s, wide.lanes()))
            }
            Fk::Reduce | Fk::Geo => {
                let v = ts[0].clone();
                let ok = match name {
                    "length" | "normalize" => matches!(v, G::V(S::F, _)),
                    "cross" => v == G::V(S::F, 3) && ts[1] == v,
                    "refract" => v.is_vec() && v.kind() == Some(S::F) && ts[1] == v && ts[2] == F1,
                    _ => v.kind() == Some(S::F) && ts.iter().all(|t| *t == v),
                };
                if !ok {
                    let all: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    return fail(self, format!("{name} does not take ({})", all.join(", ")));
                }
                Some(if k == Fk::Reduce { F1 } else { v })
            }
            Fk::Mat => match &ts[0] {
                G::M(_) if name == "transpose" => Some(ts[0].clone()),
                G::M(_) => Some(F1),
                t => fail(self, format!("{name} takes a matrix, not a {}", t.name())),
            },
            Fk::Select => {
                let c = ts[2].clone();
                if ts[0] != ts[1] || !matches!(ts[0], G::V(..)) || c.kind() != Some(S::B) || (c.lanes() != 1 && c.lanes() != ts[0].lanes()) {
                    return fail(self, "select(if_false, if_true, condition): two values of one type, and a bool or a bvec of their size".into());
                }
                Some(ts[0].clone())
            }
        }
    }
}

const LANES: [&str; 4] = ["x", "y", "z", "w"];
/// The index `i` if it is a literal below `n`.
fn lit_index(i: &Expr, n: u8) -> Option<usize> {
    match i.k {
        EK::Int(k) if (0..n as i128).contains(&k) => Some(k as usize),
        _ => None,
    }
}
/// The offset of `sample`, after lowering: ivec2(dx, dy) of integer literals from -8 to 7.
fn const_offset(e: &Expr) -> Option<(i128, i128)> {
    let lit = |e: &Expr| match &e.k {
        EK::Int(k) => Some(*k),
        EK::Neg(x) => match x.k {
            EK::Int(k) => Some(-k),
            _ => None,
        },
        _ => None,
    };
    let EK::Call(n, _, a, _) = &e.k else { return None };
    let (x, y) = match a.len() {
        2 if n == "shader_new_ivec2_int_int" => (lit(&a[0])?, lit(&a[1])?),
        1 if n == "shader_new_ivec2_int" => (lit(&a[0])?, lit(&a[0])?),
        _ => return None,
    };
    ((-8..=7).contains(&x) && (-8..=7).contains(&y)).then_some((x, y))
}

/// The type of an item of a vector, or of a column of a matrix.
fn item(t: &G) -> G {
    match t {
        G::M(n) => G::V(S::F, *n),
        t => G::V(t.kind().unwrap(), 1),
    }
}

/// `array(N, v)` with a literal N, after lowering: an array of one invocation in GPU code.
pub fn private_array(v: &Expr) -> bool {
    match &v.k {
        EK::Call(n, _, a, _) if n == "array" || n.starts_with("shader_fill_") => a.len() == 2 && matches!(a[0].k, EK::Int(_)),
        _ => false,
    }
}

fn has_repeats(l: &str) -> bool {
    let b = l.as_bytes();
    (0..b.len()).any(|i| b[i + 1..].contains(&b[i]))
}
