//! A reader of Windows metadata (.winmd, ECMA-335): the tables and signatures that `fledge bind` needs to write
//! bindings for Win32 and COM, from Microsoft's Windows.Win32.winmd (tools/winmd.sh).
//! Only what Win32 metadata uses is decoded: no generics, no method bodies.
use std::collections::HashMap;

/// Table numbers of ECMA-335 II.22.
pub const TYPEREF: usize = 0x01;
pub const TYPEDEF: usize = 0x02;
pub const FIELD: usize = 0x04;
pub const METHODDEF: usize = 0x06;
pub const PARAM: usize = 0x08;
pub const INTERFACEIMPL: usize = 0x09;
pub const MEMBERREF: usize = 0x0A;
pub const CONSTANT: usize = 0x0B;
pub const CUSTOMATTRIBUTE: usize = 0x0C;
pub const CLASSLAYOUT: usize = 0x0F;
pub const MODULEREF: usize = 0x1A;
pub const IMPLMAP: usize = 0x1C;
pub const NESTEDCLASS: usize = 0x29;

/// Column kinds.
#[derive(Clone, Copy)]
enum C {
    U8,
    U16,
    U32,
    Str,
    Guid,
    Blob,
    /// index into one table
    T(usize),
    /// coded index: tag bits and the tables
    Coded(u32, &'static [usize]),
}

const NONE: usize = 0xFF;
const TYPEDEFORREF: C = C::Coded(2, &[TYPEDEF, TYPEREF, 0x1B]);
const HASCONSTANT: C = C::Coded(2, &[FIELD, PARAM, 0x17]);
const HASCA: C = C::Coded(5, &[METHODDEF, FIELD, TYPEREF, TYPEDEF, PARAM, INTERFACEIMPL, MEMBERREF, 0x00, 0x0E, 0x17, 0x14, 0x11, MODULEREF, 0x1B, 0x20, 0x23, 0x26, 0x27, 0x28, 0x2A, 0x2C, 0x2B]);
const CATYPE: C = C::Coded(3, &[NONE, NONE, METHODDEF, MEMBERREF, NONE]);
const HASFIELDMARSHAL: C = C::Coded(1, &[FIELD, PARAM]);
const HASDECLSECURITY: C = C::Coded(2, &[TYPEDEF, METHODDEF, 0x20]);
const MEMBERREFPARENT: C = C::Coded(3, &[TYPEDEF, TYPEREF, MODULEREF, METHODDEF, 0x1B]);
const HASSEMANTICS: C = C::Coded(1, &[0x14, 0x17]);
const METHODDEFORREF: C = C::Coded(1, &[METHODDEF, MEMBERREF]);
const MEMBERFORWARDED: C = C::Coded(1, &[FIELD, METHODDEF]);
const IMPLEMENTATION: C = C::Coded(2, &[0x26, 0x23, 0x27]);
const RESOLUTIONSCOPE: C = C::Coded(2, &[0x00, MODULEREF, 0x23, TYPEREF]);
const TYPEORMETHODDEF: C = C::Coded(1, &[TYPEDEF, METHODDEF]);

fn schema(t: usize) -> Vec<C> {
    use C::*;
    match t {
        0x00 => vec![U16, Str, Guid, Guid, Guid],
        0x01 => vec![RESOLUTIONSCOPE, Str, Str],
        0x02 => vec![U32, Str, Str, TYPEDEFORREF, T(FIELD), T(METHODDEF)],
        0x03 => vec![T(FIELD)],
        0x04 => vec![U16, Str, Blob],
        0x05 => vec![T(METHODDEF)],
        0x06 => vec![U32, U16, U16, Str, Blob, T(PARAM)],
        0x07 => vec![T(PARAM)],
        0x08 => vec![U16, U16, Str],
        0x09 => vec![T(TYPEDEF), TYPEDEFORREF],
        0x0A => vec![MEMBERREFPARENT, Str, Blob],
        0x0B => vec![U16, HASCONSTANT, Blob],
        0x0C => vec![HASCA, CATYPE, Blob],
        0x0D => vec![HASFIELDMARSHAL, Blob],
        0x0E => vec![U16, HASDECLSECURITY, Blob],
        0x0F => vec![U16, U32, T(TYPEDEF)],
        0x10 => vec![U32, T(FIELD)],
        0x11 => vec![Blob],
        0x12 => vec![T(TYPEDEF), T(0x14)],
        0x13 => vec![T(0x14)],
        0x14 => vec![U16, Str, TYPEDEFORREF],
        0x15 => vec![T(TYPEDEF), T(0x17)],
        0x16 => vec![T(0x17)],
        0x17 => vec![U16, Str, Blob],
        0x18 => vec![U16, T(METHODDEF), HASSEMANTICS],
        0x19 => vec![T(TYPEDEF), METHODDEFORREF, METHODDEFORREF],
        0x1A => vec![Str],
        0x1B => vec![Blob],
        0x1C => vec![U16, MEMBERFORWARDED, Str, T(MODULEREF)],
        0x1D => vec![U32, T(FIELD)],
        0x1E => vec![U32, U32],
        0x1F => vec![U32],
        0x20 => vec![U32, U16, U16, U16, U16, U32, Blob, Str, Str],
        0x21 => vec![U32],
        0x22 => vec![U32, U32, U32],
        0x23 => vec![U16, U16, U16, U16, U32, Blob, Str, Str, Blob],
        0x24 => vec![U32, T(0x23)],
        0x25 => vec![U32, U32, U32, T(0x23)],
        0x26 => vec![U32, Str, Blob],
        0x27 => vec![U32, U32, Str, Str, IMPLEMENTATION],
        0x28 => vec![U32, U32, Str, IMPLEMENTATION],
        0x29 => vec![T(TYPEDEF), T(TYPEDEF)],
        0x2A => vec![U16, U16, TYPEORMETHODDEF, Str],
        0x2B => vec![METHODDEFORREF, Blob],
        0x2C => vec![T(0x2A), TYPEDEFORREF],
        _ => vec![U8],
    }
}

struct Table {
    rows: u32,
    width: usize,
    off: usize,
    cols: Vec<(usize, usize)>, // offset in the row, size
}

/// One .winmd file.
pub struct File {
    data: Vec<u8>,
    strings: usize,
    blobs: usize,
    guids: usize,
    tables: Vec<Table>,
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

impl File {
    pub fn read(path: &str) -> Result<File, String> {
        let data = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
        File::parse(data).map_err(|e| format!("{path}: {e}"))
    }

    fn parse(data: Vec<u8>) -> Result<File, String> {
        let d = &data;
        let bad = || "not a .winmd file".to_string();
        if d.len() < 0x40 || &d[..2] != b"MZ" {
            return Err(bad());
        }
        let pe = u32_at(d, 0x3C) as usize;
        if d.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(bad());
        }
        let coff = pe + 4;
        let nsec = u16_at(d, coff + 2) as usize;
        let optsize = u16_at(d, coff + 16) as usize;
        let opt = coff + 20;
        let dirs = if u16_at(d, opt) == 0x20b { opt + 112 } else { opt + 96 };
        let cli_rva = u32_at(d, dirs + 14 * 8) as usize;
        let secs = opt + optsize;
        let rva = |r: usize| -> Option<usize> {
            (0..nsec).map(|i| secs + i * 40).find_map(|s| {
                let (va, size, raw) = (u32_at(d, s + 12) as usize, u32_at(d, s + 16) as usize, u32_at(d, s + 20) as usize);
                (r >= va && r < va + size.max(u32_at(d, s + 8) as usize)).then_some(r - va + raw)
            })
        };
        let cli = rva(cli_rva).ok_or_else(bad)?;
        let md = rva(u32_at(d, cli + 8) as usize).ok_or_else(bad)?;
        if u32_at(d, md) != 0x424A5342 {
            return Err(bad());
        }
        let vlen = u32_at(d, md + 12) as usize;
        let mut p = md + 16 + vlen;
        let nstreams = u16_at(d, p + 2) as usize;
        p += 4;
        let (mut tilde, mut strings, mut blobs, mut guids) = (0, 0, 0, 0);
        for _ in 0..nstreams {
            let off = md + u32_at(d, p) as usize;
            let mut q = p + 8;
            let start = q;
            while d[q] != 0 {
                q += 1;
            }
            let name = &d[start..q];
            p = start + ((q - start + 1) + 3) / 4 * 4;
            match name {
                b"#~" | b"#-" => tilde = off,
                b"#Strings" => strings = off,
                b"#Blob" => blobs = off,
                b"#GUID" => guids = off,
                _ => {}
            }
        }
        if tilde == 0 {
            return Err(bad());
        }
        let heaps = d[tilde + 6];
        let valid = u64::from_le_bytes(d[tilde + 8..tilde + 16].try_into().unwrap());
        let mut rows = [0u32; 64];
        let mut q = tilde + 24;
        for (t, r) in rows.iter_mut().enumerate() {
            if valid >> t & 1 == 1 {
                *r = u32_at(d, q);
                q += 4;
            }
        }
        let size = |c: &C| -> usize {
            match c {
                C::U8 => 1,
                C::U16 => 2,
                C::U32 => 4,
                C::Str => if heaps & 1 != 0 { 4 } else { 2 },
                C::Guid => if heaps & 2 != 0 { 4 } else { 2 },
                C::Blob => if heaps & 4 != 0 { 4 } else { 2 },
                C::T(t) => if rows[*t] < 0x10000 { 2 } else { 4 },
                C::Coded(bits, ts) => {
                    let max = ts.iter().map(|&t| if t == NONE { 0 } else { rows[t] }).max().unwrap_or(0);
                    if max < (1 << (16 - bits)) { 2 } else { 4 }
                }
            }
        };
        let mut tables = vec![];
        for (t, &r) in rows.iter().enumerate() {
            let mut cols = vec![];
            let mut w = 0;
            if r > 0 {
                for c in schema(t) {
                    let s = size(&c);
                    cols.push((w, s));
                    w += s;
                }
            }
            tables.push(Table { rows: r, width: w, off: q, cols });
            q += w * r as usize;
        }
        Ok(File { data, strings, blobs, guids, tables })
    }

    pub fn rows(&self, t: usize) -> u32 {
        self.tables[t].rows
    }
    /// Column `c` of row `r` (1-based) of table `t`, as a number.
    pub fn col(&self, t: usize, r: u32, c: usize) -> u32 {
        let tb = &self.tables[t];
        let (o, s) = tb.cols[c];
        let at = tb.off + (r as usize - 1) * tb.width + o;
        if s == 2 { u16_at(&self.data, at) as u32 } else if s == 4 { u32_at(&self.data, at) } else { self.data[at] as u32 }
    }
    pub fn str(&self, t: usize, r: u32, c: usize) -> &str {
        let at = self.strings + self.col(t, r, c) as usize;
        let end = self.data[at..].iter().position(|&b| b == 0).unwrap_or(0);
        std::str::from_utf8(&self.data[at..at + end]).unwrap_or("")
    }
    pub fn blob(&self, t: usize, r: u32, c: usize) -> &[u8] {
        let at = self.blobs + self.col(t, r, c) as usize;
        let (n, k) = uncompress(&self.data[at..]);
        &self.data[at + k..at + k + n as usize]
    }
    #[allow(dead_code)]
    pub fn guid(&self, t: usize, r: u32, c: usize) -> [u8; 16] {
        let i = self.col(t, r, c) as usize;
        let at = self.guids + (i.max(1) - 1) * 16;
        self.data[at..at + 16].try_into().unwrap()
    }
    /// The range of rows of a list column (FieldList, MethodList, ParamList): from this row's value to the next's.
    pub fn list(&self, t: usize, r: u32, c: usize, target: usize) -> std::ops::Range<u32> {
        let s = self.col(t, r, c);
        let e = if r < self.rows(t) { self.col(t, r + 1, c) } else { self.rows(target) + 1 };
        s..e.max(s)
    }
}

/// Decode a coded index into (table, row).
pub fn decode(c: u32, bits: u32, tables: &[usize]) -> (usize, u32) {
    let tag = (c & ((1 << bits) - 1)) as usize;
    (tables.get(tag).copied().unwrap_or(NONE), c >> bits)
}
pub fn typedeforref(c: u32) -> (usize, u32) {
    decode(c, 2, &[TYPEDEF, TYPEREF, 0x1B])
}

/// ECMA-335 II.23.2: a compressed unsigned number and its length.
pub fn uncompress(b: &[u8]) -> (u32, usize) {
    if b.is_empty() {
        (0, 0)
    } else if b[0] & 0x80 == 0 {
        (b[0] as u32, 1)
    } else if b[0] & 0xC0 == 0x80 {
        ((((b[0] & 0x3F) as u32) << 8) | b[1] as u32, 2)
    } else {
        ((((b[0] & 0x1F) as u32) << 24) | (b[1] as u32) << 16 | (b[2] as u32) << 8 | b[3] as u32, 4)
    }
}

/// A type in a signature.
#[derive(Clone, Debug, PartialEq)]
pub enum Sig {
    Void,
    Bool,
    Char,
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
    ISize,
    USize,
    String,
    Object,
    /// a TypeDef or TypeRef of this file: (table, row)
    Named(usize, u32),
    Ptr(Box<Sig>),
    /// fixed-size array: item type and length
    Array(Box<Sig>, u32),
    /// a `const` modifier was on this type
    Const(Box<Sig>),
}

pub struct Reader<'a> {
    pub b: &'a [u8],
    pub p: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader { b, p: 0 }
    }
    pub fn byte(&mut self) -> u8 {
        let v = self.b.get(self.p).copied().unwrap_or(0);
        self.p += 1;
        v
    }
    pub fn num(&mut self) -> u32 {
        let (v, k) = uncompress(&self.b[self.p.min(self.b.len())..]);
        self.p += k;
        v
    }
    pub fn fixed(&mut self, n: usize) -> u64 {
        let mut v = 0u64;
        for i in 0..n {
            v |= (self.byte() as u64) << (8 * i);
        }
        v
    }
    /// SerString of custom attributes: None for 0xFF.
    pub fn ser_str(&mut self) -> Option<String> {
        if self.b.get(self.p) == Some(&0xFF) {
            self.p += 1;
            return None;
        }
        let n = self.num() as usize;
        let s = String::from_utf8_lossy(&self.b[self.p..(self.p + n).min(self.b.len())]).into_owned();
        self.p += n;
        Some(s)
    }
    pub fn ty(&mut self) -> Sig {
        let mut konst = false;
        loop {
            let e = self.byte();
            let t = match e {
                0x01 => Sig::Void,
                0x02 => Sig::Bool,
                0x03 => Sig::Char,
                0x04 => Sig::I8,
                0x05 => Sig::U8,
                0x06 => Sig::I16,
                0x07 => Sig::U16,
                0x08 => Sig::I32,
                0x09 => Sig::U32,
                0x0a => Sig::I64,
                0x0b => Sig::U64,
                0x0c => Sig::F32,
                0x0d => Sig::F64,
                0x0e => Sig::String,
                0x18 => Sig::ISize,
                0x19 => Sig::USize,
                0x1c => Sig::Object,
                0x0f | 0x10 => Sig::Ptr(Box::new(self.ty())),
                0x11 | 0x12 => {
                    let (t, r) = typedeforref(self.num());
                    Sig::Named(t, r)
                }
                0x1d => Sig::Ptr(Box::new(self.ty())),
                0x14 => {
                    let item = self.ty();
                    let rank = self.num();
                    let nsizes = self.num();
                    let mut n = 1;
                    for _ in 0..nsizes {
                        n *= self.num();
                    }
                    let nlo = self.num();
                    for _ in 0..nlo {
                        self.num();
                    }
                    let _ = rank;
                    Sig::Array(Box::new(item), n)
                }
                0x1f | 0x20 => {
                    // a modifier: IsConst marks const data
                    let _ = typedeforref(self.num());
                    konst = true;
                    continue;
                }
                0x45 => continue,
                _ => Sig::Object,
            };
            return if konst { Sig::Const(Box::new(t)) } else { t };
        }
    }
}

/// A method signature: return type and parameter types.
pub fn method_sig(b: &[u8]) -> (Sig, Vec<Sig>) {
    let mut r = Reader::new(b);
    let flags = r.byte();
    if flags & 0x10 != 0 {
        r.num();
    }
    let n = r.num();
    let ret = r.ty();
    let params = (0..n).map(|_| r.ty()).collect();
    (ret, params)
}
pub fn field_sig(b: &[u8]) -> Sig {
    let mut r = Reader::new(b);
    r.byte();
    r.ty()
}

/// Several .winmd files with their type names resolved: (file, TypeDef row) by "Namespace.Name".
pub struct Meta {
    pub files: Vec<File>,
    pub by_name: HashMap<String, Vec<(usize, u32)>>,
    /// enclosing TypeDef of a nested one
    pub outer: HashMap<(usize, u32), u32>,
}

impl Meta {
    pub fn load(paths: &[String]) -> Result<Meta, String> {
        let mut files = vec![];
        for p in paths {
            files.push(File::read(p)?);
        }
        let mut by_name: HashMap<String, Vec<(usize, u32)>> = HashMap::new();
        let mut outer = HashMap::new();
        for (fi, f) in files.iter().enumerate() {
            for r in 1..=f.rows(NESTEDCLASS) {
                outer.insert((fi, f.col(NESTEDCLASS, r, 0)), f.col(NESTEDCLASS, r, 1));
            }
            for r in 1..=f.rows(TYPEDEF) {
                if outer.contains_key(&(fi, r)) {
                    continue;
                }
                let n = format!("{}.{}", f.str(TYPEDEF, r, 2), f.str(TYPEDEF, r, 1));
                by_name.entry(n).or_default().push((fi, r));
            }
        }
        let mut md = Meta { files, by_name, outer };
        // of types defined once per architecture the one for x64 comes first, so that `resolve` finds that one, and
        // the types nested in it
        let mut by_name = std::mem::take(&mut md.by_name);
        for v in by_name.values_mut().filter(|v| v.len() > 1) {
            v.sort_by_key(|&(fi, r)| !md.for_x64(fi, TYPEDEF, r));
        }
        md.by_name = by_name;
        Ok(md)
    }
    /// Is a row for x64? One without the attribute is for every architecture.
    pub fn for_x64(&self, fi: usize, table: usize, r: u32) -> bool {
        for (n, blob, sig) in self.attrs(fi, table, r) {
            if n == "SupportedArchitectureAttribute" {
                if let Some(Arg::Int(v)) = attr_args(&blob, &sig).0.first() {
                    return v & 2 != 0;
                }
            }
        }
        true
    }
    /// The TypeDef that a TypeRef of file `fi` names, if it is in these files.
    pub fn resolve(&self, fi: usize, t: usize, r: u32) -> Option<(usize, u32)> {
        if t == TYPEDEF {
            return Some((fi, r));
        }
        if t != TYPEREF {
            return None;
        }
        let f = &self.files[fi];
        let name = f.str(TYPEREF, r, 1);
        let scope = decode(f.col(TYPEREF, r, 0), 2, &[0x00, MODULEREF, 0x23, TYPEREF]);
        if scope.0 == TYPEREF {
            let (ofi, or) = self.resolve(fi, TYPEREF, scope.1)?;
            let of = &self.files[ofi];
            return (1..=of.rows(NESTEDCLASS)).find_map(|k| {
                let inner = of.col(NESTEDCLASS, k, 0);
                (of.col(NESTEDCLASS, k, 1) == or && of.str(TYPEDEF, inner, 1) == name).then_some((ofi, inner))
            });
        }
        let full = format!("{}.{}", f.str(TYPEREF, r, 2), name);
        self.by_name.get(&full).and_then(|v| v.first().copied())
    }
    /// Namespace and name of a TypeDef or TypeRef.
    pub fn name_of(&self, fi: usize, t: usize, r: u32) -> (String, String) {
        let f = &self.files[fi];
        match t {
            TYPEDEF => (f.str(TYPEDEF, r, 2).to_string(), f.str(TYPEDEF, r, 1).to_string()),
            TYPEREF => (f.str(TYPEREF, r, 2).to_string(), f.str(TYPEREF, r, 1).to_string()),
            _ => (String::new(), String::new()),
        }
    }
    /// The custom attributes on a row: (attribute type name, value blob).
    pub fn attrs(&self, fi: usize, table: usize, row: u32) -> Vec<(String, Vec<u8>, Vec<Sig>)> {
        let f = &self.files[fi];
        let tag = match table {
            METHODDEF => 0,
            FIELD => 1,
            TYPEREF => 2,
            TYPEDEF => 3,
            PARAM => 4,
            INTERFACEIMPL => 5,
            _ => return vec![],
        };
        let want = (row << 5) | tag;
        let n = f.rows(CUSTOMATTRIBUTE);
        // the table is sorted by parent
        let (mut lo, mut hi) = (1u32, n + 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if f.col(CUSTOMATTRIBUTE, mid, 0) < want { lo = mid + 1 } else { hi = mid }
        }
        let mut out = vec![];
        let mut r = lo;
        while r <= n && f.col(CUSTOMATTRIBUTE, r, 0) == want {
            let (t, k) = decode(f.col(CUSTOMATTRIBUTE, r, 1), 3, &[NONE, NONE, METHODDEF, MEMBERREF, NONE]);
            let (name, sig) = if t == MEMBERREF {
                let (pt, pr) = decode(f.col(MEMBERREF, k, 0), 3, &[TYPEDEF, TYPEREF, MODULEREF, METHODDEF, 0x1B]);
                (self.name_of(fi, pt, pr).1, method_sig(f.blob(MEMBERREF, k, 2)).1)
            } else if t == METHODDEF {
                // the attribute type is the TypeDef whose method list holds k
                let td = (1..=f.rows(TYPEDEF)).find(|&d| f.list(TYPEDEF, d, 5, METHODDEF).contains(&k)).unwrap_or(1);
                (f.str(TYPEDEF, td, 1).to_string(), method_sig(f.blob(METHODDEF, k, 4)).1)
            } else {
                (String::new(), vec![])
            };
            out.push((name, f.blob(CUSTOMATTRIBUTE, r, 2).to_vec(), sig));
            r += 1;
        }
        out
    }
}

/// A value of a custom attribute argument.
#[derive(Clone, Debug)]
pub enum Arg {
    Int(i64),
    Str(Option<String>),
}

/// Fixed and named arguments of a custom attribute value: fixed ones by position, named ones by name.
pub fn attr_args(blob: &[u8], params: &[Sig]) -> (Vec<Arg>, Vec<(String, Arg)>) {
    let mut r = Reader::new(blob);
    if r.fixed(2) != 1 {
        return (vec![], vec![]);
    }
    let elem = |r: &mut Reader, s: &Sig| -> Arg {
        match s {
            Sig::Bool | Sig::I8 | Sig::U8 => Arg::Int(r.fixed(1) as i8 as i64),
            Sig::Char | Sig::I16 => Arg::Int(r.fixed(2) as i16 as i64),
            Sig::U16 => Arg::Int(r.fixed(2) as i64),
            Sig::I32 => Arg::Int(r.fixed(4) as i32 as i64),
            Sig::U32 | Sig::F32 => Arg::Int(r.fixed(4) as i64),
            Sig::I64 | Sig::U64 | Sig::F64 => Arg::Int(r.fixed(8) as i64),
            Sig::String | Sig::Object => Arg::Str(r.ser_str()),
            // an enum (Architecture and the like are int32) or System.Type, written as a string
            Sig::Named(..) => Arg::Int(r.fixed(4) as i32 as i64),
            _ => Arg::Int(0),
        }
    };
    let fixed: Vec<Arg> = params.iter().map(|p| elem(&mut r, p)).collect();
    let mut named = vec![];
    let n = r.fixed(2);
    for _ in 0..n {
        let _kind = r.byte();
        let t = r.byte();
        let s = match t {
            0x02 | 0x04 | 0x05 => Sig::U8,
            0x03 | 0x06 => Sig::I16,
            0x07 => Sig::U16,
            0x08 => Sig::I32,
            0x09 => Sig::U32,
            0x0a | 0x0b => Sig::I64,
            0x0e | 0x50 => Sig::String,
            0x55 => {
                r.ser_str();
                Sig::I32
            }
            _ => Sig::I32,
        };
        let name = r.ser_str().unwrap_or_default();
        named.push((name, elem(&mut r, &s)));
    }
    (fixed, named)
}
