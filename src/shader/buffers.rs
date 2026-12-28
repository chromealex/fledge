//! Bind array parameters of GPU helpers to resources of one entry point.
//! WGSL cannot pass a runtime-sized array by value. Emit one helper per
//! distinct set of bindings, even when a helper forwards its parameters.
use super::emit::{Entry, PKind};
use super::*;
use crate::diag::Diag;
use std::collections::{HashMap, HashSet};

/// Function index and the entry parameter for each of its array parameters.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Instance(pub usize, pub Vec<usize>);

impl Instance {
    pub fn bindings(&self, p: &Prog) -> HashMap<String, usize> {
        p.funcs[self.0].params.iter().filter(|x| matches!(x.2, TyEx::Arr(_)))
            .zip(&self.1).map(|(x, &i)| (x.0.clone(), i)).collect()
    }
}

pub fn call(p: &Prog, callee: usize, args: &[Expr], bindings: &HashMap<String, usize>) -> Result<Instance, Diag> {
    let mut ids = vec![];
    for (param, arg) in p.funcs[callee].params.iter().zip(args) {
        if matches!(param.2, TyEx::Arr(_)) {
            let at = match &arg.k { EK::Var(n, _) => bindings.get(n), _ => None };
            let Some(&i) = at else {
                return Err(Diag::new("FDG0013", arg.sp, "a GPU helper takes a buffer by its parameter name; for a local array, pass an item instead"));
            };
            ids.push(i);
        }
    }
    Ok(Instance(callee, ids))
}

#[derive(Default)]
pub struct Plan {
    pub helpers: Vec<Instance>,
    pub written: HashSet<String>,
    pub atomic: HashSet<String>,
    pub entry: HashMap<String, usize>,
}

/// Also used before lowering for the access check and fragment uniformity.
pub fn plan(p: &Prog, en: &Entry, resolve: &dyn Fn(usize, &str, &Callee) -> Option<usize>) -> Result<Plan, Diag> {
    let mut plan = Plan::default();
    let mut seen = HashSet::new();
    let mut todo = vec![];
    let ids = p.funcs[en.func].params.iter().enumerate().filter(|(_, x)| matches!(x.2, TyEx::Arr(_))).map(|(i, _)| i).collect();
    let entry = Instance(en.func, ids);
    plan.entry = entry.bindings(p);
    todo.push((entry, false));
    while let Some((inst, done)) = todo.pop() {
        let i = inst.0;
        if done {
            if i != en.func && !inst.1.is_empty() {
                plan.helpers.push(inst);
            }
            continue;
        }
        if !seen.insert(inst.clone()) {
            continue;
        }
        let f = &p.funcs[i];
        let bindings = inst.bindings(p);
        todo.push((inst, true));
        let mut written = HashSet::new();
        let mut atomic = HashSet::new();
        let mut err = None;
        for s in &f.body {
            mark_written(s, &mut written);
            lower::walk_stmt(s, &mut |e| {
                let EK::Call(n, _, args, c) = &e.k else { return };
                if err.is_some() {
                    return;
                }
                if let Some(j) = resolve(i, n, c) {
                    match call(p, j, args, &bindings) {
                        Ok(next) => {
                            for &k in &next.1 {
                                if !matches!(en.params[k].kind, PKind::Storage | PKind::Workgroup(_) | PKind::UniformArr(_)) {
                                    err = Some(Diag::new("FDG0013", e.sp, "a GPU helper takes only storage, uniform or workgroup buffers"));
                                    return;
                                }
                            }
                            todo.push((next, false));
                        }
                        Err(d) => err = Some(d),
                    }
                } else if n.starts_with("shader_draw_") || lower::DRAWS.iter().any(|d| d.0 == n) {
                    // a command keeps the address of the buffer: what Metal calls device memory
                    let at = args.get(2).and_then(lower::root).and_then(|v| bindings.get(v));
                    if at.is_some_and(|&k| en.params[k].kind != PKind::Storage) {
                        err = Some(Diag::new("FDG0013", args[2].sp, "a draw command takes a storage buffer, not a uniform or workgroup array"));
                    }
                } else if n.starts_with("shader_x_at") || lower::ATOMICS.iter().any(|a| a.0 == n) {
                    if let Some(v) = args.first().and_then(lower::root) {
                        atomic.insert(v.to_string());
                    }
                }
            }, &mut |_| {});
        }
        if let Some(d) = err {
            return Err(d);
        }
        for (x, _, _) in &f.params {
            let Some(&k) = bindings.get(x) else { continue };
            let param = &en.params[k];
            if atomic.contains(x) {
                plan.atomic.insert(param.name.clone());
            }
            if written.contains(x) || atomic.contains(x) {
                if i != en.func && matches!(param.kind, PKind::UniformArr(_)) {
                    return Err(Diag::new("FDG0007", f.sp, format!("{} writes to the @uniform(n) array `{}` through `{x}`; a shader only reads a uniform", f.name, param.name)));
                }
                plan.written.insert(param.name.clone());
            }
        }
    }
    Ok(plan)
}

fn mark_written(s: &Stmt, out: &mut HashSet<String>) {
    match &s.k {
        SK::Assign(p, ..) => {
            if let Some(r) = lower::root(p) {
                out.insert(r.to_string());
            }
        }
        SK::Expr(Expr { k: EK::Call(n, _, a, _), .. }) if n.starts_with("shader_set") || n.starts_with("shader_put") || n.starts_with("shader_assign") => {
            if let Some(r) = a.first().and_then(lower::root) {
                out.insert(r.to_string());
            }
        }
        SK::If(_, a, b) => {
            a.iter().chain(b).for_each(|s| mark_written(s, out));
        }
        SK::While(_, b) | SK::For(_, _, _, _, b, _) | SK::Each(_, _, _, b, _) => b.iter().for_each(|s| mark_written(s, out)),
        _ => {}
    }
}
