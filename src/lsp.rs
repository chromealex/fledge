//! `fledge lsp`: a language server over standard input and output (spec/editors.md).
//! Diagnostics come from the checker of `fledge check`, code actions from the fixes of `fledge fix`,
//! formatting from `fledge fmt`. Hover, definition, symbols and completion use the checked program.
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::modules::Files;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};

// ---------------------------------------------------------------- JSON

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}
impl J {
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(v) => v.iter().find(|x| x.0 == k).map_or(&J::Null, |x| &x.1),
            _ => &J::Null,
        }
    }
    /// `a.b.c`
    pub fn at(&self, path: &str) -> &J {
        path.split('.').fold(self, |j, k| j.get(k))
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[J] {
        match self {
            J::Arr(v) => v,
            _ => &[],
        }
    }
    pub fn write(&self, o: &mut String) {
        match self {
            J::Null => o.push_str("null"),
            J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            J::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => o.push_str(&(*n as i64).to_string()),
            J::Num(n) => o.push_str(&n.to_string()),
            J::Str(s) => o.push_str(&crate::diag::esc(s)),
            J::Arr(v) => {
                o.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    x.write(o);
                }
                o.push(']');
            }
            J::Obj(v) => {
                o.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    o.push_str(&crate::diag::esc(k));
                    o.push(':');
                    x.write(o);
                }
                o.push('}');
            }
        }
    }
}
impl std::fmt::Display for J {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut s = String::new();
        self.write(&mut s);
        f.write_str(&s)
    }
}
pub fn obj(v: Vec<(&str, J)>) -> J {
    J::Obj(v.into_iter().map(|(k, x)| (k.to_string(), x)).collect())
}
pub fn s(x: impl Into<String>) -> J {
    J::Str(x.into())
}
fn n(x: usize) -> J {
    J::Num(x as f64)
}

/// Parse JSON text.
pub fn parse(t: &str) -> Result<J, String> {
    let b = t.as_bytes();
    let mut i = 0;
    let v = value(b, &mut i, 0)?;
    ws(b, &mut i);
    if i != b.len() {
        return Err(format!("text after the JSON value at {i}"));
    }
    Ok(v)
}
fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b" \t\r\n".contains(&b[*i]) {
        *i += 1;
    }
}
fn value(b: &[u8], i: &mut usize, depth: usize) -> Result<J, String> {
    if depth > 200 {
        return Err("JSON nested too deep".into());
    }
    ws(b, i);
    let Some(&c) = b.get(*i) else { return Err("unexpected end of JSON".into()) };
    let lit = |i: &mut usize, w: &str, v: J| {
        if b[*i..].starts_with(w.as_bytes()) {
            *i += w.len();
            Ok(v)
        } else {
            Err(format!("bad JSON at {i}"))
        }
    };
    match c {
        b'n' => lit(i, "null", J::Null),
        b't' => lit(i, "true", J::Bool(true)),
        b'f' => lit(i, "false", J::Bool(false)),
        b'"' => Ok(J::Str(string(b, i)?)),
        b'[' => {
            *i += 1;
            let mut v = vec![];
            ws(b, i);
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Ok(J::Arr(v));
            }
            loop {
                v.push(value(b, i, depth + 1)?);
                ws(b, i);
                match b.get(*i) {
                    Some(b',') => *i += 1,
                    Some(b']') => {
                        *i += 1;
                        return Ok(J::Arr(v));
                    }
                    _ => return Err(format!("expected , or ] at {i}")),
                }
            }
        }
        b'{' => {
            *i += 1;
            let mut v = vec![];
            ws(b, i);
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Ok(J::Obj(v));
            }
            loop {
                ws(b, i);
                if b.get(*i) != Some(&b'"') {
                    return Err(format!("expected a key at {i}"));
                }
                let k = string(b, i)?;
                ws(b, i);
                if b.get(*i) != Some(&b':') {
                    return Err(format!("expected : at {i}"));
                }
                *i += 1;
                v.push((k, value(b, i, depth + 1)?));
                ws(b, i);
                match b.get(*i) {
                    Some(b',') => *i += 1,
                    Some(b'}') => {
                        *i += 1;
                        return Ok(J::Obj(v));
                    }
                    _ => return Err(format!("expected , or }} at {i}")),
                }
            }
        }
        _ => {
            let st = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || b"+-.eE".contains(&b[*i])) {
                *i += 1;
            }
            std::str::from_utf8(&b[st..*i]).ok().and_then(|x| x.parse().ok()).map(J::Num).ok_or_else(|| format!("bad JSON at {st}"))
        }
    }
}
fn string(b: &[u8], i: &mut usize) -> Result<String, String> {
    *i += 1;
    let mut o: Vec<u8> = vec![];
    let hex = |i: usize| std::str::from_utf8(b.get(i..i + 4).unwrap_or(b"")).ok().and_then(|h| u32::from_str_radix(h, 16).ok());
    while let Some(&c) = b.get(*i) {
        *i += 1;
        match c {
            b'"' => return String::from_utf8(o).map_err(|_| "JSON text is not UTF-8".into()),
            b'\\' => {
                let e = *b.get(*i).ok_or("unexpected end of JSON")?;
                *i += 1;
                let ch = match e {
                    b'n' => '\n',
                    b't' => '\t',
                    b'r' => '\r',
                    b'b' => '\u{8}',
                    b'f' => '\u{c}',
                    b'u' => {
                        let mut u = hex(*i).ok_or("bad \\u escape")?;
                        *i += 4;
                        // a surrogate pair
                        if (0xD800..0xDC00).contains(&u) && b.get(*i..*i + 2) == Some(b"\\u") {
                            if let Some(lo @ 0xDC00..0xE000) = hex(*i + 2) {
                                u = 0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00);
                                *i += 6;
                            }
                        }
                        char::from_u32(u).unwrap_or('\u{fffd}')
                    }
                    c => c as char,
                };
                let mut buf = [0; 4];
                o.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            c => o.push(c),
        }
    }
    Err("unterminated JSON string".into())
}

// ---------------------------------------------------------------- positions and paths

/// Lines of a text, for LSP positions: a line and a column in UTF-16 units.
pub struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}
impl<'a> Lines<'a> {
    pub fn new(text: &'a str) -> Lines<'a> {
        let mut starts = vec![0];
        starts.extend(text.bytes().enumerate().filter(|x| x.1 == b'\n').map(|x| x.0 + 1));
        Lines { text, starts }
    }
    pub fn pos(&self, off: usize) -> J {
        let off = off.min(self.text.len());
        let line = self.starts.partition_point(|&s| s <= off) - 1;
        let st = self.starts[line];
        let col: usize = self.text.get(st..off).map_or(off - st, |t| t.chars().map(char::len_utf16).sum());
        obj(vec![("line", n(line)), ("character", n(col))])
    }
    pub fn range(&self, s: usize, e: usize) -> J {
        obj(vec![("start", self.pos(s)), ("end", self.pos(e.max(s)))])
    }
    pub fn off(&self, p: &J) -> usize {
        let line = p.get("line").num().unwrap_or(0.0) as usize;
        let Some(&st) = self.starts.get(line) else { return self.text.len() };
        let end = self.starts.get(line + 1).map_or(self.text.len(), |e| e - 1);
        let mut col = p.get("character").num().unwrap_or(0.0) as usize;
        for (k, c) in self.text[st..end].char_indices() {
            if col == 0 {
                return st + k;
            }
            col = col.saturating_sub(c.len_utf16());
        }
        end
    }
}

/// `file:///a/b%20c.fdg` to `/a/b c.fdg`; on Windows `file:///C:/x` to `C:/x`.
pub fn uri_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let b = rest.as_bytes();
    let mut o = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    let p = String::from_utf8(o).ok()?;
    let mut p = p.strip_prefix("localhost").unwrap_or(&p).to_string();
    let w = p.as_bytes();
    if w.len() > 2 && w[0] == b'/' && w[2] == b':' && w[1].is_ascii_alphabetic() {
        p.remove(0);
    }
    if cfg!(windows) {
        // one name per file, as the modules know it: C:/a/b.fdg (VS Code sends c%3A, some clients backslashes)
        p = p.replace('\\', "/");
        let w = p.as_bytes();
        if w.len() > 1 && w[1] == b':' && w[0].is_ascii_lowercase() {
            let d = (w[0] as char).to_ascii_uppercase().to_string();
            p.replace_range(0..1, &d);
        }
    }
    Some(p)
}
pub fn path_uri(p: &str) -> String {
    let p = p.replace('\\', "/");
    let mut o = String::from("file://");
    if !p.starts_with('/') {
        o.push('/');
    }
    for c in p.bytes() {
        if c.is_ascii_alphanumeric() || b"/-._~:".contains(&c) {
            o.push(c as char);
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    o
}

// ---------------------------------------------------------------- analysis

/// What a place of the source is.
#[derive(Clone, Debug)]
enum What {
    /// a local variable or parameter is made here: function (in `Analysis::funcs`), local id
    Decl(usize, usize),
    /// a local variable is used here
    Local(usize, usize),
    /// struct and field
    Field(usize, usize),
    /// a function of the program
    Call(usize),
    Builtin(String),
    Variant(usize, usize),
    /// a function, type or constant: its file and name
    Item(usize, String),
    /// any other expression
    Expr,
}
#[derive(Clone, Debug)]
struct Pt {
    sp: Span,
    what: What,
    ty: Ty,
}

/// One check of a document, with what hover, definition and completion need.
pub struct Analysis {
    files: Files,
    prog: Prog,
    pts: Vec<Pt>,
}

impl Analysis {
    pub fn new(path: &str, changed: &HashMap<String, String>) -> Option<Analysis> {
        let files = Files::read(path, changed.clone()).ok()?;
        let (prog, used) = files.analyse();
        let mut a = Analysis { files, prog, pts: vec![] };
        let mut pts = vec![];
        for (sp, home, name) in used {
            if sp.s == sp.e {
                continue; // the `next` and `stop` of a loop over a stream
            }
            pts.push(Pt { sp, what: What::Item(home, name), ty: Ty::Void });
        }
        // the items themselves, where they are defined
        for (sp, _) in a.items() {
            let name = a.files.src[sp.s..sp.e].to_string();
            pts.push(Pt { sp, what: What::Item(a.files.at(sp.s), name), ty: Ty::Void });
        }
        let funcs: Vec<&Func> = a.funcs().collect();
        for (k, f) in funcs.iter().enumerate() {
            let mut w = Walk { k, f, pts: &mut pts, prog: &a.prog };
            for (i, p) in f.params.iter().enumerate() {
                w.decl(p.1, i);
            }
            w.stmts(&f.body);
        }
        a.pts = pts;
        Some(a)
    }
    /// All functions with bodies: instances of generics last, so that the generic as written comes first.
    fn funcs(&self) -> impl Iterator<Item = &Func> {
        let p = &self.prog;
        p.funcs.iter().filter(|f| !f.name.contains('[')).chain(p.gfuncs.iter().map(|g| &g.1)).chain(p.funcs.iter().filter(|f| f.name.contains('[')))
    }
    /// The places of the names of all functions, types and constants, and their kind for LSP.
    fn items(&self) -> Vec<(Span, u8)> {
        let p = &self.prog;
        let mut v: Vec<(Span, u8)> = vec![];
        v.extend(p.funcs.iter().filter(|f| !f.is_test && !f.name.contains('[') && f.sp != Span::default()).map(|f| (f.sp, 12)));
        v.extend(p.gfuncs.iter().map(|f| (f.1.sp, 12)));
        v.extend(p.structs.iter().filter(|s| !s.name.contains('[')).map(|s| (s.sp, 23)));
        v.extend(p.gstructs.iter().map(|s| (s.1.sp, 23)));
        v.extend(p.enums.iter().filter(|e| !e.name.is_empty()).map(|e| (e.sp, 10)));
        v.extend(p.consts.iter().map(|c| (c.sp, 14)));
        v.retain(|x| x.0.e > x.0.s && x.0.e <= self.files.src.len());
        v.sort_by_key(|x| x.0.s);
        v.dedup_by_key(|x| x.0.s);
        v
    }
    fn find_item(&self, home: usize, name: &str) -> Option<Span> {
        self.items().into_iter().map(|x| x.0).find(|sp| self.files.at(sp.s) == home && &self.files.src[sp.s..sp.e] == name)
    }
    fn text(&self, k: usize) -> &str {
        let f = &self.files.all[k];
        &self.files.src[f.base..f.end]
    }
    /// The place of the main file at this offset of its text.
    fn at(&self, off: usize) -> Option<&Pt> {
        let off = off + self.files.all[0].base;
        let rank = |p: &Pt| matches!(p.what, What::Expr) as usize;
        // the shortest; of equal ones the innermost, which was found last
        let all = self.pts.iter().enumerate().filter(|(_, p)| p.sp.s <= off && off <= p.sp.e && p.sp.e > p.sp.s);
        all.min_by_key(|(i, p)| (p.sp.e - p.sp.s, rank(p), std::cmp::Reverse(*i))).map(|x| x.1)
    }
    /// Where something is defined: file and span.
    fn target(&self, p: &Pt) -> Option<Span> {
        let sp = match &p.what {
            What::Decl(..) => p.sp,
            What::Local(f, id) => self.pts.iter().find(|q| matches!(q.what, What::Decl(g, i) if g == *f && i == *id))?.sp,
            What::Field(st, i) => self.prog.structs.get(*st)?.fields.get(*i)?.1,
            What::Call(i) => self.prog.funcs.get(*i)?.sp,
            What::Variant(e, v) => self.prog.enums.get(*e)?.variants.get(*v)?.sp,
            What::Item(home, name) => self.find_item(*home, name)?,
            What::Builtin(_) | What::Expr => return None,
        };
        (sp != Span::default()).then_some(sp)
    }
    fn name(&self, t: &Ty) -> String {
        ty_name(&self.prog, t)
    }
    /// The lines that define the item named at `sp`, with the comment above it.
    fn header(&self, sp: Span, whole: bool) -> String {
        let k = self.files.at(sp.s);
        let f = &self.files.all[k];
        let text = self.text(k);
        let at = sp.s - f.base;
        let st = text[..at].rfind('\n').map_or(0, |i| i + 1);
        // the comment lines right above
        let mut doc = vec![];
        for l in text[..st].lines().rev() {
            match l.trim().strip_prefix("//") {
                Some(c) => doc.push(c.trim().to_string()),
                None => break,
            }
        }
        doc.reverse();
        let mut code = String::new();
        for (i, l) in text[st..].lines().enumerate() {
            code += l.trim_end();
            code.push('\n');
            let open = code.matches('{').count() as isize - code.matches('}').count() as isize;
            if !whole || open <= 0 || i >= 24 {
                break;
            }
        }
        let mut code = code.trim().to_string();
        if !whole || code.matches('{').count() > code.matches('}').count() {
            code = code.trim_end_matches('{').trim_end().to_string();
        }
        let mut o = format!("```fledge\n{code}\n```");
        if !doc.is_empty() {
            o += &format!("\n\n{}", doc.join("\n"));
        }
        if k > 0 {
            o += &format!("\n\n{}", f.shown);
        }
        o
    }
    /// What stands at this offset of the main file, for `fledge query type` (src/query.rs): its kind, place and text,
    /// its type if it has one, a header for a function or type, and where it is defined (file, offset, whether standard).
    #[allow(clippy::type_complexity)]
    pub fn describe(&self, off: usize) -> Option<(&'static str, Span, Option<String>, Option<String>, Option<(String, usize, bool)>)> {
        let p = self.at(off)?;
        let kind = match &p.what {
            What::Decl(..) | What::Local(..) => "local",
            What::Field(..) => "field",
            What::Call(_) => "call",
            What::Builtin(_) => "builtin",
            What::Variant(..) => "variant",
            What::Item(..) => "item",
            What::Expr => "expr",
        };
        // a variable of the module is a field of one struct inside the compiler
        let word = &self.files.src[p.sp.s..p.sp.e];
        if matches!(&p.what, What::Builtin(_)) && self.name(&p.ty) == crate::ast::GLOBALS {
            let g = self.prog.structs.iter().find(|s| s.name == crate::ast::GLOBALS)?;
            let i = g.fields.iter().position(|f| f.0 == word)?;
            let ty = g.tys.get(i).map(|t| self.name(t));
            let def = self.prog.globals.iter().find(|x| x.name == word).map(|x| x.sp).filter(|sp| *sp != Span::default()).map(|sp| {
                let k = self.files.at(sp.s);
                let f = &self.files.all[k];
                (f.shown.clone(), sp.s - f.base, f.std)
            });
            let base = self.files.all[0].base;
            return Some(("var", Span { s: p.sp.s - base, e: p.sp.e - base, line: p.sp.line }, ty, None, def));
        }
        let ty = match &p.what {
            What::Field(st, i) if p.ty == Ty::Void => self.prog.structs.get(*st).and_then(|s| s.tys.get(*i)).map(|t| self.name(t)),
            What::Item(..) | What::Variant(..) => None,
            _ if p.ty == Ty::Void => None,
            _ => Some(self.name(&p.ty)),
        };
        let def = self.target(p);
        let head = match &p.what {
            What::Call(_) | What::Item(..) | What::Variant(..) => def.map(|d| {
                let h = self.header(d, false);
                h.trim_start_matches("```fledge\n").split("\n```").next().unwrap_or("").to_string()
            }),
            _ => None,
        };
        let def = def.map(|sp| {
            let k = self.files.at(sp.s);
            let f = &self.files.all[k];
            (if f.std { format!("<std>/{}", f.path) } else { f.shown.clone() }, sp.s - f.base, f.std)
        });
        let base = self.files.all[0].base;
        Some((kind, Span { s: p.sp.s - base, e: p.sp.e - base, line: p.sp.line }, ty, head, def))
    }
    fn hover(&self, off: usize) -> Option<(String, Span)> {
        let p = self.at(off)?;
        let src = &self.files.src;
        let word = &src[p.sp.s..p.sp.e];
        let code = |c: String| format!("```fledge\n{c}\n```");
        let md = match &p.what {
            What::Decl(..) | What::Local(..) => code(format!("{word}: {}", self.name(&p.ty))),
            What::Field(st, i) => {
                let s = &self.prog.structs[*st];
                let field = s.fields.get(*i)?; // none: the program has errors and names a field that is not there
                let t = if p.ty == Ty::Void { s.tys.get(*i).cloned().unwrap_or_default() } else { p.ty.clone() };
                code(format!("{}.{}: {}", crate::ast::own_name(&s.name), field.0, self.name(&t)))
            }
            What::Builtin(b) => code(format!("{b}(...) -> {}", self.name(&p.ty))) + "\n\nbuilt-in function",
            What::Call(_) | What::Variant(..) | What::Item(..) => {
                let def = self.target(p)?;
                let whole = self.items().iter().any(|x| x.0.s == def.s && matches!(x.1, 10 | 23));
                let mut h = self.header(def, whole);
                if matches!(p.what, What::Call(_)) && p.ty != Ty::Void {
                    h += &format!("\n\ngives `{}` here", self.name(&p.ty));
                }
                h
            }
            What::Expr => code(self.name(&p.ty)),
        };
        Some((md, p.sp))
    }
    /// Range of each item of the main file, from its first line to its closing brace.
    fn ranges(&self) -> Vec<(Span, usize, usize)> {
        let text = self.text(0);
        let base = self.files.all[0].base;
        let toks = crate::lexer::lex_from(text, if text.starts_with("#!") { text.find('\n').unwrap_or(0) } else { 0 }, 1).unwrap_or_default();
        let mut out = vec![];
        for (sp, _) in self.items().into_iter().filter(|x| self.files.at(x.0.s) == 0) {
            let at = sp.s - base;
            let st = text[..at].rfind('\n').map_or(0, |i| i + 1);
            let mut end = text[at..].find('\n').map_or(text.len(), |i| at + i);
            if let Some(k) = toks.iter().position(|t| t.sp.s == at) {
                // the first `{` outside brackets, not that of a map type after `->`, before the next item
                let mut depth = 0i32;
                let mut j = k + 1;
                while j < toks.len() {
                    match &toks[j].t {
                        crate::lexer::T::P("(" | "[") => depth += 1,
                        crate::lexer::T::P(")" | "]") => depth -= 1,
                        crate::lexer::T::P("{") if depth == 0 && !matches!(toks[j - 1].t, crate::lexer::T::P("->" | ":")) => break,
                        crate::lexer::T::P("{") => depth += 1,
                        crate::lexer::T::P("}") => depth -= 1,
                        _ => {}
                    }
                    if toks[j].nl && depth <= 0 {
                        j = toks.len();
                        break;
                    }
                    j += 1;
                }
                let mut open = 0;
                while j < toks.len() {
                    match &toks[j].t {
                        crate::lexer::T::P("{") => open += 1,
                        crate::lexer::T::P("}") => {
                            open -= 1;
                            if open == 0 {
                                end = toks[j].sp.e;
                                break;
                            }
                        }
                        crate::lexer::T::Eof => break,
                        _ => {}
                    }
                    j += 1;
                }
            }
            out.push((sp, st, end.max(sp.e - base)));
        }
        out
    }
    fn symbols(&self) -> J {
        let lines = Lines::new(self.text(0));
        let base = self.files.all[0].base;
        let kinds: HashMap<usize, u8> = self.items().into_iter().map(|x| (x.0.s, x.1)).collect();
        let sym = |name: &str, kind: u8, sp: Span, full: (usize, usize), kids: Vec<J>| {
            obj(vec![
                ("name", s(name)),
                ("kind", n(kind as usize)),
                ("range", lines.range(full.0, full.1)),
                ("selectionRange", lines.range(sp.s - base, sp.e - base)),
                ("children", J::Arr(kids)),
            ])
        };
        let mut out = vec![];
        for (sp, st, end) in self.ranges() {
            let name = &self.files.src[sp.s..sp.e];
            let kind = kinds[&sp.s];
            let inside = |x: Span| x.s >= base + st && x.e <= base + end && x != Span::default();
            let mut kids = vec![];
            if kind == 23 {
                let fields = self.prog.structs.iter().map(|s| (s.sp, &s.fields)).chain(self.prog.gstructs.iter().map(|s| (s.1.sp, &s.1.fields)));
                if let Some((_, fs)) = fields.into_iter().find(|x| x.0.s == sp.s) {
                    kids = fs.iter().filter(|f| inside(f.1)).map(|f| sym(&f.0, 8, f.1, (f.1.s - base, f.1.e - base), vec![])).collect();
                }
            } else if kind == 10 {
                if let Some(e) = self.prog.enums.iter().find(|e| e.sp.s == sp.s) {
                    kids = e.variants.iter().filter(|v| inside(v.sp)).map(|v| sym(&v.name, 22, v.sp, (v.sp.s - base, v.sp.e - base), vec![])).collect();
                }
            }
            out.push(sym(name, kind, sp, (st, end), kids));
        }
        // tests, by their names
        for f in self.prog.funcs.iter().filter(|f| f.is_test && self.files.at(f.sp.s) == 0 && f.sp.e > f.sp.s) {
            out.push(sym(&self.files.src[f.sp.s..f.sp.e], 12, f.sp, (f.sp.s - base, f.sp.e - base), vec![]));
        }
        J::Arr(out)
    }
    /// Names for completion at `off` of the main file, `before` being the text of the line up to there.
    /// A function of a standard module, with its name at `sp`, that programs cannot use.
    fn own_to_std(&self, sp: Span) -> bool {
        let home = &self.files.all[self.files.at(sp.s)];
        home.std
            && self.prog.funcs.iter().find(|f| f.sp == sp).is_some_and(|f| {
                let types: Vec<Ty> = f.locals.iter().take(f.nparams).cloned().chain([f.ret_ty.clone()]).collect();
                crate::caps::own_function(&home.path, &f.name, f.ext.is_some(), &types, &|i| self.wrapped(i))
            })
    }
    /// What an enum made for a `T?` or `T!` holds.
    fn wrapped(&self, en: usize) -> Vec<Ty> {
        self.prog.enums.get(en).filter(|e| e.name.is_empty()).map_or(vec![], |e| e.variants.iter().flat_map(|v| v.tys.clone()).collect())
    }
    fn complete(&self, off: usize, before: &str, out: &mut Vec<J>) {
        let item = |label: &str, kind: usize, detail: String| obj(vec![("label", s(label)), ("kind", n(kind)), ("detail", s(detail))]);
        let line_of = |sp: Span| {
            let t = &self.files.src[..];
            let st = t[..sp.s].rfind('\n').map_or(0, |i| i + 1);
            t[st..].lines().next().unwrap_or("").trim().trim_end_matches('{').trim().to_string()
        };
        let kind_of = |k: u8| match k {
            12 => 3,
            23 => 22,
            10 => 13,
            _ => 21,
        };
        // `x.` : the items of a file, the fields of a struct or the variants of an enum
        let head = before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if let Some(h) = head.strip_suffix('.') {
            // after the last character that is not part of a name (it may take several bytes)
            let st = h.char_indices().rev().find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_')).map_or(0, |(i, c)| i + c.len_utf8());
            let x = &h[st..];
            if let Some(u) = self.files.all[0].uses.iter().find(|u| u.name == x) {
                if let Some(k) = u.file {
                    for (sp, kind) in self.items().into_iter().filter(|i| self.files.at(i.0.s) == k) {
                        let name = &self.files.src[sp.s..sp.e];
                        if !self.own_to_std(sp) {
                            out.push(item(name, kind_of(kind), line_of(sp)));
                        }
                    }
                }
                return;
            }
            if let Some(e) = self.prog.enums.iter().find(|e| e.name == x && self.files.at(e.sp.s) == 0) {
                for v in &e.variants {
                    out.push(item(&v.name, 20, format!("{x}.{}", v.name)));
                }
                return;
            }
            let base = self.files.all[0].base;
            let decl = self.pts.iter().filter(|p| matches!(p.what, What::Decl(..)) && &self.files.src[p.sp.s..p.sp.e] == x && p.sp.s <= base + off).max_by_key(|p| p.sp.s);
            if let Some(Ty::Struct(i)) = decl.map(|p| &p.ty) {
                let st = &self.prog.structs[*i];
                let home = &self.files.all[self.files.at(st.sp.s)];
                let own = |k: usize| home.std && st.tys.get(k).is_some_and(|t| crate::caps::own_field(&home.path, &st.name, t, &|i| self.wrapped(i)));
                for (k, f) in st.fields.iter().enumerate().filter(|f| !own(f.0)) {
                    out.push(item(&f.0, 5, self.name(&st.tys.get(k).cloned().unwrap_or_default())));
                }
            }
            return;
        }
        let base = self.files.all[0].base;
        let mut seen = std::collections::HashSet::new();
        // locals of the function around `off`
        let around = self.ranges().into_iter().find(|r| r.1 <= off && off <= r.2);
        if let Some((_, st, end)) = around {
            for p in self.pts.iter().filter(|p| matches!(p.what, What::Decl(..)) && p.sp.s >= base + st && p.sp.e <= base + end && p.sp.s < base + off) {
                let name = &self.files.src[p.sp.s..p.sp.e];
                if seen.insert(name.to_string()) {
                    out.push(item(name, 6, self.name(&p.ty)));
                }
            }
        }
        for (sp, kind) in self.items().into_iter().filter(|i| self.files.at(i.0.s) == 0) {
            let name = &self.files.src[sp.s..sp.e];
            if seen.insert(name.to_string()) {
                out.push(item(name, kind_of(kind), line_of(sp)));
            }
        }
        for u in &self.files.all[0].uses {
            if seen.insert(u.name.clone()) {
                out.push(item(&u.name, 9, format!("use {}", u.path)));
            }
        }
        for b in BUILTINS {
            if seen.insert(b.0.to_string()) {
                out.push(item(b.0, 3, "built-in".into()));
            }
        }
        for t in crate::check::TYPE_NAMES {
            if seen.insert(t.0.to_string()) {
                out.push(item(t.0, 7, "type".into()));
            }
        }
        for k in crate::lexer::KEYWORDS.iter().chain(&["enum", "const", "use", "as", "extern", "link", "parallel", "lock", "checked", "unchecked", "none", "fail"]) {
            if seen.insert(k.to_string()) {
                out.push(item(k, 14, "keyword".into()));
            }
        }
    }
}

/// Where fields and variants are used: place, file of the type and `Type.member` (src/query.rs); also the types that a
/// `match` on an interface names.
pub fn member_uses(files: &Files, p: &Prog) -> Vec<(Span, usize, String)> {
    let mut pts = vec![];
    for (k, f) in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)).enumerate() {
        Walk { k, f, pts: &mut pts, prog: p }.stmts(&f.body);
    }
    // the values of constants: no function has them, and they use no variables
    if let Some(f) = p.funcs.first() {
        p.consts.iter().for_each(|c| Walk { k: 0, f, pts: &mut pts, prog: p }.expr(&c.val));
    }
    let text = |sp: Span| files.src.get(sp.s..sp.e).unwrap_or("");
    // the name in the source: the instances of a generic struct have others
    let name = |sp: Span, n: &str| if text(sp).is_empty() { n.to_string() } else { text(sp).to_string() };
    let faces: HashSet<usize> = p.ifaces.iter().filter_map(|i| i.en).collect();
    let of = |pt: Pt| match pt.what {
        What::Field(st, i) => {
            let s = p.structs.get(st)?;
            let f = &s.fields.get(i)?.0;
            // not where the checks of an invariant (src/contracts.rs) read the fields to show them
            (text(pt.sp) == f).then(|| (pt.sp, files.at(s.sp.s), format!("{}.{f}", name(s.sp, &s.name))))
        }
        What::Variant(en, v) => {
            let e = p.enums.get(en)?;
            if faces.contains(&en) {
                let (sp, n) = match e.variants.get(v)?.tys.first()? {
                    Ty::Struct(i) => (p.structs.get(*i)?.sp, &p.structs[*i].name),
                    Ty::Enum(i, _) => (p.enums.get(*i)?.sp, &p.enums[*i].name),
                    _ => return None,
                };
                let n = name(sp, n);
                // a value that becomes one of the interface has the place of its expression
                return (text(pt.sp).rsplit('.').next() == Some(&n)).then(|| (pt.sp, files.at(sp.s), n));
            }
            Some((pt.sp, files.at(e.sp.s), format!("{}.{}", name(e.sp, &e.name), e.variants.get(v)?.name)))
        }
        _ => None,
    };
    pts.into_iter().filter(|pt| pt.sp.e > pt.sp.s && pt.sp.e <= files.src.len()).filter_map(of).collect()
}

/// Where a struct literal is short: `P { x, y }` is `P { x: x, y: y }` (src/query.rs).
pub fn short_fields(p: &Prog) -> HashSet<usize> {
    let mut at = HashSet::new();
    for f in p.funcs.iter().chain(p.gfuncs.iter().map(|g| &g.1)) {
        crate::lint::walk(&f.body, &mut |n| {
            if let crate::lint::Node::Expr(Expr { k: EK::Struct(_, inits), .. }) = n {
                at.extend(inits.iter().filter(|x| x.sp.s == x.val.sp.s && x.sp.e > x.sp.s).map(|x| x.sp.s));
            }
        });
    }
    at
}

/// The function that each call and each operator of a user type runs: its place and the function's name (src/query.rs).
/// A generic function has a call per instance; a function of an interface calls those of the types.
pub fn call_targets(p: &Prog) -> Vec<(Span, Span)> {
    let mut pts = vec![];
    for (k, f) in p.funcs.iter().enumerate() {
        Walk { k, f, pts: &mut pts, prog: p }.stmts(&f.body);
    }
    let of = |pt: Pt| match pt.what {
        What::Call(j) => Some((pt.sp, p.funcs.get(j)?.sp)),
        _ => None,
    };
    pts.into_iter().filter(|pt| pt.sp.e > pt.sp.s).filter_map(of).collect()
}

/// The name of a type as a program shows it.
pub fn ty_name(p: &Prog, t: &Ty) -> String {
    let name = |t: &Ty| ty_name(p, t);
    match t {
        Ty::Void => "nothing".into(),
        Ty::Arr(t) => format!("[{}]", name(t)),
        Ty::Map(k, v) => format!("{{{}: {}}}", name(k), name(v)),
        Ty::Struct(i) => p.structs.get(*i).map_or("?".into(), |s| crate::ast::own_name(&s.name).to_string()),
        Ty::Enum(i, _) => match p.enums.get(*i) {
            Some(e) if e.name.is_empty() && e.names == "some none" => format!("{}?", e.variants[0].tys.first().map_or("?".into(), name)),
            Some(e) if e.name.is_empty() => {
                let v = e.variants[0].tys.first().map_or(String::new(), name);
                let err = e.variants.get(1).and_then(|v| v.tys.first()).filter(|t| **t != Ty::Str).map_or(String::new(), name);
                format!("{v}!{err}")
            }
            Some(e) => e.name.clone(),
            None => "?".into(),
        },
        Ty::Fn(ps, r) => {
            let ps: Vec<String> = ps.iter().map(name).collect();
            let r = if **r == Ty::Void { String::new() } else { format!(" -> {}", name(r)) };
            format!("fn({}){r}", ps.join(", "))
        }
        Ty::Param(..) => "T".into(),
        Ty::Handle(ATOMIC, _) => "atomic".into(),
        Ty::Handle(TASK, t) if **t == Ty::Void => "task".into(),
        Ty::Handle(k, t) => format!("{}[{}]", ["task", "chan", "mutex", "atomic", "atomics", "ring", "graph", "shared_ptr"].get(*k as usize).unwrap_or(&"?"), name(t)),
        Ty::Err => "unknown".into(),
        t => crate::check::type_name(t).into(),
    }
}

struct Walk<'a> {
    k: usize,
    f: &'a Func,
    prog: &'a Prog,
    pts: &'a mut Vec<Pt>,
}
impl Walk<'_> {
    fn decl(&mut self, sp: Span, id: usize) {
        let ty = self.f.locals.get(id).cloned().unwrap_or(Ty::Err);
        self.pts.push(Pt { sp, what: What::Decl(self.k, id), ty });
    }
    fn stmts(&mut self, b: &[Stmt]) {
        for st in b {
            self.stmt(st);
        }
    }
    fn stmt(&mut self, st: &Stmt) {
        if let Some((q, a, _)) = st.k.stream() {
            // only what the program says
            if let (Some(PK::Name(.., Some(names))), Some(b)) = (a.pats.first().map(|p| &p.k), a.binds.first()) {
                self.decl(names[0].1, b.1);
            }
            self.expr(q);
            return self.stmts(&a.body);
        }
        match &st.k {
            SK::Let(n, .., v, _) if n.starts_with('?') => self.expr(v), // made by src/wrap.rs
            SK::Let(_, nsp, _, _, _, v, id) => {
                self.decl(*nsp, *id);
                if let Some(Pt { ty: t @ Ty::Err, .. }) = self.pts.last_mut() {
                    *t = v.ty.clone();
                }
                self.expr(v);
            }
            SK::Assign(a, _, b) => {
                self.expr(a);
                self.expr(b);
            }
            SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => self.expr(e),
            SK::If(c, a, b) => {
                self.expr(c);
                self.stmts(a);
                self.stmts(b);
            }
            SK::While(c, b) => {
                self.expr(c);
                self.stmts(b);
            }
            SK::For(_, nsp, a, b, body, id) => {
                self.decl(*nsp, *id);
                self.expr(a);
                self.expr(b);
                self.stmts(body);
            }
            SK::Each(_, nsp, e, body, id) => {
                self.decl(*nsp, *id);
                self.expr(e);
                self.stmts(body);
            }
            SK::Match(m) => self.matched(m),
            SK::Conc(c) => match &**c {
                Conc::For { nsp, a, b, body, id, .. } => {
                    self.decl(*nsp, *id);
                    self.expr(a);
                    self.expr(b);
                    self.stmts(body);
                }
                Conc::Block { lines, .. } => {
                    for l in lines {
                        if let Some((_, sp)) = &l.name {
                            self.decl(*sp, l.id);
                        }
                        self.expr(&l.e);
                    }
                }
                Conc::Lock { m, nsp, body, id, .. } => {
                    self.expr(m);
                    self.decl(*nsp, *id);
                    self.stmts(body);
                }
            },
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
    fn matched(&mut self, m: &Match) {
        self.expr(&m.on);
        let en = match m.on.ty {
            Ty::Enum(i, _) => self.prog.enums.get(i),
            _ => None,
        };
        let en_i = match m.on.ty {
            Ty::Enum(i, _) => i,
            _ => 0,
        };
        for a in &m.arms {
            for p in &a.pats {
                match &p.k {
                    PK::Lit(e) => self.expr(e),
                    PK::Name(_, v, vsp, names) => {
                        if let Some(k) = en.and_then(|e| e.variants.iter().position(|x| x.name == *v)) {
                            self.pts.push(Pt { sp: *vsp, what: What::Variant(en_i, k), ty: m.on.ty.clone() });
                        }
                        if let Some(names) = names {
                            for &(pos, id) in &a.binds {
                                if let Some((nm, sp)) = names.get(pos).filter(|x| x.0 != "_" && x.0 != "..") {
                                    let _ = nm;
                                    self.decl(*sp, id);
                                }
                            }
                        }
                    }
                    PK::Rest => {}
                }
            }
            self.stmts(&a.body);
            if let Some(v) = &a.value {
                self.expr(v);
            }
        }
    }
    fn expr(&mut self, e: &Expr) {
        self.pts.push(Pt { sp: e.sp, what: What::Expr, ty: e.ty.clone() });
        match &e.k {
            EK::Var(n, _) if n.starts_with('?') => {}
            EK::Var(_, id) => self.pts.push(Pt { sp: e.sp, what: What::Local(self.k, *id), ty: e.ty.clone() }),
            EK::Call(name, nsp, args, callee) => {
                match callee {
                    Callee::User(i) => self.pts.push(Pt { sp: *nsp, what: What::Call(*i), ty: e.ty.clone() }),
                    Callee::Builtin(B::Wrap | B::Checked) => {} // all of an operation, see src/wrap.rs
                    Callee::Builtin(_) => self.pts.push(Pt { sp: *nsp, what: What::Builtin(name.clone()), ty: e.ty.clone() }),
                    _ => {}
                }
                args.iter().for_each(|a| self.expr(a));
            }
            EK::Field(o, _, nsp, i) => {
                if let Ty::Struct(st) = o.ty {
                    self.pts.push(Pt { sp: *nsp, what: What::Field(st, *i), ty: e.ty.clone() });
                }
                self.expr(o);
            }
            EK::Struct(_, inits) => {
                for x in inits {
                    if let Ty::Struct(st) = e.ty {
                        self.pts.push(Pt { sp: x.sp, what: What::Field(st, x.idx), ty: x.val.ty.clone() });
                    }
                    self.expr(&x.val);
                }
            }
            EK::Variant(en, v, args) => {
                // not the `some` and `ok` that the checker puts around values
                if self.prog.enums.get(*en).is_some_and(|x| !x.name.is_empty()) {
                    self.pts.push(Pt { sp: e.sp, what: What::Variant(*en, *v), ty: e.ty.clone() });
                }
                args.iter().for_each(|a| self.expr(a));
            }
            EK::Fun(ps, body) => {
                for (_, sp, id) in ps {
                    self.decl(*sp, *id);
                }
                self.expr(body);
            }
            EK::Widen(x) | EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Cap(x, _) | EK::Generic(_, x) => self.expr(x),
            EK::Bin(_, a, b) | EK::Index(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            EK::Array(v) | EK::Fmt(v) | EK::Closure(_, v) => v.iter().for_each(|a| self.expr(a)),
            EK::CallFn(f, args) => {
                self.expr(f);
                args.iter().for_each(|a| self.expr(a));
            }
            EK::Map(v) => v.iter().for_each(|(a, b)| {
                self.expr(a);
                self.expr(b);
            }),
            EK::Match(m) => self.matched(m),
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Func(_) | EK::Known => {}
        }
    }
}

// ---------------------------------------------------------------- diagnostics and fixes

/// Errors and warnings of the program that starts in `path`, in its main file: offsets of that file.
/// Errors of other files of the program come at the start of the main file.
pub fn diagnose(path: &str, changed: &HashMap<String, String>) -> Vec<(Diag, bool)> {
    let Ok(mut files) = Files::read(path, changed.clone()) else { return vec![] };
    let errs = match files.front() {
        Ok(prog) => files.certain(&prog),
        Err(e) => e,
    };
    let base = files.all[0].base;
    let mut out = vec![];
    let warns = std::mem::take(&mut files.warns);
    for (mut d, warn) in errs.into_iter().map(|d| (d, false)).chain(warns.into_iter().map(|d| (d, true))) {
        let k = files.at(d.span.s);
        if k == 0 {
            d.span = Span { s: d.span.s - base, e: d.span.e - base, line: d.span.line };
            if let Some(f) = &mut d.fix {
                if f.s < base || f.e > files.all[0].end {
                    d.fix = None;
                } else {
                    f.s -= base;
                    f.e -= base;
                }
            }
            out.push((d, warn));
        } else if !warn && !files.all[k].std {
            let f = &files.all[k];
            let line = files.src[f.base..d.span.s].matches('\n').count() + 1;
            d.msg = format!("{}:{line}: {}", f.shown, d.msg);
            d.span = Span::default();
            d.fix = None;
            out.push((d, warn));
        }
    }
    out
}

/// `fledge fix` for one file in memory: apply fixes until none is left.
pub fn fix_all(path: &str, changed: &HashMap<String, String>, text: &str) -> String {
    let mut changed = changed.clone();
    let mut text = text.to_string();
    for _ in 0..50 {
        changed.insert(path.to_string(), text.clone());
        let mut fixes: Vec<_> = diagnose(path, &changed).into_iter().filter_map(|d| d.0.fix).filter(|f| f.e <= text.len()).collect();
        fixes.sort_by_key(|f| (f.s, f.e));
        let mut res = String::new();
        let mut end = 0;
        let mut k = 0;
        for f in fixes {
            if f.s < end || (k > 0 && f.s == end && f.e == f.s) {
                continue;
            }
            res.push_str(&text[end..f.s]);
            res.push_str(&f.text);
            end = f.e;
            k += 1;
        }
        res.push_str(&text[end..]);
        if k == 0 || res == text {
            break;
        }
        text = res;
    }
    text
}

// ---------------------------------------------------------------- server

struct Doc {
    text: String,
    path: String,
    /// made at this `Server::epoch`
    analysis: Option<(u64, Analysis)>,
    /// the last analysis of a version without errors: completion uses it while the text is broken
    good: Option<Analysis>,
    version: i64,
}

pub struct Server {
    docs: HashMap<String, Doc>,
    out: Box<dyn Write>,
    down: bool,
    /// counts changes of any document: an analysis depends on all of them
    epoch: u64,
}

fn short(t: &str) -> String {
    let t = t.replace('\n', "⏎").replace('\t', " ");
    if t.chars().count() > 40 {
        t.chars().take(37).collect::<String>() + "..."
    } else {
        t
    }
}

impl Server {
    pub fn new(out: Box<dyn Write>) -> Server {
        Server { docs: HashMap::new(), out, down: false, epoch: 0 }
    }
    fn send(&mut self, j: J) {
        let body = j.to_string();
        let _ = write!(self.out, "Content-Length: {}\r\n\r\n{body}", body.len());
        let _ = self.out.flush();
    }
    fn reply(&mut self, id: &J, result: J) {
        self.send(obj(vec![("jsonrpc", s("2.0")), ("id", id.clone()), ("result", result)]));
    }
    fn error(&mut self, id: &J, code: i64, msg: &str) {
        self.send(obj(vec![("jsonrpc", s("2.0")), ("id", id.clone()), ("error", obj(vec![("code", J::Num(code as f64)), ("message", s(msg))]))]));
    }
    fn changed(&self) -> HashMap<String, String> {
        self.docs.values().map(|d| (d.path.clone(), d.text.clone())).collect()
    }
    fn analysis(&mut self, uri: &str) -> Option<&Analysis> {
        let changed = self.changed();
        let epoch = self.epoch;
        let d = self.docs.get_mut(uri)?;
        if d.analysis.as_ref().is_none_or(|a| a.0 != epoch) {
            d.analysis = None; // free it before the next one is made
            d.analysis = Analysis::new(&d.path, &changed).map(|a| (epoch, a));
        }
        d.analysis.as_ref().map(|a| &a.1)
    }
    fn publish(&mut self, uri: &str) {
        let changed = self.changed();
        let Some(d) = self.docs.get_mut(uri) else { return };
        let ds = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diagnose(&d.path, &changed))).unwrap_or_default();
        if ds.iter().all(|x| x.1) {
            d.good = Analysis::new(&d.path, &changed);
        }
        let lines = Lines::new(&d.text);
        let items: Vec<J> = ds
            .iter()
            .map(|(x, warn)| {
                let mut v = vec![
                    ("range", lines.range(x.span.s, x.span.e)),
                    ("severity", n(if *warn { 2 } else { 1 })),
                    ("code", s(x.code)),
                    ("source", s("fledge")),
                    ("message", s(x.msg.clone())),
                ];
                if let Some(f) = &x.fix {
                    v.push(("data", obj(vec![("fix", obj(vec![("range", lines.range(f.s, f.e)), ("newText", s(f.text.clone()))]))])));
                }
                obj(v)
            })
            .collect();
        let version = d.version;
        self.send(obj(vec![
            ("jsonrpc", s("2.0")),
            ("method", s("textDocument/publishDiagnostics")),
            ("params", obj(vec![("uri", s(uri)), ("version", J::Num(version as f64)), ("diagnostics", J::Arr(items))])),
        ]));
    }

    /// Handle one message; returns false after `exit`.
    pub fn handle(&mut self, m: &J, dirty: &mut Vec<String>) -> bool {
        let method = m.get("method").str().unwrap_or("");
        let id = m.get("id");
        let p = m.get("params");
        let uri = p.at("textDocument.uri").str().unwrap_or("").to_string();
        if method == "exit" {
            return false;
        }
        if *id != J::Null && self.down && !method.is_empty() {
            self.error(id, -32600, "the server is shut down");
            return true;
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.method(method, p, &uri, dirty)));
        match r {
            Ok(Some(res)) if *id != J::Null => self.reply(id, res),
            Ok(None) if *id != J::Null && !method.is_empty() => self.error(id, -32601, &format!("unknown method {method}")),
            Err(_) if *id != J::Null => self.error(id, -32603, "internal error in fledge lsp"),
            _ => {}
        }
        true
    }

    fn method(&mut self, method: &str, p: &J, uri: &str, dirty: &mut Vec<String>) -> Option<J> {
        if method.starts_with("textDocument/did") || method.starts_with("workspace/didChange") {
            self.epoch += 1;
        }
        Some(match method {
            "initialize" => obj(vec![
                (
                    "capabilities",
                    obj(vec![
                        ("textDocumentSync", obj(vec![("openClose", J::Bool(true)), ("change", n(1)), ("save", J::Bool(true))])),
                        ("hoverProvider", J::Bool(true)),
                        ("definitionProvider", J::Bool(true)),
                        ("documentSymbolProvider", J::Bool(true)),
                        ("documentFormattingProvider", J::Bool(true)),
                        ("codeActionProvider", obj(vec![("codeActionKinds", J::Arr(vec![s("quickfix"), s("source.fixAll")]))])),
                        ("completionProvider", obj(vec![("triggerCharacters", J::Arr(vec![s(".")]))])),
                    ]),
                ),
                ("serverInfo", obj(vec![("name", s("fledge")), ("version", s(env!("CARGO_PKG_VERSION")))])),
            ]),
            "initialized" | "$/cancelRequest" | "$/setTrace" | "workspace/didChangeConfiguration" => J::Null,
            "shutdown" => {
                self.down = true;
                J::Null
            }
            "textDocument/didOpen" => {
                let text = p.at("textDocument.text").str().unwrap_or("").to_string();
                let path = uri_path(uri).unwrap_or_else(|| {
                    let cwd = std::env::current_dir().unwrap_or_default();
                    let name: String = uri.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                    cwd.join(format!("{name}.fdg")).to_string_lossy().into_owned()
                });
                let version = p.at("textDocument.version").num().unwrap_or(0.0) as i64;
                self.docs.insert(uri.to_string(), Doc { text, path, analysis: None, good: None, version });
                dirty.push(uri.to_string());
                J::Null
            }
            "textDocument/didChange" => {
                if let Some(d) = self.docs.get_mut(uri) {
                    if let Some(t) = p.get("contentChanges").arr().last().and_then(|c| c.get("text").str()) {
                        d.text = t.to_string();
                    }
                    d.version = p.at("textDocument.version").num().map_or(d.version + 1, |v| v as i64);
                    dirty.push(uri.to_string());
                }
                J::Null
            }
            "textDocument/didSave" | "workspace/didChangeWatchedFiles" => {
                // other open files may use this one
                dirty.extend(self.docs.keys().cloned());
                J::Null
            }
            "textDocument/didClose" => {
                self.docs.remove(uri);
                self.send(obj(vec![
                    ("jsonrpc", s("2.0")),
                    ("method", s("textDocument/publishDiagnostics")),
                    ("params", obj(vec![("uri", s(uri)), ("diagnostics", J::Arr(vec![]))])),
                ]));
                J::Null
            }
            "textDocument/formatting" => {
                let d = self.docs.get(uri)?;
                let new = crate::fmt::format(&d.text);
                if new == d.text {
                    return Some(J::Arr(vec![]));
                }
                let l = Lines::new(&d.text);
                J::Arr(vec![obj(vec![("range", l.range(0, d.text.len())), ("newText", s(new))])])
            }
            "textDocument/hover" => {
                let off = { Lines::new(&self.docs.get(uri)?.text).off(p.get("position")) };
                let text = self.docs.get(uri)?.text.clone();
                let a = self.analysis(uri)?;
                match a.hover(off) {
                    Some((md, sp)) => {
                        let base = a.files.all[0].base;
                        let l = Lines::new(&text);
                        obj(vec![("contents", obj(vec![("kind", s("markdown")), ("value", s(md))])), ("range", l.range(sp.s - base, sp.e - base))])
                    }
                    None => J::Null,
                }
            }
            "textDocument/definition" => {
                let text = self.docs.get(uri)?.text.clone();
                let off = Lines::new(&text).off(p.get("position"));
                // `use name`: the file
                let st = text[..off].rfind('\n').map_or(0, |i| i + 1);
                let line = text[st..].lines().next().unwrap_or("");
                let a = self.analysis(uri)?;
                if let Some(rest) = line.trim_start().strip_prefix("use ") {
                    let path = rest.split_whitespace().next().unwrap_or("");
                    let f = a.files.all[0].uses.iter().find(|u| u.path == path).and_then(|u| u.file).map(|k| &a.files.all[k]);
                    return Some(match f {
                        Some(f) if !f.std => obj(vec![("uri", s(path_uri(&f.shown))), ("range", Lines::new("").range(0, 0))]),
                        _ => J::Null,
                    });
                }
                let Some(sp) = a.at(off).and_then(|pt| a.target(pt)) else { return Some(J::Null) };
                let k = a.files.at(sp.s);
                let f = &a.files.all[k];
                if f.std {
                    return Some(J::Null);
                }
                let l = Lines::new(a.text(k));
                let target = if k == 0 { uri.to_string() } else { path_uri(&f.shown) };
                obj(vec![("uri", s(target)), ("range", l.range(sp.s - f.base, sp.e - f.base))])
            }
            "textDocument/documentSymbol" => self.analysis(uri).map_or(J::Arr(vec![]), |a| a.symbols()),
            "textDocument/completion" => {
                let text = self.docs.get(uri)?.text.clone();
                let off = Lines::new(&text).off(p.get("position"));
                let st = text[..off].rfind('\n').map_or(0, |i| i + 1);
                let before = text[st..off].to_string();
                let mut out = vec![];
                if let Some(a) = self.analysis(uri) {
                    a.complete(off, &before, &mut out);
                }
                if out.is_empty() && before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_').ends_with('.') {
                    if let Some(a) = self.docs.get(uri).and_then(|d| d.good.as_ref()) {
                        a.complete(off, &before, &mut out);
                    }
                }
                obj(vec![("isIncomplete", J::Bool(false)), ("items", J::Arr(out))])
            }
            "textDocument/codeAction" => {
                let changed = self.changed();
                let d = self.docs.get(uri)?;
                let l = Lines::new(&d.text);
                let (rs, re) = (l.off(p.at("range.start")), l.off(p.at("range.end")));
                let only: Vec<&str> = p.at("context.only").arr().iter().filter_map(|x| x.str()).collect();
                let want = |k: &str| only.is_empty() || only.iter().any(|o| k == *o || k.starts_with(&format!("{o}.")));
                let ds = diagnose(&d.path, &changed);
                let mut out = vec![];
                let edit = |s0: usize, e0: usize, t: &str| obj(vec![("changes", obj(vec![(uri, J::Arr(vec![obj(vec![("range", l.range(s0, e0)), ("newText", s(t))])]))]))]);
                for (x, warn) in &ds {
                    let Some(f) = &x.fix else { continue };
                    if !(x.span.s <= re && rs <= x.span.e) || !want("quickfix") {
                        continue;
                    }
                    let old = &d.text[f.s..f.e];
                    let title = match (old.is_empty(), f.text.is_empty()) {
                        (_, true) => format!("Remove `{}`", short(old)),
                        (true, _) => format!("Insert `{}`", short(&f.text)),
                        _ => format!("Change `{}` to `{}`", short(old), short(&f.text)),
                    };
                    let diag = obj(vec![
                        ("range", l.range(x.span.s, x.span.e)),
                        ("severity", n(if *warn { 2 } else { 1 })),
                        ("code", s(x.code)),
                        ("source", s("fledge")),
                        ("message", s(x.msg.clone())),
                    ]);
                    out.push(obj(vec![
                        ("title", s(format!("{title} ({})", x.code))),
                        ("kind", s("quickfix")),
                        ("diagnostics", J::Arr(vec![diag])),
                        ("isPreferred", J::Bool(true)),
                        ("edit", edit(f.s, f.e, &f.text)),
                    ]));
                }
                if ds.iter().any(|x| x.0.fix.is_some()) && want("source.fixAll") {
                    let all = fix_all(&d.path, &changed, &d.text);
                    if all != d.text {
                        out.push(obj(vec![("title", s("Apply all fixes (fledge fix)")), ("kind", s("source.fixAll.fledge")), ("edit", edit(0, d.text.len(), &all))]));
                    }
                }
                J::Arr(out)
            }
            _ if method.starts_with("$/") || method.is_empty() => J::Null,
            _ => return None,
        })
    }
}

/// Read one message: headers, then a body of Content-Length bytes.
pub fn read_msg(r: &mut impl BufRead) -> Option<String> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let mut body = vec![0; len?];
    r.read_exact(&mut body).ok()?;
    Some(String::from_utf8_lossy(&body).into_owned())
}

/// `fledge lsp`: serve until `exit` or the end of the input. Messages that come in while one is handled are
/// taken together, so a burst of changes is checked once.
pub fn serve() -> i32 {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut r = stdin.lock();
        while let Some(m) = read_msg(&mut r) {
            if tx.send(m).is_err() {
                break;
            }
        }
    });
    let mut srv = Server::new(Box::new(std::io::stdout()));
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        let mut dirty = vec![];
        for m in batch {
            let m = match parse(&m) {
                Ok(m) => m,
                Err(e) => {
                    srv.send(obj(vec![("jsonrpc", s("2.0")), ("id", J::Null), ("error", obj(vec![("code", J::Num(-32700.0)), ("message", s(e))]))]));
                    continue;
                }
            };
            if !srv.handle(&m, &mut dirty) {
                return if srv.down { 0 } else { 1 };
            }
            // a request sees the diagnostics of the text it was made for
            if m.get("id") != &J::Null {
                for u in std::mem::take(&mut dirty) {
                    srv.publish(&u);
                }
            }
        }
        dirty.sort();
        dirty.dedup();
        for u in dirty {
            srv.publish(&u);
        }
    }
    0
}
