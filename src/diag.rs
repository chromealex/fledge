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
    format!("\"at\":\"{}\"", at_text(map(l), c, map(el), ec))
}

/// The place of an error or fix as JSON shows it in "at": `240:8-30` (line 240, columns 8 to 30, the end
/// column is the first one after the place), `240:8-241:3` across lines, `240:8` for an empty place (where a
/// fix inserts text), `240` for a runtime error, which knows only its line. Lines and columns count from 1.
pub fn at_text(l: usize, c: usize, el: usize, ec: usize) -> String {
    if l != el {
        format!("{l}:{c}-{el}:{ec}")
    } else if c == ec {
        format!("{l}:{c}")
    } else {
        format!("{l}:{c}-{ec}")
    }
}

/// A place read back from "at": line, column, end line, end column; a runtime place (a line only) gives
/// column 0 for both. For tools that read the JSON of check, run and test (fledge lsp).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}
pub fn parse_at(s: &str) -> Option<At> {
    let num = |x: &str| x.parse::<usize>().ok();
    let (start, end) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    let (line, col) = match start.split_once(':') {
        Some((l, c)) => (num(l)?, num(c)?),
        None => (num(start)?, 0),
    };
    let (end_line, end_col) = match end {
        None => (line, col),
        Some(e) => match e.split_once(':') {
            Some((l, c)) => (num(l)?, num(c)?),
            None => (line, num(e)?),
        },
    };
    Some(At { line, col, end_line, end_col })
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
    // advice after "; " that an earlier error of this answer already gave is not given again
    let mut told: Vec<&str> = vec![];
    ds
        .iter()
        .enumerate()
        .filter(|(i, _)| shown[*i])
        .map(|(i, d)| (d, &more[i]))
        .map(|(d, more)| {
            let msg = match d.msg.split_once("; ") {
                Some((head, tail)) if tail.len() >= 40 && told.contains(&tail) => format!("{head}; as above"),
                Some((_, tail)) if tail.len() >= 40 => {
                    told.push(tail);
                    d.msg.clone()
                }
                _ => d.msg.clone(),
            };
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
                esc(&msg),
                range(src, d.span.s, d.span.e),
                esc(text),
                fix
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        for (t, a) in [("240:8-30", (240, 8, 240, 30)), ("240:8-241:3", (240, 8, 241, 3)), ("11:11", (11, 11, 11, 11)), ("44", (44, 0, 44, 0))] {
            let p = parse_at(t).unwrap();
            assert_eq!((p.line, p.col, p.end_line, p.end_col), a);
            if p.col > 0 {
                assert_eq!(at_text(p.line, p.col, p.end_line, p.end_col), t);
            }
        }
        assert!(parse_at("x:1").is_none());
    }
}
