//! Errors, their automatic fixes, and JSON output.
use crate::modules::Files;
use std::collections::HashMap;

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
    format!("{{\"ok\":false,\"file\":{}{}{}}}", esc(&files.all[0].shown), list(files, ds, map, "errors"), warnings(files))
}
/// `,"warnings":[...]` for the FDG2xxx of the program, or nothing.
pub fn warnings(files: &Files) -> String {
    if files.warns.is_empty() { String::new() } else { list(files, &files.warns, &|l| l, "warnings") }
}

/// So many errors are shown, and so many warnings. What reads the output, mostly an agent, has limited room, and the
/// first ones matter most. `fledge fix` and the language server do not use this text; they work with all of them.
pub const SHOWN: usize = 50;
/// Characters of a line that are shown.
const WIDE: usize = 160;
/// A longer fix is not shown (`fledge fix` applies it), a longer message is cut.
const LONG: usize = 2000;

/// `,"errors":[...]` in the order of the files, and `,"errors_total":N` when some are left out.
fn list(files: &Files, ds: &[Diag], map: &dyn Fn(usize) -> usize, what: &str) -> String {
    let mut ds: Vec<&Diag> = ds.iter().collect();
    ds.sort_by_key(|d| d.span.s);
    // an error without a fix that repeats an earlier one (same code, message and file) is not shown again:
    // its line goes into "more_lines" of the first one
    let mut first: HashMap<(&str, &str, usize), usize> = HashMap::new();
    let mut shown: Vec<(&Diag, Vec<usize>)> = vec![];
    let mut starts: HashMap<usize, Vec<usize>> = HashMap::new(); // of the lines of a file
    let mut cut = false;
    for d in &ds {
        let k = files.at(d.span.s);
        let known = if d.fix.is_none() { first.get(&(d.code, d.msg.as_str(), k)).copied() } else { None };
        if let Some(j) = known {
            let more = &mut shown[j].1;
            if more.len() < SHOWN {
                let f = &files.all[k];
                let starts = starts.entry(k).or_insert_with(|| files.src[f.base..f.end].match_indices('\n').map(|(i, _)| i + 1).collect());
                let l = starts.partition_point(|&i| i <= d.span.s - f.base) + 1;
                more.push(if k == 0 { map(l) } else { l });
            } else {
                cut = true;
            }
        } else if shown.len() < SHOWN {
            if d.fix.is_none() {
                first.insert((d.code, &d.msg, k), shown.len());
            }
            shown.push((d, vec![]));
        } else {
            cut = true;
        }
    }
    let one = |(d, more): &(&Diag, Vec<usize>)| {
        let k = files.at(d.span.s);
        let f = &files.all[k];
        let (src, file) = (&files.src[f.base..f.end], if k > 0 { format!(",\"file\":{}", esc(&f.shown)) } else { String::new() });
        let map = |l: usize| if k == 0 { map(l) } else { l };
        let range = |s: usize, e: usize| range(src, s - f.base, e - f.base, &map);
        let fix = match &d.fix {
            None => String::new(),
            Some(f) if f.text.len() > LONG => ",\"fix_omitted\":true".into(),
            Some(f) => format!(",\"fix\":{{{},\"replace_with\":{}}}", range(f.s, f.e), esc(&f.text)),
        };
        let more = if more.is_empty() { String::new() } else { format!(",\"more_lines\":{more:?}") };
        let (text, from) = quote(src, d.span.s - f.base, d.span.e.max(d.span.s) - f.base);
        let from = if from > 0 { format!(",\"source_from\":{from}") } else { String::new() };
        let msg = if d.msg.len() > LONG { esc(&(d.msg.chars().take(LONG).collect::<String>() + "…")) } else { esc(&d.msg) };
        format!("{{\"code\":\"{}\",\"message\":{msg}{file},{},\"source\":{}{from}{fix}{more}}}", d.code, range(d.span.s, d.span.e), esc(&text))
    };
    let total = if cut { format!(",\"{what}_total\":{}", ds.len()) } else { String::new() };
    format!(",\"{what}\":[{}]{total}", shown.iter().map(one).collect::<Vec<_>>().join(","))
}

/// The line of the place `s..e` without the space around it. Of a long line only the part around the place, with … where
/// it is cut; then also the column of the first character shown, so that "at" can be found in it (0: not cut in front).
fn quote(src: &str, s: usize, e: usize) -> (String, usize) {
    let (line, col) = pos(src, s);
    let full = src.lines().nth(line - 1).unwrap_or("");
    let text = full.trim();
    let len = text.chars().count();
    if len <= WIDE {
        return (text.to_string(), 0);
    }
    let indent = full.chars().take_while(|c| c.is_whitespace()).count();
    let at = (col - 1).saturating_sub(indent).min(len);
    let (to, end) = pos(src, e);
    let wide = if to == line { end.saturating_sub(col) } else { len - at };
    // the place in the middle; one that does not fit shows its start, and a little of what is before it
    let before = if wide < WIDE { (WIDE - wide) / 2 } else { WIDE / 4 };
    let from = at.saturating_sub(before).min(len - WIDE);
    let part: String = text.chars().skip(from).take(WIDE).collect();
    let (a, b) = (if from > 0 { "…" } else { "" }, if from + WIDE < len { "…" } else { "" });
    (format!("{a}{part}{b}"), if from > 0 { indent + from + 1 } else { 0 })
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
