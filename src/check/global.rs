//! Module-level variables (spec/globals.md): `var hits = 0` and `let table = make()` outside functions.
//!
//! They become the fields of one struct, `GLOBALS`, which the runtime allocates once (`tn_globals`); every use of
//! a global is a field of `B::Globals`, so the backends and the memory regions of own.rs see an ordinary store into
//! older data. Their initialisers become the bodies of one function per file, which `main` and every test call
//! first: used files first, the main file last, each from top to bottom. After checking, `order` refuses a global
//! that an initialiser reads (also through calls) before it is set, and globals in code that runs on another thread.
use super::*;

/// The name of the function that sets the globals of file `f`.
pub fn init_name(f: usize) -> String {
    format!("0init{f}")
}

impl Checker<'_> {
    /// Names of the globals, the struct that holds them, and the functions that set them.
    pub(super) fn declare_globals(&mut self, p: &mut Prog) {
        if p.globals.is_empty() {
            return;
        }
        let mut by_file: Vec<(usize, Vec<usize>)> = vec![];
        for (i, g) in p.globals.iter().enumerate() {
            self.define(&g.name, g.sp);
            if self.globals.insert(g.name.clone(), i).is_some() {
                self.err("FDG0004", g.sp, format!("global `{}` is already defined", g.name));
            }
            let f = self.files.at(g.sp.s);
            match by_file.iter_mut().find(|x| x.0 == f) {
                Some(x) => x.1.push(i),
                None => by_file.push((f, vec![i])),
            }
            self.gtys.push((Ty::Err, g.mutable));
        }
        let gs = p.structs.len();
        let fields = p.globals.iter().map(|g| (g.name.clone(), g.sp, TyEx::Name("int".into(), g.sp))).collect();
        p.structs.push(Struct { name: GLOBALS.into(), sp: Span::default(), fields, tys: vec![], at: Layout::default(), value: false, vat: Layout::default(), by_value: false, c: false, del: false, own: false });
        self.structs.push((GLOBALS.into(), vec![], false));
        self.homes.0.push(0);
        self.gstruct = Some(gs);
        // used files first: they come after the main file in `Files::all`
        by_file.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (f, gl) in by_file {
            let sp = p.globals[gl[0]].sp;
            let body = gl
                .iter()
                .map(|i| {
                    let g = &p.globals[*i];
                    let var = Expr { k: EK::Var(g.name.clone(), 0), sp: g.sp, ty: Ty::Err, paren: false, height: 0, rg: ANY };
                    Stmt { k: SK::Assign(var, None, g.val.clone()), sp: g.sp.to(g.val.sp) }
                })
                .collect();
            p.funcs.push(Func { name: init_name(f), sp, params: vec![], ret: None, body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 });
        }
        self.nfuncs = p.funcs.len();
    }

    /// The types of the globals: as written, else that of the initialiser. Then the layout of their struct.
    pub(super) fn global_types(&mut self, p: &mut Prog) {
        let Some(gs) = self.gstruct else { return };
        // in the order they are set, so that a value may use the types of those before it
        let mut order: Vec<usize> = (0..p.globals.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(self.files.at(p.globals[*i].sp.s)));
        for &i in &order {
            let g = &p.globals[i];
            self.enter(g.sp);
            if g.table {
                self.table_items(&g.val);
            }
            if self.consts.contains_key(&g.name) || self.has_fn(&g.name) {
                self.err("FDG0004", g.sp, format!("`{}` is already defined", g.name));
            }
            let ty = match &g.ty {
                Some(t) => self.ty(t),
                None => {
                    // checked here only for its type; the function that sets it reports its errors
                    let (errs, warns, needs) = (self.errs.len(), self.warns.len(), self.needs.len());
                    let used = self.used.as_ref().map(|u| u.len());
                    self.locals.clear();
                    self.ranges.clear();
                    self.scopes = vec![vec![]];
                    self.ret = Ty::Void;
                    self.loops = 0;
                    self.fence = 0;
                    let mut v = g.val.clone();
                    self.expr(&mut v, None);
                    let bad = self.errs.len() > errs;
                    self.errs.truncate(errs);
                    self.warns.truncate(warns);
                    self.needs.truncate(needs);
                    if let (Some(u), Some(n)) = (self.used.as_mut(), used) {
                        u.truncate(n);
                    }
                    match v.ty {
                        Ty::Void => {
                            self.err("FDG0006", g.val.sp, "this call returns nothing, so it cannot be stored");
                            Ty::Err
                        }
                        Ty::Err if self.unset(&g.val).is_some() => {
                            let n = self.unset(&g.val).unwrap();
                            let m = if n == g.name { format!("the value of `{n}` reads `{n}` itself, which is not set yet") } else { format!("`{n}` is read before it is set: globals are set from top to bottom, used files first; move `{n}` above this one") };
                            self.err("FDG0020", g.val.sp, m);
                            Ty::Err
                        }
                        // the error shows when the initialiser is checked; a `[]` or `none` needs a type
                        Ty::Err if !bad => {
                            let m = format!("`{}` needs a type: {} {}: T = ...", g.name, if g.mutable { "var" } else { "let" }, g.name);
                            self.err("FDG0006", g.sp, m);
                            Ty::Err
                        }
                        t => t,
                    }
                }
            };
            self.gtys[i].0 = ty;
        }
        for (i, g) in p.globals.iter().enumerate() {
            let ty = self.gtys[i].0.clone();
            self.structs[gs].1.push((g.name.clone(), ty.clone()));
            p.structs[gs].tys.push(ty);
        }
        p.structs[gs].at = Layout::new(&p.structs[gs].tys, 0);
    }

    /// The items of `const DISK = [...]` are constants: numbers, bool, str, and vectors and matrices of them.
    fn table_items(&mut self, v: &Expr) {
        let EK::Array(items) = &v.k else { unreachable!() };
        if items.is_empty() {
            self.err("FDG0002", v.sp, "a constant table has at least one item");
        }
        for x in items {
            let mut bad = None;
            visit_expr(x, &mut |n| {
                let Node::E(e) = n else { return };
                let ok = match &e.k {
                    EK::Var(n, _) => self.consts.contains_key(n) || n == "target",
                    EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Neg(_) | EK::Not(_) | EK::Inv(_) | EK::Bin(..) | EK::Widen(_) => true,
                    EK::Field(x, ..) => matches!(x.k, EK::Var(..)),
                    // vec2(0.0, 1.0) and u32(5), which a shader (shader/lower.rs) has by another name
                    EK::Call(f, ..) => matches!(f.as_str(), "int" | "float" | "f32" | "f64" | "u32" | "f16" | "bool" | "feature") || f.starts_with("shader_new_") || f.starts_with("shader_u32") || f.starts_with("shader_cvt_") || f.starts_with("shader_neg_") || f.starts_with("shader_hr"),
                    _ => false,
                };
                if !ok && bad.is_none() {
                    bad = Some(e.sp);
                }
            });
            if let Some(sp) = bad {
                self.err("FDG0002", sp, "a constant table holds literals, operators, earlier constants, and vectors and matrices of them; write `let` for a table that the program computes");
                return;
            }
        }
    }

    /// A global without a type yet that the unchecked expression `e` names.
    fn unset(&self, e: &Expr) -> Option<String> {
        let mut found = None;
        visit_expr(e, &mut |n| {
            if let Node::E(Expr { k: EK::Var(n, _), .. }) = n {
                if found.is_none() && self.globals.get(n).is_some_and(|i| self.gtys[*i].0 == Ty::Err) {
                    found = Some(n.clone());
                }
            }
        });
        found
    }
    /// `e`, the name `n` that is no local, as a use of a global: a field of `B::Globals`.
    pub(super) fn global_ref(&mut self, e: &mut Expr, n: &str) -> Option<Ty> {
        let i = *self.globals.get(n)?;
        let gs = self.gstruct?;
        let sp = e.sp;
        let at = made(EK::Call("globals".into(), sp, vec![], Callee::Builtin(B::Globals)), sp, Ty::Struct(gs));
        e.k = EK::Field(Box::new(at), n.rsplit('.').next().unwrap().into(), sp, i);
        Some(self.gtys[i].0.clone())
    }
    /// An assignment to the global `n`, which a `let` refuses (except where it gets its value).
    pub(super) fn global_assign(&mut self, n: &str, sp: Span) -> bool {
        let Some(&i) = self.globals.get(n) else { return false };
        if !self.gtys[i].1 && !self.initing {
            self.err("FDG0007", sp, format!("global `{n}` cannot be changed; declare it with `var`"));
        }
        true
    }
}

/// The global that `e` reads, if it is one.
pub fn global_of(e: &Expr) -> Option<usize> {
    match &e.k {
        EK::Field(x, _, _, i) if matches!(x.k, EK::Call(_, _, _, Callee::Builtin(B::Globals))) => Some(*i),
        _ => None,
    }
}

/// The globals that the code `b` names.
pub fn named_in(b: &[Stmt]) -> Vec<usize> {
    let mut v = vec![];
    visit(b, &mut |n| {
        if let Node::E(e) = n {
            v.extend(global_of(e));
        }
    });
    v
}

/// What a function or expression uses: globals directly, and the functions it calls or makes values of.
fn uses(b: &[Stmt], out: &mut (HashSet<usize>, HashSet<usize>)) {
    visit(b, &mut |n| {
        if let Node::E(e) = n {
            expr_uses(e, out)
        }
    });
}
fn expr_uses(e: &Expr, out: &mut (HashSet<usize>, HashSet<usize>)) {
    if let Some(g) = global_of(e) {
        out.0.insert(g);
    }
    match &e.k {
        EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) => {
            out.1.insert(*f);
        }
        EK::Closure(f, _) if *f != LAMBDA => {
            out.1.insert(*f);
        }
        _ => {}
    }
}
fn expr_all(e: &Expr, out: &mut (HashSet<usize>, HashSet<usize>)) {
    visit_expr(e, &mut |n| {
        if let Node::E(e) = n {
            expr_uses(e, out)
        }
    });
}

/// A generated JSON reader has private scratch space, so its native
/// scanners need not be pure. The caller's input and match arms must
/// still be pure and cannot leave the assignment.
fn reader_match(p: &Prog, e: &Expr, facts: &crate::fast::Facts) -> bool {
    let EK::Match(m) = &e.k else { return false };
    let EK::Call(_, _, args, Callee::User(id)) = &m.on.k else { return false };
    let [input] = args.as_slice() else { return false };
    let f = &p.funcs[*id];
    p.std_at(f.sp) == Some(crate::derive::PATH) &&
        f.name.starts_with(&crate::derive::func(crate::derive::Kind::Read, "")) &&
        input.ty == Ty::Str && facts.expr(input).pure &&
        m.arms.iter().all(|a| a.body.is_empty() && a.value.as_ref().is_some_and(|x| facts.expr(x).pure))
}

/// In fixed interpreter code, can this initializer run without observing
/// a global or leaving the enclosing assignment? Purity alone permits reads
/// of globals. Inspect called functions too, without recursing on call depth.
pub(crate) fn independent_initializer(p: &Prog, e: &Expr, facts: &crate::fast::Facts) -> bool {
    let info = facts.expr(e);
    if !info.makes || info.keeps || info.objc { return false; }
    let json = !info.pure;
    if json && !reader_match(p, e, facts) { return false; }
    let (mut seen, mut todo) = (HashSet::new(), vec![None]);
    while let Some(target) = todo.pop() {
        let mut ok = true;
        let mut check = |node| match node {
            // A match arm in the initializer can leave the loop before the
            // write. A return inside a callee only leaves that callee.
            Node::S(_) if target.is_none() => ok = false,
            Node::E(x) => match &x.k {
                EK::Call(_, _, _, Callee::Builtin(B::Globals | B::Conc)) | EK::CallFn(..) => ok = false,
                EK::Call(_, _, _, Callee::User(f)) | EK::Func(f) | EK::Closure(f, _) => {
                    if seen.insert(*f) { todo.push(Some(*f)); }
                }
                _ => {}
            },
            _ => {}
        };
        match target {
            None => visit_expr(e, &mut check),
            Some(i) => {
                let Some(f) = p.funcs.get(i) else { return false };
                if json && !matches!(p.std_at(f.sp), Some("json" | crate::derive::PATH)) { return false; }
                if let Some(ext) = &f.ext {
                    // In this reader only: scan the input or fill the reader's
                    // own scratch space. No callbacks and no retained pointers.
                    // The interpreter resolves built-ins before native symbols.
                    if !json || p.std_at(f.sp) != Some("json") ||
                        !matches!(ext.sym.as_str(), "fdg_json_plain" | "fdg_json_closing" | "fdg_json_unescape" |
                            "fdg_json_whole" | "fdg_json_number" | "fdg_json_rows") ||
                        !crate::stdlib::STD_SYMS.iter().any(|s| s.0 == ext.sym) { return false; }
                }
                visit(&f.body, &mut check);
            }
        }
        if !ok { return false; }
    }
    true
}

/// Every global each function reads or writes, also through the functions it calls.
fn reach(p: &Prog) -> Vec<HashSet<usize>> {
    let direct: Vec<(HashSet<usize>, HashSet<usize>)> = p
        .funcs
        .iter()
        .map(|f| {
            let mut o = Default::default();
            uses(&f.body, &mut o);
            o
        })
        .collect();
    let mut r: Vec<HashSet<usize>> = direct.iter().map(|d| d.0.clone()).collect();
    loop {
        let mut more = false;
        for i in 0..r.len() {
            let add: Vec<usize> = direct[i].1.iter().filter(|f| **f < r.len()).flat_map(|f| r[*f].iter().copied()).filter(|g| !r[i].contains(g)).collect();
            if !add.is_empty() {
                more = true;
                r[i].extend(add);
            }
        }
        if !more {
            return r;
        }
    }
}

/// The message for a global that other threads may not use.
fn why(p: &Prog, g: usize) -> String {
    let n = &p.globals[g].name;
    if p.globals[g].mutable {
        format!("other threads may read only a `let` global that nothing changes; `{n}` is a `var`: pass its value as an argument, or copy it into a local before `parallel` (`let x = {n}`)")
    } else {
        format!("other threads may read a `let` global only when the program just reads it (indexes, fields, `len`, `for`) and its items are numbers, bool, str or value structs; `{n}` is changed, given to a function or holds shared data: pass it as an argument")
    }
}

/// A constant table that the program does more with than to read it.
pub fn tables(p: &Prog) -> Vec<Diag> {
    if !p.globals.iter().any(|g| g.table) {
        return vec![];
    }
    let (ok, wrong) = only_read(p, true);
    let bad = (0..ok.len()).filter(|g| p.globals[*g].table && !ok[*g]);
    bad.map(|g| {
        let n = &p.globals[g].name;
        Diag::new("FDG0007", wrong[g].unwrap_or(p.globals[g].sp), format!("the constant table `{n}` can only be read: {n}[i], `len({n})`, `for x in {n}`; to change it, store it or give it to a function, take copy({n})"))
    }).collect()
}

/// Of each global: is it a `let` that every thread may read? It holds numbers, bool, str, value structs or plain
/// enums, or an array or map of them, and the program only reads it: by index or field, with `len`, `for` and other
/// built-ins that read. Then nothing can change it while parallel code runs, and what a read gives is a copy.
pub fn constant(p: &Prog) -> Vec<bool> {
    only_read(p, false).0
}
/// `vectors`: vec2 to mat4 of a file with shaders are plain too, as such code copies each that it reads from an array
/// (shader/lower.rs); they are ordinary structs, so that other threads may not read them.
/// Also the first use of each that is more than to read it.
fn only_read(p: &Prog, vectors: bool) -> (Vec<bool>, Vec<Option<Span>>) {
    if p.globals.is_empty() {
        return Default::default();
    }
    let plain = |t: &Ty| match t {
        Ty::Struct(i) if vectors && crate::shader::VEC_NAMES.contains(&p.structs[*i].name.as_str()) => true,
        Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128 | Ty::Float | Ty::F32 | Ty::Bool | Ty::Str => true,
        Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::Enum(_, 1 | 2 | 4) => true,
        Ty::Struct(i) => p.structs[*i].by_value,
        _ => false,
    };
    let tys = p.structs.iter().find(|s| s.name == GLOBALS).map_or(&[][..], |s| &s.tys);
    let mut ok: Vec<bool> = (0..p.globals.len())
        .map(|g| {
            !p.globals[g].mutable
                && tys.get(g).is_some_and(|t| match t {
                    Ty::Arr(x) => plain(x),
                    Ty::Map(k, v) => plain(k) && plain(v),
                    t => plain(t),
                })
        })
        .collect();
    let root = |mut e: &Expr| loop {
        match &e.k {
            _ if global_of(e).is_some() => return global_of(e),
            EK::Index(x, _) | EK::Field(x, ..) => e = x,
            _ => return None,
        }
    };
    // of each global: its uses, and those that only read it
    let (mut all, mut reads) = (vec![vec![]; ok.len()], vec![vec![]; ok.len()]);
    let mut wrong = vec![None; ok.len()];
    for f in &p.funcs {
        let init = f.name.starts_with("0init");
        let mut read = |e: &Expr| {
            if let Some(g) = global_of(e) {
                reads[g].push(e.sp);
            }
        };
        visit(&f.body, &mut |n| match n {
            Node::S(Stmt { k: SK::Assign(l, _, _), .. }) => {
                if let Some(g) = root(l) {
                    if init && global_of(l).is_some() {
                        read(l); // the store of its value
                    } else {
                        ok[g] = false;
                        wrong[g].get_or_insert(l.sp);
                    }
                }
            }
            Node::S(Stmt { k: SK::Each(_, _, x, ..), .. }) => read(x),
            Node::S(Stmt { k: SK::Conc(c), .. }) => {
                if let Conc::For { b, each: true, .. } = &**c {
                    read(b);
                }
            }
            Node::E(e) => {
                if let Some(g) = global_of(e) {
                    all[g].push(e.sp);
                }
                match &e.k {
                    EK::Index(x, _) | EK::Field(x, ..) => read(x),
                    EK::Call(_, _, a, Callee::Builtin(b)) if !a.is_empty() => {
                        if matches!(b, B::Len | B::Find | B::Has | B::Get | B::Keys | B::Contains | B::Slice | B::Sum | B::Min | B::Max | B::Any | B::All | B::Count | B::Map | B::Filter | B::Copy | B::Unique | B::Join | B::Str | B::Print) {
                            read(&a[0]);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        });
    }
    // a number, bool, str or value struct is copied where it is read; only an array or map can be changed through
    // another name
    for g in 0..ok.len() {
        ok[g] = ok[g] && (all[g].len() == reads[g].len() || !matches!(tys[g], Ty::Arr(_) | Ty::Map(..)));
        if wrong[g].is_none() {
            wrong[g] = all[g].iter().find(|s| !reads[g].contains(s)).copied();
        }
    }
    (ok, wrong)
}

/// After checking: the order of initialisers, globals on other threads, and the calls of the setting functions at
/// the start of `main` and of every test.
pub fn order(p: &mut Prog) -> Vec<Diag> {
    let mut errs = vec![];
    let r = reach(p);
    let all = |e: &Expr| {
        let mut o = Default::default();
        expr_all(e, &mut o);
        let mut g = o.0;
        g.extend(o.1.iter().filter(|f| **f < r.len()).flat_map(|f| r[*f].iter().copied()));
        g
    };
    let inits: Vec<usize> = (0..p.funcs.len()).filter(|i| p.funcs[*i].name.starts_with("0init")).collect();
    let mut order: Vec<usize> = inits.clone();
    order.sort_by_key(|i| std::cmp::Reverse(p.funcs[*i].name[5..].parse::<usize>().unwrap_or(0)));
    let mut set = vec![false; p.globals.len()];
    for f in &order {
        for s in &p.funcs[*f].body {
            let SK::Assign(l, _, v) = &s.k else { continue };
            let Some(g) = global_of(l) else { continue };
            let mut early: Vec<usize> = all(v).into_iter().filter(|k| !set[*k]).collect();
            early.sort();
            if let Some(k) = early.first() {
                let n = &p.globals[*k].name;
                let m = if *k == g {
                    format!("the value of `{n}` reads `{n}` itself, which is not set yet")
                } else {
                    format!("`{n}` is read before it is set: globals are set from top to bottom, used files first; move `{n}` above this one, or out of the functions it calls")
                };
                errs.push(Diag::new("FDG0020", v.sp, m));
            }
            set[g] = true;
        }
    }
    // other threads: a task or parallel code sees only the constant globals of the main thread
    let free = constant(p);
    for f in &p.funcs {
        visit(&f.body, &mut |n| match n {
            Node::S(Stmt { k: SK::Conc(c), sp }) if !matches!(**c, Conc::Lock { .. }) => {
                let mut o = (HashSet::new(), HashSet::new());
                match &**c {
                    Conc::For { a: _, b: _, body, .. } => uses(body, &mut o),
                    Conc::Block { lines, .. } => lines.iter().for_each(|l| expr_all(&l.e, &mut o)),
                    Conc::Lock { .. } => {}
                }
                let mut g: Vec<usize> = o.0.into_iter().chain(o.1.iter().filter(|f| **f < r.len()).flat_map(|f| r[*f].iter().copied())).collect();
                // a `let` that the program only reads may be read here too
                g.retain(|k| !free[*k]);
                g.sort();
                if let Some(k) = g.first() {
                    let n = &p.globals[*k].name;
                    errs.push(Diag::new("FDG0012", *sp, format!("parallel code uses the global `{n}`; {}", why(p, *k))));
                }
            }
            Node::E(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Conc)), sp, .. }) if matches!(a[0].k, EK::Int(op::SPAWN)) => {
                if let EK::Call(name, _, _, Callee::User(f)) = &a[1].k {
                    if let Some(k) = r[*f].iter().filter(|k| !free[**k]).min() {
                        let gn = &p.globals[*k].name;
                        errs.push(Diag::new("FDG0012", *sp, format!("`{name}` uses the global `{gn}`, and a task runs on another thread; {}", why(p, *k))));
                    }
                }
            }
            _ => {}
        });
    }
    // `main` and each test set the globals first
    for i in 0..p.funcs.len() {
        let f = &p.funcs[i];
        if !(f.is_test || f.name == "main") || f.ext.is_some() {
            continue;
        }
        let sp = Span { e: f.sp.s, ..f.sp };
        let calls: Vec<Stmt> = order.iter().map(|k| Stmt { k: SK::Expr(made(EK::Call(p.funcs[*k].name.clone(), sp, vec![], Callee::User(*k)), sp, Ty::Void)), sp }).collect();
        p.funcs[i].body.splice(0..0, calls);
    }
    errs
}
