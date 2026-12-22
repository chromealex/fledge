//! What a program needs of the standard modules it uses, for `fledge run --interpret`: the functions that it can call,
//! directly or through others. The rest of a module is neither parsed nor checked, so `use json` costs the memory and
//! the time of the functions of json that run, not of all of them.
//!
//! This looks only at the text, and rather keeps too much: a function stays when its name, or the end of its name after
//! a `_` (`len(s)` calls `set_len`), stands anywhere in the program or in a function that stays. An error of any kind
//! makes modules.rs start again with the whole modules, so messages never depend on this.
use std::collections::{HashMap, HashSet};

/// Functions that the compiler calls although no text names them: the ends of streams (src/check/stream.rs,
/// src/lift.rs), and the helpers of random (`any_items` in src/check.rs), math (src/inline.rs) and objc (modules.rs).
const MADE: &[&str] = &["next", "stop", "ended", "err", "_index", "_shuffle", "_sel_lit", "_sin2", "_cos2", "_sin2f", "_cos2f"];

/// Words of every program: types and keywords. They need a function of this name, but not `put_int` or `long_in`; the
/// code that the compiler writes for json and others has the whole names.
const COMMON: &[&str] = &["int", "long", "str", "bool", "f32", "f64", "u8", "u16", "u32", "u64", "i8", "i16", "in", "of", "from", "at", "end", "key"];

/// A part of a file that the lexer reads: from, to, and the line of its start.
pub type Part = (usize, usize, usize);

/// An item of a standard module, from its first line to the line before the next one.
struct Item<'a> {
    at: Part,
    /// the name of a function that may go; None: this item stays
    name: Option<&'a str>,
}

/// The items of `text` from the offset `at` on, which starts line `line`. Standard modules are formatted by
/// `fledge fmt`: an item starts at the first column, and only its closing `}` and comments stand there too.
fn items(text: &str, mut at: usize, mut line: usize) -> Vec<Item<'_>> {
    let mut out: Vec<Item> = vec![];
    // the rest of a line on which something stands already is part of no item
    let mut marked = false;
    for l in text[at..].split_inclusive('\n') {
        let end = at + l.len();
        let inside = l.starts_with([' ', '\t', '}', '\n', '\r']);
        if !inside && !l.starts_with("//") {
            let f = l.strip_prefix("extern ").unwrap_or(l).strip_prefix("fn ");
            let name = f.map(|r| &r[..r.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(r.len())]);
            // operators are found by types, and an attribute says something about the item after it
            out.push(Item { at: (at, end, line), name: name.filter(|n| !n.is_empty() && !marked) });
            marked = l.starts_with('@');
        } else if let Some(i) = out.last_mut() {
            i.at.1 = end;
        }
        at = end;
        line += 1;
    }
    out
}

/// The words of `text`, but not of lines that are only a comment.
fn words<'a>(text: &'a str, mut add: impl FnMut(&'a str)) {
    for l in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty() && !w.as_bytes()[0].is_ascii_digit()).for_each(&mut add);
    }
}

/// Whether `word` stands in `text`, not only as a part of a longer name.
pub fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == word)
}

/// A file: the text up to its end, the offset and line after its `use` lines, and whether it is a standard module.
pub struct Source<'a> {
    pub text: &'a str,
    pub head: (usize, usize),
    pub std: bool,
}

/// For each file the parts that the program needs; None: all of it.
pub fn needed(files: &[Source]) -> Vec<Option<Vec<Part>>> {
    let all: Vec<Option<Vec<Item>>> = files.iter().map(|f| f.std.then(|| items(f.text, f.head.0, f.head.1))).collect();
    // by each end of the name: `set_len` for `set_len` and `len`
    let mut by: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut todo: Vec<&str> = vec![];
    let mut keep: Vec<Vec<bool>> = vec![];
    let note = |text, seen: &mut HashSet<_>, todo: &mut Vec<_>| words(text, |w| if seen.insert(w) { todo.push(w) });
    for w in MADE {
        seen.insert(w);
        todo.push(w);
    }
    for (k, (f, items)) in files.iter().zip(&all).enumerate() {
        keep.push(items.iter().flatten().map(|i| i.name.is_none()).collect());
        let Some(items) = items else {
            note(&f.text[f.head.0..], &mut seen, &mut todo);
            continue;
        };
        for (j, i) in items.iter().enumerate() {
            let Some(n) = i.name else {
                note(&f.text[i.at.0..i.at.1], &mut seen, &mut todo);
                continue;
            };
            by.entry(n).or_default().push((k, j));
            for (at, _) in n.match_indices('_').filter(|x| x.0 + 1 < n.len()) {
                if !COMMON.contains(&&n[at + 1..]) {
                    by.entry(&n[at + 1..]).or_default().push((k, j));
                }
            }
        }
    }
    while let Some(w) = todo.pop() {
        for (k, j) in by.remove(w).unwrap_or_default() {
            if !std::mem::replace(&mut keep[k][j], true) {
                let at = all[k].as_ref().unwrap()[j].at;
                note(&files[k].text[at.0..at.1], &mut seen, &mut todo);
            }
        }
    }
    let kept = |(items, keep): (Option<Vec<Item>>, Vec<bool>)| Some(items?.into_iter().zip(keep).filter(|x| x.1).map(|x| x.0.at).collect());
    all.into_iter().zip(keep).map(kept).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::Files;
    use crate::stdlib::MODULES;

    fn check(src: &str, lean: bool) -> Result<crate::ast::Prog, String> {
        let mut f = Files::read("main.fdg", HashMap::from([("main.fdg".to_string(), src.to_string())])).unwrap();
        f.lean = lean;
        let p = f.front().map_err(|e| crate::diag::report(&f, &e))?;
        // front() starts again with whole modules when something is missing, and this must not happen here
        if lean && !f.lean { Err("needed the whole modules".into()) } else { Ok(p) }
    }

    /// The items together are the module: nothing stands between them.
    #[test]
    fn items_are_all() {
        for m in MODULES {
            let whole = crate::lexer::lex_from(m.src, 0, 1).unwrap();
            let mut parts = vec![];
            for i in items(m.src, 0, 1) {
                let mut t = crate::lexer::lex_from(&m.src[..i.at.1], i.at.0, i.at.2).unwrap();
                t.pop();
                parts.extend(t);
            }
            let show = |t: &[crate::lexer::Tok]| t.iter().map(|t| format!("{:?} {:?}", t.t, t.sp)).collect::<Vec<_>>();
            assert_eq!(show(&whole[..whole.len() - 1]), show(&parts), "{}", m.name);
        }
    }

    /// `run --interpret` does not see all of a module, so its errors would stay unseen there: here is all of each.
    #[test]
    fn whole_modules_have_no_errors() {
        for m in MODULES {
            check(&format!("use {}\nprint(1)\n", m.name), false).map_err(|e| format!("{}: {e}", m.name)).unwrap();
        }
    }

    /// Each function of each module can be used alone: what it needs stays.
    #[test]
    fn each_function_alone() {
        for m in MODULES {
            let names: Vec<&str> = items(m.src, 0, 1).iter().filter_map(|i| i.name).collect();
            // the large bindings are lists of C functions that call nothing
            for n in names.iter().step_by(names.len() / 200 + 1) {
                let src = format!("use {}\nlet {n} = 1\nprint({n})\n", m.name);
                if let Err(e) = check(&src, true) {
                    assert!(check(&src, false).is_err(), "{}.{n}: {e}", m.name);
                }
            }
        }
    }

    #[test]
    fn drops_the_rest() {
        let (all, few) = (check("use time\nprint(1)\n", false).unwrap(), check("use time\nprint(1)\n", true).unwrap());
        assert!(few.funcs.len() * 2 < all.funcs.len(), "{} of {}", few.funcs.len(), all.funcs.len());
    }
}
