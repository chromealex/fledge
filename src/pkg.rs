//! EXPERIMENTAL: packages. `fledge add/remove/update/fetch/vendor/hash/publish/yank/search`, the lock file, the
//! cache under ~/.fledge, and what the compiler needs to find the files of a package (`Packages`).
//! Design: spec/packages.md. Sources are git repositories (the system `git`); an index is a folder of JSON files
//! served by git, raw HTTPS or a registry (the system `curl`). Nothing of a package runs when it is fetched.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type R<T> = Result<T, String>;

/// The index used when neither FLEDGE_INDEX nor `[registry] index` in fledge.toml names one.
pub const DEFAULT_INDEX: &str = "https://raw.githubusercontent.com/chromealex/fledge-index/main/";

// ---------------------------------------------------------------- errors and limits

/// What was fetched or stored is not what the lock, the index or an earlier version says.
fn differs(m: impl std::fmt::Display) -> String {
    format!("FDG0026: {m}")
}
/// Data of a package, an index or a lock that is never used: names, paths, addresses, sizes.
fn refused(m: impl std::fmt::Display) -> String {
    format!("FDG0027: {m}")
}
/// The code of an error and its message. Errors without one are those of a command that could not do its work.
pub fn split_code(e: &str) -> (&'static str, String) {
    let first = ["FDG0026", "FDG0027", "FDG0028"].into_iter().filter_map(|c| Some((e.find(&format!("{c}: "))?, c))).min();
    let m = e.replace("FDG0026: ", "").replace("FDG0027: ", "").replace("FDG0028: ", "");
    (first.map_or("FDG0025", |x| x.1), m)
}

/// Limits of one package; far above real ones, low enough that a bad one does not fill the memory or the disk.
const MAX_FILES: usize = 20_000;
const MAX_BYTES: u64 = 256 << 20;
const MAX_PATH: usize = 200;
const MAX_DEPTH: usize = 32;
const MAX_MANIFEST: u64 = 1 << 20;
const MAX_INDEX: u64 = 16 << 20;
/// versions of packages that one resolution looks at
const MAX_NODES: usize = 5_000;

// ---------------------------------------------------------------- hashes and encodings

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend(((data.len() as u64) * 8).to_be_bytes());
    for c in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(c[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let [a, b, c, d, e, f, g, hh] = v;
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = hh.wrapping_add(s1).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(d: &[u8]) -> String {
    let mut s = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn from_base64(s: &str) -> R<Vec<u8>> {
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = B64.iter().position(|x| *x == c).ok_or("bad base64")? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

/// The content hash of a package: SHA-256 of the lines `HEX  PATH\n` (the SHA-256 of each file, two spaces, its
/// path), sorted by path. The same text as `sha256sum` prints for the sorted files.
pub fn tree_hash(files: &[(String, Vec<u8>)]) -> String {
    let mut lines: Vec<(&str, String)> = files.iter().map(|(p, d)| (p.as_str(), hex(&sha256(d)))).collect();
    lines.sort();
    let text: String = lines.iter().map(|(p, h)| format!("{h}  {p}\n")).collect();
    format!("sha256-{}", hex(&sha256(text.as_bytes())))
}

/// The folder of a package in its git repository, as fledge.toml and fledge.lock write it: `packages/grid`. Only
/// names inside the repository: no `..`, no absolute path, drive or `.git`, no `\`. That it is a folder of the commit,
/// and no link, `files_at` checks.
fn check_dir(d: &str) -> R<String> {
    let d = d.trim_end_matches('/');
    check_path(d).map_err(|_| refused(format!("{d:?} is no folder in the repository: write a path such as packages/grid, without .. or a leading /")))?;
    Ok(d.to_string())
}
/// `ROOT_TREE:DIR` for git, or the commit itself for the top of the repository.
fn tree_of(rev: &str, dir: &str) -> String {
    if dir.is_empty() { rev.to_string() } else { format!("{rev}:{dir}") }
}

fn check_path(p: &str) -> R<()> {
    // Portable package names: reject Windows drive/ADS syntax, device names,
    // trailing dots/spaces and control characters on every host.
    let bad = p.is_empty() || p.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || p.split('/').any(|c| {
            c.is_empty() || c == "." || c == ".." || c.ends_with('.') || c.ends_with(' ')
                || c.eq_ignore_ascii_case(".git")
                || is_device(c.split('.').next().unwrap_or("").trim_end())
        });
    if bad {
        return Err(refused(format!("unsafe file name in package: {p:?}")));
    }
    if p.len() > MAX_PATH || p.split('/').count() > MAX_DEPTH {
        return Err(refused(format!("a file name in the package is too long or too deep (over {MAX_PATH} bytes or {MAX_DEPTH} folders): {}...", p.chars().take(60).collect::<String>())));
    }
    Ok(())
}

/// The path in the package that `name` in the file `here` of it means; `None` when it leads out of the package or is no
/// name a file of a package can have: an absolute path, a drive, a share, a device, a stream. Only the text decides.
pub fn inside(here: &str, name: &str) -> Option<String> {
    let mut at: Vec<&str> = here.split('/').collect();
    at.pop();
    for part in name.split('/') {
        match part {
            "." => {}
            ".." => {
                at.pop()?;
            }
            _ => at.push(part),
        }
    }
    let p = at.join("/");
    check_path(&p).ok().map(|_| p)
}

/// What a system may take for the same name has the same key: without case (full folding), in decomposed form, without
/// characters that cannot be seen, marks in one order. Wider than any one system, so that all refuse the same
/// packages. `None`: a character that the table does not know, as it is newer than its version of Unicode.
fn name_key(s: &str) -> Option<String> {
    #[derive(Default)]
    struct Names {
        map: HashMap<char, String>,
        marks: Vec<(u32, u32)>,
        unknown: Vec<(u32, u32)>,
    }
    static NAMES: std::sync::OnceLock<Names> = std::sync::OnceLock::new();
    if s.is_ascii() {
        return Some(s.to_ascii_lowercase());
    }
    let names = NAMES.get_or_init(|| {
        let hex = |x: &str| u32::from_str_radix(x, 16).expect("src/names.txt");
        let mut n = Names::default();
        for l in include_str!("names.txt").lines().skip(1) {
            let mut w = l.trim_start_matches(['+', '-']).split(' ').map(hex);
            let from = w.next().expect("src/names.txt");
            match l.as_bytes()[0] {
                b'+' => n.marks.push((from, w.next().expect("src/names.txt"))),
                b'-' => n.unknown.push((from, w.next().expect("src/names.txt"))),
                _ => {
                    n.map.insert(char::from_u32(from).expect("src/names.txt"), w.map(|c| char::from_u32(c).expect("src/names.txt")).collect());
                }
            }
        }
        n
    });
    let within = |r: &[(u32, u32)], c: char| {
        let i = r.partition_point(|x| x.1 < c as u32);
        r.get(i).is_some_and(|x| x.0 <= c as u32)
    };
    let mut out: Vec<char> = vec![];
    for c in s.chars() {
        if within(&names.unknown, c) {
            return None;
        }
        if let h @ 0xAC00..=0xD7A3 = c as u32 {
            let i = h - 0xAC00;
            let parts = [0x1100 + i / 588, 0x1161 + i % 588 / 28, 0x11A7 + i % 28];
            out.extend(parts.iter().take(if i % 28 == 0 { 2 } else { 3 }).filter_map(|x| char::from_u32(*x)));
        } else if let Some(to) = names.map.get(&c) {
            out.extend(to.chars());
        } else {
            out.push(c);
        }
    }
    for run in out.chunk_by_mut(|a, b| within(&names.marks, *a) && within(&names.marks, *b)) {
        run.sort_unstable();
    }
    Some(out.into_iter().map(|c| if c == '\u{345}' { '\u{3b9}' } else { c }).collect())
}

/// Reject files and folders of one name, as any system sees it, before materializing a tree.
fn check_tree_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> R<()> {
    let mut seen: HashMap<String, (String, bool)> = HashMap::new();
    for (n, path) in paths.into_iter().enumerate() {
        if n >= MAX_FILES {
            return Err(refused(format!("the package has more than {MAX_FILES} files")));
        }
        check_path(path)?;
        let mut prefix = String::new();
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            if !prefix.is_empty() { prefix.push('/'); }
            prefix.push_str(part);
            let file = parts.peek().is_none();
            let key = name_key(&prefix).ok_or_else(|| refused(format!("{prefix:?} has a character that this version of fledge does not know")))?;
            if key.rsplit('/').next() == Some(".git") {
                return Err(refused(format!("unsafe file name in package: {prefix:?}")));
            }
            if let Some((old, old_file)) = seen.get(&key) {
                if old != &prefix || *old_file || file {
                    return Err(refused(format!("colliding package paths: {old:?} and {prefix:?}")));
                }
            } else {
                seen.insert(key, (prefix.clone(), file));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- JSON

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    B(bool),
    N(f64),
    S(String),
    A(Vec<J>),
    O(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::O(m) => m.iter().find(|x| x.0 == k).map_or(&J::Null, |x| &x.1),
            _ => &J::Null,
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let J::S(s) = self { Some(s) } else { None }
    }
    pub fn arr(&self) -> &[J] {
        if let J::A(a) = self { a } else { &[] }
    }
    pub fn obj(&self) -> &[(String, J)] {
        if let J::O(o) = self { o } else { &[] }
    }
    pub fn write(&self) -> String {
        match self {
            J::Null => "null".into(),
            J::B(b) => b.to_string(),
            J::N(n) => n.to_string(),
            J::S(s) => jstr(s),
            J::A(a) => format!("[{}]", a.iter().map(|x| x.write()).collect::<Vec<_>>().join(",")),
            J::O(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}:{}", jstr(k), v.write())).collect::<Vec<_>>().join(",")),
        }
    }
    pub fn parse(s: &str) -> R<J> {
        let b = s.as_bytes();
        let mut i = 0;
        let v = jvalue(b, &mut i, 0)?;
        jws(b, &mut i);
        if i != b.len() {
            return Err(format!("json: extra text at byte {i}"));
        }
        Ok(v)
    }
}

pub fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn jws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn jvalue(b: &[u8], i: &mut usize, depth: usize) -> R<J> {
    if depth > 64 {
        return Err("json: nested too deep".into());
    }
    jws(b, i);
    let err = |i: usize| format!("json: unexpected text at byte {i}");
    match b.get(*i) {
        Some(b'{') => {
            *i += 1;
            let mut o = vec![];
            let mut keys = HashSet::new();
            jws(b, i);
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Ok(J::O(o));
            }
            loop {
                jws(b, i);
                let J::S(k) = jvalue(b, i, depth + 1)? else { return Err(err(*i)) };
                jws(b, i);
                if b.get(*i) != Some(&b':') {
                    return Err(err(*i));
                }
                *i += 1;
                if !keys.insert(k.clone()) {
                    return Err(format!("json: duplicate key {k:?}"));
                }
                o.push((k, jvalue(b, i, depth + 1)?));
                jws(b, i);
                match b.get(*i) {
                    Some(b',') => *i += 1,
                    Some(b'}') => {
                        *i += 1;
                        return Ok(J::O(o));
                    }
                    _ => return Err(err(*i)),
                }
            }
        }
        Some(b'[') => {
            *i += 1;
            let mut a = vec![];
            jws(b, i);
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Ok(J::A(a));
            }
            loop {
                a.push(jvalue(b, i, depth + 1)?);
                jws(b, i);
                match b.get(*i) {
                    Some(b',') => *i += 1,
                    Some(b']') => {
                        *i += 1;
                        return Ok(J::A(a));
                    }
                    _ => return Err(err(*i)),
                }
            }
        }
        Some(b'"') => {
            *i += 1;
            let mut s = Vec::new();
            loop {
                match b.get(*i) {
                    None => return Err("json: unterminated string".into()),
                    Some(b'"') => {
                        *i += 1;
                        return String::from_utf8(s).map(J::S).map_err(|_| "json: string is not UTF-8".into());
                    }
                    Some(b'\\') => {
                        let c = *b.get(*i + 1).ok_or("json: unterminated string")?;
                        *i += 2;
                        match c {
                            b'n' => s.push(b'\n'),
                            b't' => s.push(b'\t'),
                            b'r' => s.push(b'\r'),
                            b'b' => s.push(8),
                            b'f' => s.push(12),
                            b'u' => {
                                let h = std::str::from_utf8(b.get(*i..*i + 4).ok_or("json: bad \\u")?).map_err(|_| "json: bad \\u")?;
                                let mut n = u32::from_str_radix(h, 16).map_err(|_| "json: bad \\u")?;
                                *i += 4;
                                if (0xd800..0xdc00).contains(&n) && b.get(*i) == Some(&b'\\') && b.get(*i + 1) == Some(&b'u') {
                                    let lo = std::str::from_utf8(b.get(*i + 2..*i + 6).ok_or("json: bad \\u")?).ok().and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("json: bad \\u")?;
                                    *i += 6;
                                    n = 0x10000 + ((n - 0xd800) << 10) + (lo.wrapping_sub(0xdc00) & 0x3ff);
                                }
                                let ch = char::from_u32(n).unwrap_or('\u{fffd}');
                                s.extend(ch.to_string().as_bytes());
                            }
                            c => s.push(c),
                        }
                    }
                    Some(c) => {
                        s.push(*c);
                        *i += 1;
                    }
                }
            }
        }
        Some(b't') if b[*i..].starts_with(b"true") => {
            *i += 4;
            Ok(J::B(true))
        }
        Some(b'f') if b[*i..].starts_with(b"false") => {
            *i += 5;
            Ok(J::B(false))
        }
        Some(b'n') if b[*i..].starts_with(b"null") => {
            *i += 4;
            Ok(J::Null)
        }
        Some(c) if c.is_ascii_digit() || *c == b'-' => {
            let s = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E')) {
                *i += 1;
            }
            std::str::from_utf8(&b[s..*i]).unwrap().parse().map(J::N).map_err(|_| err(s))
        }
        _ => Err(err(*i)),
    }
}

// ---------------------------------------------------------------- the small TOML of fledge.toml and fledge.lock

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    S(String),
    T(Vec<(String, String)>),
}

/// Sections in order: name, `[[name]]`, keys with values. Keys before any section are in the section "".
#[derive(Default, Debug)]
pub struct Toml {
    pub sections: Vec<(String, bool, Vec<(String, Val)>)>,
}

impl Toml {
    pub fn parse(text: &str, file: &str) -> R<Toml> {
        let mut t = Toml { sections: vec![(String::new(), false, vec![])] };
        for (n, line) in text.lines().enumerate() {
            let err = |m: &str| format!("{file}:{}: {m}", n + 1);
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if let Some(name) = l.strip_prefix("[[").and_then(|r| r.split_once("]]")).map(|x| x.0) {
                t.sections.push((name.trim().to_string(), true, vec![]));
                continue;
            }
            if let Some(name) = l.strip_prefix('[').and_then(|r| r.split_once(']')).map(|x| x.0) {
                let name = name.trim();
                if t.sections.iter().any(|s| s.0 == name && !s.1) { return Err(err("duplicate section")); }
                t.sections.push((name.to_string(), false, vec![]));
                continue;
            }
            let b = l.as_bytes();
            let mut i = 0;
            let key = tkey(b, &mut i).ok_or_else(|| err("expected `key = value`"))?;
            tws(b, &mut i);
            if b.get(i) != Some(&b'=') {
                return Err(err("expected `=` after the key"));
            }
            i += 1;
            tws(b, &mut i);
            let v = if b.get(i) == Some(&b'{') {
                i += 1;
                let mut items = vec![];
                loop {
                    tws(b, &mut i);
                    if b.get(i) == Some(&b'}') {
                        i += 1;
                        break;
                    }
                    let k = tkey(b, &mut i).ok_or_else(|| err("expected a key in `{ }`"))?;
                    tws(b, &mut i);
                    if b.get(i) != Some(&b'=') {
                        return Err(err("expected `=` in `{ }`"));
                    }
                    i += 1;
                    tws(b, &mut i);
                    if items.iter().any(|(key, _)| key == &k) { return Err(err("duplicate inline table key")); }
                    items.push((k, tscalar(b, &mut i).ok_or_else(|| err("expected a value"))?));
                    tws(b, &mut i);
                    match b.get(i) {
                        Some(b',') => i += 1,
                        Some(b'}') => {}
                        _ => return Err(err("expected `,` or `}`")),
                    }
                }
                Val::T(items)
            } else {
                Val::S(tscalar(b, &mut i).ok_or_else(|| err("expected a value: \"text\", a number or { key = \"text\" }"))?)
            };
            tws(b, &mut i);
            if i < b.len() && b[i] != b'#' {
                return Err(err("unexpected text after the value"));
            }
            let items = &mut t.sections.last_mut().unwrap().2;
            if items.iter().any(|(k, _)| k == &key) { return Err(err("duplicate key")); }
            items.push((key, v));
        }
        Ok(t)
    }
    pub fn section(&self, name: &str) -> Option<&Vec<(String, Val)>> {
        self.sections.iter().find(|s| s.0 == name && !s.1).map(|s| &s.2)
    }
    pub fn get(&self, sec: &str, key: &str) -> Option<&str> {
        self.section(sec)?.iter().find(|x| x.0 == key).and_then(|x| if let Val::S(s) = &x.1 { Some(s.as_str()) } else { None })
    }
}

fn tws(b: &[u8], i: &mut usize) {
    while *i < b.len() && (b[*i] == b' ' || b[*i] == b'\t') {
        *i += 1;
    }
}
fn tkey(b: &[u8], i: &mut usize) -> Option<String> {
    if b.get(*i) == Some(&b'"') {
        return tscalar(b, i);
    }
    let s = *i;
    while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_' || b[*i] == b'-' || b[*i] == b'.') {
        *i += 1;
    }
    (*i > s).then(|| String::from_utf8_lossy(&b[s..*i]).into_owned())
}
fn tscalar(b: &[u8], i: &mut usize) -> Option<String> {
    if b.get(*i) == Some(&b'"') {
        *i += 1;
        let mut s = Vec::new();
        while let Some(&c) = b.get(*i) {
            *i += 1;
            match c {
                b'"' => return String::from_utf8(s).ok(),
                b'\\' => {
                    let e = *b.get(*i)?;
                    *i += 1;
                    s.push(match e {
                        b'n' => b'\n',
                        b't' => b'\t',
                        e => e,
                    });
                }
                c => s.push(c),
            }
        }
        return None;
    }
    let s = *i;
    while *i < b.len() && (b[*i].is_ascii_alphanumeric() || matches!(b[*i], b'.' | b'-' | b'+' | b'_')) {
        *i += 1;
    }
    (*i > s).then(|| String::from_utf8_lossy(&b[s..*i]).into_owned())
}
fn tq(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

// ---------------------------------------------------------------- versions

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V(pub u64, pub u64, pub u64);

impl V {
    /// `1.2.3` or `v1.2.3`; pre-releases and build metadata are not versions here.
    pub fn parse(s: &str) -> Option<V> {
        let s = s.strip_prefix('v').unwrap_or(s);
        let p: Vec<&str> = s.split('.').collect();
        let n = |x: &str| if !x.is_empty() && x.len() <= 18 && x.bytes().all(|c| c.is_ascii_digit()) && (x == "0" || !x.starts_with('0')) { x.parse().ok() } else { None };
        match p[..] {
            [a, b, c] => Some(V(n(a)?, n(b)?, n(c)?)),
            _ => None,
        }
    }
    /// Versions with the same key can replace each other: same major, or same minor below 1.0.
    pub fn compat(self) -> (u64, u64) {
        if self.0 > 0 { (self.0, 0) } else { (0, self.1) }
    }
}
impl std::fmt::Display for V {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

pub fn is_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') && !crate::lexer::KEYWORDS.contains(&s) && !is_device(s)
}

/// Why `s` is no package name, when the reason is not plain to see: upper case, or a character outside a-z that
/// looks like one (`ј` of Cyrillic, `ｊ` of full width, `é`). Empty when there is nothing to add.
pub fn not_name_why(s: &str) -> String {
    if let Some(c) = s.chars().find(|c| !c.is_ascii()) {
        return format!(" (`{c}` is U+{:04X}: a name has only the letters a-z, digits and _)", c as u32);
    }
    let low = s.to_ascii_lowercase();
    if low != s && is_name(&low) { format!(" (names are in lower case: `{low}`)") } else { String::new() }
}

/// Names that Windows keeps for devices, also with an ending: no file or folder can have them there.
pub fn is_device(stem: &str) -> bool {
    let s = stem.to_ascii_uppercase();
    matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|p| s.strip_prefix(*p).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
}

/// A full commit hash, as git writes it.
fn is_commit(r: &str) -> bool {
    (r.len() == 40 || r.len() == 64) && r.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// A tag, branch or commit as a person writes it: what `git check-ref-format` takes, so none of the operators of
/// `git rev-parse` and no option.
fn check_ref(r: &str) -> R<()> {
    let bad = r.is_empty() || r.len() > 200 || r.starts_with(['-', '/', '.']) || r.ends_with(['/', '.']) || r.ends_with(".lock") || r.contains("..") || r.contains("@{") || r.contains("//")
        || r.chars().any(|c| c.is_control() || c.is_whitespace() || "~^:?*[\\\"".contains(c));
    if bad { Err(refused(format!("{r:?} is no tag, branch or commit"))) } else { Ok(()) }
}

/// May this be an id in fledge.lock, which is also the name of a folder in deps/? A name, or one with a `-`.
fn is_id(s: &str) -> bool {
    is_name(&s.replace('-', "_"))
}

// ---------------------------------------------------------------- running git and curl

pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("FLEDGE_HOME") {
        return PathBuf::from(h);
    }
    let h = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    PathBuf::from(h).join(".fledge")
}

fn short(s: &str) -> String {
    hex(&sha256(s.as_bytes()))[..16].to_string()
}

/// `git` with nothing from outside that could make it work on another repository, run a program or ask: of the
/// environment only what says how to connect and which settings files are read.
fn git_cmd() -> R<Command> {
    const KEEP: &[&str] = &["GIT_SSH", "GIT_SSH_COMMAND", "GIT_SSH_VARIANT", "GIT_SSL_CAINFO", "GIT_SSL_CAPATH", "GIT_SSL_CERT", "GIT_SSL_KEY", "GIT_PROXY_COMMAND", "GIT_EXEC_PATH", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM", "GIT_CONFIG_NOSYSTEM"];
    let mut c = Command::new("git");
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().into_owned();
        let up = k.to_ascii_uppercase();
        if up.starts_with("GIT_") && !KEEP.contains(&up.as_str()) {
            c.env_remove(k);
        }
    }
    c.arg("-c").arg(format!("core.hooksPath={}", no_hooks()?.to_string_lossy().replace('\\', "/")));
    c.args(["-c", "core.fsmonitor=false", "-c", "protocol.allow=never"]);
    for p in ["https", "http", "ssh", "file"] {
        c.arg("-c").arg(format!("protocol.{p}.allow=always"));
    }
    c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "true").env("SSH_ASKPASS", "true").env("GIT_NO_REPLACE_OBJECTS", "1").stdin(Stdio::null());
    Ok(c)
}

/// The folder where git looks for hooks: an empty one that fledge makes and only the user may write to. A path that
/// is not there would do only as long as nobody else can make it.
fn no_hooks() -> R<PathBuf> {
    let d = std::path::absolute(home().join("no-hooks")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(d.parent().unwrap_or(&d)).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
    #[allow(unused_mut)]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    match b.create(&d) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(format!("cannot make {}: {e}", d.display())),
        _ => {}
    }
    let m = std::fs::symlink_metadata(&d).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    let open = std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o022 != 0;
    #[cfg(not(unix))]
    let open = false;
    if !m.file_type().is_dir() || open || std::fs::read_dir(&d).map_err(|e| e.to_string())?.next().is_some() {
        return Err(refused(format!("{} must be an empty folder that only you can write to; remove it and fledge makes it again", d.display())));
    }
    Ok(d)
}

fn git_run(mut c: Command, args: &[&str]) -> R<Vec<u8>> {
    let o = c.args(args).output().map_err(|e| format!("cannot run git: {e}; packages need git in PATH"))?;
    if !o.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(o.stdout)
}

/// git in the project of the user: only to read what `publish` needs.
fn project_git(dir: &Path, args: &[&str]) -> R<String> {
    let mut c = git_cmd()?;
    c.arg("-C").arg(dir);
    Ok(String::from_utf8_lossy(&git_run(c, args)?).trim().to_string())
}

/// git for a mirror in the cache, named outright: it never looks for a repository elsewhere.
fn mirror_cmd(m: &Path) -> R<Command> {
    let mut c = git_cmd()?;
    c.arg("--git-dir").arg(m);
    Ok(c)
}
fn git(m: &Path, args: &[&str]) -> R<Vec<u8>> {
    git_run(mirror_cmd(m)?, args)
}
fn gits(m: &Path, args: &[&str]) -> R<String> {
    Ok(String::from_utf8_lossy(&git(m, args)?).trim().to_string())
}

/// Bring a mirror up to date. This overwrites and removes branches, so it is only for a bare repository that is a
/// real folder of the cache. Another fledge may be at it: then try again for a while.
fn git_fetch(m: &Path, url: &str) -> R<()> {
    let real = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|x| x.file_type().is_dir());
    if m.parent() != Some(home().join("git").as_path()) || !real(m) || gits(m, &["rev-parse", "--is-bare-repository"])? != "true" {
        return Err(refused(format!("{} is not a mirror of the cache; remove it and fetch again", m.display())));
    }
    let mut n = 0;
    loop {
        match git(m, &["fetch", "--quiet", "--prune", "--force", "--tags", "--no-recurse-submodules", "--", url, "+refs/heads/*:refs/heads/*"]) {
            Err(e) if n < 50 && (e.contains("cannot lock ref") || e.contains(".lock") || e.contains("File exists")) => {
                n += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r.map(|_| ()),
        }
    }
}

/// Where an address leads: to files of this machine, or to a host.
#[derive(PartialEq, Clone, Copy, Debug)]
enum Place {
    Local,
    Remote,
}

/// Checks every address fledge uses: from the command line, a manifest, an index, its config.json or a lock file.
/// No control characters, spaces, quotes or options; no user name or password, which would end up in fledge.toml and
/// in messages; http only to this machine, because nothing protects the first fetch or an index otherwise.
fn place(u: &str) -> R<Place> {
    let odd = u.is_empty() || u.len() > 2000 || u.starts_with('-') || u.contains("::") || u.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\' | '<' | '>' | '`' | '|' | '^' | '{' | '}'));
    if odd {
        return Err(refused(format!("{:?} is not an address fledge takes", u.chars().take(80).collect::<String>())));
    }
    // //host/share is another machine on Windows, and %5C or %2F would hide one
    let low = u.to_ascii_lowercase();
    if low.starts_with("//") || low.starts_with("file:////") || low.starts_with("file:") && (low.contains("%5c") || low.contains("%2f")) {
        return Err(refused(format!("`{u}` names no folder of this machine: write /DIR or file:///DIR")));
    }
    let drive = cfg!(windows) && u.len() > 2 && u.as_bytes()[0].is_ascii_alphabetic() && u[1..].starts_with(":/");
    if u.starts_with("file:///") || u.starts_with('/') || u.starts_with("./") || u.starts_with("../") || drive {
        return Ok(Place::Local);
    }
    let host_ok = |h: &str| !h.is_empty() && !h.starts_with('-') && !h.contains('@');
    if let Some(r) = u.strip_prefix("git@") {
        // git@host:path, the short form of ssh
        return match r.split_once(':') {
            Some((h, p)) if host_ok(h) && !h.contains('/') && !p.is_empty() && !p.starts_with('-') => Ok(Place::Remote),
            _ => Err(refused(format!("`{u}` is not git@host:path"))),
        };
    }
    let Some((scheme, rest)) = u.split_once("://") else { return Err(refused(format!("`{u}` is not a git URL fledge takes: https://, ssh://, git@host:path, file:/// or a path"))) };
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = match auth.rsplit_once('@') {
        None => auth,
        Some((user, h)) if scheme == "ssh" && !user.contains(':') && !user.starts_with('-') && !user.is_empty() => h,
        Some(_) => return Err(refused("a URL may not hold a user name or password: it would be stored in fledge.toml and shown in messages; leave it to git's credential helper")),
    };
    if !host_ok(host) {
        return Err(refused(format!("`{u}` has no usable host")));
    }
    match scheme {
        "https" | "ssh" => Ok(Place::Remote),
        "http" if is_loopback(host) => Ok(Place::Remote),
        "http" => Err(refused(format!("`{u}`: http is only for this machine (127.0.0.1); use https"))),
        _ => Err(refused(format!("`{u}`: fledge takes https://, ssh://, git@host:path, file:/// or a path"))),
    }
}

fn is_loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(h) => h.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

/// A git URL we accept: https, ssh, git@host:path, file:/// or a local path. Never `ext::` or an option.
pub fn check_url(u: &str) -> R<()> {
    place(u).map(|_| ())
}

/// An address that curl reads: https, http on this machine, or file.
fn check_web(u: &str) -> R<Place> {
    let p = place(u)?;
    if u.starts_with("https://") || u.starts_with("http://") || u.starts_with("file:///") {
        Ok(p)
    } else {
        Err(refused(format!("`{u}`: an index, a download and a registry are at https:// or file:///")))
    }
}

/// What came from a host may not lead to files of this machine: their paths mean something else here.
fn no_local(from: Place, to: Place, what: &str) -> R<()> {
    if from == Place::Remote && to == Place::Local {
        return Err(refused(format!("{what} names files of this machine, but comes from another one")));
    }
    Ok(())
}

/// `curl` for the index and a registry. Returns the status (0 for file://) and the body; `None` for a missing file.
/// The answer goes to a new folder of this process and may have `max` bytes. A redirect leads only to https, and a
/// request with the token follows none.
fn curl(method: &str, url: &str, body: Option<&[u8]>, token: Option<&str>, max: u64) -> R<Option<(u32, Vec<u8>)>> {
    check_web(url)?;
    let proto = match url.split(':').next().unwrap_or("") {
        "file" => "=file",
        "http" => "=http",
        _ => "=https",
    };
    if token.is_some_and(|t| t.chars().any(|c| c.is_control())) {
        return Err("FLEDGE_TOKEN has a line break or another control character".into());
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = std::env::temp_dir().join(format!("fledge-curl-{}-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), short(&format!("{url}{:?}", std::time::SystemTime::now()))));
    // must be new: nobody else prepared it
    #[allow(unused_mut)]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&tmp).map_err(|e| format!("cannot make {}: {e}", tmp.display()))?;
    let out = tmp.join("out");
    // the token and the body go through files and stdin, never the command line
    let mut cfg = format!("silent\nshow-error\ngloboff\nmax-time = 60\nmax-filesize = {max}\nproto = \"{proto}\"\nproto-redir = \"=https\"\nrequest = {}\nurl = {}\noutput = {}\nwrite-out = \"%{{http_code}}\"\n", tq(method), tq(url), tq(&out.to_string_lossy()));
    match token {
        Some(t) => cfg += &format!("header = {}\n", tq(&format!("Authorization: Bearer {t}"))),
        None => cfg += "location\nmax-redirs = 5\n",
    }
    let mut run = || -> R<Option<(u32, Vec<u8>)>> {
        if let Some(b) = body {
            let f = tmp.join("body");
            std::fs::write(&f, b).map_err(|e| e.to_string())?;
            cfg += &format!("header = \"Content-Type: application/json\"\ndata-binary = {}\n", tq(&format!("@{}", f.to_string_lossy())));
        }
        let mut c = Command::new("curl").args(["-K", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("cannot run curl: {e}; the index needs curl in PATH"))?;
        c.stdin.take().unwrap().write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
        let o = c.wait_with_output().map_err(|e| e.to_string())?;
        let code: u32 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap_or(0);
        let long = || refused(format!("{url}: more than {max} bytes"));
        if !o.status.success() {
            return match o.status.code() {
                // file:// that does not exist
                Some(37) => Ok(None),
                Some(63) => Err(long()),
                _ => Err(format!("{method} {url}: {}", String::from_utf8_lossy(&o.stderr).trim())),
            };
        }
        if code == 404 || code == 410 {
            return Ok(None);
        }
        match std::fs::metadata(&out) {
            // an empty answer makes no file
            Err(_) => Ok(Some((code, vec![]))),
            Ok(m) if m.len() > max => Err(long()),
            Ok(_) => Ok(Some((code, std::fs::read(&out).map_err(|e| e.to_string())?))),
        }
    };
    let r = run();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// A GET from a host that is overloaded or restarts (429 and the 5xx of `busy`) is asked again after 1, 2 and 4 s.
/// What still fails then is an error like that of a host that cannot be reached. No POST is ever repeated.
fn get(url: &str, max: u64) -> R<Option<(u32, Vec<u8>)>> {
    let busy = |c| matches!(c, 429 | 500 | 502 | 503 | 504);
    for wait in [1, 2, 4] {
        match curl("GET", url, None, None, max)? {
            Some((c, _)) if busy(c) => std::thread::sleep(std::time::Duration::from_secs(wait)),
            r => return Ok(r),
        }
    }
    match curl("GET", url, None, None, max)? {
        Some((c, _)) if busy(c) => Err(format!("{url}: HTTP {c}")),
        r => Ok(r),
    }
}

// ---------------------------------------------------------------- sources: git mirrors, indexes

pub struct Ctx {
    pub offline: bool,
    fetched: HashSet<String>,
    index_files: HashMap<String, Option<J>>,
    pub warnings: Vec<String>,
    /// `fledge vendor`: files come from the cache or their source, not from `deps`, which it writes
    vendoring: bool,
}

impl Ctx {
    pub fn new(offline: bool) -> Ctx {
        Ctx { offline: offline || std::env::var("FLEDGE_OFFLINE").is_ok_and(|v| v == "1"), fetched: HashSet::new(), index_files: HashMap::new(), warnings: vec![], vendoring: false }
    }

    /// A bare mirror of the repository in the cache, brought up to date once per command (not when offline).
    pub fn mirror(&mut self, url: &str) -> R<PathBuf> {
        check_url(url)?;
        let dir = home().join("git").join(short(url));
        if self.fetched.contains(url) {
            return Ok(dir);
        }
        if dir.join("HEAD").is_file() {
            if !self.offline {
                git_fetch(&dir, url)?;
            }
        } else {
            if self.offline {
                return Err(format!("{url} is not in the cache and fledge is offline"));
            }
            std::fs::create_dir_all(dir.parent().unwrap()).map_err(|e| e.to_string())?;
            let tmp = dir.with_extension(format!("tmp{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp);
            let t = tmp.to_string_lossy().into_owned();
            git_run(git_cmd()?, &["clone", "--quiet", "--bare", "--no-local", "--no-tags", "--template=", "--no-recurse-submodules", "--", url, &t])?;
            git_fetch(&tmp, url)?;
            std::fs::rename(&tmp, &dir).or_else(|e| if dir.join("HEAD").is_file() { Ok(()) } else { Err(e.to_string()) })?;
            sync_dir(dir.parent().unwrap());
        }
        self.fetched.insert(url.to_string());
        Ok(dir)
    }

    /// The tags of a repository that are versions, newest last.
    pub fn tags(&mut self, url: &str) -> R<Vec<(V, String)>> {
        let m = self.mirror(url)?;
        let out = gits(&m, &["for-each-ref", "--format=%(refname:strip=2)", "refs/tags"])?;
        let mut v: Vec<(V, String)> = out.lines().filter_map(|t| V::parse(t).map(|v| (v, t.to_string()))).collect();
        // `v1.0.0` before `1.0.0` when both exist
        v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.starts_with('v').cmp(&a.1.starts_with('v'))));
        v.dedup_by_key(|x| x.0);
        Ok(v)
    }

    pub fn rev(&mut self, url: &str, r: &str) -> R<String> {
        let m = self.mirror(url)?;
        check_ref(r)?;
        for cand in [format!("refs/tags/{r}^{{commit}}"), format!("{r}^{{commit}}")] {
            if let Ok(x) = gits(&m, &["rev-parse", "--verify", "--quiet", &cand]) {
                return Ok(x);
            }
        }
        Err(format!("{url} has no tag, branch or commit `{r}`"))
    }

    /// The folder `dir` of the commit `rev`: an error when it is not there or no folder (a link, a file).
    fn has_dir(&mut self, url: &str, rev: &str, dir: &str) -> R<()> {
        if dir.is_empty() {
            return Ok(());
        }
        check_dir(dir)?;
        let m = self.mirror(url)?;
        match gits(&m, &["cat-file", "-t", &tree_of(rev, dir)]) {
            Ok(t) if t == "tree" => Ok(()),
            Ok(_) => Err(refused(format!("{url}: {dir} is a file or a link at {rev}, not a folder"))),
            Err(_) => Err(format!("{url} has no folder {dir} at {rev}")),
        }
    }

    /// The text of fledge.toml of a package at a commit, in the folder `dir` ("": the top), if it has one.
    pub fn manifest_at(&mut self, url: &str, rev: &str, dir: &str) -> R<Option<String>> {
        self.has_dir(url, rev, dir)?;
        let m = self.mirror(url)?;
        let at = if dir.is_empty() { format!("{rev}:fledge.toml") } else { format!("{rev}:{dir}/fledge.toml") };
        let Ok(size) = gits(&m, &["cat-file", "-s", &at]) else { return Ok(None) };
        if size.parse::<u64>().map_or(true, |n| n > MAX_MANIFEST) {
            return Err(refused(format!("{url}: its fledge.toml has {size} bytes")));
        }
        String::from_utf8(git(&m, &["cat-file", "blob", &at])?).map(Some).map_err(|_| refused(format!("{url}: its fledge.toml is not UTF-8")))
    }

    /// All files of a commit in the folder `dir` ("": all), as the repository stores them, with paths from that
    /// folder. Links and submodules are refused.
    pub fn files_at(&mut self, url: &str, rev: &str, dir: &str) -> R<Vec<(String, Vec<u8>)>> {
        let m = self.mirror(url)?;
        if !is_commit(rev) {
            return Err(refused(format!("{rev:?} is no full commit hash")));
        }
        self.has_dir(url, rev, dir)?;
        let list = git(&m, &["ls-tree", "-r", "-l", "-z", "--full-tree", &tree_of(rev, dir)])?;
        let (mut items, mut total) = (vec![], 0u64);
        for e in list.split(|c| *c == 0).filter(|e| !e.is_empty()) {
            let e = String::from_utf8(e.to_vec()).map_err(|_| "a file name in the package is not UTF-8")?;
            let (meta, path) = e.split_once('\t').ok_or("unexpected git ls-tree output")?;
            // the folder of its vendored packages is no part of a package (see `dir_files`)
            if path.starts_with("deps/") {
                continue;
            }
            let f: Vec<&str> = meta.split_whitespace().collect();
            match f[..] {
                [mode, "blob", oid, size] if mode != "120000" => {
                    check_path(path)?;
                    total = total.saturating_add(size.parse().map_err(|_| "unexpected git ls-tree output")?);
                    if total > MAX_BYTES {
                        return Err(refused(format!("the package has more than {MAX_BYTES} bytes")));
                    }
                    items.push((path.to_string(), oid.to_string()));
                }
                ["120000", ..] => return Err(refused(format!("{path} is a symbolic link; packages may not hold links"))),
                _ => return Err(refused(format!("{path} is a submodule; packages may not hold submodules"))),
            }
        }
        check_tree_paths(items.iter().map(|x| x.0.as_str()))?;
        let mut c = mirror_cmd(&m)?.args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let input: String = items.iter().map(|x| format!("{}\n", x.1)).collect();
        let mut stdin = c.stdin.take().unwrap();
        let w = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let o = c.wait_with_output().map_err(|e| e.to_string())?;
        w.join().map_err(|_| "git input writer panicked")?.map_err(|e| e.to_string())?;
        if !o.status.success() { return Err("git cat-file failed".into()); }
        let (b, mut at, mut files) = (&o.stdout, 0, vec![]);
        for (path, oid) in items {
            let tail = b.get(at..).ok_or("git cat-file ended early")?;
            let nl = at + tail.iter().position(|c| *c == b'\n').ok_or("git cat-file ended early")?;
            let head = std::str::from_utf8(&b[at..nl]).map_err(|_| "invalid git cat-file header")?;
            let mut fields = head.split(' ');
            if fields.next() != Some(oid.as_str()) || fields.next() != Some("blob") {
                return Err("unexpected git cat-file object".into());
            }
            let size: usize = fields.next().and_then(|s| s.parse().ok()).ok_or("unexpected git cat-file size")?;
            if fields.next().is_some() { return Err("unexpected git cat-file header".into()); }
            let end = (nl + 1).checked_add(size).ok_or("git cat-file size overflow")?;
            let bytes = b.get(nl + 1..end).ok_or("truncated git cat-file blob")?;
            if b.get(end) != Some(&b'\n') { return Err("missing git cat-file delimiter".into()); }
            files.push((path, bytes.to_vec()));
            at = end + 1;
        }
        if at != b.len() { return Err("extra git cat-file output".into()); }
        Ok(files)
    }

    /// The JSON of `packages/NAME.json` (or another file) of an index; None if there is none.
    /// `git+URL` indexes are read from a mirror; others by URL (https, http, file) and kept for offline use.
    pub fn index_file(&mut self, base: &str, file: &str) -> R<Option<J>> {
        let key = format!("{base}\n{file}");
        if let Some(j) = self.index_files.get(&key) {
            return Ok(j.clone());
        }
        let keep = home().join("index").join(short(base)).join(file);
        let text = if let Some(url) = base.strip_prefix("git+") {
            let m = self.mirror(url)?;
            let at = format!("HEAD:{file}");
            match gits(&m, &["cat-file", "-s", &at]) {
                Ok(n) if n.parse::<u64>().map_or(true, |n| n > MAX_INDEX) => return Err(refused(format!("{base}: {file} has {n} bytes"))),
                Ok(_) => Some(git(&m, &["cat-file", "blob", &at])?),
                Err(_) => None,
            }
        } else if self.offline {
            std::fs::read(&keep).ok()
        } else {
            match get(&format!("{base}{file}"), MAX_INDEX) {
                Ok(Some((c, b))) if c == 0 || (200..300).contains(&c) => {
                    let _ = std::fs::create_dir_all(keep.parent().unwrap());
                    let _ = write_whole(&keep, &b);
                    Some(b)
                }
                Ok(Some((c, _))) => return Err(format!("{base}{file}: HTTP {c}")),
                Ok(None) => None,
                Err(e) if split_code(&e).0 == "FDG0027" => return Err(e),
                Err(e) => {
                    let old = std::fs::read(&keep).map_err(|_| e.clone())?;
                    self.warnings.push(format!("the index cannot be reached; {file} is the copy of the last time, so new and yanked versions are not seen ({e})"));
                    Some(old)
                }
            }
        };
        let j = match text {
            Some(t) => Some(J::parse(&String::from_utf8_lossy(&t)).map_err(|e| refused(format!("{base}{file}: {e}")))?),
            None => None,
        };
        self.index_files.insert(key, j.clone());
        Ok(j)
    }

    pub fn index_entry(&mut self, base: &str, name: &str) -> R<J> {
        if !is_name(name) {
            return Err(format!("`{name}` is not a package name{}: lower-case letters, digits and _, starting with a letter", not_name_why(name)));
        }
        match self.index_file(base, &format!("packages/{name}.json"))? {
            Some(j) if j.get("name").str() == Some(name) => Ok(j),
            Some(_) => Err(refused(format!("the index entry of {name} names another package"))),
            None => Err(format!("there is no package `{name}` in the index {base}")),
        }
    }
}

/// `base` with a `/` at the end; `git+` and paths become what the client reads.
pub fn index_base(b: &str) -> R<String> {
    if let Some(g) = b.strip_prefix("git+") {
        check_url(g)?;
        return Ok(b.to_string());
    }
    let mut b = if b.starts_with('/') { format!("file://{b}") } else { b.to_string() };
    if !b.ends_with('/') {
        b.push('/');
    }
    check_web(&b)?;
    Ok(b)
}

/// Is the index on this machine, or on a host?
fn index_place(base: &str) -> R<Place> {
    place(base.strip_prefix("git+").unwrap_or(base))
}

// ---------------------------------------------------------------- manifests

#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Min(V),
    /// a tag, branch or commit, as written; the lock has the commit
    Ref(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Src {
    /// a repository and the folder of the package in it ("": the top). In a fledge.toml of a package, an empty URL
    /// is a folder of the same repository at the same commit (`{ path = "../noise" }`) until `Resolver::node` says which.
    Git(String, String),
    /// a package of the index (the index of the project that uses it)
    Index(String),
}

impl Src {
    pub fn key(&self) -> String {
        match self {
            Src::Git(u, d) if d.is_empty() => format!("git+{u}"),
            // a URL has no blank
            Src::Git(u, d) => format!("git+{u} dir:{d}"),
            Src::Index(n) => format!("index:{n}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Dep {
    /// the name in `use`
    pub local: String,
    pub src: Src,
    pub want: Want,
}

impl Dep {
    pub fn spec(&self) -> String {
        format!("{}@{}", self.src.key(), match &self.want { Want::Min(v) => v.to_string(), Want::Ref(r) => format!("ref:{r}") })
    }
}

pub struct Manifest {
    pub name: Option<String>,
    pub version: Option<V>,
    pub deps: Vec<Dep>,
    pub index: Option<String>,
    pub caps: Vec<String>,
}

/// The `capabilities` of a package: names of caps.rs, without values (`net`, not `net:HOST`: nothing would check it).
fn cap_names(list: &[String], from: &str) -> R<Vec<String>> {
    for c in list {
        if !crate::caps::NAMES.iter().any(|n| n.0 == c) {
            let all: Vec<&str> = crate::caps::NAMES.iter().map(|n| n.0).collect();
            return Err(refused(format!("{from}: capabilities: {c:?} is no capability name; there are {}", all.join(", "))));
        }
    }
    let mut v = list.to_vec();
    v.sort();
    v.dedup();
    Ok(v)
}
/// What these names give, as bits of caps.rs.
fn cap_bits(list: &[String]) -> u8 {
    crate::caps::NAMES.iter().filter(|n| list.iter().any(|c| c == n.0)).fold(0, |a, n| a | n.1)
}

pub fn parse_manifest(text: &str, file: &str) -> R<Manifest> {
    let t = Toml::parse(text, file)?;
    let name = t.get("package", "name").map(String::from);
    let version = match t.get("package", "version") {
        Some(v) => Some(V::parse(v).ok_or_else(|| format!("{file}: version `{v}` is not MAJOR.MINOR.PATCH"))?),
        None => None,
    };
    let caps: Vec<String> = t.get("package", "capabilities").map(|c| c.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let caps = cap_names(&caps, file)?;
    let mut deps = vec![];
    for (k, v) in t.section("dependencies").into_iter().flatten() {
        if !is_name(k) {
            return Err(format!("{file}: `{k}` cannot be the name of a dependency{}: lower-case letters, digits and _", not_name_why(k)));
        }
        let d = match v {
            Val::S(ver) => Dep { local: k.clone(), src: Src::Index(k.clone()), want: Want::Min(V::parse(ver).ok_or_else(|| format!("{file}: {k} = \"{ver}\": a version is MAJOR.MINOR.PATCH"))?) },
            Val::T(items) => {
                let g = |n: &str| items.iter().find(|x| x.0 == n).map(|x| x.1.clone());
                for (n, _) in items {
                    if !["git", "path", "version", "tag", "rev", "package"].contains(&n.as_str()) {
                        return Err(format!("{file}: {k}: unknown key `{n}`; there are git, path, version, tag, rev, package"));
                    }
                }
                let src = match (g("git"), g("path")) {
                    (Some(u), d) => {
                        check_url(&u)?;
                        Src::Git(u, d.as_deref().map_or(Ok(String::new()), check_dir)?)
                    }
                    // a folder next to this package in its repository
                    (None, Some(d)) => {
                        if g("version").or(g("tag")).or(g("rev")).or(g("package")).is_some() {
                            return Err(format!("{file}: {k}: `path` without `git` is a folder of the same repository at the same commit; it takes no version, tag, rev or package"));
                        }
                        let ok = !d.is_empty() && !d.starts_with('/') && d.split('/').all(|c| c == ".." || check_path(c).is_ok());
                        if !ok {
                            return Err(refused(format!("{file}: {k}: {d:?} is no folder of the repository: write a path such as ../noise")));
                        }
                        deps.push(Dep { local: k.clone(), src: Src::Git(String::new(), d), want: Want::Ref(String::new()) });
                        continue;
                    }
                    (None, None) => {
                        let n = g("package").unwrap_or(k.clone());
                        if !is_name(&n) {
                            return Err(refused(format!("{file}: {k}: {n:?} is not a package name")));
                        }
                        Src::Index(n)
                    }
                };
                let want = match (g("version"), g("tag").or(g("rev"))) {
                    (Some(v), None) => Want::Min(V::parse(&v).ok_or_else(|| format!("{file}: {k}: version `{v}` is not MAJOR.MINOR.PATCH"))?),
                    (None, Some(r)) if matches!(src, Src::Git(..)) => {
                        check_ref(&r)?;
                        Want::Ref(r)
                    }
                    _ => return Err(format!("{file}: {k}: give one of version, tag or rev (tag and rev only with git)")),
                };
                Dep { local: k.clone(), src, want }
            }
        };
        deps.push(d);
    }
    Ok(Manifest { name, version, deps, index: t.get("registry", "index").map(String::from), caps })
}

fn dep_line(d: &Dep) -> String {
    match (&d.src, &d.want) {
        (Src::Index(n), Want::Min(v)) if *n == d.local => format!("{} = \"{v}\"", d.local),
        (Src::Index(n), Want::Min(v)) => format!("{} = {{ package = {}, version = \"{v}\" }}", d.local, tq(n)),
        (Src::Git(u, dir), Want::Min(v)) => format!("{} = {{ git = {}{}, version = \"{v}\" }}", d.local, tq(u), path_key(dir)),
        (Src::Git(u, dir), Want::Ref(r)) => format!("{} = {{ git = {}{}, {} = {} }}", d.local, tq(u), path_key(dir), if r.len() == 40 && r.bytes().all(|c| c.is_ascii_hexdigit()) { "rev" } else { "tag" }, tq(r)),
        (Src::Index(_), Want::Ref(_)) => unreachable!(),
    }
}

fn path_key(dir: &str) -> String {
    if dir.is_empty() { String::new() } else { format!(", path = {}", tq(dir)) }
}

/// fledge.toml with the line of `local` replaced, added (None: removed). Other lines stay as they are.
fn edit_manifest(text: &str, local: &str, line: Option<&str>) -> String {
    let mut out: Vec<String> = vec![];
    let (mut sec, mut done, mut has) = (String::new(), false, false);
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            if sec == "dependencies" && !done {
                if let Some(x) = line {
                    while out.last().is_some_and(|l| l.trim().is_empty()) {
                        out.pop();
                    }
                    out.push(x.to_string());
                    out.push(String::new());
                }
                done = true;
            }
            sec = t.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            has |= sec == "dependencies";
        }
        let key = t.split(|c: char| c == '=' || c.is_whitespace()).next().unwrap_or("");
        if sec == "dependencies" && key == local && !done {
            if let Some(x) = line {
                out.push(x.to_string());
            }
            done = true;
            continue;
        }
        out.push(l.to_string());
    }
    if !done {
        if let Some(x) = line {
            if !has {
                while out.last().is_some_and(|l| l.trim().is_empty()) {
                    out.pop();
                }
                out.push(String::new());
                out.push("[dependencies]".into());
            }
            out.push(x.to_string());
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

// ---------------------------------------------------------------- the lock file

#[derive(Clone, Debug, PartialEq)]
pub struct Locked {
    pub id: String,
    pub name: String,
    pub version: Option<V>,
    /// `git+URL` or `index+BASE`
    pub source: String,
    /// the folder of a git package in its repository; none: the top
    pub path: Option<String>,
    pub rev: Option<String>,
    pub tag: Option<String>,
    pub dl: Option<String>,
    pub hash: String,
    pub caps: Vec<String>,
    /// name in `use` -> id
    pub deps: Vec<(String, String)>,
}

#[derive(Default, Debug)]
pub struct Lock {
    /// the dependencies of fledge.toml: local name -> (spec, id)
    pub root: Vec<(String, String, String)>,
    pub pkgs: Vec<Locked>,
}

pub fn parse_lock(text: &str) -> R<Lock> {
    let t = Toml::parse(text, "fledge.lock")?;
    let mut l = Lock::default();
    if t.get("", "version") != Some("1") { return Err("fledge.lock: unsupported version".into()); }
    for (name, arr, items) in &t.sections {
        let g = |k: &str| items.iter().find(|x| x.0 == k).and_then(|x| if let Val::S(s) = &x.1 { Some(s.clone()) } else { None });
        let tbl = |k: &str| items.iter().find(|x| x.0 == k).map(|x| if let Val::T(t) = &x.1 { t.clone() } else { vec![] }).unwrap_or_default();
        if name == "root" && !arr {
            for (k, v) in items {
                if let Val::T(t) = v {
                    let get = |n: &str| t.iter().find(|x| x.0 == n).map(|x| x.1.clone()).unwrap_or_default();
                    l.root.push((k.clone(), get("spec"), get("id")));
                }
            }
        } else if name == "package" && *arr {
            let need = |k: &str| g(k).ok_or_else(|| format!("fledge.lock: a package has no `{k}`; run `fledge update`"));
            let id = need("id")?;
            if !is_id(&id) {
                return Err(format!("fledge.lock: bad id {id}"));
            }
            l.pkgs.push(Locked {
                id,
                name: {
                    let n = need("name")?;
                    if !is_name(&n) { return Err(refused(format!("fledge.lock: {n:?} is not a package name"))); }
                    n
                },
                version: match g("version") {
                    Some(v) => Some(V::parse(&v).ok_or_else(|| refused(format!("fledge.lock: {v:?} is no version")))?),
                    None => None,
                },
                source: {
                    let s = need("source")?;
                    match (s.strip_prefix("git+"), s.strip_prefix("index+")) {
                        (Some(u), _) => check_url(u)?,
                        (_, Some(b)) => { index_base(b)?; }
                        _ => return Err(refused(format!("fledge.lock: {s:?} is no source"))),
                    }
                    s
                },
                path: match g("path") {
                    Some(d) if g("source").is_some_and(|s| s.starts_with("git+")) => Some(check_dir(&d)?),
                    Some(_) => return Err(refused("fledge.lock: `path` is only for a git package")),
                    None => None,
                },
                rev: match g("rev") {
                    Some(r) if !is_commit(&r) => return Err(refused(format!("fledge.lock: rev {r:?} is no full commit hash"))),
                    r => r,
                },
                tag: match g("tag") {
                    Some(t) => { check_ref(&t)?; Some(t) }
                    None => None,
                },
                dl: match g("dl") {
                    Some(d) => {
                        match d.strip_prefix("git+") {
                            Some(u) => check_url(u)?,
                            None => { check_web(&d)?; }
                        }
                        Some(d)
                    }
                    None => None,
                },
                hash: { let h = need("hash")?; if !valid_hash(&h) { return Err(refused("fledge.lock: invalid SHA-256")); } h },
                caps: g("capabilities").map(|c| c.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(),
                deps: tbl("deps"),
            });
        }
    }
    for (k, _) in l.pkgs.iter().flat_map(|p| &p.deps) {
        if !is_name(k) {
            return Err(refused(format!("fledge.lock: {k:?} cannot be the name of a dependency{}", not_name_why(k))));
        }
    }
    let mut ids = HashSet::new();
    for p in &l.pkgs {
        if !ids.insert(p.id.as_str()) { return Err(format!("fledge.lock: duplicate package id {}", p.id)); }
    }
    let mut roots = HashSet::new();
    for (name, _, id) in &l.root {
        if !roots.insert(name) || !ids.contains(id.as_str()) { return Err(format!("fledge.lock: invalid root dependency {name}")); }
    }
    for p in &l.pkgs {
        let mut deps = HashSet::new();
        for (name, id) in &p.deps {
            if !deps.insert(name) || !ids.contains(id.as_str()) { return Err(format!("fledge.lock: invalid dependency {name} in {}", p.id)); }
        }
    }
    Ok(l)
}

pub fn write_lock(l: &Lock) -> String {
    let mut s = String::from("# fledge.lock: written by fledge (EXPERIMENTAL, spec/packages.md); do not edit by hand\nversion = \"1\"\n\n[root]\n");
    for (k, spec, id) in &l.root {
        s += &format!("{k} = {{ spec = {}, id = {} }}\n", tq(spec), tq(id));
    }
    for p in &l.pkgs {
        s += &format!("\n[[package]]\nid = {}\nname = {}\n", tq(&p.id), tq(&p.name));
        if let Some(v) = p.version {
            s += &format!("version = \"{v}\"\n");
        }
        s += &format!("source = {}\n", tq(&p.source));
        if let Some(d) = &p.path {
            s += &format!("path = {}\n", tq(d));
        }
        for (k, v) in [("tag", &p.tag), ("rev", &p.rev), ("dl", &p.dl)] {
            if let Some(v) = v {
                s += &format!("{k} = {}\n", tq(v));
            }
        }
        s += &format!("hash = {}\n", tq(&p.hash));
        if !p.caps.is_empty() {
            s += &format!("capabilities = {}\n", tq(&p.caps.join(", ")));
        }
        if !p.deps.is_empty() {
            s += &format!("deps = {{ {} }}\n", p.deps.iter().map(|(k, v)| format!("{k} = {}", tq(v))).collect::<Vec<_>>().join(", "));
        }
    }
    s
}

// ---------------------------------------------------------------- resolution: minimal version selection

/// What one version of a package is and needs.
#[derive(Clone, Debug)]
struct Node {
    name: String,
    version: Option<V>,
    rev: Option<String>,
    tag: Option<String>,
    dl: Option<String>,
    /// known before download for index packages
    hash: Option<String>,
    yanked: bool,
    caps: Vec<String>,
    deps: Vec<Dep>,
}

/// The name of a git package without fledge.toml: the last part of its folder, or of its URL.
fn git_name(u: &str, dir: &str) -> String {
    match dir.rsplit('/').next().filter(|x| !x.is_empty()) {
        Some(l) => {
            let l = l.to_lowercase().replace('-', "_");
            if is_name(&l) { l } else { "pkg".into() }
        }
        None => url_name(u),
    }
}

fn url_name(u: &str) -> String {
    let l = u.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or("pkg");
    let l = l.strip_suffix(".git").unwrap_or(l).to_lowercase().replace('-', "_");
    if is_name(&l) { l } else { "pkg".into() }
}

pub struct Resolver<'a> {
    pub ctx: &'a mut Ctx,
    pub index: String,
    nodes: HashMap<(Src, String), Node>,
    /// (URL, tag or branch) of the project's own pins -> the commit of fledge.lock, which only `update` moves
    pins: HashMap<(String, String), String>,
}

impl<'a> Resolver<'a> {
    pub fn new(ctx: &'a mut Ctx, index: String) -> Self {
        Resolver { ctx, index, nodes: HashMap::new(), pins: HashMap::new() }
    }

    fn want_key(w: &Want) -> String {
        match w {
            Want::Min(v) => v.to_string(),
            Want::Ref(r) => format!("ref:{r}"),
        }
    }

    fn node(&mut self, src: &Src, want: &Want) -> R<Node> {
        let key = (src.clone(), Self::want_key(want));
        if let Some(n) = self.nodes.get(&key) {
            return Ok(n.clone());
        }
        if self.nodes.len() >= MAX_NODES {
            return Err(refused(format!("the dependencies name more than {MAX_NODES} versions of packages")));
        }
        let n = match src {
            Src::Git(url, _) if url.is_empty() => {
                return Err(refused("a dependency `{ path = ... }` without `git` is only for packages of one git repository; this project names a git URL"));
            }
            Src::Git(url, dir) => {
                let here = place(url)?;
                let (version, tag, rev) = match want {
                    Want::Min(v) => {
                        let tags = self.ctx.tags(url)?;
                        let t = tags.iter().find(|t| t.0 == *v).ok_or_else(|| format!("{url} has no tag for version {v} (tags: {})", tags.iter().map(|t| t.1.as_str()).collect::<Vec<_>>().join(", ")))?;
                        (Some(*v), Some(t.1.clone()), self.ctx.rev(url, &t.1)?)
                    }
                    Want::Ref(r) => {
                        let rev = match self.pins.get(&(url.clone(), r.clone())) {
                            Some(x) => self.ctx.rev(url, x)?,
                            None => self.ctx.rev(url, r)?,
                        };
                        let is_tag = gits(&self.ctx.mirror(url)?, &["rev-parse", "--verify", "--quiet", &format!("refs/tags/{r}")]).is_ok();
                        (if is_tag { V::parse(r) } else { None }, is_tag.then(|| r.clone()), rev)
                    }
                };
                let m = match self.ctx.manifest_at(url, &rev, dir)? {
                    Some(t) => Some(parse_manifest(&t, &format!("{url}@{rev}:{}fledge.toml", if dir.is_empty() { String::new() } else { format!("{dir}/") }))?),
                    None => None,
                };
                let name = m.as_ref().and_then(|m| m.name.clone()).unwrap_or_else(|| git_name(url, dir));
                let mut m = m;
                if let Some(m) = &mut m {
                    for d in &mut m.deps {
                        // a folder of the same repository comes from the same commit; it may not lead out of it
                        if let Src::Git(u, rel) = &d.src {
                            if u.is_empty() {
                                let to = inside(&format!("{}fledge.toml", if dir.is_empty() { String::new() } else { format!("{dir}/") }), rel)
                                    .filter(|t| !t.is_empty())
                                    .ok_or_else(|| refused(format!("{name}: its dependency {} = {{ path = {rel:?} }} leads out of the repository", d.local)))?;
                                d.src = Src::Git(url.clone(), to);
                                d.want = Want::Ref(rev.clone());
                                continue;
                            }
                        }
                        match &d.src {
                            Src::Git(u, _) => {
                                if u.starts_with('.') {
                                    return Err(refused(format!("{name}: its dependency {} has a relative path, which means another folder in each project", d.local)));
                                }
                                no_local(here, place(u)?, &format!("{name}: its dependency {}", d.local))?;
                            }
                            // the same name in another index is another package
                            Src::Index(n) => match &m.index {
                                Some(i) if index_base(i)? != self.index => {
                                    return Err(refused(format!("{name} needs `{n}` from the index {i}, but this project uses {}; the same name there may be another package", self.index)));
                                }
                                Some(_) => {}
                                // which index its author meant is not written down: another may have a package of that name
                                None => {
                                    return Err(refused(format!("{name} needs `{n}` of an index, but its fledge.toml does not say which: the same name in another index may be another package; its author adds `[registry]` with `index = \"...\"`")));
                                }
                            },
                        }
                    }
                }
                let (deps, caps) = m.map(|m| (m.deps, m.caps)).unwrap_or_default();
                Node { name, version, rev: Some(rev), tag, dl: None, hash: None, yanked: false, caps, deps }
            }
            Src::Index(name) => {
                let Want::Min(v) = want else { return Err(format!("{name}: index packages take a version")) };
                let e = self.ctx.index_entry(&self.index, name)?;
                let ver = e.get("versions").arr().iter().find(|x| x.get("version").str().and_then(V::parse) == Some(*v)).ok_or_else(|| format!("the index has no version {v} of {name}"))?.clone();
                let mut deps = vec![];
                for (k, d) in ver.get("deps").obj() {
                    let dv = d.str().and_then(V::parse).ok_or_else(|| refused(format!("index entry {name} {v}: dependency {k} has no version")))?;
                    if !is_name(k) {
                        return Err(refused(format!("index entry {name} {v}: bad dependency name {k}")));
                    }
                    deps.push(Dep { local: k.clone(), src: Src::Index(k.clone()), want: Want::Min(dv) });
                }
                let s = |k: &str| ver.get(k).str().map(String::from);
                let hash = s("hash").ok_or_else(|| refused(format!("index entry {name} {v} has no hash")))?;
                if !valid_hash(&hash) {
                    return Err(refused(format!("index entry {name} {v}: its hash {hash:?} is no SHA-256")));
                }
                let caps: Vec<String> = ver.get("capabilities").arr().iter().map(|c| c.str().unwrap_or("?").to_string()).collect();
                let caps = cap_names(&caps, &format!("index entry {name} {v}"))?;
                let rev = s("rev");
                let from = index_place(&self.index)?;
                if let Some(g) = s("git") {
                    no_local(from, place(&g)?, &format!("index entry {name} {v}: `git`"))?;
                    if !rev.as_deref().is_some_and(is_commit) {
                        return Err(refused(format!("index entry {name} {v}: `rev` must be the full commit hash")));
                    }
                }
                if let Some(t) = s("tag") {
                    check_ref(&t)?;
                }
                let dl = match (s("git"), s("dl")) {
                    (Some(g), _) => Some(format!("git+{g}")),
                    (None, Some(d)) => {
                        let d = if d.contains("://") { d } else { format!("{}{}", self.index, d.trim_start_matches('/')) };
                        no_local(from, check_web(&d)?, &format!("index entry {name} {v}: `dl`"))?;
                        Some(d)
                    }
                    _ => return Err(refused(format!("index entry {name} {v} has neither git nor dl"))),
                };
                Node { name: name.clone(), version: Some(*v), rev, tag: s("tag"), dl, hash: Some(hash), yanked: ver.get("yanked") == &J::B(true), caps, deps }
            }
        };
        // the name becomes the id in fledge.lock and a folder in deps/
        if !is_name(&n.name) {
            return Err(refused(format!("{}: a package cannot be called {:?}{}; a name has lower-case letters, digits and _, and begins with a letter", src.key(), n.name, not_name_why(&n.name))));
        }
        self.nodes.insert(key, n.clone());
        Ok(n)
    }

    /// The newest version that `src` has, in the same compatibility range as `near` if given; never a yanked one.
    pub fn latest(&mut self, src: &Src, near: Option<V>) -> R<Option<V>> {
        let all: Vec<V> = match src {
            Src::Git(u, _) => self.ctx.tags(u)?.into_iter().map(|t| t.0).collect(),
            Src::Index(n) => {
                let e = self.ctx.index_entry(&self.index, n)?;
                e.get("versions").arr().iter().filter(|x| x.get("yanked") != &J::B(true)).filter_map(|x| x.get("version").str().and_then(V::parse)).collect()
            }
        };
        Ok(all.into_iter().filter(|v| near.is_none_or(|n| v.compat() == n.compat() && *v >= n)).max())
    }

    /// Minimal version selection: every version any reachable requirement names is visited; each package gets the
    /// highest minimum asked for. A tag or commit asked by fledge.toml of the project wins over all others.
    pub fn resolve(&mut self, root: &[Dep], old: Option<&Lock>) -> R<Lock> {
        let mut reqs: BTreeMap<Src, Vec<(Want, String, bool)>> = BTreeMap::new();
        let mut seen: HashSet<(Src, String)> = HashSet::new();
        let mut work: Vec<(Dep, String, bool)> = root.iter().map(|d| (d.clone(), "fledge.toml".to_string(), true)).collect();
        while let Some((d, from, top)) = work.pop() {
            reqs.entry(d.src.clone()).or_default().push((d.want.clone(), from, top));
            if !seen.insert((d.src.clone(), Self::want_key(&d.want))) {
                continue;
            }
            let n = self.node(&d.src, &d.want)?;
            let here = format!("{} {}", n.name, n.version.map_or_else(|| n.rev.clone().unwrap_or_default(), |v| v.to_string()));
            for x in n.deps.clone() {
                // index packages of a git package come from the index of this project
                work.push((x, here.clone(), false));
            }
        }
        let mut pick: BTreeMap<Src, Want> = BTreeMap::new();
        for (src, rs) in &reqs {
            let refs: Vec<&(Want, String, bool)> = rs.iter().filter(|r| matches!(r.0, Want::Ref(_))).collect();
            let w = if let Some(r) = refs.iter().find(|r| r.2).or(refs.first()) {
                if !r.2 {
                    let mut rev = |w: &Want| -> R<String> { if let (Src::Git(u, _), Want::Ref(x)) = (src, w) { self.ctx.rev(u, x) } else { Ok(String::new()) } };
                    let mine = rev(&r.0)?;
                    for o in &refs {
                        if rev(&o.0)? != mine {
                            return Err(format!("{} is asked at different commits by {} and {}; pin one in fledge.toml", src.key(), r.1, o.1));
                        }
                    }
                }
                r.0.clone()
            } else {
                let mins: Vec<(V, &String)> = rs.iter().filter_map(|r| if let Want::Min(v) = r.0 { Some((v, &r.1)) } else { None }).collect();
                let top = mins.iter().max_by_key(|x| x.0).unwrap();
                if let Some(o) = mins.iter().find(|x| x.0.compat() != top.0.compat()) {
                    return Err(format!("{} is needed as {} by {} and as {} by {}; these versions are not compatible", src.key(), top.0, top.1, o.0, o.1));
                }
                Want::Min(top.0)
            };
            pick.insert(src.clone(), w);
        }
        // what is reachable from the project with the picked versions
        let mut lock = Lock::default();
        let mut ids: HashMap<Src, String> = HashMap::new();
        let mut used = HashSet::new();
        let mut order: Vec<Src> = root.iter().map(|d| d.src.clone()).collect();
        let mut i = 0;
        while i < order.len() {
            let src = order[i].clone();
            i += 1;
            if ids.contains_key(&src) {
                continue;
            }
            let n = self.node(&src, &pick[&src])?;
            // a stable id: the same as in the old lock if the package is the same
            let id = old.and_then(|o| o.pkgs.iter().find(|p| p.source == source_of(&src, &self.index) && p.path == path_of(&src) && (matches!(src, Src::Git(..)) || p.name == n.name)).map(|p| p.id.clone())).filter(|x| !used.contains(x)).unwrap_or_else(|| {
                let mut id = n.name.clone();
                let mut k = 2;
                while used.contains(&id) {
                    id = format!("{}-{k}", n.name);
                    k += 1;
                }
                id
            });
            used.insert(id.clone());
            ids.insert(src.clone(), id);
            order.extend(n.deps.iter().map(|d| d.src.clone()));
        }
        for src in order.iter().collect::<Vec<_>>().into_iter().fold(vec![], |mut v: Vec<Src>, s| {
            if !v.contains(s) {
                v.push(s.clone());
            }
            v
        }) {
            let n = self.node(&src, &pick[&src])?;
            if n.yanked {
                self.ctx.warnings.push(format!("{} {} is yanked", n.name, n.version.unwrap()));
            }
            lock.pkgs.push(Locked {
                id: ids[&src].clone(),
                name: n.name.clone(),
                version: n.version,
                source: source_of(&src, &self.index),
                path: path_of(&src),
                rev: n.rev.clone(),
                tag: n.tag.clone(),
                dl: n.dl.clone(),
                hash: n.hash.clone().unwrap_or_default(),
                caps: n.caps.clone(),
                deps: n.deps.iter().map(|d| (d.local.clone(), ids[&d.src].clone())).collect(),
            });
        }
        lock.root = root.iter().map(|d| (d.local.clone(), d.spec(), ids[&d.src].clone())).collect();
        Ok(lock)
    }
}

fn source_of(src: &Src, index: &str) -> String {
    match src {
        Src::Git(u, _) => format!("git+{u}"),
        Src::Index(_) => format!("index+{index}"),
    }
}
fn path_of(src: &Src) -> Option<String> {
    match src {
        Src::Git(_, d) if !d.is_empty() => Some(d.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------- the files of locked packages

/// The folder of a vendored package: ROOT/deps/ID. Never elsewhere: the id is checked, and deps/ and the folder in
/// it may not be links.
fn vendored(root: &Path, id: &str) -> R<PathBuf> {
    if !is_id(id) {
        return Err(refused(format!("bad package id {id:?}")));
    }
    let deps = root.join("deps");
    let dir = deps.join(id);
    for p in [&deps, &dir] {
        if std::fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_dir()) {
            return Err(refused(format!("{} is a link or a file, not a folder; remove it", p.display())));
        }
    }
    Ok(dir)
}

pub fn valid_hash(hash: &str) -> bool {
    hash.strip_prefix("sha256-").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

fn cache_dir(hash: &str) -> PathBuf {
    home().join("pkg").join(if valid_hash(hash) { &hash[7..39] } else { "bad" })
}

/// `write_files` for a folder that belongs to the tool (the cache, `deps`): other files in it, checked against the
/// lock or not, make room. The old folder is moved aside first and deleted only once the new one stands, so there
/// is never a mix of both; when the new one cannot be written, the old one comes back.
fn replace_files(dir: &Path, files: &[(String, Vec<u8>)]) -> R<()> {
    check_tree_paths(files.iter().map(|x| x.0.as_str()))?;
    if std::fs::symlink_metadata(dir).is_err() || stored_files(dir).is_ok_and(|f| tree_hash(&f) == tree_hash(files)) {
        return write_files(dir, files);
    }
    let parent = dir.parent().ok_or("package directory has no parent")?;
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let old = (0..).map(|n| parent.join(format!(".fledge-old-{name}-{}-{n}", std::process::id()))).find(|p| std::fs::symlink_metadata(p).is_err()).unwrap();
    std::fs::rename(dir, &old).map_err(|e| format!("cannot replace {}: {e}", dir.display()))?;
    let done = write_files(dir, files);
    if done.is_err() && std::fs::symlink_metadata(dir).is_err() {
        let _ = std::fs::rename(&old, dir);
    }
    // `old` may be a link: then only the link goes
    let _ = std::fs::remove_file(&old).or_else(|_| std::fs::remove_dir_all(&old));
    done
}

/// Files of a folder as a package has them: all files, without `.git` folders and the `deps` folder at the top.
pub fn dir_files(root: &Path) -> R<Vec<(String, Vec<u8>)>> {
    read_dir_files(root, false)
}

/// The files of a package that fledge stored, in the cache or in deps/. There is nothing else in such a folder:
/// what `dir_files` passes over would be no part of the hash, so here it is an error.
fn stored_files(root: &Path) -> R<Vec<(String, Vec<u8>)>> {
    read_dir_files(root, true)
}

fn read_dir_files(root: &Path, stored: bool) -> R<Vec<(String, Vec<u8>)>> {
    if !std::fs::symlink_metadata(root).map_err(|e| e.to_string())?.file_type().is_dir() {
        return Err("package root must be a real directory".into());
    }
    let mut out = vec![];
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((d, rel)) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("cannot list {}: {e}", d.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let name = e.file_name().into_string().map_err(|n| refused(format!("the file name {n:?} is not UTF-8")))?;
            let p = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let t = e.file_type().map_err(|e| e.to_string())?;
            if rel.is_empty() && name == ".fledge-ok" && t.is_file() {
                continue;
            }
            if name == ".git" || (rel.is_empty() && name == "deps") {
                if stored {
                    return Err(differs(format!("{} is no file of the package", e.path().display())));
                }
                continue;
            }
            if t.is_symlink() {
                return Err(refused(format!("{p} is a symbolic link; packages may not hold links")));
            }
            if t.is_dir() {
                stack.push((e.path(), p));
            } else if t.is_file() {
                check_path(&p)?;
                out.push((p, std::fs::read(e.path()).map_err(|e| e.to_string())?));
                if out.len() > MAX_FILES {
                    return Err(refused(format!("the package has more than {MAX_FILES} files")));
                }
            } else {
                return Err(refused(format!("{p} is neither a file nor a folder")));
            }
        }
    }
    check_tree_paths(out.iter().map(|x| x.0.as_str()))?;
    out.sort();
    Ok(out)
}

/// After a rename in `d` or a file made there: its names go to the disk, so that a crash or a power cut right after
/// does not leave the lock pointing at a package that is not there. Folders cannot be opened for this on Windows,
/// where NTFS keeps its names in its journal.
fn sync_dir(d: &Path) {
    #[cfg(unix)]
    if let Ok(f) = std::fs::File::open(d) {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = d;
}

fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> R<()> {
    check_tree_paths(files.iter().map(|x| x.0.as_str()))?;
    let parent = dir.parent().ok_or("package directory has no parent")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = parent.join(format!(".fledge-stage-{}-{n}", std::process::id()));
        match std::fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let result = (|| -> R<()> {
        for (p, d) in files {
            let f = tmp.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
            let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&f).map_err(|e| e.to_string())?;
            out.write_all(d).map_err(|e| e.to_string())?;
        }
        // No fsync of each file: on macOS that is F_FULLFSYNC, about 5 ms a file (a package of 300 files took 2.8 s
        // instead of 1.3). Every use of a stored package checks its hash (`stored_files` and `tree_hash`), so one
        // that a crash left half written is fetched again; the lock file, which names the hashes, is synced.
        // Never delete an existing destination before publishing. Identical
        // concurrent writers can reuse the winner; conflicting trees fail closed.
        match std::fs::rename(&tmp, dir) {
            Ok(()) => {
                sync_dir(parent);
                Ok(())
            }
            Err(e) => {
                if stored_files(dir).is_ok_and(|existing| tree_hash(&existing) == tree_hash(files)) {
                    Ok(())
                } else {
                    Err(format!("cannot publish {}: {e}; remove the conflicting directory explicitly", dir.display()))
                }
            }
        }
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

impl Ctx {
    /// Get the files of a locked package from its source.
    fn download(&mut self, p: &Locked) -> R<Vec<(String, Vec<u8>)>> {
        let git = p.source.strip_prefix("git+").or(p.dl.as_deref().and_then(|d| d.strip_prefix("git+")));
        if let (Some(url), Some(rev)) = (git, &p.rev) {
            return self.files_at(url, rev, p.path.as_deref().unwrap_or(""));
        }
        if let Some(dl) = &p.dl {
            if self.offline {
                return Err(format!("{} is not in the cache and fledge is offline", p.name));
            }
            let (c, body) = get(dl, MAX_BYTES)?.ok_or_else(|| format!("{dl}: not found"))?;
            if c != 0 && !(200..300).contains(&c) {
                return Err(format!("{dl}: HTTP {c}"));
            }
            let j = J::parse(std::str::from_utf8(&body).map_err(|_| refused(format!("{dl}: not UTF-8")))?).map_err(|e| refused(format!("{dl}: {e}")))?;
            let mut files = vec![];
            for (k, v) in j.get("files").obj() {
                check_path(k)?;
                if k.starts_with("deps/") || k == ".fledge-ok" {
                    return Err(refused(format!("{dl}: {k} cannot be a file of a package")));
                }
                files.push((k.clone(), from_base64(v.str().ok_or_else(|| refused(format!("{dl}: {k} has no text")))?)?));
            }
            return Ok(files);
        }
        Err(format!("{}: the lock names no way to get it; run `fledge update`", p.name))
    }

    /// Make sure the files of `p` are in the cache (or vendored in `deps`) and have the locked hash.
    /// Returns the folder and whether it had to be fetched.
    pub fn ensure(&mut self, p: &mut Locked, root: &Path) -> R<(PathBuf, bool)> {
        if !is_id(&p.id) {
            return Err(refused(format!("{}: bad id {:?}", p.name, p.id)));
        }
        if !p.hash.is_empty() && !valid_hash(&p.hash) { return Err(refused(format!("{}: its hash {:?} is no SHA-256", p.name, p.hash))); }
        let vend = vendored(root, &p.id)?;
        if vend.is_dir() && !self.vendoring {
            let h = tree_hash(&stored_files(&vend)?);
            if h != p.hash {
                return Err(differs(format!("deps/{}: the files have hash {h}, fledge.lock says {}; run `fledge vendor` again", p.id, p.hash)));
            }
            return Ok((vend, false));
        }
        let dir = cache_dir(&p.hash);
        if dir.join(".fledge-ok").is_file() && !p.hash.is_empty() {
            // checked each time: a changed file in the cache is fetched again
            if stored_files(&dir).is_ok_and(|f| tree_hash(&f) == p.hash) {
                return Ok((dir, false));
            }
            self.warnings.push(format!("{}: the cache had other files; fetched again", dir.display()));
        }
        let files = self.download(p)?;
        let h = tree_hash(&files);
        if p.hash.is_empty() {
            p.hash = h.clone();
        } else if h != p.hash {
            return Err(differs(format!("hash mismatch for {} {}: the source has {h}, expected {}; the source changed or was tampered with", p.name, p.version.map(|v| v.to_string()).unwrap_or_default(), p.hash)));
        }
        let dir = cache_dir(&p.hash);
        replace_files(&dir, &files)?;
        std::fs::write(dir.join(".fledge-ok"), &p.hash).map_err(|e| e.to_string())?;
        Ok((dir, true))
    }
}

// ---------------------------------------------------------------- what the compiler needs

/// The packages of a program, from fledge.lock. Nothing is fetched here: no network while compiling.
#[derive(Default, Debug)]
pub struct Packages {
    pub root_dir: PathBuf,
    /// names in `use` of the project -> id
    pub root: HashMap<String, String>,
    /// id -> (folder, package name, its names in `use` -> id)
    pub pkgs: HashMap<String, (PathBuf, String, HashMap<String, String>)>,
    /// id -> what its fledge.toml declares in `capabilities`, as written there and as bits of caps.rs
    pub caps: HashMap<String, (Vec<String>, u8)>,
    /// dependencies of fledge.toml that the lock lacks or that are not fetched, with the reason
    pub missing: HashMap<String, String>,
}

impl Packages {
    /// For a main file in `folder`: the nearest fledge.toml above it, if any.
    pub fn find(folder: &Path) -> Option<Packages> {
        let start = std::fs::canonicalize(if folder.as_os_str().is_empty() { Path::new(".") } else { folder }).ok()?;
        let root = start.ancestors().find(|d| d.join("fledge.toml").is_file())?.to_path_buf();
        let mut p = Packages { root_dir: root.clone(), ..Default::default() };
        let m = std::fs::read_to_string(root.join("fledge.toml")).ok().and_then(|t| parse_manifest(&t, "fledge.toml").ok());
        let (lock, broken) = match old_lock(&root) {
            Ok(l) => (l.unwrap_or_default(), None),
            Err(e) => (Lock::default(), Some(split_code(&e).1)),
        };
        let Some(m) = m else { return Some(p) };
        for d in &m.deps {
            match lock.root.iter().find(|r| r.0 == d.local) {
                Some(r) if root_fits(&lock, d) => {
                    p.root.insert(d.local.clone(), r.2.clone());
                }
                Some(_) => {
                    p.missing.insert(d.local.clone(), "fledge.toml changed since fledge.lock was written; run `fledge fetch`".into());
                }
                None => {
                    let why = broken.clone().unwrap_or_else(|| "it is in fledge.toml but not in fledge.lock; run `fledge fetch`".into());
                    p.missing.insert(d.local.clone(), why);
                }
            }
        }
        for l in &lock.pkgs {
            let dir = match vendored(&root, &l.id) {
                Ok(v) if v.is_dir() => v,
                Ok(_) => cache_dir(&l.hash),
                Err(_) => PathBuf::new(),
            };
            let verified = valid_hash(&l.hash) && stored_files(&dir).is_ok_and(|files| tree_hash(&files) == l.hash);
            if !verified {
                for (k, _, id) in &lock.root {
                    if *id == l.id {
                        p.root.remove(k);
                        p.missing.insert(k.clone(), format!("{} is missing or failed integrity verification; run `fledge fetch`", l.name));
                    }
                }
                for (k, _) in lock.pkgs.iter().flat_map(|x| &x.deps).filter(|x| x.1 == l.id) {
                    p.missing.entry(k.clone()).or_insert(format!("{} is missing or failed integrity verification; run `fledge fetch`", l.name));
                }
            }
            if verified {
                // what cannot be read declares nothing
                let caps = own_caps(&dir).unwrap_or_default();
                p.caps.insert(l.id.clone(), (caps.clone(), cap_bits(&caps)));
                p.pkgs.insert(l.id.clone(), (dir, l.name.clone(), l.deps.iter().cloned().collect()));
            }
        }
        Some(p)
    }
}

// ---------------------------------------------------------------- commands

struct Project {
    root: PathBuf,
    text: String,
    m: Manifest,
    index: String,
}

fn project(create: bool) -> R<Project> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = match cwd.ancestors().find(|d| d.join("fledge.toml").is_file()) {
        Some(r) => r.to_path_buf(),
        None if create => {
            let name = url_name(&cwd.to_string_lossy());
            let t = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n");
            std::fs::write(cwd.join("fledge.toml"), t).map_err(|e| e.to_string())?;
            cwd
        }
        None => return Err("there is no fledge.toml here or in a folder above; `fledge add` makes one".into()),
    };
    let text = std::fs::read_to_string(root.join("fledge.toml")).map_err(|e| e.to_string())?;
    let m = parse_manifest(&text, "fledge.toml")?;
    let index = index_base(&std::env::var("FLEDGE_INDEX").ok().or(m.index.clone()).unwrap_or(DEFAULT_INDEX.to_string()))?;
    Ok(Project { root, text, m, index })
}

/// The turn of this process in the project of the current folder: an exclusive lock on a file of the cache named
/// after the project's folder, held until the value is dropped. The lock goes with the process, also when it dies.
fn project_turn() -> R<std::fs::File> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = cwd.ancestors().find(|d| d.join("fledge.toml").is_file()).unwrap_or(&cwd);
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let dir = home().join("locks");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.lock", short(&root.to_string_lossy())));
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    f.lock().map_err(|e| format!("cannot lock {}: {e}", path.display()))?;
    Ok(f)
}

/// Write a file through a sibling temporary file. Never unlink the old one
/// on failure; platforms that cannot replace it must report an error.
fn write_whole(path: &Path, text: &[u8]) -> R<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = path.parent().ok_or("lock has no parent")?;
    let (tmp, mut file) = loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".fledge-lock-{}-{n}.tmp", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let written = file.write_all(text).and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| std::fs::rename(&tmp, path));
    if result.is_ok() {
        sync_dir(parent);
    }
    let _ = std::fs::remove_file(&tmp);
    result.map_err(|e| format!("cannot publish {}: {e}", path.display()))
}

/// The lock file, if there is one. One that cannot be read is an error, not a missing one: resolving again would
/// replace the hashes it pins.
fn old_lock(root: &Path) -> R<Option<Lock>> {
    let text = match std::fs::read_to_string(root.join("fledge.lock")) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read fledge.lock: {e}")),
    };
    parse_lock(&text).map(Some).map_err(|e| refused(format!("{e}; restore fledge.lock from version control, or delete it to resolve all packages again")))
}

/// What to do with a lock that already fits fledge.toml.
#[derive(PartialEq, Clone, Copy)]
enum How {
    /// take it as it is
    Keep,
    /// resolve again, with the same commits
    Again,
    /// resolve again; tags and branches that are no versions may move
    Update,
}

/// The index when there may be no project: `search` and `yank`.
fn any_index() -> R<String> {
    match project(false) {
        Ok(p) => Ok(p.index),
        Err(e) if split_code(&e).0 != "FDG0025" => Err(e),
        Err(_) => index_base(&std::env::var("FLEDGE_INDEX").unwrap_or(DEFAULT_INDEX.into())),
    }
}

/// Does the lock have what fledge.toml asks for `d`: the same words, and a package from that very place? A lock that
/// was changed to take it from elsewhere does not fit.
fn root_fits(l: &Lock, d: &Dep) -> bool {
    let Some(r) = l.root.iter().find(|r| r.0 == d.local && r.1 == d.spec()) else { return false };
    let Some(p) = l.pkgs.iter().find(|p| p.id == r.2) else { return false };
    let from = match &d.src {
        Src::Git(u, _) => p.source.strip_prefix("git+") == Some(u) && p.path == path_of(&d.src),
        Src::Index(n) => p.source.starts_with("index+") && p.name == *n,
    };
    from && match (&d.want, p.version) {
        // a pin of the project to a tag or commit can win over this minimum
        (Want::Min(v), Some(x)) => x >= *v && x.compat() == v.compat() || l.root.iter().any(|o| o.2 == r.2 && o.1.contains("@ref:")),
        _ => true,
    }
}
fn fits(l: &Lock, deps: &[Dep]) -> bool {
    deps.len() == l.root.len() && deps.iter().all(|d| root_fits(l, d))
}

/// A published version never changes: what `old` has must be the same in `new`, whatever index or tag says so now.
/// A tag or branch that is no version may move, but only when asked (`update`).
fn same_versions(new: &mut Lock, old: &Lock, update: bool) -> R<()> {
    let specs = |l: &Lock, id: &str| l.root.iter().filter(|r| r.2 == id).map(|r| r.1.clone()).collect::<HashSet<_>>();
    for k in 0..new.pkgs.len() {
        let n = &new.pkgs[k];
        // packages of any index are compared by name: the same name and version elsewhere must be the same files
        let index = |s: &str| s.starts_with("index+");
        let Some(o) = old.pkgs.iter().find(|o| if index(&n.source) { index(&o.source) && o.name == n.name } else { o.source == n.source && o.path == n.path }) else { continue };
        if o.version != n.version {
            continue;
        }
        let what = format!("{} {}", n.name, n.version.map(|v| v.to_string()).or(n.tag.clone()).unwrap_or_default());
        let diff = |a: &str, b: &str| differs(format!("{what}: its source now has {a}, fledge.lock has {b}; a published version must not change. If you trust the new files, `fledge remove` it and add it again"));
        if o.rev == n.rev {
            if n.hash.is_empty() {
                new.pkgs[k].hash = o.hash.clone();
            } else if n.hash != o.hash {
                return Err(diff(&n.hash, &o.hash));
            }
        } else if n.version.is_some() {
            if n.hash.is_empty() || n.hash != o.hash {
                return Err(diff(n.rev.as_deref().unwrap_or("no commit"), o.rev.as_deref().unwrap_or("none")));
            }
        } else if !update && specs(old, &o.id) == specs(new, &n.id) {
            return Err(differs(format!("{what}: it moved to commit {} since fledge.lock was written; `fledge update` takes it", n.rev.as_deref().unwrap_or("?"))));
        }
    }
    Ok(())
}

/// The packages whose capabilities the old lock does not have, as `NAME: CAPABILITY`: what `add` and `update` show.
fn new_caps(new: &Lock, old: Option<&Lock>) -> Vec<String> {
    let had = |p: &Locked, c: &String| old.is_some_and(|o| o.pkgs.iter().any(|x| x.id == p.id && x.source == p.source && x.path == p.path && x.caps.contains(c)));
    new.pkgs.iter().flat_map(|p| p.caps.iter().filter(|c| !had(p, c)).map(|c| format!("{}: {c}", p.name)).collect::<Vec<_>>()).collect()
}

/// The capabilities that the fledge.toml of a package in `dir` declares; without one, none.
fn own_caps(dir: &Path) -> R<Vec<String>> {
    match std::fs::read_to_string(dir.join("fledge.toml")) {
        Ok(t) => Ok(parse_manifest(&t, &dir.join("fledge.toml").to_string_lossy())?.caps),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", dir.join("fledge.toml").display())),
    }
}
/// What all packages may do and who brings it: `net: http2, mailer`.
fn tree_caps(l: &Lock) -> Vec<String> {
    let of = |c: &str| l.pkgs.iter().filter(|p| p.caps.iter().any(|x| x == c)).map(|p| p.id.as_str()).collect::<Vec<_>>().join(", ");
    crate::caps::NAMES.iter().map(|n| (n.0, of(n.0))).filter(|x| !x.1.is_empty()).map(|(c, who)| format!("{c}: {who}")).collect()
}

/// Resolve, fetch everything, check hashes, write fledge.lock. Returns the lock and the fetched names.
fn lock_and_fetch(ctx: &mut Ctx, p: &Project, deps: &[Dep], how: How) -> R<(Lock, Vec<String>)> {
    let old = old_lock(&p.root)?;
    if ctx.offline && !old.as_ref().is_some_and(|l| fits(l, deps)) {
        return Err("offline: a valid matching fledge.lock is required".into());
    }
    let reuse = ctx.offline || how == How::Keep;
    let lock = match &old {
        Some(l) if reuse && fits(l, deps) => Lock { root: l.root.clone(), pkgs: l.pkgs.clone() },
        _ => {
            let mut r = Resolver::new(ctx, p.index.clone());
            if let Some(o) = old.as_ref().filter(|_| how != How::Update) {
                for (_, spec, id) in &o.root {
                    let rev = o.pkgs.iter().find(|x| x.id == *id).and_then(|x| x.rev.clone());
                    if let (Some((u, x)), Some(rev)) = (spec.strip_prefix("git+").and_then(|s| s.split_once("@ref:")), rev) {
                        // `URL dir:FOLDER`: a ref is one of the repository
                        let u = u.split_once(" dir:").map_or(u, |x| x.0);
                        r.pins.insert((u.to_string(), x.to_string()), rev);
                    }
                }
            }
            let mut new = r.resolve(deps, old.as_ref())?;
            if let Some(o) = &old {
                same_versions(&mut new, o, how == How::Update)?;
            }
            new
        }
    };
    let (lock, fetched) = fetch_files(ctx, p, lock)?;
    write_whole(&p.root.join("fledge.lock"), write_lock(&lock).as_bytes())?;
    Ok((lock, fetched))
}

/// Verify or populate the cache without resolving dependencies or writing the project.
fn fetch_files(ctx: &mut Ctx, p: &Project, mut lock: Lock) -> R<(Lock, Vec<String>)> {
    let mut fetched = vec![];
    for i in 0..lock.pkgs.len() {
        let mut pk = lock.pkgs[i].clone();
        let (dir, got) = ctx.ensure(&mut pk, &p.root)?;
        // the package itself says what it does; an index or a lock that says something else hides it
        let says = own_caps(&dir)?;
        if cap_bits(&says) != cap_bits(&pk.caps) {
            let list = |c: &[String]| if c.is_empty() { "none".to_string() } else { c.join(", ") };
            return Err(refused(format!("{}: its fledge.toml declares the capabilities {}, the index or fledge.lock says {}", pk.name, list(&says), list(&pk.caps))));
        }
        if got {
            fetched.push(format!("{} {}", pk.name, pk.version.map_or_else(|| pk.rev.clone().unwrap_or_default(), |v| v.to_string())));
        }
        lock.pkgs[i] = pk;
    }
    Ok((lock, fetched))
}

fn ok(fields: &[(&str, J)]) {
    let mut o = vec![("ok".to_string(), J::B(true))];
    o.extend(fields.iter().map(|(k, v)| (k.to_string(), v.clone())));
    println!("{}", J::O(o).write());
}
fn strs(v: &[String]) -> J {
    J::A(v.iter().map(|s| J::S(s.clone())).collect())
}

/// `URL@REF` or `NAME@VERSION`: the `@` that is not part of `git@host`.
fn split_at_ref(a: &str) -> (&str, Option<&str>) {
    match a.rfind('@') {
        Some(i) if !a[i + 1..].contains('/') && !a[i + 1..].contains(':') && i > 0 => (&a[..i], Some(&a[i + 1..])),
        _ => (a, None),
    }
}

pub const COMMANDS: &[&str] = &["add", "remove", "update", "fetch", "vendor", "hash", "publish", "yank", "search"];

pub const HELP: &str = "Packages (EXPERIMENTAL, spec/packages.md):

  fledge add GIT-URL[@TAG|@REV] [--as NAME]   add a git package to fledge.toml, lock and fetch it
             [--path FOLDER]                  the package in that folder of the repository: --path packages/grid
  fledge add NAME[@VERSION] [--as NAME]       the same for a package of the index
  fledge remove NAME                          remove it from fledge.toml and fledge.lock
  fledge update [NAME]                        raise versions to the newest compatible ones
  fledge fetch [--locked] [--offline]         get what fledge.lock names into ~/.fledge, check hashes
  fledge vendor                               copy all packages into deps/ for offline builds
  fledge hash [DIR | GIT-URL@REF]             content hash of a package, and its index entry
  fledge publish [--dry-run]                  upload to a registry (FLEDGE_TOKEN), or print the index entry
  fledge yank NAME@VERSION [--undo]           mark a version as not to be picked (registry)
  fledge search TEXT                          packages of the index";

pub fn cli(cmd: &str, args: &[String]) -> R<()> {
    let mut args: Vec<String> = args.to_vec();
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.remove(i)).is_some();
    let (offline, locked, undo, dry) = (flag("--offline"), flag("--locked"), flag("--undo"), flag("--dry-run"));
    let mut value = |n: &str| {
        args.iter().position(|a| a == n).map(|i| {
            args.remove(i);
            if i < args.len() { args.remove(i) } else { String::new() }
        })
    };
    let (alias, path) = (value("--as"), value("--path"));
    if path.is_some() && !matches!(cmd, "add" | "hash") {
        return Err(format!("fledge {cmd} has no --path"));
    }
    let mut ctx = Ctx::new(offline);
    // add, remove, update, fetch and vendor read fledge.toml and fledge.lock and write them back: two at once in one
    // project would lose the change of one, so they take turns
    let _turn = if matches!(cmd, "add" | "remove" | "update" | "fetch" | "vendor") { Some(project_turn()?) } else { None };
    let r = match cmd {
        "add" => add(&mut ctx, &args, alias, path),
        "remove" => remove(&mut ctx, &args),
        "update" => update(&mut ctx, &args),
        "fetch" => fetch(&mut ctx, locked),
        "vendor" => vendor(&mut ctx),
        "hash" => hash_cmd(&mut ctx, &args, path),
        "publish" => publish(&mut ctx, dry),
        "yank" => yank(&mut ctx, &args, undo),
        "search" => search(&mut ctx, &args),
        _ => Err(HELP.into()),
    };
    for w in &ctx.warnings {
        eprintln!("warning: {w}");
    }
    r
}

/// A name as the eye reads it: `json_`, `js0n` and `j_son` look like `json`.
fn look(n: &str) -> String {
    n.replace('_', "").replace('0', "o").replace('1', "l").replace("rn", "m").replace("vv", "w")
}

fn ctx_warn(r: &mut Resolver, w: String) {
    r.ctx.warnings.push(w);
}

fn add(ctx: &mut Ctx, args: &[String], alias: Option<String>, path: Option<String>) -> R<()> {
    let [a] = args else { return Err("usage: fledge add GIT-URL[@TAG|@REV] [--path FOLDER] [--as NAME], or fledge add NAME[@VERSION]".into()) };
    let p = project(true)?;
    let (what, at) = split_at_ref(a);
    let is_git = !is_name(what) || path.is_some();
    let dir = path.as_deref().map_or(Ok(String::new()), check_dir)?;
    if is_git {
        // without an address in it, it may have been meant as a name
        check_url(what).map_err(|e| if what.contains("://") || what.contains('@') { e } else { refused(format!("`{what}` is neither a git URL nor a package name{}", not_name_why(what))) })?;
        at.map_or(Ok(()), check_ref)?;
    }
    let mut r = Resolver::new(ctx, p.index.clone());
    let (src, want, name) = if is_git {
        let src = Src::Git(what.to_string(), dir.clone());
        let want = match at {
            Some(x) => match V::parse(x).filter(|v| r.ctx.tags(what).is_ok_and(|t| t.iter().any(|t| t.0 == *v && t.1 == x))) {
                Some(v) => Want::Min(v),
                None => Want::Ref(x.to_string()),
            },
            // the newest version, if the folder is there already; else the commit of HEAD
            None => match r.latest(&src, None)? {
                Some(v) if dir.is_empty() || r.node(&src, &Want::Min(v)).is_ok() => Want::Min(v),
                newest => {
                    let head = r.ctx.rev(what, "HEAD")?;
                    if let Some(v) = newest {
                        let tag = r.ctx.tags(what)?.into_iter().find(|t| t.0 == v).map_or(v.to_string(), |t| t.1);
                        ctx_warn(&mut r, format!("the newest version tag {tag} of {what} has no folder {dir}: took HEAD, commit {head}"));
                    }
                    Want::Ref(head)
                }
            },
        };
        let n = r.node(&src, &want)?;
        (src, want, n.name)
    } else {
        let src = Src::Index(what.to_string());
        let v = match at {
            Some(x) => V::parse(x).ok_or_else(|| format!("`{x}` is not a version: MAJOR.MINOR.PATCH"))?,
            None => r.latest(&src, None)?.ok_or_else(|| format!("{what} has no version that is not yanked"))?,
        };
        (src, Want::Min(v), what.to_string())
    };
    // also a package from git: its name is what `use` will say
    if let (n, None) = (&name, &alias) {
        let known = crate::stdlib::MODULES.iter().map(|m| m.name).chain(p.m.deps.iter().map(|d| match &d.src {
            Src::Index(x) => x.as_str(),
            Src::Git(..) => d.local.as_str(),
        }));
        for k in known.filter(|k| k != n) {
            if look(k) == look(n) {
                return Err(refused(format!("`{n}` looks like `{k}`, which is another package or module; if you mean it, give it a name of its own: --as NAME")));
            }
            if n.len() > 4 && crate::check::nearest(n, [k].into_iter()).is_some() && crate::check::misspelt(n, k) {
                ctx.warnings.push(format!("`{n}` is close to `{k}`; check that it is the package you want"));
            }
        }
    }
    let local = alias.unwrap_or(name);
    if !is_name(&local) {
        return Err(format!("`{local}` cannot be a name in `use`{}; give one with --as NAME", not_name_why(&local)));
    }
    if crate::stdlib::get(&local).is_some() {
        return Err(format!("`{local}` is the name of a standard module; give the package another name: --as NAME"));
    }
    let dep = Dep { local: local.clone(), src, want };
    let had = old_lock(&p.root)?;
    let mut deps: Vec<Dep> = p.m.deps.iter().filter(|d| d.local != local).cloned().collect();
    deps.push(dep.clone());
    let (lock, fetched) = lock_and_fetch(ctx, &p, &deps, How::Keep)?;
    write_whole(&p.root.join("fledge.toml"), edit_manifest(&p.text, &local, Some(&dep_line(&dep))).as_bytes())?;
    let id = &lock.root.iter().find(|r| r.0 == local).unwrap().2;
    let pk = lock.pkgs.iter().find(|x| x.id == *id).unwrap();
    let mut f = vec![("added", J::S(local.clone())), ("version", pk.version.map_or(J::Null, |v| J::S(v.to_string()))), ("hash", J::S(pk.hash.clone())), ("fetched", strs(&fetched))];
    if let Some(rev) = &pk.rev {
        f.push(("rev", J::S(rev.clone())));
    }
    if let Some(d) = &pk.path {
        f.push(("path", J::S(d.clone())));
    }
    if !pk.caps.is_empty() {
        f.push(("capabilities", strs(&pk.caps)));
    }
    // also of the packages that come with it
    let caps = new_caps(&lock, had.as_ref());
    if !caps.is_empty() {
        f.push(("new_capabilities", strs(&caps)));
        f.push(("all_capabilities", strs(&tree_caps(&lock))));
    }
    ok(&f);
    Ok(())
}

fn remove(ctx: &mut Ctx, args: &[String]) -> R<()> {
    let [name] = args else { return Err("usage: fledge remove NAME".into()) };
    let p = project(false)?;
    let had = old_lock(&p.root)?.unwrap_or_default();
    if !p.m.deps.iter().any(|d| d.local == *name) {
        return Err(format!("fledge.toml has no dependency `{name}`"));
    }
    let deps: Vec<Dep> = p.m.deps.iter().filter(|d| d.local != *name).cloned().collect();
    // the rest keep their locked versions: resolve again only from what fledge.toml asks
    ctx.offline = true;
    let res = lock_and_fetch(ctx, &p, &deps, How::Again);
    let res = match res {
        Err(_) => {
            ctx.offline = false;
            lock_and_fetch(ctx, &p, &deps, How::Again)
        }
        r => r,
    };
    let (lock, _) = res?;
    write_whole(&p.root.join("fledge.toml"), edit_manifest(&p.text, name, None).as_bytes())?;
    // vendored packages that nothing needs any more; other folders in deps/ are not ours
    for x in had.pkgs.iter().filter(|x| !lock.pkgs.iter().any(|y| y.id == x.id)) {
        let dir = vendored(&p.root, &x.id)?;
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
        }
    }
    ok(&[("removed", J::S(name.clone()))]);
    Ok(())
}

fn update(ctx: &mut Ctx, args: &[String]) -> R<()> {
    let p = project(false)?;
    let had = old_lock(&p.root)?;
    let mut deps = p.m.deps.clone();
    let mut text = p.text.clone();
    let mut changed = vec![];
    let mut r = Resolver::new(ctx, p.index.clone());
    for d in deps.iter_mut().filter(|d| args.is_empty() || args.contains(&d.local)) {
        if let Want::Min(v) = d.want {
            if let Some(n) = r.latest(&d.src, Some(v))? {
                if n > v {
                    d.want = Want::Min(n);
                    text = edit_manifest(&text, &d.local, Some(&dep_line(d)));
                    changed.push(format!("{} {v} -> {n}", d.local));
                }
            }
        }
    }
    if let Some(a) = args.iter().find(|a| !p.m.deps.iter().any(|d| d.local == **a)) {
        return Err(format!("fledge.toml has no dependency `{a}`"));
    }
    let (lock, fetched) = lock_and_fetch(ctx, &p, &deps, How::Update)?;
    write_whole(&p.root.join("fledge.toml"), text.as_bytes())?;
    let mut f = vec![("updated", strs(&changed)), ("fetched", strs(&fetched))];
    let caps = new_caps(&lock, had.as_ref());
    if !caps.is_empty() {
        f.push(("new_capabilities", strs(&caps)));
        f.push(("all_capabilities", strs(&tree_caps(&lock))));
    }
    ok(&f);
    Ok(())
}

fn fetch(ctx: &mut Ctx, locked: bool) -> R<()> {
    let p = project(false)?;
    let (lock, fetched) = if locked {
        let lock = old_lock(&p.root)?.ok_or("--locked: there is no fledge.lock")?;
        if !fits(&lock, &p.m.deps) {
            return Err("--locked: fledge.toml does not match fledge.lock; run `fledge fetch` without --locked".into());
        }
        fetch_files(ctx, &p, lock)?
    } else {
        lock_and_fetch(ctx, &p, &p.m.deps, How::Keep)?
    };
    ok(&[("packages", J::N(lock.pkgs.len() as f64)), ("fetched", strs(&fetched))]);
    Ok(())
}

fn vendor(ctx: &mut Ctx) -> R<()> {
    let p = project(false)?;
    ctx.vendoring = true;
    let (lock, _) = lock_and_fetch(ctx, &p, &p.m.deps, How::Keep)?;
    for pk in &lock.pkgs {
        let src = cache_dir(&pk.hash);
        let files = stored_files(&src)?;
        if tree_hash(&files) != pk.hash {
            return Err(format!("{}: the cache has other files than fledge.lock says; remove {} and fetch again", pk.name, src.display()));
        }
        replace_files(&vendored(&p.root, &pk.id)?, &files)?;
    }
    ok(&[("vendored", strs(&lock.pkgs.iter().map(|x| format!("deps/{}", x.id)).collect::<Vec<_>>()))]);
    Ok(())
}

/// The index entry of one version, as JSON (the shape of spec/packages.md).
fn entry(name: &str, m: &Manifest, hash: &str, git: Option<(&str, &str, &str)>) -> R<J> {
    let v = m.version.ok_or("fledge.toml has no [package] version")?;
    let mut deps = vec![];
    for d in &m.deps {
        match (&d.src, &d.want) {
            (Src::Index(n), Want::Min(dv)) if n == &d.local => deps.push((d.local.clone(), J::S(dv.to_string()))),
            _ => return Err(format!("dependency {}: a package in the index may depend only on index packages by version (`{} = \"1.0.0\"`)", d.local, d.local)),
        }
    }
    let mut o = vec![("version".to_string(), J::S(v.to_string()))];
    if let Some((g, t, r)) = git {
        o.push(("git".into(), J::S(g.into())));
        o.push(("tag".into(), J::S(t.into())));
        o.push(("rev".into(), J::S(r.into())));
    }
    o.push(("hash".into(), J::S(hash.into())));
    o.push(("deps".into(), J::O(deps)));
    if !m.caps.is_empty() {
        o.push(("capabilities".into(), strs(&m.caps)));
    }
    o.push(("yanked".into(), J::B(false)));
    let _ = name;
    Ok(J::O(o))
}

fn hash_cmd(ctx: &mut Ctx, args: &[String], path: Option<String>) -> R<()> {
    let a = args.first().map(String::as_str).unwrap_or(".");
    let (what, at) = split_at_ref(a);
    let dir = path.as_deref().map_or(Ok(String::new()), check_dir)?;
    if check_url(what).is_ok() && (at.is_some() || path.is_some() || !Path::new(what).is_dir()) {
        let r = at.unwrap_or("HEAD");
        let rev = ctx.rev(what, r)?;
        let files = ctx.files_at(what, &rev, &dir)?;
        let h = tree_hash(&files);
        let m = match ctx.manifest_at(what, &rev, &dir)? {
            Some(t) => Some(parse_manifest(&t, "fledge.toml")?),
            None => None,
        };
        let mut f = vec![("hash", J::S(h.clone())), ("rev", J::S(rev.clone())), ("files", J::N(files.len() as f64))];
        if let Some(m) = &m {
            f.push(("name", m.name.clone().map_or(J::Null, J::S)));
            if let Ok(e) = entry(m.name.as_deref().unwrap_or(""), m, &h, Some((what, r, &rev))) {
                f.push(("entry", e));
            }
        }
        ok(&f);
        return Ok(());
    }
    let files = dir_files(Path::new(what))?;
    ok(&[("hash", J::S(tree_hash(&files))), ("files", J::N(files.len() as f64))]);
    Ok(())
}

fn config(ctx: &mut Ctx, index: &str) -> R<J> {
    Ok(ctx.index_file(index, "config.json")?.unwrap_or(J::O(vec![])))
}

/// The registry of an index. The token goes there, so it must be on the host of the index.
fn api(ctx: &mut Ctx, index: &str) -> R<Option<String>> {
    let cfg = config(ctx, index)?;
    let Some(a) = cfg.get("api").str() else { return Ok(None) };
    let url = if a.contains("://") { a.trim_end_matches('/').to_string() } else { format!("{}{}", index, a.trim_matches('/')) };
    check_web(&url)?;
    let origin = |u: &str| u.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    if origin(&url) != origin(index) {
        return Err(refused(format!("the registry {} is not on the host of the index {index}; your token is not sent there", origin(&url))));
    }
    Ok(Some(url))
}

fn call_api(method: &str, url: &str, body: &J) -> R<J> {
    let token = std::env::var("FLEDGE_TOKEN").map_err(|_| "set FLEDGE_TOKEN to your registry token")?;
    let (c, b) = curl(method, url, Some(body.write().as_bytes()), Some(&token), MAX_INDEX)?.ok_or_else(|| format!("{url}: not found"))?;
    let j = J::parse(&String::from_utf8_lossy(&b)).unwrap_or(J::Null);
    if !(200..300).contains(&c) {
        return Err(format!("registry: HTTP {c}: {}", j.get("error").str().unwrap_or(&String::from_utf8_lossy(&b))));
    }
    Ok(j)
}

/// The package compiles, and all its files use only what `capabilities` declares: else it would not compile for those
/// who use it. Another file that does not compile (an example with packages of its own) is only a warning.
fn own_uses(ctx: &mut Ctx, p: &Project, name: &str, files: &[(String, Vec<u8>)]) -> R<()> {
    for (f, _) in files.iter().filter(|f| f.0.ends_with(".fdg")) {
        let path = p.root.join(f).to_string_lossy().into_owned();
        let mut src = crate::modules::Files::read(&path, HashMap::new())?;
        let errs = match src.front() {
            Ok(prog) => match crate::caps::undeclared_own(&src, &prog, name, &p.m.caps, cap_bits(&p.m.caps)) {
                e if e.is_empty() => src.certain(&prog),
                e => e,
            },
            Err(e) => e,
        };
        if let Some(e) = errs.first() {
            let m = format!("{}: {f}:{}: {}", e.code, e.span.line, e.msg);
            if e.code == "FDG0028" || *f == format!("{name}.fdg") {
                return Err(m);
            }
            ctx.warnings.push(format!("not checked, it does not compile: {m}"));
        }
    }
    Ok(())
}

fn publish(ctx: &mut Ctx, dry: bool) -> R<()> {
    let p = project(false)?;
    let name = p.m.name.clone().ok_or("fledge.toml has no [package] name")?;
    if !is_name(&name) {
        return Err(format!("`{name}` is not a package name{}: lower-case letters, digits and _, starting with a letter", not_name_why(&name)));
    }
    if !p.root.join(format!("{name}.fdg")).is_file() {
        return Err(format!("a package needs {name}.fdg at its top: `use {name}` loads it"));
    }
    let files = dir_files(&p.root)?;
    // in a git repository only what git has: no ignored files, which may hold secrets
    let tracked: HashSet<String> = project_git(&p.root, &["ls-files", "-z"])
        .map_err(|e| format!("publish takes only the files that git tracks, so that ignored ones such as .env stay here; {} must be in a git repository ({e})", p.root.display()))?
        .split('\0')
        .map(String::from)
        .collect();
    let files: Vec<_> = files.into_iter().filter(|f| f.0 != "fledge.lock" && tracked.contains(&f.0)).collect();
    own_uses(ctx, &p, &name, &files)?;
    let h = tree_hash(&files);
    let api = if dry { None } else { api(ctx, &p.index)? };
    let Some(api) = api else {
        // a git index: publishing is a pull request with this entry; the package must be a tagged commit
        let git = project_git(&p.root, &["remote", "get-url", "origin"]).ok();
        let tag = project_git(&p.root, &["describe", "--exact-match", "--tags", "HEAD"]).ok();
        let rev = project_git(&p.root, &["rev-parse", "HEAD"]).ok();
        let gr = match (&git, &tag, &rev) {
            (Some(g), Some(t), Some(r)) => Some((g.as_str(), t.as_str(), r.as_str())),
            _ => None,
        };
        if let Some((g, ..)) = gr {
            check_url(g)?; // the entry is public: no password in it
        }
        let e = entry(&name, &p.m, &h, gr)?;
        let mut f = vec![("name", J::S(name.clone())), ("entry", e)];
        if gr.is_none() {
            f.push(("note", J::S("tag this commit and push it to a public git repository; the entry then has git, tag and rev".into())));
        }
        f.push(("next", J::S(format!("add the entry to packages/{name}.json of the index in a pull request; the index checks it"))));
        ok(&f);
        return Ok(());
    };
    let body = J::O(vec![
        ("name".into(), J::S(name.clone())),
        ("entry".into(), entry(&name, &p.m, &h, None)?),
        ("files".into(), J::O(files.iter().map(|(k, v)| (k.clone(), J::S(base64(v)))).collect())),
    ]);
    let r = call_api("POST", &format!("{api}/publish"), &body)?;
    ok(&[("published", J::S(format!("{name} {}", p.m.version.unwrap()))), ("hash", J::S(h)), ("registry", r)]);
    Ok(())
}

fn yank(ctx: &mut Ctx, args: &[String], undo: bool) -> R<()> {
    let [a] = args else { return Err("usage: fledge yank NAME@VERSION [--undo]".into()) };
    let (n, v) = split_at_ref(a);
    let v = v.and_then(V::parse).ok_or("usage: fledge yank NAME@VERSION [--undo]")?;
    let index = any_index()?;
    let Some(api) = api(ctx, &index)? else {
        return Err(format!("this index has no registry API; yanking is a pull request that sets \"yanked\": true for {v} in packages/{n}.json"));
    };
    let body = J::O(vec![("name".into(), J::S(n.into())), ("version".into(), J::S(v.to_string())), ("yanked".into(), J::B(!undo))]);
    call_api("POST", &format!("{api}/yank"), &body)?;
    ok(&[("yanked", J::B(!undo)), ("package", J::S(format!("{n} {v}")))]);
    Ok(())
}

fn search(ctx: &mut Ctx, args: &[String]) -> R<()> {
    let q = args.join(" ").to_lowercase();
    let index = any_index()?;
    let cfg = config(ctx, &index)?;
    // search.json: [{name, description, version}], made by the index (its site) or served by a registry
    let list = match cfg.get("search").str() {
        Some(s) => {
            let url = if s.contains("://") { s.to_string() } else { format!("{index}{}", s.trim_start_matches('/')) };
            no_local(index_place(&index)?, check_web(&url)?, "`search` of the index")?;
            let (c, b) = get(&url, MAX_INDEX)?.ok_or_else(|| format!("{url}: not found"))?;
            if c != 0 && !(200..300).contains(&c) {
                return Err(format!("{url}: HTTP {c}"));
            }
            J::parse(&String::from_utf8_lossy(&b))?
        }
        None => ctx.index_file(&index, "search.json")?.ok_or("this index offers no search.json")?,
    };
    let hits: Vec<J> = list.arr().iter().filter(|e| q.is_empty() || e.get("name").str().is_some_and(|n| n.contains(&q)) || e.get("description").str().is_some_and(|d| d.to_lowercase().contains(&q))).cloned().collect();
    ok(&[("packages", J::A(hits))]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(&[b'a'; 1000])), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }
    #[test]
    fn b64() {
        for s in ["", "h", "hi", "hi!", "hello world"] {
            assert_eq!(from_base64(&base64(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64(b"hi"), "aGk=");
    }
    #[test]
    fn json() {
        let j = J::parse(r#"{"a":[1,"x\né",true,null],"b":{}}"#).unwrap();
        assert_eq!(j.get("a").arr()[1].str(), Some("x\né"));
        assert_eq!(J::parse(&j.write()).unwrap(), j);
    }
    #[test]
    fn manifest() {
        let m = parse_manifest("[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\ngeom = \"1.2.0\" # c\nv = { git = \"https://x/v.git\", tag = \"t1\" }\n", "f").unwrap();
        assert_eq!(m.deps.len(), 2);
        assert_eq!(m.deps[0].want, Want::Min(V(1, 2, 0)));
        assert_eq!(m.deps[1].want, Want::Ref("t1".into()));
        let t = edit_manifest("[package]\nname = \"a\"\n\n[dependencies]\nx = \"1.0.0\"\n\n[registry]\nindex = \"y\"\n", "z", Some("z = \"2.0.0\""));
        assert!(t.contains("x = \"1.0.0\"\nz = \"2.0.0\"\n\n[registry]"));
        assert!(!edit_manifest(&t, "x", None).contains("\nx ="));
    }
    #[test]
    fn versions() {
        assert_eq!(V::parse("v1.2.3"), Some(V(1, 2, 3)));
        assert_eq!(V::parse("1.2"), None);
        assert_eq!(V::parse("01.2.3"), None);
        assert_ne!(V(0, 1, 0).compat(), V(0, 2, 0).compat());
        assert_eq!(V(1, 1, 0).compat(), V(1, 9, 0).compat());
        assert_eq!(split_at_ref("git@github.com:a/b.git"), ("git@github.com:a/b.git", None));
        assert_eq!(split_at_ref("git@github.com:a/b.git@v1.0.0"), ("git@github.com:a/b.git", Some("v1.0.0")));
        assert_eq!(split_at_ref("/tmp/x@abc"), ("/tmp/x", Some("abc")));
    }
}

#[cfg(test)]
mod rev2_package_safety_tests {
    use super::*;
    #[test]
    fn rejects_duplicate_json_keys() {
        assert!(J::parse(r#"{"name":"a","name":"b"}"#).is_err());
        assert!(J::parse(r#"{"name":"a","nested":{"name":"b"}}"#).is_ok());
    }
    #[test]
    fn publication_preserves_existing_tree() {
        let root = std::env::temp_dir().join(format!("fledge-publish-test-{}-{:?}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let dir = root.join("pkg");
        let first = vec![("a".to_string(), vec![1])];
        let second = vec![("a".to_string(), vec![2])];
        write_files(&dir, &first).unwrap();
        write_files(&dir, &first).unwrap();
        assert!(write_files(&dir, &second).is_err());
        assert_eq!(dir_files(&dir).unwrap(), first);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_duplicate_toml_metadata() {
        for input in ["x = 1\nx = 2", "[root]\n[root]", "x = { a = 1, a = 2 }"] {
            assert!(Toml::parse(input, "test").is_err(), "{input}");
        }
        assert!(Toml::parse("[[package]]\nid = 1\n[[package]]\nid = 2", "test").is_ok());
    }
    #[test]
    fn rejects_invalid_hashes() {
        assert!(valid_hash(&format!("sha256-{}", "a".repeat(64))));
        for h in ["", "sha256-../../outside", "sha256-abc", "sha256-AAAAAAAA"] {
            assert!(!valid_hash(h));
        }
    }
    #[test]
    fn rejects_tree_collisions() {
        for paths in [vec!["A/x", "a/y"], vec!["a", "a/b"], vec!["a", "a"], vec!["a/X", "a/x"]] {
            assert!(check_tree_paths(paths).is_err());
        }
        assert!(check_tree_paths(["a/x", "a/y", "b/z"]).is_ok());
        for (a, b) in [("\u{e9}", "e\u{301}"), ("\u{c9}", "e\u{301}"), ("\u{df}", "SS"), ("\u{df}", "\u{1e9e}"), ("\u{17f}", "s"), ("\u{fb01}", "fi"),
            ("\u{130}", "i\u{307}"), ("\u{131}", "i"), ("\u{3c2}", "\u{3a3}"), ("\u{212a}", "k"), ("\u{212b}", "\u{e5}"), ("\u{2126}", "\u{3c9}"),
            ("\u{d55c}", "\u{1112}\u{1161}\u{11ab}"), ("\u{ac00}", "\u{1100}\u{1161}"), ("a\u{301}\u{323}", "a\u{323}\u{301}"),
            ("\u{1fb3}", "\u{3b1}\u{345}"), ("\u{1fb4}", "\u{3b1}\u{345}\u{301}"), ("\u{1fbc}", "\u{3b1}\u{3b9}"), ("a\u{200d}b", "ab"), ("a\u{fe0f}", "a")] {
            for pair in [[a, b], [b, a]] {
                assert!(check_tree_paths(pair).is_err(), "{pair:?}");
                assert!(check_tree_paths([format!("{}/x", pair[0]), format!("{}/y", pair[1])].iter().map(|s| s.as_str())).is_err(), "folders {pair:?}");
            }
        }
        assert!(check_tree_paths(["\u{e9}", "e", "\u{e8}", "\u{444}", "\u{4e2d}\u{6587}", "\u{d55c}", "\u{d55d}", "\u{1f600}"]).is_ok());
        assert!(check_tree_paths([".g\u{200c}it/config"]).is_err());
        assert!(check_tree_paths(["\u{378}"]).is_err());
    }
    #[test]
    fn rejects_nonportable_paths() {
        for p in ["../x", "/x", "C:/x", "x:stream", "a/CON.txt", "a/LPT1", "a/COM¹", "a/.git/config", "a/trailing.", "a/trailing ", "a//b", "a\\b", "a\rb"] {
            assert!(check_path(p).is_err(), "{p:?}");
        }
        for p in ["src/main.fdg", "docs/read me.md", "assets/é.png"] {
            assert!(check_path(p).is_ok(), "{p:?}");
        }
    }

    #[test]
    fn links_stay_in_the_package() {
        assert_eq!(inside("geom.fdg", "c/in.c").as_deref(), Some("c/in.c"));
        assert_eq!(inside("a/b/x.fdg", "../c/./in.c").as_deref(), Some("a/c/in.c"));
        assert_eq!(inside("a/x.fdg", "../in.js").as_deref(), Some("in.js"));
        for n in [
            "../in.c", "a/../../in.c", "/etc/x.c", "//host/share/x.c", "///x.c", r"\\host\share\x.c", r"\\?\C:\x.c", r"\\.\C:\x.c", "//?/C:/x.c", "//./C:/x.c",
            r"/\host/x.c", r"\/host/x.c", "C:/x.c", r"C:\x.c", "C:x.c", r"c\in.c", r"a/..\..\x.c", "nul.c", "c/CON.js", "COM1.x.c", "lpt\u{b9}.c", "aux .c", "in.c:s.c", "in.c::$DATA.c",
            "c./x.c", "c /x.c", "a//x.c", ".git/x.c", "", ".", "..",
        ] {
            assert_eq!(inside("x.fdg", n), None, "{n}");
        }
    }

    #[test]
    fn addresses_of_shares_are_refused() {
        for u in [
            "//host/share/x", "file:////host/share/x", "FILE:////host/x", r"\\host\share", r"/\host/share", r"\/host/share", r"file:///\host/x", "file:///%5Chost/x", "file:///%5c%5chost/x",
            "file:///%2Fhost/x", "file://host/share/x", r"\\?\C:\x", r"\\.\C:\x", "//?/C:/x", "//./pipe/x", "C:x", r"C:\x",
        ] {
            assert!(place(u).is_err(), "{u}");
        }
        for u in ["/src/x", "./x", "../x", "file:///src/x"] {
            assert!(matches!(place(u), Ok(Place::Local)), "{u}");
        }
        assert!(index_base("//host/index").is_err());
        assert!(index_base("/index").is_ok());
    }
}

#[test]
fn not_name_reasons() {
    assert_eq!(not_name_why("Json"), " (names are in lower case: `json`)");
    assert_eq!(not_name_why("\u{458}son"), " (`\u{458}` is U+0458: a name has only the letters a-z, digits and _)");
    assert!(not_name_why("\u{ff4a}son").contains("U+FF4A"));
    assert!(not_name_why("je\u{301}").contains("U+0301"));
    assert_eq!(not_name_why("9x"), "");
    assert_eq!(not_name_why("Con"), ""); // a device name stays no name in lower case too
    assert!(!is_name("con") && !is_name("Json") && !is_name("j\u{131}son"));
}
