//! Loops, function headers and struct fields written as in other languages (C, Java, C#, JavaScript, Go, Kotlin,
//! Swift, Rust, Python): FDG0003 with the Fledge form, and a fix where it is clear. A scan of the tokens of a file,
//! like conc::habits; the parse errors of these lines are not shown. Pages: spec/from/*.md.
use crate::diag::Diag;
use crate::lexer::{Tok, T};

struct Scan<'a> {
    t: &'a [Tok],
    src: &'a str,
    out: Vec<Diag>,
    /// how many `{` are open before each token
    depth: Vec<usize>,
}

/// Type names of C, Java, C#, Go and TypeScript that start a C-style declaration `int x`.
const C_TYPES: &[&str] = &[
    "int", "long", "short", "char", "float", "double", "bool", "boolean", "void", "auto", "var", "unsigned", "signed", "size_t", "string",
    "String", "byte", "uint", "ulong", "i32", "i64", "u8", "u32", "u64", "f32", "f64", "const", "final", "let", "str",
];

impl Scan<'_> {
    fn id(&self, i: usize) -> Option<&str> {
        match self.t.get(i) {
            Some(Tok { t: T::Id(s), .. }) => Some(s),
            _ => None,
        }
    }
    fn p(&self, i: usize, w: &str) -> bool {
        matches!(self.t.get(i), Some(Tok { t: T::P(s) | T::Kw(s), .. }) if *s == w)
    }
    fn word(&self, i: usize) -> Option<&str> {
        match self.t.get(i) {
            Some(Tok { t: T::Id(s), .. }) => Some(s),
            Some(Tok { t: T::Kw(s), .. }) => Some(s),
            _ => None,
        }
    }
    fn s(&self, i: usize) -> usize {
        self.t[i].sp.s
    }
    fn e(&self, i: usize) -> usize {
        self.t[i].sp.e
    }
    /// source of tokens a..b (b not included), trimmed
    fn text(&self, a: usize, b: usize) -> String {
        if a >= b {
            return String::new();
        }
        self.src[self.s(a)..self.e(b - 1)].trim().to_string()
    }
    fn open(&self, i: usize) -> bool {
        self.p(i, "(") || self.p(i, "[") || self.p(i, "{")
    }
    fn shut(&self, i: usize) -> bool {
        self.p(i, ")") || self.p(i, "]") || self.p(i, "}")
    }
    /// the token that closes the bracket at i
    fn close(&self, i: usize) -> Option<usize> {
        let mut d = 0;
        for j in i..self.t.len() {
            if self.open(j) {
                d += 1;
            } else if self.shut(j) {
                d -= 1;
                if d == 0 {
                    return Some(j);
                }
            } else if self.t[j].t == T::Eof {
                break;
            }
        }
        None
    }
    /// The `{` that opens the block of the header starting at i, on the same line.
    fn brace(&self, i: usize) -> Option<usize> {
        let mut j = i + 1;
        while j < self.t.len() && !self.t[j].nl && self.t[j].t != T::Eof {
            if self.p(j, "{") {
                return Some(j);
            }
            if self.p(j, "(") || self.p(j, "[") {
                j = self.close(j)?;
            }
            j += 1;
        }
        None
    }
    /// Positions in a..b of the token `w` outside brackets.
    fn top(&self, a: usize, b: usize, w: &str) -> Vec<usize> {
        let (mut d, mut v) = (0, vec![]);
        for j in a..b {
            if self.open(j) {
                d += 1;
            } else if self.shut(j) {
                d -= 1;
            } else if d == 0 && self.p(j, w) {
                v.push(j);
            }
        }
        v
    }
    /// Leading blanks of the line of token i.
    fn indent(&self, i: usize) -> &str {
        let s = self.s(i);
        let ls = self.src[..s].rfind('\n').map_or(0, |k| k + 1);
        let line = &self.src[ls..];
        &line[..line.len() - line.trim_start().len()]
    }
    /// FDG0003 on tokens a..=b; the fix replaces the source from token a up to the start of token b.
    fn say(&mut self, a: usize, b: usize, msg: &str, fix: Option<String>) {
        let end = self.s(b);
        self.say_to(a, b, end, msg, fix);
    }
    fn say_to(&mut self, a: usize, b: usize, end: usize, msg: &str, fix: Option<String>) {
        let sp = self.t[a].sp.to(self.t[b].sp);
        let mut d = Diag::new("FDG0003", sp, msg);
        if let Some(f) = fix {
            d = d.fix(sp.s, end, f);
        }
        self.out.push(d);
    }
    /// The first token in a..b outside brackets for which `f` holds.
    fn first_top(&self, a: usize, b: usize, f: impl Fn(&Self, usize) -> bool) -> Option<usize> {
        let mut d = 0;
        for j in a..b {
            if self.open(j) {
                d += 1;
            } else if self.shut(j) {
                d -= 1;
            } else if d == 0 && f(self, j) {
                return Some(j);
            }
        }
        None
    }

    /// A range of another language between tokens a and b: Kotlin `0 until n`, Swift `0..<n` and `0...n`,
    /// Rust `0..=n`. Gives Fledge's `a..b`, or None if it is no such range.
    fn range(&self, a: usize, b: usize, kotlin: bool) -> Option<String> {
        if let Some(&u) = self.top_id(a, b, "until").first() {
            return Some(format!("{}..{}", self.text(a, u), self.text(u + 1, b)));
        }
        let &d = self.top(a, b, "..").first()?;
        let (lo, rest) = (self.text(a, d), d + 1);
        if self.p(rest, "<") {
            return Some(format!("{lo}..{}", self.text(rest + 1, b)));
        }
        if (self.p(rest, ".") || self.p(rest, "=")) && self.e(d) == self.s(rest) {
            return Some(format!("{lo}..{}", plus1(&self.text(rest + 1, b))));
        }
        if kotlin {
            return Some(format!("{lo}..{}", plus1(&self.text(rest, b))));
        }
        None
    }
    fn top_id(&self, a: usize, b: usize, w: &str) -> Vec<usize> {
        (a..b).filter(|&j| self.id(j) == Some(w)).collect()
    }

    /// `for` or `foreach` at i, with its `{` at k.
    fn for_loop(&mut self, i: usize) {
        let Some(k) = self.brace(i) else { return };
        let (mut a, mut b) = (i + 1, k);
        let paren = self.p(a, "(") && self.close(a) == Some(b - 1);
        if paren {
            (a, b) = (a + 1, b - 1);
        }
        if a >= b {
            if !paren && self.p(i, "for") {
                return self.say(i, k, "an endless loop is written while true { ... }", Some("while true ".into()));
            }
            return;
        }
        let ind = format!("{}\t", self.indent(i));
        // C: for (int i = 0; i < n; i++)
        let semis = self.top(a, b, ";");
        if semis.len() == 2 {
            let fix = self.c_for(a, semis[0], semis[1], b);
            return self.say(i, k, "a counting loop is written for i in a..b { ... }; to count down, count up and use n - 1 - i", fix);
        }
        // Go: for i, x := range xs; for _, x := range xs; for x := range ch
        if let Some(&r) = self.top_id(a, b, "range").iter().find(|&&r| r >= a + 2 && self.p(r - 1, "=") && self.p(r - 2, ":")) {
            let names = self.names(a, r - 2);
            let e = self.text(r + 1, b);
            let fix = match names.as_slice() {
                [u, x] if u == "_" => Some(format!("for {x} in {e} ")),
                _ => None,
            };
            return self.say(i, k, "a loop over items is for x in xs { ... }, over indexes for i in 0..len(xs) { ... }, over a map for k in keys(m) { ... }", fix);
        }
        // for x of xs, for (const x of xs), foreach (var x in xs), for (String x : xs), for ((i, x) in xs.withIndex())
        let sep = self.first_top(a, b, |s, j| s.p(j, "in") || s.id(j) == Some("of") || s.p(j, ":") && !s.p(j + 1, "="));
        let Some(sep) = sep else {
            // Go: for cond { }
            if self.p(i, "for") && !paren && self.id(a).is_some() && !self.p(a + 1, ",") {
                return self.say(i, k, "a loop with a condition is written while cond { ... }", Some(format!("while {} ", self.text(a, b))));
            }
            return;
        };
        let names = self.names(a, sep);
        let foreign = paren || self.id(i) == Some("foreach") || !self.p(sep, "in") || names.len() != 1 || sep - a > 1;
        let src_e = self.iterable(sep + 1, b, paren && self.p(sep, "in"));
        let ranged = src_e.as_ref().is_some_and(|x| x.1);
        if !foreign && !ranged && !src_e.as_ref().is_some_and(|x| x.2) {
            return;
        }
        let Some((e, _, _, kind)) = src_e else {
            return self.say(i, k, "a loop over items is for x in xs { ... }", None);
        };
        let fix = match (names.as_slice(), kind) {
            ([x], Kind::Items) if !x.is_empty() => Some(format!("for {x} in {e} ")),
            ([n, x], Kind::Indexed) => Some(match (n.as_str(), x.as_str()) {
                ("_", x) => format!("for {x} in {e} "),
                (n, "_") => format!("for {n} in 0..len({e}) "),
                (n, x) => format!("for {n} in 0..len({e}) {{\n{ind}let {x} = {e}[{n}]"),
            }),
            ([kk, v], Kind::Pairs | Kind::Items) => Some(match (kk.as_str(), v.as_str()) {
                (kk, "_") => format!("for {kk} in keys({e}) "),
                (kk, v) => format!("for {kk} in keys({e}) {{\n{ind}let {v} = {e}[{kk}]"),
            }),
            _ => None,
        };
        let end = if fix.as_ref().is_some_and(|f| f.contains('\n')) { self.e(k) } else { self.s(k) };
        let msg = "a loop is for x in xs { ... }, for i in 0..len(xs) { ... } with indexes, for k in keys(m) { ... } over a map";
        self.say_to(i, k, end, msg, fix);
    }
    /// Loop variables in a..b, written `x`, `(i, x)`, `i, x`, `const x`, `var x`, `String x`, `auto& x`.
    fn names(&self, a: usize, b: usize) -> Vec<String> {
        let (mut a, mut b) = (a, b);
        if self.p(a, "(") && b > a && self.close(a) == Some(b - 1) {
            (a, b) = (a + 1, b - 1);
        }
        let parts = self.top(a, b, ",");
        if !parts.is_empty() {
            let mut v = vec![];
            let mut from = a;
            for &c in parts.iter().chain(std::iter::once(&b)) {
                match (from + 1 == c).then(|| self.word(from)).flatten() {
                    Some(n) => v.push(n.to_string()),
                    None => return vec![String::new()],
                }
                from = c + 1;
            }
            return v;
        }
        // the last word is the name; the words before it are a type or `const`, `var`, `let`, `auto`, `&`
        let ok = (a..b).all(|j| self.word(j).is_some() || self.p(j, "&") || self.p(j, "*") || self.p(j, "<") || self.p(j, ">"));
        match (ok && b > a).then(|| self.word(b - 1)).flatten() {
            Some(n) => vec![n.to_string()],
            None => vec![String::new()],
        }
    }
    /// What a loop goes over, in a..b: the Fledge expression, whether it was a range of another language,
    /// whether it was rewritten, and what the loop variables mean.
    fn iterable(&self, a: usize, b: usize, kotlin: bool) -> Option<(String, bool, bool, Kind)> {
        if a >= b {
            return None;
        }
        if let Some(r) = self.range(a, b, kotlin) {
            return Some((r, true, true, Kind::Items));
        }
        // enumerate(xs), ipairs(xs)
        if matches!(self.id(a), Some("enumerate" | "ipairs")) && self.p(a + 1, "(") && self.close(a + 1) == Some(b - 1) {
            return Some((self.text(a + 2, b - 1), false, true, Kind::Indexed));
        }
        if matches!(self.id(a), Some("pairs")) && self.p(a + 1, "(") && self.close(a + 1) == Some(b - 1) {
            return Some((self.text(a + 2, b - 1), false, true, Kind::Pairs));
        }
        // xs.iter().enumerate(), xs.enumerated(), xs.withIndex(), m.items(), m.iter(), &m, xs.entries
        let mut e = b;
        let mut kind = Kind::Items;
        let mut changed = false;
        while e >= a + 4 && self.p(e - 1, ")") && self.p(e - 2, "(") && self.p(e - 4, ".") {
            match self.id(e - 3) {
                Some("enumerate" | "enumerated" | "withIndex") => kind = Kind::Indexed,
                Some("items" | "entries" | "entrySet") => kind = Kind::Pairs,
                Some("iter" | "into_iter" | "iter_mut" | "values" | "copied" | "cloned") => {}
                _ => break,
            }
            changed = true;
            e -= 4;
        }
        let mut s = a;
        while self.p(s, "&") || self.id(s) == Some("mut") {
            s += 1;
            changed = true;
        }
        if s >= e {
            return None;
        }
        Some((self.text(s, e), false, changed, kind))
    }
    /// The C loop `for (init; cond; step)`, with `;` at x and y and the end at b.
    fn c_for(&self, a: usize, x: usize, y: usize, b: usize) -> Option<String> {
        // init: [type] i = A, or Go's i := A
        let eq = *self.top(a, x, "=").first()?;
        let colon = self.p(eq - 1, ":");
        let n = self.id(if colon { eq - 2 } else { eq - 1 })?.to_string();
        let lo = self.text(eq + 1, x);
        // cond: i < B or i <= B
        if self.id(x + 1) != Some(n.as_str()) || !self.top(x + 1, y, "&&").is_empty() || !self.top(x + 1, y, "||").is_empty() {
            return None;
        }
        let le = self.p(x + 2, "<=");
        if !le && !self.p(x + 2, "<") {
            return None;
        }
        let hi = self.text(x + 3, y);
        // step: i++, ++i, i += 1, i = i + 1
        let step: Vec<String> = (y + 1..b).map(|j| self.src[self.s(j)..self.e(j)].to_string()).collect();
        let step: Vec<&str> = step.iter().map(|s| s.as_str()).collect();
        let one = matches!(step.as_slice(), [v, "+", "+"] | ["+", "+", v] | [v, "+=", "1"] if *v == n)
            || matches!(step.as_slice(), [v, "=", w, "+", "1"] if *v == n && *w == n);
        if !one || lo.is_empty() || hi.is_empty() {
            return None;
        }
        Some(format!("for {n} in {lo}..{} ", if le { plus1(&hi) } else { hi }))
    }

    /// A function header of another language at i: `function f(a: number): number {`, `func f(a int) int {`,
    /// `fun f(a: Int): Int {`, `def f(a: int) -> int {`, `pub fn`, `int f(int a) {`, `public static void main(String[] args) {`.
    fn header(&mut self, i: usize) {
        let Some(k) = self.brace(i) else { return };
        // the words before the name
        let mut n = i;
        while self.word(n).is_some() && !self.p(n + 1, "(") {
            n += 1;
        }
        if n >= k || self.id(n).is_none() || !self.p(n + 1, "(") {
            return;
        }
        let words: Vec<String> = (i..n).map(|j| self.word(j).unwrap().to_string()).collect();
        let kw = ["function", "func", "fun", "def"];
        let mods = ["pub", "public", "private", "protected", "static", "export", "async", "inline", "internal", "override", "final", "virtual", "extern"];
        let ret_first: Vec<&String> = words.iter().filter(|w| !mods.contains(&w.as_str()) && !kw.contains(&w.as_str()) && w.as_str() != "fn").collect();
        let has_kw = words.iter().any(|w| kw.contains(&w.as_str()) || w == "fn");
        // `requires len(xs) > 0` and `ensures ...` are contracts of the header above (spec/contracts.md)
        if words.is_empty() || words.iter().any(|w| ["if", "while", "for", "match", "switch", "return", "let", "var", "else", "requires", "ensures"].contains(&w.as_str())) {
            return;
        }
        // C style needs one type word before the name, at the top level
        let c_style = !has_kw && ret_first.len() == 1 && self.depth[i] == 0;
        if !has_kw && !c_style {
            return;
        }
        if words.iter().any(|w| w == "extern") && words.iter().any(|w| w == "fn") {
            return; // Fledge's `extern fn`, checked by the compiler
        }
        if words.len() == 1 && words[0] == "fn" {
            // Fledge's own header; only `): T` and Go's `) T` are habits
            let Some(c) = self.close(n + 1) else { return };
            let contract = matches!(self.word(c + 1), Some("requires" | "ensures"));
            if (c + 1 == k || self.p(c + 1, "->") || contract) && !(n..k).any(|j| self.p(j, "&")) {
                return;
            }
        }
        let Some(c) = self.close(n + 1) else { return };
        let name = self.id(n).unwrap().to_string();
        // parameters
        let mut ps = vec![];
        let mut from = n + 2;
        let mut ok = true;
        let mut cuts = self.top(n + 2, c, ",");
        cuts.push(c);
        let void = c == n + 3 && self.word(n + 2) == Some("void");
        for &cut in &cuts {
            if void || name == "main" {
                break;
            }
            if from == cut {
                from = cut + 1;
                continue;
            }
            match self.param(from, cut) {
                Some(p) => ps.push(p),
                None => ok = false,
            }
            from = cut + 1;
        }
        // the result type
        let ret = if c_style {
            let t = ret_first[0].clone();
            (t != "void").then_some(t)
        } else if self.p(c + 1, ":") || self.p(c + 1, "->") {
            Some(plain(&self.text(c + 2, k)))
        } else if c + 1 < k {
            Some(self.text(c + 1, k))
        } else {
            None
        };
        let ret = ret.filter(|r| r != "void" && r != "Unit" && r != "None" && !r.is_empty());
        let ret = if name == "main" { None } else { ret };
        let throws = ret.as_ref().is_some_and(|r| r.split_whitespace().any(|w| w == "throws" || w == "where"));
        let msg = "a function is written fn name(a: int, b: str) -> int { ... }";
        if !ok || throws || ret.as_ref().is_some_and(|r| r.starts_with('(')) {
            return self.say(i, k, msg, None);
        }
        let ret = ret.map(|r| format!(" -> {r}")).unwrap_or_default();
        self.say(i, k, msg, Some(format!("fn {name}({}){ret} ", ps.join(", "))));
    }
    /// One parameter in a..b: `a: int`, `a int` (Go), `int a` (C), `String[] args`, `a: Int = 1` (no fix).
    fn param(&self, a: usize, b: usize) -> Option<String> {
        if !self.top(a, b, "=").is_empty() {
            return None;
        }
        let mut a = a;
        while matches!(self.word(a), Some("final" | "const" | "mut" | "var" | "val" | "let" | "inout")) && b > a + 1 {
            a += 1;
        }
        if let Some(&c) = self.top(a, b, ":").first() {
            // Swift's labels: `_ a: Int`, `to b: Int`
            let n = if c == a + 2 { self.word(a + 1)? } else { self.word(a)? };
            if c > a + 2 || c == a || ["self", "this"].contains(&n) {
                return None;
            }
            return Some(format!("{n}: {}", plain(&self.text(c + 1, b))));
        }
        let n0 = self.word(a)?;
        if b == a + 1 {
            return None; // JavaScript: no type
        }
        let last = self.word(b - 1)?;
        let c_first = C_TYPES.contains(&n0) || n0.starts_with(|c: char| c.is_ascii_uppercase());
        if c_first {
            // int a, String[] args, const char* s, Map<String, Integer> m
            Some(format!("{last}: {}", self.text(a, b - 1)))
        } else {
            // Go: a int, xs []int
            Some(format!("{n0}: {}", self.text(a + 1, b)))
        }
    }

    /// The fields of `struct Name {` (or Go's `type Name struct {`) at i: `pub x: i32`, `var x: Double`, `int x;`, `X int`.
    fn fields(&mut self, i: usize) {
        let Some(k) = self.brace(i) else { return };
        let Some(end) = self.close(k) else { return };
        let go = self.id(i) == Some("type");
        if go {
            let name = self.text(i + 1, i + 2);
            self.say(i, k, "a struct is written struct Name { x: int }", Some(format!("struct {name} ")));
        }
        // the fields, one per line, or split by `,` or `;`
        let mut j = k + 1;
        while j < end {
            let mut e = j + 1;
            while e < end && !self.t[e].nl && !self.p(e, ",") && !self.p(e, ";") {
                if self.open(e) {
                    e = self.close(e).unwrap_or(end);
                }
                e += 1;
            }
            self.field(j, e.min(end), go);
            j = e;
            while j < end && (self.p(j, ",") || self.p(j, ";")) {
                j += 1;
            }
        }
    }
    fn field(&mut self, a: usize, b: usize, go: bool) {
        // `invariant lo <= hi` (spec/contracts.md), not a field named invariant
        if a >= b || self.word(a) == Some("invariant") && !self.p(a + 1, ":") {
            return;
        }
        let mut s = a;
        while matches!(self.word(s), Some("pub" | "public" | "private" | "var" | "let" | "val" | "readonly" | "final")) && b > s + 1 {
            s += 1;
        }
        let msg = "a field is written name: type";
        if let Some(&c) = self.top(s, b, ":").first() {
            if s > a && c == s + 1 {
                let f = format!("{}: {}", self.text(s, s + 1), self.text(c + 1, b));
                self.say(a, b - 1, msg, None);
                let d = self.out.pop().unwrap();
                self.out.push(d.fix(self.s(a), self.e(b - 1), f));
            }
            return;
        }
        if b - s < 2 || self.word(b - 1).is_none() {
            return;
        }
        let (name, ty) = if go { (self.text(s, s + 1), self.text(s + 1, b)) } else { (self.text(b - 1, b), self.text(s, b - 1)) };
        let d = Diag::new("FDG0003", self.t[a].sp.to(self.t[b - 1].sp), msg);
        self.out.push(d.fix(self.s(a), self.e(b - 1), format!("{name}: {ty}")));
    }

    /// The last token of the line of token i, plus one.
    fn line_end(&self, i: usize) -> usize {
        let mut j = i + 1;
        while j < self.t.len() && !self.t[j].nl && self.t[j].t != T::Eof {
            j += 1;
        }
        j
    }
    /// A value chosen by a condition, after `=` or `return` at i: C's `c ? a : b`, Python's `a if c else b`,
    /// Kotlin's `if (c) a else b`, Rust's and Swift's `if c { a } else { b }`; Kotlin's `x ?: d`.
    fn choice(&mut self, i: usize) {
        let a = i + 1;
        let b = self.line_end(i);
        if a >= b {
            return;
        }
        let msg = "a value chosen by a condition is written match c { true => a, false => b }";
        let fix = |c: String, x: String, y: String| (!c.is_empty() && !x.is_empty() && !y.is_empty()).then(|| format!("match {c} {{ true => {x}, false => {y} }}"));
        if self.p(a, "if") {
            // if (c) a else b; if c { a } else { b }
            if let Some(k) = (a + 1..self.t.len()).find(|&j| self.p(j, "{") || self.t[j].nl) {
                if self.p(k, "{") && !self.t[k].nl {
                    let Some(c1) = self.close(k) else { return };
                    if !(self.p(c1 + 1, "else") && self.p(c1 + 2, "{")) {
                        return;
                    }
                    let Some(c2) = self.close(c1 + 2) else { return };
                    if self.t.get(c2 + 1).is_some_and(|t| !t.nl && t.t != T::Eof) {
                        return;
                    }
                    let f = fix(self.text(a + 1, k), self.text(k + 1, c1), self.text(c1 + 3, c2));
                    let end = self.e(c2);
                    return self.say_to(a, c2, end, msg, f);
                }
            }
            if self.p(a + 1, "(") {
                let Some(c) = self.close(a + 1) else { return };
                let Some(el) = self.first_top(c + 1, b, |s, j| s.p(j, "else")) else { return };
                let f = fix(self.text(a + 2, c), self.text(c + 1, el), self.text(el + 1, b));
                let end = self.e(b - 1);
                return self.say_to(a, b - 1, end, msg, f);
            }
            return;
        }
        let Some(q) = self.first_top(a, b, |s, j| s.p(j, "?") || s.p(j, "if")) else { return };
        if self.p(q, "?") {
            if self.p(q + 1, ":") && self.e(q) == self.s(q + 1) {
                // Kotlin's elvis
                let end = self.e(q + 1);
                return self.say_to(q, q + 1, end, "a value or a default is written x ?? default", Some("??".into()));
            }
            let Some(c) = self.first_top(q + 1, b, |s, j| s.p(j, ":")) else { return };
            let f = fix(self.text(a, q), self.text(q + 1, c), self.text(c + 1, b));
            let end = self.e(b - 1);
            return self.say_to(a, b - 1, end, msg, f);
        }
        // Python: a if c else b
        let Some(el) = self.first_top(q + 1, b, |s, j| s.p(j, "else")) else { return };
        if q == a || self.first_top(a, b, |s, j| s.p(j, "{")).is_some() {
            return;
        }
        let f = fix(self.text(q + 1, el), self.text(a, q), self.text(el + 1, b));
        let end = self.e(b - 1);
        self.say_to(a, b - 1, end, msg, f);
    }

    fn at(&mut self, i: usize) {
        if self.p(i, "=") && i > 0 && !self.p(i - 1, ":") || self.p(i, "return") {
            self.choice(i);
        }
        // Lua's ~=
        if self.p(i, "~") && self.p(i + 1, "=") && self.e(i) == self.s(i + 1) {
            let end = self.e(i + 1);
            return self.say_to(i, i + 1, end, "`not equal` is written !=", Some("!=".into()));
        }
        // } elif, } elsif, } elseif
        if i > 0 && self.p(i - 1, "}") && matches!(self.id(i), Some("elif" | "elsif" | "elseif")) {
            let end = self.e(i);
            return self.say_to(i, i, end, "write `else if`", Some("else if".into()));
        }
        if self.p(i, "struct") && !(i >= 2 && self.id(i - 2) == Some("type")) {
            return self.fields(i);
        }
        let start = i == 0 || self.t[i].nl || self.p(i - 1, "{") || self.p(i - 1, "}");
        if !start {
            return;
        }
        // pub struct, export const, public enum
        let mut j = i;
        while matches!(self.id(j), Some("pub" | "public" | "export" | "private" | "internal" | "static")) && !self.t[j + 1].nl {
            j += 1;
        }
        if j > i && (self.p(j, "struct") || matches!(self.id(j), Some("const" | "enum"))) {
            let to = self.s(j);
            return self.say_to(i, j, to, "items have no visibility words; code in a folder `internal` is private to its module or package", Some(String::new()));
        }
        if self.p(i, "for") || self.id(i) == Some("foreach") {
            return self.for_loop(i);
        }
        // Rust's loop { }
        if self.id(i) == Some("loop") && self.p(i + 1, "{") && !self.t[i + 1].nl {
            let end = self.s(i + 1);
            return self.say_to(i, i, end, "an endless loop is written while true { ... }", Some("while true ".into()));
        }
        // Go: x := 1 (not c := make(chan T), see conc::habits)
        if self.id(i).is_some() && self.p(i + 1, ":") && self.p(i + 2, "=") && self.e(i + 1) == self.s(i + 2) {
            let b = self.line_end(i);
            if (i + 3..b).any(|j| self.id(j) == Some("make")) {
                return;
            }
            let n = self.text(i, i + 1);
            let end = self.e(i + 2);
            return self.say_to(i, i + 2, end, "a new name is written let x = 1, or var x = 1 if it changes", Some(format!("let {n} =")));
        }
        // Kotlin's val x = 1, Lua's local x = 1, C++'s auto x = 1
        if matches!(self.id(i), Some("val" | "local" | "auto")) && self.id(i + 1).is_some() && self.p(i + 2, "=") && !self.t[i + 1].nl {
            let end = self.e(i);
            return self.say_to(i, i, end, "a name is made with let x = 1, or var x = 1 if it changes", Some("let".into()));
        }
        // C, Java, C#: int x = 1, String s = "a", int[] xs = ..., final int x = 1
        if self.depth[i] > 0 && self.id(i).is_some() && !self.t[i + 1].nl {
            let mut j = i;
            let fixed = matches!(self.id(j), Some("final" | "const"));
            if fixed {
                j += 1;
            }
            let ty = self.id(j).unwrap_or("").to_string();
            let mut n = j + 1;
            if self.p(n, "[") && self.p(n + 1, "]") {
                n += 2;
            } else if self.p(n, "<") {
                n = (n..self.line_end(n)).find(|&k| self.p(k, ">") || self.p(k, ">>")).map_or(n, |k| k + 1);
            }
            let c_type = C_TYPES.contains(&ty.as_str()) && !matches!(ty.as_str(), "let" | "var" | "const" | "final" | "auto") || ty.starts_with(|c: char| c.is_ascii_uppercase()) && n > j + 1;
            if c_type && self.id(n).is_some() && self.p(n + 1, "=") && !self.t[n].nl {
                let t = self.text(j, n);
                let name = self.text(n, n + 1);
                let end = self.e(n);
                let kw = if fixed { "let" } else { "var" };
                return self.say_to(i, n, end, "a variable is written var x: int = 1, or let x = 1 if it does not change", Some(format!("{kw} {name}: {t}")));
            }
        }
        // Go: var x int = 1
        if self.p(i, "var") && self.id(i + 1).is_some() && !self.t[i + 2].nl && (self.id(i + 2).is_some() || self.p(i + 2, "[")) && !self.p(i + 2, ":") {
            let end = self.e(i + 1);
            let n = self.text(i + 1, i + 2);
            return self.say_to(i, i + 1, end, "a type is written after a colon: var x: int = 1", Some(format!("var {n}:")));
        }
        if self.id(i) == Some("type") && self.id(i + 1).is_some() && self.p(i + 2, "struct") {
            return self.fields(i);
        }
        if self.word(i).is_some() && !self.p(i, "if") {
            self.header(i);
        }
    }
}

/// The end of a range that includes `x`: one more.
fn plus1(x: &str) -> String {
    match x.parse::<i64>() {
        Ok(v) => (v + 1).to_string(),
        Err(_) => format!("{x} + 1"),
    }
}

/// A type without Rust's `&` and `&mut`.
fn plain(t: &str) -> String {
    let t = t.trim_start_matches('&').trim_start();
    t.strip_prefix("mut ").unwrap_or(t).to_string()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Items,
    Indexed,
    Pairs,
}

/// The habits in tokens `t` of source `src`.
pub fn habits(t: &[Tok], src: &str) -> Vec<Diag> {
    let mut depth = Vec::with_capacity(t.len());
    let mut d = 0usize;
    for x in t {
        depth.push(d);
        match x.t {
            T::P("{") => d += 1,
            T::P("}") => d = d.saturating_sub(1),
            _ => {}
        }
    }
    let mut s = Scan { t, src, out: vec![], depth };
    for i in 0..t.len() {
        s.at(i);
    }
    s.out
}
