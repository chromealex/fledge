use crate::diag::{Diag, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Int(u128),
    Float(f64),
    Str(String),
    Id(String),
    Kw(&'static str),
    P(&'static str),
    /// A part of a string with values in it, which a `{` ends: the text, the source between the braces, and
    /// whether a `$` stood before the `{`, and whether this is the first part. The tokens of the value follow.
    /// The span is the text in the source.
    Fmt(String, String, bool, bool),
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
            T::Fmt(s, x, d, f) => T::Fmt(std::mem::take(s), std::mem::take(x), *d, *f),
            t => t.clone(),
        };
        Tok { t, ..*self }
    }
}

pub const KEYWORDS: &[&str] = &[
    "fn", "struct", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break",
    "continue", "assert", "true", "false", "match",
];
const PUNCT: &[&str] = &[
    "<<=", ">>=", "&=", "|=", "^=", "<<", ">>", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "->", "=>", "..", "::", "??", "?", "+",
    "-", "*", "/", "%", "<", ">", "=", "!", "&", "|", "^", "(", ")", "{", "}", "[", "]", ",", ":",
    ".", ";", "~", "@",
];

/// Reads `src` from the offset `i` on, which is in this line.
pub fn lex_from(src: &str, mut i: usize, mut line: usize) -> Result<Vec<Tok>, Diag> {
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
                T::Float(txt.parse().unwrap())
            } else {
                T::Int(txt.parse().map_err(|_| Diag::new("FDG0001", sp, "this number is too large for every type"))?)
            }
        } else if c == b'"' {
            i += 1;
            let mut v = String::new();
            // start of the text since the last value, and whether one came before
            let (mut from, mut parts) = (i, false);
            let mut escaped = 0; // end of the last escape, so that \${ is no `$` habit
            loop {
                if i >= b.len() || b[i] == b'\n' {
                    return Err(Diag::new("FDG0001", Span { s, e: i, line }, "string is not closed on this line; use \\n for a line break"));
                }
                match b[i] {
                    b'"' => {
                        i += 1;
                        break;
                    }
                    b'{' | b'}' if b.get(i + 1) == Some(&b[i]) => {
                        v.push(b[i] as char);
                        i += 2;
                    }
                    b'}' => {
                        let m = "a `}` in a string is written `}}`; `{` and `}` put a value into text: \"n = {n}\"";
                        return Err(Diag::new("FDG0001", Span { s: i, e: i + 1, line }, m).fix(i, i + 1, "}}"));
                    }
                    b'{' => {
                        let Some(z) = closing(b, i) else {
                            let m = "`{` in a string starts a value, as in \"n = {n}\", but it is not closed; write `{{` for a brace";
                            return Err(Diag::new("FDG0001", Span { s: i, e: i + 1, line }, m).fix(i, i + 1, "{{"));
                        };
                        let inner = &src[i + 1..z];
                        let dollar = b[i - 1] == b'$' && escaped != i;
                        if dollar {
                            v.pop();
                        }
                        out.push(Tok { t: T::Fmt(std::mem::take(&mut v), inner.to_string(), dollar, !parts), sp: Span { s: from, e: i, line }, nl });
                        nl = false;
                        // `{}` and `{:?}` of other languages stay empty; the parser reports them
                        if inner.trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                            // a count in a regex, such as \\d{4}, is not meant as the number 4
                            let m = format!("a value in a string cannot start with a digit; for the text {{{inner}}}, as in a regex, write {{{{{inner}}}}}");
                            return Err(Diag::new("FDG0001", Span { s: i, e: z + 1, line }, m).fix(i, z + 1, format!("{{{{{inner}}}}}")));
                        }
                        if inner.trim_start().starts_with('"') {
                            // "{" + x + "}" was meant, or text in a value that could be written directly
                            return Err(braces(i, z, inner, line));
                        }
                        if !inner.trim().is_empty() && !inner.trim_start().starts_with(':') {
                            let mut t = lex_from(&src[..z], i + 1, line).map_err(|_| braces(i, z, inner, line))?;
                            t.pop(); // the end
                            t.iter_mut().for_each(|t| t.nl = false);
                            out.extend(t);
                        }
                        i = z + 1;
                        (from, parts) = (i, true);
                    }
                    b'\\' => {
                        let r = match b.get(i + 1) {
                            Some(b'n') => '\n',
                            Some(b't') => '\t',
                            Some(b'r') => '\r',
                            Some(b'0') => '\0',
                            Some(b'"') => '"',
                            Some(b'\\') => '\\',
                            Some(b'$') => '$',
                            Some(b'(') if src[i..].find(')').is_some_and(|z| !src[i..i + z].contains(['\n', '"'])) => {
                                // Swift's "\(x)"
                                let z = i + src[i..].find(')').unwrap();
                                let d = Diag::new("FDG0003", Span { s: i, e: z + 1, line }, "a value goes into a string as {x}");
                                return Err(d.fix(i, z + 1, format!("{{{}}}", &src[i + 2..z])));
                            }
                            _ => return Err(Diag::new("FDG0001", Span { s: i, e: i + 1, line }, "unknown escape; allowed: \\n \\t \\r \\0 \\\" \\\\ \\$, and {{ }} for braces")),
                        };
                        v.push(r);
                        i += 2;
                        escaped = i;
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
        } else if c == b'$' && b.get(i + 1) == Some(&b'"') {
            // C#'s $"..."
            let d = Diag::new("FDG0003", Span { s: i, e: i + 1, line }, "a string takes values as \"n = {n}\" without `$`");
            return Err(d.fix(i, i + 1, ""));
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
    let m = format!("`{{` in a string starts a value, as in \"n = {{n}}\", and `{inner}` is not one; write `{{{{` and `}}}}` for braces");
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
            let fix = if odd { None } else { Some(format!("\"{}\"", t.replace('{', "{{").replace('}', "}}"))) };
            ("a character literal holds one ASCII character; text needs double quotes".into(), n, fix)
        }
    })
}
