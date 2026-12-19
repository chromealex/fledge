//! `fledge outline`: the headers of a file, and the places where a name is used.
use crate::ast::Prog;
use crate::check::nearest;
use crate::diag::{esc, Diag, Span};
use crate::lexer::{lex_from, Tok, T};
use crate::modules::Files;
use std::collections::BTreeMap;

/// A header of `outline`.
pub struct Item {
    /// where its first token (`fn`, `struct`, ...) is in the text
    pub at: usize,
    /// the comment lines above it, each with its line break
    pub doc: String,
    pub text: String,
}

/// The tokens of a file; `#!` and `#include` lines, which would stop the lexer, are skipped.
pub fn tokens(src: &str) -> Result<Vec<Tok>, Diag> {
    lex_from(&clean(src).unwrap_or_else(|| src.into()), 0, 1)
}
fn clean(src: &str) -> Option<String> {
    let blank = |l: &str| if l.starts_with('#') { " ".repeat(l.trim_end_matches('\n').len()) + if l.ends_with('\n') { "\n" } else { "" } } else { l.into() };
    (src.contains("\n#") || src.starts_with('#')).then(|| src.split_inclusive('\n').map(blank).collect())
}

/// The headers of a source text. Works on tokens, so the file need not be complete.
pub fn outline(src: &str) -> Result<String, Diag> {
    let (top, items) = items(src)?;
    Ok(items.iter().fold(top, |s, i| s + &i.doc + &i.text + "\n"))
}

/// The same in parts: the first line of a script with the comment on the whole file, and the headers.
pub fn items(src: &str) -> Result<(String, Vec<Item>), Diag> {
    // `#!/usr/bin/env fledge` stays, so that the outline shows how the file is run
    let bang = if src.starts_with("#!") { src.lines().next().unwrap_or("").to_string() + "\n" } else { String::new() };
    let clean = clean(src);
    let src = clean.as_deref().unwrap_or(src);
    let t = lex_from(src, 0, 1)?;
    let p = |k: usize, s: &str| matches!(t.get(k), Some(Tok { t: T::P(q) | T::Kw(q), .. }) if *q == s);
    let id = |k: usize| match t.get(k) {
        Some(Tok { t: T::Id(n), .. }) => n.as_str(),
        _ => "",
    };
    // the token after the bracket that closes the one at `k`
    let close = |mut k: usize| {
        let mut open = 0;
        loop {
            match t[k].t {
                T::P("(" | "[" | "{") => open += 1,
                T::P(")" | "]" | "}") => open -= 1,
                T::Eof => return k,
                _ => {}
            }
            k += 1;
            if open <= 0 {
                return k;
            }
        }
    };
    let mut out = bang;
    // what the file is about, unless it belongs to the first item
    let first: Vec<&str> = src.lines().map(str::trim).skip_while(|l| l.is_empty()).take_while(|l| l.starts_with("//")).collect();
    if !first.is_empty() && !comment_above(src, t[0].sp.s).starts_with(first[0]) {
        out += &(first.join("\n") + "\n");
    }
    let mut all = vec![];
    let mut k = 0;
    while t[k].t != T::Eof {
        let start = k;
        let word = if p(k, "fn") { "fn" } else if p(k, "struct") { "struct" } else { id(k) };
        let private = id(k + 1).starts_with('_') || word == "extern" && id(k + 2).starts_with('_');
        let mut text = None;
        match word {
            "use" | "allow" => {
                let line = src[t[k].sp.s..].lines().next().unwrap();
                text = Some(line.split("//").next().unwrap().trim().to_string());
                k += 1;
                while !t[k].nl {
                    k += 1;
                }
            }
            "fn" => {
                // up to the `{` of the body; one right after `->` belongs to a map type
                k += 1;
                while t[k].t != T::Eof && !(p(k, "{") && !p(k - 1, "->")) && !(t[k].nl && p(k, "fn")) {
                    k = if p(k, "(") || p(k, "[") || p(k, "{") { close(k) } else { k + 1 };
                }
                text = Some(tidy(src, &t[start..k]));
                if p(k, "{") {
                    k = close(k);
                }
            }
            "link" if matches!(t[k + 1].t, T::Str(_)) => {
                text = Some(tidy(src, &t[k..k + 2]));
                k += 2;
            }
            // to the end of the line: it has no body
            "extern" if p(k + 1, "fn") => {
                k += 2;
                while t[k].t != T::Eof && !t[k].nl {
                    k = if p(k, "(") || p(k, "[") || p(k, "{") { close(k) } else { k + 1 };
                }
                text = Some(tidy(src, &t[start..k]));
            }
            "const" if id(k + 1) != "" => {
                k += 2;
                while t[k].t != T::Eof && !(t[k].nl && !continues(&t[k - 1])) {
                    k = if p(k, "(") || p(k, "[") || p(k, "{") { close(k) } else { k + 1 };
                }
                let mut s = tidy(src, &t[start..k]);
                if s.len() > 100 {
                    let end = (0..90).rev().find(|i| s.is_char_boundary(*i)).unwrap();
                    s.truncate(end);
                    s += " ...";
                }
                text = Some(s);
            }
            "struct" | "enum" if p(k + 2, "{") || word == "struct" && p(k + 2, "[") && p(close(k + 2), "{") => {
                // struct Pair[A, B] { ... }
                let body = if p(k + 2, "[") { close(k + 2) } else { k + 2 };
                k = close(body);
                let pre = if start > 0 && id(start - 1) == "value" && !t[start].nl { "value " } else { "" };
                text = Some(format!("{pre}{word} {} {}", tidy(src, &t[start + 1..body]), members(src, &t[body..k], word == "struct")));
            }
            // spec/interfaces.md: the headers of its functions, and of an `impl` only its first line
            "interface" if id(k + 1) != "" && p(k + 2, "{") => {
                let end = close(k + 2);
                let mut j = k + 3;
                let mut fns = vec![];
                while j + 1 < end {
                    let from = j;
                    j += 1;
                    while j + 1 < end && !(p(j, "{") && !p(j - 1, "->")) && !(t[j].nl && p(j, "fn")) {
                        j = if p(j, "(") || p(j, "[") || p(j, "{") { close(j) } else { j + 1 };
                    }
                    fns.push(format!("\t{}\n", tidy(src, &t[from..j])));
                    if p(j, "{") {
                        j = close(j);
                    }
                }
                text = Some(format!("interface {} {{\n{}}}", id(k + 1), fns.concat()));
                k = end;
            }
            "impl" if id(k + 1) != "" && !t[k + 1].nl => {
                while t[k].t != T::Eof && !p(k, "{") {
                    k += 1;
                }
                text = Some(tidy(src, &t[start..k]));
                k = close(k);
            }
            _ => k = if p(k, "(") || p(k, "[") || p(k, "{") { close(k) } else { k + 1 },
        }
        if let Some(text) = text.filter(|_| !private) {
            all.push(Item { at: t[start].sp.s, doc: comment_above(src, t[start].sp.s), text });
        }
    }
    Ok((out, all))
}

/// Does a statement go on after this token?
pub fn continues(t: &Tok) -> bool {
    matches!(t.t, T::P(p) if !matches!(p, ")" | "]" | "}"))
}

/// The text of some tokens on one line.
pub fn tidy(src: &str, t: &[Tok]) -> String {
    let mut s = String::new();
    for (k, x) in t.iter().enumerate() {
        if k > 0 {
            let before = &t[k - 1];
            let (opens, closes) = (matches!(before.t, T::P("(" | "[")), matches!(x.t, T::P(")" | "]")));
            if x.nl && closes && s.ends_with(',') {
                s.pop();
            }
            if x.sp.s > before.sp.e && !(x.nl && (opens || closes)) {
                s.push(' ');
            }
        }
        s += &src[x.sp.s..x.sp.e];
    }
    s
}

/// The `{ }` of a struct or enum: one line, or one per member if there are comments.
fn members(src: &str, t: &[Tok], fields: bool) -> String {
    let end = t.len().saturating_sub(1).max(1);
    // each member starts after a `,` or a line break outside of brackets
    let (mut all, mut open, mut hidden) = (vec![], 0, false);
    let mut from = 1;
    for k in 1..=end.min(t.len() - 1) {
        if open == 0 && k > from && (k == end || t[k].nl || matches!(t[k - 1].t, T::P(","))) {
            let last = if matches!(t[k - 1].t, T::P(",")) { k - 1 } else { k };
            let x = &t[from..last];
            match x.first().map(|x| &x.t) {
                Some(T::Id(n)) if fields && n.starts_with('_') => hidden = true,
                Some(_) => {
                    let rest = &src[t[k - 1].sp.e..];
                    let after = rest.lines().next().unwrap_or("").trim();
                    let after = if t[k].nl && after.starts_with("//") { format!("  {after}") } else { String::new() };
                    all.push((if x[0].nl { comment_above(src, x[0].sp.s) } else { String::new() }, tidy(src, x), after));
                }
                None => {}
            }
            from = k;
        }
        match t[k].t {
            T::P("(" | "[" | "{") => open += 1,
            T::P(")" | "]" | "}") => open -= 1,
            _ => {}
        }
    }
    if hidden {
        all.push((String::new(), "...".into(), String::new())); // it has private fields, so only its file can create it
    }
    if all.is_empty() {
        return "{}".into();
    }
    if all.iter().all(|m| m.0.is_empty() && m.2.is_empty()) {
        return format!("{{ {} }}", all.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join(", "));
    }
    let line = |m: &(String, String, String)| format!("{}\t{}{}\n", m.0.lines().map(|l| format!("\t{l}\n")).collect::<String>(), m.1, m.2);
    format!("{{\n{}}}", all.iter().map(line).collect::<String>())
}

/// The comment lines directly above the line of this place.
pub fn comment_above(src: &str, at: usize) -> String {
    let line = src[..at].rfind('\n').map_or(0, |i| i + 1);
    if !src[line..at].trim().is_empty() {
        return String::new();
    }
    let mut v: Vec<&str> = src[..line].lines().rev().map(str::trim).take_while(|l| l.starts_with("//")).collect();
    v.reverse();
    v.iter().map(|l| format!("{l}\n")).collect()
}

/// Where the function, type or constant `name` is used, as JSON; with the program as far as it could be checked.
pub fn calls(files: &Files, p: &Prog, used: &[(Span, usize, String)], name: &str) -> Result<String, String> {
    let last = |p: &str| p.rsplit('/').next().unwrap().to_string();
    let (file, item) = name.rsplit_once('.').unwrap_or(("", name));
    // instances of generics, such as `first[int]`, have the place of the generic itself
    let items = p.funcs.iter().filter(|f| !f.is_test && !f.name.contains('[')).map(|f| f.sp).chain(p.gfuncs.iter().map(|f| f.1.sp)).chain(p.gstructs.iter().map(|s| s.1.sp));
    let items = items.chain(p.structs.iter().map(|s| s.sp)).chain(p.enums.iter().map(|e| e.sp)).chain(p.consts.iter().map(|c| c.sp));
    let mut all: Vec<(usize, &str, Span)> = items.map(|sp| (files.at(sp.s), &files.src[sp.s..sp.e], sp)).collect();
    all.sort_by_key(|x| x.2.s);
    all.dedup_by_key(|x| x.2.s);
    let full = |f: usize, n: &str| if f == 0 { n.to_string() } else { format!("{}.{n}", files.all[f].path.trim_start_matches("./")) };
    let fits = |f: usize| {
        let path = files.all[f].path.trim_start_matches("./");
        if file.is_empty() { true } else { path == file || last(path) == file }
    };
    let mut found: Vec<&(usize, &str, Span)> = all.iter().filter(|x| x.1 == item && fits(x.0)).collect();
    // `x` is the one of the main file, if it has one
    if let Some(x) = found.iter().position(|x| if file.is_empty() { x.0 == 0 } else { files.all[x.0].path.trim_start_matches("./") == file }) {
        found = vec![found[x]];
    }
    let (home, _, sp) = match found[..] {
        [x] => *x,
        [] => {
            let names: Vec<String> = all.iter().map(|x| full(x.0, x.1)).collect();
            let near = nearest(name, names.iter().map(|s| s.as_str()));
            return Err(format!("no function, type or constant `{name}` in this program{}", near.map_or(String::new(), |x| format!("; did you mean `{x}`?"))));
        }
        _ => return Err(format!("several files have `{item}`; write {}", found.iter().map(|x| full(x.0, x.1)).collect::<Vec<_>>().join(" or "))),
    };
    let place = |sp: Span| {
        let f = &files.all[files.at(sp.s)];
        let text = &files.src[..f.end];
        let (a, b) = (text[..sp.s].rfind('\n').map_or(0, |i| i + 1), text[sp.s..].find('\n').map_or(f.end, |i| i + sp.s));
        format!("{{\"file\":{},\"line\":{},\"text\":{}}}", esc(&f.shown), sp.line - f.line, esc(text[a..b].trim()))
    };
    // one entry for each line
    let lines: BTreeMap<usize, Span> = used.iter().filter(|u| u.1 == home && u.2 == item).map(|u| (u.0.line, u.0)).collect();
    let uses: Vec<String> = lines.values().map(|sp| place(*sp)).collect();
    Ok(format!("{{\"ok\":true,\"name\":{},\"defined\":{},\"uses\":[{}]}}", esc(&full(home, item)), place(sp), uses.join(",")))
}
