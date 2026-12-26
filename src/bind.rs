//! `fledge bind`: Fledge bindings for Win32 functions and COM interfaces, written from Windows metadata
//! (Windows.Win32.winmd, as in Microsoft's crate windows-bindgen; tools/winmd.sh), as windows-rs does for Rust. See spec/bind.md.
//!
//! Output: a Fledge file (structs, constants, typed wrappers) and a C file next to it (one small function per
//! COM method or DLL function, which calls through the vtable or GetProcAddress with the C types of Windows x64).
//! The Fledge side writes C structs into scratch memory of the standard module `com` and turns HRESULTs into errors.
mod plugin;

use crate::winmd::{self, Arg, Meta, Sig};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

type Id = (usize, u32); // (file, TypeDef row)

#[derive(Clone, Copy, PartialEq, Debug)]
enum P {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}

impl P {
    fn size(self) -> usize {
        match self {
            P::I8 | P::U8 => 1,
            P::I16 | P::U16 => 2,
            P::I32 | P::U32 | P::F32 => 4,
            _ => 8,
        }
    }
    /// the name in com.put_X / com.get_X
    fn acc(self) -> &'static str {
        match self {
            P::I8 => "i8",
            P::U8 => "u8",
            P::I16 => "i16",
            P::U16 => "u16",
            P::I32 => "i32",
            P::U32 => "u32",
            P::I64 => "i64",
            P::U64 => "u64",
            P::F32 => "f32",
            P::F64 => "f64",
        }
    }
    /// Fledge type of a value (parameter, result, local)
    fn val(self) -> &'static str {
        match self {
            P::I8 | P::U8 | P::I16 | P::U16 | P::I32 => "int",
            P::U32 | P::I64 => "long",
            P::U64 => "u64",
            P::F32 => "f32",
            P::F64 => "f64",
        }
    }
    /// the number of items of the array `v` as a value of this type
    fn count(self, v: &str) -> String {
        match self.val() {
            "long" => format!("long(len({v}))"),
            "u64" => format!("u64(long(len({v})))"),
            _ => format!("len({v})"),
        }
    }
    /// Fledge type of a struct field or `extern fn` parameter (compact types allowed)
    fn field(self) -> &'static str {
        match self {
            P::I8 => "i8",
            P::U8 => "u8",
            P::I16 => "i16",
            P::U16 => "u16",
            P::I32 => "int",
            P::U32 => "u32",
            P::I64 => "long",
            P::U64 => "u64",
            P::F32 => "f32",
            P::F64 => "f64",
        }
    }
    fn c(self) -> &'static str {
        match self {
            P::I8 => "int8_t",
            P::U8 => "uint8_t",
            P::I16 => "int16_t",
            P::U16 => "uint16_t",
            P::I32 => "int32_t",
            P::U32 => "uint32_t",
            P::I64 => "int64_t",
            P::U64 => "uint64_t",
            P::F32 => "float",
            P::F64 => "double",
        }
    }
    fn zero(self) -> &'static str {
        match self {
            P::F32 | P::F64 => "0.0",
            _ => "0",
        }
    }
}

/// A type as the generator sees it.
#[derive(Clone, PartialEq, Debug)]
enum T {
    Void,
    P(P),
    /// an enum: its name and underlying type
    Enum(String, P),
    Hresult,
    Guid,
    /// a struct or union by value
    Rec(Id),
    /// a COM interface pointer
    Iface(Id),
    /// a zero-terminated text: wide (UTF-16) or not
    Text(bool),
    /// a function pointer (delegate)
    FnPtr,
    Ptr(Box<T>),
    Arr(Box<T>, u32),
}

struct Rec {
    name: String,
    union: bool,
    size: usize,
    align: usize,
    /// name, type, offset, the field that counts the items when this is a pointer to an array
    fields: Vec<(String, T, usize, Option<String>)>,
}

struct Method {
    name: String,
    ret: T,
    params: Vec<Param>,
}
struct Param {
    name: String,
    ty: T,
    flags: u32,
    /// NativeArrayInfo: the parameter that counts the items, or a fixed count
    count_param: Option<usize>,
    count_const: Option<u32>,
    com_out: bool,
    sized: bool,
}

struct Iface {
    name: String,
    iid: Option<[u8; 16]>,
    base: Option<Id>,
    methods: Vec<Method>,
}

#[derive(Default)]
struct Out {
    fdg: String,
    c: String,
}

const RESERVED: &[&str] = &[
    "fn", "struct", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break", "continue", "assert", "true",
    "false", "match", "len", "long", "int", "str", "min", "max", "print", "array", "push", "u64", "f64", "f32", "none", "fail",
    "exit", "map", "copy", "sort", "hash", "range", "enum", "const", "use", "link", "extern", "spawn", "parallel", "checked", "unchecked", "com", "c",
    "ptr", "bool", "u32", "u8", "i8", "u16", "i16", "float", "double", "byte", "ulong", "uint", "short", "ushort", "sbyte", "i32",
    "i64", "type", "this_",
];

fn ident(n: &str) -> String {
    if RESERVED.contains(&n) { format!("{n}_") } else { n.to_string() }
}

struct Gen<'a> {
    md: &'a Meta,
    module: String,
    /// short name -> TypeDef
    types: HashMap<String, Id>,
    /// function name -> (file, MethodDef row)
    funcs: HashMap<String, (usize, u32)>,
    /// constant name -> (file, Field row)
    consts: BTreeMap<String, (usize, u32)>,
    /// Constant table: (file, field row) -> (element type, value bytes)
    constant: HashMap<(usize, u32), (u8, Vec<u8>)>,
    /// ClassLayout packing by TypeDef
    packing: HashMap<Id, usize>,
    recs: HashMap<Id, Rec>,
    ifaces: HashMap<Id, Iface>,
    /// what to write, in order of discovery
    want_recs: Vec<Id>,
    want_enums: Vec<(String, Id)>,
    want_ifaces: Vec<Id>,
    full_ifaces: HashSet<Id>,
    impls: Vec<Id>,
    want_funcs: Vec<String>,
    want_consts: Vec<String>,
    hresults: BTreeMap<String, i32>,
    namespaces: HashSet<String>,
}

fn guid_bytes(fixed: &[Arg]) -> Option<[u8; 16]> {
    if fixed.len() != 11 {
        return None;
    }
    let n = |i: usize| match &fixed[i] {
        Arg::Int(v) => *v as u64,
        _ => 0,
    };
    let mut g = [0u8; 16];
    g[..4].copy_from_slice(&(n(0) as u32).to_le_bytes());
    g[4..6].copy_from_slice(&(n(1) as u16).to_le_bytes());
    g[6..8].copy_from_slice(&(n(2) as u16).to_le_bytes());
    for i in 0..8 {
        g[8 + i] = n(3 + i) as u8;
    }
    Some(g)
}

fn guid_text(g: &[u8; 16]) -> String {
    let d1 = u32::from_le_bytes(g[..4].try_into().unwrap());
    let d2 = u16::from_le_bytes(g[4..6].try_into().unwrap());
    let d3 = u16::from_le_bytes(g[6..8].try_into().unwrap());
    format!("{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{}", g[8], g[9], g[10..].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

impl<'a> Gen<'a> {
    fn new(md: &'a Meta, module: &str) -> Gen<'a> {
        let mut g = Gen {
            md,
            module: module.to_string(),
            types: HashMap::new(),
            funcs: HashMap::new(),
            consts: BTreeMap::new(),
            constant: HashMap::new(),
            packing: HashMap::new(),
            recs: HashMap::new(),
            ifaces: HashMap::new(),
            want_recs: vec![],
            want_enums: vec![],
            want_ifaces: vec![],
            full_ifaces: HashSet::new(),
            impls: vec![],
            want_funcs: vec![],
            want_consts: vec![],
            hresults: BTreeMap::new(),
            namespaces: HashSet::new(),
        };
        for (fi, f) in md.files.iter().enumerate() {
            for r in 1..=f.rows(winmd::CONSTANT) {
                let (t, row) = winmd::decode(f.col(winmd::CONSTANT, r, 1), 2, &[winmd::FIELD, winmd::PARAM, 0x17]);
                if t == winmd::FIELD {
                    g.constant.insert((fi, row), ((f.col(winmd::CONSTANT, r, 0) & 0xFF) as u8, f.blob(winmd::CONSTANT, r, 2).to_vec()));
                }
            }
            for r in 1..=f.rows(winmd::CLASSLAYOUT) {
                g.packing.insert((fi, f.col(winmd::CLASSLAYOUT, r, 2)), f.col(winmd::CLASSLAYOUT, r, 0) as usize);
            }
            for r in 1..=f.rows(winmd::TYPEDEF) {
                if md.outer.contains_key(&(fi, r)) {
                    continue;
                }
                let name = f.str(winmd::TYPEDEF, r, 1).to_string();
                if name == "Apis" {
                    for m in f.list(winmd::TYPEDEF, r, 5, winmd::METHODDEF) {
                        let at = g.funcs.entry(f.str(winmd::METHODDEF, m, 3).to_string()).or_insert((fi, m));
                        if !md.for_x64(at.0, winmd::METHODDEF, at.1) {
                            *at = (fi, m);
                        }
                    }
                    for k in f.list(winmd::TYPEDEF, r, 4, winmd::FIELD) {
                        g.consts.entry(f.str(winmd::FIELD, k, 1).to_string()).or_insert((fi, k));
                    }
                    continue;
                }
                // of types defined once per architecture, the one for x64
                if !md.for_x64(fi, winmd::TYPEDEF, r) {
                    continue;
                }
                g.types.entry(name).or_insert((fi, r));
            }
        }
        g
    }

    fn file(&self, id: Id) -> &winmd::File {
        &self.md.files[id.0]
    }
    fn short(&self, id: Id) -> String {
        let f = self.file(id);
        let n = f.str(winmd::TYPEDEF, id.1, 1).to_string();
        match self.md.outer.get(&id) {
            Some(&o) => {
                let inner = n.trim_start_matches('_').trim_end_matches("_e__Union").trim_end_matches("_e__Struct").to_string();
                format!("{}_{}", self.short((id.0, o)), inner)
            }
            None => n,
        }
    }
    fn namespace(&self, id: Id) -> String {
        match self.md.outer.get(&id) {
            Some(&o) => self.namespace((id.0, o)),
            None => self.file(id).str(winmd::TYPEDEF, id.1, 2).to_string(),
        }
    }
    fn extends(&self, id: Id) -> String {
        let f = self.file(id);
        let (t, r) = winmd::typedeforref(f.col(winmd::TYPEDEF, id.1, 3));
        let (ns, n) = self.md.name_of(id.0, t, r);
        format!("{ns}.{n}")
    }
    fn has_attr(&self, fi: usize, table: usize, r: u32, name: &str) -> bool {
        self.md.attrs(fi, table, r).iter().any(|a| a.0 == name)
    }

    /// The generator's type for a signature type of file `fi`.
    fn ty(&self, fi: usize, s: &Sig) -> T {
        match s {
            Sig::Void => T::Void,
            Sig::Bool | Sig::I8 => T::P(P::I8),
            Sig::U8 => T::P(P::U8),
            Sig::I16 => T::P(P::I16),
            Sig::Char | Sig::U16 => T::P(P::U16),
            Sig::I32 => T::P(P::I32),
            Sig::U32 => T::P(P::U32),
            Sig::I64 | Sig::ISize => T::P(P::I64),
            Sig::U64 | Sig::USize => T::P(P::U64),
            Sig::F32 => T::P(P::F32),
            Sig::F64 => T::P(P::F64),
            Sig::String | Sig::Object => T::Ptr(Box::new(T::Void)),
            Sig::Const(x) => self.ty(fi, x),
            Sig::Ptr(x) => match self.ty(fi, x) {
                // a pointer to a wide or narrow char that is not one of the text typedefs stays a pointer
                inner => T::Ptr(Box::new(inner)),
            },
            Sig::Array(x, n) => T::Arr(Box::new(self.ty(fi, x)), *n),
            Sig::Named(t, r) => {
                let (ns, n) = self.md.name_of(fi, *t, *r);
                if ns == "System" && n == "Guid" {
                    return T::Guid;
                }
                let Some(id) = self.md.resolve(fi, *t, *r) else { return T::Ptr(Box::new(T::Void)) };
                // prefer the x64 one of types defined per architecture
                let id = if self.md.outer.contains_key(&id) { id } else { self.types.get(&n).copied().filter(|x| self.short(*x) == n).unwrap_or(id) };
                self.named(id)
            }
        }
    }

    fn named(&self, id: Id) -> T {
        let f = self.file(id);
        let name = self.short(id);
        let flags = f.col(winmd::TYPEDEF, id.1, 0);
        if flags & 0x20 != 0 {
            return T::Iface(id);
        }
        match self.extends(id).as_str() {
            "System.Enum" => {
                let fields = f.list(winmd::TYPEDEF, id.1, 4, winmd::FIELD);
                let under = fields.clone().next().map(|k| self.ty(id.0, &winmd::field_sig(f.blob(winmd::FIELD, k, 2)))).unwrap_or(T::P(P::I32));
                let p = if let T::P(p) = under { p } else { P::I32 };
                T::Enum(name, p)
            }
            "System.MulticastDelegate" => T::FnPtr,
            "System.ValueType" => {
                if self.has_attr(id.0, winmd::TYPEDEF, id.1, "NativeTypedefAttribute") || self.has_attr(id.0, winmd::TYPEDEF, id.1, "MetadataTypedefAttribute") {
                    match name.as_str() {
                        "HRESULT" => return T::Hresult,
                        "PSTR" | "PCSTR" => return T::Text(false),
                        "PWSTR" | "PCWSTR" => return T::Text(true),
                        _ => {}
                    }
                    let k = f.list(winmd::TYPEDEF, id.1, 4, winmd::FIELD).start;
                    let inner = self.ty(id.0, &winmd::field_sig(f.blob(winmd::FIELD, k, 2)));
                    return inner;
                }
                T::Rec(id)
            }
            _ => T::Ptr(Box::new(T::Void)),
        }
    }

    fn size_align(&mut self, t: &T) -> (usize, usize) {
        match t {
            T::Void => (0, 1),
            T::P(p) | T::Enum(_, p) => (p.size(), p.size()),
            T::Hresult => (4, 4),
            T::Guid => (16, 4),
            T::Rec(id) => {
                self.rec(*id);
                let r = &self.recs[id];
                (r.size, r.align)
            }
            T::Iface(_) | T::Text(_) | T::FnPtr | T::Ptr(_) => (8, 8),
            T::Arr(x, n) => {
                let (s, a) = self.size_align(x);
                (s * *n as usize, a)
            }
        }
    }

    /// Layout of a struct or union for Windows x64.
    fn rec(&mut self, id: Id) {
        if self.recs.contains_key(&id) {
            return;
        }
        let f = &self.md.files[id.0];
        let union = f.col(winmd::TYPEDEF, id.1, 0) & 0x18 == 0x10; // ExplicitLayout
        let pack = self.packing.get(&id).copied().filter(|&p| p > 0).unwrap_or(16);
        let mut fields = vec![];
        let (mut off, mut size, mut align) = (0usize, 0usize, 1usize);
        let list: Vec<u32> = f.list(winmd::TYPEDEF, id.1, 4, winmd::FIELD).collect();
        let mut raw = vec![];
        for k in list {
            if f.col(winmd::FIELD, k, 0) & 0x10 != 0 {
                continue; // static
            }
            let name = f.str(winmd::FIELD, k, 1).to_string();
            let s = winmd::field_sig(f.blob(winmd::FIELD, k, 2));
            let mut count = None;
            for (n, blob, sig) in self.md.attrs(id.0, winmd::FIELD, k) {
                if n == "NativeArrayInfoAttribute" {
                    for (an, v) in winmd::attr_args(&blob, &sig).1 {
                        if let ("CountFieldName", Arg::Str(Some(c))) = (an.as_str(), v) {
                            count = Some(c);
                        }
                    }
                }
            }
            raw.push((name, self.ty(id.0, &s), count));
        }
        for (name, t, count) in raw {
            let (s, a) = self.size_align(&t);
            let a = a.min(pack).max(1);
            align = align.max(a);
            if union {
                size = size.max(s);
                fields.push((name, t, 0, count));
            } else {
                off = off.div_ceil(a) * a;
                fields.push((name, t, off, count));
                off += s;
                size = off;
            }
        }
        let size = size.div_ceil(align) * align;
        let name = self.short(id);
        self.recs.insert(id, Rec { name, union, size, align, fields });
    }

    fn params_of(&self, fi: usize, m: u32) -> (T, Vec<Param>) {
        let f = &self.md.files[fi];
        let (ret, sigs) = winmd::method_sig(f.blob(winmd::METHODDEF, m, 4));
        let mut params: Vec<Param> = sigs
            .iter()
            .enumerate()
            .map(|(i, s)| Param { name: format!("p{i}"), ty: self.ty(fi, s), flags: 0, count_param: None, count_const: None, com_out: false, sized: false })
            .collect();
        for r in f.list(winmd::METHODDEF, m, 5, winmd::PARAM) {
            let seq = f.col(winmd::PARAM, r, 1) as usize;
            if seq == 0 || seq > params.len() {
                continue;
            }
            let p = &mut params[seq - 1];
            p.name = f.str(winmd::PARAM, r, 2).to_string();
            p.flags = f.col(winmd::PARAM, r, 0);
            for (n, blob, sig) in self.md.attrs(fi, winmd::PARAM, r) {
                match n.as_str() {
                    "NativeArrayInfoAttribute" => {
                        for (an, v) in winmd::attr_args(&blob, &sig).1 {
                            match (an.as_str(), v) {
                                ("CountParamIndex", Arg::Int(i)) => p.count_param = Some(i as usize),
                                ("CountConst", Arg::Int(i)) => p.count_const = Some(i as u32),
                                _ => {}
                            }
                        }
                    }
                    "ComOutPtrAttribute" => p.com_out = true,
                    "MemorySizeAttribute" => p.sized = true,
                    _ => {}
                }
            }
        }
        (self.ty(fi, &ret), params)
    }

    fn iface(&mut self, id: Id) {
        if self.ifaces.contains_key(&id) {
            return;
        }
        let f = &self.md.files[id.0];
        let mut iid = None;
        for (n, blob, sig) in self.md.attrs(id.0, winmd::TYPEDEF, id.1) {
            if n == "GuidAttribute" {
                iid = guid_bytes(&winmd::attr_args(&blob, &sig).0);
            }
        }
        let mut base = None;
        for r in 1..=f.rows(winmd::INTERFACEIMPL) {
            if f.col(winmd::INTERFACEIMPL, r, 0) == id.1 {
                let (t, row) = winmd::typedeforref(f.col(winmd::INTERFACEIMPL, r, 1));
                base = self.md.resolve(id.0, t, row);
                break;
            }
        }
        let mut methods = vec![];
        for m in f.list(winmd::TYPEDEF, id.1, 5, winmd::METHODDEF) {
            let (ret, params) = self.params_of(id.0, m);
            methods.push(Method { name: f.str(winmd::METHODDEF, m, 3).to_string(), ret, params });
        }
        let name = self.short(id);
        self.ifaces.insert(id, Iface { name, iid, base, methods });
        if let Some(b) = base {
            self.iface(b);
        }
    }

    /// The names of the methods of `chain`, for each interface of it. C++ tells overloads apart by their arguments:
    /// here the second one with a name gets a 2, the next a 3, in the order of the vtable, so that an interface and
    /// those that extend it give a method the same name.
    fn method_names(&self, chain: &[Id]) -> Vec<Vec<String>> {
        let mut taken = HashSet::new();
        let mut unique = |n: &String| {
            let mut name = n.clone();
            let mut k = 2;
            while !taken.insert(name.clone()) {
                name = format!("{n}{k}");
                k += 1;
            }
            name
        };
        chain.iter().map(|c| self.ifaces[c].methods.iter().map(|m| unique(&m.name)).collect()).collect()
    }

    /// The chain of an interface: IUnknown first, the interface last.
    fn chain(&self, id: Id) -> Vec<Id> {
        let mut v = vec![id];
        let mut c = id;
        while let Some(b) = self.ifaces[&c].base {
            v.push(b);
            c = b;
        }
        v.reverse();
        v
    }

    /// Note a type and what it needs.
    fn need(&mut self, t: &T) {
        match t {
            T::Enum(n, _) => {
                if !self.want_enums.iter().any(|e| &e.0 == n) {
                    if let Some(&id) = self.types.get(n) {
                        self.namespaces.insert(self.namespace(id));
                        self.want_enums.push((n.clone(), id));
                    }
                }
            }
            T::Rec(id) => {
                if !self.want_recs.contains(id) {
                    self.rec(*id);
                    self.want_recs.push(*id);
                    self.namespaces.insert(self.namespace(*id));
                    let ts: Vec<T> = self.recs[id].fields.iter().map(|f| f.1.clone()).collect();
                    for t in ts {
                        self.need(&t);
                    }
                }
            }
            T::Iface(id) => {
                if !self.want_ifaces.contains(id) {
                    self.iface(*id);
                    self.namespaces.insert(self.namespace(*id));
                    for b in self.chain(*id) {
                        if !self.want_ifaces.contains(&b) {
                            self.want_ifaces.push(b);
                        }
                    }
                }
            }
            T::Ptr(x) | T::Arr(x, _) => self.need(x),
            _ => {}
        }
    }

    fn need_method(&mut self, m_ret: &T, params: &[T]) {
        self.need(m_ret);
        for p in params {
            self.need(p);
        }
    }

    /// Add a name the user asked for: a type, function or constant, or a prefix with `*`.
    fn root(&mut self, name: &str, imp: bool) -> Result<(), String> {
        if let Some(pre) = name.strip_suffix('*') {
            let mut n = 0;
            let consts: Vec<String> = self.consts.keys().filter(|k| k.starts_with(pre)).cloned().collect();
            for c in consts {
                self.root(&c, false)?;
                n += 1;
            }
            let mut fs: Vec<String> = self.funcs.keys().filter(|k| k.starts_with(pre)).cloned().collect();
            fs.sort();
            for c in fs {
                self.root(&c, false)?;
                n += 1;
            }
            let mut ts: Vec<String> = self.types.keys().filter(|k| k.starts_with(pre)).cloned().collect();
            ts.sort();
            for c in ts {
                self.root(&c, false)?;
                n += 1;
            }
            if n == 0 {
                return Err(format!("nothing in the metadata starts with `{pre}`"));
            }
            return Ok(());
        }
        if let Some(&id) = self.types.get(name) {
            let t = self.named(id);
            match &t {
                T::Iface(id) => {
                    let id = *id;
                    self.need(&t);
                    self.full_ifaces.insert(id);
                    self.namespaces.insert(self.namespace(id));
                    let mut ts = vec![];
                    for c in self.chain(id) {
                        for m in &self.ifaces[&c].methods {
                            ts.push(m.ret.clone());
                            ts.extend(m.params.iter().map(|p| p.ty.clone()));
                        }
                    }
                    for x in ts {
                        self.need(&x);
                    }
                    if imp && !self.impls.contains(&id) {
                        self.impls.push(id);
                    }
                }
                T::FnPtr => {}
                t => self.need(&t.clone()),
            }
            return Ok(());
        }
        if let Some(&(fi, m)) = self.funcs.get(name) {
            if !self.want_funcs.iter().any(|f| f == name) {
                self.want_funcs.push(name.to_string());
                let (ret, params) = self.params_of(fi, m);
                let ts: Vec<T> = params.iter().map(|p| p.ty.clone()).collect();
                self.need_method(&ret, &ts);
            }
            return Ok(());
        }
        if self.consts.contains_key(name) {
            if !self.want_consts.iter().any(|f| f == name) {
                self.want_consts.push(name.to_string());
            }
            return Ok(());
        }
        Err(format!("`{name}` is not in the metadata: no type, function or constant has this name"))
    }

    // ---- Fledge names and types ----

    fn tname(&self, id: Id) -> String {
        self.short(id)
    }

    /// Fledge type of a value of t in a struct field.
    fn ftype(&mut self, t: &T, count: bool) -> String {
        match t {
            T::Void => "ptr".into(),
            T::P(p) | T::Enum(_, p) => p.field().into(),
            T::Hresult => "int".into(),
            T::Guid => "com.GUID".into(),
            T::Rec(id) => self.tname(*id),
            T::Iface(id) => format!("{}?", self.tname(*id)),
            T::Text(_) => "str".into(),
            T::FnPtr => "ptr".into(),
            T::Ptr(x) if count && matches!(**x, T::Rec(_) | T::P(_) | T::Enum(..)) => format!("[{}]", self.ftype(x, false)),
            T::Ptr(_) => "ptr".into(),
            T::Arr(x, _) if matches!(**x, T::P(P::U16)) => "str".into(),
            T::Arr(x, _) => format!("[{}]", self.ftype(x, false)),
        }
    }

    /// Fledge value type of t (parameters, results).
    fn vtype(&mut self, t: &T) -> String {
        match t {
            T::P(p) | T::Enum(_, p) => p.val().into(),
            T::Iface(id) => self.tname(*id),
            _ => self.ftype(t, false),
        }
    }

    fn zero(&mut self, t: &T, count: bool) -> String {
        match t {
            T::Void | T::FnPtr => "com.null()".into(),
            T::P(p) | T::Enum(_, p) => p.zero().into(),
            T::Hresult => "0".into(),
            T::Guid => "com.GUID { lo: 0, hi: 0 }".into(),
            T::Rec(id) => format!("new_{}()", self.tname(*id)),
            T::Iface(_) => "none".into(),
            T::Text(_) => "\"\"".into(),
            T::Ptr(x) if count && matches!(**x, T::Rec(_) | T::P(_) | T::Enum(..)) => {
                let it = self.ftype(x, false);
                format!("_empty_{}()", sanitize(&it))
            }
            T::Ptr(_) => "com.null()".into(),
            T::Arr(x, _) if matches!(**x, T::P(P::U16)) => "\"\"".into(),
            T::Arr(x, n) => {
                let z = self.zero(x, false);
                if matches!(**x, T::Rec(_)) {
                    // array() would share one struct between the items
                    format!("_fill_{}({n})", self.tname(match **x {
                        T::Rec(id) => id,
                        _ => unreachable!(),
                    }))
                } else {
                    format!("array({n}, {z})")
                }
            }
        }
    }

    /// Statements that write value `v` of type t at `p + off`.
    fn put(&mut self, o: &mut String, ind: &str, t: &T, p: &str, off: &str, v: &str, count: bool) {
        let at = if off == "0" { p.to_string() } else { format!("com.offset({p}, {off})") };
        match t {
            T::Void => {}
            T::P(x) | T::Enum(_, x) => {
                let _ = writeln!(o, "{ind}com.put_{}({p}, {off}, {v})", x.acc());
            }
            T::Hresult => {
                let _ = writeln!(o, "{ind}com.put_i32({p}, {off}, {v})");
            }
            T::Guid => {
                let _ = writeln!(o, "{ind}com.put_guid({p}, {off}, {v})");
            }
            T::Rec(id) => {
                let _ = writeln!(o, "{ind}write_{}({at}, {v})", self.tname(*id));
            }
            T::Iface(_) => {
                let _ = writeln!(o, "{ind}if let x_ = {v} {{\n{ind}\tcom.put_ptr({p}, {off}, x_.raw)\n{ind}}}");
            }
            T::Text(w) => {
                let f = if *w { "wide" } else { "cstr" };
                let _ = writeln!(o, "{ind}com.put_ptr({p}, {off}, com.{f}({v}))");
            }
            T::FnPtr => {
                let _ = writeln!(o, "{ind}com.put_ptr({p}, {off}, {v})");
            }
            T::Ptr(x) if count && matches!(**x, T::Rec(_) | T::P(_) | T::Enum(..)) => {
                let (s, _) = self.size_align(x);
                let _ = writeln!(o, "{ind}if len({v}) > 0 {{");
                let _ = writeln!(o, "{ind}\tlet q_ = com.scratch(long(len({v})) * {s})");
                let _ = writeln!(o, "{ind}\tfor i_ in 0..len({v}) {{");
                let inner = format!("{v}[i_]");
                let off2 = format!("long(i_) * {s}");
                let x = (**x).clone();
                self.put(o, &format!("{ind}\t\t"), &x, "q_", &off2, &inner, false);
                let _ = writeln!(o, "{ind}\t}}\n{ind}\tcom.put_ptr({p}, {off}, q_)\n{ind}}}");
            }
            T::Ptr(_) => {
                let _ = writeln!(o, "{ind}com.put_ptr({p}, {off}, {v})");
            }
            T::Arr(x, n) if matches!(**x, T::P(P::U16)) => {
                let _ = writeln!(o, "{ind}com.put_text16({at}, {n}, {v})");
            }
            T::Arr(x, n) => {
                let (s, _) = self.size_align(x);
                let _ = writeln!(o, "{ind}for i_ in 0..min(len({v}), {n}) {{");
                let inner = format!("{v}[i_]");
                let off2 = if off == "0" { format!("long(i_) * {s}") } else { format!("{off} + long(i_) * {s}") };
                let x = (**x).clone();
                self.put(o, &format!("{ind}\t"), &x, p, &off2, &inner, false);
                let _ = writeln!(o, "{ind}}}");
            }
        }
    }

    /// An expression that reads a value of type t at `p + off`; `cnt`: expression of the item count for arrays.
    fn get(&mut self, t: &T, p: &str, off: &str, cnt: Option<&str>) -> String {
        let at = if off == "0" { p.to_string() } else { format!("com.offset({p}, {off})") };
        match t {
            T::Void => "0".into(),
            T::P(x) | T::Enum(_, x) => format!("com.get_{}({p}, {off})", x.acc()),
            T::Hresult => format!("com.get_i32({p}, {off})"),
            T::Guid => format!("com.get_guid({p}, {off})"),
            T::Rec(id) => format!("read_{}({at})", self.tname(*id)),
            T::Iface(id) => format!("_opt_{}(com.get_ptr({p}, {off}))", self.tname(*id)),
            T::Text(w) => format!("com.{}(com.get_ptr({p}, {off}))", if *w { "text16" } else { "text" }),
            T::FnPtr => format!("com.get_ptr({p}, {off})"),
            T::Ptr(x) if cnt.is_some() && matches!(**x, T::Rec(_) | T::P(_) | T::Enum(..)) => {
                let it = self.ftype(x, false);
                format!("_read_arr_{}(com.get_ptr({p}, {off}), {})", sanitize(&it), cnt.unwrap())
            }
            T::Ptr(_) => format!("com.get_ptr({p}, {off})"),
            T::Arr(x, n) if matches!(**x, T::P(P::U16)) => format!("com.text16n({at}, {n})"),
            T::Arr(x, n) => {
                let it = self.ftype(x, false);
                format!("_read_arr_{}({at}, {n})", sanitize(&it))
            }
        }
    }
}

fn sanitize(t: &str) -> String {
    t.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

/// How a parameter appears in the Fledge wrapper.
#[derive(Clone, Debug)]
enum How {
    /// a number passed as it is
    Scalar(P),
    /// computed from the length of another parameter's array
    Count(usize, P),
    /// a struct, union or GUID given by value, passed as a pointer to a copy (`opt`: may be none)
    In(T, bool),
    /// the same, by value in C
    ByVal(T),
    /// an array of items, passed as a pointer to the first; `fixed`: C reads this many
    Arr(T, Option<u32>),
    /// a COM interface (`opt`: may be none)
    Obj(Id, bool),
    /// text
    Text(bool),
    /// the iid of `riid, ppv`: the wrapper takes a com.Kind[T]
    Kind,
    /// the result: written by C, returned by the wrapper
    Result(T),
    /// passed through as ptr
    Raw,
}

impl<'a> Gen<'a> {
    fn classify(&self, m: &Method, is_ret_struct: bool) -> Vec<How> {
        let n = m.params.len();
        let mut how: Vec<Option<How>> = vec![None; n];
        let mut result_taken = matches!(m.ret, T::Rec(_)) || is_ret_struct;
        let scalar_ret = !matches!(m.ret, T::Void | T::Hresult);
        if scalar_ret {
            result_taken = true;
        }
        // riid + void**
        for i in 0..n {
            let p = &m.params[i];
            if i + 1 < n && matches!(&p.ty, T::Ptr(x) if **x == T::Guid) && p.flags & 2 == 0 {
                let q = &m.params[i + 1];
                if matches!(&q.ty, T::Ptr(x) if matches!(**x, T::Ptr(ref y) if **y == T::Void)) && (q.com_out || q.flags & 2 != 0) && !result_taken {
                    how[i] = Some(How::Kind);
                    how[i + 1] = Some(How::Result(T::Ptr(Box::new(T::Void))));
                    result_taken = true;
                }
            }
        }
        // in arrays and their counts
        for i in 0..n {
            if how[i].is_some() {
                continue;
            }
            let p = &m.params[i];
            let is_out = p.flags & 2 != 0;
            if let T::Ptr(x) = &p.ty {
                let item_ok = matches!(**x, T::Rec(_) | T::P(_) | T::Enum(..) | T::Iface(_) | T::Guid);
                if !is_out && item_ok && !p.sized {
                    if let Some(c) = p.count_param.filter(|&c| c < n && how[c].is_none()) {
                        if let T::P(cp) | T::Enum(_, cp) = m.params[c].ty {
                            how[i] = Some(How::Arr((**x).clone(), None));
                            how[c] = Some(How::Count(i, cp));
                            continue;
                        }
                    }
                    if let Some(k) = p.count_const {
                        how[i] = Some(How::Arr((**x).clone(), Some(k)));
                        continue;
                    }
                }
            }
        }
        // the result: the last out parameter that is one value, preferring one that is not optional
        // (D3DCompile: ppCode, not ppErrorMsgs)
        for optional in [false, true] {
            if result_taken {
                break;
            }
            for i in (0..n).rev() {
                let p = &m.params[i];
                if how[i].is_some() || p.flags & 2 == 0 || p.flags & 1 != 0 || p.count_param.is_some() || p.count_const.is_some() || p.sized {
                    continue;
                }
                if !optional && p.flags & 0x10 != 0 {
                    continue;
                }
                if let T::Ptr(x) = &p.ty {
                    if matches!(**x, T::Iface(_) | T::P(_) | T::Enum(..) | T::Rec(_) | T::Guid | T::Hresult | T::Ptr(_)) {
                        how[i] = Some(How::Result((**x).clone()));
                        result_taken = true;
                        break;
                    }
                }
            }
        }
        for i in 0..n {
            if how[i].is_some() {
                continue;
            }
            let p = &m.params[i];
            let opt = p.flags & 0x10 != 0;
            let is_out = p.flags & 2 != 0;
            how[i] = Some(match &p.ty {
                T::P(x) | T::Enum(_, x) => How::Scalar(*x),
                T::Hresult => How::Scalar(P::I32),
                T::Iface(id) => How::Obj(*id, opt),
                T::Text(w) if !is_out => How::Text(*w),
                T::Rec(_) | T::Guid => How::ByVal(p.ty.clone()),
                T::Ptr(x) if !is_out && p.count_param.is_none() && !p.sized && matches!(**x, T::Rec(_) | T::Guid) => How::In((**x).clone(), opt),
                _ => How::Raw,
            });
        }
        how.into_iter().map(|h| h.unwrap()).collect()
    }

    /// The `extern fn` type of a raw parameter.
    fn raw_type(h: &How) -> String {
        match h {
            How::Scalar(p) | How::Count(_, p) => p.field().to_string(),
            How::Text(false) => "ptr".into(),
            _ => "ptr".into(),
        }
    }
    fn c_type(h: &How) -> &'static str {
        match h {
            How::Scalar(p) | How::Count(_, p) => p.c(),
            _ => "void *",
        }
    }

    /// Write one wrapper. `call`: the raw function; `this`: Some((param name, interface type name)) for a method.
    #[allow(clippy::too_many_arguments)]
    fn wrapper(&mut self, o: &mut String, fname: &str, raw: &str, m: &Method, how: &[How], this: Option<&str>, struct_ret: bool) {
        let mut ps = vec![];
        if let Some(t) = this {
            ps.push(format!("this_: {t}"));
        }
        let mut result: Option<(usize, T)> = None;
        let mut generic = false;
        for (i, (p, h)) in m.params.iter().zip(how).enumerate() {
            let name = ident(&p.name);
            match h {
                How::Count(..) => {}
                How::Scalar(x) => ps.push(format!("{name}: {}", x.val())),
                How::In(t, opt) => {
                    let ty = self.vtype(t);
                    ps.push(format!("{name}: {ty}{}", if *opt { "?" } else { "" }));
                }
                How::ByVal(t) => {
                    let ty = self.vtype(t);
                    ps.push(format!("{name}: {ty}"));
                }
                How::Arr(t, _) => {
                    let ty = self.vtype(t);
                    ps.push(format!("{name}: [{ty}]"));
                }
                How::Obj(id, opt) => ps.push(format!("{name}: {}{}", self.tname(*id), if *opt { "?" } else { "" })),
                How::Text(_) => ps.push(format!("{name}: str")),
                How::Kind => {
                    ps.push(format!("{name}: com.Kind[T]"));
                    generic = true;
                }
                How::Result(t) => result = Some((i, t.clone())),
                How::Raw => ps.push(format!("{name}: ptr")),
            }
        }
        let hres = m.ret == T::Hresult;
        let res_ty: Option<String> = if let Some((_, t)) = &result {
            Some(if generic { "T".into() } else { self.vtype(t) })
        } else if struct_ret {
            Some(self.vtype(&m.ret))
        } else {
            match &m.ret {
                T::Void | T::Hresult => None,
                t => Some(self.vtype(t)),
            }
        };
        let ret = match (hres, &res_ty) {
            (true, Some(t)) => format!(" -> {t}!"),
            (true, None) => " -> !".into(),
            (false, Some(t)) => format!(" -> {t}"),
            (false, None) => String::new(),
        };
        let gen = if generic { "[T]" } else { "" };
        let _ = writeln!(o, "fn {fname}{gen}({}){ret} {{", ps.join(", "));
        let needs_mem = how.iter().any(|h| !matches!(h, How::Scalar(_) | How::Count(..) | How::Obj(..) | How::Raw)) || struct_ret;
        if needs_mem {
            let _ = writeln!(o, "\tlet m_ = com.mark()");
        }
        let mut args = vec![];
        if this.is_some() {
            args.push("this_.raw".to_string());
        }
        for (i, (p, h)) in m.params.iter().zip(how).enumerate() {
            let name = ident(&p.name);
            let a = format!("a{i}_");
            match h {
                How::Scalar(_) | How::Raw => args.push(name),
                How::Count(arr, cp) => {
                    let an = ident(&m.params[*arr].name);
                    args.push(cp.count(&an));
                }
                How::In(t, opt) => {
                    let (s, _) = self.size_align(t);
                    if *opt {
                        let _ = writeln!(o, "\tvar {a} = com.null()\n\tif let v_ = {name} {{\n\t\t{a} = com.scratch({s})");
                        let t = t.clone();
                        self.put(o, "\t\t", &t, &a, "0", "v_", false);
                        let _ = writeln!(o, "\t}}");
                    } else {
                        let _ = writeln!(o, "\tlet {a} = com.scratch({s})");
                        let t = t.clone();
                        self.put(o, "\t", &t, &a, "0", &name, false);
                    }
                    args.push(a);
                }
                How::ByVal(t) => {
                    let (s, _) = self.size_align(t);
                    let _ = writeln!(o, "\tlet {a} = com.scratch({s})");
                    let t = t.clone();
                    self.put(o, "\t", &t, &a, "0", &name, false);
                    args.push(a);
                }
                How::Arr(t, fixed) => {
                    let (s, _) = self.size_align(t);
                    let n = match fixed {
                        Some(k) => format!("{k}"),
                        None => format!("long(len({name}))"),
                    };
                    let _ = writeln!(o, "\tlet {a} = com.scratch({n} * {s} + 8)");
                    let _ = writeln!(o, "\tfor i_ in 0..{} {{", match fixed {
                        Some(k) => format!("min(len({name}), {k})"),
                        None => format!("len({name})"),
                    });
                    let item = format!("{name}[i_]");
                    let t = t.clone();
                    if let T::Iface(_) = t {
                        let _ = writeln!(o, "\t\tcom.put_ptr({a}, long(i_) * 8, {item}.raw)");
                    } else {
                        self.put(o, "\t\t", &t, &a, &format!("long(i_) * {s}"), &item, false);
                    }
                    let _ = writeln!(o, "\t}}");
                    args.push(a);
                }
                How::Obj(_, opt) => {
                    if *opt {
                        let _ = writeln!(o, "\tvar {a} = com.null()\n\tif let v_ = {name} {{\n\t\t{a} = v_.raw\n\t}}");
                        args.push(a);
                    } else {
                        args.push(format!("{name}.raw"));
                    }
                }
                How::Text(w) => {
                    args.push(format!("com.{}({name})", if *w { "wide" } else { "cstr" }));
                }
                How::Kind => {
                    let _ = writeln!(o, "\tlet {a} = com.scratch(16)\n\tcom.put_guid({a}, 0, {name}.iid)");
                    args.push(a);
                }
                How::Result(t) => {
                    let (s, _) = self.size_align(t);
                    let _ = writeln!(o, "\tlet {a} = com.scratch({})", s.max(8));
                    args.push(a);
                }
            }
        }
        if struct_ret {
            let (s, _) = self.size_align(&m.ret);
            let _ = writeln!(o, "\tlet r_ = com.scratch({s})");
            args.push("r_".into());
        }
        let call = format!("{raw}({})", args.join(", "));
        let has_c_ret = !matches!(m.ret, T::Void) && !struct_ret;
        if has_c_ret {
            let _ = writeln!(o, "\tlet h_ = {call}");
        } else {
            let _ = writeln!(o, "\t{call}");
        }
        // the value to give back
        let give = if let Some((i, t)) = &result {
            let a = format!("a{i}_");
            Some(match t {
                T::Ptr(_) if generic => format!("{}.wrap(com.adopt(com.get_ptr({a}, 0)))", ident(&m.params[how.iter().position(|h| matches!(h, How::Kind)).unwrap_or(0)].name)),
                T::Ptr(_) => format!("com.get_ptr({a}, 0)"),
                T::Iface(id) => format!("{} {{ raw: com.adopt(com.get_ptr({a}, 0)) }}", self.tname(*id)),
                t => {
                    let t = t.clone();
                    self.get(&t, &a, "0", None)
                }
            })
        } else if struct_ret {
            let t = m.ret.clone();
            Some(self.get(&t, "r_", "0", None))
        } else if has_c_ret && !hres {
            Some(match &m.ret {
                T::Iface(id) => format!("{} {{ raw: h_ }}", self.tname(*id)),
                T::Text(w) => format!("com.{}(h_)", if *w { "text16" } else { "text" }),
                _ => "h_".into(),
            })
        } else {
            None
        };
        if hres {
            if needs_mem {
                let _ = writeln!(o, "\tif h_ < 0 {{\n\t\tcom.reset(m_)\n\t\tfail(_error(h_, \"{fname}\"))\n\t}}");
            } else {
                let _ = writeln!(o, "\tif h_ < 0 {{\n\t\tfail(_error(h_, \"{fname}\"))\n\t}}");
            }
        }
        match give {
            Some(g) => {
                if needs_mem {
                    let _ = writeln!(o, "\tlet v_ = {g}\n\tcom.reset(m_)\n\treturn v_");
                } else {
                    let _ = writeln!(o, "\treturn {g}");
                }
            }
            None => {
                if needs_mem {
                    let _ = writeln!(o, "\tcom.reset(m_)");
                }
                if hres {
                    let _ = writeln!(o, "\treturn");
                }
            }
        }
        let _ = writeln!(o, "}}");
    }

    /// The `extern fn` line and the C function for one method (`slot` in the vtable) or DLL function.
    fn raw(&mut self, out: &mut Out, rawname: &str, csym: &str, m: &Method, how: &[How], slot: Option<usize>, dll: Option<(&str, &str)>, struct_ret: bool) {
        let mut fp = vec![];
        let mut cp = vec![];
        let mut cargs = vec![];
        let mut ftys = vec![];
        if slot.is_some() {
            fp.push("this_: ptr".to_string());
            cp.push("void *this_".to_string());
            cargs.push("this_".to_string());
            ftys.push("void *".to_string());
        }
        if struct_ret && slot.is_some() {
            ftys.push("void *".into());
            cargs.push("r_".into());
        }
        for (i, h) in how.iter().enumerate() {
            let t = Self::raw_type(h);
            fp.push(format!("a{i}: {t}"));
            let ct = Self::c_type(h);
            cp.push(format!("{ct} a{i}"));
            match h {
                How::ByVal(t) => {
                    let (s, _) = self.size_align(t);
                    let bt = format!("fdgb_v{s}");
                    if !out.c.contains(&format!("}} {bt};")) {
                        let _ = writeln!(out.c, "typedef struct {{ uint8_t b[{s}]; }} {bt};");
                    }
                    ftys.push(bt.clone());
                    cargs.push(format!("*({bt} *)a{i}"));
                }
                How::Scalar(P::F32) => {
                    ftys.push("float".into());
                    cargs.push(format!("a{i}"));
                }
                _ => {
                    ftys.push(ct.to_string());
                    cargs.push(format!("a{i}"));
                }
            }
        }
        if struct_ret {
            fp.push("r_: ptr".into());
            cp.push("void *r_".into());
        }
        let rty = match &m.ret {
            T::Void => None,
            _ if struct_ret => None,
            T::Hresult => Some(P::I32),
            T::P(p) | T::Enum(_, p) => Some(*p),
            _ => None,
        };
        let ptr_ret = !struct_ret && matches!(m.ret, T::Ptr(_) | T::Iface(_) | T::Text(_) | T::FnPtr);
        let fret = match (&rty, ptr_ret) {
            (Some(p), _) => format!(" -> {}", p.field()),
            (None, true) => " -> ptr".into(),
            _ => String::new(),
        };
        let _ = writeln!(out.fdg, "extern fn {rawname}({}){fret} = \"{csym}\"", fp.join(", "));
        let cret = match (&rty, ptr_ret) {
            (Some(p), _) => p.c().to_string(),
            (None, true) => "void *".into(),
            _ => "void".into(),
        };
        // the type of the function the call goes to
        let fret_c = if struct_ret && slot.is_some() {
            "void *".to_string()
        } else if struct_ret {
            let (s, _) = self.size_align(&m.ret);
            let bt = format!("fdgb_v{s}");
            if !out.c.contains(&format!("}} {bt};")) {
                let _ = writeln!(out.c, "typedef struct {{ uint8_t b[{s}]; }} {bt};");
            }
            bt
        } else {
            cret.clone()
        };
        let ftype = format!("{fret_c} (FDGB_CALL *)({})", if ftys.is_empty() { "void".into() } else { ftys.join(", ") });
        let mut pre = String::new();
        let target = match (slot, dll) {
            (Some(k), _) => format!("((void **)*(void **)this_)[{k}]"),
            (None, Some((d, n))) => {
                let _ = writeln!(out.c, "static void *{csym}_p;");
                pre = format!("if (!{csym}_p) {csym}_p = fdgb_sym(\"{d}\", \"{n}\");\n\t");
                format!("{csym}_p")
            }
            _ => unreachable!(),
        };
        let body = if struct_ret && slot.is_none() {
            format!("*({fret_c} *)r_ = (({ftype}){target})({});", cargs.join(", "))
        } else if cret == "void" {
            format!("(({ftype}){target})({});", cargs.join(", "))
        } else {
            format!("return (({ftype}){target})({});", cargs.join(", "))
        };
        let _ = writeln!(out.c, "{cret} {csym}({}) {{\n\t{pre}{body}\n}}", if cp.is_empty() { "void".into() } else { cp.join(", ") });
    }

    fn write(&mut self, src_note: &str, licence: &str) -> Out {
        let mut out = Out::default();
        let md = self.module.clone();
        let _ = writeln!(out.fdg, "// Generated by `fledge bind` from {src_note}. Do not edit: run fledge bind again.");
        out.fdg.push_str(licence);
        let _ = writeln!(out.fdg, "use com\nlink \"{md}.c\"\n");
        let _ = writeln!(out.c, "// Generated by `fledge bind` from {src_note}. Do not edit: run fledge bind again.");
        out.c.push_str(licence);
        out.c.push_str(C_PRELUDE);
        // the HRESULTs of the namespaces used
        let mut nss: Vec<String> = self.namespaces.iter().cloned().collect();
        nss.sort();
        let consts: Vec<(String, (usize, u32))> = self.consts.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for (name, (fi, k)) in consts {
            let f = &self.md.files[fi];
            let t = self.ty(fi, &winmd::field_sig(f.blob(winmd::FIELD, k, 2)));
            if t != T::Hresult {
                continue;
            }
            let td = (1..=f.rows(winmd::TYPEDEF)).rev().find(|&d| f.col(winmd::TYPEDEF, d, 4) <= k).unwrap_or(1);
            let ns = f.str(winmd::TYPEDEF, td, 2).to_string();
            let common = ["E_INVALIDARG", "E_OUTOFMEMORY", "E_NOINTERFACE", "E_POINTER", "E_FAIL", "E_NOTIMPL", "E_UNEXPECTED", "E_ACCESSDENIED", "E_HANDLE", "E_ABORT"];
            if !nss.contains(&ns) && !common.contains(&name.as_str()) {
                continue;
            }
            if let Some((_, v)) = self.constant.get(&(fi, k)) {
                if v.len() == 4 {
                    self.hresults.entry(name).or_insert(i32::from_le_bytes(v[..4].try_into().unwrap()));
                }
            }
        }
        let _ = writeln!(out.c, "static const struct {{ int32_t hr; const char *name; }} fdgb_hrs[] = {{");
        let mut hrs: Vec<(&String, &i32)> = self.hresults.iter().collect();
        hrs.sort_by_key(|x| (*x.1 as u32, x.0.clone()));
        let mut seen = HashSet::new();
        for (n, v) in hrs {
            if seen.insert(*v) {
                let _ = writeln!(out.c, "\t{{ (int32_t)0x{:08X}u, \"{n}\" }},", *v as u32);
            }
        }
        let _ = writeln!(out.c, "\t{{ 0, 0 }}\n}};");
        let _ = writeln!(out.c, "const char *{md}_hr_name(int32_t hr) {{\n\tfor (int i = 0; fdgb_hrs[i].name; i++)\n\t\tif (fdgb_hrs[i].hr == hr) return fdgb_hrs[i].name;\n\treturn \"\";\n}}");
        let _ = writeln!(out.fdg, "extern fn _hr_name(hr: int) -> str = \"{md}_hr_name\"");
        let _ = writeln!(out.fdg, "fn _error(hr: int, what: str) -> str {{\n\treturn com.error(hr, what, _hr_name(hr))\n}}\n");

        // constants
        let mut cs = self.want_consts.clone();
        cs.sort();
        cs.dedup();
        let mut written: HashSet<String> = HashSet::new();
        for name in &cs {
            let (fi, k) = self.consts[name];
            let line = self.const_line(fi, k, name);
            if let Some(l) = line {
                written.insert(name.clone());
                let _ = writeln!(out.fdg, "{l}");
            }
        }
        if !cs.is_empty() {
            out.fdg.push('\n');
        }
        // enums: their members as constants
        let enums = self.want_enums.clone();
        for (name, id) in enums {
            let f = &self.md.files[id.0];
            let _ = writeln!(out.fdg, "// enum {name}");
            for k in f.list(winmd::TYPEDEF, id.1, 4, winmd::FIELD) {
                if f.col(winmd::FIELD, k, 0) & 0x40 == 0 {
                    continue;
                }
                let n = f.str(winmd::FIELD, k, 1).to_string();
                if written.contains(&n) {
                    continue;
                }
                if let Some(l) = self.const_line(id.0, k, &n) {
                    written.insert(n);
                    let _ = writeln!(out.fdg, "{l}");
                }
            }
        }
        out.fdg.push('\n');
        // structs
        let mut arr_items: BTreeMap<String, T> = BTreeMap::new();
        let mut fills: Vec<Id> = vec![];
        let recs = self.want_recs.clone();
        for id in &recs {
            self.write_rec(&mut out.fdg, *id, &mut arr_items, &mut fills);
        }
        for id in fills {
            let n = self.tname(id);
            let _ = writeln!(out.fdg, "fn _fill_{n}(n: int) -> [{n}] {{\n\tvar a: [{n}] = []\n\tfor i in 0..n {{\n\t\tpush(a, new_{n}())\n\t}}\n\treturn a\n}}\n");
        }
        for (it, t) in arr_items {
            let (s, _) = self.size_align(&t);
            let g = self.get(&t, "p", "long(i) * {S}", None).replace("{S}", &s.to_string());
            let fty = sanitize(&it);
            let _ = writeln!(out.fdg, "fn _read_arr_{fty}(p: ptr, n: long) -> [{it}] {{\n\tvar a: [{it}] = []\n\tif com.is_null(p) {{\n\t\treturn a\n\t}}\n\tfor i in 0..n {{\n\t\tpush(a, {g})\n\t}}\n\treturn a\n}}\nfn _empty_{fty}() -> [{it}] {{\n\tlet a: [{it}] = []\n\treturn a\n}}\n");
        }
        // interfaces
        let ifs = self.want_ifaces.clone();
        for id in &ifs {
            self.write_iface(&mut out, *id);
        }
        // functions
        let fs = self.want_funcs.clone();
        for name in fs {
            let (fi, m) = self.funcs[&name];
            let f = &self.md.files[fi];
            let mut dll = String::new();
            let mut import = name.clone();
            for r in 1..=f.rows(winmd::IMPLMAP) {
                let (t, row) = winmd::decode(f.col(winmd::IMPLMAP, r, 1), 1, &[winmd::FIELD, winmd::METHODDEF]);
                if t == winmd::METHODDEF && row == m {
                    import = f.str(winmd::IMPLMAP, r, 2).to_string();
                    dll = f.str(winmd::MODULEREF, f.col(winmd::IMPLMAP, r, 3), 0).to_string();
                }
            }
            if !dll.contains('.') {
                dll.push_str(".dll");
            }
            let (ret, params) = self.params_of(fi, m);
            let meth = Method { name: name.clone(), ret, params };
            let sret = matches!(meth.ret, T::Rec(_));
            let how = self.classify(&meth, sret);
            let raw = format!("_{name}");
            let csym = format!("{md}_{name}");
            self.raw(&mut out, &raw, &csym, &meth, &how, None, Some((&dll, &import)), sret);
            let mut w = String::new();
            self.wrapper(&mut w, &name, &raw, &meth, &how, None, sret);
            out.fdg.push_str(&w);
            out.fdg.push('\n');
        }
        out
    }

    fn const_line(&mut self, fi: usize, k: u32, name: &str) -> Option<String> {
        let f = &self.md.files[fi];
        let t = self.ty(fi, &winmd::field_sig(f.blob(winmd::FIELD, k, 2)));
        if t == T::Guid {
            for (n, blob, sig) in self.md.attrs(fi, winmd::FIELD, k) {
                if n == "GuidAttribute" {
                    let g = guid_bytes(&winmd::attr_args(&blob, &sig).0)?;
                    return Some(format!("fn {name}() -> com.GUID {{\n\treturn com.guid(\"{}\")\n}}", guid_text(&g)));
                }
            }
            return None;
        }
        let (et, v) = self.constant.get(&(fi, k))?.clone();
        let num = |n: usize| -> u64 {
            let mut x = 0u64;
            for (i, b) in v.iter().take(n).enumerate() {
                x |= (*b as u64) << (8 * i);
            }
            x
        };
        let lit = match et {
            0x02 | 0x05 => format!("{}", num(1)),
            0x04 => format!("{}", num(1) as i8),
            0x06 => format!("{}", num(2) as i16),
            0x03 | 0x07 => format!("{}", num(2)),
            0x08 => format!("{}", num(4) as i32),
            0x09 => format!("{}", num(4) as u32),
            0x0a => format!("{}", num(8) as i64),
            0x0b => {
                let x = num(8);
                if x > i64::MAX as u64 { format!("{}", x as i64) } else { format!("{x}") }
            }
            0x0c => {
                let x = f32::from_bits(num(4) as u32);
                if !x.is_finite() {
                    return None;
                }
                format!("{x:?}")
            }
            0x0d => {
                let x = f64::from_bits(num(8));
                if !x.is_finite() {
                    return None;
                }
                format!("{x:?}")
            }
            0x0e => {
                let u: Vec<u16> = v.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                let s = String::from_utf16_lossy(&u);
                if s.contains(['"', '\\', '{', '}']) {
                    return None;
                }
                format!("\"{s}\"")
            }
            _ => return None,
        };
        // a u32 enum value with the top bit as int: Fledge keeps it as the long it is
        let lit = match &t {
            T::P(P::U32) | T::Enum(_, P::U32) if et == 0x08 => format!("{}", num(4) as u32),
            _ => lit,
        };
        Some(format!("const {name} = {lit}"))
    }

    fn write_rec(&mut self, o: &mut String, id: Id, arr_items: &mut BTreeMap<String, T>, fills: &mut Vec<Id>) {
        self.rec(id);
        let r_name = self.recs[&id].name.clone();
        let union = self.recs[&id].union;
        let size = self.recs[&id].size;
        let fields: Vec<(String, T, usize, Option<String>)> = self.recs[&id].fields.clone();
        let counted: HashSet<String> = fields.iter().filter_map(|f| f.3.clone()).collect();
        // field types
        let mut ftys = vec![];
        for (n, t, _, cnt) in &fields {
            let has = cnt.as_ref().is_some_and(|c| fields.iter().any(|f| &f.0 == c));
            let ft = self.ftype(t, has);
            if let T::Ptr(x) = t {
                if has {
                    let it = self.ftype(x, false);
                    arr_items.insert(it, (**x).clone());
                }
            }
            if let T::Arr(x, _) = t {
                if !matches!(**x, T::P(P::U16)) {
                    let it = self.ftype(x, false);
                    arr_items.insert(it, (**x).clone());
                    if let T::Rec(rid) = **x {
                        if !fills.contains(&rid) {
                            fills.push(rid);
                        }
                    }
                }
            }
            ftys.push((ident(n), ft, has));
        }
        let _ = writeln!(o, "// {} bytes", size);
        if union {
            let _ = writeln!(o, "enum {r_name} {{");
            for (n, ft, _) in &ftys {
                let _ = writeln!(o, "\t{}({ft})", vname(&r_name, n));
            }
            let _ = writeln!(o, "}}");
            let (n0, t0, _, _) = fields[0].clone();
            let z = self.zero(&t0, false);
            let _ = writeln!(o, "fn new_{r_name}() -> {r_name} {{\n\treturn {}({z})\n}}", vname(&r_name, &ident(&n0)));
            let _ = writeln!(o, "fn write_{r_name}(p: ptr, v: {r_name}) {{\n\tmatch v {{");
            for (n, t, _, _) in &fields {
                let mut body = String::new();
                self.put(&mut body, "\t\t\t", t, "p", "0", "x_", false);
                let _ = writeln!(o, "\t\t{}(x_) => {{\n{body}\t\t}}", vname(&r_name, &ident(n)));
            }
            let _ = writeln!(o, "\t}}\n}}");
            let g = self.get(&t0, "p", "0", None);
            let _ = writeln!(o, "// reads the first member; other members are new_{r_name}() of their own\nfn read_{r_name}(p: ptr) -> {r_name} {{\n\treturn {}({g})\n}}\n", vname(&r_name, &ident(&n0)));
            return;
        }
        let _ = writeln!(o, "struct {r_name} {{");
        for (n, ft, _) in &ftys {
            let _ = writeln!(o, "\t{n}: {ft}");
        }
        let _ = writeln!(o, "}}");
        let mut zs = vec![];
        for ((n, _, _), (_, t, _, _)) in ftys.iter().zip(&fields) {
            let has = ftys.iter().find(|f| &f.0 == n).is_some_and(|f| f.2);
            let z = self.zero(t, has);
            zs.push(format!("{n}: {z}"));
        }
        let _ = writeln!(o, "fn new_{r_name}() -> {r_name} {{\n\treturn {r_name} {{ {} }}\n}}", zs.join(", "));
        let _ = writeln!(o, "fn write_{r_name}(p: ptr, v: {r_name}) {{");
        for ((n, _, has), (orig, t, off, cnt)) in ftys.iter().zip(&fields) {
            if counted.contains(orig) {
                // set from the array it counts, unless that array is empty
                let arr = fields.iter().find(|f| f.3.as_deref() == Some(orig.as_str())).map(|f| ident(&f.0)).unwrap();
                let p = match t {
                    T::P(p) | T::Enum(_, p) => *p,
                    _ => P::U32,
                };
                let conv = p.count(&format!("v.{arr}"));
                let _ = writeln!(o, "\tif len(v.{arr}) > 0 {{\n\t\tcom.put_{}(p, {off}, {conv})\n\t}} else {{", p.acc());
                let mut b = String::new();
                self.put(&mut b, "\t\t", t, "p", &off.to_string(), &format!("v.{n}"), false);
                let _ = write!(o, "{b}\t}}\n");
                continue;
            }
            let _ = cnt;
            let mut b = String::new();
            self.put(&mut b, "\t", t, "p", &off.to_string(), &format!("v.{n}"), *has);
            o.push_str(&b);
        }
        let _ = writeln!(o, "}}");
        let mut gs = vec![];
        for ((n, _, has), (_, t, off, cnt)) in ftys.iter().zip(&fields) {
            let cnt_expr = if *has {
                let c = cnt.as_ref().unwrap();
                let (_, ct, coff, _) = fields.iter().find(|f| &f.0 == c).unwrap().clone();
                Some(self.get(&ct, "p", &coff.to_string(), None))
            } else {
                None
            };
            let g = self.get(t, "p", &off.to_string(), cnt_expr.as_deref().map(|e| format!("long({e})")).as_deref());
            gs.push(format!("{n}: {g}"));
        }
        let _ = writeln!(o, "fn read_{r_name}(p: ptr) -> {r_name} {{\n\treturn {r_name} {{ {} }}\n}}\n", gs.join(", "));
    }

    fn write_iface(&mut self, out: &mut Out, id: Id) {
        self.iface(id);
        let md = self.module.clone();
        let name = self.ifaces[&id].name.clone();
        let chain = self.chain(id);
        let iid = self.ifaces[&id].iid;
        let _ = writeln!(out.fdg, "// COM interface {name}{}", chain.iter().rev().skip(1).map(|b| format!(" : {}", self.ifaces[b].name)).collect::<String>());
        let _ = writeln!(out.fdg, "struct {name} {{\n\traw: ptr\n}}");
        if let Some(g) = iid {
            let _ = writeln!(out.fdg, "fn {name}_iid() -> com.GUID {{\n\treturn com.guid(\"{}\")\n}}", guid_text(&g));
            let _ = writeln!(out.fdg, "// for QueryInterface and methods that take an iid: the kind of object to make\nfn {name}_kind() -> com.Kind[{name}] {{\n\treturn com.Kind {{ iid: {name}_iid(), wrap: p => {name} {{ raw: p }} }}\n}}");
        }
        let _ = writeln!(out.fdg, "fn _opt_{name}(p: ptr) -> {name}? {{\n\tif com.is_null(p) {{\n\t\treturn none\n\t}}\n\treturn {name} {{ raw: p }}\n}}");
        for b in chain.iter().take(chain.len() - 1) {
            let bn = self.ifaces[b].name.clone();
            let _ = writeln!(out.fdg, "fn {name}_as_{bn}(x: {name}) -> {bn} {{\n\treturn {bn} {{ raw: x.raw }}\n}}");
        }
        // IUnknown: through the module com, which counts references
        let _ = writeln!(out.fdg, "fn {name}_AddRef(this_: {name}) -> long {{\n\treturn com.add_ref(this_.raw)\n}}");
        let _ = writeln!(out.fdg, "fn {name}_Release(this_: {name}) -> long {{\n\treturn com.release(this_.raw)\n}}");
        let _ = writeln!(out.fdg, "fn {name}_QueryInterface[T](this_: {name}, kind: com.Kind[T]) -> T! {{\n\treturn com.query(this_.raw, kind)\n}}");
        if self.full_ifaces.contains(&id) {
            let mut slot = 0;
            let names = self.method_names(&chain);
            for (c, names) in chain.iter().zip(&names) {
                let cname = self.ifaces[c].name.clone();
                let nm = self.ifaces[c].methods.len();
                if cname == "IUnknown" {
                    slot += nm;
                    continue;
                }
                for k in 0..nm {
                    let m = &self.ifaces[c].methods[k];
                    let m = Method { name: m.name.clone(), ret: m.ret.clone(), params: m.params.iter().map(|p| Param { name: p.name.clone(), ty: p.ty.clone(), flags: p.flags, count_param: p.count_param, count_const: p.count_const, com_out: p.com_out, sized: p.sized }).collect() };
                    let sret = matches!(m.ret, T::Rec(_));
                    let how = self.classify(&m, sret);
                    let raw = format!("_{cname}_{}", names[k]);
                    let csym = format!("{md}_{cname}_{}", names[k]);
                    // the raw function of a method is written once, with the interface that declares it
                    let key = format!("extern fn {raw}(");
                    if !out.fdg.contains(&key) {
                        self.raw(out, &raw, &csym, &m, &how, Some(slot + k), None, sret);
                    }
                    let mut w = String::new();
                    self.wrapper(&mut w, &format!("{name}_{}", names[k]), &raw, &m, &how, Some(&name), sret);
                    out.fdg.push_str(&w);
                }
                slot += nm;
            }
        }
        if self.impls.contains(&id) {
            self.write_impl(out, id);
        }
        out.fdg.push('\n');
    }

    /// An implementation of interface `id` in Fledge: a struct of functions, and a C object whose vtable calls them.
    fn write_impl(&mut self, out: &mut Out, id: Id) {
        let md = self.module.clone();
        let name = self.ifaces[&id].name.clone();
        let chain = self.chain(id);
        let mut fields = vec![];
        let mut tramps = String::new();
        let mut slots = vec!["(void *)fdgb_qi".to_string(), "(void *)fdgb_addref".into(), "(void *)fdgb_release".into()];
        let mut k = 0;
        let names = self.method_names(&chain);
        for (c, names) in chain.iter().zip(&names) {
            if self.ifaces[c].name == "IUnknown" {
                continue;
            }
            let methods: Vec<(String, T, Vec<T>)> = self.ifaces[c].methods.iter().zip(names).map(|(m, n)| (n.clone(), m.ret.clone(), m.params.iter().map(|p| p.ty.clone()).collect())).collect();
            for (mname, mret, mparams) in &methods {
                let cb = |t: &T| -> (&'static str, &'static str) {
                    match t {
                        T::P(p) | T::Enum(_, p) => match p {
                            P::U32 | P::I64 => ("long", "int64_t"),
                            P::U64 => ("u64", "uint64_t"),
                            P::F32 => ("f32", "float"),
                            P::F64 => ("f64", "double"),
                            _ => ("int", "int32_t"),
                        },
                        T::Hresult => ("int", "int32_t"),
                        _ => ("ptr", "void *"),
                    }
                };
                let mut fps = vec!["ptr".to_string()];
                let mut cps = vec!["void *self".to_string()];
                let mut call_tys = vec!["void *".to_string(), "void *".to_string()];
                let mut call_args = vec!["f".to_string(), "self".to_string()];
                for (i, pty) in mparams.iter().enumerate() {
                    let (ft, ct) = cb(pty);
                    fps.push(ft.into());
                    let real = match pty {
                        T::P(x) | T::Enum(_, x) => x.c().to_string(),
                        T::Hresult => "int32_t".into(),
                        T::Rec(_) | T::Guid => {
                            let (s, _) = self.size_align(pty);
                            let bt = format!("fdgb_v{s}");
                            if !out.c.contains(&format!("}} {bt};")) {
                                let _ = writeln!(out.c, "typedef struct {{ uint8_t b[{s}]; }} {bt};");
                            }
                            bt
                        }
                        _ => "void *".into(),
                    };
                    cps.push(format!("{real} a{i}"));
                    call_tys.push(ct.into());
                    call_args.push(if matches!(pty, T::Rec(_) | T::Guid) { format!("(void *)&a{i}") } else { format!("({ct})a{i}") });
                }
                let (rf, rc) = match mret {
                    T::Void => ("", "void"),
                    t => cb(t),
                };
                let rreal = match mret {
                    T::Void => "void".to_string(),
                    T::P(x) | T::Enum(_, x) => x.c().to_string(),
                    T::Hresult => "int32_t".into(),
                    _ => "void *".into(),
                };
                let fty = if rf.is_empty() { format!("fn({})", fps.join(", ")) } else { format!("fn({}) -> {rf}", fps.join(", ")) };
                fields.push((mname.clone(), fty));
                let tn = format!("fdgb_{md}_{name}_{mname}");
                let call = format!("(({rc} (*)({}))*(void **)f)({})", call_tys.join(", "), call_args.join(", "));
                let body = if rreal == "void" { format!("{call};") } else { format!("return ({rreal}){call};") };
                let _ = writeln!(tramps, "static {rreal} FDGB_CALL {tn}({}) {{\n\tvoid *f = ((fdgb_obj *)self)->fns[{k}];\n\t{body}\n}}", cps.join(", "));
                slots.push(format!("(void *){tn}"));
                k += 1;
            }
        }
        let iids: Vec<String> = chain.iter().filter_map(|c| self.ifaces[c].iid).map(|g| format!("{{{}}}", g.iter().map(|b| format!("0x{b:02x}")).collect::<Vec<_>>().join(","))).collect();
        out.c.push_str(&tramps);
        let _ = writeln!(out.c, "static void *fdgb_{md}_{name}_vtbl[] = {{ {} }};", slots.join(", "));
        let _ = writeln!(out.c, "static const uint8_t fdgb_{md}_{name}_iids[][16] = {{ {} }};", iids.join(", "));
        let fparams: Vec<String> = (0..k).map(|i| format!("void *f{i}")).collect();
        let fargs: Vec<String> = (0..k).map(|i| format!("f{i}")).collect();
        let _ = writeln!(out.c, "void *{md}_{name}_new({}) {{\n\tvoid *fns[] = {{ {} }};\n\treturn fdgb_obj_new(fdgb_{md}_{name}_vtbl, fdgb_{md}_{name}_iids, {}, fns, {k});\n}}", if k == 0 { "void".into() } else { fparams.join(", ") }, if k == 0 { "0".into() } else { fargs.join(", ") }, iids.len());
        let _ = writeln!(out.fdg, "// {name} written in Fledge: each function gets the object first, then the arguments as C gives them");
        let _ = writeln!(out.fdg, "struct {name}_impl {{");
        for (n, t) in &fields {
            let _ = writeln!(out.fdg, "\t{n}: {t}");
        }
        let _ = writeln!(out.fdg, "}}");
        let raw_ps: Vec<String> = fields.iter().enumerate().map(|(i, (_, t))| format!("f{i}: {t}")).collect();
        let _ = writeln!(out.fdg, "extern fn _{name}_new({}) -> ptr = \"{md}_{name}_new\"", raw_ps.join(", "));
        let args: Vec<String> = fields.iter().map(|(n, _)| format!("f.{n}")).collect();
        let _ = writeln!(out.fdg, "// a new object with one reference, which the caller releases\nfn {name}_new(f: {name}_impl) -> {name} {{\n\treturn {name} {{ raw: com.adopt(_{name}_new({})) }}\n}}", args.join(", "));
    }
}

/// The name of a union member as an enum variant: unique across the module.
fn vname(union: &str, field: &str) -> String {
    format!("{union}_{field}")
}

const C_PRELUDE: &str = r#"#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#if defined(_WIN32) && !defined(_WIN64)
#define FDGB_CALL __stdcall
#else
#define FDGB_CALL
#endif
#define FDGB_UNUSED __attribute__((unused))
#ifdef _WIN32
__declspec(dllimport) void *__stdcall LoadLibraryA(const char *);
__declspec(dllimport) void *__stdcall GetProcAddress(void *, const char *);
#endif
// a function of a DLL, loaded when it is first called
FDGB_UNUSED static void *fdgb_sym(const char *dll, const char *name) {
	void *f = 0;
#ifdef _WIN32
	void *m = LoadLibraryA(dll);
	if (m) f = GetProcAddress(m, name);
#endif
	if (!f) {
		fprintf(stderr, "{\"ok\":false,\"error\":{\"code\":\"FDG1032\",\"message\":\"C function %s of %s was not found\"}}\n", name, dll);
		exit(101);
	}
	return f;
}
// objects written in Fledge: vtable, references, the iids they answer to, the Fledge functions of the methods
typedef struct fdgb_obj { void **vtbl; int64_t refs; const uint8_t (*iids)[16]; int niids, nfns; void *fns[]; } fdgb_obj;
FDGB_UNUSED static int32_t FDGB_CALL fdgb_qi(fdgb_obj *o, const uint8_t *iid, void **out) {
	for (int i = 0; i < o->niids; i++)
		if (memcmp(o->iids[i], iid, 16) == 0) {
			__atomic_add_fetch(&o->refs, 1, __ATOMIC_SEQ_CST);
			*out = o;
			return 0;
		}
	*out = 0;
	return (int32_t)0x80004002u; // E_NOINTERFACE
}
FDGB_UNUSED static uint32_t FDGB_CALL fdgb_addref(fdgb_obj *o) { return (uint32_t)__atomic_add_fetch(&o->refs, 1, __ATOMIC_SEQ_CST); }
FDGB_UNUSED static uint32_t FDGB_CALL fdgb_release(fdgb_obj *o) {
	int64_t n = __atomic_sub_fetch(&o->refs, 1, __ATOMIC_SEQ_CST);
	if (n == 0) free(o);
	return (uint32_t)n;
}
FDGB_UNUSED static void *fdgb_obj_new(void **vtbl, const uint8_t (*iids)[16], int niids, void **fns, int nfns) {
	fdgb_obj *o = calloc(1, sizeof(fdgb_obj) + sizeof(void *) * (nfns > 0 ? nfns : 1));
	o->vtbl = vtbl;
	o->refs = 1;
	o->iids = iids;
	o->niids = niids;
	o->nfns = nfns;
	for (int i = 0; i < nfns; i++) o->fns[i] = fns[i];
	return o;
}
"#;

/// SHA-256 of Windows.Win32.winmd in windows-bindgen 0.66.0 (tools/winmd.sh), and what the files made from it say.
const KNOWN_WINMD: &str = "97d24cf1a9dc3e50782bbf1dba0952bf6a025fa583d8b3ae6c5ef713b463c869";
const KNOWN_LICENCE: &str = "// The metadata is from Microsoft's crate windows-bindgen 0.66.0 (github.com/microsoft/windows-rs), MIT OR Apache-2.0.
// Copyright (c) Microsoft Corporation. Licence text: license-mit in that crate, vendor/windows-bindgen in Fledge.
";

const USAGE: &str = "usage: fledge bind OUT.fdg --winmd FILE.winmd|FOLDER [--winmd ...] [--impl NAME]... NAME...
  NAME: a COM interface (with all its methods), struct, enum, function or constant of the metadata,
        or a prefix ending in * (all constants, functions and types that start with it).
  --impl NAME: also let Fledge implement the interface NAME (NAME_impl, NAME_new).
  Writes OUT.fdg and OUT.c next to it; `use OUT` in a program. See `fledge spec bind`.";

pub fn main(args: &[String]) -> Result<String, String> {
    if args.iter().any(|a| a == "--plugin") {
        return plugin::generate(args);
    }
    let mut winmds = vec![];
    let mut out = None;
    let mut roots = vec![];
    let mut impls = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--winmd" | "--impl" => {
                let v = args.get(i + 1).ok_or_else(|| format!("{a} needs a value\n{USAGE}"))?.clone();
                if a == "--winmd" { winmds.push(v) } else { impls.push(v) }
                i += 2;
                continue;
            }
            _ if a.ends_with(".fdg") && out.is_none() => out = Some(a.clone()),
            _ if a.starts_with('-') => return Err(format!("unknown option {a}\n{USAGE}")),
            _ => roots.push(a.clone()),
        }
        i += 1;
    }
    let out = out.ok_or_else(|| USAGE.to_string())?;
    if winmds.is_empty() {
        if let Ok(w) = std::env::var("FLEDGE_WINMD") {
            winmds.push(w);
        } else {
            return Err(format!("give the metadata with --winmd (or FLEDGE_WINMD)\n{USAGE}"));
        }
    }
    // a folder stands for all .winmd files in it
    let mut files = vec![];
    for w in &winmds {
        if std::path::Path::new(w).is_dir() {
            let mut v: Vec<String> = std::fs::read_dir(w).map_err(|e| format!("cannot read {w}: {e}"))?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "winmd")).map(|p| p.to_string_lossy().into_owned()).collect();
            v.sort_by_key(|p| !p.ends_with("Windows.Win32.winmd"));
            files.extend(v);
        } else {
            files.push(w.clone());
        }
    }
    let md = Meta::load(&files)?;
    let path = std::path::Path::new(&out);
    let module = path.file_stem().and_then(|s| s.to_str()).unwrap_or("win").to_string();
    if !module.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') || module.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(format!("`{module}` cannot be a module name: use letters, digits and _"));
    }
    let mut g = Gen::new(&md, &module);
    for r in &impls {
        g.root(r, true)?;
    }
    for r in &roots {
        g.root(r, false)?;
    }
    let note = files.iter().map(|w| std::path::Path::new(w).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()).collect::<Vec<_>>().join(", ");
    // only the file that tools/winmd.sh fetches has a source and licence known here
    let known = files.iter().all(|w| std::fs::read(w).is_ok_and(|d| crate::pkg::hex(&crate::pkg::sha256(&d)) == KNOWN_WINMD));
    let o = g.write(&note, if known { KNOWN_LICENCE } else { "" });
    // as `fledge fmt` writes it: no two empty lines in a row, one line break at the end
    let mut fdg = o.fdg.clone();
    while fdg.contains("\n\n\n") {
        fdg = fdg.replace("\n\n\n", "\n\n");
    }
    let fdg = crate::fmt::format(&format!("{}\n", fdg.trim_end()));
    let o = Out { fdg, c: o.c };
    let c_path = path.with_extension("c");
    std::fs::write(&out, &o.fdg).map_err(|e| format!("cannot write {out}: {e}"))?;
    std::fs::write(&c_path, &o.c).map_err(|e| format!("cannot write {}: {e}", c_path.display()))?;
    Ok(format!(
        "{{\"ok\":true,\"output\":[{},{}],\"interfaces\":{},\"structs\":{},\"enums\":{},\"functions\":{},\"lines\":{}}}",
        crate::diag::esc(&out),
        crate::diag::esc(&c_path.to_string_lossy()),
        g.want_ifaces.len(),
        g.want_recs.len(),
        g.want_enums.len(),
        g.want_funcs.len(),
        o.fdg.lines().count() + o.c.lines().count()
    ))
}
