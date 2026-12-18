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
    /// `reflect.encode(x)`
    Encode,
    /// `reflect.decode(T, bytes)`
    Decode,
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
        Kind::Encode => "encode",
        Kind::Decode => "decode",
    };
    format!("{k}_{}", mangle(t))
}

pub struct Gen<'a> {
    p: &'a Prog,
    /// file of each struct and enum
    homes: (Vec<usize>, Vec<usize>),
    /// the file of json, if the program uses it
    json: usize,
    /// files the made file uses, with their names there
    uses: BTreeMap<usize, String>,
    done: HashSet<String>,
    out: String,
    pub errs: Vec<Diag>,
    /// the call that wants the type at hand, for errors
    sp: Span,
    /// making `reflect.encode` or `decode`, not json
    binary: bool,
}

impl<'a> Gen<'a> {
    pub fn new(p: &'a Prog, homes: (Vec<usize>, Vec<usize>), json: Option<usize>, config: Option<usize>, reflect: Option<usize>) -> Gen<'a> {
        let mut uses = BTreeMap::new();
        for (f, n) in [(json, "json"), (config, "config"), (reflect, "reflect")] {
            if let Some(f) = f {
                uses.insert(f, n.to_string());
            }
        }
        let json = json.unwrap_or(usize::MAX);
        Gen { p, homes, json, uses, done: HashSet::new(), out: String::new(), errs: vec![], sp: Span::default(), binary: false }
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
        !self.binary && matches!(t, Ty::Enum(i, _) if self.homes.1[*i] == self.json && self.p.enums[*i].name == "Value")
    }
    /// What a `T?` holds.
    fn wrap(&self, t: &Ty) -> Option<Ty> {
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
        match t {
            Ty::Arr(t) => format!("[{}]", self.tname(t)),
            Ty::Map(k, v) => format!("{{{}: {}}}", self.tname(k), self.tname(v)),
            Ty::Struct(i) => {
                let a = self.alias(self.homes.0[*i]);
                format!("{a}.{}", self.p.structs[*i].name)
            }
            Ty::Enum(..) if self.wrap(t).is_some() => {
                let v = self.wrap(t).unwrap();
                format!("{}?", self.tname(&v))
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
            Ty::Fn(..) => "a function value".into(),
            Ty::Ptr => "a ptr".into(),
            Ty::Handle(..) => "a task, channel, mutex or atomic".into(),
            t => crate::check::type_name(t).to_string(),
        }
    }
    /// Can a struct be read or written from another file?
    fn reachable(&mut self, t: &Ty) -> bool {
        let s = match t {
            Ty::Struct(i) => &self.p.structs[*i],
            Ty::Enum(i, _) => {
                let e = &self.p.enums[*i];
                let w = self.what();
                if self.wrap(t).is_some() {
                    return true;
                }
                if e.names.contains(['?', '!']) || e.name.contains('!') {
                    self.fail(format!("{w} cannot store `{}`; store the value, or an enum of your own", e.name));
                    return false;
                }
                if e.name.starts_with('_') {
                    self.fail(format!("{w} cannot reach `{}`, which is private to its file because its name begins with `_`", e.name));
                    return false;
                }
                return true;
            }
            _ => return true,
        };
        let private = if s.name.starts_with('_') { Some(&s.name) } else { s.fields.iter().map(|f| &f.0).find(|f| f.starts_with('_')) };
        if let Some(n) = private {
            let m = format!("{} cannot reach `{n}` of `{}`, which is private to its file because its name begins with `_`", self.what(), s.name);
            self.fail(m);
            return false;
        }
        true
    }

    fn top(&mut self, kind: Kind, t: &Ty) {
        self.binary = matches!(kind, Kind::Encode | Kind::Decode);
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
            Ty::Fn(..) | Ty::Ptr | Ty::Handle(..) => {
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
            Ty::Enum(..) if self.wrap(t).is_some() => {
                let rd = self.rd(&self.wrap(t).unwrap());
                let _ = write!(b, "    if json.null(r) {{\n        return none\n    }}\n    return {rd}\n");
            }
            Ty::Enum(i, _) if !t.is_plain_enum() => {
                let e = &self.p.enums[*i];
                let (ename, first) = (e.name.clone(), e.variants[0].name.clone());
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
                let _ = write!(b, "    json.space(r)\n    if r.i < r.n && r.s[r.i] == '\"' {{\n        let s = json.string(r)\n        match s {{\n{plain}            _ => {{}}\n        }}\n        json.bad(r, s, \"{ename}\")\n        return {tn}.{first}\n    }}\n");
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
                let _ = writeln!(b, "    return {tn} {{ {} }}", inits.join(", "));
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
            Ty::Enum(..) if self.wrap(t).is_some() => "none".into(),
            Ty::Enum(i, _) => {
                let v = &self.p.enums[*i].variants[0];
                let (n, tys) = (v.name.clone(), v.tys.clone());
                let tn = self.tname(t);
                if tys.is_empty() {
                    format!("{tn}.{n}")
                } else {
                    let ds: Vec<String> = tys.iter().map(|x| self.default(x)).collect();
                    format!("{tn}.{n}({})", ds.join(", "))
                }
            }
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
            Ty::Enum(..) if t.is_plain_enum() => format!("push(out, json.quote(str({x})))"),
            Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Enum(..) => {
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
            Ty::Enum(..) if self.wrap(t).is_some() => {
                let w = self.wr(&self.wrap(t).unwrap(), "v", "indent");
                let _ = write!(b, "    if let v = x {{\n        {w}\n    }} else {{\n        push(out, \"null\")\n    }}\n");
            }
            Ty::Enum(i, _) => {
                let variants: Vec<(String, Vec<Ty>)> = self.p.enums[*i].variants.iter().map(|v| (v.name.clone(), v.tys.clone())).collect();
                let _ = writeln!(b, "    match x {{");
                for (n, tys) in &variants {
                    if tys.is_empty() {
                        let _ = writeln!(b, "        {n} => push(out, \"\\\"{n}\\\"\")");
                        continue;
                    }
                    let names: Vec<String> = (0..tys.len()).map(|k| format!("a{k}")).collect();
                    let _ = write!(b, "        {n}({}) => {{\n            push(out, \"{{\")\n            json.field(out, indent, 0, \"{n}\")\n            let d = json.deeper(indent)\n            push(out, \"[\")\n", names.join(", "));
                    for (k, vt) in tys.iter().enumerate() {
                        let w = self.wr(vt, &format!("a{k}"), "json.deeper(d)");
                        let _ = write!(b, "            json.item(out, d, {k})\n            {w}\n");
                    }
                    let _ = write!(b, "            json.close(out, d, \"]\")\n            json.close(out, indent, \"}}\")\n        }}\n");
                }
                b.push_str("    }\n");
            }
            _ => return, // a type that did not check: its error is reported elsewhere
        }
        let _ = write!(self.out, "\nfn {f}(x: {tn}, out: [str], indent: int) {{\n{b}}}\n");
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
            Ty::Enum(..) if self.wrap(t).is_some() => {
                let e = self.enc(&self.wrap(t).unwrap(), "v");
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
            Ty::Enum(..) if self.wrap(t).is_some() => {
                let d = self.dec(&self.wrap(t).unwrap());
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
}
