//! Errors, their automatic fixes, and JSON output.
use crate::modules::Files;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    pub s: usize,
    pub e: usize,
    pub line: usize,
}
impl Span {
    pub fn to(self, o: Span) -> Span {
        Span { s: self.s, e: o.e, line: self.line }
    }
}

/// Replace bytes `s..e` of the source with `text`.
#[derive(Clone, Debug)]
pub struct Fix {
    pub s: usize,
    pub e: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub code: &'static str,
    pub msg: String,
    pub span: Span,
    pub fix: Option<Fix>,
}
impl Diag {
    pub fn new(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { code, msg: msg.into(), span, fix: None }
    }
    pub fn fix(mut self, s: usize, e: usize, text: impl Into<String>) -> Diag {
        self.fix = Some(Fix { s, e, text: text.into() });
        self
    }
}

pub fn esc(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// 1-based line and column (column counts characters).
fn pos(src: &str, off: usize) -> (usize, usize) {
    let mut off = off.min(src.len());
    while !src.is_char_boundary(off) {
        off -= 1; // a span that ends inside a character
    }
    let before = &src[..off];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].chars().count() + 1)
}

fn range(src: &str, s: usize, e: usize, map: &dyn Fn(usize) -> usize) -> String {
    let (l, c) = pos(src, s);
    let (el, ec) = pos(src, e);
    let (l, el) = (map(l), map(el));
    // most spans end in the line they start in: then end_line is left out
    if l == el {
        format!("\"line\":{l},\"col\":{c},\"end_col\":{ec}")
    } else {
        format!("\"line\":{l},\"col\":{c},\"end_line\":{el},\"end_col\":{ec}")
    }
}

/// The main file is named once, in front; an error in another file of the program has its own "file".
pub fn report(files: &Files, ds: &[Diag]) -> String {
    report_lines(files, ds, &|l| l)
}
/// The same, with `map` applied to the lines of the main file: for a program that `fledge eval` made.
pub fn report_lines(files: &Files, ds: &[Diag], map: &dyn Fn(usize) -> usize) -> String {
    format!("{{\"ok\":false,\"file\":{},\"errors\":[{}]{}}}", esc(&files.all[0].shown), items(files, ds, map).join(","), warnings(files))
}
/// `,"warnings":[...]` for the FDG2xxx of the program, or nothing.
pub fn warnings(files: &Files) -> String {
    if files.warns.is_empty() {
        return String::new();
    }
    format!(",\"warnings\":[{}]", items(files, &files.warns, &|l| l).join(","))
}
fn items(files: &Files, ds: &[Diag], map: &dyn Fn(usize) -> usize) -> Vec<String> {
    // an error without a fix that repeats an earlier one (same code, message and file) is not shown again:
    // its line goes into "more_lines" of the first one
    let same = |a: &Diag, b: &Diag| a.code == b.code && a.msg == b.msg && a.fix.is_none() && b.fix.is_none() && files.at(a.span.s) == files.at(b.span.s);
    let mut more: Vec<Vec<usize>> = vec![vec![]; ds.len()];
    let mut shown = vec![true; ds.len()];
    for (i, d) in ds.iter().enumerate() {
        if let Some(j) = (0..i).find(|&j| shown[j] && same(&ds[j], d)) {
            shown[i] = false;
            let f = &files.all[files.at(d.span.s)];
            let l = pos(&files.src[f.base..f.end], d.span.s - f.base).0;
            more[j].push(if files.at(d.span.s) == 0 { map(l) } else { l });
        }
    }
    ds
        .iter()
        .enumerate()
        .filter(|(i, _)| shown[*i])
        .map(|(i, d)| (d, &more[i]))
        .map(|(d, more)| {
            let k = files.at(d.span.s);
            let f = &files.all[k];
            let (src, file) = (&files.src[f.base..f.end], if k > 0 { format!(",\"file\":{}", esc(&f.shown)) } else { String::new() });
            let map = |l: usize| if k == 0 { map(l) } else { l };
            let range = |src: &str, s: usize, e: usize| range(src, s - f.base, e - f.base, &map);
            let pos = |src: &str, off: usize| pos(src, off - f.base);
            let text = src.lines().nth(pos(src, d.span.s).0 - 1).unwrap_or("").trim();
            let fix = d.fix.as_ref().map_or(String::new(), |f| {
                format!(",\"fix\":{{{},\"replace_with\":{}}}", range(src, f.s, f.e), esc(&f.text))
            });
            let more = if more.is_empty() { String::new() } else { format!(",\"more_lines\":{:?}", more) };
            format!(
                "{{\"code\":\"{}\",\"message\":{}{file},{},\"source\":{}{}{more}}}",
                d.code,
                esc(&d.msg),
                range(src, d.span.s, d.span.e),
                esc(text),
                fix
            )
        })
        .collect()
}
