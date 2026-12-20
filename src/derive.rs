//! Readers and writers of JSON for the types of a program: `json.read(User, text)`, `json.write(user)`,
//! `json.pretty(user)` and `config.read(Settings, path)`.
//!
//! The checker notes each such call as a `Need`. Then this file writes Fledge source for all of them, with the
//! helpers of std/json.fdg, as one more file of the program; the program is checked again, and the calls go to the
//! functions of that file. So the backends see only plain Fledge.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

/// The path of the made file, which no real file can have.
pub const PATH: &str = "*json*";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// `json.read(T, text)`
    Read,
    /// `json.write(x)` and `json.pretty(x)`
    Write,
    /// `config.read(T, path)`
    Config,
    /// `snap(name, x)`: the text of x as Fledge writes it, on one line (src/runtime.c lays it out)
    Snap,
    /// `reflect.encode(x)`
    Encode,
    /// `reflect.decode(T, bytes)`
    Decode,
    /// `prop.any(T)`: a value drawn by the generators of std/prop.fdg
    Any,
}
#[derive(Clone, Debug)]
pub struct Need {
    pub kind: Kind,
    pub ty: Ty,
    /// the function of the made file that the call goes to
    pub func: String,
    pub sp: Span,
}

/// A name for a type that can be part of a function name. The numbers of instances of generics and of `T?` change
/// when the program is checked again with the made file, so this is for calls inside of that file only.
pub fn mangle(t: &Ty) -> String {
    match t {
        Ty::Arr(t) => format!("A{}", mangle(t)),
        Ty::Map(k, v) => format!("M{}_{}", mangle(k), mangle(v)),
        Ty::Struct(i) => format!("s{i}"),
        Ty::Enum(i, _) => format!("e{i}"),
        t => format!("{t:?}").to_lowercase(),
    }
}
/// The function of the made file that a call goes to; `key` names the type in the same way in every round.
pub fn func(kind: Kind, key: &str) -> String {
    let k = match kind {
        Kind::Read => "read",
        Kind::Write => "write",
        Kind::Config => "config",
        Kind::Snap => "snap",
        Kind::Encode => "encode",
        Kind::Decode => "decode",
        Kind::Any => "any",
    };
    format!("{k}_{key}")
}

pub struct Gen<'a> {
    p: &'a Prog,
    /// file of each struct and enum
    homes: (Vec<usize>, Vec<usize>),
    /// the file of json, if the program uses it
    json: Option<usize>,
    /// the file of prop, if the program uses it
    prop: Option<usize>,
    /// files the made file uses, with their names there
    uses: BTreeMap<usize, String>,
    done: HashSet<String>,
    out: String,
    pub errs: Vec<Diag>,
    /// the call that wants the type at hand, for errors
    sp: Span,
    /// making `reflect.encode` or `decode`, not json
    binary: bool,
    /// of each enum the variant that `default` takes
    base: Vec<Option<usize>>,
    /// of each struct: has it a value of finite size?
    ends: Vec<bool>,
}

/// For each enum the variant to start with, and whether each struct has a value of finite size: in
/// `enum E { Add(E, E), Num(int) }` that is Num. Each round takes what needs only types of earlier rounds.
fn bases(p: &Prog) -> (Vec<Option<usize>>, Vec<bool>) {
    let (mut base, mut ends) = (vec![None; p.enums.len()], vec![false; p.structs.len()]);
    loop {
        let ok = |t: &Ty| match t {
            Ty::Struct(i) => ends[*i],
            Ty::Enum(i, _) => base[*i].is_some(),
            _ => true,
        };
        let es: Vec<(usize, usize)> = (0..base.len()).filter(|i| base[*i].is_none()).filter_map(|i| Some((i, p.enums[i].variants.iter().position(|v| v.tys.iter().all(ok))?))).collect();
        let ss: Vec<usize> = (0..ends.len()).filter(|i| !ends[*i] && p.structs[*i].tys.iter().all(ok)).collect();
        if es.is_empty() && ss.is_empty() {
            return (base, ends);
        }
        es.into_iter().for_each(|(i, v)| base[i] = Some(v));
        ss.into_iter().for_each(|i| ends[i] = true);
    }
}

impl<'a> Gen<'a> {
    pub fn new(p: &'a Prog, homes: (Vec<usize>, Vec<usize>), json: Option<usize>, config: Option<usize>, reflect: Option<usize>, prop: Option<usize>) -> Gen<'a> {
        let mut uses = BTreeMap::new();
        for (f, n) in [(prop, "prop"), (json, "json"), (config, "config"), (reflect, "reflect")] {
            if let Some(f) = f {
                uses.insert(f, n.to_string());
            }
        }
        let (base, ends) = bases(p);
        Gen { base, ends, p, homes, json, prop, uses, done: HashSet::new(), out: String::new(), errs: vec![], sp: Span::default(), binary: false }
    }

    /// The source of the made file, with its `use` lines; `paths` gives the path of each file.
    /// The files it uses come with their names in it.
    pub fn source(mut self, needs: &[Need], paths: &[String]) -> Result<(String, Vec<(String, usize)>), Vec<Diag>> {
        for n in needs {
            self.sp = n.sp;
            self.top(n);
        }
        if !self.errs.is_empty() {
            return Err(self.errs);
        }
        let mut head = String::new();
        for (f, name) in &self.uses {
            let _ = writeln!(head, "use {} as {name}", paths[*f].trim_start_matches("./"));
        }
        Ok((head + &self.out, self.uses.into_iter().map(|(f, n)| (n, f)).collect()))
    }

    fn fail(&mut self, m: String) {
        if !self.errs.iter().any(|d| d.msg == m) {
            self.errs.push(Diag::new("FDG0006", self.sp, m));
        }
    }
    fn is_value(&self, t: &Ty) -> bool {
        !self.binary && matches!(t, Ty::Enum(i, _) if Some(self.homes.1[*i]) == self.json && self.p.enums[*i].name == "Value")
    }
    /// What a `T?` holds.
    fn opt(&self, t: &Ty) -> Option<Ty> {
        match t {
            Ty::Enum(i, 0) if self.p.enums[*i].names == "some none" && self.p.enums[*i].name.ends_with('?') => self.p.enums[*i].variants[0].tys.first().cloned(),
            _ => None,
        }
    }
    fn what(&self) -> &'static str {
        if self.binary { "reflect" } else { "json" }
    }
    fn alias(&mut self, file: usize) -> String {
        let n = self.uses.len();
        self.uses.entry(file).or_insert_with(|| format!("_f{n}")).clone()
    }
    /// The type as the made file writes it.
    fn tname(&mut self, t: &Ty) -> String {
        if let Some((v, e)) = self.wrap(t) {
            let v = if v == Ty::Void { String::new() } else { self.tname(&v) };
            return match e {
                None => format!("{v}?"),
                Some(Ty::Str) => format!("{v}!"),
                Some(e) => format!("{v}!{}", self.tname(&e)),
            };
        }
        match t {
            Ty::Arr(t) => format!("[{}]", self.tname(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.tname(k), self.tname(v)),
            Ty::Struct(i) => {
                let a = self.alias(self.homes.0[*i]);
                let s = &self.p.structs[*i];
                // an instance of a generic struct: its type arguments, from its fields
                if let Some((ps, g)) = self.p.gstructs.iter().find(|g| g.1.sp == s.sp && s.name.strip_prefix(g.1.name.as_str()).is_some_and(|r| r.starts_with("__"))) {
                    let mut got: Vec<Option<Ty>> = vec![None; ps.len()];
                    for (f, t) in g.fields.iter().zip(&s.tys) {
                        self.bind(&f.2, &t.val(), ps, &mut got);
                    }
                    let (name, got) = (g.name.clone(), got);
                    let args: Vec<String> = got.iter().map(|t| t.as_ref().map_or("?".into(), |t| self.tname(t))).collect();
                    return format!("{a}.{name}[{}]", args.join(", "));
                }
                format!("{a}.{}", s.name)
            }
            Ty::Enum(i, _) if self.option(*i).is_some() => {
                let x = self.option(*i).unwrap().clone();
                format!("{}?", self.tname(&x))
            }
            Ty::Enum(i, _) => {
                let a = self.alias(self.homes.1[*i]);
                format!("{a}.{}", self.p.enums[*i].name)
            }
            t => crate::check::type_name(t).to_string(),
        }
    }
    /// The types of the parameters `ps` of a generic struct, from a field written `x` whose type is `t`.
    fn bind(&self, x: &TyEx, t: &Ty, ps: &[TParam], got: &mut [Option<Ty>]) {
        match (x, t) {
            (TyEx::Name(n, _), t) => {
                if let Some(k) = ps.iter().position(|p| p.name == *n) {
                    got[k].get_or_insert_with(|| t.clone());
                }
            }
            (TyEx::Arr(x), Ty::Arr(t)) => self.bind(x, &t.val(), ps, got),
            (TyEx::Map(k, _, v), Ty::Map(tk, tv)) => {
                self.bind(k, &tk.val(), ps, got);
                self.bind(v, &tv.val(), ps, got);
            }
            (TyEx::Opt(x, _), t) => {
                if let Some((v, None)) = self.wrap(t) {
                    self.bind(x, &v, ps, got);
                }
            }
            (TyEx::Res(v, e, _), t) => {
                if let Some((tv, Some(te))) = self.wrap(t) {
                    if let Some(v) = v {
                        self.bind(v, &tv, ps, got);
                    }
                    if let Some(e) = e {
                        self.bind(e, &te, ps, got);
                    }
                }
            }
            (TyEx::Gen(_, _, xs), Ty::Struct(i)) => {
                // Pair[A, int] inside: the arguments of that instance, found the same way
                let s = &self.p.structs[*i];
                if let Some((qs, g)) = self.p.gstructs.iter().find(|g| g.1.sp == s.sp && s.name.strip_prefix(g.1.name.as_str()).is_some_and(|r| r.starts_with("__"))) {
                    let mut inner: Vec<Option<Ty>> = vec![None; qs.len()];
                    for (f, ft) in g.fields.iter().zip(&s.tys) {
                        self.bind(&f.2, &ft.val(), qs, &mut inner);
                    }
                    for (x, t) in xs.iter().zip(inner) {
                        if let Some(t) = t {
                            self.bind(x, &t, ps, got);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    /// What enum `i` holds if it is the enum of a `T?`.
    fn option(&self, i: usize) -> Option<&Ty> {
        let e = &self.p.enums[i];
        if e.name.ends_with('?') && e.names == "some none" {
            e.variants[0].tys.first()
        } else {
            None
        }
    }
    /// Is enum `i` the enum of a `T!E`?
    fn result(&self, i: usize) -> bool {
        let e = &self.p.enums[i];
        e.names == "ok err" && e.name.contains('!')
    }
    /// The name of a type for messages.
    fn shown(&self, t: &Ty) -> String {
        match t {
            Ty::Arr(t) => format!("[{}]", self.shown(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.shown(k), self.shown(v)),
            Ty::Struct(i) => self.p.structs[*i].name.clone(),
            Ty::Enum(i, _) => self.p.enums[*i].name.clone(),
            Ty::Fn(..) => "a function value".into(),
            Ty::Ptr => "a ptr".into(),
            Ty::Obj => "an objc.id".into(),
            Ty::Handle(..) => "a task, channel, mutex or atomic".into(),
            t => crate::check::type_name(t).to_string(),
        }
    }
    /// Can values of `t` be stored? An enum that the compiler made, such as `T!E`, cannot.
    fn reachable(&mut self, t: &Ty) -> bool {
        let Ty::Enum(i, _) = t else { return true };
        let e = &self.p.enums[*i];
        if self.opt(t).is_none() && (e.names.contains(['?', '!']) || e.name.contains('!')) {
            let m = format!("{} cannot store `{}`; store the value, or an enum of your own", self.what(), e.name);
            self.fail(m);
            return false;
        }
        true
    }

    fn top(&mut self, n: &Need) {
        let (kind, t) = (n.kind, &n.ty);
        self.binary = matches!(kind, Kind::Encode | Kind::Decode);
        let name = n.func.clone();
        if kind == Kind::Any {
            if self.done.insert(name.clone()) && self.prop.is_some() && self.drawable(t, &mut HashSet::new()) {
                let tn = self.tname(t);
                let (g, sh) = (self.gen(t, "0"), self.show(t, "v"));
                let _ = write!(self.out, "\nfn {name}() -> {tn} {{\n    let v = {g}\n    prop.note({sh})\n    return v\n}}\n");
            }
            return;
        }
        if kind == Kind::Snap {
            if self.done.insert(name.clone()) && self.snap_ok(t, &mut vec![]) {
                let tn = self.tname(t);
                let w = self.sw(t, "x");
                let _ = write!(self.out, "\nfn {name}(x: {tn}) -> str {{\n    let out: [str] = []\n    {w}\n    return join(out, \"\")\n}}\n");
            }
            return;
        }
        if !self.done.insert(name.clone()) || !self.check(t) {
            return;
        }
        let tn = self.tname(t);
        match kind {
            Kind::Read => {
                let rd = self.rd(t);
                let _ = write!(self.out, "\nfn {name}(text: str) -> {tn}! {{\n    let r = json.reader(text)\n    let x = {rd}\n    json.done(r)\n    if r.err != \"\" {{\n        fail(r.err)\n    }}\n    return x\n}}\n");
            }
            Kind::Config => {
                let rd = self.rd(t);
                let _ = write!(self.out, "\nfn {name}(path: str) -> {tn}! {{\n    let r = config.reader(path)\n    let x = {rd}\n    json.done(r)\n    if r.err != \"\" {{\n        fail(r.err)\n    }}\n    return x\n}}\n");
            }
            Kind::Encode => {
                let e = self.enc(t, "x");
                let _ = write!(self.out, "\nfn {name}(x: {tn}) -> [u8] {{\n    let out: [u8] = []\n    {e}\n    return out\n}}\n");
            }
            Kind::Decode => {
                let d = self.dec(t);
                let _ = write!(self.out, "\nfn {name}(b: [u8]) -> {tn}! {{\n    let r = reflect.reader(b)\n    let x = {d}\n    reflect.done(r)\n    if r.err != \"\" {{\n        fail(r.err)\n    }}\n    return x\n}}\n");
            }
            Kind::Write => {
                let w = self.wr(t, "x", "indent");
                let _ = write!(self.out, "\nfn {name}(x: {tn}, indent: int) -> str {{\n    let out = json.writer()\n    {w}\n    return json.written(out)\n}}\n");
            }
            Kind::Snap | Kind::Any => {}
        }
    }
    /// Is every type inside `t` one that json can handle?
    fn check(&mut self, t: &Ty) -> bool {
        let mut seen = HashSet::new();
        self.check_in(t, &mut seen)
    }
    fn check_in(&mut self, t: &Ty, seen: &mut HashSet<usize>) -> bool {
        match t {
            Ty::Arr(x) => self.check_in(x, seen),
            Ty::Map(k, v) => {
                if !self.binary && !matches!(**k, Ty::Str | Ty::Int | Ty::Long) {
                    self.fail(format!("json keys are text; a map for json has str, int or long keys, not {}", self.shown(k)));
                    return false;
                }
                self.check_in(v, seen)
            }
            Ty::Struct(i) => {
                if !seen.insert(*i) {
                    return true;
                }
                if !self.reachable(t) {
                    return false;
                }
                let tys = self.p.structs[*i].tys.clone();
                tys.iter().all(|f| self.check_in(f, seen))
            }
            Ty::Enum(i, _) => {
                if !self.reachable(t) {
                    return false;
                }
                if t.is_plain_enum() || self.is_value(t) || !seen.insert(usize::MAX - *i) {
                    return true;
                }
                let tys: Vec<Ty> = self.p.enums[*i].variants.iter().flat_map(|v| v.tys.clone()).collect();
                tys.iter().all(|f| self.check_in(f, seen))
            }
            Ty::I128 | Ty::U128 if self.binary => true,
            Ty::Fn(..) | Ty::Ptr | Ty::Obj | Ty::Handle(..) => {
                self.fail(format!("{} cannot store {}", self.what(), self.shown(t)));
                false
            }
            Ty::I128 | Ty::U128 => {
                self.fail("json reads and writes whole numbers up to u64; store an i128 or u128 as a str".into());
                false
            }
            _ => true,
        }
    }

    /// An expression that reads a `t` from the reader `r`.
    fn rd(&mut self, t: &Ty) -> String {
        match t {
            Ty::Int => "json.int_of(r)".into(),
            Ty::Long => "json.long_of(r)".into(),
            Ty::U64 => "u64(json.whole(r))".into(),
            Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 => format!("json.int_in(r, {}, {})", t.rg().0, t.rg().1),
            Ty::U32 => format!("json.long_in(r, 0, {})", u32::MAX),
            Ty::Float => "json.number(r)".into(),
            Ty::F32 => "f32(json.number(r))".into(),
            Ty::Bool => "json.bool_of(r)".into(),
            Ty::Str => "json.string(r)".into(),
            t if self.is_value(t) => "json.value(r)".into(),
            t => {
                let f = format!("r_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.reader(&f, t);
                }
                format!("{f}(r)")
            }
        }
    }
    /// A function `f` that reads a struct, enum, array or map.
    fn reader(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let rd = self.rd(x);
                let mut batch = String::new();
                if let Ty::Struct(i) = **x {
                    let st = &self.p.structs[i];
                    let width = st.fields.len();
                    // Contract lowering has already replaced invariants by functions at the struct span.
                    // Read those one at a time to keep their checks and exact error positions.
                    if (1..=32).contains(&width) && st.tys.iter().all(|t| matches!(t, Ty::Float | Ty::F32))
                        && !self.p.funcs.iter().any(|f| f.sp == st.sp) {
                        let schema = st.fields.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(",");
                        let fields = st.fields.iter().enumerate().map(|(i, f)| {
                            let n = format!("values[j*{width}+{i}]");
                            let v = if st.tys[i] == Ty::F32 { format!("f32({n})") } else { n };
                            format!("{}: {v}", f.0)
                        }).collect::<Vec<_>>().join(", ");
                        let row = self.tname(x);
                        let _ = write!(batch, "        let values = array(256, 0.0)\n        while true {{\n            let count = json._numeric_rows(r, \"{schema}\", values)\n            if count==0 {{\n                if !json.next_item(r) {{ break }}\n                push(a, {rd})\n            }}\n            for j in 0..count {{\n                push(a, {row} {{ {fields} }})\n            }}\n        }}\n");
                    }
                }
                if batch.is_empty() {
                    let _ = write!(batch, "        while json.next_item(r) {{\n            push(a, {rd})\n        }}\n");
                }
                let _ = write!(b, "    let a: {tn} = []\n    if json.open(r, '[') {{\n{batch}    }}\n    return a\n");
            }
            Ty::Map(k, v) => {
                let key = match **k {
                    Ty::Int => "json.key_int(r)",
                    Ty::Long => "json.key_long(r)",
                    _ => "r.key",
                };
                let rd = self.rd(v);
                let _ = write!(b, "    let m: {tn} = {{}}\n    if json.open(r, '{{') {{\n        while json.next_key(r) {{\n            let k = {key}\n            m[k] = {rd}\n        }}\n    }}\n    return m\n");
            }
            Ty::Enum(..) if self.opt(t).is_some() => {
                let rd = self.rd(&self.opt(t).unwrap());
                let _ = write!(b, "    if json.null(r) {{\n        return none\n    }}\n    return {rd}\n");
            }
            Ty::Enum(i, _) if !t.is_plain_enum() => {
                let e = &self.p.enums[*i];
                let ename = e.name.clone();
                let variants: Vec<(String, Vec<Ty>)> = e.variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let mut plain = String::new();
                let mut arms = String::new();
                for (n, tys) in &variants {
                    if tys.is_empty() {
                        let _ = writeln!(plain, "            \"{n}\" => return {tn}.{n}");
                        continue;
                    }
                    let _ = writeln!(arms, "                \"{n}\" => {{\n                    if json.open(r, '[') {{");
                    let mut vals = vec![];
                    for (k, vt) in tys.iter().enumerate() {
                        let (vtn, d, rd) = (self.tname(&vt.val()), self.default(vt), self.rd(vt));
                        let _ = writeln!(arms, "                        var a{k}: {vtn} = {d}\n                        if json.next_item(r) {{\n                            a{k} = {rd}\n                        }} else {{\n                            json.bad(r, \"{n}\", \"{ename}\")\n                        }}");
                        vals.push(format!("a{k}"));
                    }
                    let _ = writeln!(arms, "                        if json.next_item(r) {{\n                            json.bad(r, \"{n}\", \"{ename}\")\n                        }}\n                        x = {tn}.{n}({})\n                    }}\n                }}", vals.join(", "));
                }
                let d = self.default(t);
                let _ = write!(b, "    json.space(r)\n    if r.i < r.n && r.s[r.i] == '\"' {{\n        let s = json.string(r)\n        match s {{\n{plain}            _ => {{}}\n        }}\n        json.bad(r, s, \"{ename}\")\n        return {d}\n    }}\n");
                let _ = write!(b, "    var x: {tn} = {d}\n    if json.open(r, '{{') {{\n        while json.next_key(r) {{\n            match r.key {{\n{arms}                _ => {{\n                    json.bad(r, r.key, \"{ename}\")\n                    json.skip(r)\n                }}\n            }}\n        }}\n    }}\n    return x\n");
            }
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                let _ = writeln!(b, "    let s = json.string(r)\n    match s {{");
                for v in &e.variants {
                    let _ = writeln!(b, "        \"{0}\" => return {tn}.{0}", v.name);
                }
                let _ = write!(b, "        _ => {{}}\n    }}\n    json.bad(r, s, \"{}\")\n    return {tn}.{}\n", e.name, e.variants[0].name);
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                let sname = s.name.clone();
                let mut arms = String::new();
                for (k, (n, ft)) in fields.iter().enumerate() {
                    let (ftn, d) = (self.tname(&ft.val()), self.default(ft));
                    let _ = writeln!(b, "    var f{k}: {ftn} = {d}\n    var s{k} = false");
                    let rd = self.rd(ft);
                    let _ = write!(arms, "                \"{n}\" => {{\n                    f{k} = {rd}\n                    s{k} = true\n                }}\n");
                }
                let _ = write!(b, "    if json.open(r, '{{') {{\n        while json.next_key(r) {{\n            match r.key {{\n{arms}                _ => json.skip(r)\n            }}\n        }}\n    }}\n");
                for (k, (n, _)) in fields.iter().enumerate() {
                    let _ = writeln!(b, "    if !s{k} {{ json.missing(r, \"{n}\", \"{sname}\") }}");
                }
                let inits: Vec<String> = fields.iter().enumerate().map(|(k, (n, _))| format!("{n}: f{k}")).collect();
                // a broken invariant (spec/contracts.md) is an error of the reader; src/contracts.rs fills in `_invariant`
                let _ = writeln!(b, "    let v = {tn} {{ {} }}\n    json.invalid(r, _invariant(v, \"{tn}\"))\n    return v", inits.join(", "));
            }
            _ => return, // a type that did not check: its error is reported elsewhere
        }
        let _ = write!(self.out, "\nfn {f}(r: json.Reader) -> {tn} {{\n{b}}}\n");
    }
    /// Reports that each value of `t` holds another one.
    fn endless(&mut self, t: &Ty) -> String {
        let (w, n) = (self.what(), self.shown(t));
        self.fail(format!("{w} cannot read `{n}`: each value of it holds another {n}, without end; make one of them a `T?` or an array"));
        "0".into()
    }
    /// A value of `t` to start with, before the reader finds the real one.
    fn default(&mut self, t: &Ty) -> String {
        match t {
            Ty::Float | Ty::F32 => "0.0".into(),
            Ty::Bool => "false".into(),
            Ty::Str => "\"\"".into(),
            Ty::Arr(_) => "[]".into(),
            Ty::Map(..) => "{}".into(),
            t if self.is_value(t) => "json.Value.Null".into(),
            Ty::Enum(..) if self.opt(t).is_some() => "none".into(),
            Ty::Enum(i, _) => {
                let Some(k) = self.base[*i] else { return self.endless(t) };
                let v = &self.p.enums[*i].variants[k];
                let (n, tys) = (v.name.clone(), v.tys.clone());
                let tn = self.tname(t);
                if tys.is_empty() {
                    format!("{tn}.{n}")
                } else {
                    let ds: Vec<String> = tys.iter().map(|x| self.default(x)).collect();
                    format!("{tn}.{n}({})", ds.join(", "))
                }
            }
            Ty::Struct(i) if !self.ends[*i] => self.endless(t),
            Ty::Struct(i) => {
                let f = format!("d_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    let tn = self.tname(t);
                    let s = &self.p.structs[*i];
                    let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                    let mut inits = vec![];
                    for (n, ft) in &fields {
                        let d = self.default(ft);
                        inits.push(format!("{n}: {d}"));
                    }
                    let _ = write!(self.out, "\nfn {f}() -> {tn} {{\n    return {tn} {{ {} }}\n}}\n", inits.join(", "));
                }
                format!("{f}()")
            }
            _ => "0".into(),
        }
    }

    /// A statement that writes `x`, a `t`, to `out` at the depth `ind`.
    fn wr(&mut self, t: &Ty, x: &str, ind: &str) -> String {
        match t {
            Ty::Float => format!("json.put_num(out, {x})"),
            Ty::F32 => format!("json.put_num(out, f64({x}))"),
            Ty::Str => format!("json.put_str(out, {x})"),
            t if self.is_value(t) => format!("json.put({x}, out, {ind})"),
            Ty::Enum(..) if t.is_plain_enum() => format!("json.put_str(out, str({x}))"),
            Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(..) => {
                let f = format!("w_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.writer(&f, t);
                }
                format!("{f}({x}, out, {ind})")
            }
            Ty::U64 | Ty::Bool => format!("json.raw(out, str({x}))"),
            _ => format!("json.put_int(out, long({x}))"),
        }
    }
    fn writer(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let w = self.wr(x, "x[i]", "json.deeper(indent)");
                let _ = write!(b, "    if len(x) == 0 {{\n        json.raw(out, \"[]\")\n        return\n    }}\n    json.raw(out, \"[\")\n    for i in 0..len(x) {{\n        json.item(out, indent, i)\n        {w}\n    }}\n    json.close(out, indent, ']')\n");
            }
            Ty::Map(k, v) => {
                let key = if **k == Ty::Str { "ks[i]" } else { "str(ks[i])" };
                let w = self.wr(v, "x[ks[i]]", "json.deeper(indent)");
                let _ = write!(b, "    let ks = keys(x)\n    if len(ks) == 0 {{\n        json.raw(out, \"{{}}\")\n        return\n    }}\n    json.raw(out, \"{{\")\n    for i in 0..len(ks) {{\n        json.field(out, indent, i, {key})\n        {w}\n    }}\n    json.close(out, indent, '}}')\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                if fields.is_empty() {
                    b.push_str("    json.raw(out, \"{}\")\n");
                } else {
                    b.push_str("    json.raw(out, \"{\")\n");
                    for (k, (n, ft)) in fields.iter().enumerate() {
                        let w = self.wr(ft, &format!("x.{n}"), "json.deeper(indent)");
                        let _ = write!(b, "    json.key(out, indent, {k}, \",\\\"{n}\\\":\")\n    {w}\n");
                    }
                    b.push_str("    json.close(out, indent, '}')\n");
                }
            }
            Ty::Enum(..) if self.opt(t).is_some() => {
                let w = self.wr(&self.opt(t).unwrap(), "v", "indent");
                let _ = write!(b, "    if let v = x {{\n        {w}\n    }} else {{\n        json.raw(out, \"null\")\n    }}\n");
            }
            Ty::Enum(i, _) => {
                let variants: Vec<(String, Vec<Ty>)> = self.p.enums[*i].variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let _ = writeln!(b, "    match x {{");
                for (n, tys) in &variants {
                    if tys.is_empty() {
                        let _ = writeln!(b, "        {n} => json.raw(out, \"\\\"{n}\\\"\")");
                        continue;
                    }
                    let names: Vec<String> = (0..tys.len()).map(|k| format!("a{k}")).collect();
                    let _ = write!(b, "        {n}({}) => {{\n            json.raw(out, \"{{\")\n            json.field(out, indent, 0, \"{n}\")\n            let d = json.deeper(indent)\n            json.raw(out, \"[\")\n", names.join(", "));
                    for (k, vt) in tys.iter().enumerate() {
                        let w = self.wr(vt, &format!("a{k}"), "json.deeper(d)");
                        let _ = write!(b, "            json.item(out, d, {k})\n            {w}\n");
                    }
                    let _ = write!(b, "            json.close(out, d, ']')\n            json.close(out, indent, '}}')\n        }}\n");
                }
                b.push_str("    }\n");
            }
            _ => return, // a type that did not check: its error is reported elsewhere
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}, out: ptr, indent: int) {{\n{b}}}\n");
    }

    /// The value and the error of a `T?` (error None) or `T!E`, which the checker made as enums.
    fn wrap(&self, t: &Ty) -> Option<(Ty, Option<Ty>)> {
        let Ty::Enum(i, _) = t else { return None };
        let e = &self.p.enums[*i];
        let vs = &e.variants;
        match e.names.as_str() {
            "some none" if e.name.ends_with('?') => Some((vs[0].tys[0].clone(), None)),
            "ok err" if e.name.contains('!') => Some((vs[0].tys.first().cloned().unwrap_or(Ty::Void), Some(vs[1].tys[0].clone()))),
            _ => None,
        }
    }

    // ---- snap: values as text, see Kind::Snap ----

    /// Has every type inside `t` a text that the made file can write?
    fn snap_ok(&mut self, t: &Ty, seen: &mut Vec<Ty>) -> bool {
        if seen.contains(t) {
            return true;
        }
        seen.push(t.clone());
        if let Some((v, e)) = self.wrap(t) {
            return (v == Ty::Void || self.snap_ok(&v, seen)) && e.is_none_or(|e| self.snap_ok(&e, seen));
        }
        match t {
            Ty::Arr(x) => self.snap_ok(x, seen),
            Ty::Map(k, v) => self.snap_ok(k, seen) && self.snap_ok(v, seen),
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let tys: Vec<Ty> = s.fields.iter().zip(&s.tys).map(|f| f.1.val()).collect();
                tys.iter().all(|f| self.snap_ok(f, seen))
            }
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                if self.is_value(t) {
                    return true;
                }
                let tys: Vec<Ty> = e.variants.iter().flat_map(|v| v.tys.iter().map(|t| t.val())).collect();
                tys.iter().all(|f| self.snap_ok(f, seen))
            }
            Ty::Void | Ty::Fn(..) | Ty::Ptr | Ty::Obj | Ty::Handle(..) | Ty::Param(..) | Ty::Err => {
                let what = match t {
                    Ty::Fn(..) => "a function".to_string(),
                    Ty::Handle(..) => "a task, channel, mutex or atomic".to_string(),
                    t => self.shown(t),
                };
                let m = format!("snap takes data: numbers, bool, str, arrays, maps, structs and enums; not {what}");
                self.fail_snap(m);
                false
            }
            _ => true,
        }
    }
    fn fail_snap(&mut self, m: String) {
        if !self.errs.iter().any(|d| d.msg == m) {
            self.errs.push(Diag::new("FDG0006", self.sp, m));
        }
    }
    /// The name of a struct or enum as a snapshot shows it: without the file and the number of a generic.
    /// A statement that adds the text of `x`, a `t`, to `out`.
    fn sw(&mut self, t: &Ty, x: &str) -> String {
        if self.wrap(t).is_none() && !self.is_value(t) {
            match t {
                Ty::Str => {
                    if self.done.insert("snap_q".into()) {
                        // a str in quotes, with the escapes of Fledge
                        self.out.push_str("\nfn snap_q(s: str) -> str {\n    return \"\\\"\" + replace(replace(replace(replace(replace(s, \"\\\\\", \"\\\\\\\\\"), \"\\\"\", \"\\\\\\\"\"), \"\\n\", \"\\\\n\"), \"\\r\", \"\\\\r\"), \"\\t\", \"\\\\t\") + \"\\\"\"\n}\n");
                    }
                    return format!("push(out, snap_q({x}))");
                }
                Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) => {}
                Ty::Enum(..) if !t.is_plain_enum() => {}
                _ => return format!("push(out, str({x}))"),
            }
        }
        if self.is_value(t) {
            // JSON as it is; the layout breaks it into lines like the rest
            let a = self.alias(self.homes.1[match t { Ty::Enum(i, _) => *i, _ => 0 }]);
            return format!("push(out, {a}.write({x}))");
        }
        let f = format!("sp_{}", mangle(t));
        if self.done.insert(f.clone()) {
            self.snap_writer(&f, t);
        }
        format!("{f}({x}, out)")
    }
    fn snap_writer(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        if let Some((v, e)) = self.wrap(t) {
            match e {
                None => {
                    let w = self.sw(&v, "v");
                    let _ = write!(b, "    match x {{\n        some(v) => {w}\n        none => push(out, \"none\")\n    }}\n");
                }
                Some(e) => {
                    let ok = if v == Ty::Void { "ok => push(out, \"ok\")".to_string() } else { format!("ok(v) => {{\n            push(out, \"ok(\")\n            {}\n            push(out, \")\")\n        }}", self.sw(&v, "v")) };
                    let w = self.sw(&e, "e");
                    let _ = write!(b, "    match x {{\n        {ok}\n        err(e) => {{\n            push(out, \"err(\")\n            {w}\n            push(out, \")\")\n        }}\n    }}\n");
                }
            }
            let _ = write!(self.out, "\nfn {f}(x: {tn}, out: [str]) {{\n{b}}}\n");
            return;
        }
        match t {
            Ty::Arr(x) => {
                let w = self.sw(x, "x[i]");
                let _ = write!(b, "    push(out, \"[\")\n    for i in 0..len(x) {{\n        if i > 0 {{\n            push(out, \", \")\n        }}\n        {w}\n    }}\n    push(out, \"]\")\n");
            }
            Ty::Map(k, v) => {
                // keys in order, so that the text does not depend on the order they were added in
                let sort = if k.is_integer() || k.is_float() || k.small() || **k == Ty::Str { "\n    sort(ks)" } else { "" };
                let (wk, wv) = (self.sw(k, "ks[i]"), self.sw(v, "x[ks[i]]"));
                let _ = write!(b, "    let ks = keys(x){sort}\n    push(out, \"{{\")\n    for i in 0..len(ks) {{\n        if i > 0 {{\n            push(out, \", \")\n        }}\n        {wk}\n        push(out, \": \")\n        {wv}\n    }}\n    push(out, \"}}\")\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let name = own_name(&s.name).to_string();
                let fields: Vec<(String, Ty)> = s.fields.iter().zip(&s.tys).map(|f| (f.0 .0.clone(), f.1.val())).collect();
                if fields.is_empty() {
                    let _ = writeln!(b, "    push(out, \"{name} {{}}\")");
                } else {
                    let _ = writeln!(b, "    push(out, \"{name} {{ \")");
                    for (k, (n, ft)) in fields.iter().enumerate() {
                        let sep = if k > 0 { ", " } else { "" };
                        let w = self.sw(ft, &format!("x.{n}"));
                        let _ = write!(b, "    push(out, \"{sep}{n}: \")\n    {w}\n");
                    }
                    b.push_str("    push(out, \" }\")\n");
                }
            }
            Ty::Enum(i, _) => {
                let vs: Vec<(String, Vec<Ty>)> = self.p.enums[*i].variants.iter().map(|v| (v.name.clone(), v.tys.iter().map(|t| t.val()).collect())).collect();
                b.push_str("    match x {\n");
                for (n, tys) in &vs {
                    if tys.is_empty() {
                        let _ = writeln!(b, "        {n} => push(out, \"{n}\")");
                        continue;
                    }
                    let names: Vec<String> = (0..tys.len()).map(|k| format!("v{k}")).collect();
                    let _ = write!(b, "        {n}({}) => {{\n            push(out, \"{n}(\")\n", names.join(", "));
                    for (k, ft) in tys.iter().enumerate() {
                        if k > 0 {
                            b.push_str("            push(out, \", \")\n");
                        }
                        let w = self.sw(ft, &names[k]);
                        let _ = writeln!(b, "            {w}");
                    }
                    b.push_str("            push(out, \")\")\n        }\n");
                }
                b.push_str("    }\n");
            }
            _ => return,
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}, out: [str]) {{\n{b}}}\n");
    }
    /// A statement that appends the bytes of `x`, a `t`, to `out`.
    fn enc(&mut self, t: &Ty, x: &str) -> String {
        match t {
            Ty::Int => format!("reflect.put_int(out, {x})"),
            Ty::Long => format!("reflect.put_long(out, {x})"),
            Ty::U64 => format!("reflect.put_u64(out, {x})"),
            Ty::I128 => format!("reflect.put_i128(out, {x})"),
            Ty::U128 => format!("reflect.put_u128(out, {x})"),
            Ty::Float => format!("reflect.put_f64(out, {x})"),
            Ty::F32 => format!("reflect.put_f32(out, {x})"),
            Ty::Bool => format!("reflect.put_bool(out, {x})"),
            Ty::Str => format!("reflect.put_str(out, {x})"),
            Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 | Ty::U32 => format!("reflect.put(out, u64(long({x})), {})", t.size()),
            _ => {
                let f = format!("be_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.encoder(&f, t);
                }
                format!("{f}({x}, out)")
            }
        }
    }
    fn encoder(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let e = self.enc(x, "v");
                let _ = write!(b, "    reflect.put_len(out, len(x))\n    for v in x {{\n        {e}\n    }}\n");
            }
            Ty::Map(k, v) => {
                let (ek, ev) = (self.enc(k, "k"), self.enc(v, "x[k]"));
                let _ = write!(b, "    reflect.put_len(out, len(x))\n    for k in keys(x) {{\n        {ek}\n        {ev}\n    }}\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                for (n, ft) in &fields {
                    let e = self.enc(ft, &format!("x.{n}"));
                    let _ = writeln!(b, "    {e}");
                }
            }
            Ty::Enum(..) if self.opt(t).is_some() => {
                let e = self.enc(&self.opt(t).unwrap(), "v");
                let _ = write!(b, "    if let v = x {{\n        push(out, 1)\n        {e}\n    }} else {{\n        push(out, 0)\n    }}\n");
            }
            Ty::Enum(i, _) => {
                let variants: Vec<(String, Vec<Ty>)> = self.p.enums[*i].variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let _ = writeln!(b, "    match x {{");
                for (k, (n, tys)) in variants.iter().enumerate() {
                    let names: Vec<String> = (0..tys.len()).map(|k| format!("a{k}")).collect();
                    let head = if tys.is_empty() { n.clone() } else { format!("{n}({})", names.join(", ")) };
                    let _ = write!(b, "        {head} => {{\n            reflect.put_int(out, {k})\n");
                    for (j, vt) in tys.iter().enumerate() {
                        let e = self.enc(vt, &format!("a{j}"));
                        let _ = writeln!(b, "            {e}");
                    }
                    b.push_str("        }\n");
                }
                b.push_str("    }\n");
            }
            _ => return,
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}, out: [u8]) {{\n{b}}}\n");
    }
    /// An expression that decodes a `t` from the reader `r`.
    fn dec(&mut self, t: &Ty) -> String {
        match t {
            Ty::Int => "reflect.get_int(r)".into(),
            Ty::Long => "reflect.get_long(r)".into(),
            Ty::U64 => "reflect.get_u64(r)".into(),
            Ty::I128 => "reflect.get_i128(r)".into(),
            Ty::U128 => "reflect.get_u128(r)".into(),
            Ty::Float => "reflect.get_f64(r)".into(),
            Ty::F32 => "reflect.get_f32(r)".into(),
            Ty::Bool => "reflect.get_bool(r)".into(),
            Ty::Str => "reflect.get_str(r)".into(),
            Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 => format!("int(reflect.get_in(r, {}, {}, {}))", t.size(), t.rg().0, t.rg().1),
            Ty::U32 => format!("reflect.get_in(r, 4, 0, {})", u32::MAX),
            _ => {
                let f = format!("bd_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.decoder(&f, t);
                }
                format!("{f}(r)")
            }
        }
    }
    fn decoder(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let d = self.dec(x);
                let _ = write!(b, "    let a: {tn} = []\n    for i in 0..reflect.get_len(r) {{\n        push(a, {d})\n    }}\n    return a\n");
            }
            Ty::Map(k, v) => {
                let (dk, dv) = (self.dec(k), self.dec(v));
                let _ = write!(b, "    let m: {tn} = {{}}\n    for i in 0..reflect.get_len(r) {{\n        let k = {dk}\n        m[k] = {dv}\n    }}\n    return m\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                let mut inits = vec![];
                for (k, (n, ft)) in fields.iter().enumerate() {
                    let d = self.dec(ft);
                    let _ = writeln!(b, "    let f{k} = {d}");
                    inits.push(format!("{n}: f{k}"));
                }
                let _ = writeln!(b, "    return {tn} {{ {} }}", inits.join(", "));
            }
            Ty::Enum(..) if self.opt(t).is_some() => {
                let d = self.dec(&self.opt(t).unwrap());
                let _ = write!(b, "    if !reflect.get_bool(r) {{\n        return none\n    }}\n    return {d}\n");
            }
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                let (ename, n) = (e.name.clone(), e.variants.len());
                let variants: Vec<(String, Vec<Ty>)> = e.variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let _ = writeln!(b, "    let t = reflect.get_tag(r, {n}, \"{ename}\")");
                for (k, (vn, tys)) in variants.iter().enumerate() {
                    if tys.is_empty() {
                        let _ = writeln!(b, "    if t == {k} {{\n        return {tn}.{vn}\n    }}");
                        continue;
                    }
                    let _ = writeln!(b, "    if t == {k} {{");
                    let mut vals = vec![];
                    for (j, vt) in tys.iter().enumerate() {
                        let d = self.dec(vt);
                        let _ = writeln!(b, "        let a{j} = {d}");
                        vals.push(format!("a{j}"));
                    }
                    let _ = writeln!(b, "        return {tn}.{vn}({})\n    }}", vals.join(", "));
                }
                let d = self.default(t);
                let _ = writeln!(b, "    return {d}");
            }
            _ => return,
        }
        let _ = write!(self.out, "\nfn {f}(r: reflect.Reader) -> {tn} {{\n{b}}}\n");
    }

    // ---- prop.any(T): generators and the text of their values ----

    /// Can prop.any make a `t`? Reports why not.
    fn drawable(&mut self, t: &Ty, seen: &mut HashSet<(bool, usize)>) -> bool {
        match t {
            Ty::Arr(x) => self.drawable(x, seen),
            Ty::Map(k, v) => self.drawable(k, seen) && self.drawable(v, seen),
            Ty::Struct(i) => {
                if !seen.insert((true, *i)) {
                    return true;
                }
                let s = &self.p.structs[*i];
                let tys = s.tys.clone();
                tys.iter().all(|f| self.drawable(f, seen))
            }
            Ty::Enum(i, _) => {
                if let Some(x) = self.option(*i).cloned() {
                    return self.drawable(&x, seen);
                }
                if self.result(*i) {
                    self.fail(format!("prop.any cannot make a `{}`; draw the value and make the error yourself", self.p.enums[*i].name));
                    return false;
                }
                if !seen.insert((false, *i)) {
                    return true;
                }
                let e = &self.p.enums[*i];
                let tys: Vec<Ty> = e.variants.iter().flat_map(|v| v.tys.iter().cloned()).collect();
                tys.iter().all(|f| self.drawable(f, seen))
            }
            Ty::Fn(..) | Ty::Ptr | Ty::Obj | Ty::Handle(..) | Ty::Void | Ty::Param(..) => {
                let what = match t {
                    Ty::Fn(..) => "function value".to_string(),
                    Ty::Handle(..) => "task, channel, mutex or atomic".to_string(),
                    t => format!("`{}`", self.shown(t)),
                };
                self.fail(format!("prop.any cannot make a {what}; choose some with prop.pick([...]) or write a generator"));
                false
            }
            Ty::Err => false,
            _ => true,
        }
    }

    /// An expression that draws a `t` at depth `d`.
    fn gen(&mut self, t: &Ty, d: &str) -> String {
        match t {
            Ty::Int => "prop.gen_int()".into(),
            Ty::Long => "prop.gen_long()".into(),
            Ty::U64 => "prop.gen_u64()".into(),
            Ty::I128 => "prop.gen_i128()".into(),
            Ty::U128 => "prop.gen_u128()".into(),
            Ty::Float => "prop.gen_f64()".into(),
            Ty::F32 => "f32(prop.gen_f32())".into(),
            Ty::Bool => "prop.gen_bool()".into(),
            Ty::Str => format!("prop.gen_str({d})"),
            Ty::I8 => "prop.gen_in(-128, 127)".into(),
            Ty::U8 => "prop.gen_in(0, 255)".into(),
            Ty::I16 => "prop.gen_in(-32768, 32767)".into(),
            Ty::U16 => "prop.gen_in(0, 65535)".into(),
            Ty::U32 => "prop.gen_long_in(0, 4294967295)".into(),
            t => {
                let f = format!("g_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.generator(&f, t);
                }
                format!("{f}({d})")
            }
        }
    }
    /// Does data of type `t` hold enum `e` without an array, map or `T?` in between?
    fn reaches(&self, t: &Ty, e: usize, seen: &mut HashSet<(bool, usize)>) -> bool {
        match t {
            Ty::Enum(i, _) if *i == e => true,
            Ty::Enum(i, _) if self.option(*i).is_none() && seen.insert((false, *i)) => self.p.enums[*i].variants.iter().any(|v| v.tys.iter().any(|x| self.reaches(x, e, seen))),
            Ty::Struct(i) if seen.insert((true, *i)) => self.p.structs[*i].tys.iter().any(|x| self.reaches(x, e, seen)),
            _ => false,
        }
    }
    /// A function `f` that draws a struct, enum, array or map.
    fn generator(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let g = self.gen(x, "d + 1");
                let _ = write!(b, "    let a: {tn} = []\n    while prop.gen_more(len(a), d) {{\n        push(a, {g})\n    }}\n    return a\n");
            }
            Ty::Map(k, v) => {
                let (gk, gv) = (self.gen(k, "d + 1"), self.gen(v, "d + 1"));
                let _ = write!(b, "    let m: {tn} = {{}}\n    var n = 0\n    while prop.gen_more(n, d) {{\n        n += 1\n        let k = {gk}\n        m[k] = {gv}\n    }}\n    return m\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                let mut inits = vec![];
                for (k, (n, ft)) in fields.iter().enumerate() {
                    let g = self.gen(ft, "d + 1");
                    let _ = writeln!(b, "    let f{k} = {g}");
                    inits.push(format!("{n}: f{k}"));
                }
                if inits.is_empty() {
                    let _ = writeln!(b, "    return {tn} {{}}");
                } else {
                    let _ = writeln!(b, "    return {tn} {{ {} }}", inits.join(", "));
                }
            }
            Ty::Enum(i, _) if self.option(*i).is_some() => {
                let x = self.option(*i).unwrap().clone();
                let g = self.gen(&x, "d + 1");
                let _ = write!(b, "    if d >= 4 || prop.gen_index(4) == 0 {{\n        return none\n    }}\n    return {g}\n");
            }
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                let vs: Vec<(String, Vec<Ty>)> = e.variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let leaves: Vec<usize> = (0..vs.len()).filter(|&k| !vs[k].1.iter().any(|x| self.reaches(x, *i, &mut HashSet::new()))).collect();
                // deep down only variants that end the data, so that it stays finite
                if !leaves.is_empty() && leaves.len() < vs.len() {
                    let _ = writeln!(b, "    if d >= 4 {{\n        let j = prop.gen_index({})", leaves.len());
                    for (n, &k) in leaves.iter().enumerate() {
                        let body = self.variant(&tn, &vs[k], "            ");
                        let _ = write!(b, "        if j == {n} {{\n{body}        }}\n");
                    }
                    b.push_str("    }\n");
                }
                let _ = writeln!(b, "    let k = prop.gen_index({})", vs.len());
                for (k, v) in vs.iter().enumerate() {
                    let body = self.variant(&tn, v, "        ");
                    if k + 1 < vs.len() {
                        let _ = write!(b, "    if k == {k} {{\n{body}    }}\n");
                    } else {
                        let body = self.variant(&tn, v, "    ");
                        b.push_str(&body);
                    }
                }
            }
            _ => return,
        }
        let _ = write!(self.out, "\nfn {f}(d: int) -> {tn} {{\n{b}}}\n");
    }
    /// Statements that draw the values of a variant and return it.
    fn variant(&mut self, tn: &str, v: &(String, Vec<Ty>), ind: &str) -> String {
        let mut b = String::new();
        let mut names = vec![];
        for (k, t) in v.1.iter().enumerate() {
            let g = self.gen(t, "d + 1");
            let _ = writeln!(b, "{ind}let a{k} = {g}");
            names.push(format!("a{k}"));
        }
        if names.is_empty() {
            let _ = writeln!(b, "{ind}return {tn}.{}", v.0);
        } else {
            let _ = writeln!(b, "{ind}return {tn}.{}({})", v.0, names.join(", "));
        }
        b
    }

    /// An expression with the text of `x`, a `t`, as Fledge writes it.
    fn show(&mut self, t: &Ty, x: &str) -> String {
        match t {
            Ty::Str => format!("prop.gen_quote({x})"),
            Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) => self.shower(t, x),
            Ty::Enum(..) if !t.is_plain_enum() => self.shower(t, x),
            _ => format!("str({x})"),
        }
    }
    fn shower(&mut self, t: &Ty, x: &str) -> String {
        let f = format!("s_{}", mangle(t));
        if !self.done.insert(f.clone()) {
            return format!("{f}({x})");
        }
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(e) => {
                let s = self.show(&e.val(), "y");
                let _ = write!(b, "    let parts: [str] = []\n    for y in x {{\n        push(parts, {s})\n    }}\n    return \"[\" + join(parts, \", \") + \"]\"\n");
            }
            Ty::Map(k, v) => {
                let (sk, sv) = (self.show(k, "k"), self.show(&v.val(), "x[k]"));
                let _ = write!(b, "    let parts: [str] = []\n    for k in keys(x) {{\n        push(parts, {sk} + \": \" + {sv})\n    }}\n    return \"{{\" + join(parts, \", \") + \"}}\"\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let name = s.name.clone();
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().map(|t| t.val())).collect();
                if fields.is_empty() {
                    let _ = writeln!(b, "    return \"{name} {{}}\"");
                } else {
                    let mut parts = vec![];
                    for (n, ft) in &fields {
                        let s = self.show(ft, &format!("x.{n}"));
                        parts.push(format!("\"{n}: \" + {s}"));
                    }
                    let _ = writeln!(b, "    return \"{name} {{ \" + {} + \" }}\"", parts.join(" + \", \" + "));
                }
            }
            Ty::Enum(i, _) if self.option(*i).is_some() => {
                let v = self.option(*i).unwrap().clone();
                let s = self.show(&v, "v");
                let _ = write!(b, "    if let v = x {{\n        return {s}\n    }}\n    return \"none\"\n");
            }
            Ty::Enum(i, _) => {
                let vs: Vec<(String, Vec<Ty>)> = self.p.enums[*i].variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                b.push_str("    let r = match x {\n");
                for (n, tys) in &vs {
                    if tys.is_empty() {
                        let _ = writeln!(b, "        {n} => \"{n}\"");
                        continue;
                    }
                    let names: Vec<String> = (0..tys.len()).map(|k| format!("a{k}")).collect();
                    let shown: Vec<String> = tys.iter().zip(&names).map(|(t, a)| self.show(&t.val(), a)).collect();
                    let _ = writeln!(b, "        {n}({}) => \"{n}(\" + {} + \")\"", names.join(", "), shown.join(" + \", \" + "));
                }
                b.push_str("    }\n    return r\n");
            }
            _ => return format!("str({x})"),
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}) -> str {{\n{b}}}\n");
        format!("{f}({x})")
    }
}
