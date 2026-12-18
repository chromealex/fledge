//! `fledge explain CODE`: what an error code means, written for an agent: a short text, a wrong example, the
//! fixed one, and whether `fledge fix` repairs it. One file per code, spec/codes/FDGxxxx.md (checked by
//! tests/explain.sh: every code the compiler or runtime gives has one, and its examples give that code).

macro_rules! entries {
    ($($c:literal)*) => {
        &[$(($c, include_str!(concat!("../spec/codes/", $c, ".md")))),*]
    };
}

/// Every code and its entry, in order.
pub const ENTRIES: &[(&str, &str)] = entries!(
    "FDG0000" "FDG0001" "FDG0002" "FDG0003" "FDG0004" "FDG0005" "FDG0006" "FDG0007" "FDG0008" "FDG0009"
    "FDG0010" "FDG0011" "FDG0012" "FDG0013" "FDG0014" "FDG0015" "FDG0016"
    "FDG1001" "FDG1002" "FDG1003" "FDG1004" "FDG1005" "FDG1006" "FDG1007" "FDG1008" "FDG1009" "FDG1010"
    "FDG1011" "FDG1012" "FDG1013" "FDG1014" "FDG1015" "FDG1016" "FDG1017" "FDG1018" "FDG1019" "FDG1020"
    "FDG1021"
    "FDG2001" "FDG2002" "FDG2003"
);

/// `FDG0003`, `fdg3`, `0003` and `3` all name FDG0003.
pub fn normalize(arg: &str) -> Option<String> {
    let a = arg.trim();
    let digits = if a.len() >= 3 && a[..3].eq_ignore_ascii_case("FDG") { &a[3..] } else { a };
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("FDG{:0>4}", digits))
}

pub fn entry(code: &str) -> Option<&'static str> {
    ENTRIES.iter().find(|e| e.0 == code).map(|e| e.1)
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
    let codes: Vec<String> = if args.is_empty() || args == ["-"] {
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
    for c in &codes {
        match entry(c) {
            Some(e) => {
                if !first {
                    println!();
                }
                first = false;
                print!("{e}");
            }
            None => {
                let all: Vec<&str> = ENTRIES.iter().map(|e| e.0).collect();
                eprintln!("there is no error code {c}; there are: {}", all.join(", "));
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
        for (c, e) in ENTRIES {
            assert!(e.starts_with(&format!("# {c} ")), "{c}");
        }
    }
}
