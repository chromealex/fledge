//! `fledge fmt`: one tab per block level, no blanks at the ends of lines, one newline at the end of the file.
//! Nothing else changes: lines are neither joined nor split, and the text of strings stays as it is.

/// Where a line ends in the scan: in code, or inside a @"..." string that goes on in the next line.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Code,
    /// inside a verbatim string; whether it is also a $-string
    Verbatim(bool),
}

/// `src`, formatted. A file keeps its own line ends: when its first line ends with \r\n, every line does
/// (also in verbatim strings, as the file had them); otherwise every line ends with \n.
pub fn format(src: &str) -> String {
    if src.find('\n').is_some_and(|i| i > 0 && src.as_bytes()[i - 1] == b'\r') {
        return format_lf(&src.replace("\r\n", "\n")).replace('\n', "\r\n");
    }
    format_lf(src)
}

fn format_lf(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    // the line and the sign of each open bracket
    let mut open: Vec<(usize, u8)> = vec![];
    let mut at = At::Code;
    // the code line before ends with an operator, so this one goes on with it
    let mut more = false;
    let mut lines: Vec<&str> = src.split('\n').collect();
    while lines.len() > 1 && lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        if n == 0 && line.starts_with("#!") {
            out.push_str(line.trim_end());
            continue;
        }
        if at != At::Code {
            // a line of a verbatim string stays as it is, up to where the string ends
            let (end, after) = scan(line, 0, at, &mut open, n);
            at = after;
            match end {
                Some(e) if after == At::Code => {
                    out.push_str(&line[..e]);
                    out.push_str(line[e..].trim_end());
                    more = continues(&line[e..]);
                }
                _ => out.push_str(line),
            }
            continue;
        }
        let code = line.trim_start_matches([' ', '\t']);
        if code.trim_end().is_empty() {
            continue;
        }
        let closers = code.bytes().take_while(|c| matches!(c, b')' | b']' | b'}')).count();
        let kept = open.len().saturating_sub(closers);
        let mut level = levels(&open[..kept]);
        // inside ( ) and [ ] the brackets already indent a long expression
        if more && closers == 0 && open.last().is_none_or(|o| o.1 == b'{') {
            level += 1;
        }
        let (_, after) = scan(code, 0, At::Code, &mut open, n);
        at = after;
        for _ in 0..level {
            out.push('\t');
        }
        if at == At::Code {
            out.push_str(code.trim_end());
            more = continues(code);
        } else {
            out.push_str(code); // blanks at the end are text of the string
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Block levels of the open brackets: brackets opened on one line count once, as in `f([`.
fn levels(open: &[(usize, u8)]) -> usize {
    open.iter().enumerate().filter(|(i, l)| *i == 0 || open[i - 1].0 != l.0).count()
}

/// Whether the code of a line ends with an operator, so that the next line continues it.
fn continues(code: &str) -> bool {
    let c = match code.find("//") {
        Some(i) if !code[..i].contains(['"', '\'']) => &code[..i],
        _ => code,
    };
    let c = c.trim_end();
    if c.contains(['"', '\'']) && c.ends_with(['"', '\'']) {
        return false;
    }
    c.ends_with(['+', '-', '*', '/', '%', '=', '<', '>', '&', '|', '^', '.']) && !c.ends_with("//")
}

/// Scans `line` from `i`, starting in `at`, and keeps `open` up to date. Gives where a verbatim string that
/// came from the line before ends, and where the line ends.
fn scan(line: &str, mut i: usize, mut at: At, open: &mut Vec<(usize, u8)>, n: usize) -> (Option<usize>, At) {
    let b = line.as_bytes();
    let mut first_end = None;
    while i < b.len() {
        if let At::Verbatim(dollar) = at {
            match string(b, i, dollar, true) {
                Some(e) => {
                    i = e;
                    at = At::Code;
                    first_end.get_or_insert(e);
                    continue;
                }
                None => return (first_end, at),
            }
        }
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => break,
            b'\'' => {
                // a character: 'a' or '\n'
                let len = if b.get(i + 1) == Some(&b'\\') { 4 } else { 3 };
                i += if b.get(i + len - 1) == Some(&b'\'') { len } else { 1 };
            }
            b'$' | b'@' | b'"' => {
                let mut q = i;
                while q < b.len() && q < i + 2 && matches!(b[q], b'$' | b'@') {
                    q += 1;
                }
                if b.get(q) != Some(&b'"') {
                    i += 1;
                    continue;
                }
                let (dollar, verbatim) = (b[i..q].contains(&b'$'), b[i..q].contains(&b'@'));
                match string(b, q + 1, dollar, verbatim) {
                    Some(e) => i = e,
                    None if verbatim => return (first_end, At::Verbatim(dollar)),
                    None => return (first_end, At::Code), // not closed: an error the compiler reports
                }
            }
            c @ (b'(' | b'[' | b'{') => {
                open.push((n, c));
                i += 1;
            }
            b')' | b']' | b'}' => {
                open.pop();
                i += 1;
            }
            _ => i += 1,
        }
    }
    (first_end, at)
}

/// The end of a string whose text starts at `i`, after its closing quote; None if it goes past the line.
fn string(b: &[u8], mut i: usize, dollar: bool, verbatim: bool) -> Option<usize> {
    while i < b.len() {
        match b[i] {
            b'"' if verbatim && b.get(i + 1) == Some(&b'"') => i += 2,
            b'"' => return Some(i + 1),
            b'\\' if !verbatim => i += 2,
            b'{' | b'}' if dollar && b.get(i + 1) == Some(&b[i]) => i += 2,
            b'{' if dollar => i = value(b, i)?,
            _ => i += 1,
        }
    }
    None
}

/// After the `}` that closes the value at `i` in a $-string, skipping strings inside.
fn value(b: &[u8], i: usize) -> Option<usize> {
    let (mut k, mut depth) = (i + 1, 1);
    while k < b.len() {
        match b[k] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k + 1);
                }
            }
            b'"' | b'$' | b'@' => {
                let mut q = k;
                while q < b.len() && matches!(b[q], b'$' | b'@') {
                    q += 1;
                }
                if b.get(q) == Some(&b'"') {
                    let (d, v) = (b[k..q].contains(&b'$'), b[k..q].contains(&b'@'));
                    k = string(b, q + 1, d, v)?;
                    continue;
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn blocks_and_strings() {
        let src = "fn main() {\n    let s = @\"a {\n  b  \n\"\n  if x {\n        print(s)   \n    }\n}\n\n\n";
        let want = "fn main() {\n\tlet s = @\"a {\n  b  \n\"\n\tif x {\n\t\tprint(s)\n\t}\n}\n";
        assert_eq!(format(src), want);
        assert_eq!(format(want), want);
    }

    #[test]
    fn line_ends() {
        let crlf = "fn main() {\r\n    let s = @\"a\r\nb\"   \r\n}\r\n\r\n";
        assert_eq!(format(crlf), "fn main() {\r\n\tlet s = @\"a\r\nb\"\r\n}\r\n");
        assert_eq!(format("fn main() {\n  f()\r\n}\n"), "fn main() {\n\tf()\n}\n");
    }
}
