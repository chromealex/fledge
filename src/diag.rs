//! Errors, their automatic fixes, and JSON output.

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
    let off = off.min(src.len());
    let before = &src[..off];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].chars().count() + 1)
}

fn range(src: &str, s: usize, e: usize) -> String {
    let (l, c) = pos(src, s);
    let (el, ec) = pos(src, e);
    format!("\"line\":{l},\"col\":{c},\"end_line\":{el},\"end_col\":{ec}")
}

pub fn report(file: &str, src: &str, ds: &[Diag]) -> String {
    let items: Vec<String> = ds
        .iter()
        .map(|d| {
            let text = src.lines().nth(pos(src, d.span.s).0 - 1).unwrap_or("").trim();
            let fix = d.fix.as_ref().map_or(String::new(), |f| {
                format!(",\"fix\":{{{},\"replace_with\":{}}}", range(src, f.s, f.e), esc(&f.text))
            });
            format!(
                "{{\"code\":\"{}\",\"message\":{},{},\"source\":{}{}}}",
                d.code,
                esc(&d.msg),
                range(src, d.span.s, d.span.e),
                esc(text),
                fix
            )
        })
        .collect();
    format!("{{\"ok\":false,\"file\":{},\"errors\":[{}]}}", esc(file), items.join(","))
}
