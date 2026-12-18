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
}
#[derive(Clone, Debug)]
pub struct Need {
    pub kind: Kind,
    pub ty: Ty,
    pub sp: Span,
}

/// A name for a type that can be part of a function name.
pub fn mangle(t: &Ty) -> String {
    match t {
        Ty::Arr(t) => format!("A{}", mangle(t)),
        Ty::Map(k, v) => format!("M{}_{}", mangle(k), mangle(v)),
        Ty::Struct(i) => format!("s{i}"),
        Ty::Enum(i, _) => format!("e{i}"),
        t => format!("{t:?}").to_lowercase(),
    }
}
/// The function of the made file that a call goes to.
pub fn func(kind: Kind, t: &Ty) -> String {
    let k = match kind {
        Kind::Read => "read",
        Kind::Write => "write",
        Kind::Config => "config",
    };
    format!("{k}_{}", mangle(t))
}

pub struct Gen<'a> {
    p: &'a Prog,
    /// file of each struct and enum
    homes: (Vec<usize>, Vec<usize>),
    /// the files of json and config
    json: usize,
    /// files the made file uses, with their names there
    uses: BTreeMap<usize, String>,
    done: HashSet<String>,
    out: String,
    pub errs: Vec<Diag>,
    /// the call that wants the type at hand, for errors
    sp: Span,
}

impl<'a> Gen<'a> {
    pub fn new(p: &'a Prog, homes: (Vec<usize>, Vec<usize>), json: usize, config: Option<usize>) -> Gen<'a> {
        let mut uses = BTreeMap::new();
        uses.insert(json, "json".to_string());
        if let Some(c) = config {
            uses.insert(c, "config".to_string());
        }
        Gen { p, homes, json, uses, done: HashSet::new(), out: String::new(), errs: vec![], sp: Span::default() }
    }

    /// The source of the made file, with its `use` lines; `paths` gives the path of each file.
    /// The files it uses come with their names in it.
    pub fn source(mut self, needs: &[Need], paths: &[String]) -> Result<(String, Vec<(String, usize)>), Vec<Diag>> {
        for n in needs {
            self.sp = n.sp;
            self.top(n.kind, &n.ty);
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
        matches!(t, Ty::Enum(i, _) if self.homes.1[*i] == self.json && self.p.enums[*i].name == "Value")
    }
    fn alias(&mut self, file: usize) -> String {
        let n = self.uses.len();
        self.uses.entry(file).or_insert_with(|| format!("_f{n}")).clone()
    }
    /// The type as the made file writes it.
    fn tname(&mut self, t: &Ty) -> String {
        match t {
            Ty::Arr(t) => format!("[{}]", self.tname(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.tname(k), self.tname(v)),
            Ty::Struct(i) => {
                let a = self.alias(self.homes.0[*i]);
                format!("{a}.{}", self.p.structs[*i].name)
            }
            Ty::Enum(i, _) => {
                let a = self.alias(self.homes.1[*i]);
                format!("{a}.{}", self.p.enums[*i].name)
            }
            t => crate::check::type_name(t).to_string(),
        }
    }
    /// The name of a type for messages.
    fn shown(&self, t: &Ty) -> String {
        match t {
            Ty::Arr(t) => format!("[{}]", self.shown(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.shown(k), self.shown(v)),
            Ty::Struct(i) => self.p.structs[*i].name.clone(),
            Ty::Enum(i, _) => self.p.enums[*i].name.clone(),
            t => crate::check::type_name(t).to_string(),
        }
    }
    /// Can a struct be read or written from another file?
    fn reachable(&mut self, t: &Ty) -> bool {
        let s = match t {
            Ty::Struct(i) => &self.p.structs[*i],
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                if e.name.starts_with('_') {
                    self.fail(format!("json cannot reach `{}`, which is private to its file because its name begins with `_`", e.name));
                    return false;
                }
                if !t.is_plain_enum() && !self.is_value(t) {
                    self.fail(format!("json reads and writes enums without values, as their names, and json.Value; `{}` has values", e.name));
                    return false;
                }
                return true;
            }
            _ => return true,
        };
        let private = if s.name.starts_with('_') { Some(&s.name) } else { s.fields.iter().map(|f| &f.0).find(|f| f.starts_with('_')) };
        if let Some(n) = private {
            let m = format!("json cannot reach `{n}` of `{}`, which is private to its file because its name begins with `_`", s.name);
            self.fail(m);
            return false;
        }
        true
    }

    fn top(&mut self, kind: Kind, t: &Ty) {
        let name = func(kind, t);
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
            Kind::Write => {
                let w = self.wr(t, "x", "indent");
                let _ = write!(self.out, "\nfn {name}(x: {tn}, indent: int) -> str {{\n    let out: [str] = []\n    {w}\n    return join(out, \"\")\n}}\n");
            }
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
                if !matches!(**k, Ty::Str | Ty::Int | Ty::Long) {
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
            Ty::Enum(..) => self.reachable(t),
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
                let _ = write!(b, "    let a: {tn} = []\n    if json.open(r, '[') {{\n        while json.next_item(r) {{\n            push(a, {rd})\n        }}\n    }}\n    return a\n");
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
    /// A value of `t` to start with, before the reader finds the real one.
    fn default(&mut self, t: &Ty) -> String {
        match t {
            Ty::Float | Ty::F32 => "0.0".into(),
            Ty::Bool => "false".into(),
            Ty::Str => "\"\"".into(),
            Ty::Arr(_) => "[]".into(),
            Ty::Map(..) => "{}".into(),
            t if self.is_value(t) => "json.Value.Null".into(),
            Ty::Enum(i, _) => format!("{}.{}", self.tname(t), self.p.enums[*i].variants[0].name),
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
            Ty::Float => format!("push(out, json.num({x}))"),
            Ty::F32 => format!("push(out, json.num(f64({x})))"),
            Ty::Str => format!("push(out, json.quote({x}))"),
            t if self.is_value(t) => format!("json.put({x}, out, {ind})"),
            Ty::Enum(..) => format!("push(out, json.quote(str({x})))"),
            Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) => {
                let f = format!("w_{}", mangle(t));
                if self.done.insert(f.clone()) {
                    self.writer(&f, t);
                }
                format!("{f}({x}, out, {ind})")
            }
            _ => format!("push(out, str({x}))"),
        }
    }
    fn writer(&mut self, f: &str, t: &Ty) {
        let tn = self.tname(t);
        let mut b = String::new();
        match t {
            Ty::Arr(x) => {
                let w = self.wr(x, "x[i]", "json.deeper(indent)");
                let _ = write!(b, "    if len(x) == 0 {{\n        push(out, \"[]\")\n        return\n    }}\n    push(out, \"[\")\n    for i in 0..len(x) {{\n        json.item(out, indent, i)\n        {w}\n    }}\n    json.close(out, indent, \"]\")\n");
            }
            Ty::Map(k, v) => {
                let key = if **k == Ty::Str { "ks[i]" } else { "str(ks[i])" };
                let w = self.wr(v, "x[ks[i]]", "json.deeper(indent)");
                let _ = write!(b, "    let ks = keys(x)\n    if len(ks) == 0 {{\n        push(out, \"{{}}\")\n        return\n    }}\n    push(out, \"{{\")\n    for i in 0..len(ks) {{\n        json.field(out, indent, i, {key})\n        {w}\n    }}\n    json.close(out, indent, \"}}\")\n");
            }
            Ty::Struct(i) => {
                let s = &self.p.structs[*i];
                let fields: Vec<(String, Ty)> = s.fields.iter().map(|f| f.0.clone()).zip(s.tys.iter().cloned()).collect();
                if fields.is_empty() {
                    b.push_str("    push(out, \"{}\")\n");
                } else {
                    b.push_str("    push(out, \"{\")\n");
                    for (k, (n, ft)) in fields.iter().enumerate() {
                        let w = self.wr(ft, &format!("x.{n}"), "json.deeper(indent)");
                        let _ = write!(b, "    json.field(out, indent, {k}, \"{n}\")\n    {w}\n");
                    }
                    b.push_str("    json.close(out, indent, \"}\")\n");
                }
            }
            _ => return, // a type that did not check: its error is reported elsewhere
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}, out: [str], indent: int) {{\n{b}}}\n");
    }
}
