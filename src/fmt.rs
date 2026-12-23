//! `fledge fmt`: one tab per block level, no blanks around binary operators (`a+b`, `i<n&&ok`), no blanks at the
//! ends of lines, one newline at the end of the file. Blanks stay around `=`, `+=` and the other assignments,
//! `=>`, `->` and after `,`. Lines are neither joined nor split, and the text of strings stays as it is.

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
    // the line before was the head of a loop, or a clause of it, without its `{`
    let mut loop_head = false;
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
                    out.push_str(tight(&line[e..]).trim_end());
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
        // `requires` and `ensures` on lines of their own below a signature (spec/contracts.md)
        if open.is_empty() && ["requires ", "ensures "].iter().any(|w| code.starts_with(w)) {
            level = 1;
        }
        // `invariant` and `decreases` on lines of their own below the head of a loop (spec/verify.md)
        let clause = ["invariant ", "decreases "].iter().any(|w| code.starts_with(w));
        if clause && loop_head {
            level += 1;
        }
        loop_head = (clause && loop_head || ["while ", "for "].iter().any(|w| code.starts_with(w))) && !code.trim_end().ends_with('{');
        let (_, after) = scan(code, 0, At::Code, &mut open, n);
        at = after;
        for _ in 0..level {
            out.push('\t');
        }
        let code = tight(code);
        if at == At::Code {
            out.push_str(code.trim_end());
            more = continues(&code);
        } else {
            out.push_str(&code); // blanks at the end are text of the string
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
    if c.ends_with("++") || c.ends_with("--") {
        return false; // `x++` is a whole statement
    }
    if c.contains(['"', '\'']) && c.ends_with(['"', '\'']) {
        return false;
    }
    c.ends_with(['+', '-', '*', '/', '%', '=', '<', '>', '&', '|', '^', '.']) && !c.ends_with("//")
}

/// The binary operators that `fledge fmt` writes without blanks around them.
const TIGHT: &[&str] = &["+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "??", "&", "|", "^", "<<", ">>", ".."];
/// Words after which an operator is unary: `return -1`.
const BEFORE_UNARY: &[&str] = &[
    "fn", "let", "var", "if", "else", "while", "for", "in", "return", "break", "continue", "assert", "match", "test", "struct",
    "enum", "use", "const", "spawn", "parallel", "fail", "extern", "link", "and", "or", "not",
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Blank,
    Word,
    /// a string or a character
    Text,
    Punct,
    /// a comment, or the rest of a line that a string continues past
    Rest,
}

/// Splits the code of a line into tokens, blanks included.
fn tokens(line: &str) -> Vec<(Kind, &str)> {
    let b = line.as_bytes();
    let mut v = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let s = i;
        let kind = match c {
            b' ' | b'\t' => {
                while i < b.len() && matches!(b[i], b' ' | b'\t') {
                    i += 1;
                }
                Kind::Blank
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = b.len();
                Kind::Rest
            }
            b'\'' => {
                let len = if b.get(i + 1) == Some(&b'\\') { 4 } else { 3 };
                if b.get(i + len - 1) == Some(&b'\'') {
                    i += len;
                    Kind::Text
                } else {
                    i += 1;
                    Kind::Punct
                }
            }
            b'$' | b'@' | b'"' if {
                let mut q = i;
                while q < b.len() && q < i + 2 && matches!(b[q], b'$' | b'@') {
                    q += 1;
                }
                b.get(q) == Some(&b'"')
            } =>
            {
                let mut q = i;
                while matches!(b[q], b'$' | b'@') {
                    q += 1;
                }
                let (dollar, verbatim) = (b[i..q].contains(&b'$'), b[i..q].contains(&b'@'));
                match string(b, q + 1, dollar, verbatim) {
                    Some(e) => {
                        i = e;
                        Kind::Text
                    }
                    None => {
                        i = b.len();
                        Kind::Rest
                    }
                }
            }
            c if c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80) {
                    i += 1;
                }
                Kind::Word
            }
            _ => {
                i += crate::lexer::PUNCT.iter().find(|p| line[i..].starts_with(**p)).map_or(1, |p| p.len());
                Kind::Punct
            }
        };
        v.push((kind, &line[s..i]));
    }
    v
}

/// Whether a token ends a value, so that an operator after it is binary.
fn ends_value(t: (Kind, &str)) -> bool {
    match t.0 {
        Kind::Word => !BEFORE_UNARY.contains(&t.1),
        Kind::Text => true,
        Kind::Punct => matches!(t.1, ")" | "]" | "?"),
        _ => false,
    }
}

/// Whether `a` and `b` written together still read as the same two tokens, and not as `++`, `--` or `//`.
fn joins(a: &str, b: &str) -> bool {
    let j = format!("{a}{b}");
    let longest = crate::lexer::PUNCT.iter().filter(|p| j.starts_with(**p)).map(|p| p.len()).max().unwrap_or(0);
    let pair = format!("{}{}", &a[a.len() - 1..], &b[..1]);
    longest <= a.len() && !matches!(pair.as_str(), "++" | "--" | "//" | "/*")
}

/// The code of a line without blanks around its binary operators.
fn tight(line: &str) -> String {
    let t = tokens(line);
    // the operators in a binary place: a value before them and a token after them
    let near = |k: usize, step: isize| {
        let mut j = k as isize + step;
        while j >= 0 && (j as usize) < t.len() && t[j as usize].0 == Kind::Blank {
            j += step;
        }
        (j >= 0 && (j as usize) < t.len()).then(|| t[j as usize])
    };
    let binary: Vec<bool> = (0..t.len())
        .map(|k| {
            t[k].0 == Kind::Punct
                && TIGHT.contains(&t[k].1)
                && near(k, -1).is_some_and(ends_value)
                // `c ? -1 : 1`: a `?` with a blank after it is the ternary one, and a value starts after it
                && !(k > 0 && t[k - 1].0 == Kind::Blank && near(k, -1).is_some_and(|p| p == (Kind::Punct, "?")))
                && near(k, 1).is_some_and(|n| n.0 != Kind::Rest)
        })
        .collect();
    // `a; b`: no blank before a `;` that separates statements, one after it, and none at the end of a line
    let semi = |k: usize| t.get(k).is_some_and(|x| *x == (Kind::Punct, ";"));
    let last = |k: usize| t[k + 1..].iter().all(|x| matches!(x.0, Kind::Blank | Kind::Rest));
    let mut out = String::with_capacity(line.len());
    for (k, tok) in t.iter().enumerate() {
        if semi(k) && last(k) && k > 0 {
            if t[k + 1..].iter().all(|x| x.0 == Kind::Blank) {
                while out.ends_with([' ', '\t']) {
                    out.pop();
                }
            }
            continue;
        }
        if tok.0 == Kind::Blank && (semi(k + 1) || k > 0 && semi(k - 1) && !last(k - 1)) && k > 0 {
            if semi(k - 1) {
                out.push(' ');
            }
            continue;
        }
        if semi(k) && !semi(k + 1) && t.get(k + 1).is_some_and(|x| x.0 != Kind::Blank) {
            out.push_str("; ");
            continue;
        }
        if tok.0 == Kind::Blank && k > 0 && k + 1 < t.len() {
            let (a, b) = (t[k - 1], t[k + 1]);
            let joined = (binary[k - 1] || binary[k + 1]) && b.0 != Kind::Rest && (a.0 != Kind::Punct || b.0 != Kind::Punct || joins(a.1, b.1));
            if joined {
                continue;
            }
        }
        out.push_str(tok.1);
    }
    out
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
    fn contracts() {
        let src = "fn f(n: int) -> int\nrequires n > 0\n        ensures result > n {\nreturn n + 1\n}\n";
        let want = "fn f(n: int) -> int\n\trequires n>0\n\tensures result>n {\n\treturn n+1\n}\n";
        assert_eq!(format(src), want);
    }

    #[test]
    fn operators() {
        for (src, want) in [
            ("let x = a + b * (c - 1)", "let x = a+b*(c-1)"),
            ("if i < n && !done || x >= 2 {", "if i<n&&!done||x>=2 {"),
            ("x += y - -1", "x += y- -1"),
            ("return -1", "return -1"),
            ("f(a, -b) ?? c", "f(a, -b)??c"),
            ("s = \"a + b\" + t // a + b", "s = \"a + b\"+t // a + b"),
            ("let s = a +", "let s = a +"),
            ("\t&& b", "\t&& b"),
            ("match x { 1 | 2 => a - b, _ => 0 }", "match x { 1|2 => a-b, _ => 0 }"),
            ("for i in 0 .. n {", "for i in 0..n {"),
            ("var a = 0 ;var b = 1", "var a = 0; var b = 1"),
            ("for 2 { a += 1;b += 2 }", "for 2 { a += 1; b += 2 }"),
            ("print(a);", "print(a)"),
            ("print(\"x;y\")   ;", "print(\"x;y\")"),
            ("f(a);  // done", "f(a)  // done"),
            ("x = $\"{a + b}\" + 'c'", "x = $\"{a + b}\"+'c'"),
            ("y = a < -b", "y = a<-b"),
        ] {
            assert_eq!(super::tight(src), want, "{src}");
        }
        let src = "fn main() {\n\tvar i = 0\n\ti++\n\tprint(i)\n}\n";
        assert_eq!(format(src), src);
    }

    #[test]
    fn line_ends() {
        let crlf = "fn main() {\r\n    let s = @\"a\r\nb\"   \r\n}\r\n\r\n";
        assert_eq!(format(crlf), "fn main() {\r\n\tlet s = @\"a\r\nb\"\r\n}\r\n");
        assert_eq!(format("fn main() {\n  f()\r\n}\n"), "fn main() {\n\tf()\n}\n");
    }
}
