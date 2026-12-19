//! Where automatic mip levels and derivatives may stand. A GPU takes them from the 4 pixels of a 2 x 2 block, so
//! `sample`, `sample_bias`, `dpdx` and the others need every pixel of the block to get there: not inside an `if`
//! that only some of them take. WGSL refuses such code (its uniformity analysis); in the other languages the
//! result is undefined. This pass follows the rules of WGSL on the source, so the error has a place and a way out.
//!
//! A value is varying when neighbouring pixels may have different ones: inputs, samples, derivatives, images and
//! written buffers, and all that is computed from them or assigned in code that only some pixels run.
use super::*;
use crate::diag::{Diag, Span};
use lower::walk_expr;
use std::collections::{HashMap, HashSet};

/// The built-ins that need the neighbouring pixels.
fn needs_block(n: &str) -> bool {
    matches!(n, "sample" | "sample_bias" | "fwidth" | "fwidth_fine" | "fwidth_coarse") || n.starts_with("dpdx") || n.starts_with("dpdy")
}

type Env = HashMap<String, bool>;

pub struct Pass<'a> {
    p: &'a Prog,
    idx: lower::Index<'a>,
    /// the file that a file calls by a name
    uses: &'a dyn Fn(usize, &str) -> Option<usize>,
    file_of: &'a dyn Fn(usize) -> usize,
    errs: Vec<Diag>,
    said: HashSet<usize>,
    /// what is known of a call: function, varying arguments, whether only some pixels make it
    memo: HashMap<(usize, Vec<bool>, bool), (bool, Option<String>)>,
    file: usize,
    /// only some pixels call the current function
    some: bool,
    /// a built-in that needs the block, in a function that only some pixels call
    inner: Option<String>,
    ret: bool,
}

/// What happened in a block: some pixels left the function, or the loop.
#[derive(Clone, Copy, Default)]
struct Left {
    func: bool,
    lp: bool,
}

pub fn check<'a>(p: &'a Prog, entries: &[emit::Entry], file_of: &'a dyn Fn(usize) -> usize, uses: &'a dyn Fn(usize, &str) -> Option<usize>) -> Vec<Diag> {
    let mut c = Pass { p, idx: lower::index(p, file_of), uses, file_of, errs: vec![], said: HashSet::new(), memo: HashMap::new(), file: 0, some: false, inner: None, ret: false };
    let frag = c.reach(entries, true);
    let other = c.reach(entries, false);
    for &f in &other {
        let file = file_of(p.funcs[f].sp.s);
        let mut bad = vec![];
        for s in &p.funcs[f].body {
            lower::walk_stmt(s, &mut |e| {
                if let EK::Call(n, sp, ..) = &e.k {
                    if needs_block(n) && !c.idx.contains_key(&(file, n.as_str())) && (n != "sample" || frag.contains(&f)) {
                        bad.push((n.clone(), *sp));
                    }
                }
            }, &mut |_| {});
        }
        for (n, sp) in bad {
            let m = if n == "sample" {
                format!("`{}` runs in a fragment shader, where `sample` takes the mip level from the neighbouring pixels, and in another stage, which has no such pixels; give the level: sample_level(t, s, uv, 0.0)", p.funcs[f].name)
            } else {
                format!("{n} works in a fragment shader only: the GPU takes it from the pixels next to this one")
            };
            c.errs.push(Diag::new("FDG0013", sp, m));
        }
    }
    for e in entries.iter().filter(|e| e.stage == emit::Stage::Fragment) {
        let f = &p.funcs[e.func];
        let mut written = HashSet::new();
        for s in &f.body {
            roots(s, &mut written);
        }
        let args: Vec<bool> = e
            .params
            .iter()
            .map(|x| match &x.kind {
                emit::PKind::Uniform | emit::PKind::UniformArr(_) | emit::PKind::Texture | emit::PKind::Table(_) | emit::PKind::Sampler | emit::PKind::Accel => false,
                emit::PKind::Storage => written.contains(&x.name),
                _ => true,
            })
            .collect();
        c.func(e.func, args, false);
    }
    c.errs
}

/// Names that `s` assigns to, or changes with an atomic.
fn roots(s: &Stmt, out: &mut HashSet<String>) {
    fn root(mut e: &Expr, out: &mut HashSet<String>) {
        while let EK::Index(a, _) | EK::Field(a, ..) = &e.k {
            e = a;
        }
        if let EK::Var(n, _) = &e.k {
            out.insert(n.clone());
        }
    }
    lower::walk_stmt(s, &mut |e| {
        if let EK::Call(n, _, a, _) = &e.k {
            if let (true, Some(x)) = (n.starts_with("atomic_"), a.first()) {
                root(x, out);
            }
        }
    }, &mut |_| {});
    match &s.k {
        SK::If(_, a, b) => a.iter().chain(b).for_each(|s| roots(s, out)),
        SK::While(_, b) | SK::For(_, _, _, _, b, _) | SK::Each(_, _, _, b, _) => b.iter().for_each(|s| roots(s, out)),
        SK::Assign(a, ..) => root(a, out),
        _ => {}
    }
}

impl Pass<'_> {
    /// The functions that fragment shaders (or, with `frag` false, the other stages) run.
    fn reach(&self, entries: &[emit::Entry], frag: bool) -> HashSet<usize> {
        let mut out = HashSet::new();
        let mut todo: Vec<usize> = entries.iter().filter(|e| (e.stage == emit::Stage::Fragment) == frag).map(|e| e.func).collect();
        while let Some(i) = todo.pop() {
            if !out.insert(i) {
                continue;
            }
            let file = (self.file_of)(self.p.funcs[i].sp.s);
            for s in &self.p.funcs[i].body {
                lower::walk_stmt(s, &mut |e| {
                    if let EK::Call(n, ..) = &e.k {
                        todo.extend(lower::find(&self.idx, self.uses, file, n));
                    }
                }, &mut |_| {});
            }
        }
        out
    }

    /// Runs function `i`: whether its result varies, and a built-in inside that needs the block, if only `some`
    /// pixels call it.
    fn func(&mut self, i: usize, args: Vec<bool>, some: bool) -> (bool, Option<String>) {
        let key = (i, args.clone(), some);
        if let Some(r) = self.memo.get(&key) {
            return r.clone();
        }
        // a call of itself is another error
        self.memo.insert(key.clone(), (true, None));
        let f = &self.p.funcs[i];
        let old = (self.file, self.some, self.inner.take(), self.ret);
        (self.file, self.some, self.ret) = ((self.file_of)(f.sp.s), some, false);
        let mut env: Env = f.params.iter().zip(args).map(|(p, v)| (p.0.clone(), v)).collect();
        self.block(&f.body, &mut env, some);
        let r = (self.ret, self.inner.take());
        (self.file, self.some, self.inner, self.ret) = old;
        self.memo.insert(key, r.clone());
        r
    }

    /// `what` stands at `sp`, where only some pixels of a block get.
    fn bad(&mut self, sp: Span, what: &str, helper: Option<&str>) {
        if self.some {
            self.inner.get_or_insert_with(|| what.to_string());
            return;
        }
        if !self.said.insert(sp.s) {
            return;
        }
        let who = helper.map_or(format!("`{what}`"), |h| format!("`{h}` uses `{what}`, which"));
        let m = if what == "sample" {
            format!("{who} takes the mip level from the neighbouring pixels, but only some pixels get here (an `if`, a loop or an early return above depends on the pixel); sample before that, or give the level, sample_level(t, s, uv, 0.0), or gradients taken before it, sample_grad(t, s, uv, dx, dy) with dx = dpdx(uv), dy = dpdy(uv)")
        } else {
            format!("{who} compares neighbouring pixels, but only some pixels get here (an `if`, a loop or an early return above depends on the pixel); compute it before that into a `let`")
        };
        self.errs.push(Diag::new("FDG0013", sp, m));
    }

    /// Whether the value of `e` varies; `some`: only some pixels compute it.
    fn ex(&mut self, e: &Expr, env: &Env, some: bool) -> bool {
        match &e.k {
            EK::Var(n, _) => env.get(n).copied().unwrap_or(false),
            EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Field(x, ..) | EK::Generic(_, x) => self.ex(x, env, some),
            EK::Bin(op, a, b) => {
                let x = self.ex(a, env, some);
                // the right side of && and || runs only where the left one lets it
                let y = self.ex(b, env, some || (x && matches!(op, Op::And | Op::Or)));
                x | y
            }
            EK::Index(a, b) => self.ex(a, env, some) | self.ex(b, env, some),
            EK::Array(v) => v.iter().fold(false, |t, x| self.ex(x, env, some) | t),
            EK::Struct(_, v) => v.iter().fold(false, |t, x| self.ex(&x.val, env, some) | t),
            EK::Call(n, sp, v, _) => {
                let args: Vec<bool> = v.iter().map(|x| self.ex(x, env, some)).collect();
                if let Some(j) = lower::find(&self.idx, self.uses, self.file, n) {
                    let (r, inner) = self.func(j, args, some);
                    if let Some(what) = inner {
                        self.bad(*sp, &what, Some(n));
                    }
                    return r;
                }
                if needs_block(n) {
                    if some {
                        self.bad(*sp, n, None);
                    }
                    return true;
                }
                // an image may hold what other pixels wrote; queries, subgroups and atomics differ
                n.starts_with("ray_") || n.starts_with("subgroup_") || n.starts_with("atomic_") || args.contains(&true)
            }
            _ => {
                let mut t = false;
                walk_expr(e, &mut |x| {
                    if let EK::Var(n, _) = &x.k {
                        t |= env.get(n).copied().unwrap_or(false);
                    }
                });
                t
            }
        }
    }

    fn block(&mut self, b: &[Stmt], env: &mut Env, some: bool) -> Left {
        let mut left = Left::default();
        for s in b {
            let l = self.stmt(s, env, some | left.func | left.lp);
            left.func |= l.func;
            left.lp |= l.lp;
        }
        left
    }

    fn stmt(&mut self, s: &Stmt, env: &mut Env, some: bool) -> Left {
        let mut left = Left::default();
        match &s.k {
            SK::Let(n, _, _, _, _, v, _) => {
                let t = self.ex(v, env, some) | some;
                env.insert(n.clone(), t);
            }
            SK::Assign(a, op, v) => {
                let mut t = self.ex(v, env, some) | some;
                if op.is_some() || !matches!(a.k, EK::Var(..)) {
                    t |= self.ex(a, env, some);
                }
                let mut r = a;
                while let EK::Index(x, _) | EK::Field(x, ..) = &r.k {
                    r = x;
                }
                if let EK::Var(n, _) = &r.k {
                    env.insert(n.clone(), t);
                }
            }
            SK::Expr(e) | SK::Assert(e) => {
                self.ex(e, env, some);
            }
            SK::Return(e) => {
                let t = e.as_ref().is_some_and(|e| self.ex(e, env, some));
                self.ret |= t | some;
                left.func = some;
            }
            SK::Break | SK::Continue => left.lp = some,
            SK::If(c, a, b) => {
                let t = self.ex(c, env, some) | some;
                let mut other = env.clone();
                let x = self.block(a, env, t);
                let y = self.block(b, &mut other, t);
                join(env, &other);
                left = Left { func: x.func | y.func, lp: x.lp | y.lp };
            }
            SK::While(..) | SK::For(..) | SK::Each(..) => {
                let body = match &s.k {
                    SK::While(_, b) | SK::For(_, _, _, _, b, _) | SK::Each(_, _, _, b, _) => b,
                    _ => unreachable!(),
                };
                let range = match &s.k {
                    SK::For(n, _, a, b, ..) => {
                        let t = self.ex(a, env, some) | self.ex(b, env, some);
                        Some((n, t))
                    }
                    SK::Each(n, _, c, ..) => {
                        let t = self.ex(c, env, some);
                        Some((n, t))
                    }
                    _ => None,
                };
                // until nothing more varies; what varies only grows
                let mut out = Left::default();
                loop {
                    let before = env.clone();
                    let some = some | out.func | out.lp;
                    let t = match (&s.k, &range) {
                        (SK::While(c, _), _) => self.ex(c, env, some),
                        (_, Some((n, t))) => {
                            env.insert(n.to_string(), *t | some);
                            *t
                        }
                        _ => false,
                    };
                    let l = self.block(body, env, some | t);
                    join(env, &before);
                    let more = (l.func && !out.func) || (l.lp && !out.lp);
                    out = Left { func: out.func | l.func, lp: out.lp | l.lp };
                    if !more && *env == before {
                        break;
                    }
                }
                // after the loop all pixels meet again, except those that returned
                left.func = out.func;
            }
            // not in GPU code
            SK::Match(_) | SK::Conc(_) => {}
        }
        left
    }
}

fn join(a: &mut Env, b: &Env) {
    for (k, v) in b {
        *a.entry(k.clone()).or_insert(false) |= v;
    }
}
