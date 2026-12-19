use crate::diag::{Diag, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Int(u128),
    Float(f64),
    Str(String),
    Id(String),
    Kw(&'static str),
    P(&'static str),
    /// A part of a $"..." string, which a `{` ends: the text, the source between the braces, and where the
    /// string starts. The tokens of the value follow. The span is the text in the source.
    Fmt(String, String, usize),
    /// the text after the last value, and the closing quote
    FmtEnd(String),
    Eof,
}
#[derive(Clone, Debug)]
pub struct Tok {
    pub t: T,
    pub sp: Span,
    /// a line break precedes this token
    pub nl: bool,
}

impl Tok {
    /// This token, with its text moved out: the text of a name or string is read only once.
    pub fn take(&mut self) -> Tok {
        let t = match &mut self.t {
            T::Id(s) => T::Id(std::mem::take(s)),
            T::Str(s) => T::Str(std::mem::take(s)),
            T::FmtEnd(s) => T::FmtEnd(std::mem::take(s)),
            T::Fmt(s, x, at) => T::Fmt(std::mem::take(s), std::mem::take(x), *at),
            t => t.clone(),
        };
        Tok { t, ..*self }
    }
}

pub const KEYWORDS: &[&str] = &[
    "fn", "struct", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break",
    "continue", "assert", "true", "false", "match",
];
pub const PUNCT: &[&str] = &[
    "<<=", ">>=", "&=", "|=", "^=", "<<", ">>", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "->", "=>", "..", "::", "??", "?", "+",
    "-", "*", "/", "%", "<", ">", "=", "!", "&", "|", "^", "(", ")", "{", "}", "[", "]", ",", ":",
    ".", ";", "~", "@",
];

/// How deep $"..." strings may be inside the values of others.
pub const STRINGS: usize = 50;

/// Reads `src` from the offset `i` on, which is in this line.
pub fn lex_from(src: &str, i: usize, line: usize) -> Result<Vec<Tok>, Diag> {
    lex_in(src, i, line, 0)
}
/// `depth`: how many $"..." strings this is the value of, one inside the other.
fn lex_in(src: &str, mut i: usize, mut line: usize, depth: usize) -> Result<Vec<Tok>, Diag> {
    let b = src.as_bytes();
    let mut nl = true;
    let mut out = Vec::with_capacity((b.len() - i) / 4 + 1);
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            nl = true;
            i += 1;
            continue;
        }
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
            continue;
        }
        if c == b'/' && src[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let s = i;
        let t = if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let w = &src[s..i];
            if matches!(w, "r" | "R") && b.get(i) == Some(&b'"') {
                // Python's r"..." and Rust's r"..."
                let d = Diag::new("FDG0003", Span { s, e: i, line }, "text without escapes is written @\"...\"; \"\" in it is a quote");
                return Err(d.fix(s, i, "@"));
            }
            match KEYWORDS.iter().find(|k| **k == w) {
                Some(k) => T::Kw(k),
                None => T::Id(w.to_string()),
            }
        } else if c.is_ascii_digit() {
            let digits = |i: &mut usize| {
                while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'_') {
                    *i += 1;
                }
            };
            let base = if c == b'0' { b.get(i + 1).map_or(10, |x| match x { b'x' => 16, b'b' => 2, _ => 10 }) } else { 10 };
            if base != 10 {
                i += 2;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let (sp, txt) = (Span { s, e: i, line }, src[s + 2..i].replace('_', ""));
                if txt.is_empty() || !txt.chars().all(|c| c.is_digit(base)) {
                    return Err(Diag::new("FDG0001", sp, if base == 2 { "invalid binary number; write 0b and then digits 0 and 1" } else { "invalid hexadecimal number; write 0x and then digits 0-9 and a-f" }));
                }
                let v = u128::from_str_radix(&txt, base).map_err(|_| Diag::new("FDG0001", sp, "this number is too large for every type"))?;
                out.push(Tok { t: T::Int(v), sp, nl });
                nl = false;
                continue;
            }
            digits(&mut i);
            let mut fl = false;
            if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                fl = true;
                i += 1;
                digits(&mut i);
            }
            if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                let mut j = i + 1;
                if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
                    j += 1;
                }
                if j < b.len() && b[j].is_ascii_digit() {
                    fl = true;
                    i = j;
                    digits(&mut i);
                }
            }
            let sp = Span { s, e: i, line };
            if i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_') {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                // 1.5f of C, 1.5f32 of Rust, 1.5d of C#: a float literal takes the expected type
                let (num, suf) = (&src[s..sp.e], &src[sp.e..i]);
                let num = if fl { num.to_string() } else { format!("{num}.0") };
                let to = match suf {
                    "f" | "F" | "f32" => Some(format!("f32({num})")),
                    "d" | "D" | "f64" => Some(num),
                    _ => None,
                };
                if let Some(to) = to {
                    let m = "a float literal takes the expected type, as in let x: f32 = 1.5; elsewhere it is an f64. Write f32(1.5) for an f32";
                    return Err(Diag::new("FDG0003", Span { s, e: i, line }, m).fix(s, i, to));
                }
                return Err(Diag::new("FDG0001", Span { s, e: i, line }, "invalid number; numbers have no suffix"));
            }
            let txt = src[s..i].replace('_', "");
            if fl {
                let v: f64 = txt.parse().unwrap();
                if v.is_infinite() {
                    let m = format!("{txt} is too large for f64, which holds up to 1.8e308; write `1.0/0.0` (math.INF) for infinity");
                    return Err(Diag::new("FDG0006", sp, m));
                }
                T::Float(v)
            } else {
                T::Int(txt.parse().map_err(|_| Diag::new("FDG0001", sp, "this number is too large for every type"))?)
            }
        } else if let Some((n, dollar, at)) = prefix(b, i) {
            let q = i + n; // the opening quote
            i = q + 1;
            let mut v = String::new();
            // start of the text since the last value, and whether one came before
            let (mut from, mut parts) = (i, false);
            loop {
                let Some(&ch) = b.get(i) else {
                    return Err(Diag::new("FDG0001", Span { s, e: i, line }, "string is not closed; a @\"...\" string ends at a single `\"`, and \"\" in it is a quote"));
                };
                match ch {
                    b'\n' if !at => {
                        return Err(Diag::new("FDG0001", Span { s, e: i, line }, "string is not closed on this line; use \\n for a line break, or @\"...\" for text over several lines"));
                    }
                    b'\n' => {
                        v.push('\n');
                        line += 1;
                        i += 1;
                    }
                    b'"' if at && b.get(i + 1) == Some(&b'"') => {
                        v.push('"');
                        i += 2;
                    }
                    b'"' => {
                        i += 1;
                        break;
                    }
                    b'{' | b'}' if dollar && b.get(i + 1) == Some(&ch) => {
                        v.push(ch as char);
                        i += 2;
                    }
                    b'}' if dollar => {
                        let m = "a `}` in a $\"...\" string is written `}}`; `{` and `}` put a value into it: $\"n = {n}\"";
                        return Err(Diag::new("FDG0001", Span { s: i, e: i + 1, line }, m).fix(i, i + 1, "}}"));
                    }
                    b'{' if dollar => {
                        let Some(z) = closing(b, i) else {
                            let m = "`{` in a $\"...\" string starts a value, as in $\"n = {n}\", but it is not closed; write `{{` for a brace";
                            return Err(Diag::new("FDG0001", Span { s: i, e: i + 1, line }, m).fix(i, i + 1, "{{"));
                        };
                        let inner = &src[i + 1..z];
                        if depth >= STRINGS {
                            return Err(Diag::new("FDG0002", Span { s: i, e: i + 1, line }, "strings are nested too deeply; give the inner one a name first"));
                        }
                        out.push(Tok { t: T::Fmt(std::mem::take(&mut v), inner.to_string(), s), sp: Span { s: from, e: i, line }, nl });
                        nl = false;
                        // `{}` and `{:?}` of other languages stay empty; the parser reports them
                        if inner.trim_start().starts_with('"') {
                            // "{" + x + "}" was meant, or text in a value that could be written directly
                            return Err(braces(i, z, inner, line));
                        }
                        if !inner.trim().is_empty() && !inner.trim_start().starts_with(':') {
                            let mut t = lex_in(&src[..z], i + 1, line, depth + 1).map_err(|d| if matches!(d.code, "FDG0002" | "FDG0006") { d } else { braces(i, z, inner, line) })?;
                            t.pop(); // the end
                            t.iter_mut().for_each(|t| t.nl = false);
                            out.extend(t);
                        }
                        i = z + 1;
                        (from, parts) = (i, true);
                    }
                    b'\\' if !at => {
                        let r = match b.get(i + 1) {
                            Some(b'n') => '\n',
                            Some(b't') => '\t',
                            Some(b'r') => '\r',
                            Some(b'0') => '\0',
                            Some(b'"') => '"',
                            Some(b'\\') => '\\',
                            Some(b'(') if src[i..].find(')').is_some_and(|z| !src[i..i + z].contains(['\n', '"'])) => {
                                // Swift's "\(x)"
                                let z = i + src[i..].find(')').unwrap();
                                let d = Diag::new("FDG0003", Span { s: i, e: z + 1, line }, "a value goes into a string as $\"n = {n}\"");
                                return Err(match end(b, q) {
                                    Some(e) => d.fix(s, e, swift(&src[s..e], q - s, dollar)),
                                    None => d,
                                });
                            }
                            _ => {
                                let m = "unknown escape; allowed: \\n \\t \\r \\0 \\\" \\\\. A @\"...\" string, as for a regex or a path, has no escapes";
                                // the escape is the backslash and the whole character after it
                                let e = i + 1 + src[i + 1..].chars().next().map_or(0, char::len_utf8);
                                let d = Diag::new("FDG0001", Span { s: i, e, line }, m);
                                return Err(match end(b, q).and_then(|e| verbatim(&src[s..e], q - s, dollar).map(|t| (e, t))) {
                                    Some((e, t)) => d.fix(s, e, t),
                                    None => d.fix(i, i, "\\"),
                                });
                            }
                        };
                        v.push(r);
                        i += 2;
                    }
                    _ => {
                        let ch = src[i..].chars().next().unwrap();
                        v.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }
            if parts {
                out.push(Tok { t: T::FmtEnd(v), sp: Span { s: from, e: i, line }, nl: false });
                continue;
            }
            T::Str(v)
        } else if c == b'`' && src[i + 1..].contains('`') {
            // a template literal of JavaScript
            let e = i + 1 + src[i + 1..].find('`').unwrap();
            let d = Diag::new("FDG0003", Span { s, e: e + 1, line }, "text is written in double quotes, and values go in as $\"n = {n}\"");
            return Err(d.fix(s, e + 1, template(&src[i + 1..e])));
        } else if c == b'\'' {
            let (v, n) = char_lit(&src[i..]).map_err(|(m, n, fix)| {
                let d = Diag::new("FDG0001", Span { s, e: s + n, line }, m);
                match fix {
                    Some(f) => d.fix(s, s + n, f),
                    None => d,
                }
            })?;
            i += n;
            T::Int(v as u128)
        } else if let Some(p) = PUNCT.iter().find(|p| p.as_bytes()[0] == c && src[i..].starts_with(**p)) {
            i += p.len();
            T::P(p)
        } else {
            let n = src[i..].chars().next().unwrap().len_utf8();
            return Err(Diag::new("FDG0001", Span { s, e: i + n, line }, format!("unexpected character `{}`", &src[i..i + n])));
        };
        out.push(Tok { t, sp: Span { s, e: i, line }, nl });
        nl = false;
    }
    out.push(Tok { t: T::Eof, sp: Span { s: b.len(), e: b.len(), line }, nl: true });
    Ok(out)
}

/// The prefixes of a string, as in C#: `$` puts values in braces into the text, `@` takes the text as it stands
/// (no escapes, `""` is a quote, it may span lines). Both may stand together, in any order.
const PREFIXES: [u8; 2] = [b'$', b'@'];

/// A string literal at `i`: the length of its prefix, and whether it has `$` and `@`.
fn prefix(b: &[u8], i: usize) -> Option<(usize, bool, bool)> {
    let mut n = 0;
    while n < 2 && b.get(i + n).is_some_and(|c| PREFIXES.contains(c)) && (n == 0 || b[i + n] != b[i]) {
        n += 1;
    }
    if b.get(i + n) != Some(&b'"') {
        return None;
    }
    let has = |c: u8| b[i..i + n].contains(&c);
    Some((n, has(PREFIXES[0]), has(PREFIXES[1])))
}

/// The end, after its closing quote, of the string with escapes whose opening quote is at `q`; None if not on this line.
fn end(b: &[u8], q: usize) -> Option<usize> {
    let mut k = q + 1;
    while k < b.len() && b[k] != b'\n' {
        match b[k] {
            b'"' => return Some(k + 1),
            b'\\' => k += 2,
            _ => k += 1,
        }
    }
    None
}

/// `lit`, a string with escapes and its quote at `q`, with Swift's `\(x)` written as `{x}` in a $"..." string.
fn swift(lit: &str, q: usize, dollar: bool) -> String {
    let body = &lit[q + 1..lit.len() - 1];
    let mut out = if dollar { lit[..=q].to_string() } else { format!("{}\"", PREFIXES[0] as char) };
    let mut k = 0;
    while k < body.len() {
        let r = &body[k..];
        let c = r.chars().next().unwrap();
        if let Some(z) = r.strip_prefix("\\(").and_then(|x| x.find(')')) {
            out += &format!("{{{}}}", &r[2..2 + z]);
            k += z + 3;
            continue;
        }
        if c == '\\' {
            out += &r[..2];
            k += 2;
            continue;
        }
        if !dollar && (c == '{' || c == '}') {
            out.push(c);
        }
        out.push(c);
        k += c.len_utf8();
    }
    out + "\""
}

/// `lit`, a string with escapes and its quote at `q`, as a @"..." string: for one with unknown escapes, such as
/// "\d+". None if it has escapes that only work with backslashes, such as \n.
fn verbatim(lit: &str, q: usize, dollar: bool) -> Option<String> {
    let body = &lit[q + 1..lit.len() - 1];
    let mut out = if dollar { "$@\"".to_string() } else { "@\"".to_string() };
    let mut k = 0;
    while k < body.len() {
        let r = &body[k..];
        let c = r.chars().next().unwrap();
        k += c.len_utf8();
        if c != '\\' {
            out.push(c);
            continue;
        }
        match r.as_bytes().get(1) {
            Some(b'n' | b't' | b'r' | b'0' | b'(') => return None,
            Some(b'"') => out += "\"\"",
            Some(b'\\') => out.push('\\'),
            _ => {
                out.push('\\');
                continue;
            }
        }
        k += 1;
    }
    Some(out + "\"")
}

/// The body of a template literal of JavaScript, `a ${x} b`, as a Fledge string: $"a {x} b".
fn template(body: &str) -> String {
    let dollar = body.contains("${");
    let mut out = String::new();
    let mut k = 0;
    while k < body.len() {
        let r = &body[k..];
        let c = r.chars().next().unwrap();
        k += c.len_utf8();
        match c {
            '$' if r[1..].starts_with('{') => {
                let z = r.find('}').unwrap_or(r.len()); // none: the rest of the text
                out += &format!("{{{}}}", r[2..z].trim());
                k += z;
            }
            '{' | '}' if dollar => {
                out.push(c);
                out.push(c);
            }
            '"' => out += "\\\"",
            '\n' => out += "\\n",
            _ => out.push(c),
        }
    }
    format!("{}\"{out}\"", if dollar { "$" } else { "" })
}

/// The `}` that closes the `{` at `i` in a string, skipping strings and characters inside. None at the end of the line.
fn closing(b: &[u8], i: usize) -> Option<usize> {
    let (mut k, mut open) = (i + 1, 1);
    while k < b.len() && b[k] != b'\n' {
        match b[k] {
            b'{' => open += 1,
            b'}' => {
                open -= 1;
                if open == 0 {
                    return Some(k);
                }
            }
            q @ (b'"' | b'\'') => {
                k += 1;
                while k < b.len() && b[k] != q && b[k] != b'\n' {
                    k += if b[k] == b'\\' { 2 } else { 1 };
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}
/// For `{` at `i` and `}` at `z` around text that is no value
pub fn braces(i: usize, z: usize, inner: &str, line: usize) -> Diag {
    let m = format!("`{{` in a $\"...\" string starts a value, as in $\"n = {{n}}\", and `{inner}` is not one; write `{{{{` and `}}}}` for braces");
    let d = Diag::new("FDG0001", Span { s: i, e: z + 1, line }, m);
    let t = inner.trim_start();
    // only for what is surely text, such as JSON
    if t.starts_with(['"', '\\', '\'']) || t.chars().next().is_some_and(|c| !c.is_ascii() || c.is_ascii_punctuation() && !"([-!~_".contains(c)) {
        return d.fix(i, z + 1, format!("{{{{{inner}}}}}"));
    }
    d
}

/// Reads 'a' at the start of `s`: its byte and length, or a message, the length of the bad text and a fix.
fn char_lit(s: &str) -> Result<(u8, usize), (String, usize, Option<String>)> {
    let b = s.as_bytes();
    if b.get(1) == Some(&b'\\') {
        let v = match b.get(2) {
            Some(b'n') => b'\n',
            Some(b't') => b'\t',
            Some(b'r') => b'\r',
            Some(b'0') => 0,
            Some(c @ (b'\'' | b'"' | b'\\')) => *c,
            _ => return Err(("unknown escape; allowed: \\n \\t \\r \\0 \\' \\\" \\\\".into(), 2, None)),
        };
        if b.get(3) == Some(&b'\'') {
            return Ok((v, 4));
        }
    } else if b.len() > 2 && b[1].is_ascii() && b[1] != b'\n' && b[1] != b'\'' && b[2] == b'\'' {
        return Ok((b[1], 3));
    }
    let line = s.lines().next().unwrap_or("");
    let Some(n) = line[1..].find('\'').map(|n| n + 2) else {
        return Err(("a character literal is not closed; write 'a' for one byte or \"...\" for text".into(), line.len(), None));
    };
    let t = &line[1..n - 1];
    Err(match t.chars().count() {
        0 => ("a character literal is empty; write \"\" for an empty string".into(), n, None),
        1 => (format!("`{t}` is not ASCII, so it is more than one byte; write \"{t}\" for text"), n, None),
        _ => {
            // 'it's' is no text in single quotes
            let odd = t.contains(['"', '\\']) || line[n..].starts_with(|c: char| c.is_alphanumeric());
            let fix = if odd { None } else { Some(format!("\"{t}\"")) };
            ("a character literal holds one ASCII character; text needs double quotes".into(), n, fix)
        }
    })
}
