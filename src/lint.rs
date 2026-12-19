//! `fledge lint`: code that runs but is surely not what was meant (spec/lint.md). Few rules, each made to give no
//! false alarms: names are followed through a whole function, and what cannot be decided here is not reported.
//! The findings are FDG21xx, which only this command gives; `check`, `run` and `build` do not look for them.
use crate::ast::*;
use crate::diag::{self, esc, Diag, Span};
use crate::lexer::T;
use crate::modules::Files;
use std::collections::{HashMap, HashSet};

type Texts = HashMap<String, String>;

/// The files of `main` with the findings in `warns`; or the errors that keep the program from being checked.
/// `skip`: codes not to report.
pub fn lint(main: &str, changed: &Texts, skip: &[String]) -> Result<(Files, Vec<Diag>), String> {
    let mut files = Files::read(main, changed.clone())?;
    files.contracts = 0; // the code made for them is not what the program says
    if let Err(errs) = files.front() {
        return Ok((files, errs));
    }
    let mut found = vec![];
    let mine: Vec<usize> = (0..files.all.len()).filter(|k| own(&files, *k)).collect();
    for &k in &mine {
        written(&files, k, &mut found);
    }
    let (p, _) = files.analyse();
    // `var xs = []` that only gets items pushed says that it changes: only values are asked to be `let`
    let mut values = HashSet::new();
    for f in &p.funcs {
        walk(&f.body, &mut |x| {
            if let Node::Stmt(Stmt { k: SK::Let(_, sp, _, true, _, e, _), .. }) = x {
                if e.ty.is_integer() || e.ty.is_float() || matches!(e.ty, Ty::Bool | Ty::Str) {
                    values.insert(sp.s);
                }
            }
        });
    }
    found.retain(|d| d.code != "FDG2103" || values.contains(&d.span.s));
    checked(&files, &p, &mut found);
    // a variable that an endless loop below it in the same function waits for should change, not become a `let`
    let loops: Vec<Span> = found.iter().filter(|d| d.code == "FDG2108").map(|d| d.span).collect();
    found.retain(|d| {
        let src = &files.src;
        let waits = |l: &Span| d.span.s < l.s && !src[d.span.s..l.s].contains("\n}") && words(&src[l.s..l.e]).any(|w| w == &src[d.span.s..d.span.e]);
        d.code != "FDG2103" || !loops.iter().any(waits)
    });
    found.retain(|d| own(&files, files.at(d.span.s)) && !skip.iter().any(|c| c == d.code) && !skipped(&files, d));
    found.sort_by_key(|d| (d.span.s, d.code));
    found.dedup_by_key(|d| (d.span.s, d.code));
    hold(main, changed, &files, &mut found);
    files.warns.retain(|d| !skip.iter().any(|c| c == d.code));
    files.warns.extend(found);
    files.warns.sort_by_key(|d| d.span.s);
    Ok((files, vec![]))
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}

/// A file of the program itself: not a standard module, a made file or a package.
fn own(files: &Files, k: usize) -> bool {
    let f = &files.all[k];
    !f.std && !f.path.starts_with('@') && files.derived != Some(k)
}

/// `// skip FDG2103` at the end of the line, or in a comment line of its own above it.
fn skipped(files: &Files, d: &Diag) -> bool {
    let (src, at) = (&files.src, d.span.s);
    let start = src[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = src[at..].find('\n').map_or(src.len(), |i| at + i);
    let says = |l: &str| l.rfind("//").is_some_and(|i| l[i + 2..].trim_start().strip_prefix("skip ").is_some_and(|r| r.contains(d.code)));
    let above = src[..start].trim_end_matches('\n').rsplit('\n').next().unwrap_or("");
    says(&src[start..end]) || above.trim_start().starts_with("//") && says(above)
}

/// Keep only fixes with which the program still checks. An unused `use` that cannot go is no finding.
fn hold(main: &str, changed: &Texts, files: &Files, found: &mut Vec<Diag>) {
    let good = |ds: &[&Diag]| {
        let (new, _) = apply(files, ds, changed);
        Files::read(main, new).is_ok_and(|mut f| f.front().is_ok())
    };
    let all: Vec<&Diag> = found.iter().filter(|d| d.fix.is_some()).collect();
    if all.is_empty() || good(&all) {
        return;
    }
    let bad: Vec<bool> = found.iter().map(|d| d.fix.is_some() && !good(&[d])).collect();
    let mut i = 0;
    found.retain_mut(|d| {
        i += 1;
        if bad[i - 1] {
            d.fix = None;
        }
        !(bad[i - 1] && d.code == "FDG2102")
    });
}

/// The texts with the fixes of `ds` put in, and how many there were. Of two that overlap, only the first.
fn apply(files: &Files, ds: &[&Diag], changed: &Texts) -> (Texts, usize) {
    let (mut out, mut n) = (changed.clone(), 0);
    let mut fixes: Vec<_> = ds.iter().filter_map(|d| d.fix.as_ref()).collect();
    fixes.sort_by_key(|f| (f.s, f.e));
    for (k, f) in files.all.iter().enumerate().filter(|f| !f.1.std) {
        let (mut text, mut end) = (String::new(), f.base);
        for x in fixes.iter().filter(|x| files.at(x.s) == k) {
            if x.s < end {
                continue;
            }
            text += &files.src[end..x.s];
            text += &x.text;
            end = x.e;
            n += 1;
        }
        if end > f.base {
            text += &files.src[end..f.end];
            out.insert(f.shown.clone(), text);
        }
    }
    (out, n)
}

// ---- rules on the program as it is written: FDG2101, FDG2102, FDG2103, FDG2109

#[derive(Default)]
struct Names<'a> {
    reads: HashSet<&'a str>,
    /// variables that are set, also through a field or an item
    sets: HashSet<&'a str>,
    lets: Vec<(&'a str, &'a Span, &'a Span, bool, &'a Expr, &'a Stmt)>,
}

fn written(files: &Files, k: usize, out: &mut Vec<Diag>) {
    let f = &files.all[k];
    let (p, _, _) = files.parse(f);
    for func in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)) {
        let mut n = Names::default();
        // a name counts in the whole function, whichever block it is in
        walk(&func.body, &mut |x| match x {
            Node::Expr(e) => match &e.k {
                EK::Var(v, _) => {
                    n.reads.insert(v);
                }
                EK::Call(v, ..) | EK::Struct(v, _) => {
                    n.reads.insert(v.split('.').next().unwrap());
                }
                _ => {}
            },
            Node::Stmt(s) => match &s.k {
                SK::Let(name, sp, kw, mutable, _, e, _) => n.lets.push((name, sp, kw, *mutable, e, s)),
                SK::Assign(l, ..) => {
                    let mut l = l;
                    while let EK::Field(x, ..) | EK::Index(x, _) = &l.k {
                        l = x;
                    }
                    if let EK::Var(v, _) = &l.k {
                        n.sets.insert(v);
                    }
                }
                _ => {}
            },
            Node::Name(v) => {
                n.reads.insert(v);
            }
        });
        for (name, sp, kw, mutable, e, s) in &n.lets {
            if *name == "_" || name.starts_with('?') || **sp == Span::default() {
                continue;
            }
            if !n.reads.contains(name) {
                let set = n.sets.contains(name);
                let mut d = Diag::new("FDG2101", **sp, if set { format!("`{name}` is set but never read") } else { format!("`{name}` is never used") });
                if !set && harmless(e) {
                    let (a, b) = whole_line(&files.src, s.sp);
                    d = d.fix(a, b, "");
                } else if !set && matches!(&e.k, EK::Call(f, _, _, Callee::Unresolved) if !BUILTINS.iter().any(|b| b.0 == f)) {
                    // the call stays, for what it does
                    d = d.fix(s.sp.s, e.sp.s, "");
                }
                out.push(d);
            } else if *mutable && !n.sets.contains(name) && files.src[kw.s..kw.e] == *"var" {
                out.push(Diag::new("FDG2103", **sp, format!("`{name}` never changes; declare it with `let`")).fix(kw.s, kw.e, "let"));
            }
        }
    }
    let Ok(toks) = files.tokens(f) else { return };
    for u in &f.uses {
        let Some(m) = u.file else { continue };
        if toks.iter().any(|t| matches!(&t.t, T::Id(n) if *n == u.name)) || acts(files, m, &mut HashSet::new()) {
            continue;
        }
        // its line at the top of the file
        let mut at = f.base;
        for l in files.src[f.base..f.end].split_inclusive('\n') {
            let code = l.split("//").next().unwrap_or("").trim();
            let name = code.strip_prefix("use ").map(|r| r.rsplit([' ', '/', '\t']).next().unwrap_or(""));
            if name == Some(u.name.as_str()) {
                let line = files.src[..at].matches('\n').count() + 1;
                let d = Diag::new("FDG2102", Span { s: at, e: at + code.len(), line }, format!("`{}` is never used in this file", u.name));
                out.push(d.fix(at, at + l.len(), ""));
                break;
            }
            at += l.len();
        }
    }
    // a function nobody calls, in a file that is a program of its own
    if k == 0 && p.funcs.iter().any(|f| f.name == "main" && !f.is_test) {
        let mut seen: HashMap<String, usize> = HashMap::new();
        for g in (0..files.all.len()).filter(|g| own(files, *g)) {
            for t in files.tokens(&files.all[g]).unwrap_or_default() {
                if let T::Id(n) = t.t {
                    *seen.entry(n).or_default() += 1;
                }
            }
        }
        for func in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)) {
            let free = !func.is_test && func.name != "main" && func.ext.is_none() && !p.attrs.iter().any(|a| a.on.s == func.sp.s);
            if free && seen.get(&func.name) == Some(&1) {
                out.push(Diag::new("FDG2109", func.sp, format!("the function `{}` is never called", func.name)));
            }
        }
    }
}

/// May loading this module do something: C files or libraries, or variables whose start value calls a function?
fn acts(files: &Files, k: usize, seen: &mut HashSet<usize>) -> bool {
    if !seen.insert(k) {
        return false;
    }
    let f = &files.all[k];
    let (p, _, _) = files.parse(f);
    let calls = |e: &Expr| {
        let mut c = false;
        each(e, &mut |x| c |= matches!(x, Node::Expr(Expr { k: EK::Call(..) | EK::CallFn(..), .. })));
        c
    };
    !f.std && !p.links.is_empty() || p.globals.iter().any(|g| calls(&g.val)) || f.uses.iter().filter_map(|u| u.file).any(|u| acts(files, u, seen))
}

/// An expression that does nothing but give its value: it cannot stop the program either.
fn harmless(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
        EK::Array(v) => v.iter().all(harmless),
        EK::Map(v) => v.iter().all(|(a, b)| harmless(a) && harmless(b)),
        EK::Not(x) => harmless(x),
        EK::Neg(x) => matches!(x.k, EK::Int(_) | EK::Float(_)),
        _ => false,
    }
}

/// The lines of a statement, when nothing else is on them; else only the statement.
fn whole_line(src: &str, sp: Span) -> (usize, usize) {
    let a = src[..sp.s].rfind('\n').map_or(0, |i| i + 1);
    let b = src[sp.e..].find('\n').map_or(src.len(), |i| sp.e + i + 1);
    if src[a..sp.s].trim().is_empty() && src[sp.e..b].trim().is_empty() { (a, b) } else { (sp.s, sp.e) }
}

// ---- rules on the checked program: FDG2104 to FDG2108

fn checked(files: &Files, p: &Prog, out: &mut Vec<Diag>) {
    let leaves = leaves(p);
    let mut done = HashSet::new();
    for f in p.funcs.iter().filter(|f| !f.name.contains('[') && own(files, files.at(f.sp.s))) {
        walk(&f.body, &mut |x| {
            let Node::Stmt(s) = x else { return };
            match &s.k {
                SK::Expr(e) => wasted(files, e, out),
                // the checker turns `v *= v` of vectors into an assignment without an operator
                SK::Assign(l, None, r)
                    if l.is_simple() && files.src[l.sp.e..].trim_start().starts_with('=') && same(files, l, r) =>
                {
                    out.push(Diag::new("FDG2105", s.sp, format!("`{}` is assigned to itself", files.src[l.sp.s..l.sp.e].trim())));
                }
                SK::If(c, _, other) => {
                    condition(files, c, out);
                    repeated(files, c, other, &mut done, out);
                }
                SK::While(c, body) => {
                    condition(files, c, out);
                    endless(files, c, body, &leaves, out);
                }
                _ => {}
            }
        });
    }
}

/// The same text, at two places.
fn same(files: &Files, a: &Expr, b: &Expr) -> bool {
    a.sp.s != b.sp.s && a.sp.e > a.sp.s && plain(files, a).eq(plain(files, b))
}
/// The text of an expression without spaces.
fn plain<'a>(files: &'a Files, e: &Expr) -> impl Iterator<Item = char> + 'a {
    files.src[e.sp.s..e.sp.e].chars().filter(|c| !c.is_whitespace())
}

/// FDG2104: a built-in that only computes a value, as a statement.
fn wasted(files: &Files, e: &Expr, out: &mut Vec<Diag>) {
    let EK::Call(_, nsp, args, Callee::Builtin(b)) = &e.k else { return };
    let pure = matches!(
        b,
        B::Trim | B::Upper | B::Lower | B::Replace | B::Split | B::Join | B::Find | B::Contains | B::StartsWith | B::EndsWith | B::Copy | B::Unique
            | B::Filter | B::Map | B::Keys | B::Has | B::Len | B::Range | B::Abs | B::Sqrt | B::Floor | B::Str | B::Count
    );
    let name = &files.src[nsp.s..nsp.e];
    if pure && e.is_simple() && args.iter().all(|a| a.is_simple()) && BUILTINS.iter().any(|x| x.0 == name) {
        out.push(Diag::new("FDG2104", e.sp, format!("`{name}` changes nothing and its result is not used; keep it: `x = {name}(...)`")));
    }
}

/// FDG2105 and FDG2106 in a condition.
fn condition(files: &Files, c: &Expr, out: &mut Vec<Diag>) {
    match &c.k {
        EK::Not(x) => condition(files, x, out),
        EK::Bin(op, l, r) => {
            if matches!(op, Op::And | Op::Or) {
                condition(files, l, out);
                condition(files, r, out);
            } else if !op.is_cmp() {
                return;
            }
            let fixed = |e: &Expr| e.rg.0 == e.rg.1 || matches!(e.k, EK::Int(_) | EK::Str(_) | EK::Bool(_) | EK::Float(_));
            // a NaN differs from itself: `x != x` is a test for it
            if same(files, l, r) && l.is_simple() && !l.ty.is_float() && !fixed(l) {
                return out.push(Diag::new("FDG2105", c.sp, "both sides are the same"));
            }
            let whole = |e: &Expr| matches!(e.ty, Ty::Int | Ty::Long);
            if !op.is_cmp() || !whole(l) || !whole(r) || fixed(l) && fixed(r) {
                return;
            }
            let (a, b) = (l.rg, r.rg);
            let (less, more) = (a.1 < b.0, a.0 > b.1);
            let known = match op {
                Op::Lt => if less { Some(true) } else if a.0 >= b.1 { Some(false) } else { None },
                Op::Le => if a.1 <= b.0 { Some(true) } else if more { Some(false) } else { None },
                Op::Gt => if more { Some(true) } else if a.1 <= b.0 { Some(false) } else { None },
                Op::Ge => if a.0 >= b.1 { Some(true) } else if less { Some(false) } else { None },
                Op::Eq if less || more => Some(false),
                Op::Ne if less || more => Some(true),
                _ => None,
            };
            if let Some(v) = known {
                out.push(Diag::new("FDG2106", c.sp, format!("this is always {v}: the left side is {}, the right side {}", range(a), range(b))));
            }
        }
        _ => {}
    }
}
fn range(r: Rg) -> String {
    if r.0 == r.1 { r.0.to_string() } else { format!("{} to {}", r.0, r.1) }
}

/// FDG2107: `if a { } else if b { } else if a { }`. `done`: the conditions (their addresses) of chains that were looked at
/// from an `if` above; each chain is walked once, however long it is.
fn repeated(files: &Files, c: &Expr, other: &[Stmt], done: &mut HashSet<usize>, out: &mut Vec<Diag>) {
    if !done.insert(c as *const Expr as usize) || !c.is_simple() {
        return;
    }
    let text = |e: &Expr| plain(files, e).collect::<String>();
    let mut seen = HashSet::from([text(c)]);
    let mut rest = other;
    while let [Stmt { k: SK::If(d, _, next), .. }] = rest {
        if !d.is_simple() {
            return; // it may change what the others test; a new chain starts after it
        }
        done.insert(d as *const Expr as usize);
        if d.sp.e > d.sp.s && !seen.insert(text(d)) {
            out.push(Diag::new("FDG2107", d.sp, "this condition is already tested above, so this branch never runs"));
        }
        rest = next;
    }
}

/// FDG2108: a loop on local variables that nothing in it changes, and that nothing leaves. `while true` is meant.
fn endless(files: &Files, c: &Expr, body: &[Stmt], leaves: &[bool], out: &mut Vec<Diag>) {
    let (mut vars, mut plain) = (HashSet::new(), true);
    each(c, &mut |x| match x {
        Node::Expr(e) => match &e.k {
            EK::Var(_, id) if matches!(e.ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool | Ty::Float | Ty::F32) => {
                vars.insert(*id);
            }
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Bin(..) | EK::Not(_) | EK::Neg(_) | EK::Inv(_) | EK::Widen(_) => {}
            _ => plain = false,
        },
        _ => plain = false,
    });
    if !plain || vars.is_empty() || exits(body, true, &vars, leaves) {
        return;
    }
    let text = files.src[c.sp.s..c.sp.e].trim();
    out.push(Diag::new("FDG2108", c.sp, format!("nothing in the loop changes `{text}`, so it never ends once it starts")));
}

/// Can these statements leave the loop around them or change one of `vars`? `here`: `break` means that loop.
fn exits(b: &[Stmt], here: bool, vars: &HashSet<usize>, leaves: &[bool]) -> bool {
    let call = |e: &Expr| {
        let mut x = false;
        each(e, &mut |n| match n {
            Node::Expr(e) => x |= ends(e, leaves),
            Node::Stmt(s) => x |= matches!(s.k, SK::Return(_) | SK::Break | SK::Assign(..)),
            Node::Name(_) => {}
        });
        x
    };
    b.iter().any(|s| match &s.k {
        SK::Return(_) | SK::Conc(_) => true,
        SK::Break => here,
        SK::Continue => false,
        SK::Assign(l, _, r) => matches!(l.k, EK::Var(_, id) if vars.contains(&id)) || call(l) || call(r),
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) => call(e),
        SK::If(c, x, y) => call(c) || exits(x, here, vars, leaves) || exits(y, here, vars, leaves),
        SK::While(c, x) => call(c) || exits(x, false, vars, leaves),
        SK::For(_, _, a, z, x, _) => call(a) || call(z) || exits(x, false, vars, leaves),
        SK::Each(_, _, e, x, _) => call(e) || exits(x, false, vars, leaves),
        SK::Match(m) => call(&m.on) || m.arms.iter().any(|a| exits(&a.body, here, vars, leaves) || a.value.as_ref().is_some_and(call)),
    })
}

/// Does this call itself end the program, or may it: exit, C code, function values, threads?
fn ends(e: &Expr, leaves: &[bool]) -> bool {
    match &e.k {
        EK::Call(_, _, _, Callee::Builtin(b)) => matches!(b, B::Exit | B::Unhandled | B::Contract | B::Conc),
        EK::Call(_, _, _, Callee::User(i)) => leaves.get(*i).copied().unwrap_or(true),
        EK::Call(..) | EK::CallFn(..) | EK::Closure(..) => true,
        _ => false,
    }
}

/// For each function: may a call of it end the program?
fn leaves(p: &Prog) -> Vec<bool> {
    let mut v: Vec<bool> = p.funcs.iter().map(|f| f.ext.is_some()).collect();
    loop {
        let mut more = false;
        for (i, f) in p.funcs.iter().enumerate() {
            if !v[i] {
                let mut x = false;
                walk(&f.body, &mut |n| {
                    if let Node::Expr(e) = n {
                        x |= ends(e, &v);
                    }
                });
                v[i] = x;
                more |= x;
            }
        }
        if !more {
            return v;
        }
    }
}

// ---- walking

pub enum Node<'a> {
    Stmt(&'a Stmt),
    Expr(&'a Expr),
    /// a name read in a place that has no expression
    Name(&'a str),
}

/// Every statement and expression, outer ones first. The target of an assignment to a variable is no expression.
pub fn walk<'a>(b: &'a [Stmt], f: &mut dyn FnMut(Node<'a>)) {
    for s in b {
        f(Node::Stmt(s));
        match &s.k {
            SK::Conc(c) => match &**c {
                Conc::For { a, b, body, .. } => {
                    each(a, f);
                    each(b, f);
                    walk(body, f);
                }
                Conc::Block { lines, .. } => lines.iter().for_each(|l| each(&l.e, f)),
                Conc::Lock { m, body, .. } => {
                    each(m, f);
                    walk(body, f);
                }
            },
            SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => each(e, f),
            SK::Assign(l, _, r) => {
                if !matches!(l.k, EK::Var(..)) {
                    each(l, f);
                }
                each(r, f);
            }
            SK::If(c, a, b) => {
                each(c, f);
                walk(a, f);
                walk(b, f);
            }
            SK::While(c, b) => {
                each(c, f);
                walk(b, f);
            }
            SK::For(_, _, a, b, body, _) => {
                each(a, f);
                each(b, f);
                walk(body, f);
            }
            SK::Each(_, _, e, body, _) => {
                each(e, f);
                walk(body, f);
            }
            SK::Match(m) => arms(m, f),
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
}
fn arms<'a>(m: &'a Match, f: &mut dyn FnMut(Node<'a>)) {
    each(&m.on, f);
    for a in &m.arms {
        for p in &a.pats {
            match &p.k {
                PK::Lit(e) => each(e, f),
                PK::Name(_, n, ..) => f(Node::Name(n)),
                PK::Rest => {}
            }
        }
        walk(&a.body, f);
        if let Some(v) = &a.value {
            each(v, f);
        }
    }
}
/// Every expression in `e`, itself first, and the statements of a `match` in it.
pub fn each<'a>(e: &'a Expr, f: &mut dyn FnMut(Node<'a>)) {
    f(Node::Expr(e));
    match &e.k {
        EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) | EK::Func(_) | EK::Known => {}
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) | EK::Fun(_, x) | EK::Generic(_, x) => each(x, f),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            each(l, f);
            each(r, f);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) | EK::Closure(_, a) => a.iter().for_each(|x| each(x, f)),
        EK::CallFn(g, a) => {
            each(g, f);
            a.iter().for_each(|x| each(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|i| each(&i.val, f)),
        EK::Map(v) => v.iter().for_each(|(k, x)| {
            each(k, f);
            each(x, f);
        }),
        EK::Match(m) => arms(m, f),
    }
}

// ---- the command

const USAGE: &str = "usage: fledge lint [--fix] [--skip FDG2103,...] FILE...";

/// `fledge lint`. Exit code 1 when something is found, or when a program has errors.
pub fn cli(args: &[String]) -> i32 {
    let (mut fix, mut skip, mut list) = (false, vec![], vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--fix" => fix = true,
            "--skip" => {
                for c in it.next().unwrap_or_else(|| crate::die(USAGE.into())).split(',') {
                    let known = crate::explain::normalize(c).filter(|c| c.starts_with("FDG2") && crate::explain::entry(c).is_some());
                    skip.push(known.unwrap_or_else(|| crate::die(format!("`{c}` is no code that lint gives; `fledge spec lint` lists them"))));
                }
            }
            a if a.starts_with('-') => crate::die(format!("unknown option {a}; {USAGE}")),
            _ => list.push(a),
        }
    }
    if list.is_empty() {
        crate::die(USAGE.into());
    }
    let (mut bad, mut out) = (false, vec![]);
    for main in &list {
        let (mut changed, mut fixed) = (Texts::new(), 0);
        let (files, errs) = loop {
            let (files, errs) = lint(main, &changed, &skip).unwrap_or_else(|e| crate::die(e));
            // removing one variable can leave another one unused
            if fix && errs.is_empty() && fixed < 10_000 {
                let mine: Vec<&Diag> = files.warns.iter().filter(|d| d.code.starts_with("FDG21")).collect();
                let (new, n) = apply(&files, &mine, &changed);
                if n > 0 {
                    (changed, fixed) = (new, fixed + n);
                    continue;
                }
            }
            break (files, errs);
        };
        for (f, text) in &changed {
            std::fs::write(f, text).unwrap_or_else(|e| crate::die(format!("cannot write {f}: {e}")));
        }
        let note = if fix { format!(",\"fixed\":{fixed}") } else { String::new() };
        let found = !errs.is_empty() || !files.warns.is_empty();
        bad |= found;
        let one = if errs.is_empty() {
            format!("{{\"ok\":{},\"file\":{}{note}{}}}", !found, esc(main), diag::warnings(&files))
        } else {
            diag::report(&files, &errs)
        };
        if found || fixed > 0 || list.len() == 1 {
            out.push(one);
        }
    }
    if list.len() == 1 {
        println!("{}", out[0]);
    } else {
        println!("{{\"ok\":{},\"checked\":{},\"programs\":[{}]}}", !bad, list.len(), out.join(","));
    }
    bad as i32
}
