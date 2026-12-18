//! `fledge explain CODE`: what an error code means, written for an agent: a short text, a wrong example, the
//! fixed one, and whether `fledge fix` repairs it. The entries are the sections of spec/codes.md (checked by
//! tests/explain.sh: every code the compiler or runtime gives has one, and its examples do what they say).

/// Every documented code, in the order of spec/codes.md.
pub fn codes() -> Vec<&'static str> {
    let page = crate::stdlib::TOPICS.iter().find(|t| t.0 == "codes").map_or("", |t| t.1);
    page.split("\n## ").skip(1).map(|e| &e[..7]).collect()
}

/// `FDG0003`, `fdg3`, `0003` and `3` all name FDG0003.
pub fn normalize(arg: &str) -> Option<String> {
    let a = arg.trim();
    let digits = if a.len() >= 3 && a[..3].eq_ignore_ascii_case("FDG") { &a[3..] } else { a };
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("FDG{:0>4}", digits))
}

/// The entry of a code: its section of spec/codes.md (see stdlib::code_entry).
pub fn entry(code: &str) -> Option<String> {
    crate::stdlib::code_entry(code).map(|e| e.trim_end().to_string() + "\n")
}

/// The codes named in a text (such as the JSON of `fledge check`), each once, in order.
pub fn codes_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let b = text.as_bytes();
    for (i, _) in text.match_indices("FDG") {
        let d = &b[i + 3..];
        if d.len() >= 4 && d[..4].iter().all(u8::is_ascii_digit) && d.get(4).is_none_or(|c| !c.is_ascii_digit()) {
            let c = text[i..i + 7].to_string();
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

/// `fledge explain CODE...`, or with no code the codes in standard input (`fledge check f.fdg | fledge explain`).
/// Prints the entries, separated by a blank line. Exit code 2 for an unknown code or no code at all.
pub fn run(args: &[String]) -> i32 {
    let wanted: Vec<String> = if args.is_empty() || args == ["-"] {
        use std::io::{IsTerminal, Read};
        if args.is_empty() && std::io::stdin().is_terminal() {
            eprintln!("usage: fledge explain FDG0005 (or 0005, 5), or pipe the JSON of a fledge command into it");
            return 2;
        }
        let mut s = String::new();
        let _ = std::io::stdin().read_to_string(&mut s);
        let cs = codes_in(&s);
        if cs.is_empty() {
            eprintln!("no FDG code in the input");
            return 2;
        }
        cs
    } else {
        match args.iter().map(|a| normalize(a).ok_or(a)).collect::<Result<Vec<_>, _>>() {
            Ok(cs) => cs,
            Err(a) => {
                eprintln!("`{a}` is not an error code; write FDG0005, 0005 or 5");
                return 2;
            }
        }
    };
    let mut bad = false;
    let mut first = true;
    for c in &wanted {
        match entry(c) {
            Some(e) => {
                if !first {
                    println!();
                }
                first = false;
                print!("{e}");
            }
            None => {
                eprintln!("there is no error code {c}; there are: {}", codes().join(", "));
                bad = true;
            }
        }
    }
    if bad { 2 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for a in ["FDG0003", "fdg0003", "fdg3", "0003", "3", " 3 "] {
            assert_eq!(normalize(a).as_deref(), Some("FDG0003"), "{a}");
        }
        assert_eq!(normalize("1017").as_deref(), Some("FDG1017"));
        for a in ["", "FDG", "12345", "x3", "FDG00a3"] {
            assert_eq!(normalize(a), None, "{a}");
        }
    }

    #[test]
    fn codes_of_json() {
        let j = r#"{"ok":false,"errors":[{"code":"FDG0005","message":"x"},{"code":"FDG0003"},{"code":"FDG0005"}]}"#;
        assert_eq!(codes_in(j), ["FDG0005", "FDG0003"]);
        assert!(codes_in(concat!("FDG", "12345 FDG12")).is_empty());
    }

    #[test]
    fn entries_start_with_their_code() {
        let cs = codes();
        assert!(cs.len() > 40);
        for c in cs {
            assert!(entry(c).unwrap().starts_with(&format!("## {c} ")), "{c}");
        }
        assert_eq!(entry("FDG0003"), entry(&normalize("3").unwrap()));
    }
}
