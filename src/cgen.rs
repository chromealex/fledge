//! Release backend: lowers the checked program to C, one temporary per step so
//! evaluation order stays left to right, and lets clang/gcc -O3 optimise it.
use crate::ast::*;
use crate::cache;
use crate::fast::{self, appended, chain, fresh_text, growing, only_reads, scalar, unroll, Facts, Sure};
use crate::own::{self, Keep, Target};
use std::collections::HashSet;
use std::fmt::Write;

/// A callback signature in a closed program may have several lifted wrappers
/// which all forward to the same function without captures. Keep evaluating
/// the callee and its arguments, then call a representative wrapper directly.
fn single_targets(p: &Prog) -> std::collections::HashMap<Ty, usize> {
    use crate::lint::{walk, Node};
    let mut found = std::collections::HashMap::<Ty, Option<(usize, usize)>>::new();
    if !p.globals.is_empty() || p.funcs.iter().any(|f| f.may(has::CONC) || f.ext.as_ref().is_some_and(|x| {
        p.std_at(f.sp) != Some("math") || !(crate::inline::libm(x) || crate::inline::pure(x))
    })) { return Default::default(); }
    for f in &p.funcs {
        walk(&f.body, &mut |node| {
            let Node::Expr(x) = node else { return };
            let EK::Closure(id, caps) = &x.k else { return };
            let Ty::Fn(ps, r) = &x.ty else { return };
            let wrapper = &p.funcs[*id];
            let forward = (|| {
                if !caps.is_empty() || !wrapper.env.off.is_empty() || wrapper.nparams != ps.len() + 1 { return None; }
                let [s] = wrapper.body.as_slice() else { return None };
                let SK::Return(Some(e)) = &s.k else { return None };
                let EK::Call(_, _, args, Callee::User(target)) = &e.k else { return None };
                let to = &p.funcs[*target];
                if to.ext.is_some() || to.ret_ty != **r || to.locals[..to.nparams] != ps[..] || args.len() != ps.len() { return None; }
                args.iter().enumerate().all(|(i, a)| matches!(a.k, EK::Var(_, j) if j == i + 1)).then_some((*target, *id))
            })();
            found.entry(x.ty.clone()).and_modify(|old| {
                if old.map(|t| t.0) != forward.map(|t| t.0) { *old = None; }
            }).or_insert(forward);
        });
    }
    found.into_iter().filter_map(|(ty, pair)| Some((ty, pair?.1))).collect()
}

/// A single, private root held across iterations. The other non-scalar
/// locals in the loop may only be read independently of that root.
struct Region {
    at: usize,
    temporary: HashSet<usize>,
    types: Vec<Ty>,
}

/// Is there such a region in the program? It needs its calls as they are written (src/splice.rs).
pub fn has_private_region(p: &Prog) -> bool {
    let direct = if p.funcs.len() < 512 { single_targets(p) } else { Default::default() };
    !direct.is_empty() && private_region(p, &Facts::unlent(p).closed_calls(p, true), &direct).is_some()
}
fn private_region(p: &Prog, facts: &Facts, direct: &std::collections::HashMap<Ty, usize>) -> Option<Region> {
    use crate::lint::{walk, Node};
    let number = |ty: &Ty| scalar(ty) && *ty != Ty::Ptr;
    let mut result = None;
    for (i, f) in p.funcs.iter().enumerate() {
        if !facts.tidy[i] || !number(&f.ret_ty) || !f.env.off.is_empty() || !f.locals[..f.nparams].iter().all(number) {
            continue;
        }
        let [before @ .., stmt, last] = &f.body[..] else { continue };
        let SK::For(_, _, lo, hi, body, _) = &stmt.k else { continue };
        let simple = |e: &Expr| matches!(e.k, EK::Int(_) | EK::Var(..)) && number(&e.ty);
        if !simple(lo) || !simple(hi) || !matches!(last.k, SK::Return(Some(_))) { continue; }
        if before.iter().any(|s| !matches!(s.k, SK::Let(..))) || facts.cleans(None, body) { continue; }
        let outer: HashSet<_> = before.iter().flat_map(fast::declares).collect();
        let mut valid = true;
        let mut readonly = HashSet::new();
        let mut passed = HashSet::new();
        let mut roots = HashSet::new();
        walk(body, &mut |node| match node {
            Node::Stmt(s) => match &s.k {
                SK::Let(..) | SK::Expr(_) | SK::Assert(_) => {}
                SK::Assign(l, ..) if matches!(l.k, EK::Var(..)) && number(&l.ty) => {}
                _ => valid = false,
            },
            Node::Expr(x) => match &x.k {
                EK::Call(_, _, args, Callee::User(id)) => {
                    for (k, arg) in args.iter().enumerate() {
                        passed.insert(arg as *const Expr);
                        if facts.links.sums[*id].reads_alone(k) { readonly.insert(arg as *const Expr); }
                    }
                }
                EK::Closure(..) | EK::CallFn(..) => valid = false,
                EK::Var(_, id) if outer.contains(id) && !number(&x.ty) && !readonly.contains(&(x as *const Expr)) => {
                    if !passed.contains(&(x as *const Expr)) { valid = false; }
                    roots.insert(*id);
                }
                _ => {}
            },
            Node::Name(_) => {}
        });
        if !valid || roots.len() != 1 { continue; }
        let root = *roots.iter().next()?;
        let Ty::Struct(_) = f.locals[root] else { continue };
        // The root has no external data or earlier aliases.
        let Some(pos) = before.iter().position(|s| matches!(s.k, SK::Let(.., j) if j == root)) else { continue };
        let SK::Let(.., init, _) = &before[pos].k else { continue };
        match &init.k {
            EK::Call(_, _, args, Callee::User(k)) if p.funcs[*k].ext.is_none() && args.iter().all(simple) => {}
            EK::Struct(_, fields) if fields.iter().all(|v| simple(&v.val) || match &v.val.k {
                EK::Variant(_, _, args) => args.is_empty(),
                EK::Closure(_, caps) => caps.is_empty(),
                _ => false,
            }) => {}
            _ => continue,
        }
        walk(&before[pos + 1..], &mut |n| {
            if let Node::Expr(e) = n {
                if matches!(e.k, EK::Var(_, j) if j == root) { valid = false; }
            }
        });
        let mut types = vec![f.locals[root].clone()];
        let mut at = 0;
        while valid && at < types.len() {
            let fields = match types[at] {
                Ty::Struct(s) if !p.structs[s].value => &p.structs[s].tys,
                Ty::Enum(e, 0) if !p.enums[e].value => {
                    let [some, none] = &p.enums[e].variants[..] else { valid = false; break };
                    if !none.tys.is_empty() || !matches!(&some.tys[..], [Ty::Struct(_)]) { valid = false; break; }
                    &some.tys
                }
                _ => { valid = false; break; }
            };
            for ty in fields {
                if number(ty) || p.is_value(ty) || direct.contains_key(ty) || types.contains(ty) { continue; }
                types.push(ty.clone());
            }
            at += 1;
        }
        if !valid || types.len() > 16 || !types.iter().any(|t| matches!(t, Ty::Enum(..))) { continue; }
        // The other locals must not carry an alias of the protected types.
        let mut pending: Vec<_> = outer.iter().filter(|&&id| id != root).map(|&id| f.locals[id].clone()).collect();
        let mut seen = HashSet::new();
        while let Some(t) = pending.pop() {
            if number(&t) || p.is_value(&t) || !seen.insert(t.clone()) { continue; }
            if types.contains(&t) { valid = false; break; }
            match t {
                Ty::Struct(s) => pending.extend(p.structs[s].tys.iter().cloned()),
                Ty::Enum(e, 0) => pending.extend(p.enums[e].variants.iter().flat_map(|v| v.tys.iter().cloned())),
                Ty::Arr(t) => pending.push(*t),
                _ => { valid = false; break; }
            }
        }
        if !valid { continue; }
        if result.is_some() { return None; }
        let temporary = temporary_boxes(p, &types);
        result = Some(Region { at: stmt as *const Stmt as usize, temporary, types });
    }
    if result.is_some() && p.funcs.iter().enumerate().any(|(i, f)| {
        if f.ext.is_some() || f.is_test { return false; }
        let plan = own::plan(p, facts, f, i);
        !plan.loops.is_empty() || plan.takes
    }) { return None; }
    let g = result.as_ref()?;
    // A copy may allocate a record without a struct expression.
    let mut valid = true;
    for f in &p.funcs {
        walk(&f.body, &mut |node| {
            if let Node::Expr(x) = node {
                if matches!(x.k, EK::Call(_, _, _, Callee::Builtin(B::Copy))) { valid = false; }
            }
        });
    }
    if !valid { return None; }
    // The owner accepts and returns only scalars and has its own mark.
    // Stop at that boundary, but rule out recursive or indirect re-entry.
    let owner = p.funcs.iter().position(|f| f.body.iter().any(|s| s as *const Stmt as usize == g.at))?;
    let mut callers = vec![vec![]; p.funcs.len()];
    let mut indirect = HashSet::new();
    for (i, f) in p.funcs.iter().enumerate() {
        walk(&f.body, &mut |node| {
            let Node::Expr(x) = node else { return };
            match &x.k {
                EK::Closure(k, _) | EK::Func(k) => { indirect.insert(*k); }
                EK::Call(_, _, _, Callee::User(k)) => callers[*k].push(i),
                _ => {}
            }
        });
    }
    let mut todo = vec![owner];
    let mut visited = HashSet::new();
    while let Some(k) = todo.pop() {
        if !visited.insert(k) { continue; }
        if indirect.contains(&k) || callers[k].contains(&owner) { return None; }
        todo.extend(callers[k].iter().copied());
    }
    // Preserve the work of earlier marks. A constructor in a function
    // with an existing cleanup must not escape to an older arena.
    let mut todo = vec![];
    let mut inspect = |node| {
        let Node::Expr(x) = node else { return };
        match &x.k {
            EK::Struct(..) | EK::Variant(..) if g.keeps(x) => valid = false,
            EK::Call(_, _, _, Callee::User(k)) => todo.push(*k),
            EK::CallFn(..) | EK::Func(..) => valid = false,
            EK::Call(_, _, args, _) if args.iter().any(|a| matches!(a.ty, Ty::Fn(..))) => valid = false,
            _ => {}
        }
    };
    for (i, f) in p.funcs.iter().enumerate() {
        let owner = f.body.iter().any(|s| s as *const Stmt as usize == g.at);
        if facts.tidy[i] && !owner {
            walk(&f.body, &mut inspect);
        } else {
            walk(&f.body, &mut |n| {
                let Node::Stmt(s) = n else { return };
                let (cond, body) = match &s.k {
                    SK::While(c, body) => (Some(c), body),
                    SK::For(_, _, _, _, body, _) | SK::Each(_, _, _, body, _) => (None, body),
                    _ => return,
                };
                if facts.cleans(cond, body) {
                    if let Some(c) = cond { crate::lint::each(c, &mut inspect); }
                    walk(body, &mut inspect);
                }
            });
        }
    }
    let mut seen = HashSet::new();
    while let Some(k) = todo.pop() {
        if k == owner || !seen.insert(k) { continue; }
        walk(&p.funcs[k].body, &mut |node| {
            let Node::Expr(x) = node else { return };
            match &x.k {
                EK::Struct(..) | EK::Variant(..) if g.keeps(x) => valid = false,
                EK::Call(_, _, _, Callee::User(k)) => todo.push(*k),
                EK::CallFn(..) | EK::Func(..) => valid = false,
                EK::Call(_, _, args, _) if args.iter().any(|a| matches!(a.ty, Ty::Fn(..))) => valid = false,
                _ => {}
            }
        });
    }
    if !valid { return None; }
    result
}

impl Region {
    fn keeps(&self, x: &Expr) -> bool {
        self.types.contains(&x.ty) && !self.temporary.contains(&(x as *const Expr as usize))
    }
}

/// Track the immutable variant box separately from the mutable record
/// it contains. The record itself always goes in the enclosing arena.
/// An unknown use keeps the box too. Local variables, arguments and
/// results propagate that requirement back to every constructor.
fn temporary_boxes(p: &Prog, types: &[Ty]) -> HashSet<usize> {
    use crate::lint::{walk, Node};
    use std::collections::HashMap;
    #[derive(PartialEq, Eq, Clone, Copy, Hash)]
    enum Use { Read, Local(usize, usize), Result(usize), Box(usize), Keep }
    let mut incoming = HashMap::<Use, Vec<Use>>::new();
    let mut boxes = HashSet::new();
    let key = |x: &Expr| x as *const Expr as usize;
    for (i, f) in p.funcs.iter().enumerate() {
        let mut uses = HashMap::<usize, Use>::new();
        walk(&f.body, &mut |node| {
            match node {
                Node::Stmt(s) => match &s.k {
                    SK::Let(.., x, j) | SK::Assign(Expr { k: EK::Var(_, j), .. }, None, x) => {
                        uses.insert(key(x), Use::Local(i, *j));
                    }
                    SK::Match(m) => { uses.insert(key(&m.on), Use::Read); }
                    SK::Return(Some(x)) => { uses.insert(key(x), Use::Result(i)); }
                    _ => {}
                },
                Node::Expr(x) => {
                    match &x.k {
                        EK::Call(_, _, args, Callee::User(j)) if p.funcs[*j].ext.is_none() => {
                            for (n, arg) in args.iter().enumerate() {
                                uses.insert(key(arg), Use::Local(*j, n));
                            }
                        }
                        EK::Closure(j, _) | EK::Func(j) => {
                            incoming.entry(Use::Keep).or_default().push(Use::Result(*j));
                        }
                        EK::Match(m) => { uses.insert(key(&m.on), Use::Read); }
                        EK::Bin(Op::Eq | Op::Ne, a, b) => {
                            uses.insert(key(a), Use::Read);
                            uses.insert(key(b), Use::Read);
                        }
                        _ => {}
                    }
                    if !matches!(x.ty, Ty::Enum(..)) || !types.contains(&x.ty) { return; }
                    let src = match &x.k {
                        EK::Var(_, n) => Use::Local(i, *n),
                        EK::Call(_, _, _, Callee::User(j)) => Use::Result(*j),
                        EK::Variant(_, _, args) if !args.is_empty() => {
                            boxes.insert(key(x));
                            Use::Box(key(x))
                        }
                        _ => return,
                    };
                    let dst = uses.get(&key(x)).copied().unwrap_or(Use::Keep);
                    incoming.entry(dst).or_default().push(src);
                }
                Node::Name(_) => {}
            }
        });
    }
    let mut todo = vec![Use::Keep];
    while let Some(next) = todo.pop() {
        if let Use::Box(k) = next { boxes.remove(&k); }
        if let Some(preds) = incoming.remove(&next) { todo.extend(preds); }
    }
    boxes
}

pub struct C<'a> {
    graph: &'a Option<Region>,
    direct: &'a std::collections::HashMap<Ty, usize>,
    pub(crate) p: &'a Prog,
    pub o: String,
    pub n: usize,
    /// functions passed to `sort_by`
    less: Vec<usize>,
    pub facts: &'a Facts,
    /// C functions made for inline functions; they stand before the others
    pub top: String,
    /// true while one of these is made
    pub part: bool,
    /// of the current function: types of its variables, and the ones that hold a growing text
    pub locals: &'a [Ty],
    pub grow: HashSet<usize>,
    /// arrays whose length and address are in locals l{n} and d{n}, see `read_heads`
    pub heads: Vec<(String, usize)>,
    sure: Sure,
    /// right sides of `v += k` that cannot overflow in this copy of a loop: see fast::counters
    unchecked: HashSet<*const Expr>,
    /// the current function, and the end of the name that calls to itself use
    next: (usize, String),
    /// type of what the current function returns, if it frees what it made
    tidy: Option<&'a Ty>,
    /// Ends the region of a `tidy` function, in a program with `delete` (src/delete.rs)
    region_out: String,
    /// The same for the loops around the current statement, outermost first
    regions: Vec<String>,
    /// map lookup that `m[k] = ...` can use again: variables of the map and key, and the address of the value
    found: Option<(usize, usize, String)>,
    /// Map argument to has, the next guarded read, and the number of the pointer.
    probe: Option<(*const Expr, *const Expr, usize)>,
    /// the loops around the current statement: a label after each, and whether it is used
    loops: Vec<(usize, bool)>,
    /// inside a C `switch` of the innermost loop, where `break` would leave only the switch
    in_switch: bool,
    /// the place for the next struct literal, in a block made for all items of an array literal
    slot: Option<String>,
    /// a struct variable whose fields are in C locals now (see cache.rs), with field and local
    cached: Option<(usize, Vec<(usize, String)>)>,
    /// inside a loop that has such a plan, where inner loops get none
    caching: bool,
    /// loops of the current function that keep values in older data, see own.rs
    keep: Keep,
    /// Only standalone calls can make temporary data in this recursive function.
    call_arenas: bool,
    /// for the next struct, array or enum literal: the saved arena (`{n}`) it is made in
    keep_to: Option<Target>,
    /// the array that comes next lies on the stack: the variable of its `let` (`Keep::stack`)
    here: Option<usize>,
    /// the keep loops around the current statement, outermost first
    sides: Vec<usize>,
    /// C names of the functions
    names: &'a [String],
    /// functions that `widen` may make a second copy of, by number; empty without `--wide`
    wide: &'a [bool],
    /// of the current function: 1 + number of its file, and the line before that file; see `ln`
    base: (usize, usize),
    /// the first lines of the files, as in `Prog::files`
    starts: &'a [usize],
    /// a debug build (src/debuginfo.rs)
    dbg: Option<&'a crate::debuginfo::Debug>,
    /// keep the calls for stack traces of runtime errors (spec/debugging.md)
    trace: bool,
}

/// The C of a release build: the program in several units that clang compiles in parallel, and that a
/// cache can keep apart. Each starts with the runtime; their shared state is in the runtime unit (TN_UNIT_RT).
/// With `one`, a single unit that holds everything, for `--emit-c`.
pub struct Units {
    /// Each without the start it shares with others, see `start_of`.
    pub units: Vec<String>,
    /// The start of every unit of the program (not of the unit of standard module C), which depends only on the
    /// runtime and the modules used: clang can read it once, as a precompiled header. Kept once: with the runtime
    /// in each text, the 5400 units of a program of 1M lines took 2.6 GB. Empty with `one`.
    pub start: String,
    /// for `--lib`: the C header
    pub header: String,
    /// how many of `units` hold the program's own code
    pub parts: usize,
}
impl Units {
    /// What comes before `units[i]` in its C file.
    pub fn start_of(&self, i: usize) -> &str {
        if i < self.parts { &self.start } else { "" }
    }
}

/// The start of every unit, and the pieces of C that define the types and C names of the program. A unit of a
/// large program uses few of them, so each gets only those it names (and those these name): the C to compile
/// stays proportional to the unit, and a unit does not change when a type it does not use changes.
struct Head {
    start: String,
    /// in the order they must come: the names each defines, and its text
    pieces: Vec<(Vec<String>, String)>,
}
impl Head {
    fn add(&mut self, names: Vec<String>, text: String) {
        self.pieces.push((names, text));
    }
    /// All pieces, for a program in one unit.
    fn all(&self) -> String {
        self.pieces.iter().map(|p| p.1.as_str()).collect()
    }
}
/// Which pieces of a Head each name needs, and which pieces each piece needs.
struct Needs {
    by_name: std::collections::HashMap<String, Vec<usize>>,
    deps: Vec<Vec<usize>>,
}
impl Needs {
    fn new(h: &Head) -> Needs {
        let mut by_name: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
        for (i, (names, _)) in h.pieces.iter().enumerate() {
            for n in names {
                by_name.entry(n.clone()).or_default().push(i);
            }
        }
        let mut n = Needs { by_name, deps: vec![] };
        n.deps = h.pieces.iter().enumerate().map(|(i, p)| n.named(&p.1).filter(|j| *j != i).collect()).collect();
        n
    }
    fn named<'a>(&'a self, text: &'a str) -> impl Iterator<Item = usize> + 'a {
        words(text).filter_map(|w| self.by_name.get(w)).flatten().copied()
    }
    /// The pieces that `text` needs, in their order.
    fn pieces(&self, h: &Head, text: &str) -> String {
        let mut want = vec![false; h.pieces.len()];
        let mut todo: Vec<usize> = self.named(text).collect();
        while let Some(i) = todo.pop() {
            if !want[i] {
                want[i] = true;
                todo.extend(&self.deps[i]);
            }
        }
        h.pieces.iter().zip(want).filter(|x| x.1).map(|(p, _)| p.1.as_str()).collect()
    }
}
/// The words of C text.
fn words(t: &str) -> impl Iterator<Item = &str> {
    t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
}

/// Before a function with arrays on the stack that a recursive one reaches.
const NOT_INLINE: &str = "__attribute__((noinline)) ";
/// Marks where a function definition begins; becomes `static ` when no other unit calls it.
pub const DEF: char = '\u{1}';

/// `std`: C code of the standard modules the program uses; it goes to a unit of its own.
pub fn emit(p: &Prog, runtime: &str, std: &str, one: bool) -> Units {
    emit_with(p, runtime, std, one, None, false, None)
}

/// The runtime for the units of a program built with `--shared-runtime` (TN_EXT in runtime.c): each function marked
/// `TN` keeps its line up to its parameters, as a declaration; its body is in the runtime library. The runtime is
/// written so: a definition starts at the start of a line and has `{` on that line, and a body of more than that
/// line ends with a line `}`. Functions marked `TN_INLINE`, and static ones, stay whole.
pub fn runtime_decls(rt: &str) -> String {
    let mut o = String::with_capacity(rt.len());
    let mut lines = rt.lines();
    while let Some(l) = lines.next() {
        if let Some(end) = tn_head(l) {
            o.push_str(&l[..end]);
            o.push_str(";\n");
            let code = l.split(" //").next().unwrap_or(l).trim_end();
            if !code.ends_with('}') {
                for x in lines.by_ref() {
                    if x == "}" {
                        break;
                    }
                }
            }
            continue;
        }
        o.push_str(l);
        o.push('\n');
    }
    o
}

/// For a line that starts the definition of a function marked `TN`: where its parameters end.
fn tn_head(l: &str) -> Option<usize> {
    if l.is_empty() || l.starts_with(|c: char| c.is_whitespace() || "#/}".contains(c)) {
        return None;
    }
    let mut at = l.match_indices("TN ").map(|(i, _)| i).find(|&i| i == 0 || matches!(l.as_bytes()[i - 1], b' ' | b')'))? + 3;
    // `TN __attribute__((noinline)) int f(...) {`: the parameters are the first group after the attributes
    loop {
        let open = at + l[at..].find('(')?;
        let mut depth = 0;
        let mut end = None;
        for (k, c) in l[open..].char_indices() {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            if depth == 0 {
                end = Some(open + k + 1);
                break;
            }
        }
        let end = end?;
        if l[..open].trim_end().ends_with("__attribute__") {
            at = end;
            continue;
        }
        return l[end..].trim_start().starts_with('{').then_some(end);
    }
}

fn wide_member(t: &Ty) -> &'static str {
    if t.is_128() { " TN_WIDE_MEMBER" } else { "" }
}

/// The top of a program in one file of C (`--emit-c`). People compile it with flags of their own: a * b + c must have
/// two roundings there too, as with the -ffp-contract=off of our builds.
const ONE_FILE: &str = "#define TN_ONE
#if defined(__clang__)
#pragma STDC FP_CONTRACT OFF
#elif defined(__GNUC__)
#pragma GCC optimize(\"fp-contract=off\") // gcc ignores the standard one
#pragma GCC optimize(\"no-ipa-bit-cp\") // gcc 15 and 16 lose arguments there
#if defined(_WIN32) && !defined(__OPTIMIZE__)
#define TN_NO_AVX2 // 32-byte values on a stack aligned to 16 crash (gcc bug 54412); our builds have UNALIGNED
#endif
#endif
";

/// The same, for a debug build when `dbg` is given.
/// With `trace`, runtime errors list the calls that led to them.
/// `lib`: a library for C hosts (src/export.rs): no `main`, and a unit with the exported functions.
#[allow(clippy::too_many_arguments)]
pub fn emit_with<'a>(p: &'a Prog, runtime: &str, std: &str, one: bool, dbg: Option<&'a crate::debuginfo::Debug>, trace: bool, lib: Option<(&crate::export::Lib, &str)>) -> Units {
    let (mut facts, names, starts) = (Facts::new(p).closed_calls(p, lib.is_none()), names(p), starts(p));
    // one for each thread: functions and units are made on all cores for a large program
    let closed = lib.is_none() && dbg.is_none() && !trace && p.attrs.is_empty() && p.native.js.is_empty() && p.funcs.len() < 512;
    let direct = if closed { single_targets(p) } else { Default::default() };
    let mut graph = if direct.is_empty() { None } else { private_region(p, &facts, &direct) };
    if graph.is_none() && !direct.is_empty() && facts.lent.iter().any(|l| !l.types.is_empty()) {
        // the graph pass comes first where a loop could also keep what a function links in as it is (`Facts::lent`)
        let plain = Facts::unlent(p).closed_calls(p, true);
        graph = private_region(p, &plain, &direct);
        if graph.is_some() { facts = plain; }
    }
    // Only specialise calls and coalesce units when the graph pass applies.
    let direct = if graph.is_some() { direct } else { Default::default() };
    let new_c = || C {
        graph: &graph,
        direct: &direct,
        p,
        o: String::new(),
        n: 0,
        less: vec![],
        facts: &facts,
        top: String::new(),
        part: false,
        locals: &[],
        grow: HashSet::new(),
        heads: vec![],
        next: (0, String::new()),
        sure: Sure::new(),
        unchecked: HashSet::new(),
        tidy: None,
        region_out: String::new(),
        regions: vec![],
        found: None,
        probe: None,
        loops: vec![],
        in_switch: false,
        slot: None,
        cached: None,
        caching: false,
        keep: Keep::default(),
        call_arenas: false,
        keep_to: None,
        here: None,
        sides: vec![],
        names: &names,
        wide: &[],
        base: (0, 0),
        starts: &starts,
        dbg,
        trace,
    };
    let c = new_c();
    // the C of standard modules that units may inline, see inline.rs
    let head = if one { c.front(ONE_FILE, &format!("{runtime}\n{}", crate::inline::private(std))) } else { c.front("#define TN_UNIT\n", &format!("{runtime}\n{}", crate::inline::copies(p))) };
    let needs = Needs::new(&head);
    let fs: Vec<usize> = (0..p.funcs.len()).filter(|i| !p.funcs[*i].is_test).collect();
    // what each function costs, measured in C, to cut the program into units of about the same size; and the
    // functions its C names
    let many = fs.len() >= 1000;
    let by_name: std::collections::HashMap<String, usize> = fs.iter().map(|i| (c.names[*i].clone(), *i)).collect();
    let (sizes, names_of): (Vec<usize>, Vec<Vec<usize>>) = crate::modules::parallel_with(fs.chunks(64).collect(), many, new_c, |c, part| {
        part.iter()
            .map(|i| {
                c.reset();
                c.func(*i);
                // c.less: comparisons, called through wrappers less_f_...
                let named = idents(&c.top).chain(idents(&c.o)).filter_map(|x| by_name.get(x).copied()).chain(c.less.iter().copied()).collect();
                (c.o.len() + c.top.len(), named)
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .unzip();
    // A program keeps only the functions main reaches: those of a module it uses but does not call would otherwise
    // be compiled, and could make the program one more unit, whose functions the linker cannot see through. `fledge
    // check` has checked all of them. Libraries, debug builds and programs with attributes (@export) keep all.
    let all = fs.clone();
    let (fs, sizes) = if lib.is_none() && dbg.is_none() && p.attrs.is_empty() && p.native.js.is_empty() {
        let mut at = vec![usize::MAX; p.funcs.len()];
        fs.iter().enumerate().for_each(|(k, i)| at[*i] = k);
        let mut live = vec![false; p.funcs.len()];
        // main, and what the C before the functions names (the same in every unit)
        let mut todo: Vec<usize> = p.funcs.iter().position(|f| f.name == "main" && !f.is_test).into_iter().collect();
        todo.extend(idents(&head.start).chain(head.pieces.iter().flat_map(|(_, t)| idents(t))).filter_map(|x| by_name.get(x).copied()));
        while let Some(i) = todo.pop() {
            if !std::mem::replace(&mut live[i], true) && at[i] != usize::MAX {
                todo.extend(&names_of[at[i]]);
            }
        }
        fs.iter().zip(&sizes).filter(|(i, _)| live[**i]).map(|(i, s)| (*i, *s)).unzip()
    } else {
        (fs, sizes)
    };
    // functions that --wide may compile for AVX2 as well
    let wide = if wide() && dbg.is_none() && !trace { widened(p, &names_of, &all) } else { vec![] };
    let new_c = || C { wide: &wide, ..new_c() };
    // Retain cross-function optimisation on small closed programs with
    // indirect calls. Bound the total C body size and keep large builds split.
    let together = !direct.is_empty() && sizes.iter().sum::<usize>() <= 128 * 1024;
    let groups = if one || together { vec![fs.clone()] } else { group(p, &fs, &sizes) };
    let main = if lib.is_some() { usize::MAX } else { p.funcs.iter().position(|f| f.name == "main" && !f.is_test).unwrap() };
    let by_name: std::collections::HashMap<String, usize> = fs.iter().map(|i| (c.names[*i].clone(), *i)).collect();
    let mut home = vec![usize::MAX; p.funcs.len()];
    for (u, g) in groups.iter().enumerate() {
        for i in g {
            home[*i] = u;
        }
    }
    // small functions of standard modules that each unit gets a copy of, see inline.rs
    let mut at = vec![usize::MAX; p.funcs.len()];
    fs.iter().enumerate().for_each(|(k, i)| at[*i] = k);
    let of_std = crate::inline::in_std(p);
    let small: Vec<bool> = (0..p.funcs.len()).map(|i| at[i] != usize::MAX && crate::inline::copied(p, &of_std, i, sizes[at[i]])).collect();
    let made = crate::modules::parallel_with(groups.iter().enumerate().collect(), many, new_c, |c, (u, g)| {
        c.reset();
        for i in g {
            c.func(*i);
        }
        let mut mine = HashSet::new();
        let mut seen = 0;
        while seen < c.o.len() {
            let new: Vec<usize> = idents(&c.o[seen..]).filter_map(|x| by_name.get(x).copied()).filter(|j| small[*j] && home[*j] != u && !mine.contains(j)).collect();
            seen = c.o.len();
            for j in new {
                if mine.insert(j) {
                    c.func(j);
                }
            }
        }
        if g.contains(&main) {
            let mut files = String::new();
            if !p.files.is_empty() {
                // in a unit of its own (the last one), as it changes with every line added
                let _ = writeln!(c.o, "{} const char tn_prog_files[]{};", if one { "static" } else { "extern" }, if one { format!(" = {{ {}0 }}", c_str(&p.files)) } else { String::new() });
                files = "tn_set_files(tn_prog_files); ".into();
            }
            if let Some(caps) = &p.caps {
                // what the program may do (spec/permissions.md), before any of its code runs
                files += &format!("tn_caps_set((const char[]){{ {}0 }}); ", c_str(caps));
            }
            if c.trace {
                let names = crate::trace_names(p);
                let _ = writeln!(c.o, "static const char tn_prog_names[] = {{ {}0 }};", c_str(&names));
                files += "tn_set_trace(tn_prog_names); ";
            }
            if c.dbg.is_some() && p.has_delete() {
                files += &format!("tn_del_delay({}); ", crate::delete::DELAY);
            }
            if c.dbg.is_some() {
                c.o.push_str(crate::debuginfo::NOWHERE);
            }
            let _ = writeln!(c.o, "int main(int argc, char **argv) {{ tn_init(); {files}tn_set_args(argc, argv); {}(); return tn_finish(); }}", c.names[main]);
            // functions for JavaScript (spec/interop.md), only in builds for the browser
            let exp: Vec<String> = p.attrs.iter().filter(|a| a.name == "export").filter_map(|a| {
                let i = p.funcs.iter().position(|f| f.sp == a.on && f.ext.is_none())?;
                let f = &p.funcs[i];
                let name = a.args.first().cloned().unwrap_or_else(|| f.name.clone());
                let ps: Vec<String> = (0..f.nparams).map(|k| format!("{} a{k}", c.ty(&f.locals[k]))).collect();
                let args: Vec<String> = (0..f.nparams).map(|k| format!("a{k}")).collect();
                let ret = if f.ret_ty == Ty::Void { "void".to_string() } else { c.ty(&f.ret_ty) };
                let call = format!("{}({})", c.names[i], args.join(", "));
                let body = if f.ret_ty == Ty::Void { format!("{call};") } else { format!("return {call};") };
                Some(format!("__attribute__((export_name(\"{name}\"))) {ret} fledge_export_{name}({}) {{ {body} }}", if ps.is_empty() { "void".into() } else { ps.join(", ") }))
            }).collect();
            if !exp.is_empty() {
                let _ = writeln!(c.o, "#ifdef TN_JS\n{}\n#endif", exp.join("\n"));
            }
        }
        c.less.sort();
        c.less.dedup();
        // the runtime calls them with raw bits, so each gets a wrapper with that signature
        let mut w = String::new();
        for i in &c.less {
            let l = &p.funcs[*i].locals;
            let _ = writeln!(w, "static uint8_t less_{0}(int64_t a, int64_t b) {{ return {0}(({1})a, ({2})b); }}", c.names[*i], c.ty(&l[0]), c.ty(&l[1]));
        }
        (w + &c.top + &c.o, mine)
    });
    let (mut texts, mut copies): (Vec<String>, Vec<HashSet<usize>>) = made.into_iter().unzip();
    let mut header = String::new();
    if let Some((lib, stem)) = lib {
        // the exported functions: a unit of their own, which uses the functions of the others
        let ity = |t: &Ty| c.ty(t);
        let bodies = bodies(&texts);
        let light = |i: usize| crate::export::light(i, &bodies, &by_name);
        let (h, x) = crate::export::emit(p, &c.names, &ity, lib, stem, &light);
        header = h;
        if one {
            if !p.files.is_empty() {
                let _ = writeln!(texts[0], "const char tn_prog_files[] = {{ {}0 }};", c_str(&p.files));
            }
            texts[0].push_str(&x);
        } else {
            texts.push(x);
            copies.push(HashSet::new());
        }
    }
    // which units use each function
    let used: Vec<Vec<usize>> = crate::modules::parallel(texts.iter().collect(), many, |t| idents(t).filter_map(|x| by_name.get(x).copied()).collect());
    let mut shared = vec![false; p.funcs.len()];
    for (u, l) in used.iter().enumerate() {
        for i in l {
            shared[*i] |= home[*i] != u && !copies[u].contains(i);
        }
    }
    let parts = texts.len();
    let mut units = crate::modules::parallel_with(texts.into_iter().zip(used).zip(copies).collect(), many, new_c, |c, ((t, mut l), mine)| {
            l.sort();
            l.dedup();
            let mut u = String::new();
            let open = |i: usize| shared[i] && !mine.contains(&i);
            for i in l {
                let s = c.sig(i, &p.funcs[i]);
                let _ = writeln!(u, "{}{s};", if open(i) { "" } else { "static " });
            }
            // a definition is marked with DEF, its function number, DEF
            let mut parts = t.split(DEF);
            u.push_str(parts.next().unwrap());
            while let (Some(i), Some(rest)) = (parts.next(), parts.next()) {
                let i = i.parse::<usize>().unwrap();
                if !open(i) {
                    u.push_str("static ");
                    if dbg.is_none() && !trace && (lib.is_none() && enum_reader(p, &p.funcs[i], sizes[at[i]]) || leaf(rest)) && !rest.starts_with(NOT_INLINE) {
                        u.push_str("inline ");
                    }
                }
                u.push_str(rest);
            }
            if one { format!("{}{}{u}", head.start, head.all()) } else if dbg.is_some() { head.all() + &u } else { needs.pieces(&head, &u) + &u }
        });
    if !p.files.is_empty() && !one {
        units.push(format!("const char tn_prog_files[] = {{ {}0 }};\n", c_str(&p.files)));
    }
    if !std.is_empty() && !one {
        units.push(format!("#define TN_UNIT\n#define FDG_HOME\n{runtime}\n{std}"));
    }
    let start = if one { String::new() } else { head.start };
    Units { units, start, header, parts }
}

/// `build --release --wide`: on x86-64, functions with loops that C compilers make vector code of stand twice, the second
/// time for AVX2, and the program takes the one for its processor (`widen`). Set once, before anything is compiled.
pub static WIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn wide() -> bool {
    WIDE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Where `--wide` makes a second copy of a function: x86-64 without AVX2 in every processor it is compiled for.
const WIDE_C: &str = "defined(__x86_64__) && !defined(__AVX2__) && !defined(TN_NO_AVX2)";

/// The functions that `--wide` may compile for AVX2 too: C passes vectors of 32 bytes in other places there, so none
/// that calls, itself or further down, a function that takes or gives one.
fn widened(p: &Prog, names_of: &[Vec<usize>], fs: &[usize]) -> Vec<bool> {
    fn has(p: &Prog, t: &Ty) -> bool {
        let Ty::Struct(s) = t else { return false };
        let st = &p.structs[*s];
        st.value && (p.std_at(st.sp) == Some("simd") && st.tys.len() * if matches!(st.tys[0], Ty::Float | Ty::Long) { 8 } else { 4 } > 16 && st.tys[0] != Ty::U8 || st.tys.iter().any(|t| has(p, t)))
    }
    let mut ok = vec![false; p.funcs.len()];
    let mut callers = vec![vec![]; p.funcs.len()];
    for (i, named) in fs.iter().zip(names_of) {
        ok[*i] = p.funcs[*i].ext.is_none();
        named.iter().for_each(|j| callers[*j].push(*i));
    }
    let mut todo: Vec<usize> = fs.iter().copied().filter(|i| {
        let f = &p.funcs[*i];
        has(p, &f.ret_ty) || f.locals[..f.nparams].iter().any(|t| has(p, t))
    }).collect();
    let mut seen = vec![false; p.funcs.len()];
    while let Some(i) = todo.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            ok[i] = false;
            todo.extend(&callers[i]);
        }
    }
    ok
}

/// A small fixed triangle of pairs. Unrolling its outer loop exposes the
/// independent arithmetic to clang without changing bounds or evaluation order.
fn small_pairs(p: &Prog, lo: &Expr, hi: &Expr, id: usize, body: &[Stmt]) -> bool {
    let (EK::Int(0), EK::Int(n @ 2..=8)) = (&lo.k, &hi.k) else { return false };
    if body.len() > 16 {
        return false;
    }
    fn arithmetic(p: &Prog, e: &Expr) -> bool {
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Var(..) | EK::Bin(..) | EK::Field(..) | EK::Index(..)
            | EK::Neg(_) | EK::Call(_, _, _, Callee::Builtin(B::Sqrt)) => {}
            EK::Call(_, _, _, Callee::Builtin(B::Copy)) if p.value(&e.ty).is_some() => {}
            _ => return false,
        }
        let mut ok = true;
        fast::parts(e, &mut |x| ok = ok && arithmetic(p, x));
        ok
    }
    let simple = |s: &Stmt| {
        matches!(s.k, SK::Let(..) | SK::Assign(..)) && fast::match_of(s).is_none()
            && fast::exprs(s).iter().all(|(e, _)| arithmetic(p, e))
    };
    let mut found = false;
    for s in body {
        if let SK::For(_, _, a, b, inner, _) = &s.k {
            let EK::Bin(Op::Add, i, one) = &a.k else { return false };
            if found || fast::var(i) != Some(id) || !matches!(one.k, EK::Int(1)) || !matches!(b.k, EK::Int(m) if m == *n)
                || inner.len() > 16 || !inner.iter().all(simple) {
                return false;
            }
            found = true;
        } else if !simple(s) {
            return false;
        }
    }
    found
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn hints_for_small_fixed_pairs() {
    fn hint(source: &str) -> bool {
        let name = "pairs.fdg";
        let mut files = crate::modules::Files::read(name, [(name.into(), source.into())].into()).unwrap();
        let p = files.front().unwrap_or_else(|errs| panic!("{}", crate::diag::report(&files, &errs)));
        let c = emit(&p, "", "", true);
        c.units[0].contains("TN_UNROLL\nfor (")
    }
    let source = r#"
value struct Point {
    x: f64
}
fn main() {
    let a = [Point { x: 0.0 }, Point { x: 1.0 }, Point { x: 2.0 }, Point { x: 3.0 }]
    for i in 0..4 {
        for j in i+1..4 {
            let other = a[j]
            a[i].x += sqrt(other.x)
        }
    }
    print(a[0].x)
}
"#;
    assert!(hint(source));
    assert!(!hint(&source.replace("..4", "..16")));
    assert!(!hint(&source.replace("i+1..", "i+2..")));
    assert!(!hint(&source.replace("i+1..4", "i+1..3")));
    assert!(!hint(&source.replace("a[i].x +=", "print(i)\n            a[i].x +=")));
}

/// Names of the functions in C: their own names where possible, so that a unit stays the same when
/// functions elsewhere come and go.
fn names(p: &Prog) -> Vec<String> {
    let c = |s: &str| -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect() };
    let mut count = std::collections::HashMap::new();
    for f in &p.funcs {
        *count.entry(&f.name).or_insert(0) += 1;
    }
    // a name that is in several files (private ones) gets the name of its file too
    let (starts, stems): (Vec<usize>, Vec<String>) = starts(p).into_iter().zip(p.files.lines().map(|l| {
        let path = l.split_once(' ').map_or("", |x| x.1).trim_matches('"');
        c(path.rsplit('/').next().unwrap_or("").trim_end_matches(".fdg"))
    })).unzip();
    let mut seen = HashSet::new();
    p.funcs
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut n = format!("f_{}", c(&f.name));
            if count[&f.name] > 1 && !starts.is_empty() {
                n += &format!("_{}", stems[file_of(&starts, f.sp.line)]);
            }
            if !seen.insert(n.clone()) {
                n += &format!("_{i}");
                seen.insert(n.clone());
            }
            n
        })
        .collect()
}

/// The line before each file starts, as in `Prog::files`.
fn starts(p: &Prog) -> Vec<usize> {
    p.files.lines().filter_map(|l| l.split(' ').next()?.parse().ok()).collect()
}

fn file_of(starts: &[usize], line: usize) -> usize {
    // the starts grow, so the last one before `line` is found by halving
    starts.partition_point(|s| *s < line).saturating_sub(1)
}

// A generated check or an inlined expression can come from another file.
// Keep the cached file of the function for lines that are actually in it.
fn encoded_line(starts: &[usize], base: (usize, usize), line: usize) -> usize {
    if starts.is_empty() || line == 0 { return line; }
    let (file, before) = base;
    if file != 0 && line > before && starts.get(file).is_none_or(|&end| line <= end) {
        return file << 24 | (line - before);
    }
    let k = file_of(starts, line);
    (k + 1) << 24 | (line - starts[k])
}

#[test]
fn lines_of_inlined_checks_keep_their_own_file() {
    let starts = &[0, 10, 24];
    let base = (2, 10);
    assert_eq!(encoded_line(starts, base, 0), 0);
    assert_eq!(encoded_line(starts, base, 6), (1 << 24) | 6);
    assert_eq!(encoded_line(starts, base, 10), (1 << 24) | 10);
    assert_eq!(encoded_line(starts, base, 11), (2 << 24) | 1);
    assert_eq!(encoded_line(starts, base, 24), (2 << 24) | 14);
    assert_eq!(encoded_line(starts, base, 25), (3 << 24) | 1);
    assert_eq!(encoded_line(starts, (0, 0), 25), (3 << 24) | 1);
    assert_eq!(encoded_line(&[], (0, 0), 25), 25);
}

/// In a small leaf, a caller may already know the tag of the argument.
/// Hint at inlining so the C compiler can share that check with the caller.
fn enum_reader(p: &Prog, f: &Func, bytes: usize) -> bool {
    if bytes > 2000 {
        return false;
    }
    let Some(m) = f.body.first().and_then(fast::match_of) else { return false };
    let Some(arg) = fast::var(&m.on) else { return false };
    if arg >= f.nparams || !matches!(m.on.ty, Ty::Enum(_, 0)) || p.is_value(&m.on.ty) {
        return false;
    }
    fn leaf(e: &Expr) -> bool {
        match e.k {
            EK::Call(_, _, _, Callee::Builtin(B::Print | B::Exit | B::Len)) => {}
            EK::Call(..) | EK::CallFn(..) | EK::Func(_) | EK::Fun(..) | EK::Closure(..) => return false,
            _ => {}
        }
        let mut ok = true;
        fast::parts(e, &mut |x| ok = ok && leaf(x));
        ok
    }
    fn short(body: &[Stmt]) -> bool {
        body.iter().all(|s| {
            !matches!(s.k, SK::For(..) | SK::While(..) | SK::Each(..))
                && fast::exprs(s).into_iter().all(|(e, _)| leaf(e))
                && fast::blocks(s).into_iter().all(short)
        })
    }
    short(&f.body)
}

/// A small function without loops that calls no other: gcc puts it into its callers only when it is told so, because
/// it counts the checks of indexes as if they were work.
fn leaf(text: &str) -> bool {
    text.len() < 2000 && !text.contains("for (") && idents(text).count() == 1
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn inline_enum_reader() {
    let source = r#"
enum Item { End, More(int, Item) }
fn head(x: Item) -> int {
    match x {
        End => return 0
        More(v, _) => return v
    }
}
fn total(x: Item) -> int {
    match x {
        End => return 0
        More(v, y) => return v+total(y)
    }
}
fn twice(x: Item) -> int {
    match x {
        End => return 0
        More(_, _) => return head(x)*2
    }
}
fn main() {
    let x = More(4, End)
    print(head(x)+total(x)+twice(x))
}
"#;
    let name = "reader.fdg";
    let mut files = crate::modules::Files::read(name, [(name.into(), source.into())].into()).unwrap();
    let p = files.front().ok().unwrap();
    let c = emit(&p, "", "", true);
    let u = &c.units[0];
    assert!(u.contains("static inline int32_t f_head("));
    assert!(u.contains("->tag"));
    assert!(!u.contains("static inline int32_t f_total("));
    assert!(!u.contains("static inline int32_t f_twice("));
    assert!(!enum_reader(&p, p.funcs.iter().find(|f| f.name == "head").unwrap(), 2001));
    let traced = emit_with(&p, "", "", true, None, true, None);
    assert!(!traced.units[0].contains("static inline int32_t f_head("));
}

/// The words of C text that can be names.
fn idents(t: &str) -> impl Iterator<Item = &str> {
    t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| w.starts_with("f_"))
}

/// The C of each function in the texts of the units, where a definition is marked with DEF, its function number, DEF.
fn bodies(texts: &[String]) -> std::collections::HashMap<usize, &str> {
    let mut o = std::collections::HashMap::new();
    for t in texts {
        let mut parts = t.split(DEF).skip(1);
        while let (Some(i), Some(body)) = (parts.next(), parts.next()) {
            o.insert(i.parse().unwrap(), body);
        }
    }
    o
}

/// Functions in source order, cut into units: each file is one, or several if it is large; small files
/// that follow each other share one.
fn group(p: &Prog, fs: &[usize], sizes: &[usize]) -> Vec<Vec<usize>> {
    // The size does not depend on the whole program, so that a change cuts only its own file differently.
    // Smaller units than this make the build no faster on the program in bench/big, larger ones slower.
    let want = 20_000;
    let starts = starts(p);
    let file = |i: usize| file_of(&starts, p.funcs[i].sp.line);
    let mut groups: Vec<(Vec<usize>, usize)> = vec![]; // functions and their size
    let mut k = 0;
    while k < fs.len() {
        let f = file(fs[k]);
        let mut e = k;
        while e < fs.len() && file(fs[e]) == f {
            e += 1;
        }
        let size: usize = sizes[k..e].iter().sum();
        let piece = size / size.div_ceil(want).max(1);
        // a small file joins the unit before, if that is small too
        let mut g = match groups.last() {
            Some((_, s)) if size < want / 2 && s + size <= want => groups.pop().unwrap(),
            _ => (vec![], 0),
        };
        let mut acc = 0;
        for j in k..e {
            if acc >= piece && !g.0.is_empty() {
                groups.push(std::mem::take(&mut g));
                acc = 0;
            }
            g.0.push(fs[j]);
            g.1 += sizes[j];
            acc += sizes[j];
        }
        groups.push(g);
        k = e;
    }
    groups.into_iter().map(|g| g.0).collect()
}

/// How C sees a type of an `extern fn`.
fn c_ty(t: &Ty) -> &'static str {
    match t {
        Ty::Int => "int32_t",
        Ty::U32 => "uint32_t",
        Ty::Long => "int64_t",
        Ty::U64 => "uint64_t",
        Ty::Float => "double",
        Ty::F32 => "float",
        Ty::Bool => "_Bool",
        Ty::I8 => "int8_t",
        Ty::U8 => "uint8_t",
        Ty::I16 => "int16_t",
        Ty::U16 => "uint16_t",
        Ty::Void => "void",
        Ty::Str => "const char *",
        _ => "void *",
    }
}
/// The type that C returns for an `extern fn`: a struct by value is `struct tn_cN` (see `c_struct_types`).
fn c_ret(x: &Ext) -> String {
    match x.ret {
        Ty::Struct(s) if x.by_value => format!("struct tn_c{s}"),
        ref t => c_ty(t).to_string(),
    }
}
/// `struct tn_cN` of struct `s` and of the structs in it: its fields in the order written, as C lays them out, for
/// a struct that C returns by value (spec/interop.md).
fn c_struct_types(p: &Prog, s: usize, h: &mut Head, done: &mut HashSet<String>) {
    let name = format!("tn_c{s}");
    if !done.insert(name.clone()) {
        return;
    }
    let mut o = format!("struct {name} {{");
    for (k, t) in p.structs[s].tys.iter().enumerate() {
        match t {
            Ty::Struct(j) => {
                c_struct_types(p, *j, h, done);
                let _ = write!(o, " struct tn_c{j} f{k};");
            }
            t => {
                let _ = write!(o, " {} f{k};", c_ty(t));
            }
        }
    }
    o.push_str(" };\n");
    h.add(vec![name], o);
}
/// The C name of the function of an `extern fn`: one per C function and types, since several `extern fn` may give
/// the same C function other types (objc_msgSend of Objective-C, see spec/modules/objc.md).
fn c_ident(x: &Ext) -> String {
    let mut n = format!("x_{}", x.sym);
    if !(x.sym.starts_with("objc_msgSend") || x.sym.starts_with("fdg_objc_msg_") || x.sym == "fdg_objc_block") {
        return n; // one signature (check.rs)
    }
    for t in x.params.iter().chain([&x.ret]) {
        n.push('_');
        if let (true, Ty::Struct(s)) = (x.by_value && std::ptr::eq(t, &x.ret), t) {
            let _ = write!(n, "c{s}");
            continue;
        }
        n.push_str(match c_ty(t) {
            "const char *" => "s",
            "void *" => "p",
            "_Bool" => "b",
            c => c.trim_end_matches("_t"),
        });
    }
    n
}
/// The body of the Fledge function of an `extern fn`: parameters v0, v1, ...
/// `js`: a function of JavaScript, which takes texts and arrays as address and length, and makes the text it gives.
fn c_call(x: &Ext, line: usize, js: bool) -> String {
    let mut o = String::new();
    let mut a = vec![];
    for (k, t) in x.params.iter().enumerate() {
        a.push(match t {
            Ty::Str if js => format!("(const char *)v{k}->d, (int32_t)v{k}->len"),
            Ty::Arr(_) if js => format!("v{k}->p, (int32_t)v{k}->len"),
            Ty::Str if crate::inline::in_place(x, k) => format!("(const char *)v{k}->d"),
            Ty::Str => {
                // a large text goes to buffer k (see tn_cstr_at)
                let _ = write!(o, "char b{k}[64]; char *s{k} = tn_cstr_at(v{k}, b{k}, {k}); ");
                format!("s{k}")
            }
            Ty::Arr(_) => format!("v{k}->p"),
            Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 => {
                let (lo, hi) = t.rg();
                let _ = write!(o, "if (v{k} < {lo}LL || v{k} > {hi}LL) tn_panic(17, {line}, v{k}, {}); ", t.kind());
                format!("({})v{k}", c_ty(t))
            }
            _ => format!("v{k}"),
        });
    }
    let call = format!("{}({})", c_ident(x), a.join(", "));
    o += &match x.ret {
        Ty::Void => format!("{call};"),
        Ty::Str if js => format!("return (tn_str *){call};"),
        Ty::Str => format!("return tn_from_cstr({call});"),
        Ty::Bool => format!("return {call} != 0;"),
        _ => format!("return {call};"),
    };
    o
}

/// The bytes of a string as C integers, each with a comma.
pub fn c_str(s: &str) -> String {
    let mut b = String::new();
    for c in s.bytes() {
        let _ = write!(b, "{},", c as i8);
    }
    b
}

/// In C: may a store into the arena `t` that a function took from its caller free there? (`Keep::asks_leave`)
fn leave(t: Target) -> &'static str {
    if t == Target::Outer { "ksd" } else { "ks ? ksd : 1" }
}

impl<'a> C<'a> {
    /// Front of every unit: the runtime, helpers, types and C functions of `extern fn`.
    /// The start of each unit: `mode`, the runtime, and then the types and C names of the program as pieces,
    /// each with the names it defines. A unit gets only the pieces it uses (see `Head`).
    fn front(&self, mode: &str, runtime: &str) -> Head {
        let p = self.p;
        let mut o = String::from(mode);
        if self.dbg.is_some() {
            o.push_str("#define TN_DEBUG\n");
        }
        // for loops over a few structs: once clang knows how many there are, it may see which ones are the same
        // an operator of simd floats lane by lane: one operation of the vector of clang, or each field of gcc's struct
        o.push_str("#ifdef __clang__\n#define TN_LANEWISE(v, s) (v)\n#else\n#define TN_LANEWISE(v, s) s\n#endif\n");
        // the lanes of a mask are bytes of 0 or 1 in memory, but numbers as wide as those they came from in the vectors
        // of clang (see `mask_vector`)
        o.push_str("#if defined(__clang__) && __clang_major__ >= 15\n#define TN_MASKS 1\n");
        for n in [2, 4, 8, 16] {
            let _ = writeln!(o, "typedef unsigned char tn_m{n} __attribute__((ext_vector_type({n})));");
        }
        o.push_str("#define TN_MASK(S, n, c) __extension__({ tn_m##n m_ = __builtin_convertvector((c), tn_m##n) & (tn_m##n)1; S r_; __builtin_memcpy(&r_, &m_, n); r_; })\n");
        o.push_str("#define TN_BYTES(n, m) __extension__({ tn_m##n m_; __builtin_memcpy(&m_, &(m), n); m_; })\n#else\n#define TN_MASKS 0\n#endif\n");
        o.push_str("#ifdef __clang__\n#define TN_UNROLL _Pragma(\"clang loop unroll(full)\")\n#else\n#define TN_UNROLL\n#endif\n");
        o.push_str(runtime);
        // float to int saturates, NaN gives 0; written with selects, which loops can do in vectors (on arm64 the
        // conversion itself saturates)
        // SSE2 converts one number and gives INT64_MIN for all that is out of range: one comparison that is never true
        // instead of selects, whose steps a chain like `long(sqrt(x))` waits for. Only AVX512DQ has that conversion for vectors.
        o.push_str("\n#if defined(__x86_64__) && defined(__GNUC__) && !defined(__AVX512DQ__)\n#include <emmintrin.h>\nstatic inline int64_t tn_f2i(double x) { int64_t r = _mm_cvttsd_si64(_mm_set_sd(x)); return __builtin_expect(r != INT64_MIN, 1) ? r : x != x ? 0 : x > 0 ? INT64_MAX : INT64_MIN; }\n#else\n");
        o.push_str("static inline int64_t tn_f2i(double x) { double c = x > -9223372036854775808.0 ? x : -9223372036854775808.0; return x != x ? 0 : c >= 9223372036854775808.0 ? INT64_MAX : (int64_t)c; }\n#endif\n");
        o.push_str("static inline int32_t tn_f2i32(double x) { double c = x > -2147483648.0 ? x : -2147483648.0; c = c < 2147483647.0 ? c : 2147483647.0; return x == x ? (int32_t)c : 0; }\n");
        o.push_str("static inline uint64_t tn_f2u(double x) { if (!(x > 0)) return 0; if (x >= 18446744073709551616.0) return UINT64_MAX; return (uint64_t)x; }\n");
        // Array items of one byte. A char could be part of anything, so after each store clang would read the
        // length and address of every array again.
        o.push_str(if self.dbg.is_some() { "#if 0\n" } else { "#if defined(__clang__) && __clang_major__ >= 14\ntypedef unsigned _BitInt(8) tn_u8;\ntypedef signed _BitInt(8) tn_i8;\n" });
        o.push_str("#else\ntypedef uint8_t tn_u8;\ntypedef int8_t tn_i8;\n#endif\n");
        let mut h = Head { start: o, pieces: vec![] };
        for (si, s) in p.structs.iter().enumerate() {
            let def = match self.lanes(si) {
                // clang: a vector of C, whose operations are those of the machine (NEON, SSE); gcc: a struct
                Some((t, n)) => {
                    let fs: String = (0..n).map(|i| format!("{t} s{i:x}; ")).collect();
                    format!("#if defined(__clang__)\ntypedef {t} S_{0} __attribute__((ext_vector_type({n}), aligned({2})));\n#else\ntypedef struct S_{0} {{ {fs}}} S_{0};\n#endif\n_Static_assert(sizeof(S_{0}) == {1}, \"layout\");\n", s.name, s.vat.size, s.vat.align)
                }
                None => format!("typedef struct S_{0} S_{0};\n", s.name),
            };
            h.add(vec![format!("S_{}", s.name)], def);
        }
        if !p.enums.is_empty() {
            h.add(vec!["tn_enum".into()], "typedef struct { int32_t tag; } tn_enum;\n".into());
        }
        if self.dbg.is_some() {
            // names of the program's types for debuggers; a debug build's units get the whole head (see emit_with)
            let t = crate::debuginfo::typedefs(p, &h.all());
            h.add(vec![], t);
        }
        // value structs first, each after those it holds (spec/values.md)
        let mut order: Vec<usize> = vec![];
        let mut placed = vec![false; p.structs.len()];
        fn after(p: &Prog, i: usize, order: &mut Vec<usize>, placed: &mut [bool]) {
            if placed[i] {
                return;
            }
            placed[i] = true;
            for t in &p.structs[i].tys {
                if let Some(j) = p.value(t) {
                    after(p, j, order, placed);
                }
            }
            order.push(i);
        }
        for i in (0..p.structs.len()).filter(|i| p.structs[*i].value) {
            after(p, i, &mut order, &mut placed);
        }
        let nvalues = order.len();
        order.extend((0..p.structs.len()).filter(|i| !p.structs[*i].value));
        for (k, s) in order.iter().map(|i| Some(&p.structs[*i])).chain([None]).enumerate() {
            if k == nvalues {
                // value enums: the tag, then the values of all variants (spec/values.md)
                for (i, e) in p.enums.iter().enumerate().filter(|e| e.1.value) {
                    let mut o = String::new();
                    let mut fs: Vec<(i32, usize, usize)> = e.variants.iter().enumerate().flat_map(|(k, v)| v.vat.off.iter().enumerate().map(move |(j, o)| (*o, k, j))).collect();
                    fs.sort();
                    let _ = write!(o, "typedef struct {{ int32_t tag; ");
                    for (_, k, j) in fs {
                        let t = self.dty(&e.variants[k].tys[j]);
                        let attr = wide_member(&e.variants[k].tys[j]);
                        let _ = write!(o, "{t} v{k}_{j}{attr}; ");
                    }
                    let _ = writeln!(o, "}} E{i};");
                    // the runtime and own::shape copy by the compiler's layout: size and places must be those of C
                    let _ = writeln!(o, "_Static_assert(sizeof(E{i}) == {}, \"layout\");", e.vat.size);
                    for (k, v) in e.variants.iter().enumerate() {
                        for (j, at) in v.vat.off.iter().enumerate() {
                            let _ = writeln!(o, "_Static_assert(__builtin_offsetof(E{i}, v{k}_{j}) == {at}, \"layout\");");
                        }
                    }
                    let _ = writeln!(o, "static inline E{i} *B_E{i}(E{i} v) {{ E{i} *p = tn_alloc(sizeof(E{i})); *p = v; return p; }}");
                    let _ = writeln!(o, "static inline E{i} *BI_E{i}(E{i} v, tn_side *s) {{ E{i} *p = tn_alloc_in(s, sizeof(E{i})); *p = v; return p; }}");
                    h.add(vec![format!("E{i}"), format!("B_E{i}"), format!("BI_E{i}")], o);
                }
            }
            let Some(s) = s else { break };
            let si = p.structs.iter().position(|x| std::ptr::eq(x, s)).unwrap();
            if self.lanes(si).is_some() {
                // a vector is a value: boxed in a map or a closure, also in what `parallel for` captures
                let mut o = String::new();
                let _ = writeln!(o, "static inline S_{0} *B_S_{0}(S_{0} v) {{ S_{0} *p = tn_alloc(sizeof(S_{0})); *p = v; return p; }}", s.name);
                let _ = writeln!(o, "static inline S_{0} *BI_S_{0}(S_{0} v, tn_side *s) {{ S_{0} *p = tn_alloc_in(s, sizeof(S_{0})); *p = v; return p; }}", s.name);
                h.add(vec![format!("B_S_{}", s.name), format!("BI_S_{}", s.name)], o);
                continue;
            }
            let mut o = String::new();
            let _ = write!(o, "struct S_{} {{ ", s.name);
            for i in &s.vat.order {
                let t = self.dty(&s.tys[*i]);
                let attr = wide_member(&s.tys[*i]);
                let _ = write!(o, "{t} {}{attr}; ", self.fld(si, *i));
            }
            if s.del {
                o.push_str("tn_hd hd; "); // src/delete.rs
            }
            o.push_str(if s.tys.is_empty() { "int64_t pad; };\n" } else { "};\n" });
            // own::shape frees structs by these sizes
            let _ = writeln!(o, "_Static_assert((sizeof(struct S_{}) + 7) / 8 == {}, \"layout\");", s.name, (s.vat.size.max(8) + 7) / 8);
            for i in &s.vat.order {
                let _ = writeln!(o, "_Static_assert(__builtin_offsetof(struct S_{}, {}) == {}, \"layout\");", s.name, self.fld(si, *i), s.vat.off[*i]);
            }
            let mut names = vec![format!("S_{}", s.name)];
            if s.value {
                let _ = writeln!(o, "_Static_assert(sizeof(struct S_{}) == {}, \"layout\");", s.name, s.vat.size);
                let _ = writeln!(o, "static inline S_{0} *B_S_{0}(S_{0} v) {{ S_{0} *p = tn_alloc(sizeof(S_{0})); *p = v; return p; }}", s.name);
                let _ = writeln!(o, "static inline S_{0} *BI_S_{0}(S_{0} v, tn_side *s) {{ S_{0} *p = tn_alloc_in(s, sizeof(S_{0})); *p = v; return p; }}", s.name);
                names.extend([format!("B_S_{}", s.name), format!("BI_S_{}", s.name)]);
            }
            h.add(names, o);
        }
        // A variant is an int in an enum without values, else a tn_enum with the values behind it. The tag is
        // always accessed as a tn_enum, the values as a V_. One without values is the same constant for all enums.
        let mut most = 0;
        for (i, e) in p.enums.iter().enumerate() {
            let name = c_str(&e.names);
            h.add(vec![format!("names{i}")], format!("static const struct {{ int32_t len; char d[{}]; }} names{i} = {{ {}, {{ {name}0 }} }};\n", e.names.len() + 1, e.names.len()));
            most = most.max(e.variants.len());
            for (k, v) in e.variants.iter().enumerate().filter(|v| !v.1.tys.is_empty() && !e.value) {
                let mut o = String::new();
                let _ = write!(o, "typedef struct {{ int32_t tag; ");
                for j in &v.vat.order {
                    let t = self.dty(&v.tys[*j]);
                    let attr = wide_member(&v.tys[*j]);
                    let _ = write!(o, "{t} f{j}{attr}; ");
                }
                let _ = writeln!(o, "}} V{i}_{k};");
                let _ = writeln!(o, "_Static_assert((sizeof(V{i}_{k}) + 7) / 8 == {}, \"layout\");", (v.vat.size + 7) / 8);
                for j in &v.vat.order {
                    let _ = writeln!(o, "_Static_assert(__builtin_offsetof(V{i}_{k}, f{j}) == {}, \"layout\");", v.vat.off[*j]);
                }
                h.add(vec![format!("V{i}_{k}")], o);
            }
        }
        if most > 0 {
            let tags: Vec<String> = (0..most).map(|i| format!("{{{i}}}")).collect();
            h.add(vec!["tags".into()], format!("static const tn_enum tags[] = {{ {} }};\n", tags.join(", ")));
        }
        // C functions of `extern fn`, under names of their own: a header of the system may declare them with other types
        let mut syms = HashSet::new();
        // a C function that `extern fn` declares with more than one signature (objc_msgSend): one declaration of
        // its own type, and a cast at each call, for a declaration of each signature under the same name would let
        // the optimizer of clang call it with the arguments of another (a double in an integer register)
        let mut sigs: std::collections::HashMap<&str, HashSet<String>> = std::collections::HashMap::new();
        for x in p.funcs.iter().filter_map(|f| f.ext.as_ref()) {
            sigs.entry(x.sym.as_str()).or_default().insert(c_ident(x));
        }
        for x in p.funcs.iter().filter_map(|f| f.ext.as_ref()) {
            if syms.is_empty() {
                h.add(vec!["TN_S1".into()], "#define TN_S2(x) #x\n#define TN_S1(x) TN_S2(x)\n".into());
            }
            // the C code of standard modules that is in the unit, which the C compiler can inline, and
            // libm's functions, which clang knows by their names: see inline.rs
            let pasted = x.sym.starts_with("fdg_") && crate::inline::defines(runtime, &x.sym) || crate::inline::libm(x);
            let id = c_ident(x);
            if let (true, Ty::Struct(s)) = (x.by_value, &x.ret) {
                c_struct_types(p, *s, &mut h, &mut syms);
            }
            if pasted && x.sym.starts_with("fdg_objc_msg_") && syms.insert(id.clone()) {
                // std/objc.c defines these without a signature: each `extern fn` gives them its own
                let ps: Vec<&str> = x.params.iter().map(c_ty).collect();
                h.add(vec![id.clone()], format!("#define {id} (({} (*)({}))(void *){})\n", c_ret(x), ps.join(", "), x.sym));
            } else if pasted && syms.insert(id.clone()) {
                h.add(vec![id.clone()], format!("#define {id} {}\n", x.sym));
            } else if p.native.js_syms.contains(&x.sym) && syms.insert(id.clone()) {
                // a function of JavaScript (spec/interop.md): a wasm import that the glue gives; texts and arrays go as
                // address and length, a str result is a Fledge text the glue made
                let ps: Vec<&str> = x.params.iter().flat_map(|t| match t {
                    Ty::Str => vec!["const char *", "int32_t"],
                    Ty::Arr(_) => vec!["void *", "int32_t"],
                    t => vec![c_ty(t)],
                }).collect();
                let ps = if ps.is_empty() { "void".into() } else { ps.join(", ") };
                let r = if x.ret == Ty::Str { "void *" } else { c_ty(&x.ret) };
                h.add(vec![format!("x_{}", x.sym)], format!("TN_JS_FROM(\"{0}\") extern {r} x_{0}({ps}) TN_JS_AS(\"{0}\");\n", x.sym));
            } else if sigs[x.sym.as_str()].len() > 1 && syms.insert(id.clone()) {
                let any = format!("tn_x_{}", x.sym);
                if syms.insert(any.clone()) {
                    // void(void): clang does not turn a call with arguments or a result into a call of this type
                    h.add(vec![any.clone()], format!("extern void {any}(void) __asm__(TN_S1(__USER_LABEL_PREFIX__) \"{}\");\n", x.sym));
                }
                let ps: Vec<&str> = x.params.iter().map(c_ty).collect();
                let ps = if ps.is_empty() { "void".into() } else { ps.join(", ") };
                // wasm checks the type of a call through a pointer: there each signature keeps its declaration
                let r = c_ret(x);
                let sym = &x.sym;
                h.add(vec![id.clone()], format!("#ifdef __wasm__\nextern {r} {id}({ps}) __asm__(TN_S1(__USER_LABEL_PREFIX__) \"{sym}\");\n#else\n#define {id} (({r} (*)({ps}))(void *){any})\n#endif\n"));
            } else if syms.insert(id.clone()) {
                let ps: Vec<&str> = x.params.iter().map(c_ty).collect();
                let ps = if ps.is_empty() { "void".into() } else { ps.join(", ") };
                let pure = if crate::inline::pure(x) { " __attribute__((const))" } else { "" };
                h.add(vec![id.clone()], format!("extern {} {id}({ps}) __asm__(TN_S1(__USER_LABEL_PREFIX__) \"{}\"){pure};\n", c_ret(x), x.sym));
            }
        }
        h
    }
    /// A line for the runtime. With several files it is the line in its file plus the file in the high bits,
    /// so that the code of one file stays the same when lines are added to another (tn_place reads it).
    pub fn ln(&self, line: usize) -> usize {
        encoded_line(self.starts, self.base, line)
    }
    /// Start a new unit.
    fn reset(&mut self) {
        self.o.clear();
        self.top.clear();
        self.less.clear();
        self.n = 0;
    }
    /// Function `i` and its copies, see `unroll`.
    fn func(&mut self, i: usize) {
        let Some(d) = self.dbg else { return self.func_c(i) };
        let (o, t) = (self.o.len(), self.top.len());
        self.o.push_str(&d.directive(self.p.funcs[i].sp.line));
        self.func_c(i);
        // names of the locals: Fledge names that clash with nothing in the C of the function
        let mut taken = HashSet::new();
        crate::debuginfo::idents(&self.o[o..], &mut taken);
        crate::debuginfo::idents(&self.top[t..], &mut taken);
        let names: Vec<String> = crate::debuginfo::local_names(&self.p.funcs[i])
            .into_iter()
            .enumerate()
            .map(|(k, n)| match n {
                Some(n) if crate::debuginfo::ident(&n) => crate::debuginfo::c_name(&n, &mut taken),
                _ => format!("v{k}"),
            })
            .collect();
        let body = crate::debuginfo::finish(&self.o[o..], &names);
        self.o.truncate(o);
        self.o.push_str(&body);
        self.o.push_str(crate::debuginfo::NOWHERE);
        if self.top.len() > t {
            let top = crate::debuginfo::finish(&self.top[t..], &names);
            self.top.truncate(t);
            self.top.push_str(&top);
            self.top.push_str(crate::debuginfo::NOWHERE);
        }
    }
    fn func_c(&mut self, i: usize) {
        let p = self.p;
        let f = &p.funcs[i];
        if !self.starts.is_empty() {
            let k = file_of(&self.starts, f.sp.line);
            self.base = (k + 1, self.starts[k]);
        }
        if let Some(x) = &f.ext {
            let s = self.sig(i, f);
            let js = self.p.native.js_syms.contains(&x.sym);
            let mut body = c_call(x, self.ln(f.sp.line), js);
            if let (true, Ty::Struct(st)) = (x.by_value, &x.ret) {
                // the struct of C, then the Fledge struct of its fields
                let call = body.rsplit_once("return ").map(|(a, b)| (a.to_string(), b.trim_end_matches(';').to_string())).unwrap();
                let mut o = format!("{}struct tn_c{st} r = {}; ", call.0, call.1);
                let mut n = 0;
                let v = self.from_c(*st, "r", &mut o, &mut n);
                body = format!("{o}return {v};");
            }
            let _ = writeln!(self.o, "{DEF}{i}{DEF}{s} {{ {body} }}");
            return;
        }
        // A prelude fill pushes n independent copies. Compiled vectors and matrices
        // live inline, so one array fill copies every lane. The original loop
        // over 0..n returns an empty array when n is negative.
        if self.dbg.is_none() && !self.trace && f.sp.e == 0 && f.nparams == 2 && f.name.starts_with("shader_fill_") && p.is_value(&f.locals[1]) {
            let s = self.sig(i, f);
            let size = self.size(&f.locals[1]);
            let ln = self.ln(f.sp.line);
            let _ = writeln!(self.o, "{DEF}{i}{DEF}{s} {{ return tn_arr_fill(v0 > 0 ? v0 : 0, &v1, {size}, {ln}); }}");
            return;
        }
        let mask = self.mask_vector(i);
        let copies = unroll(i, f);
        for k in (0..=copies).rev() {
            // copy k of a recursive function calls copy k + 1, and the last one calls the function itself
            let s = self.sig(i, f);
            let name = &self.names[i];
            let (s, next) = (s.replacen(&format!(" {name}("), &format!(" {name}{}(", copy(k)), 1), copy(k + 1));
            if k > 0 {
                self.o.push_str("static __attribute__((always_inline)) inline ");
            } else {
                let _ = write!(self.o, "{DEF}{i}{DEF}");
            }
            self.next = (i, if k < copies { next } else { String::new() });
            let from = self.o.len();
            let _ = writeln!(self.o, "{s} {{");
            if let Some(v) = &mask {
                let _ = writeln!(self.o, "#if TN_MASKS\nreturn {v};\n#endif");
            }
            for (k, t) in f.locals.iter().enumerate().skip(f.nparams) {
                let t = self.dty(t);
                let _ = writeln!(self.o, "{t} v{k};");
            }
            self.locals = &f.locals;
            self.grow.clear();
            growing(&f.body, false, &mut self.grow);
            self.keep = own::plan(self.p, &self.facts, f, i);
            let mut stack: Vec<_> = self.keep.stack.iter().map(|(v, n)| (*v, *n)).collect();
            stack.sort();
            let arrays = !stack.is_empty();
            for (v, n) in stack {
                let Ty::Arr(t) = &f.locals[v] else { unreachable!() };
                let t = self.item_ty(t);
                let _ = writeln!(self.o, "struct {{ tn_arr a; {t} d[{n}]; }} at{v};");
            }
            self.call_arenas = self.dbg.is_none() && !self.trace && self.can_defer_arenas(f, i);
            if self.keep.takes {
                self.line("tn_side *ks = tn_ks; int64_t ksd = tn_ksd; tn_ks = 0; tn_ksd = 0; (void)ksd;".into());
            }
            self.grow.extend(self.keep.texts.iter().copied());
            let mut own: Vec<_> = self.grow.iter().copied().collect();
            own.sort();
            for k in own {
                let _ = writeln!(self.o, "int own{k} = 0;");
            }
            if self.trace {
                // the call stays on the stack of tn_tr until the function returns, by any way
                let _ = writeln!(self.o, "__attribute__((nodebug, cleanup(tn_tr_leave))) int64_t tn_tr_me = tn_tr_enter({i});");
            }
            self.tidy = self.facts.tidy[i].then_some(&f.ret_ty);
            self.region_out.clear();
            if self.tidy.is_some() {
                self.line("char *mark = tn_mark();".into());
                self.region_out = self.region().1;
                // a function that takes Objective-C objects: an autorelease pool that its region pops (spec/modules/objc.md)
                if self.facts.objc(i) {
                    self.line("tn_objc_pool();".into());
                }
            }
            let back = self.facts.back(i).clone();
            back.takes.iter().for_each(|k| self.line(format!("tn_objc_take(v{k}, 0);")));
            back.holds.iter().for_each(|k| self.line(format!("tn_cb_hold(v0, v{k});")));
            if back.frees {
                self.line("tn_cb_frees(v0);".into());
            } else if !back.holds.is_empty() {
                self.line("tn_cb_began(v0);".into());
            }
            self.block(&f.body);
            if self.tidy == Some(&Ty::Void) {
                self.line(format!("tn_release(mark);{}", self.region_out));
            }
            self.keep.check(&f.name);
            self.o.push_str("}\n");
            if k == 0 && self.wide.get(i) == Some(&true) {
                self.widen(i, f, from);
            }
            if arrays && self.facts.links.deep(i) {
                // a recursive function that it became a part of would have these arrays in each of its calls
                let def = format!("{DEF}{i}{DEF}");
                let at = self.o.rfind(&def).unwrap() + def.len();
                self.o.insert_str(at, NOT_INLINE);
            }
        }
    }
    /// The condition of the copy of a loop without checks. GCC takes a chain of many tests for one that hardly ever holds, and
    /// makes no vector code of the loop behind it, so with `--wide` the condition says that it holds. `plain`: without it.
    fn quick(&self, plain: &str, test: &str) -> String {
        if self.wide.is_empty() { plain.into() } else { format!("__builtin_expect_with_probability({test}, 1, 1.0)") }
    }
    /// `--wide`: the function whose C starts at `from` stands twice if it has a loop with a copy without checks
    /// (`in_range`, `counters`): these are the loops that C compilers make vector code of. The text is there once, as
    /// `NAME__b`, and is compiled as it is and for AVX2. Both give the same bits: AVX2 brings no FMA, and floats are
    /// never reordered.
    fn widen(&mut self, i: usize, f: &Func, from: usize) {
        if !["tn_fits(", "tn_fits_int(", "tn_counts("].iter().any(|x| self.o[from..].contains(x)) {
            return;
        }
        let body = self.o.split_off(from);
        let at = self.o.rfind(&format!("{DEF}{i}{DEF}")).unwrap();
        self.o.truncate(at);
        let (s, name) = (self.sig(i, f), &self.names[i]);
        let part = |x: &str| s.replacen(&format!(" {name}("), &format!(" {name}__{x}("), 1);
        let args: Vec<String> = (0..f.nparams).map(|k| format!("v{k}")).collect();
        let call = |x: &str| {
            let c = format!("{name}__{x}({});", args.join(", "));
            if f.ret_ty == Ty::Void { format!("{{ {c} return; }}") } else { format!("return {c}") }
        };
        let _ = write!(self.o, "static __attribute__((always_inline)) inline {}{}", part("b"), &body[s.len()..]);
        let _ = writeln!(self.o, "#if {WIDE_C}\nstatic __attribute__((noinline, target(\"avx2\"))) {} {{ {} }}\n#endif", part("w"), call("b"));
        let _ = writeln!(self.o, "{DEF}{i}{DEF}{s} {{\n#if {WIDE_C}\nif (tn_simd_get() >= 2) {}\n#endif\n{}\n}}", call("w"), call("b"));
    }
    /// The type of a variable, parameter or field: in a debug build one whose name says what is inside.
    fn dty(&self, t: &Ty) -> String {
        match self.dbg {
            Some(_) => crate::debuginfo::ty(self.p, t, &mut Default::default()).unwrap_or_else(|| self.ty(t)),
            None => self.ty(t),
        }
    }
    /// The C name of field `i` of struct `s`: `f<i>`, or its own name in a debug build.
    /// The Fledge value of struct `s` from `r`, a `struct tn_cN` that C returned (see `c_struct_types`): a value
    /// struct in place, else one allocated in the current region; `o` gets the statements, `n` numbers temporaries.
    fn from_c(&self, s: usize, r: &str, o: &mut String, n: &mut usize) -> String {
        let st = &self.p.structs[s];
        let vs: Vec<String> = st.tys.iter().enumerate().map(|(k, t)| match t {
            Ty::Struct(j) => self.from_c(*j, &format!("{r}.f{k}"), o, n),
            Ty::Bool => format!("({r}.f{k} != 0)"),
            _ => format!("{r}.f{k}"),
        }).collect();
        if self.p.value(&Ty::Struct(s)).is_some() {
            if self.lanes(s).is_some() {
                return format!("(S_{}){{ {} }}", st.name, vs.join(", "));
            }
            let fs: Vec<String> = vs.iter().enumerate().map(|(k, v)| format!(".{} = {v}", self.fld(s, k))).collect();
            return format!("(S_{}){{ {} }}", st.name, fs.join(", "));
        }
        *n += 1;
        let t = format!("q{n}");
        let new = self.p.mark_at(s, true).map_or(format!("tn_alloc(sizeof(S_{}))", st.name), |off| format!("tn_del_new(0, {off}, {s})"));
        let _ = write!(o, "S_{} *{t} = {new}; ", st.name);
        for (k, v) in vs.iter().enumerate() {
            let _ = write!(o, "{t}->{} = {v}; ", self.fld(s, k));
        }
        t
    }
    pub fn fld(&self, s: usize, i: usize) -> String {
        match self.dbg {
            Some(_) => crate::debuginfo::field(&self.p.structs[s], i),
            None if self.lanes(s).is_some() => format!("s{i:x}"),
            None => format!("f{i}"),
        }
    }
    /// The vectors of the simd module (spec/modules/simd.md): C type and number of their lanes. Not in a debug
    /// build, whose debugger shows the fields by name.
    fn lanes(&self, s: usize) -> Option<(&'static str, usize)> {
        let st = &self.p.structs[s];
        if self.dbg.is_some() || !st.value || self.p.std_at(st.sp) != Some("simd") || !matches!(st.tys.len(), 2 | 4 | 8 | 16) {
            return None;
        }
        let t = match st.tys[0] {
            Ty::Float => "double",
            Ty::F32 => "float",
            Ty::Long => "int64_t",
            Ty::Int => "int32_t",
            Ty::U8 => "uint8_t",
            _ => return None,
        };
        st.tys.iter().all(|x| *x == st.tys[0]).then_some((t, st.tys.len()))
    }
    pub fn ty(&self, t: &Ty) -> String {
        match t {
            Ty::Int | Ty::Enum(_, 4) => "int32_t".into(),
            Ty::Long => "int64_t".into(),
            Ty::U64 => "uint64_t".into(),
            Ty::I128 => "tn_i128".into(),
            Ty::U128 => "tn_u128".into(),
            Ty::I8 => "int8_t".into(),
            Ty::I16 => "int16_t".into(),
            Ty::U8 => "uint8_t".into(),
            Ty::U16 => "uint16_t".into(),
            Ty::U32 => "uint32_t".into(),
            Ty::F32 => "float".into(),
            Ty::Float => "double".into(),
            Ty::Bool => "uint8_t".into(),
            Ty::Str => "tn_str *".into(),
            Ty::Ptr | Ty::Obj | Ty::Handle(..) => "void *".into(),
            Ty::Void => "void".into(),
            Ty::Arr(_) => "tn_arr *".into(),
            Ty::Map(..) => "tn_map *".into(),
            Ty::Struct(i) if self.p.structs[*i].value => format!("S_{}", self.p.structs[*i].name),
            Ty::Struct(i) => format!("S_{} *", self.p.structs[*i].name),
            Ty::Enum(_, 1) => "uint8_t".into(),
            Ty::Enum(_, 2) => "uint16_t".into(),
            Ty::Enum(i, 0) if self.p.enums[*i].value => format!("E{i}"),
            Ty::Enum(..) => "tn_enum *".into(),
            Ty::Fn(..) => "void *".into(),
            Ty::Err | Ty::Param(..) => unreachable!(),
        }
    }
    /// Bytes of a `t` in an array, as C text.
    pub fn size(&self, t: &Ty) -> String {
        if self.p.is_value(t) { format!("sizeof({})", self.ty(t)) } else { t.size().to_string() }
    }
    /// Is a `t` behind a pointer in a map or a closure? An i128 is, and a value struct or enum.
    fn boxed(&self, t: &Ty) -> bool {
        t.is_128() || self.p.is_value(t)
    }
    /// A copy of `v` on the heap, for a map or closure; in the arena of keep loop `keep` if there is one.
    fn boxit(&self, t: &Ty, v: &str, keep: Option<Target>) -> String {
        match (self.p.is_value(t), keep) {
            (true, Some(k)) => format!("BI_{}({v}, {k})", self.ty(t)),
            (true, None) => format!("B_{}({v})", self.ty(t)),
            _ => format!("({} *)tn_box({v})", self.ty(t)),
        }
    }
    /// The type of an array item in memory.
    pub fn item_ty(&self, t: &Ty) -> String {
        match t.kind() {
            0 => "tn_i8".into(),
            1 => "tn_u8".into(),
            _ => self.ty(t),
        }
    }
    fn sig(&self, i: usize, f: &Func) -> String {
        let ps: Vec<String> = (0..f.nparams).map(|k| format!("{} v{k}", self.dty(&f.locals[k]))).collect();
        format!("{} {}({})", self.ty(&f.ret_ty), self.names[i], if ps.is_empty() { "void".into() } else { ps.join(", ") })
    }
    /// A function of std/math that is libm's (see crate::inline::libm): calling it changes nothing else.
    fn libm_call(&self, f: usize) -> bool {
        let g = &self.p.funcs[f];
        !self.trace && g.ext.as_ref().is_some_and(|x| crate::inline::libm(x) || crate::inline::pure(x)) && self.p.std_at(g.sp) == Some("math")
    }
    pub fn tmp(&mut self, t: &Ty, v: String) -> String {
        self.n += 1;
        let t = self.ty(t);
        let _ = writeln!(self.o, "{t} t{} = {v};", self.n);
        format!("t{}", self.n)
    }
    /// A name that is safe to repeat in the generated text.
    fn atom(&mut self, t: &Ty, v: &str) -> String {
        if v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') { v.into() } else { self.tmp(t, v.into()) }
    }
    /// Arithmetic has no side effects, so short expressions stay inline.
    fn inline(&mut self, t: &Ty, v: String) -> String {
        if v.len() < 120 { format!("({v})") } else { self.tmp(t, v) }
    }
    pub fn line(&mut self, s: String) {
        self.o.push_str(&s);
        self.o.push('\n');
    }
    fn block(&mut self, b: &[Stmt]) {
        let mut it = b.iter();
        while let Some(s) = it.next() {
            if let Some((map, read)) = it.as_slice().first().and_then(|next| guarded_read(s, next)) {
                if !self.keep.discard.contains_key(&(s as *const Stmt)) {
                    self.n += 1;
                    self.line(format!("void *hit{} = 0;", self.n));
                    let old = self.probe.replace((map, read, self.n));
                    self.stmt(s);
                    self.stmt(it.next().unwrap());
                    self.probe = old;
                    continue;
                }
            }
            self.stmt(s);
        }
    }
    /// The value of an expression that is only read, not kept: a growing text needs no copy there.
    fn peek(&mut self, e: &Expr) -> String {
        match e.k {
            EK::Var(_, id) => format!("v{id}"),
            _ => self.expr(e),
        }
    }
    /// The same for a text that is copied at once, so numbers need no memory of their own.
    fn piece(&mut self, e: &Expr) -> String {
        if let EK::Call(_, _, a, Callee::Builtin(B::Str)) = &e.k {
            let f = match a[0].ty {
                Ty::Int | Ty::Long => "int",
                Ty::Float => "float",
                _ => return self.peek(e),
            };
            let x = self.expr(&a[0]);
            self.n += 1;
            let n = self.n;
            self.line(format!("_Alignas(8) char b{n}[72];"));
            return self.tmp(&Ty::Str, format!("tn_str_{f}_at(b{n}, {x})"));
        }
        self.peek(e)
    }
    fn concat(&mut self, v: &[String]) -> String {
        match v {
            [x] => x.clone(),
            [a, b] => self.tmp(&Ty::Str, format!("tn_concat({a}, {b})")),
            _ => self.tmp(&Ty::Str, format!("tn_concat_n((tn_str *[]){{ {} }}, {})", v.join(", "), v.len())),
        }
    }
    /// Stop when `v`, with values in `rg`, does not fit in a `to`. The result is safe to repeat.
    fn fit(&mut self, v: &str, of: &Ty, rg: Rg, to: &Ty, line: usize) -> String {
        if matches!(to, Ty::Float | Ty::F32) || within(rg, to.rg()) {
            return v.into();
        }
        let v = self.atom(of, v);
        let t = self.ty(to);
        self.line(format!("if (__builtin_expect(({t}){v} != {v}, 0)) tn_panic(17, {line}, {v}, {});", to.kind()));
        v
    }
    /// The value of `e`, which will be stored as a `t`.
    pub fn stored(&mut self, e: &Expr, t: &Ty) -> String {
        let v = self.expr(e);
        if t.small() { self.fit(&v, &e.ty, e.rg, t, self.ln(e.sp.line)) } else { v }
    }
    /// `old op r`, where `old` is stored as a `t`.
    /// `old op= r` of a place of type `t` that holds `lr` (src/loop_ranges.rs)
    fn update(&mut self, op: Op, t: &Ty, old: &str, r: &Expr, line: usize, lr: Rg) -> String {
        let v = self.expr(r);
        // `+= x` of a small type is computed as a long when x is one
        let ty = if matches!(op, Op::Shl | Op::Shr) { t.val() } else { r.ty.clone() };
        let (rl, rr) = if self.unchecked.contains(&(r as *const Expr)) { ((0, 0), (0, 0)) } else { (lr, r.rg) };
        let x = self.arith(op, &ty, old, &v, rl, rr, line);
        if t.small() { self.fit(&x, &ty, op_range(op, &ty, lr, r.rg), t, line) } else { x }
    }
    fn arith(&mut self, op: Op, ty: &Ty, l: &str, r: &str, rl: Rg, rr: Rg, line: usize) -> String {
        if overflows(op, ty, rl, rr) {
            let f = match op {
                Op::Add => "add",
                Op::Sub => "sub",
                _ => "mul",
            };
            self.n += 1;
            let t = format!("t{}", self.n);
            self.line(format!("int32_t {t}; if (__builtin_expect(__builtin_{f}_overflow({l}, {r}, &{t}), 0)) tn_panic(217, {line}, 0, 0);"));
            return t;
        }
        // gcc 12 and later take a number for 0.0 or for no -0.0 when they see an int become it, or its `fabs`, in the same
        // expression, and make `0.0 - (double)n` and `0.0 + -(double)n` -0.0 for n = 0. They do not look into a variable.
        if matches!(op, Op::Add | Op::Sub) && matches!(ty, Ty::Float | Ty::F32) {
            let sees = |v: &str| ["(double)", "(float)", "fabs", " ? "].iter().any(|w| v.contains(w));
            if sees(l) || sees(r) {
                let l = if sees(l) { self.atom(ty, l) } else { l.into() };
                let r = if sees(r) { self.atom(ty, r) } else { r.into() };
                return self.inline(ty, format!("{l} {} {r}", if op == Op::Add { "+" } else { "-" }));
            }
        }
        let v = match (op, ty) {
            (Op::Add, Ty::Str) => return self.tmp(ty, format!("tn_concat({l}, {r})")),
            (Op::Div | Op::Rem, _) if ty.is_integer() => {
                let (l, r) = (self.atom(ty, l), self.atom(ty, r));
                if within((0, 0), rr) {
                    self.line(format!("if (__builtin_expect({r} == 0, 0)) tn_panic(2, {line}, 0, 0);"));
                }
                if within((-1, -1), rr) && rl.0 == ty.rg().0 && !ty.unsigned() {
                    let least = match ty {
                        Ty::Int => "INT32_MIN",
                        Ty::Long => "INT64_MIN",
                        _ => "TN_I128_MIN",
                    };
                    self.line(format!("if (__builtin_expect({r} == -1 && {l} == {least}, 0)) tn_panic(3, {line}, 0, 0);"));
                }
                format!("{l} {} {r}", if op == Op::Div { "/" } else { "%" })
            }
            (Op::Shl, Ty::Int) => format!("(int32_t)((uint32_t){l} << ({r} & 31))"),
            (Op::Shr, Ty::Int) => format!("{l} >> ({r} & 31)"),
            (Op::Shl, Ty::I128 | Ty::U128) => format!("({})((tn_u128){l} << ({r} & 127))", self.ty(ty)),
            (Op::Shr, Ty::I128 | Ty::U128) => format!("{l} >> ({r} & 127)"),
            (Op::Shl, _) => format!("({})((uint64_t){l} << ({r} & 63))", self.ty(ty)),
            (Op::Shr, _) => format!("{l} >> ({r} & 63)"),
            _ => {
                let o = match op {
                    Op::Add => "+", Op::Sub => "-", Op::Mul => "*", Op::Div => "/",
                    Op::BitAnd => "&", Op::BitOr => "|", Op::BitXor => "^", _ => unreachable!(),
                };
                format!("{l} {o} {r}")
            }
        };
        self.inline(ty, v)
    }
    /// An index as 64 bits, safe to repeat. Parts that cannot overflow are computed as 64 bits too: clang
    /// does not know that, and needs it to see that a loop stays inside an array.
    fn index(&mut self, i: &Expr) -> String {
        let v = self.long(i);
        self.atom(&Ty::Long, &v)
    }
    fn long(&mut self, e: &Expr) -> String {
        if let (Ty::Int, EK::Bin(op @ (Op::Add | Op::Sub | Op::Mul), l, r)) = (&e.ty, &e.k) {
            if !overflows(*op, &e.ty, l.rg, r.rg) {
                let (a, b) = (self.long(l), self.long(r));
                return self.arith(*op, &Ty::Long, &a, &b, ANY, ANY, 0);
            }
        }
        let v = self.expr(e);
        if e.ty == Ty::Int { format!("(int64_t){v}") } else { v }
    }
    /// The check that the items i{k} to i{k} + n - 1 are inside, with one comparison; the line of each read is in `lines`.
    /// `long`: the line of an `int(i)` around the index, whose check is still to be made.
    fn outside(&mut self, k: usize, len: &str, n: usize, lines: &[String], long: Option<usize>) {
        let m = n - 1;
        let fits = long.map_or(String::new(), |l| format!("if ((int32_t)i{k} != i{k}) tn_panic(17, {l}, i{k}, {}); ", Ty::Int.kind()));
        self.line(format!("if (__builtin_expect((uint64_t)i{k} >= (uint64_t)({len} > {m} ? {len} - {m} : 0), 0)) {{ {fits}static const int64_t L[] = {{ {} }}; int64_t k = i{k} < 0 || i{k} >= {len} ? 0 : {len} - i{k}; tn_panic(1, L[k], i{k} + k, {len}); }}", lines.join(", ")));
    }
    /// A number put together from bytes that lie side by side, `u64(b[i])|u64(b[i+1])<<8|...` with b of type str or
    /// [u8]: one check for all of them, after which C compilers read the number at once. They do not find that
    /// themselves, because a check stands before each byte. Stops as the single reads do, at the first byte outside.
    fn bytes_at_once(&mut self, e: &Expr) -> Option<String> {
        let bits = match e.ty {
            Ty::Int => 32,
            Ty::Long | Ty::U64 => 64,
            _ => return None,
        };
        let mut terms = vec![];
        ored(e, &mut terms);
        let (mut of, mut lines) = (None, vec![]);
        for (k, t) in terms.iter().enumerate() {
            let k = k as i128;
            let byte = match &t.k {
                EK::Bin(Op::Shl, x, n) if k > 0 && t.ty == e.ty && matches!(n.k, EK::Int(n) if n == 8 * k && n < bits) => x,
                _ if k == 0 => *t,
                _ => return None,
            };
            let byte = byte_read(byte)?;
            let EK::Index(a, i) = &byte.k else { return None };
            if self.sure.contains_key(&(byte as *const Expr)) {
                return None;
            }
            let (from, plus) = match &i.k {
                EK::Bin(Op::Add, x, n) => match n.k {
                    EK::Int(n) => (&**x, n),
                    _ => return None,
                },
                _ => (&**i, 0),
            };
            let place = (var(a)?, var(from)?);
            if plus != k || of.is_some_and(|(x, _, _)| x != place) {
                return None;
            }
            of = of.or(Some((place, a, from)));
            lines.push(self.ln(byte.sp.line).to_string());
        }
        let (_, a, from) = of?;
        let n = lines.len();
        let av = self.expr(a);
        let iv = self.index(from);
        self.n += 1;
        let k = self.n;
        let (len, bytes) = match self.head(&av) {
            Some(h) if a.ty == Ty::Str => (format!("l{h}"), format!("(const uint8_t *)d{h}")),
            None if a.ty == Ty::Str => (format!("{av}->len"), format!("(const uint8_t *){av}->d")),
            Some(h) => (format!("l{h}"), format!("(const uint8_t *)d{h}")),
            None => (format!("{av}->len"), format!("(const uint8_t *){av}->p")),
        };
        self.line(format!("int64_t i{k} = {iv};"));
        self.outside(k, &len, n, &lines, None);
        self.line(format!("const uint8_t *p{k} = {bytes} + i{k};"));
        let v: Vec<String> = (0..n).map(|j| format!("(uint64_t)p{k}[{j}] << {}", 8 * j)).collect();
        Some(self.tmp(&e.ty, format!("({})({})", self.ty(&e.ty), v.join(" | "))))
    }
    /// address of an array item, after the bounds check
    fn item(&mut self, a: &Expr, i: &Expr, t: &Ty, line: usize) -> String {
        let av = self.expr(a);
        let iv = self.index(i);
        self.item_at(&av, &iv, t, line)
    }
    fn item_at(&mut self, av: &str, iv: &str, t: &Ty, line: usize) -> String {
        if let Some(h) = self.head(av) {
            self.line(format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t)l{h}, 0)) tn_panic(1, {line}, {iv}, l{h});"));
            return format!("(({} *)d{h})[{iv}]", self.item_ty(t));
        }
        self.line(format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t){av}->len, 0)) tn_panic(1, {line}, {iv}, {av}->len);"));
        format!("(({} *){av}->p)[{iv}]", self.item_ty(t))
    }

    /// key and key kind, as the map functions of the runtime take them
    fn key(&self, t: &Ty, k: &str) -> String {
        format!("(int64_t){k}, {}", key_str(t))
    }

    /// What a map entry holds for a value of type `t`.
    fn map_ty(&self, t: &Ty) -> String {
        if self.boxed(t) { format!("{} *", self.ty(t)) } else { self.ty(t) }
    }
    /// `m[key] = v` for a value struct: over the one that is there, see tn_map_put_box
    fn map_put_box(&mut self, map: &Ty, m: &str, key: &str, t: &Ty, v: &str, keep: Option<Target>) {
        let frees = keep.is_some_and(|t| self.keep.frees(t) && !self.keep.asks_leave(t));
        let how = frees as i32 + 2 * (self.p.deletes_boxes(map) != 0) as i32;
        let (ty, n, to) = (self.ty(t), crate::own::box_size(self.p, t), keep.map_or("0".into(), |k| k.to_string()));
        self.line(format!("*({ty} *)tn_map_put_box({m}, {key}, {n}, {to}, {how}) = {v};"));
    }
    fn map_put(&mut self, map: &Ty, m: &str, key: &str, t: &Ty, v: &str) {
        let ty = self.map_ty(t);
        if self.p.is_value(t) {
            return self.map_put_box(map, m, key, t, v, None);
        }
        let v = if self.boxed(t) { self.boxit(t, v, None) } else { v.into() };
        self.line(format!("*({ty} *)tn_map_put({m}, {key}) = {v};"));
    }
    /// A value struct where it is stored, as a C path (`((S_T *)d3)[i].f0`), so that reading a field of it reads
    /// only that field: clang then sees which fields a store can change. None when it is not stored in a place.
    fn vpath(&mut self, e: &Expr) -> Option<String> {
        match &e.k {
            EK::Var(_, id) => Some(format!("v{id}")),
            EK::Index(a, _) if matches!(a.ty, Ty::Arr(_)) => Some(self.lval(e)),
            EK::Field(x, _, _, i) => {
                let Ty::Struct(si) = x.ty else { unreachable!() };
                let f = self.fld(si, *i);
                if self.p.value(&x.ty).is_some() {
                    return self.vpath(x).map(|p| format!("{p}.{f}"));
                }
                let x = self.object(x);
                Some(format!("{x}->{f}"))
            }
            _ => None,
        }
    }
    /// A struct whose field is read or written: one that `delete` may have freed is checked first (src/delete.rs).
    fn object(&mut self, x: &Expr) -> String {
        let v = self.expr(x);
        let Ty::Struct(i) = x.ty else { return v };
        let Some(off) = self.live_mark(i) else { return v };
        let (n, ln) = (self.p.structs[i].name.clone(), self.ln(x.sp.line));
        self.tmp(&x.ty, format!("(S_{n} *)tn_live({v}, {off}, {ln})"))
    }
    /// Where the mark of a struct is, when its uses are checked for `delete`
    pub(crate) fn live_mark(&self, i: usize) -> Option<i64> {
        // proven by src/linear.rs: only other builds check that too
        self.p.mark_at(i, true).filter(|_| !(self.p.structs[i].own && self.dbg.is_none()))
    }
    /// A region that frees what it made begins, after its `tn_mark`: gives the code for its rounds and its end, for a
    /// program with `delete` (else empty).
    pub(crate) fn region(&mut self) -> (String, String) {
        if !self.p.has_delete() {
            return Default::default();
        }
        self.n += 1;
        let n = self.n;
        self.line(format!("int64_t dr{n} = tn_del_in();"));
        (format!(" tn_del_round(dr{n});"), format!(" tn_del_out(dr{n});"))
    }
    /// The region of a loop, until `leave`
    fn loop_region(&mut self) -> (String, String) {
        let (round, out) = self.region();
        if !out.is_empty() {
            self.regions.push(out.clone());
        }
        (round, out)
    }
    /// Before a `return` of a function without a region of its own: ends those of the loops around it
    fn leave_regions(&mut self) {
        if let Some(out) = self.regions.first() {
            self.line(out.trim_start().to_string());
        }
    }
    /// A place that C can assign to: a variable, a field, an item. Bounds checks come first.
    fn lval(&mut self, e: &Expr) -> String {
        let ln = self.ln(e.sp.line);
        match &e.k {
            EK::Var(_, id) => format!("v{id}"),
            EK::Field(x, _, _, i) if self.p.value(&x.ty).is_some() => {
                let f = self.fld(self.p.value(&x.ty).unwrap(), *i);
                let x = self.lval(x);
                format!("{x}.{f}")
            }
            EK::Field(x, _, _, i) => {
                let Ty::Struct(si) = x.ty else { unreachable!() };
                let f = self.fld(si, *i);
                let x = self.object(x);
                format!("{x}->{f}")
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let key = self.key(&k.ty, &kv);
                let ty = self.map_ty(&e.ty);
                let star = if self.boxed(&e.ty) { "*" } else { "" };
                self.n += 1;
                let p = format!("p{}", self.n);
                self.line(format!("{ty} *{p} = tn_map_at({m}, {key}, {ln});"));
                format!("({star}*{p})")
            }
            // in the loop for which `in_range` showed that all items are there: `ts[i].pos.x = ...`
            EK::Index(_, i) if self.sure.contains_key(&(e as *const Expr)) => {
                let d = self.sure[&(e as *const Expr)].clone();
                let iv = self.plain(i);
                let iv = self.atom(&Ty::Long, &iv);
                format!("(({} *){d})[{iv}]", self.item_ty(self.p.place(e)))
            }
            EK::Index(a, i) if a.ty != Ty::Str => self.item(a, i, self.p.place(e), ln),
            _ => {
                let v = self.expr(e);
                self.tmp(&e.ty, v)
            }
        }
    }

    /// The place `e`, and the line that finds it again when one of `after` may have changed it, see `lval_again`.
    fn lval_for(&mut self, e: &Expr, after: &[Expr]) -> (String, Option<String>) {
        if after.iter().all(|x| x.is_quiet(self.p)) { (self.lval(e), None) } else { self.lval_again(e) }
    }
    /// `lval` for a store whose value may change what is there. A field of a value struct in an array or a map: also the
    /// line that looks for that item or key again.
    fn lval_again(&mut self, e: &Expr) -> (String, Option<String>) {
        let ln = self.ln(e.sp.line);
        match &e.k {
            EK::Field(x, _, _, i) if self.p.value(&x.ty).is_some() => {
                let f = self.fld(self.p.value(&x.ty).unwrap(), *i);
                let (x, again) = self.lval_again(x);
                (format!("{x}.{f}"), again)
            }
            // an object that may be deleted by then
            EK::Field(x, _, _, i) if matches!(x.ty, Ty::Struct(s) if self.live_mark(s).is_some()) => {
                let Ty::Struct(s) = x.ty else { unreachable!() };
                let (f, off, ln) = (self.fld(s, *i), self.live_mark(s).unwrap(), self.ln(x.sp.line));
                let x = self.object(x);
                (format!("{x}->{f}"), Some(format!("tn_live({x}, {off}, {ln});")))
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let key = self.key(&k.ty, &kv);
                let ty = self.map_ty(&e.ty);
                let star = if self.boxed(&e.ty) { "*" } else { "" };
                self.n += 1;
                let p = format!("p{}", self.n);
                let find = format!("{p} = tn_map_at({m}, {key}, {ln});");
                self.line(format!("{ty} *{find}"));
                (format!("({star}*{p})"), Some(find))
            }
            EK::Index(a, i) if a.ty != Ty::Str && !self.sure.contains_key(&(e as *const Expr)) => {
                let av = self.expr(a);
                let iv = self.index(i);
                let check = |len: &str| format!("if (__builtin_expect((uint64_t){iv} >= (uint64_t){len}, 0)) tn_panic(1, {ln}, {iv}, {len});");
                // nothing in the loop changes the length of an array whose length is kept
                let check = self.head(&av).is_none().then(|| check(&format!("{av}->len")));
                (self.item_at(&av, &iv, self.p.place(e), ln), check)
            }
            _ => (self.lval(e), None),
        }
    }

    /// A recursive walk over borrowed data can pass the caller's arena through
    /// unchanged. Only a separate helper call or array growth needs a side arena.
    /// No local value may point into it after that statement.
    fn can_defer_arenas(&self, f: &Func, me: usize) -> bool {
        fn read(e: &Expr) -> bool {
            match &e.k {
                EK::Var(..) | EK::Int(_) | EK::Bool(_) | EK::Float(_) => true,
                EK::Field(x, ..) | EK::Not(x) | EK::Widen(x) | EK::Neg(x) => read(x),
                EK::Index(a, i) => matches!(a.ty, Ty::Arr(_) | Ty::Str) && read(a) && read(i),
                EK::Bin(_, a, b) => scalar(&a.ty) && scalar(&b.ty) && read(a) && read(b),
                EK::Call(_, _, args, Callee::Builtin(B::Len)) => args.iter().all(read),
                _ => false,
            }
        }
        fn walk(b: &[Stmt], c: &C, me: usize, recursive: &mut bool) -> bool {
            let outer = |t: Option<&Target>| matches!(t, Some(Target::OuterOr(_)));
            b.iter().all(|s| match &s.k {
                SK::Each(.., a, body, _) | SK::While(a, body) => read(a) && walk(body, c, me, recursive),
                SK::For(.., a, z, body, _) => read(a) && read(z) && walk(body, c, me, recursive),
                SK::Let(.., x, _) => read(x),
                SK::Assign(l, _, r) => scalar(&l.ty) && read(l) && read(r),
                SK::If(t, x, y) => read(t) && walk(x, c, me, recursive) && walk(y, c, me, recursive),
                SK::Match(m) => read(&m.on) && m.arms.iter().all(|a| a.value.is_none() && walk(&a.body, c, me, recursive)),
                SK::Expr(e) => match &e.k {
                    EK::Call(_, _, args, Callee::User(id)) => {
                        *recursive |= *id == me;
                        e.ty == Ty::Void && c.p.funcs[*id].ext.is_none() && args.iter().all(read)
                            && outer(c.keep.calls.get(&(e as *const Expr)))
                    }
                    EK::Call(_, _, args, Callee::Builtin(B::Push)) => {
                        scalar(&args[1].ty) && args.iter().all(read) && outer(c.keep.pushes.get(&(e as *const Expr)))
                    }
                    _ => false,
                },
                _ => false,
            })
        }
        let k = &self.keep;
        let mut recursive = false;
        k.takes && !k.loops.is_empty() && f.ret_ty == Ty::Void && !self.facts.tidy[me]
            && !self.facts.objc(me) && self.facts.back(me).none()
            && k.stores.is_empty() && k.reuse.is_empty() && k.outs.is_empty() && k.made.is_empty()
            && k.discard.is_empty() && k.drops.is_empty() && walk(&f.body, self, me, &mut recursive) && recursive
    }
    /// A nested loop that only reads local data and builds values directly in an outer
    /// arena needs no arena of its own. Leave the ownership plan of every store intact.
    fn no_round_data(&self, b: &[Stmt]) -> bool {
        fn reads(e: &Expr) -> bool {
            match &e.k {
                EK::Var(..) | EK::Int(_) | EK::Bool(_) | EK::Float(_) | EK::Str(_) => true,
                EK::Field(x, ..) | EK::Not(x) => reads(x),
                EK::Index(x, k) => reads(x) && reads(k),
                EK::Call(_, _, args, Callee::Builtin(B::Has | B::Get | B::Len)) => args.iter().all(reads),
                _ => false,
            }
        }
        // Kept constructors pass the target on to their fields. A nonempty map
        // evaluates its entries in the current arena, so it stays out.
        fn older(e: &Expr) -> bool {
            match &e.k {
                EK::Struct(_, fields) => fields.iter().all(|i| older(&i.val)),
                EK::Map(xs) => xs.is_empty(),
                _ => reads(e),
            }
        }
        b.iter().all(|s| {
            let at = s as *const Stmt;
            if self.keep.discard.contains_key(&at) || self.keep.drops.contains_key(&at) { return false; }
            match (&s.k, self.keep.stores.get(&at)) {
                (SK::If(c, x, y), None) => reads(c) && self.no_round_data(x) && self.no_round_data(y),
                (SK::Let(.., r, _) | SK::Assign(Expr { k: EK::Var(..), .. }, None, r), None) => reads(r),
                // A borrowed collection or struct assigned to a local only changes a pointer.
                // Keep the store in the plan: it also tells alias analysis what may be shared.
                (SK::Assign(Expr { k: EK::Var(..), .. }, None, r), Some(_)) => {
                    matches!(r.ty, Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_)) && reads(r)
                        && !self.keep.made.contains_key(&(r as *const Expr))
                }
                (SK::Assign(l, None, r), Some(Target::Loop(n))) if self.sides.contains(n) => {
                    matches!(&l.k, EK::Index(m, _) if matches!(m.ty, Ty::Map(..))) && reads(l)
                        && !self.boxed(self.p.place(l)) && !self.keep.made.contains_key(&(r as *const Expr)) && older(r)
                }
                _ => false,
            }
        })
    }
    /// For a loop that can free what each round made: sets the mark, and gives the code for the start of a round
    /// and after the loop.
    /// The second string goes after the loop: for a keep loop (own.rs) it leaves the side arena.
    fn cleaner(&mut self, s: &Stmt, cond: Option<&Expr>, body: &[Stmt]) -> (String, String) {
        if self.graph.as_ref().is_some_and(|g| g.at == s as *const Stmt as usize) {
            self.line("tn_side parent; tn_side_enter(&parent); char *round_mark = tn_mark();".into());
            let (round, out) = self.loop_region();
            return (format!("tn_release(round_mark);{round}"), format!("tn_side_exit(&parent);{out}"));
        }
        if self.call_arenas { return (String::new(), String::new()); }
        let side = self.keep.of_loop(s);
        // keep loops around this one that free what its rounds replaced
        let inner: String = self.keep.of_round(s).iter().map(|k| format!(" tn_side_round(&sv{k});")).collect();
        if let Some(k) = side {
            // A lazy split allocates its next piece outside the body.
            let simple = matches!(s.k, SK::For(..)) || matches!(&s.k, SK::Each(_, _, a, ..) if !own::lazy_split(a));
            if simple && !self.sides.is_empty() && inner.is_empty() && !self.keep.reuse.contains(&k)
                && !self.keep.over.contains(&k) && !self.facts.objc_body(cond, body) && self.no_round_data(body) {
                return (String::new(), String::new());
            }
        }
        let split = matches!(&s.k, SK::Each(_, _, a, ..) if own::lazy_split(a));
        if side.is_none() && !self.facts.cleans_making(cond, body, split) {
            return (inner, String::new());
        }
        self.n += 1;
        let n = self.n;
        // a loop that takes Objective-C objects: an autorelease pool in the region around it, drained every 64 rounds
        let pool = if self.facts.objc_body(cond, body) {
            self.line(format!("void *op{n} = tn_objc_loop(); int64_t oc{n} = 0;"));
            format!(" tn_objc_round(op{n}, &oc{n});")
        } else {
            String::new()
        };
        let exit = match side {
            Some(k) => {
                self.line(match (self.keep.over.contains(&k), self.keep.reuse.contains(&k)) {
                    (true, _) => format!("tn_side sv{k}; tn_side_enter_ks(&sv{k}, ks, ksd);"),
                    (_, true) => format!("tn_side sv{k}; tn_side_enter_f(&sv{k});"),
                    _ => format!("tn_side sv{k}; tn_side_enter(&sv{k});"),
                });
                self.sides.push(k);
                format!("tn_side_exit(&sv{k});")
            }
            None => String::new(),
        };
        self.line(format!("char *m{n} = tn_mark();"));
        let (round, out) = self.loop_region();
        let exit = exit + &out;
        match side {
            Some(k) if self.keep.reuse.contains(&k) => (format!("tn_release(m{n});{round} tn_side_round(&sv{k});{inner}{pool}"), exit),
            _ => (format!("tn_release(m{n});{round}{inner}{pool}"), exit),
        }
    }
    /// Before a `return` inside keep loops: they leave their side arenas, after a returned text is copied below
    /// them; a returned array or struct stays where it is, and the side arenas become part of the current arena
    /// (tn_side_drop). `v`: the returned value, which this may change.
    fn leave_sides(&mut self, s: &Stmt, v: Option<(&Ty, String)>) -> Option<String> {
        let Some(&outer) = self.sides.first() else { return v.map(|x| x.1) };
        if !self.keep.exits.contains(&(s as *const Stmt)) {
            let v = v.map(|(t, x)| self.tmp(t, x));
            self.line(format!("tn_side_drop(&sv{outer});"));
            return v;
        }
        let v = v.map(|(t, x)| if *t == Ty::Str { self.tmp(t, format!("tn_keep_str({x}, &sv{outer})")) } else { self.tmp(t, x) });
        for k in self.sides.clone().iter().rev() {
            self.line(format!("tn_side_exit(&sv{k});"));
        }
        v
    }
    /// After a loop, with the second string of `cleaner`
    fn leave(&mut self, exit: String) {
        if exit.contains("tn_side_exit") {
            self.sides.pop();
        }
        if exit.contains("tn_del_out") {
            self.regions.pop();
        }
        self.line(exit);
    }
    /// The value of a store, kept when the store goes into older data
    fn value(&mut self, e: &Expr, ty: &Ty, keep: Option<Target>) -> String {
        match keep {
            Some(t) => self.kept(e, ty, t),
            None => self.stored(e, ty),
        }
    }
    fn keep_str(&mut self, v: String, ty: &Ty, keep: Option<Target>) -> String {
        match keep {
            // an object gets a reference of the older arena (spec/modules/objc.md)
            Some(t) if *ty == Ty::Obj => self.tmp(&Ty::Obj, format!("tn_keep_obj({v}, {t})")),
            Some(t) if ty.counted() => self.tmp(ty, format!("tn_keep_handle({v}, {t})")),
            Some(t) if *ty == Ty::Str => {
                let f = self.keep.text(t);
                self.tmp(&Ty::Str, format!("{f}({v}, {t})"))
            }
            _ => v,
        }
    }
    /// Before a store that puts a filtered array back in its place: frees the items of `old` that are not in `new` (`Keep::rest`)
    fn drop_rest(&mut self, s: &Stmt, keep: Option<Target>, old: &str, new: &str) {
        if let (Some(t), Some(d)) = (keep, self.keep.of_rest(s)) {
            let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
            let leave = if self.keep.asks_leave(t) { leave(t) } else { "1".into() };
            self.line(format!("{{ static const int32_t D[] = {{ {} }}; tn_drop_rest({t}, {leave}, {old}, {new}, D); }}", d.join(", ")));
        }
    }
    /// Before a store that frees what it replaces (own.rs): frees `old`
    fn drop_old(&mut self, s: &Stmt, keep: Option<Target>, old: &str) {
        if let (Some(t), Some(d)) = (keep, self.keep.of_drop(s)) {
            let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
            let call = match t {
                // in a function that took the caller's arena: only when the caller lets it
                t if self.keep.asks_leave(t) => format!("tn_drop_ks({t}, {}, (void *)({old}), D)", leave(t)),
                _ => format!("tn_drop_in({t}, (void *)({old}), D)"),
            };
            self.line(format!("{{ static const int32_t D[] = {{ {} }}; {call}; }}", d.join(", ")));
        }
    }
    /// The shape of what a map store frees, as C, or 0
    fn drop_shape(&mut self, s: &Stmt) -> String {
        match self.keep.of_drop(s) {
            Some(d) => {
                self.n += 1;
                let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
                self.line(format!("static const int32_t D{}[] = {{ {} }};", self.n, d.join(", ")));
                format!("D{}", self.n)
            }
            None => "0".into(),
        }
    }
    /// A value stored into data of the arena below keep loop `t`
    fn kept(&mut self, e: &Expr, ty: &Ty, t: Target) -> String {
        if let Some(d) = self.keep.of_made(e) {
            let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
            let v = self.stored(e, ty);
            self.n += 1;
            self.line(format!("static const int32_t D{}[] = {{ {} }};", self.n, d.join(", ")));
            let n = self.n;
            return self.tmp(ty, format!("tn_keep_made({v}, {t}, D{n})"));
        }
        if matches!(e.k, EK::Struct(..) | EK::Array(_) | EK::Map(_)) || matches!(e.k, EK::Closure(_, ref a) if !a.is_empty()) || matches!(e.k, EK::Variant(_, _, ref a) if !a.is_empty() && !e.ty.is_plain_enum()) {
            self.keep_to = Some(t);
        }
        let v = self.stored(e, ty);
        self.keep_to = None;
        if e.ty == Ty::Obj || e.ty.counted() {
            return self.keep_str(v, &e.ty, Some(t));
        }
        if e.ty != Ty::Str {
            return v;
        }
        // in a loop that frees, a kept text is a copy of its own unless it is a literal
        let f = if matches!(e.k, EK::Str(_)) { "tn_keep_str" } else { self.keep.text(t) };
        self.tmp(&Ty::Str, format!("{f}({v}, {t})"))
    }

    /// `if (c) {`, where `a` is the code of the branch.
    fn test(&mut self, c: &Expr, a: &[Stmt]) {
        let c = self.expr(c);
        // a false contract (src/contracts.rs) is rare: its message goes out of the way
        let c = if crate::fast::stops(a) { format!("__builtin_expect(!!({c}), 0)") } else { c };
        self.line(format!("if ({c}) {{"));
    }
    /// One switch and one case block per `if let` exceed Clang's default 256 levels even within the parser limit.
    /// Keep the tests in order. The first branch taken skips all the remaining tests.
    fn chain(&mut self, mut s: &Stmt) {
        self.n += 1;
        let n = self.n;
        while let Some(next) = next_link(s) {
            self.mark(s);
            match &s.k {
                SK::If(c, a, _) => {
                    self.test(c, a);
                    self.block(a);
                    self.line(format!("goto past{n}; }}"));
                }
                SK::Match(m) => self.matching(m, "", Some(n)),
                _ => unreachable!(),
            }
            s = next;
        }
        // The last link still has its ordinary else branch, including any ownership cleanup.
        self.stmt(s);
        self.line(format!("past{n}:;"));
    }
    fn mark(&mut self, s: &Stmt) {
        if let Some(d) = self.dbg {
            if !self.o.is_empty() && !self.o.ends_with('\n') {
                self.o.push('\n');
            }
            self.o.push_str(&d.directive(s.sp.line));
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        if matches!(s.k, SK::If(..) | SK::Match(_)) && long_chain(s) {
            return self.chain(s);
        }
        self.mark(s);
        match &s.k {
            SK::Conc(_) => unreachable!("lowered by conc.rs"),
            SK::Let(_, _, _, _, _, e, id) => {
                let v = match self.keep.of_let(s, *id) {
                    Some(t) => self.kept(e, &e.ty, t), // see `born` in own.rs
                    None => {
                        self.here = self.keep.stack.contains_key(id).then_some(*id);
                        self.expr(e)
                    }
                };
                self.line(format!("v{id} = {v};"));
                if self.grow.contains(id) {
                    self.line(format!("own{id} = 0;"));
                }
            }
            SK::Assign(l, op, r) => {
                // left side first, then the value, then the bounds check and store
                let ln = self.ln(l.sp.line);
                let pt = self.p.place(l);
                let keep = self.keep.of_store(s);
                if let EK::Var(_, id) = l.k {
                    if self.grow.contains(&id) {
                        if let Some(x) = appended(id, *op, r) {
                            let mut v: Vec<String> = x.iter().map(|x| self.piece(x)).collect();
                            if v.len() > 1 && v.contains(&format!("v{id}")) {
                                v = vec![self.concat(&v)]; // the variable changes with the first piece
                            }
                            for x in v {
                                match keep {
                                    Some(t) => self.line(format!("v{id} = tn_append_in(v{id}, own{id}, {x}, {t}); own{id} = 1;")),
                                    None => self.line(format!("v{id} = tn_append(v{id}, own{id}, {x}); own{id} = 1;")),
                                }
                            }
                        } else if let (Some(t), None) = (keep, op) {
                            let v = self.expr(r);
                            self.line(format!("v{id} = tn_set_in(v{id}, own{id}, {v}, {t}); own{id} = 1;"));
                        } else {
                            let v = self.value(r, pt, keep);
                            self.line(format!("v{id} = {v}; own{id} = 0;"));
                        }
                        return;
                    }
                }
                let mut again = None;
                let place = match &l.k {
                    EK::Var(_, id) => format!("v{id}"),
                    EK::Field(x, _, _, i) => match self.cached_field(x, *i) {
                        Some(c) => c,
                        None => {
                            let (place, find) = self.lval_for(l, std::slice::from_ref(r));
                            again = find;
                            place
                        }
                    },
                    EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                        let m = self.expr(a);
                        let kv = self.expr(k);
                        let key = self.key(&k.ty, &kv);
                        let Some(op) = op else {
                            self.undeleted(&a.ty, &m, self.ln(l.sp.line));
                            self.found = None;
                            let rv = match (var(a), var(k)) {
                                (Some(m), Some(k)) if r.is_simple() && !pt.small() && !pt.is_128() && (keep.is_none() || scalar(pt)) => self.value_of_get(r, m, k),
                                _ => self.value(r, pt, keep),
                            };
                            if self.p.is_value(pt) {
                                self.found = None;
                                return self.map_put_box(&a.ty, &m, &key, pt, &rv, keep);
                            }
                            let drops = keep.filter(|t| self.keep.asks_leave(*t)).zip(self.keep.of_drop(s));
                            if let Some((t, d)) = drops {
                                let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
                                // the value it replaces, freed when the caller lets it (`drop_old`): never through `get`'s place
                                self.found = None;
                                let ty = self.map_ty(pt);
                                let rv = if self.boxed(pt) { self.boxit(pt, &rv, keep) } else { rv };
                                self.line(format!("{{ static const int32_t D[] = {{ {} }}; *({ty} *)tn_map_put_ks({m}, {key}, {t}, {}, D) = {rv}; }}", d.join(", "), leave(t)));
                                return;
                            }
                            if let Some((_, _, p)) = self.found.take() {
                                // `get` found the place of the value, and nothing changed the map since
                                self.line(format!("if ({p}) *{p} = {rv}; else"));
                            }
                            match keep {
                                // the arena of the caller frees only when the caller lets it: tn_drop_ks above
                                Some(t) if self.keep.frees(t) && !self.keep.asks_leave(t) => {
                                    let ty = self.map_ty(pt);
                                    let rv = if self.boxed(pt) { self.boxit(pt, &rv, Some(t)) } else { rv };
                                    let d = self.drop_shape(s);
                                    self.line(format!("*({ty} *)tn_map_put_drop({m}, {key}, {t}, {d}) = {rv};"));
                                }
                                Some(t) => {
                                    let ty = self.map_ty(pt);
                                    let rv = if self.boxed(pt) { self.boxit(pt, &rv, Some(t)) } else { rv };
                                    self.line(format!("*({ty} *)tn_map_put_in({m}, {key}, {t}) = {rv};"));
                                }
                                None => self.map_put(&a.ty, &m, &key, pt, &rv),
                            }
                            return;
                        };
                        let ty = self.map_ty(pt);
                        self.n += 1;
                        let p = format!("t{}", self.n);
                        self.line(format!("{ty} *{p} = tn_map_at({m}, {key}, {ln});"));
                        let old = self.tmp(&l.ty, format!("{}*{p}", if self.boxed(pt) { "*" } else { "" }));
                        let v = self.update(*op, pt, &old, r, ln, pt.rg());
                        let v = self.keep_str(v, pt, keep);
                        if !r.is_simple() {
                            // the map may have changed in between
                            self.line(format!("{p} = tn_map_at({m}, {key}, {ln});"));
                        }
                        let v = if self.boxed(pt) { self.boxit(pt, &v, keep) } else { v };
                        self.drop_old(s, keep, &format!("*(void **){p}"));
                        self.line(format!("*{p} = {v};"));
                        return;
                    }
                    EK::Index(a, i) => {
                        if let Some(d) = self.sure.get(&(l as *const Expr)).cloned() {
                            let iv = self.plain(i);
                            let iv = self.atom(&Ty::Long, &iv);
                            let p = format!("(({} *){d})[{iv}]", self.item_ty(pt));
                            let v = if let Some(op) = op {
                                let old = self.tmp(&l.ty, p.clone());
                                let v = self.update(*op, pt, &old, r, ln, pt.rg());
                                self.keep_str(v, pt, keep)
                            } else {
                                self.value(r, pt, keep)
                            };
                            self.drop_rest(s, keep, &p, &v);
                            self.drop_old(s, keep, &p);
                            self.line(format!("{p} = {v};"));
                            return;
                        }
                        let av = self.expr(a);
                        let iv = self.index(i);
                        if let Some(op) = op {
                            let p = self.item_at(&av, &iv, pt, ln);
                            let old = self.tmp(&l.ty, p.clone());
                            let v = self.update(*op, pt, &old, r, ln, pt.rg());
                            let v = self.keep_str(v, pt, keep);
                            let p = if r.is_simple() { p } else { self.item_at(&av, &iv, pt, ln) };
                            self.drop_old(s, keep, &p);
                            self.line(format!("{p} = {v};"));
                        } else {
                            let rv = self.value(r, pt, keep);
                            let p = self.item_at(&av, &iv, pt, ln);
                            self.drop_rest(s, keep, &p, &rv);
                            self.drop_old(s, keep, &p);
                            self.line(format!("{p} = {rv};"));
                        }
                        return;
                    }
                    _ => unreachable!(),
                };
                let v = match op {
                    Some(op) => {
                        // only this statement sets a variable, so it needs no copy of the old value
                        let old = if matches!(l.k, EK::Var(..)) { place.clone() } else { self.tmp(&l.ty, place.clone()) };
                        if l.ty == Ty::Str {
                            let mut v = vec![];
                            chain(r, &mut v);
                            let v: Vec<String> = std::iter::once(old).chain(v.iter().map(|x| self.piece(x))).collect();
                            let v = self.concat(&v);
                            let v = self.keep_str(v, pt, keep);
                            again.into_iter().for_each(|x| self.line(x));
                            self.drop_old(s, keep, &place);
                            self.line(format!("{place} = {v};"));
                            return;
                        }
                        self.update(*op, pt, &old, r, ln, l.rg)
                    }
                    None => self.value(r, pt, keep),
                };
                again.into_iter().for_each(|x| self.line(x));
                self.drop_rest(s, keep, &place, &v);
                self.drop_old(s, keep, &place);
                self.line(format!("{place} = {v};"));
            }
            SK::Expr(e) if self.call_arenas && matches!(e.k, EK::Call(_, _, _, Callee::User(id)) if id != self.next.0) => {
                // All arguments are borrowed. Keep the helper's temporary allocations
                // apart from its writes, with exactly the target chosen by own.rs.
                let Target::OuterOr(k) = self.keep.calls[&(e as *const Expr)] else { unreachable!() };
                self.line(format!("{{ tn_side sv{k}; tn_side_enter(&sv{k}); char *mark = tn_mark();"));
                let out = self.region().1;
                self.expr(e);
                self.line(format!("tn_release(mark);{out} tn_side_exit(&sv{k}); }}"));
            }
            SK::Expr(e) => {
                self.expr(e);
            }
            SK::If(c, a, b) => {
                self.test(c, a);
                self.block(a);
                if let Some(&(v, t, _)) = self.keep.discard.get(&(s as *const Stmt)) {
                    self.line("} else {".into());
                    self.drop_old(s, Some(t), &format!("v{v}"));
                } else if !b.is_empty() {
                    self.line("} else {".into());
                    self.block(b);
                }
                self.line("}".into());
            }
            SK::While(c, b) => {
                if self.dbg.is_none() && self.keep.of_round(s).is_empty() && self.keep.of_loop(s).is_none() {
                    if let Some(scan) = bit_scan(c, b, self.locals) {
                        self.line(scan);
                        return;
                    }
                }
                let steady = if self.facts.expr(c).resizes { None } else { self.facts.steady(b) };
                let heads = steady.as_ref().map(|s| self.read_heads(b, s)).unwrap_or(self.heads.len());
                let (free, exit) = self.cleaner(s, Some(c), b);
                if self.dbg.is_none() && free.is_empty() && exit.is_empty() {
                    if let Some((guard, sure, step)) = steady.as_ref().and_then(|s| self.in_stride(c, b, s)) {
                        // a C compiler takes a branch after many tests for a rare one, and makes no vectors there
                        self.line(format!("if (__builtin_expect({guard}, 1)) {{\nfor (;;) {{"));
                        let test = self.expr(c);
                        self.line(format!("if (!{test}) break;"));
                        self.sure = sure;
                        self.unchecked.insert(step);
                        self.body(b);
                        self.sure.clear();
                        self.unchecked.clear();
                        self.line("} else".into());
                    }
                }
                self.line(format!("for (;;) {{ {free}"));
                let c = self.expr(c);
                self.line(format!("if (!{c}) break;"));
                self.body(b);
                self.line(free);
                self.leave(exit);
                self.heads.truncate(heads);
            }
            SK::For(_, _, a, b, body, id) => {
                let by_len = matches!(b.k, EK::Call(_, _, _, Callee::Builtin(B::Len)));
                let plan = if self.caching { None } else { cache::plan(body, self.locals, &self.p.structs) };
                let unroll = !self.caching && (by_len && (plan.is_some() || cache::inside(body, self.locals, &self.p.structs))
                    || small_pairs(self.p, a, b, *id, body));
                let unroll = if unroll { "TN_UNROLL\n" } else { "" };
                let a = self.expr(a);
                let of = &b.ty;
                let b = self.expr(b);
                // the body may change variables used in the bound, so read it once
                let b = if b.bytes().all(|c| c.is_ascii_digit()) { b } else { self.tmp(of, b) };
                let steady = self.facts.steady(body);
                let heads = steady.as_ref().map(|s| self.read_heads(body, s)).unwrap_or(self.heads.len());
                let (free, exit) = self.cleaner(s, None, body);
                let a = self.atom(of, &a);
                let counts = steady.as_ref().filter(|_| *of != Ty::U64).map(|s| self.counts(body, s, &format!("tn_counts_in({{v}}, {{d}}, {a}, {b})")));
                let quick = steady.filter(|_| *of != Ty::U64).and_then(|s| self.in_range(*id, &a, &b, body, &s));
                let quick = match (quick, counts) {
                    (None, None | Some((_, None))) => None,
                    (Some((t, sure)), None | Some((_, None))) => Some((t, sure, HashSet::new())),
                    (q, Some((rs, Some(c)))) => Some(match q {
                        Some((t, sure)) => (format!("{t} && {c}"), sure, rs),
                        None => (c, Sure::new(), rs),
                    }),
                };
                let keep = plan.as_ref().map(|p| self.keep(p));
                let plan = plan.as_ref().zip(keep.as_ref());
                if let Some((test, sure, rs)) = quick {
                    self.line(format!("if ({}) {{\n{unroll}for (v{id} = {a}; v{id} < {b}; v{id}++) {{ {free}", self.quick(&format!("__builtin_expect({test}, 1)"), &test)));
                    self.sure = sure;
                    self.unchecked = rs;
                    self.loop_body(body, plan);
                    self.sure.clear();
                    self.unchecked.clear();
                    self.line("} else {".into());
                } else {
                    self.line("{".into());
                }
                self.line(format!("{unroll}for (v{id} = {a}; v{id} < {b}; v{id}++) {{ {free}"));
                self.loop_body(body, plan);
                self.line(format!("{free}\n}}"));
                if let Some((p, k)) = plan {
                    self.line(self.store_kept(p.a, k));
                }
                self.leave(exit);
                self.heads.truncate(heads);
            }
            SK::Each(_, _, a, body, id) if crate::own::lazy_split(a) => {
                // the pieces one by one, without the array (see tn_split_next): the loop cannot name the array, and
                // a loop that frees per round stores nothing it made (Facts::cleans), and a keep loop keeps a piece it
                // stores (own.rs takes it as made in the round)
                let EK::Call(_, _, args, _) = &a.k else { unreachable!() };
                let ln = self.ln(a.sp.line);
                let x = self.expr(&args[0]);
                let x = self.tmp(&Ty::Str, x);
                let sep = self.expr(&args[1]);
                let sep = self.tmp(&Ty::Str, sep);
                let (free, exit) = self.cleaner(s, None, body);
                self.line(format!("int64_t at{x} = 0;\nfor (;;) {{ {free}\ntn_str *p{x} = tn_split_next({x}, {sep}, &at{x}, {ln});\nif (!p{x}) break;\nv{id} = p{x};"));
                let heads = self.heads.len();
                self.body(body);
                self.line(free);
                self.leave(exit);
                self.heads.truncate(heads);
                if fresh_text(&args[0]) {
                    self.line(format!("tn_drop_text({x});"));
                }
            }
            SK::Each(_, _, a, body, id) => {
                let v = self.expr(a);
                // a copy: the body may assign to the variable that held the array
                let x = self.tmp(&a.ty, v);
                let item = match &a.ty {
                    Ty::Arr(t) => format!("(({} *){x}->p)[i{x}]", self.item_ty(t)),
                    _ => format!("(uint8_t){x}->d[i{x}]"),
                };
                let steady = self.facts.steady(body);
                let len = if steady.is_some() || a.ty == Ty::Str { self.tmp(&Ty::Int, format!("{x}->len")) } else { format!("{x}->len") };
                let counts = steady.as_ref().map(|s| self.counts(body, s, &format!("tn_counts({{v}}, {{d}}, {len})")));
                let mut heads = self.heads.len();
                if let Some(mut s) = steady {
                    s.changed.insert(*id);
                    heads = self.read_heads(body, &s);
                }
                let (free, exit) = self.cleaner(s, None, body);
                if let Some((rs, Some(test))) = counts {
                    // a copy of the loop without overflow checks of its counters
                    self.line(format!("if ({}) {{\nfor (int64_t i{x} = 0; i{x} < {len}; i{x}++) {{ {free}\nv{id} = {item};", self.quick(&test, &test)));
                    self.unchecked = rs;
                    self.body(body);
                    self.unchecked.clear();
                    self.line(format!("{free}\n}} else"));
                }
                self.line(format!("for (int64_t i{x} = 0; i{x} < {len}; i{x}++) {{ {free}\nv{id} = {item};"));
                self.body(body);
                self.line(free);
                self.leave(exit);
                self.heads.truncate(heads);
            }
            SK::Return(e) => match e {
                Some(e) => {
                    if let Some(&k) = self.keep.below.get(&(s as *const Stmt)) {
                        self.keep_to = Some(Target::Loop(k));
                    }
                    let v = self.expr(e);
                    self.keep_to = None;
                    let v = self.leave_sides(s, Some((&e.ty, v))).unwrap();
                    if self.tidy.is_some() {
                        let v = self.tmp(&e.ty, v);
                        self.line(format!("tn_release(mark);{} return {v};", self.region_out));
                    } else if self.regions.is_empty() {
                        self.line(format!("return {v};"));
                    } else {
                        let v = self.tmp(&e.ty, v);
                        self.leave_regions();
                        self.line(format!("return {v};"));
                    }
                }
                None => {
                    self.leave_sides(s, None);
                    if self.tidy.is_none() {
                        self.leave_regions();
                    }
                    self.line(if self.tidy.is_some() { format!("{{ tn_release(mark);{} return; }}", self.region_out) } else { "return;".into() });
                }
            },
            SK::Break if self.in_switch => {
                let l = self.loops.last_mut().unwrap();
                l.1 = true;
                let n = l.0;
                self.line(format!("goto end{n};"));
            }
            SK::Break => self.line("break;".into()),
            SK::Continue => self.line("continue;".into()),
            SK::Assert(e) => {
                let ln = self.ln(s.sp.line);
                if let EK::Bin(op, l, r) = &e.k {
                    if op.is_cmp() {
                        let a = self.peek(l);
                        let a = self.atom(&l.ty, &a);
                        let b = self.peek(r);
                        let b = self.atom(&l.ty, &b);
                        let c = self.cmp(*op, &l.ty, &a, &b);
                        let (a, b) = (self.to_str(&l.ty, &a), self.to_str(&l.ty, &b));
                        self.line(format!("if (__builtin_expect(!{c}, 0)) tn_assert_cmp({ln}, {a}, {b});"));
                        return;
                    }
                }
                let c = self.expr(e);
                self.line(format!("if (__builtin_expect(!{c}, 0)) tn_panic(8, {ln}, 0, 0);"));
            }
            SK::Match(m) => self.matching(m, "", None),
        }
    }
    /// The counters of a loop (fast::counters) and the test, made from `form` with {v} and {d}, under which none
    /// of them overflows; no test when there are none.
    fn counts(&mut self, body: &[Stmt], s: &crate::fast::Steady, form: &str) -> (HashSet<*const Expr>, Option<String>) {
        let cs = crate::fast::counters(body, s);
        let tests: Vec<String> = cs.iter().map(|(v, d, _)| form.replace("{v}", &format!("v{v}")).replace("{d}", &format!("INT64_C({d})"))).collect();
        let rs = cs.into_iter().flat_map(|c| c.2).collect();
        (rs, (!tests.is_empty()).then(|| tests.join(" && ")))
    }
    /// The body of a loop and its closing brace.
    fn body(&mut self, b: &[Stmt]) {
        self.loop_body(b, None);
    }
    /// Locals for the fields of a plan, read before the loop
    fn keep(&mut self, p: &cache::Plan) -> Vec<(usize, String)> {
        let Ty::Struct(s) = self.locals[p.a] else { unreachable!() };
        self.n += 1;
        let n = self.n;
        p.fields
            .iter()
            .map(|f| {
                let t = self.ty(&self.p.structs[s].tys[*f]);
                self.line(format!("{t} k{n}_{f} = v{}->{};", p.a, self.fld(s, *f)));
                (*f, format!("k{n}_{f}"))
            })
            .collect()
    }
    fn store_kept(&self, a: usize, k: &[(usize, String)]) -> String {
        let Ty::Struct(s) = self.locals[a] else { unreachable!() };
        k.iter().map(|(f, c)| format!("v{a}->{} = {c};", self.fld(s, *f))).collect::<Vec<_>>().join(" ")
    }
    fn load_kept(&self, a: usize, k: &[(usize, String)]) -> String {
        let Ty::Struct(s) = self.locals[a] else { unreachable!() };
        k.iter().map(|(f, c)| format!("{c} = v{a}->{};", self.fld(s, *f))).collect::<Vec<_>>().join(" ")
    }
    /// The local that holds field `f` of `x` now, if one does.
    fn cached_field(&self, x: &Expr, f: usize) -> Option<String> {
        let (a, k) = self.cached.as_ref()?;
        if var(x) != Some(*a) {
            return None;
        }
        k.iter().find(|c| c.0 == f).map(|c| c.1.clone())
    }
    /// The statements of a loop body, with the fields of a plan in locals where that is safe.
    fn plan_body(&mut self, b: &[Stmt], plan: Option<(&cache::Plan, &Vec<(usize, String)>)>) {
        let Some((p, k)) = plan else { return self.block(b) };
        let was = std::mem::replace(&mut self.caching, true);
        self.block(&b[..p.lead]);
        let rest = &b[p.lead..];
        if !p.others.is_empty() {
            let same: Vec<String> = p.others.iter().map(|v| format!("v{v} == v{}", p.a)).collect();
            self.line(format!("if (__builtin_expect({}, 0)) {{ {}", same.join(" || "), self.store_kept(p.a, k)));
            self.block(rest);
            self.line(format!("{} }} else {{", self.load_kept(p.a, k)));
        }
        self.cached = Some((p.a, k.clone()));
        self.block(rest);
        self.cached = None;
        if !p.others.is_empty() {
            self.line("}".into());
        }
        self.caching = was;
    }
    fn loop_body(&mut self, b: &[Stmt], plan: Option<(&cache::Plan, &Vec<(usize, String)>)>) {
        self.n += 1;
        self.loops.push((self.n, false));
        let old = std::mem::replace(&mut self.in_switch, false);
        self.plan_body(b, plan);
        self.in_switch = old;
        self.line("}".into());
        if let Some((n, true)) = self.loops.pop() {
            self.line(format!("end{n}:;"));
        }
    }
    /// `out` is the variable that gets the value, or empty. `past`: this is an `if let` of a chain (fn chain), and what is
    /// after its `else` follows behind it.
    fn matching(&mut self, m: &Match, out: &str, past: Option<usize>) {
        let x = self.expr(&m.on);
        // a copy: an arm may assign to the variable that held the value
        let x = self.tmp(&m.on.ty, x);
        if m.on.ty == Ty::Str {
            // all literals first, then one chain of comparisons
            let tests: Vec<String> = m
                .arms
                .iter()
                .map(|a| {
                    let lit = |k: &Key| if let Key::Str(s) = k { self.expr(&Expr { k: EK::Str(s.clone()), sp: a.sp, ty: Ty::Str, paren: false, height: 0, rg: ANY }) } else { unreachable!() };
                    let keys: Vec<String> = a.keys.iter().map(lit).collect();
                    if a.rest { "1".into() } else { keys.iter().map(|k| format!("tn_streq({x}, {k})")).collect::<Vec<_>>().join(" || ") }
                })
                .collect();
            for (a, t) in m.arms.iter().zip(tests) {
                self.line(format!("if ({t}) {{"));
                self.arm(a, out);
                self.line("} else".into());
            }
            self.line("__builtin_unreachable();".into());
            return;
        }
        let of = match m.on.ty {
            Ty::Enum(i, 0) => Some(i),
            _ => None,
        };
        let value = self.p.is_value(&m.on.ty);
        self.line(format!("switch ({x}{}) {{", if value { ".tag" } else if of.is_some() { "->tag" } else { "" }));
        let old = std::mem::replace(&mut self.in_switch, true);
        for a in &m.arms {
            for k in &a.keys {
                let Key::Int(v) = k else { unreachable!() };
                self.line(if *v == i64::MIN { "case INT64_MIN:".into() } else { format!("case INT64_C({v}):") });
            }
            self.line(if a.rest { "default: {" } else { "{" }.into());
            for (i, id) in &a.binds {
                let Key::Int(v) = a.keys[0] else { unreachable!() };
                if value {
                    self.line(format!("v{id} = {x}.v{v}_{i};"));
                } else {
                    self.line(format!("v{id} = ((V{}_{v} *){x})->f{i};", of.unwrap()));
                }
            }
            match past {
                None => self.arm(a, out),
                Some(n) if std::ptr::eq(a, &m.arms[0]) => {
                    self.block(&a.body);
                    self.line(format!("goto past{n};"));
                }
                Some(_) => {}
            }
            self.line("break;\n}".into());
        }
        if !m.arms.iter().any(|a| a.rest) {
            self.line("default: __builtin_unreachable();".into());
        }
        self.in_switch = old;
        self.line("}".into());
    }
    fn arm(&mut self, a: &Arm, out: &str) {
        self.block(&a.body);
        if let Some(e) = &a.value {
            let v = self.expr(e);
            self.line(format!("{out} = {v};"));
        } else if out != "" {
            self.line("__builtin_unreachable();".into()); // the checker proved it
        }
    }
    /// The new value in `m[k] = r`. Keeps the place that `get(m, k, ...)` finds if it runs in any case.
    fn value_of_get(&mut self, r: &Expr, m: usize, k: usize) -> String {
        match &r.k {
            EK::Call(_, _, a, Callee::Builtin(B::Get)) if var(&a[0]) == Some(m) && var(&a[1]) == Some(k) => {
                let v = self.expr(r);
                self.found = Some((m, k, format!("p{}", self.n - 1)));
                v
            }
            EK::Bin(op, l, x) if *op != Op::And && *op != Op::Or && !op.is_cmp() && r.ty != Ty::Str => {
                let a = self.value_of_get(l, m, k);
                let b = self.expr(x);
                self.arith(*op, &r.ty, &a, &b, l.rg, x.rg, self.ln(r.sp.line))
            }
            _ => self.expr(r),
        }
    }
    fn to_str(&self, t: &Ty, v: &str) -> String {
        match t {
            Ty::Int | Ty::Long => format!("tn_str_int({v})"),
            Ty::U64 => format!("tn_str_u64({v})"),
            Ty::I128 => format!("tn_str_i128({v})"),
            Ty::U128 => format!("tn_str_u128({v})"),
            Ty::Float => format!("tn_str_float({v})"),
            Ty::F32 => format!("tn_str_f32({v})"),
            Ty::Bool => format!("tn_str_bool({v})"),
            Ty::Arr(_) => format!("tn_str_bytes({v})"),
            Ty::Enum(i, _) => format!("tn_name((tn_str *)&names{i}, {v})"),
            _ => v.into(),
        }
    }
    fn cmp(&mut self, op: Op, t: &Ty, l: &str, r: &str) -> String {
        // the value of a float literal in C
        let lit = |x: &str| x.trim_matches(['(', ')']).trim_end_matches('f').parse::<f64>().ok();
        let v = match (op, t) {
            (Op::Eq, Ty::Str) => format!("(uint8_t)tn_streq({l}, {r})"),
            (Op::Ne, Ty::Str) => format!("(uint8_t)!tn_streq({l}, {r})"),
            (_, Ty::Str) => {
                let o = match op {
                    Op::Lt => "<", Op::Le => "<=", Op::Gt => ">", _ => ">=",
                };
                format!("(uint8_t)(tn_strcmp({l}, {r}) {o} 0)")
            }
            // a side that may be a constant zero needs tn_lt, see there
            (Op::Lt | Op::Gt, Ty::Float | Ty::F32) if ![l, r].iter().any(|x| lit(x).is_some_and(|v| v != 0.0)) => {
                let (x, y) = if op == Op::Lt { (l, r) } else { (r, l) };
                format!("(uint8_t)tn_lt_{}({x}, {y})", if *t == Ty::F32 { "f32" } else { "f64" })
            }
            _ => {
                let o = match op {
                    Op::Eq => "==", Op::Ne => "!=", Op::Lt => "<", Op::Le => "<=", Op::Gt => ">", _ => ">=",
                };
                format!("{l} {o} {r}")
            }
        };
        self.inline(&Ty::Bool, v)
    }

    pub fn expr(&mut self, e: &Expr) -> String {
        let ln = self.ln(e.sp.line);
        match &e.k {
            EK::Int(v) => match e.ty {
                Ty::Int if *v == i32::MIN as i128 => "INT32_MIN".into(),
                Ty::Int if *v < 0 => format!("({v})"),
                Ty::Int => format!("{v}"),
                Ty::U64 => format!("UINT64_C({v})"),
                Ty::I128 | Ty::U128 => format!("(({})((tn_u128)UINT64_C({}) << 64 | UINT64_C({})))", self.ty(&e.ty), (*v >> 64) as u64, *v as u64),
                _ if *v == i64::MIN as i128 => "INT64_MIN".into(),
                _ => format!("INT64_C({v})"),
            },
            EK::Widen(x) => {
                let v = self.expr(x);
                format!("(({}){v})", self.ty(&e.ty))
            }
            EK::Float(v) if v.is_infinite() => format!("(({}){}INFINITY)", self.ty(&e.ty), if *v < 0.0 { "-" } else { "" }),
            EK::Float(v) if v.is_nan() => format!("(({})NAN)", self.ty(&e.ty)),
            EK::Float(v) if e.ty == Ty::F32 => format!("({:?}f)", *v as f32),
            EK::Float(v) => format!("({v:?})"),
            EK::Bool(v) => format!("{}", *v as i32),
            EK::Str(s) => {
                self.n += 1;
                let n = self.n;
                let b = c_str(s);
                let _ = writeln!(self.o, "static const struct {{ int32_t len; char d[{}]; }} s{n} = {{ {}, {{ {b}0 }} }};", s.len() + 1, s.len());
                format!("((tn_str *)&s{n})")
            }
            // locals change only in statements, never in the middle of an expression
            EK::Var(_, id) => {
                if !self.part && self.grow.contains(id) {
                    self.line(format!("own{id} = 0;")); // the text may be kept, so it must not change any more
                }
                format!("v{id}")
            }
            EK::Neg(x) => {
                let v = self.expr(x);
                if overflows(Op::Sub, &e.ty, (0, 0), x.rg) {
                    return self.arith(Op::Sub, &e.ty, "0", &v, (0, 0), x.rg, ln);
                }
                self.inline(&e.ty, format!("- {v}"))
            }
            EK::Inv(x) => {
                let v = self.expr(x);
                self.inline(&e.ty, format!("~{v}"))
            }
            EK::Not(x) => {
                let v = self.expr(x);
                self.inline(&Ty::Bool, format!("!{v}"))
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                let t = self.tmp(&Ty::Bool, l);
                self.line(format!("if ({}{t}) {{", if *op == Op::And { "" } else { "!" }));
                let r = self.expr(r);
                self.line(format!("{t} = {r};\n}}"));
                t
            }
            EK::Bin(Op::Add, ..) if e.ty == Ty::Str => {
                let mut v = vec![];
                chain(e, &mut v);
                let v: Vec<String> = v.iter().map(|x| self.piece(x)).collect();
                self.concat(&v)
            }
            EK::Bin(op, l, r) => {
                if *op == Op::BitOr {
                    if let Some(v) = self.bytes_at_once(e) {
                        return v;
                    }
                }
                let a = self.peek(l);
                let b = self.peek(r);
                if op.is_cmp() {
                    self.cmp(*op, &l.ty, &a, &b)
                } else {
                    self.arith(*op, &e.ty, &a, &b, l.rg, r.rg, ln)
                }
            }
            EK::Index(a, i) if a.ty == Ty::Str => {
                let a = self.peek(a);
                let i = self.index(i);
                let (len, bytes) = self.head(&a).map_or((format!("{a}->len"), format!("{a}->d")), |h| (format!("l{h}"), format!("((char *)d{h})")));
                self.line(format!("if (__builtin_expect((uint64_t){i} >= (uint64_t){len}, 0)) tn_panic(1, {ln}, {i}, {len});"));
                self.tmp(&Ty::Int, format!("(uint8_t){bytes}[{i}]"))
            }
            EK::Index(a, k) if matches!(a.ty, Ty::Map(..)) => {
                let m = self.expr(a);
                let kv = self.expr(k);
                let key = self.key(&k.ty, &kv);
                let ty = self.map_ty(self.p.place(e));
                let mut at = format!("tn_map_at({m}, {key}, {ln})");
                if let Some((_, read, n)) = self.probe {
                    if std::ptr::eq(read, e) { at = format!("(hit{n} ? hit{n} : {at})"); }
                }
                self.tmp(&e.ty, format!("{}*({ty} *){at}", if self.boxed(&e.ty) { "*" } else { "" }))
            }
            EK::Map(v) => {
                let to = self.keep_to.take();
                let Ty::Map(kt, vt) = &e.ty else { unreachable!() };
                let vs: Vec<(String, String)> = v.iter().map(|(k, x)| (self.expr(k), self.stored(x, vt))).collect();
                let del = self.p.deletes_data(&e.ty);
                let m = match to {
                    _ if del.is_some() => self.tmp(&e.ty, format!("tn_del_map_new({}, {}, {})", to.map_or("0".into(), |t| t.to_string()), vs.len(), del.unwrap())),
                    Some(t) if vs.is_empty() => self.tmp(&e.ty, format!("tn_map_new_in({t})")),
                    Some(t) => self.tmp(&e.ty, format!("(tn_use({t}), tn_map_new({}))", vs.len())),
                    None => self.tmp(&e.ty, format!("tn_map_new({})", vs.len())),
                };
                if let Some(t) = to.filter(|_| del.is_none() && !vs.is_empty()) {
                    self.line(format!("tn_unuse({t});"));
                }
                for (k, x) in vs {
                    let key = self.key(kt, &k);
                    self.map_put(&e.ty, &m, &key, vt, &x);
                }
                m
            }
            EK::Func(f) => {
                self.less.push(*f);
                format!("less_{}", self.names[*f])
            }
            EK::Fun(..) | EK::Known | EK::Huge(_) | EK::Fmt(_) | EK::Generic(..) => unreachable!(),
            // a function value: the address of the code, then the captured values
            EK::Closure(f, caps) if caps.is_empty() => {
                self.n += 1;
                let _ = writeln!(self.o, "static void *const k{} = (void *){};", self.n, self.names[*f]);
                format!("((void *)&k{})", self.n)
            }
            EK::Closure(f, caps) => {
                let to = self.keep_to.take();
                let vs: Vec<String> = caps.iter().map(|x| self.value(x, &x.ty, to)).collect();
                let off = self.p.funcs[*f].env.off.clone();
                let t = self.tmp(&e.ty, format!("{}{})", to.map_or("tn_alloc(".to_string(), |k| format!("tn_alloc_in({k}, ")), self.p.funcs[*f].env.size));
                self.line(format!("*(void **){t} = (void *){};", self.names[*f]));
                for (i, v) in vs.iter().enumerate() {
                    let ct = &caps[i].ty;
                    let (ty, v) = if self.p.is_value(ct) { (format!("{} *", self.ty(ct)), self.boxit(ct, v, None)) } else { (self.ty(ct), v.clone()) };
                    self.line(format!("*({ty} *)((char *){t} + {}) = {v};", off[i]));
                }
                t
            }
            EK::Cap(x, off) => {
                let x = self.expr(x);
                let star = if self.p.is_value(&e.ty) { "*" } else { "" };
                self.tmp(&e.ty, format!("{star}*({}{star} *)((char *){x} + {off})", self.ty(&e.ty)))
            }
            EK::CallFn(g, args) => {
                let Ty::Fn(ps, r) = &g.ty else { unreachable!() };
                let f = self.expr(g);
                let f = self.atom(&g.ty, &f);
                let a: String = args.iter().map(|x| format!(", {}", self.expr(x))).collect();
                let pt: String = ps.iter().map(|t| format!(", {}", self.ty(t))).collect();
                if self.trace {
                    self.line(format!("tn_tr_line({});", self.ln(e.sp.line)));
                }
                let call = match self.direct.get(&g.ty) {
                    Some(i) => format!("{}({f}{a})", self.names[*i]),
                    None => format!("(({} (*)(void *{pt}))*(void **){f})({f}{a})", self.ty(r)),
                };
                if **r == Ty::Void {
                    self.line(format!("{call};"));
                    return String::new();
                }
                self.tmp(r, call)
            }
            EK::Index(_, i) if self.sure.contains_key(&(e as *const Expr)) => {
                let d = self.sure[&(e as *const Expr)].clone();
                let i = self.plain(i);
                self.tmp(&e.ty, format!("(({} *){d})[{i}]", self.item_ty(self.p.place(e))))
            }
            EK::Index(a, i) => {
                let p = self.item(a, i, self.p.place(e), ln);
                self.tmp(&e.ty, p)
            }
            EK::Field(x, _, _, i) => {
                if let Some(c) = self.cached_field(x, *i) {
                    return self.tmp(&e.ty, c);
                }
                if self.p.value(&x.ty).is_some() {
                    if let Some(p) = self.vpath(x) {
                        let f = self.fld(self.p.value(&x.ty).unwrap(), *i);
                        return self.tmp(&e.ty, format!("{p}.{f}"));
                    }
                }
                let dot = if self.p.value(&x.ty).is_some() { "." } else { "->" };
                let Ty::Struct(si) = x.ty else { unreachable!() };
                let f = self.fld(si, *i);
                let x = self.object(x);
                self.tmp(&e.ty, format!("{x}{dot}{f}"))
            }
            EK::Array(v) => {
                let to = self.keep_to.take();
                let here = self.here.take();
                let alloc = to.map_or("tn_alloc(".to_string(), |k| format!("tn_alloc_in({k}, "));
                let Ty::Arr(t) = &e.ty else { unreachable!() };
                // Struct literals as items share one block: fewer allocations, and clang sees that they do not overlap.
                let block = match &**t {
                    // not in a loop that frees them one by one
                    Ty::Struct(si) if !self.p.structs[*si].del && !self.graph.as_ref().is_some_and(|g| g.types.contains(t.as_ref())) && v.len() > 1 && v.iter().all(|x| matches!(x.k, EK::Struct(..))) && !self.p.structs[*si].value && !to.is_some_and(|k| self.keep.frees(k)) => {
                        let n = &self.p.structs[*si].name;
                        Some(self.tmp(t, format!("{alloc}{} * sizeof(S_{n}))", v.len())))
                    }
                    _ => None,
                };
                let vs: Vec<String> = v
                    .iter()
                    .enumerate()
                    .map(|(i, x)| {
                        self.slot = block.as_ref().map(|b| format!("{b} + {i}"));
                        let v = self.value(x, t, to);
                        self.slot = None;
                        v
                    })
                    .collect();
                let ct = self.item_ty(t);
                let a = match to {
                    _ if here.is_some() => self.on_stack(here.unwrap(), vs.len()),
                    _ if self.p.deletes_data(&e.ty).is_some() => {
                        let to = to.map_or("0".into(), |t| t.to_string());
                        self.tmp(&e.ty, format!("tn_del_arr_new({to}, {}, {}, {}, {ln})", vs.len(), self.size(t), self.p.deletes_data(&e.ty).unwrap()))
                    }
                    Some(k) => self.tmp(&e.ty, format!("tn_arr_new_in({k}, {}, {}, {ln})", vs.len(), self.size(t))),
                    None => self.tmp(&e.ty, format!("tn_arr_new({}, {}, {ln})", vs.len(), self.size(t))),
                };
                for (i, v) in vs.iter().enumerate() {
                    self.line(format!("(({ct} *){a}->p)[{i}] = {v};"));
                }
                a
            }
            EK::Struct(_, inits) if self.p.value(&e.ty).is_some() => {
                // a value: nothing to allocate (spec/values.md)
                let Ty::Struct(si) = e.ty else { unreachable!() };
                self.keep_to = None;
                self.slot = None;
                let mut vs: Vec<(usize, String)> = inits.iter().map(|i| (i.idx, self.stored(&i.val, &self.p.structs[si].tys[i.idx]))).collect();
                if self.lanes(si).is_some() {
                    // a vector has no names for designated initializers: the lanes in order
                    vs.sort_by_key(|v| v.0);
                    assert!(vs.len() == self.p.structs[si].tys.len());
                    let vs: Vec<&str> = vs.iter().map(|v| v.1.as_str()).collect();
                    return self.inline(&e.ty, format!("(S_{}){{ {} }}", self.p.structs[si].name, vs.join(", ")));
                }
                let vs: Vec<String> = vs.iter().map(|(i, v)| format!(".{} = {v}", self.fld(si, *i))).collect();
                self.inline(&e.ty, format!("(S_{}){{ {} }}", self.p.structs[si].name, vs.join(", ")))
            }
            EK::Struct(_, inits) => {
                let Ty::Struct(si) = e.ty else { unreachable!() };
                let to = self.keep_to.take();
                let slot = self.slot.take();
                let vs: Vec<(usize, String)> = inits.iter().map(|i| (i.idx, self.value(&i.val, &self.p.structs[si].tys[i.idx], to))).collect();
                let alloc = if self.graph.as_ref().is_some_and(|g| g.keeps(e)) {
                    "tn_alloc_in(tn_sides, ".to_string()
                } else {
                    to.map_or("tn_alloc(".to_string(), |k| format!("tn_alloc_in({k}, "))
                };
                let del = self.p.mark_at(si, true).map(|off| {
                    let side = if self.graph.as_ref().is_some_and(|g| g.keeps(e)) { "tn_sides".into() } else { to.map_or("0".to_string(), |k| k.side()) };
                    let new = if self.p.structs[si].own && self.dbg.is_none() { "tn_own_new" } else { "tn_del_new" };
                    format!("{new}({side}, {off}, {si})")
                });
                let s = self.tmp(&e.ty, slot.or(del).unwrap_or_else(|| format!("{alloc}sizeof(S_{}))", self.p.structs[si].name)));
                for (i, v) in vs {
                    self.line(format!("{s}->{} = {v};", self.fld(si, i)));
                }
                s
            }
            EK::Variant(_, v, _) if e.ty.is_plain_enum() => format!("{v}"),
            EK::Variant(i, v, args) if self.p.enums[*i].value => {
                // a value: nothing to allocate (spec/values.md)
                self.keep_to = None;
                let tys = &self.p.enums[*i].variants[*v].tys;
                let vs: Vec<String> = args.iter().zip(tys).enumerate().map(|(k, (x, t))| format!(", .v{v}_{k} = {}", self.stored(x, t))).collect();
                self.inline(&e.ty, format!("(E{i}){{ .tag = {v}{} }}", vs.concat()))
            }
            EK::Variant(_, v, args) if args.is_empty() => format!("((tn_enum *)&tags[{v}])"),
            EK::Variant(i, v, args) => {
                let to = self.keep_to.take();
                let tys = &self.p.enums[*i].variants[*v].tys;
                let vs: Vec<String> = args.iter().zip(tys).map(|(x, t)| self.value(x, t, to)).collect();
                if self.p.boxed_in(*i, *v) {
                    // the box behind the fields of the struct (src/delete.rs)
                    let Ty::Struct(si) = tys[0] else { unreachable!() };
                    let off = self.p.mark_at(si, true).unwrap();
                    let side = if self.graph.as_ref().is_some_and(|g| g.keeps(e)) { "tn_sides".into() } else { to.map_or("0".to_string(), |k| k.side()) };
                    return self.tmp(&e.ty, format!("tn_some({side}, {}, {off})", vs[0]));
                }
                let alloc = if self.graph.as_ref().is_some_and(|g| g.keeps(e)) {
                    "tn_alloc_in(tn_sides, ".to_string()
                } else {
                    to.map_or("tn_alloc(".to_string(), |k| format!("tn_alloc_in({k}, "))
                };
                let p = self.tmp(&e.ty, format!("{alloc}sizeof(V{i}_{v}))"));
                self.line(format!("{p}->tag = {v};"));
                for (k, x) in vs.iter().enumerate() {
                    self.line(format!("((V{i}_{v} *){p})->f{k} = {x};"));
                }
                p
            }
            EK::Match(m) => {
                self.n += 1;
                let (o, t) = (format!("t{}", self.n), self.ty(&e.ty));
                self.line(format!("{t} {o};"));
                self.matching(m, &o, None);
                o
            }
            EK::Call(_, _, args, Callee::User(f)) if self.p.funcs[*f].name == crate::modules::SEL_LITERAL && matches!(args[0].k, EK::Str(_)) => {
                // a selector reference of this call: filled by the first call (a race only stores the same value twice)
                self.n += 1;
                let n = self.n;
                let a = self.expr(&args[0]);
                self.line(format!("static void *sel{n};"));
                self.line(format!("if (!sel{n}) sel{n} = {}({a});", self.names[*f]));
                format!("sel{n}")
            }
            EK::Call(_, _, args, Callee::User(f)) => {
                if let Some(v) = self.in_place(*f, args) {
                    // a value struct holds no pointers: the arena that own.rs planned for the call is not needed
                    self.keep.of_call(e);
                    return v;
                }
                if let Some(v) = self.simd_items(*f, args) {
                    return v;
                }
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                if let Some(x) = &self.p.funcs[*f].ext {
                    // a number out of range for C is reported where the call is; the check in fn{f} is then left out
                    for ((t, v), arg) in x.params.iter().zip(&a).zip(args) {
                        if t.small() && *t != Ty::F32 && !within(arg.rg, t.rg()) {
                            let (lo, hi) = t.rg();
                            self.line(format!("if ({v} < {lo}LL || {v} > {hi}LL) tn_panic(17, {ln}, {v}, {});", t.kind()));
                        }
                    }
                }
                if self.trace && self.p.funcs[*f].ext.is_none() {
                    self.line(format!("tn_tr_line({});", self.ln(e.sp.line)));
                }
                let call = format!("{}{}({})", self.names[*f], if *f == self.next.0 && !self.part { &self.next.1 } else { "" }, a.join(", "));
                if let Some(t) = self.keep.of_call(e) {
                    // the arena for what the function stores into older data (Facts::pkeep); it takes it first
                    if self.call_arenas && *f == self.next.0 {
                        self.line("tn_ks = ks; tn_ksd = 0;".into());
                    } else {
                        // the arena of the caller only when that one lets this function too
                        let d = match (self.keep.lets_drop(e), t) {
                            (false, _) => "0",
                            (_, Target::Loop(_)) => "1",
                            _ => leave(t),
                        };
                        self.line(format!("tn_ks = {t}; tn_ksd = {d};"));
                    }
                }
                if e.ty == Ty::Void {
                    self.line(format!("{call};"));
                    String::new()
                } else if self.libm_call(*f) {
                    // no side effects: math.pow(x, 1.5)+math.exp(-x) stays one expression, and clang adds each
                    // result as it comes instead of keeping them all to the end
                    self.inline(&e.ty, call)
                } else {
                    self.tmp(&e.ty, call)
                }
            }
            EK::Call(_, _, args, Callee::Builtin(b)) if matches!(args.get(1), Some(Expr { k: EK::Fun(..), .. })) => {
                if let Some(v) = self.with_pure_fun(*b, &args[0], Some(&args[1]), &e.ty, ln) {
                    return v;
                }
                self.with_fun(*b, &args[0], &args[1], &e.ty, ln)
            }
            // the copy of a value struct (values::copies): C copies it anyway
            EK::Call(_, _, args, Callee::Builtin(B::Copy)) if self.p.is_value(&e.ty) => self.expr(&args[0]),
            EK::Call(_, _, args, Callee::Builtin(b)) => {
                if let (B::Len, Some(EK::Call(_, _, sa, Callee::Builtin(B::Split)))) = (b, args.first().map(|x| &x.k)) {
                    // `len(split(s, sep))` counts the separators (tn_split_count): no piece is made
                    let x = self.expr(&sa[0]);
                    let x = self.tmp(&Ty::Str, x);
                    let sep = self.expr(&sa[1]);
                    return self.inline(&e.ty, format!("(int32_t)tn_split_count({x}, {sep}, {})", self.ln(args[0].sp.line)));
                }
                if *b == B::Sum {
                    if let Some(v) = self.with_pure_fun(*b, &args[0], None, &e.ty, ln) {
                        return v;
                    }
                }
                if let (B::SortBy, Some(Ty::Arr(t))) = (b, args.first().map(|x| &x.ty)) {
                    if self.p.is_value(t) {
                        return self.sort_values(args, t);
                    }
                }
                if let Some(k) = self.keep.of_push(e) {
                    // a push into an array older than the round: the value is kept, and new room comes from that arena
                    let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                    let x = self.expr(&args[0]);
                    let at = (*b == B::Insert).then(|| self.expr(&args[1]));
                    let v = self.kept(args.last().unwrap(), t, k);
                    self.undeleted(&args[0].ty, &x, ln);
                    let grow = format!("tn_grow_in({x}, {}, {k});", self.size(t));
                    let grow = if self.call_arenas {
                        let Target::OuterOr(n) = k else { unreachable!() };
                        format!("{{ tn_side sv{n}; tn_side_enter(&sv{n}); {grow} tn_side_exit(&sv{n}); }}")
                    } else { grow };
                    self.line(format!("if (__builtin_expect({x}->len == {x}->cap, 0)) {grow}"));
                    self.line(match at {
                        Some(i) => format!("*({} *)tn_insert({x}, {i}, {}, {ln}) = {v};", self.item_ty(t), self.size(t)), // there is room
                        None => format!("(({} *){x}->p)[{x}->len++] = {v};", self.item_ty(t)),
                    });
                    return String::new();
                }
                let here = self.here.take();
                let mut a: Vec<String> = args.iter().enumerate().map(|(i, x)| if only_reads(*b, i, args) { self.peek(x) } else { self.expr(x) }).collect();
                self.here = here;
                if matches!(b, B::Split | B::Trim | B::Replace | B::Upper | B::Lower) && fresh_text(&args[0]) {
                    // a long text that only this call sees, such as `split(read_file(p), "\n")`: free it after
                    a[0] = self.atom(&Ty::Str, &a[0]);
                    if matches!(b, B::Trim | B::Upper | B::Lower) {
                        // changed in its own buffer
                        return match b {
                            B::Trim => format!("tn_strip_own({})", a[0]),
                            _ => format!("tn_case_own({}, {})", a[0], (*b == B::Upper) as i32),
                        };
                    }
                    if *b == B::Split {
                        // its pages go back while the pieces are made (tn_split_drop)
                        return self.atom(&e.ty, &format!("tn_split_drop({}, {}, {ln})", a[0], a[1]));
                    }
                    let r = self.builtin(*b, args, &a, &e.ty, ln);
                    let r = self.atom(&e.ty, &r);
                    {
                        self.line(format!("if ({r} != {}) tn_drop_text({});", a[0], a[0]));
                    }
                    return r;
                }
                let Some((t, d)) = self.keep.of_take(e) else { return self.builtin(*b, args, &a, &e.ty, ln) };
                // frees what it takes out (own.rs)
                let d: Vec<String> = d.iter().map(|x| x.to_string()).collect();
                if let Ty::Map(k, _) = &args[0].ty {
                    let (shape, name) = if d.is_empty() { (String::new(), "0") } else { (format!("static const int32_t D[] = {{ {} }}; ", d.join(", ")), "D") };
                    let key = self.key(k, &a[1]);
                    if self.keep.asks_leave(t) {
                        // in a function that took the caller's arena: only when the caller lets it
                        self.line(format!("{{ {shape}tn_map_del_ks({}, {key}, {t}, {}, {name}); }}", a[0], leave(t)));
                        return String::new();
                    }
                    self.line(format!("{{ {shape}tn_map_del_drop({}, {key}, {t}, {name}); }}", a[0]));
                    return String::new();
                }
                let v = self.builtin(*b, args, &a, &e.ty, ln);
                let v = self.tmp(&e.ty, v);
                let call = match t {
                    // in a function that took the caller's arena: only when the caller lets it
                    t if self.keep.asks_leave(t) => format!("tn_drop_ks({t}, {}, (void *)({v}), D)", leave(t)),
                    _ => format!("tn_drop_in({t}, (void *)({v}), D)"),
                };
                self.line(format!("{{ static const int32_t D[] = {{ {} }}; {call}; }}", d.join(", ")));
                v
            }
            EK::Call(..) => unreachable!(),
        }
    }

    /// `simd.f64x4_load(a, i)` and `simd.f64x4_store(v, a, i)` of the simd module: one check for all items, then
    /// the lanes at once. Out of range, the error is the one of the module's code: of the first item that is not
    /// there, on the line of its index.
    fn simd_items(&mut self, f: usize, args: &[Expr]) -> Option<String> {
        let func = &self.p.funcs[f];
        if self.p.std_at(func.sp) != Some("simd") {
            return None;
        }
        if func.name.ends_with("_shuffle") {
            return self.simd_shuffle(f, args);
        }
        if func.name == "[]" {
            return self.simd_lane(f, args);
        }
        if let Some(v) = self.simd_lanewise(f, args) {
            return Some(v);
        }
        let store = func.name.ends_with("_store");
        if !store && !func.name.ends_with("_load") {
            return None;
        }
        let si = self.p.value(if store { &args[0].ty } else { &func.ret_ty })?;
        let (t, n) = self.lanes(si)?;
        let t = if t == "uint8_t" { "tn_u8" } else { t }; // as arrays of u8 hold their items
        let mut lines = vec![];
        crate::lint::walk(&func.body, &mut |x| {
            if let crate::lint::Node::Expr(e) = x {
                if matches!(e.k, EK::Index(..)) {
                    lines.push(self.ln(e.sp.line));
                }
            }
        });
        assert!(lines.len() == n);
        // `int(x)` of a long as the index: one that does not fit in an int is outside too, so the check of the index
        // finds it, and only behind that is told which of both it was
        let (index, rest) = args.split_last()?;
        let (index, long) = match &index.k {
            EK::Call(_, _, x, Callee::Builtin(B::Int)) if x.len() == 1 && x[0].ty == Ty::Long && !within(x[0].rg, Ty::Int.rg()) => (&x[0], Some(self.ln(index.sp.line))),
            _ => (index, None),
        };
        let vs: Vec<String> = rest.iter().chain([index]).map(|x| { let v = self.expr(x); self.atom(&x.ty, &v) }).collect();
        let (a, i) = if store { (&vs[1], &vs[2]) } else { (&vs[0], &vs[1]) };
        self.n += 1;
        let k = self.n;
        let ls: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        self.line(format!("int64_t i{k} = (int64_t){i};"));
        let (len, items) = match self.head(a) {
            Some(h) => (format!("l{h}"), format!("d{h}")),
            None => (format!("{a}->len"), format!("{a}->p")),
        };
        self.outside(k, &len, n, &ls, long);
        // lane by lane, as items of their type: a store then changes no length or address that clang must read again
        let name = &self.p.structs[si].name;
        if store {
            let ls: String = (0..n).map(|j| format!(" p[{j}] = {}.s{j:x};", vs[0])).collect();
            self.line(format!("{{ {t} *p = ({t} *){items} + i{k};{ls} }}"));
            return Some(String::new());
        }
        let ls: Vec<String> = (0..n).map(|j| format!("p{k}[{j}]")).collect();
        self.line(format!("{t} *p{k} = ({t} *){items} + i{k};"));
        Some(format!("((S_{name}){{ {} }})", ls.join(", ")))
    }

    /// A comparison of the simd module, `select` or an operation on masks as one of vectors, for clang: out of a byte for
    /// each lane it does not always find them again (which of 200000 boxes are in a view: 0.67 against 0.38 ms).
    fn mask_vector(&self, f: usize) -> Option<String> {
        let func = &self.p.funcs[f];
        if self.dbg.is_some() || self.trace || self.p.std_at(func.sp) != Some("simd") || func.nparams == 0 {
            return None;
        }
        // how many lanes a mask has
        let mask = |t: &Ty| -> Option<usize> {
            let st = &self.p.structs[self.p.value(t)?];
            (matches!(st.tys.len(), 2 | 4 | 8 | 16) && st.tys.iter().all(|x| *x == Ty::Bool)).then_some(st.tys.len())
        };
        let ret = self.ty(&func.ret_ty);
        let name = func.name.rsplit('_').next().unwrap_or("");
        if let Some(n) = mask(&func.ret_ty) {
            let op = match name { "lt" => "<", "le" => "<=", "gt" => ">", "ge" => ">=", "eq" => "==", "ne" => "!=", x => x };
            return match op {
                "&" | "|" if func.nparams == 2 => Some(format!("TN_MASK({ret}, {n}, TN_BYTES({n}, v0) {op} TN_BYTES({n}, v1))")),
                "~" => Some(format!("TN_MASK({ret}, {n}, ~TN_BYTES({n}, v0))")),
                "<" | "<=" | ">" | ">=" | "==" | "!=" if func.nparams == 2 && self.lanes(self.p.value(&func.locals[0])?).is_some() => {
                    Some(format!("TN_MASK({ret}, {n}, v0 {op} v1)"))
                }
                _ => None,
            };
        }
        let n = mask(&func.locals[0])?;
        match name {
            "any" => Some(format!("__builtin_reduce_or(TN_BYTES({n}, v0) != 0) != 0")),
            "all" => Some(format!("__builtin_reduce_and(TN_BYTES({n}, v0) != 0) != 0")),
            "select" if func.nparams == 3 && self.lanes(self.p.value(&func.ret_ty)?).is_some() => {
                // widened before the comparison: that of bytes gives `char`, which has no sign on arm64 Linux, and `?` reads the sign
                Some(format!("(__builtin_convertvector(TN_BYTES({n}, v0), __typeof__(v1 == v2)) != 0) ? v1 : v2"))
            }
            _ => None,
        }
    }

    /// An operator of the simd module that does one thing in each lane, `T { a: x.a+y.a, ... }` or with a number in
    /// all lanes, `x.a*y`: one operation of the vector type of C, which clang otherwise does not always find again
    /// in the lanes (mandelbrot with f64x4: 4.5 against 2.5 s). Only of floats, whose operations stop nothing.
    fn simd_lanewise(&mut self, f: usize, args: &[Expr]) -> Option<String> {
        let func = &self.p.funcs[f];
        let si = self.p.value(&func.ret_ty)?;
        let (t, n) = self.lanes(si)?;
        if t != "double" && t != "float" {
            return None;
        }
        let [Stmt { k: SK::Return(Some(Expr { k: EK::Struct(_, inits), .. })), .. }] = &func.body[..] else { return None };
        if inits.len() != n {
            return None;
        }
        // an operand of lane i: parameter p, its lane i or the whole number
        let side = |e: &Expr, i: usize| -> Option<(usize, bool)> {
            match &e.k {
                EK::Field(x, _, _, k) if *k == i => match x.k { EK::Var(_, p) if p < func.nparams => Some((p, true)), _ => None },
                EK::Var(_, p) if *p < func.nparams && self.p.value(&e.ty).is_none() => Some((*p, false)),
                _ => None,
            }
        };
        let mut form: Option<(Option<Op>, (usize, bool), Option<(usize, bool)>)> = None;
        for (i, init) in inits.iter().enumerate() {
            if init.idx != i {
                return None;
            }
            let this = match &init.val.k {
                EK::Bin(op @ (Op::Add | Op::Sub | Op::Mul | Op::Div), x, y) => (Some(*op), side(x, i)?, Some(side(y, i)?)),
                EK::Neg(x) => (None, side(x, i)?, None),
                _ => return None,
            };
            if !this.1 .1 && !this.2.is_some_and(|y| y.1) {
                return None; // no lane on either side
            }
            match &form {
                None => form = Some(this),
                Some(f0) if *f0 == this => {}
                _ => return None,
            }
        }
        let (op, x, y) = form?;
        let vs: Vec<String> = args.iter().map(|a| { let v = self.expr(a); self.atom(&a.ty, &v) }).collect();
        // gcc has a struct (see the typedefs): the same lane by lane
        let lane = |(p, l): (usize, bool), i: usize| if l { format!("{}.s{i:x}", vs[p]) } else { vs[p].clone() };
        let name = &self.p.structs[si].name;
        let (v, by_lane) = match (op, y) {
            (None, _) => (format!("(-{})", vs[x.0]), (0..n).map(|i| format!("-{}", lane(x, i))).collect::<Vec<_>>()),
            (Some(op), Some(y)) => {
                let o = match op { Op::Add => "+", Op::Sub => "-", Op::Mul => "*", _ => "/" };
                (format!("({} {o} {})", vs[x.0], vs[y.0]), (0..n).map(|i| format!("{} {o} {}", lane(x, i), lane(y, i))).collect())
            }
            _ => return None,
        };
        Some(format!("TN_LANEWISE({v}, ((S_{name}){{ {} }}))", by_lane.join(", ")))
    }

    /// `shuffle(v, idx)` of simd.u8x16: one table lookup (`tbl` on ARM64). An index past 15 is the error of the
    /// module's code, `_u8x16_lane`: of the first such lane.
    /// The line of the error of a lane past the end: the index in `_T_lane` of the module, which `v[i]` calls.
    fn lane_line(&self, f: usize, t: &str) -> Option<usize> {
        let want = format!("_{t}_lane");
        let lane = self.p.funcs.iter().find(|g| g.name == want && self.p.std_at(g.sp) == self.p.std_at(self.p.funcs[f].sp))?;
        let mut line = None;
        crate::lint::walk(&lane.body, &mut |x| {
            if let crate::lint::Node::Expr(e) = x {
                if matches!(e.k, EK::Index(..)) {
                    line.get_or_insert(e.sp.line);
                }
            }
        });
        Some(self.ln(line?))
    }

    /// `v[i]` of a vector: one read of the lane, with the error of `_T_lane` when i is not a lane.
    fn simd_lane(&mut self, f: usize, args: &[Expr]) -> Option<String> {
        let si = self.p.value(&args[0].ty)?;
        let (t, n) = self.lanes(si)?;
        let short = self.p.structs[si].name.rsplit('_').next()?.to_string();
        let line = self.lane_line(f, &short)?;
        let ret = self.ty(&self.p.funcs[f].ret_ty);
        let vs: Vec<String> = args.iter().map(|x| { let v = self.expr(x); self.atom(&x.ty, &v) }).collect();
        self.n += 1;
        let k = self.n;
        self.line(format!("{ret} r{k}; if (__builtin_expect((uint64_t)(int64_t){i} >= {n}, 0)) tn_panic(1, {line}, {i}, {n});", i = vs[1]));
        // a struct of gcc has no []: the lanes as an array
        self.line(format!("#if defined(__clang__)\nr{k} = ({ret}){v}[{i}];\n#else\n{{ {t} a[{n}]; memcpy(a, &{v}, sizeof a); r{k} = ({ret})a[{i}]; }}\n#endif", v = vs[0], i = vs[1]));
        Some(format!("r{k}"))
    }

    fn simd_shuffle(&mut self, f: usize, args: &[Expr]) -> Option<String> {
        let si = self.p.value(&args[0].ty)?;
        if self.lanes(si) != Some(("uint8_t", 16)) {
            return None;
        }
        let name = &self.p.structs[si].name;
        let line = self.lane_line(f, "u8x16")?;
        let vs: Vec<String> = args.iter().map(|x| { let v = self.expr(x); self.atom(&x.ty, &v) }).collect();
        self.n += 1;
        let k = self.n;
        // the first lane past 15 stops it, as `v[idx.a]`, `v[idx.b]`... of the module would
        let bad = format!("{{ uint8_t b[16]; memcpy(b, &k, 16); int j = 0; while (b[j] <= 15) j++; tn_panic(1, {line}, b[j], 16); }}");
        self.line(format!("S_{name} r{k};\n#if defined(__aarch64__) && defined(__clang__)\n{{ S_{name} k = {}; if (__builtin_expect(__builtin_reduce_max(k) > 15, 0)) {bad} __asm__(\"tbl %0.16b, {{%1.16b}}, %2.16b\" : \"=w\"(r{k}) : \"w\"({}), \"w\"(k)); }}", vs[1], vs[0]));
        // a struct of gcc has no []: the lanes as bytes
        self.line(format!("#else\n{{ S_{name} k = {}; uint8_t v[16], b[16], r[16]; memcpy(v, &{}, 16); memcpy(b, &k, 16); for (int j = 0; j < 16; j++) if (__builtin_expect(b[j] > 15, 0)) {bad} for (int j = 0; j < 16; j++) r[j] = v[b[j]]; memcpy(&r{k}, r, 16); }}\n#endif", vs[1], vs[0]));
        Some(format!("r{k}"))
    }

    /// The prelude functions that change a vector or matrix in place (shader/lower.rs), on a value struct: C
    /// assigns to the place itself. Copies are not needed.
    fn in_place(&mut self, f: usize, args: &[Expr]) -> Option<String> {
        let rest = self.p.funcs[f].name.strip_prefix("shader_")?;
        let si = self.p.value(&args.first()?.ty)?;
        let lane = |c: &str| self.p.structs[si].fields.iter().position(|x| x.0 == c).unwrap();
        if rest.starts_with("copy_") {
            return Some(self.expr(&args[0]));
        }
        if rest.starts_with("assign_") {
            let (l, again) = self.lval_for(&args[0], &args[1..]);
            let v = self.expr(&args[1]);
            again.into_iter().for_each(|x| self.line(x));
            self.line(format!("{l} = {v};"));
            return Some(String::new());
        }
        if rest.starts_with("set_") {
            let lanes: Vec<usize> = rest.rsplit('_').next().unwrap().chars().map(|c| lane(&c.to_string())).collect();
            let (l, again) = self.lval_for(&args[0], &args[1..]);
            let v = self.expr(&args[1]);
            let mut v = self.atom(&args[1].ty, &v);
            // `v.yx = v`: the lanes that are written first are read later
            if lanes.len() > 1 && matches!(args[1].k, EK::Var(..) | EK::Field(..) | EK::Index(..)) {
                self.n += 1;
                let (t, n) = (self.ty(&args[1].ty), self.n);
                self.line(format!("{t} t{n} = {v};"));
                v = format!("t{n}");
            }
            again.into_iter().for_each(|x| self.line(x));
            for (k, f) in lanes.iter().enumerate() {
                let x = match self.p.value(&args[1].ty) {
                    Some(s1) => format!("{v}.{}", self.fld(s1, k)),
                    None => v.clone(),
                };
                self.line(format!("{l}.{} = {x};", self.fld(si, *f)));
            }
            return Some(String::new());
        }
        if rest.starts_with("put_") {
            let fs: Vec<usize> = ["x", "y", "z", "w"].iter().take(self.p.structs[si].tys.len()).map(|c| lane(c)).collect();
            let (l, again) = self.lval_for(&args[0], &args[1..]);
            let i = self.expr(&args[1]);
            let mut i = self.atom(&args[1].ty, &i);
            let mut to: Vec<String> = fs.iter().map(|f| format!("{l}.{}", self.fld(si, *f))).collect();
            // lane args[2] of the column args[1]: the lanes of all columns, counted on
            if rest.starts_with("put_lane_") {
                let j = self.expr(&args[2]);
                let j = self.atom(&args[2].ty, &j);
                i = self.atom(&args[1].ty, &format!("({i} * {} + {j})", fs.len()));
                let sv = self.p.value(&self.p.structs[si].tys[0])?;
                let ls: Vec<String> = ["x", "y", "z", "w"].iter().take(fs.len()).map(|c| self.fld(sv, self.p.structs[sv].fields.iter().position(|x| x.0 == *c).unwrap())).collect();
                to = to.iter().flat_map(|p| ls.iter().map(move |l| format!("{p}.{l}"))).collect();
            }
            let val = args.last()?;
            let v = self.expr(val);
            let v = self.atom(&val.ty, &v);
            again.into_iter().for_each(|x| self.line(x));
            let mut o = String::new();
            for (k, p) in to.iter().enumerate() {
                if k + 1 < to.len() {
                    let _ = write!(o, "if ({i} == {k}) {p} = {v}; else ");
                } else {
                    let _ = write!(o, "{p} = {v};");
                }
            }
            self.line(o);
            return Some(String::new());
        }
        None
    }
    /// sort_by on an array of value structs: the runtime gives the pairs to compare, as for an inline function.
    fn sort_values(&mut self, args: &[Expr], t: &Ty) -> String {
        let x = self.expr(&args[0]);
        let x = self.atom(&args[0].ty, &x);
        let (ct, size) = (self.ty(t), self.size(t));
        let call = match &args[1].k {
            EK::Func(f) => format!("{}(*({ct} *)q{{n}}->x, *({ct} *)q{{n}}->y)", self.names[*f]),
            _ => {
                let g = self.expr(&args[1]);
                let g = self.atom(&args[1].ty, &g);
                format!("((uint8_t (*)(void *, {ct}, {ct}))*(void **){g})({g}, *({ct} *)q{{n}}->x, *({ct} *)q{{n}}->y)")
            }
        };
        self.n += 1;
        let n = self.n;
        let call = call.replace("{n}", &n.to_string());
        self.line(format!("tn_sorter *q{n} = tn_sorter_new({x}, {size});\nfor (int64_t y{n} = 0; tn_sorter_next(q{n}, y{n});) y{n} = {call};"));
        String::new()
    }
    /// Position of `x` in the array `a`, or -1
    fn index_of(&self, at: &Ty, xt: &Ty, a: &str, x: &str) -> String {
        let Ty::Arr(t) = at else { unreachable!() };
        if t.is_128() { format!("tn_index_i128({a}, {x})") } else { format!("tn_index_{}({a}, {})", kind_name(t), self.bits(xt, x)) }
    }
    /// A value as the runtime takes values of any type.
    fn bits(&self, t: &Ty, v: &str) -> String {
        if t.is_float() { format!("tn_bits({v})") } else { format!("(int64_t){v}") }
    }
    /// A built-in with an inline function, as a loop over the array `a`. Works like the same function in clif.rs.
    fn with_fun(&mut self, b: B, a: &Expr, f: &Expr, ty: &Ty, ln: usize) -> String {
        let EK::Fun(ps, body) = &f.k else { unreachable!() };
        let Ty::Arr(t) = &a.ty else { unreachable!() };
        let x = self.expr(a);
        let x = self.atom(&a.ty, &x);
        self.n += 1;
        let (n, var, ct) = (self.n, ps[0].2, self.item_ty(t));
        if ps.len() == 2 {
            self.line(format!("tn_sorter *q{n} = tn_sorter_new({x}, {});\nfor (int64_t y{n} = 0; tn_sorter_next(q{n}, y{n});) {{", self.size(t)));
            for (p, v) in ps.iter().zip(["x", "y"]) {
                self.line(format!("v{} = *({ct} *)q{n}->{v};", p.2));
            }
            let r = self.expr(body);
            self.line(format!("y{n} = {r};\n}}"));
            return String::new();
        }
        let rt = &body.ty;
        let fixed = body.is_simple();
        let o = format!("t{n}");
        // how the items of the result are stored
        let ot = match (b, ty) {
            (B::Filter, _) => &**t,
            (B::Map, Ty::Arr(t)) => t,
            _ => rt,
        };
        let (oct, os) = (self.item_ty(ot), self.size(ot));
        if matches!(b, B::Map | B::Filter | B::SortBy) {
            self.line(format!("tn_arr *{o} = tn_arr_new({x}->len, {os}, {ln});"));
            if !fixed {
                self.line(format!("{o}->len = 0;"));
            } else {
                self.line(format!("{oct} *o{n} = {o}->p;"));
                if b == B::Filter {
                    self.line(format!("int64_t k{n} = 0;"));
                }
            }
        } else {
            let rt = self.ty(ty);
            self.line(format!("{rt} {o} = {};", (b == B::All) as i32));
        }
        if fixed {
            self.line(format!("{ct} *p{n} = {x}->p;\nfor (int64_t i{n} = 0, n{n} = {x}->len; i{n} < n{n}; i{n}++) {{\nv{var} = p{n}[i{n}];"));
        } else {
            self.line(format!("for (int64_t i{n} = 0; i{n} < {x}->len; i{n}++) {{\nv{var} = (({ct} *){x}->p)[i{n}];"));
        }
        let r = if b == B::Map { self.stored(body, ot) } else { self.expr(body) };
        match b {
            B::Map | B::SortBy if !fixed => self.push(&o, ot, &r),
            B::Filter if !fixed => {
                self.line(format!("if ({r}) {{"));
                self.push(&o, t, &format!("v{var}"));
                self.line("}".into());
            }
            _ => {}
        }
        self.line(match b {
            B::Map | B::SortBy | B::Filter if !fixed => String::new(),
            B::Map | B::SortBy => format!("o{n}[i{n}] = {r};"),
            B::Filter => format!("o{n}[k{n}] = v{var}; k{n} += {r};"),
            B::Any => format!("if (({o} = {r})) break;"),
            B::All => format!("if (!({o} = {r})) break;"),
            _ => format!("{o} += {r};"),
        });
        self.line("}".into());
        if b == B::SortBy {
            self.line(format!("tn_sort_keys({x}, {}, {o}, {});", self.size(t), rt.kind()));
            return String::new();
        }
        if b == B::Filter && fixed {
            self.line(format!("{o}->len = k{n};"));
        }
        o
    }

    /// Before something is added to `x`, an array or map of type `t`: was it deleted?
    fn undeleted(&mut self, t: &Ty, x: &str, ln: usize) {
        if self.p.deletes_data(t).is_some() {
            self.line(format!("tn_del_alive({x}, {}, {ln});", matches!(t, Ty::Map(..)) as i32));
        }
    }
    /// Add `v` to the end of `x`, an array of `t`.
    fn push(&mut self, x: &str, t: &Ty, v: &str) {
        self.line(format!("if (__builtin_expect({x}->len == {x}->cap, 0)) tn_grow({x}, {});", self.size(t)));
        self.line(format!("(({} *){x}->p)[{x}->len++] = {v};", self.item_ty(t)));
    }

    /// B::Checked: arithmetic that stops when the result does not fit in a `ty`.
    fn checked(&mut self, args: &[Expr], a: &[String], ty: &Ty, ln: usize) -> String {
        let EK::Int(op) = args[0].k else { unreachable!() };
        let (t, k) = (self.ty(ty), ty.kind());
        if op == CK_CONV {
            let from = &args[1].ty;
            let v = self.atom(from, &a[1]);
            let fail = if from.is_128() {
                format!("tn_no_fit({v}, {}, {k}, {ln})", if *from == Ty::I128 { format!("{v} < 0") } else { "0".into() })
            } else {
                format!("tn_panic({}, {ln}, {v}, {k})", if *from == Ty::U64 { 117 } else { 17 })
            };
            let bad = match ty {
                Ty::Long => format!("{v} > INT64_MAX"),
                Ty::U64 if from.is_128() => format!("(tn_u128){v} > UINT64_MAX"),
                Ty::I128 => format!("(tn_i128){v} < 0"),
                _ => format!("{v} < 0"),
            };
            self.line(format!("if (__builtin_expect({bad}, 0)) {fail};"));
            return format!("(({t}){v})");
        }
        if op == CK_ABS {
            let x = self.atom(ty, &a[1]);
            let least = if *ty == Ty::Long { "INT64_MIN" } else { "TN_I128_MIN" };
            self.line(format!("if (__builtin_expect({x} == {least}, 0)) tn_panic(217, {ln}, {k}, 0);"));
            return self.inline(ty, format!("{x} < 0 ? -{x} : {x}"));
        }
        if ty.is_128() {
            let f = if *ty == Ty::I128 { "tn_over_i128" } else { "tn_over_u128" };
            return self.tmp(ty, format!("{f}({}, {}, {op}, {ln})", a[1], a[2]));
        }
        self.n += 1;
        let v = format!("t{}", self.n);
        let f = ["add", "sub", "mul"][op as usize];
        self.line(format!("{t} {v}; if (__builtin_expect(__builtin_{f}_overflow(({t}){}, ({t}){}, &{v}), 0)) tn_panic(217, {ln}, {k}, 0);", a[1], a[2]));
        v
    }
    /// The array of variable `v` on the stack, with `n` items, without their values
    fn on_stack(&mut self, v: usize, n: usize) -> String {
        self.line(format!("at{v}.a.len = at{v}.a.cap = {n}; at{v}.a.p = at{v}.d;"));
        format!("(&at{v}.a)")
    }
    fn builtin(&mut self, b: B, args: &[Expr], a: &[String], ty: &Ty, ln: usize) -> String {
        let v = match b {
            B::Print => {
                let f = match args[0].ty {
                    Ty::Int | Ty::Long => "_int", Ty::U64 => "_u64", Ty::Float => "_float", Ty::F32 => "_f32", Ty::Bool => "_bool", _ => "",
                };
                let v = if let Ty::Enum(..) | Ty::I128 | Ty::U128 = args[0].ty { self.to_str(&args[0].ty, &a[0]) } else { a[0].clone() };
                self.line(format!("tn_print{f}({v});"));
                return String::new();
            }
            B::Str => self.to_str(&args[0].ty, &a[0]),
            B::Len => format!("{}->len", a[0]),
            B::Push => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let v = if t.small() { self.fit(&a[1], &args[1].ty, args[1].rg, t, self.ln(args[1].sp.line)) } else { a[1].clone() };
                self.undeleted(&args[0].ty, &a[0], ln);
                self.push(&a[0], t, &v);
                return String::new();
            }
            B::Pop => {
                self.line(format!("if (__builtin_expect({0}->len == 0, 0)) tn_panic(4, {ln}, 0, 0);", a[0]));
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                format!("(({} *){1}->p)[--{1}->len]", self.item_ty(t), a[0])
            }
            B::Array => {
                let Ty::Arr(t) = ty else { unreachable!() };
                let v = if t.small() { self.fit(&a[1], &args[1].ty, args[1].rg, t, self.ln(args[1].sp.line)) } else { a[1].clone() };
                let (amp, one) = if self.p.is_value(t) { ("", "[]") } else { ("&", "") };
                if let Some(v0) = self.here.take() {
                    // a loop over a known number of items: the C compiler takes its widest stores
                    let n = self.keep.stack[&v0];
                    let x = self.tmp(t, v);
                    let a = self.on_stack(v0, n);
                    self.line(format!("for (int i_ = 0; i_ < {n}; i_++) at{v0}.d[i_] = {x};"));
                    return a;
                }
                match self.p.deletes_data(ty) {
                    Some(kind) => format!("tn_del_arr_fill({}, {amp}({}{one}){{ {v} }}, {}, {kind}, {ln})", a[0], self.ty(t), self.size(t)),
                    None => format!("tn_arr_fill({}, {amp}({}{one}){{ {v} }}, {}, {ln})", a[0], self.ty(t), self.size(t)),
                }
            }
            // a bool is 1 or 0
            B::Int | B::Long | B::U64 | B::Float | B::F32 if args[0].ty == Ty::Bool => return format!("(({})({}))", self.ty(ty), a[0]),
            B::Int if args[0].ty.is_float() => format!("tn_f2i32({})", a[0]),
            B::Long if args[0].ty.is_float() => format!("tn_f2i({})", a[0]),
            B::U64 if args[0].ty.is_float() => format!("tn_f2u({})", a[0]),
            B::Float if args[0].ty.is_integer() || args[0].ty == Ty::F32 => return format!("((double){})", a[0]),
            // C converts every integer to float with one rounding
            B::F32 if args[0].ty.is_integer() || args[0].ty == Ty::Float => return format!("((float){})", a[0]),
            B::F32 if args[0].ty == Ty::Str => format!("tn_parse_f32({}, {ln})", a[0]),
            B::Int | B::Long | B::U64 if args[0].ty == Ty::Str => format!("tn_parse_int({}, {}, {ln})", a[0], text_type(b)),
            B::Float if args[0].ty == Ty::Str => format!("tn_parse_float({}, {ln})", a[0]),
            B::I128 if args[0].ty == Ty::Str => format!("tn_parse_i128({}, {ln})", a[0]),
            B::U128 if args[0].ty == Ty::Str => format!("tn_parse_u128({}, {ln})", a[0]),
            B::I128 if args[0].ty.is_float() => format!("tn_f2i128({})", a[0]),
            B::U128 if args[0].ty.is_float() => format!("tn_f2u128({})", a[0]),
            B::Int if args[0].ty == Ty::U64 => {
                let v = self.atom(&Ty::U64, &a[0]);
                self.line(format!("if (__builtin_expect({v} > INT32_MAX, 0)) tn_panic(117, {ln}, {v}, {});", ty.kind()));
                return format!("((int32_t){v})");
            }
            B::Int | B::Long if args[0].ty.is_128() => {
                let v = self.atom(&args[0].ty, &a[0]);
                let (t, x) = (self.ty(ty), if args[0].ty == Ty::I128 { format!("{v} < 0") } else { "0".into() });
                let neg = if args[0].ty == Ty::U128 { format!(" || ({t}){v} < 0") } else { String::new() };
                self.line(format!("if (__builtin_expect((tn_u128)({t}){v} != (tn_u128){v}{neg}, 0)) tn_no_fit({v}, {x}, {}, {ln});", ty.kind()));
                return format!("(({t}){v})");
            }
            B::Int if args[0].ty == Ty::Long => {
                let v = self.fit(&a[0], &Ty::Long, args[0].rg, ty, ln);
                return format!("((int32_t){v})");
            }
            B::Int | B::Float | B::F32 => return a[0].clone(),
            B::Long | B::U64 | B::I128 | B::U128 => return format!("(({}){})", self.ty(ty), a[0]),
            B::Sqrt if *ty == Ty::F32 => format!("sqrtf({})", a[0]),
            B::Floor if *ty == Ty::F32 => format!("floorf({})", a[0]),
            B::Sqrt => format!("sqrt({})", a[0]),
            B::Floor => format!("floor({})", a[0]),
            B::Slice => {
                let end = a.get(2).map_or("INT64_MAX".into(), |x| format!("(int64_t){x}")); // a[i..]
                match &args[0].ty {
                    Ty::Arr(t) => format!("tn_arr_slice({}, {}, {end}, {}, {}, {ln})", a[0], a[1], self.size(t), self.p.deletes_data(ty).unwrap_or(-1)),
                    _ => format!("tn_slice({}, {}, {end}, {ln})", a[0], a[1]),
                }
            }
            B::Insert => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let v = if t.small() { self.fit(&a[2], &args[2].ty, args[2].rg, t, args[2].sp.line) } else { a[2].clone() };
                self.undeleted(&args[0].ty, &a[0], ln);
                self.line(format!("*({} *)tn_insert({}, {}, {}, {ln}) = {v};", self.item_ty(t), a[0], a[1], self.size(t)));
                return String::new();
            }
            B::Remove if matches!(args[0].ty, Ty::Arr(_)) => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let (x, i) = (self.atom(&args[0].ty, &a[0]), self.atom(&Ty::Long, &format!("(int64_t){}", a[1])));
                let p = self.item_at(&x, &i, t, ln);
                let v = self.tmp(ty, p);
                self.line(format!("tn_remove_at({x}, {i}, {});", self.size(t)));
                return v;
            }
            B::Find if matches!(args[0].ty, Ty::Arr(_)) => format!("(int32_t){}", self.index_of(&args[0].ty, &args[1].ty, &a[0], &a[1])),
            B::Chr => format!("tn_chr({}, {ln})", a[0]),
            B::Args => "tn_args()".into(),
            B::Delete if self.p.deletes_data(&args[0].ty).is_some() => {
                let kind = self.p.deletes_data(&args[0].ty).unwrap();
                self.line(match &args[0].ty {
                    Ty::Arr(t) => format!("tn_del_arr({}, {}, {kind}, {ln});", a[0], self.size(t)),
                    _ => format!("tn_del_map({}, {}, {kind}, {ln});", a[0], self.p.deletes_boxes(&args[0].ty)),
                });
                return String::new();
            }
            B::Delete if matches!(&args[..], [_, m] if m.ty == Ty::Long) => {
                let (opt, si) = self.p.deletes_struct(&args[0].ty);
                let shape = crate::linear::shape(self.p, si);
                let one = !opt && self.dbg.is_none() && matches!(args[1].k, EK::Int(m) if (0..shape[2] as usize).all(|j| m >> shape[4 + 4 * j] & 1 == 1));
                let d: Vec<String> = shape.iter().map(|i| i.to_string()).collect();
                if one {
                    self.line(format!("{{ static const int32_t D[] = {{ {} }}; tn_own_del({}, {}, {si}, {}, D, {ln}); }}", d.join(", "), a[0], shape[1], a[1]));
                    return String::new();
                }
                let some = if opt { format!("if (!{}->tag) ", a[0]) } else { String::new() };
                self.line(format!("{some}{{ static const int32_t D[] = {{ {} }}; tn_del_all({}, {}, {}, D, {ln}); }}", d.join(", "), a[0], opt as i32, a[1]));
                return String::new();
            }
            B::Delete => {
                let (opt, si) = self.p.deletes_struct(&args[0].ty);
                let f = if opt { "tn_del_opt" } else { "tn_del" };
                self.line(format!("{f}({}, {}, {si}, {ln});", a[0], self.p.mark_at(si, true).unwrap()));
                return String::new();
            }
            B::Globals => format!("(({}) tn_globals(sizeof(S_{})))", self.ty(ty), match ty { Ty::Struct(s) => &self.p.structs[*s].name, _ => unreachable!() }),
            B::ReadInput => format!("tn_read_input({ln})"),
            B::ReadFile => format!("tn_read_file({}, {ln})", a[0]),
            B::WriteFile => {
                self.line(format!("tn_write_file({}, {}, {ln});", a[0], a[1]));
                return String::new();
            }
            B::FileExists => format!("tn_file_exists({}, {ln})", a[0]),
            B::Snap => {
                self.line(format!("tn_snap({}, {}, {}, {ln});", a[0], a[1], a[2]));
                return String::new();
            }
            B::IsInt | B::IsLong => format!("tn_is_int({}, {})", a[0], text_type(b)),
            B::IsFloat => format!("tn_is_float({}, {ln})", a[0]),
            B::Exit => {
                self.line(format!("tn_exit({}, {ln});", a[0]));
                return String::new();
            }
            B::Conc => {
                // spec/concurrency.md: the operation, then up to four ints and addresses
                let mut v: Vec<String> = args.iter().zip(a).map(|(x, s)| if matches!(x.ty, Ty::Int | Ty::Long | Ty::U64 | Ty::Bool) { format!("(int64_t)({s})") } else { format!("(int64_t)(intptr_t)({s})") }).collect();
                v.resize(5, "0".into());
                let call = format!("tn_conc({})", v.join(", "));
                return match ty {
                    Ty::Void => {
                        self.line(format!("{call};"));
                        String::new()
                    }
                    // a call that is a statement of its own still runs
                    Ty::Bool => self.tmp(ty, format!("({call} != 0)")),
                    Ty::Long => self.tmp(ty, call),
                    t => self.tmp(ty, format!("(({})(intptr_t){call})", self.ty(t))),
                };
            }
            B::CallLine => return self.tmp(ty, "tn_call_take()".into()),
            B::Line => {
                self.line(format!("tn_call_at({});", a[0]));
                return a[1].clone();
            }
            B::Contract => {
                self.line(format!("tn_contract({}, {ln}, {});", a[0], a[1]));
                return String::new();
            }
            B::Unhandled => {
                self.line(format!("tn_unhandled({}, {ln});", a[0]));
                return String::new();
            }
            B::Wrap => {
                let t = wrap_to(&args[1]);
                let (to, val) = (self.ty(&t), self.ty(ty));
                return if to == val { format!("(({to})({}))", a[0]) } else { format!("(({val})({to})({}))", a[0]) };
            }
            B::Checked => return self.checked(args, a, ty, ln),
            B::Abs => {
                let x = self.atom(ty, &a[0]);
                if overflows(Op::Sub, ty, (0, 0), args[0].rg) {
                    self.line(format!("if (__builtin_expect({x} == INT32_MIN, 0)) tn_panic(217, {ln}, 0, 0);"));
                }
                match ty {
                    Ty::Float => format!("fabs({x})"),
                    Ty::F32 => format!("fabsf({x})"),
                    _ => format!("{x} < 0 ? -{x} : {x}"),
                }
            }
            B::Sum | B::Min | B::Max if args.len() == 1 => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                let v = format!("tn_fold_{}({}, {}, {ln})", kind_name(t), a[0], fold_op(b));
                match ty {
                    Ty::Float => format!("tn_f({v})"),
                    Ty::F32 => format!("((float)tn_f({v}))"),
                    _ => v,
                }
            }
            B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum => unreachable!(),
            B::Range => format!("tn_range({}, {}, {ln})", a[0], a[1]),
            B::Reverse => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                self.line(format!("tn_reverse({}, {});", a[0], self.size(t)));
                return String::new();
            }
            B::Hash => format!("tn_hash64((int64_t)({}), {})", a[0], (args[0].ty == Ty::Str) as i32),
            B::Unique | B::Keys => {
                let Ty::Arr(t) = ty else { unreachable!() };
                format!("{}({}, {}, {ln})", if b == B::Keys { "tn_map_keys" } else { "tn_unique" }, a[0], t.kind())
            }
            B::Contains => match &args[0].ty {
                Ty::Arr(_) => format!("{} >= 0", self.index_of(&args[0].ty, &args[1].ty, &a[0], &a[1])),
                _ => format!("tn_find({}, {}) >= 0", a[0], a[1]),
            },
            B::StartsWith => format!("tn_starts({}, {})", a[0], a[1]),
            B::EndsWith => format!("tn_ends({}, {})", a[0], a[1]),
            B::Replace => format!("tn_replace({}, {}, {}, {ln})", a[0], a[1], a[2]),
            B::Trim => format!("tn_strip({})", a[0]),
            B::Upper | B::Lower => format!("tn_case({}, {})", a[0], (b == B::Upper) as i32),
            B::Copy => match ty {
                Ty::Map(k, t) => match self.p.deletes_boxes(&args[0].ty) {
                    0 if self.p.is_value(t) => format!("tn_map_own(tn_map_copy({}, {}), {})", a[0], key_str(k), crate::own::box_size(self.p, t)),
                    0 => format!("tn_map_copy({}, {})", a[0], key_str(k)),
                    b => format!("tn_del_boxes(tn_map_copy({}, {}), {b})", a[0], key_str(k)),
                },
                Ty::Arr(t) => format!("tn_arr_copy({}, {}, {ln})", a[0], self.size(t)),
                _ => unreachable!(),
            },
            // like the Cranelift backend: the first value unless the second is really smaller or larger
            B::Min | B::Max => {
                let n = if b == B::Min { "min" } else { "max" };
                match ty {
                    Ty::Float | Ty::F32 => format!("tn_{n}_{}({}, {})", if *ty == Ty::F32 { "f32" } else { "f64" }, a[0], a[1]),
                    _ => {
                        let (x, y) = (self.atom(ty, &a[0]), self.atom(ty, &a[1]));
                        format!("{y} {} {x} ? {y} : {x}", if b == B::Min { "<" } else { ">" })
                    }
                }
            }
            B::Sort => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                self.line(format!("tn_sort({}, {});", a[0], t.kind()));
                return String::new();
            }
            B::SortBy => {
                let Ty::Arr(t) = &args[0].ty else { unreachable!() };
                self.line(format!("tn_sort_by({}, {}, {});", a[0], a[1], self.size(t)));
                return String::new();
            }
            B::Split => format!("tn_split({}, {}, {ln})", a[0], a[1]),
            B::Join => format!("tn_join({}, {})", a[0], a[1]),
            B::Find => format!("tn_find({}, {})", a[0], a[1]),
            B::Has => {
                let p = format!("tn_map_find({}, {})", a[0], self.key(&args[1].ty, &a[1]));
                match self.probe {
                    Some((m, _, n)) if std::ptr::eq(m, &args[0]) => format!("(hit{n} = {p}) != 0"),
                    _ => format!("{p} != 0"),
                }
            }
            B::Get => {
                self.n += 1;
                let Ty::Map(_, t) = &args[0].ty else { unreachable!() };
                let (p, t) = (format!("p{}", self.n), self.map_ty(t));
                self.line(format!("{t} *{p} = tn_map_find({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                format!("{p} ? {}*{p} : {}", if self.boxed(ty) { "*" } else { "" }, a[2])
            }
            B::Remove => {
                self.line(format!("tn_map_del({}, {});", a[0], self.key(&args[1].ty, &a[1])));
                return String::new();
            }
        };
        self.tmp(ty, v)
    }
}

/// A bounded scan for the first clear or set bit. Only the index may change.
/// The mask and the end must be locals independent of it.
fn bit_scan(cond: &Expr, body: &[Stmt], locals: &[Ty]) -> Option<String> {
    let (bound, test, stop, step) = match (&cond.k, body) {
        (EK::Bin(Op::And, bound, test), [step]) => (&**bound, &**test, Op::Ne, step),
        (_, [Stmt { k: SK::If(test, yes, no), .. }, step])
            if no.is_empty() && matches!(yes.as_slice(), [Stmt { k: SK::Break, .. }]) => (cond, test, Op::Eq, step),
        _ => return None,
    };
    let EK::Bin(Op::Lt, index, end) = &bound.k else { return None };
    let SK::Assign(dst, Some(Op::Add), one) = &step.k else { return None };
    let EK::Bin(op @ (Op::Eq | Op::Ne), bits, zero) = &test.k else { return None };
    let EK::Bin(Op::BitAnd, word, bit) = &bits.k else { return None };
    let EK::Bin(Op::Shl, base, shift) = &bit.k else { return None };
    let (i, end, word) = (var(index)?, var(end)?, var(word)?);
    if i == end || i == word || var(shift)? != i || var(dst)? != i
        || [i, end, word].iter().any(|&v| locals[v] != Ty::Int)
        || bit.ty != Ty::Int || !matches!(base.k, EK::Int(1)) || !matches!(zero.k, EK::Int(0)) || !matches!(one.k, EK::Int(1))
    {
        return None;
    }
    // Shifts wrap every 32 positions, including negative indices. Two copies
    // of the word cover a full turn. Clamp in 64 bits before narrowing.
    let inv = if *op == stop { "~" } else { "" };
    Some(format!("if (v{i} < v{end}) {{
        uint32_t bits = {inv}(uint32_t)v{word};
        uint64_t scan = (((uint64_t)bits << 32) | bits) >> (v{i} & 31);
        int64_t next = scan ? (int64_t)v{i} + __builtin_ctzll(scan) : v{end};
        v{i} = next < v{end} ? (int32_t)next : v{end};
    }}"))
}

/// In `if !has(m,k) { ... }; x = m[k]`, a hit reaches the read without executing the body.
/// On a miss the body may change either argument, so keep the full checked lookup there.
fn guarded_read(s: &Stmt, next: &Stmt) -> Option<(*const Expr, *const Expr)> {
    let SK::If(test, _, no) = &s.k else { return None };
    if !no.is_empty() { return None; }
    let EK::Not(call) = &test.k else { return None };
    let EK::Call(_, _, args, Callee::Builtin(B::Has)) = &call.k else { return None };
    let read = match &next.k {
        SK::Let(.., e, _) | SK::Assign(Expr { k: EK::Var(..), .. }, None, e) => e,
        _ => return None,
    };
    let EK::Index(m, k) = &read.k else { return None };
    let same = match (&args[0].k, &m.k) {
        (EK::Var(_, i), EK::Var(_, j)) => i == j,
        (EK::Field(a, .., i), EK::Field(b, .., j)) => i == j && var(a)? == var(b)?,
        _ => false,
    };
    (same && var(&args[1])? == var(k)?).then_some((&args[0], read))
}

fn copy(k: usize) -> String {
    if k == 0 { String::new() } else { format!("__{k}") }
}
fn var(e: &Expr) -> Option<usize> {
    if let EK::Var(_, id) = e.k { Some(id) } else { None }
}

/// The `s` argument of the tn_map functions, for a key of this type
pub fn key_str(t: &Ty) -> i64 {
    match t {
        Ty::Str => 1,
        Ty::U64 => 2,
        _ => 0,
    }
}

/// The end of the name of a runtime function for arrays of `t`
fn kind_name(t: &Ty) -> &'static str {
    ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "f32", "f64", "str", "i128", "u128"][t.kind() as usize]
}

/// Which number tn_parse_int and tn_is_int look for.
pub fn text_type(b: B) -> i64 {
    match b {
        B::Int | B::IsInt => 0,
        B::Long | B::IsLong => 1,
        _ => 2,
    }
}
/// The `if` or `if let` after the `else` of `s`. An `if let` is a `match` with two arms here; another `match` like that,
/// with only the next one in its second arm, means the same.
fn next_link(s: &Stmt) -> Option<&Stmt> {
    let two = |m: &Match| m.arms.len() == 2 && m.on.ty != Ty::Str;
    let other = match &s.k {
        SK::If(_, _, b) => b,
        SK::Match(m) if two(m) => &m.arms[1].body,
        _ => return None,
    };
    match &other[..] {
        [x @ Stmt { k: SK::If(..), .. }] => Some(x),
        [x @ Stmt { k: SK::Match(m), .. }] if two(m) => Some(x),
        _ => None,
    }
}
/// Whether there are 100 `if` in a row, with `else` between them, so that they are written side by side.
fn long_chain(s: &Stmt) -> bool {
    std::iter::successors(Some(s), |s| next_link(s)).take(100).count() == 100
}
/// The `op` argument of tn_fold
pub fn fold_op(b: B) -> i64 {
    match b {
        B::Sum => 0,
        B::Min => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod decl_tests {
    #[test]
    fn runtime_decls_skip_attributes() {
        let rt = "TN __attribute__((noinline)) int once(int *s) {\n    return *s;\n}\nTN int two(void) { return 2; }\n";
        assert_eq!(super::runtime_decls(rt), "TN __attribute__((noinline)) int once(int *s);\nTN int two(void);\n");
    }
}

/// The parts of `a|b|c`, from the left.
fn ored<'a>(e: &'a Expr, to: &mut Vec<&'a Expr>) {
    match &e.k {
        EK::Bin(Op::BitOr, l, r) => {
            ored(l, to);
            ored(r, to);
        }
        _ => to.push(e),
    }
}
/// The read of a byte of a str or [u8] in `u64(b[i])`, `long(b[i])` or `b[i]`.
fn byte_read(e: &Expr) -> Option<&Expr> {
    match &e.k {
        EK::Widen(x) => byte_read(x),
        EK::Call(_, _, a, Callee::Builtin(B::Int | B::Long | B::U64)) if a.len() == 1 => byte_read(&a[0]),
        EK::Index(a, _) if a.ty == Ty::Str || matches!(&a.ty, Ty::Arr(t) if **t == Ty::U8) => Some(e),
        _ => None,
    }
}
