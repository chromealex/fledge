use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lexer::{Tok, T};

type R<X> = Result<X, Diag>;

pub struct Parser {
    t: Vec<Tok>,
    i: usize,
    /// attributes read, not yet given to the name that follows
    attrs: Vec<Attr>,
    done_attrs: Vec<Attr>,
    /// the type of a struct field comes next, which may be `[T; N]`; its N, once read
    in_field: bool,
    /// the same for a parameter, where only a table of textures has one
    in_param: bool,
    fixed: Option<(String, Span)>,
    /// > 0 inside ( ) or [ ], where line breaks are ignored
    depth: usize,
    /// how many `:` of `c ? a : b` around the expression are still to come, see at_ternary; and that of the next `expr`
    colons: usize,
    colons_next: usize,
    /// struct literals are not allowed directly in if/while/for headers
    no_struct: bool,
    nest: usize,
    pub errs: Vec<Diag>,
    /// each `A::b`: the name A and the place of `::`
    paths: Vec<(String, Span)>,
    /// the name of the standard module collections in this file, if it uses it
    pub coll: Option<String>,
    /// the interfaces this file declares: `[T: Real]` is then the interface, not another language's `num`
    ifaces: Vec<String>,
    /// blocks and expressions of `checked` and `unchecked`
    modes: Vec<Mode>,
    /// statements at the top level, which are the body of `main` (spec/script.md)
    script: Vec<Stmt>,
    /// each top-level `let` and `var`: how many statements stand above it, its global, the span of the word, and the
    /// tokens of its value
    top_lets: Vec<(usize, usize, Span, (usize, usize))>,
    /// the tokens of the other items, whose names make a top-level `let` a global
    item_toks: Vec<(usize, usize)>,
    /// the name of each token that is one, kept for `item_toks` (parsing takes the names out of the tokens), and
    /// whether it is declared there: a parameter, `let x`, `var x`, `for x`, `x =>`; None for a field name
    ids: Vec<Option<(Box<str>, bool)>>,
    /// > 0 inside the branches of a top-level `if target.os == ...`, where only items stand
    in_branch: usize,
}

/// Whether a statement may stand at the top level: a token at the start of a line (or after `;`) outside of brackets
/// that does not begin an item. Some files say yes without being scripts (a value that goes on over lines); for them
/// the names are only made for nothing.
fn may_be_script(t: &[Tok]) -> bool {
    let mut depth = 0i32;
    let mut start = true;
    for w in t {
        if (start || w.nl) && depth == 0 {
            let item = match &w.t {
                T::Kw(k) => matches!(*k, "fn" | "struct" | "test" | "let" | "var"),
                T::P(p) => matches!(*p, "@" | "}"),
                T::Id(n) => matches!(n.as_str(), "enum" | "const" | "extern" | "link" | "interface" | "impl" | "value" | "use" | "import" | "from" | "mod" | "allow"),
                T::Eof => true,
                _ => false,
            };
            if !item {
                return true;
            }
        }
        start = matches!(w.t, T::P(";"));
        match w.t {
            T::P("(" | "[" | "{") => depth += 1,
            T::P(")" | "]" | "}") => depth -= 1,
            _ => {}
        }
    }
    false
}

/// The names of the tokens for `Parser::ids`.
fn names(t: &[Tok]) -> Vec<Option<(Box<str>, bool)>> {
    let mut open = vec![];
    let mut out = Vec::with_capacity(t.len());
    for (k, w) in t.iter().enumerate() {
        match &w.t {
            // the parameters of `fn f(` and `fn f[T](`
            T::P("(") if k >= 2 && (matches!((&t[k - 2].t, &t[k - 1].t), (T::Kw("fn"), T::Id(_))) || matches!(t[k - 1].t, T::P("]")) && open.is_empty()) => open.push("sig"),
            T::P(b @ ("(" | "[" | "{")) => open.push(*b),
            T::P(")" | "]" | "}") => {
                open.pop();
            }
            _ => {}
        }
        let T::Id(n) = &w.t else {
            out.push(None);
            continue;
        };
        let prev = if k > 0 { &t[k - 1].t } else { &T::Eof };
        let next = t.get(k + 1).map_or(&T::Eof, |x| &x.t);
        let after = matches!(prev, T::P("(" | "," | "{"));
        if open.last() == Some(&"sig") {
            // a parameter, also `a` of `a, b: int`
            out.push(Some((n.as_str().into(), after && matches!(next, T::P(":" | ",")))));
            continue;
        }
        if matches!(next, T::P(":")) && (w.nl || after) && open.last() != Some(&"(") {
            out.push(None); // a field: `P { x: 1 }`, `struct P { x: int }`
            continue;
        }
        let decl = matches!(prev, T::Kw("let" | "var" | "for")) || matches!(next, T::P("=>"));
        out.push(Some((n.as_str().into(), decl)));
    }
    out
}

/// The struct of the standard module collections for a type of another language with `n` type arguments.
fn coll_type(n: &str, args: usize) -> Option<&'static str> {
    Some(match (n, args) {
        ("HashSet" | "Set" | "set" | "frozenset" | "BTreeSet" | "TreeSet", 1) => "Set",
        ("VecDeque" | "ArrayDeque" | "Deque" | "deque", 1) => "Deque",
        ("BinaryHeap" | "PriorityQueue" | "Heap", 1) => "Heap",
        ("BTreeMap" | "TreeMap" | "SortedMap" | "SortedDict", 2) => "SortedMap",
        ("Counter", 1) => "Counter",
        _ => return None,
    })
}
/// Names of collection types whose `X::new()` the checker turns into a function of collections.
pub const COLL_NAMES: &[&str] = &["HashSet", "BTreeSet", "VecDeque", "BinaryHeap", "BTreeMap", "HashMap"];

/// Types of `x as T` that become a conversion `T(x)`.
const AS_TYPES: &[&str] = &["int", "long", "u64", "f64", "f32", "i32", "i64", "usize", "isize", "float", "double", "Int", "Double", "Float"];

fn show(t: &T) -> String {
    match t {
        T::Int(v) => format!("`{v}`"),
        T::Float(v) => format!("`{v}`"),
        T::Str(_) | T::Fmt(..) | T::FmtEnd(_) => "a string".into(),
        T::Id(s) => format!("`{s}`"),
        T::Kw(k) | T::P(k) => format!("`{k}`"),
        T::Eof => "end of file".into(),
    }
}

fn binop(p: &str) -> Option<(u8, Op)> {
    Some(match p {
        "||" => (1, Op::Or),
        "&&" => (2, Op::And),
        "==" => (3, Op::Eq),
        "!=" => (3, Op::Ne),
        "<" => (3, Op::Lt),
        "<=" => (3, Op::Le),
        ">" => (3, Op::Gt),
        ">=" => (3, Op::Ge),
        "|" => (4, Op::BitOr),
        "^" => (5, Op::BitXor),
        "&" => (6, Op::BitAnd),
        "<<" => (7, Op::Shl),
        ">>" => (7, Op::Shr),
        "+" => (8, Op::Add),
        "-" => (8, Op::Sub),
        "*" => (9, Op::Mul),
        "/" => (9, Op::Div),
        "%" => (9, Op::Rem),
        _ => return None,
    })
}

/// The pieces of a text with values are added up in groups of so many, so that a long one is no tall expression.
pub(crate) const PIECES: usize = 500;

pub(crate) fn ex(k: EK, sp: Span) -> Expr {
    // an operator takes half the stack of the rest (check.rs, expr), see `tall`
    let height = match &k {
        EK::Bin(_, a, b) => 1 + a.height.max(b.height),
        EK::Index(a, b) => 2 + a.height.max(b.height),
        EK::Neg(a) | EK::Not(a) | EK::Inv(a) | EK::Field(a, ..) | EK::Fun(_, a) | EK::Generic(_, a) => 2 + a.height,
        EK::Call(_, _, v, _) | EK::Array(v) => 2 + v.iter().map(|x| x.height).max().unwrap_or(0),
        EK::Fmt(v) => 2 + v.len().min(PIECES) + v.len() / PIECES + v.iter().map(|x| x.height).max().unwrap_or(0),
        EK::Struct(_, v) => 2 + v.iter().map(|x| x.val.height).max().unwrap_or(0),
        // also what is in the statements of the arms
        EK::Match(_) | EK::Map(_) => {
            let mut most = 0;
            crate::fast::parts_of(&k, &mut |x| most = most.max(x.height));
            2 + most
        }
        _ => 0,
    };
    Expr { k, sp, ty: Ty::Err, paren: false, height, rg: ANY }
}

/// The literal `v`, or `-v`.
fn int(v: u128, neg: bool, sp: Span) -> R<EK> {
    if v >> 127 != 0 && !(neg && v == 1 << 127) {
        return if neg { Err(Diag::new("FDG0001", sp, "this number is too large for every type")) } else { Ok(EK::Huge(v)) };
    }
    Ok(EK::Int(if neg { (v as i128).wrapping_neg() } else { v as i128 }))
}

/// A type as it is written.
pub fn show_ty(t: &TyEx) -> String {
    match t {
        TyEx::Name(n, _) => n.clone(),
        TyEx::Arr(t) => format!("[{}]", show_ty(t)),
        TyEx::Map(k, _, v) => format!("{{{}: {}}}", show_ty(k), show_ty(v)),
        TyEx::Opt(t, _) => format!("{}?", show_val(t)),
        TyEx::Fn(ps, r) => format!("fn({}){}", ps.iter().map(show_ty).collect::<Vec<_>>().join(", "), r.as_ref().map_or(String::new(), |r| format!(" -> {}", show_ty(r)))),
        TyEx::Res(v, e, _) => format!("{}!{}", v.as_ref().map_or(String::new(), |v| show_val(v)), e.as_ref().map_or(String::new(), |e| show_ty(e))),
        TyEx::Gen(n, _, a) => format!("{n}[{}]", a.iter().map(show_ty).collect::<Vec<_>>().join(", ")),
    }
}

/// A type before `?` or `!`: a function type needs parentheses there.
fn show_val(t: &TyEx) -> String {
    if matches!(t, TyEx::Fn(..)) { format!("({})", show_ty(t)) } else { show_ty(t) }
}

/// The Fledge constraint for a bound of another language: Some(None) for one that Fledge does not need.
fn bound(n: &str) -> Option<Option<&'static str>> {
    Some(match n {
        "Ord" | "PartialOrd" | "Comparable" | "Ordered" | "cmp.Ordered" | "constraints.Ordered" | "Ordering" | "Ord_" => Some("ord"),
        "Eq" | "PartialEq" | "Equatable" | "comparable" | "Equals" | "Equality" => Some("eq"),
        "Hash" | "Hashable" | "Key" => Some("key"),
        "Num" | "Number" | "Numeric" | "Integer" | "Float" | "Real" | "Add" | "Arithmetic" | "AdditiveArithmetic" | "BinaryInteger" | "FloatingPoint" | "Signed" | "constraints.Integer" | "constraints.Float" => Some("num"),
        "Copy" | "Clone" | "Debug" | "Display" | "Sized" | "Send" | "Sync" | "Default" | "any" | "Any" | "AnyObject" | "Object" | "ToString" | "Show" | "Printable" | "CustomStringConvertible" => None,
        _ => return None,
    })
}
/// `[A, B: ord]` as written in Fledge.
pub fn show_params(ps: &[TParam]) -> String {
    let one = |p: &TParam| if p.cons.is_empty() { p.name.clone() } else { format!("{}: {}", p.name, p.cons.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" + ")) };
    format!("[{}]", ps.iter().map(one).collect::<Vec<_>>().join(", "))
}

/// Later steps walk an expression recursively; a deeper one could overflow the stack.
/// The limit: 2000 operators, or 1000 of the rest (tests/tall.sh).
fn tall(e: &Expr) -> R<()> {
    if e.height > 2000 {
        return Err(Diag::new("FDG0002", e.sp, "this expression is too long; split it with a variable"));
    }
    Ok(())
}

impl Parser {
    pub fn new(t: Vec<Tok>) -> Parser {
        let mut ifaces = vec![];
        for (k, w) in t.iter().enumerate() {
            if let (T::Id(x), Some(Tok { t: T::Id(n), .. })) = (&w.t, t.get(k + 1)) {
                if (x == "interface" || x == "trait") && (k == 0 || t[k].nl) {
                    ifaces.push(n.clone());
                }
            }
        }
        // only a script needs them (script_main), and most files are none
        let ids = if may_be_script(&t) { names(&t) } else { vec![] };
        Parser { t, i: 0, attrs: vec![], done_attrs: vec![], in_field: false, in_param: false, fixed: None, depth: 0, colons: 0, colons_next: 0, no_struct: false, nest: 0, errs: vec![], paths: vec![], coll: None, ifaces, modes: vec![], script: vec![], top_lets: vec![], item_toks: vec![], in_branch: 0, ids }
    }
    fn cur(&self) -> &Tok {
        &self.t[self.i]
    }
    /// the token after the current one; the last token (end of file) when there is none
    fn next(&self) -> &Tok {
        &self.t[(self.i + 1).min(self.t.len() - 1)]
    }
    fn prev(&self) -> Span {
        self.t[self.i.saturating_sub(1)].sp
    }
    fn at(&self, p: &str) -> bool {
        matches!(&self.cur().t, T::P(q) | T::Kw(q) if *q == p)
    }
    fn bump(&mut self) -> Tok {
        let t = self.t[self.i].take();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        t
    }
    /// The statement from here ends with `++` or `--`: the place of the first sign, and whether it is `--`.
    fn incr_ahead(&self) -> Option<(usize, bool)> {
        let mut depth = 0i32;
        let mut j = self.i;
        while j < self.t.len() {
            let t = &self.t[j];
            if j > self.i && depth == 0 && (t.nl || matches!(t.t, T::Eof | T::P("}"))) {
                break;
            }
            match t.t {
                T::Eof => break,
                T::P("(" | "[" | "{") => depth += 1,
                T::P(")" | "]" | "}") => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        if j < self.i + 3 {
            return None;
        }
        let (a, b) = (&self.t[j - 2], &self.t[j - 1]);
        match (&a.t, &b.t) {
            (T::P("+"), T::P("+")) | (T::P("-"), T::P("-")) if a.sp.e == b.sp.s && !b.nl => Some((j - 2, a.t == T::P("-"))),
            _ => None,
        }
    }
    fn eat(&mut self, p: &str) -> bool {
        let y = self.at(p);
        if y && self.i + 1 < self.t.len() {
            self.i += 1;
        }
        y
    }
    fn expect(&mut self, p: &str, ctx: &str) -> R<Span> {
        if self.at(p) {
            return Ok(self.bump().sp);
        }
        Err(Diag::new("FDG0002", self.cur().sp, format!("expected `{p}` {ctx}, found {}", show(&self.cur().t))))
    }
    fn ident(&mut self, what: &str) -> R<(String, Span)> {
        match &self.cur().t {
            T::Id(s) if s.contains('.') && what != "a type" => {
                Err(Diag::new("FDG0002", self.cur().sp, format!("expected {what}, found `{s}`, a name of another file")))
            }
            T::Id(_) => match self.bump() {
                Tok { t: T::Id(s), sp, .. } => Ok((s, sp)),
                _ => unreachable!(),
            },
            t => Err(Diag::new("FDG0002", self.cur().sp, format!("expected {what}, found {}", show(t)))),
        }
    }

    pub fn program(&mut self) -> Prog {
        let mut p = Prog::default();
        while self.cur().t != T::Eof {
            let start = self.i;
            let stmts = self.script.len() + self.top_lets.len();
            let r = self.item(&mut p);
            if self.script.len() + self.top_lets.len() == stmts {
                self.item_toks.push((start, self.i));
            }
            if let Err(d) = r {
                self.errs.push(d);
                self.depth = 0;
                self.no_struct = false;
                self.nest = 0;
                if self.i == start {
                    self.bump();
                }
                // resume at the next top-level item
                while self.cur().t != T::Eof
                    && !(self.cur().nl && (self.at("fn") || self.at("@") || self.at("struct") || self.at_value_struct() || self.at_enum() || self.at("test") || self.at_const() || self.at_item_word("extern") || self.at_item_word("link") || self.at_iface_word()))
                {
                    self.bump();
                }
            }
        }
        self.script_main(&mut p);
        p.attrs = std::mem::take(&mut self.done_attrs);
        p.modes = std::mem::take(&mut self.modes);
        for (n, sp) in std::mem::take(&mut self.paths) {
            let d = Diag::new("FDG0003", sp, format!("write `{n}.` before a variant"));
            self.errs.push(if p.enums.iter().any(|e| e.name == n) { d.fix(sp.s, sp.e, ".") } else { Diag::new("FDG0002", sp, "there is no `::`; a name of another file is written shapes.area, after `use shapes` at the top, and built-ins are called by their name") });
        }
        p
    }

    /// `checked` or `unchecked`, which are words only before `{` and `(`
    fn mode(&self) -> Option<bool> {
        match &self.cur().t {
            T::Id(s) if s == "checked" => Some(true),
            T::Id(s) if s == "unchecked" => Some(false),
            _ => None,
        }
    }
    /// Put the bracket `sp` around `e`. True when `e` is a whole `checked(x)` or `unchecked(x)`: that one then reaches
    /// over the new bracket too, which has no operator of its own.
    fn around(&mut self, e: &mut Expr, sp: Span) -> bool {
        let m = self.modes.last_mut().filter(|m| e.paren && m.sp == e.sp);
        let had = m.is_some();
        if let Some(m) = m {
            m.sp = sp;
        }
        e.sp = sp;
        e.paren = true;
        had
    }
    /// The name of a function or type, which cannot be `checked` or `unchecked`.
    fn new_name(&mut self, what: &str) -> R<(String, Span)> {
        if self.mode().is_some() {
            let T::Id(n) = &self.cur().t else { unreachable!() };
            let to = if n == "checked" { "validated" } else { "unvalidated" };
            let d = Diag::new("FDG0002", self.cur().sp, format!("`{n}` is a word of the language, `{n} {{ ... }}` and `{n}(x)` (spec/numbers.md), so it cannot be {what}; pick another name, such as `{to}`"));
            self.errs.push(d);
        }
        self.ident(what)
    }

    /// `extern` and `link` are no keywords: only at the start of an item
    fn at_item_word(&self, w: &str) -> bool {
        matches!(&self.cur().t, T::Id(s) if s == w) && self.t.get(self.i + 1).is_some_and(|t| !t.nl)
    }

    /// `@name` or `@name(a, b)`, any number of them, kept until the next name.
    fn attributes(&mut self) -> R<()> {
        while self.at("@") {
            let st = self.bump().sp;
            let (name, _) = self.ident("an attribute name after `@`")?;
            let mut args = vec![];
            if self.eat("(") {
                while !self.at(")") {
                    let t = self.bump();
                    args.push(match t.t {
                        T::Int(v) => v.to_string(),
                        T::Id(s) => s,
                        x => return Err(Diag::new("FDG0002", t.sp, format!("expected a number or a name in the attribute, found {}", show(&x)))),
                    });
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")", "after the arguments of the attribute")?;
            }
            self.attrs.push(Attr { name, args, sp: st.to(self.prev()), on: Span::default() });
        }
        Ok(())
    }
    /// Gives the attributes read to the name at `on`.
    fn attach(&mut self, on: Span) {
        for mut a in self.attrs.drain(..) {
            a.on = on;
            self.done_attrs.push(a);
        }
    }

    fn item(&mut self, p: &mut Prog) -> R<()> {
        self.attrs.clear();
        self.attributes()?;
        if !self.attrs.is_empty() && !self.at("fn") && !self.at("struct") && !self.at_value_struct() {
            return Err(Diag::new("FDG0002", self.cur().sp, format!("expected `fn`, `struct` or `value struct` after the attribute, found {}", show(&self.cur().t))));
        }
        if self.at_item_word("link") {
            let at = self.bump().sp;
            let t = self.bump();
            let T::Str(name) = t.t else {
                return Err(Diag::new("FDG0002", t.sp, "`link` takes a library or C file in quotes: link \"z\" or link \"vendor/tiny.c\""));
            };
            p.links.push((name, at.to(t.sp)));
            if !self.cur().nl && matches!(&self.cur().t, T::Id(n) if n == "threadsafe") {
                p.threadsafe_links.push(self.bump().sp);
            }
            if !self.semicolons("\n") && self.cur().t != T::Eof && !self.cur().nl {
                return Err(self.junk());
            }
        } else if self.at_item_word("extern") {
            let at = self.bump().sp;
            if let T::Str(abi) = &self.cur().t {
                let sp = self.cur().sp;
                let d = Diag::new("FDG0003", sp, format!("write `extern fn`; every extern function is a C function, without `\"{abi}\"`"));
                self.errs.push(d.fix(at.e, sp.e, ""));
                self.bump();
            }
            if !self.eat("fn") {
                return Err(Diag::new("FDG0002", self.cur().sp, "expected `fn` after `extern`: extern fn strlen(s: str) -> long"));
            }
            let (name, sp) = self.new_name("a function name")?;
            let (params, ret) = self.signature(false)?;
            let mut sym = name.clone();
            if self.eat("=") {
                let t = self.bump();
                let T::Str(s) = t.t else {
                    return Err(Diag::new("FDG0002", t.sp, "after `=` comes the name of the C function in quotes: extern fn length(s: str) -> long = \"strlen\""));
                };
                sym = s;
            }
            if self.at("{") {
                return Err(Diag::new("FDG0002", self.cur().sp, "an `extern fn` has no body: its code is in C"));
            }
            let ext = Some(Ext { sym, ..Ext::default() });
            p.funcs.push(Func { name, sp, params, ret, body: vec![], is_test: false, ext, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 });
            if !self.semicolons("\n") && self.cur().t != T::Eof && !self.cur().nl {
                return Err(self.junk());
            }
        } else if self.at_iface_word() {
            self.iface_item(p)?;
        } else if self.eat("fn") {
            let (name, sp) = self.fn_name()?;
            self.attach(sp);
            if is_op_name(&name) && (self.at("[") || self.at("<")) {
                return Err(Diag::new("FDG0002", self.cur().sp, format!("an operator cannot be generic; write one for each type: fn {name}(a: Fixed, b: Fixed) -> Fixed")));
            }
            let mut tps = if is_op_name(&name) { None } else { self.type_params()? };
            let (params, ret) = self.signature(true)?;
            self.where_clause(&mut tps);
            self.canonical(&tps);
            self.clauses(sp, &mut p.contracts)?;
            let body = self.fn_body(ret.is_some())?;
            let f = Func { name, sp, params, ret, body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 };
            match tps {
                Some((tps, ..)) => p.gfuncs.push((tps, f)),
                None => p.funcs.push(f),
            }
        } else if self.at("struct") || self.at_value_struct() {
            // `value struct`: copied on assignment (spec/values.md)
            let by_value = !self.eat("struct");
            if by_value {
                self.bump();
                self.bump();
            }
            let (name, sp) = self.new_name("a struct name")?;
            let c = self.attrs.iter().any(|a| a.name == "c");
            self.attach(sp);
            let mut tps = self.type_params()?;
            self.where_clause(&mut tps);
            self.canonical(&tps);
            self.expect("{", "after the struct name")?;
            let mut fields = vec![];
            while !self.at("}") {
                // `invariant lo <= hi` among the fields (spec/contracts.md); a field may still be named invariant
                if matches!(&self.cur().t, T::Id(w) if w == "invariant") && !matches!(self.t[self.i + 1].t, T::P(":")) {
                    let at = self.bump().sp;
                    let e = self.header()?;
                    p.contracts.push(Clause { kind: INVARIANT, sp: at.to(e.sp), e, on: sp });
                    if !self.semicolons(",") && !self.eat(",") && !self.at("}") && !self.cur().nl {
                        return Err(Diag::new("FDG0002", self.cur().sp, "an invariant ends at the end of its line"));
                    }
                    continue;
                }
                self.attributes()?;
                // `a, b: long` declares both
                let mut names = vec![self.ident("a field name")?];
                while self.eat(",") {
                    names.push(self.ident("a field name")?);
                }
                for (_, s) in &names {
                    self.attach(*s);
                }
                self.expect(":", "and a type after the field name")?;
                self.in_field = self.at("[");
                let ty = self.ty()?;
                self.in_field = false;
                // the N of `[T; N]` goes with the field as an attribute that no program can write (shader/layout.rs)
                if let Some((n, sp)) = self.fixed.take() {
                    self.done_attrs.extend(names.iter().map(|x| Attr { name: FIXED.into(), args: vec![n.clone()], sp, on: x.1 }));
                }
                for (n, s) in names {
                    fields.push((n, s, ty.clone()));
                }
                if !self.semicolons(",") && !self.eat(",") && !self.at("}") && !self.cur().nl {
                    return Err(Diag::new("FDG0002", self.cur().sp, "separate fields with `,` or a new line"));
                }
            }
            self.expect("}", "after the fields")?;
            self.semicolons("");
            let st = Struct { name, sp, fields, tys: vec![], at: Layout::default(), value: false, vat: Layout::default(), by_value, c, del: false, own: false };
            match tps {
                Some((tps, ..)) => p.gstructs.push((tps, st)),
                None => p.structs.push(st),
            }
        } else if self.at_enum() {
            self.bump();
            let e = self.enumeration()?;
            p.enums.push(e);
        } else if self.eat("test") {
            let t = self.bump();
            let T::Str(name) = t.t else {
                let m = if matches!(t.t, T::Fmt(..)) { "a test name holds no values; write it without `$`" } else { "a test needs a name in quotes: test \"adds numbers\" { ... }" };
                return Err(Diag::new("FDG0002", t.sp, m));
            };
            let body = self.block()?;
            p.funcs.push(Func { name, sp: t.sp, params: vec![], ret: None, body, is_test: true, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 });
        } else if self.at_const() {
            self.bump();
            let (name, sp) = self.ident("a constant name")?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=", "and a value")?;
            let val = self.expr()?;
            // a table of constants is a global that nothing changes (check/global.rs)
            if matches!(val.k, EK::Array(_)) {
                p.globals.push(Global { name, sp, ty, val, mutable: false, table: true });
            } else {
                p.consts.push(Const { name, sp, ty, val });
            }
            if !self.semicolons("\n") && self.cur().t != T::Eof && !self.cur().nl {
                return Err(self.junk());
            }
        } else if matches!(&self.cur().t, T::Id(s) if matches!(s.as_str(), "use" | "import" | "from" | "mod" | "allow")) {
            let allow = matches!(&self.cur().t, T::Id(s) if s == "allow");
            let sp = self.cur().sp;
            while self.cur().t != T::Eof && (self.cur().sp == sp || !self.cur().nl) {
                self.bump();
            }
            let m = if allow {
                "`allow` lines stand at the top of the main file, with the `use` lines (spec/permissions.md)"
            } else {
                "write `use shapes` for shapes.fdg, at the top of the file, above everything else"
            };
            self.errs.push(Diag::new("FDG0002", sp.to(self.prev()), m));
        } else if self.at("if") && (self.in_branch > 0 || self.at_cfg_if()) {
            self.top_if(p, false)?;
        } else if self.at("let") || self.at("var") {
            let mutable = self.at("var");
            let word = self.bump().sp;
            let (name, sp) = self.ident("a variable name")?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=", "and a value: a global needs one")?;
            let from = self.i;
            let val = self.expr()?;
            p.globals.push(Global { name, sp, ty, val, mutable, table: false });
            if self.in_branch == 0 {
                self.top_lets.push((self.script.len(), p.globals.len() - 1, word, (from, self.i)));
            }
            if !self.semicolons("\n") && self.cur().t != T::Eof && !self.cur().nl {
                return Err(self.junk());
            }
        } else if self.in_branch == 0 && !matches!(self.cur().t, T::P("}" | ")" | "]")) {
            // a statement: the program is a script, and its statements are the body of `main`
            let st = self.stmt(false)?;
            self.script.push(st);
            self.semicolons("\n");
        } else {
            return Err(Diag::new("FDG0002", self.cur().sp, format!("expected `fn`, `struct`, `enum`, `interface`, `impl`, `const`, `test`, `extern fn` or `link` at the top level, found {}", show(&self.cur().t))));
        }
        Ok(())
    }

    /// Whether the `if` here is the conditional compilation of items, `if target.os == "ios" {`, or a statement of a
    /// script: its condition names `target` or `feature(`, or an item follows the `{`.
    fn at_cfg_if(&self) -> bool {
        let mut k = self.i + 1;
        while k + 1 < self.t.len() && !self.t[k].nl && !matches!(self.t[k].t, T::P("{") | T::Eof) {
            if matches!((&self.t[k].t, &self.t[k + 1].t), (T::Id(a), T::P(b)) if a == "target" && *b == "." || a == "feature" && *b == "(") {
                return true;
            }
            k += 1;
        }
        let item = |t: &T| matches!(t, T::Kw("fn" | "struct" | "test") | T::P("@")) || matches!(t, T::Id(w) if matches!(w.as_str(), "enum" | "const" | "extern" | "link" | "interface" | "impl"));
        matches!(self.t[k].t, T::P("{")) && self.t.get(k + 1).is_some_and(|n| item(&n.t))
    }

    /// The statements at the top level become `main`, in their order (spec/script.md). A top-level `let` or `var`
    /// that no function, test or global uses is a local of `main`; the others stay globals, set before `main` runs.
    fn script_main(&mut self, p: &mut Prog) {
        let script = std::mem::take(&mut self.script);
        let lets = std::mem::take(&mut self.top_lets);
        let Some(first) = script.first().map(|s| s.sp) else { return };
        if p.funcs.iter().any(|f| f.name == "main" && !f.is_test) {
            self.errs.push(Diag::new("FDG0002", first, "a file with `fn main` has no statements at the top level; move this into `main`"));
            return;
        }
        // the names the items use, and then the values of the globals among the lets
        // the names an item uses, less those it declares itself: a parameter `n` is not the script's `n`
        let names = |t: &[Option<(Box<str>, bool)>], out: &mut std::collections::HashSet<String>| {
            let own: std::collections::HashSet<&str> = t.iter().flatten().filter(|n| n.1).map(|n| &*n.0).collect();
            out.extend(t.iter().flatten().filter(|n| !own.contains(&*n.0)).map(|n| n.0.to_string()));
        };
        let mut used = std::collections::HashSet::new();
        for &(a, b) in &self.item_toks {
            names(self.ids.get(a..b).unwrap_or(&[]), &mut used);
        }
        let mut global = vec![false; lets.len()];
        loop {
            let mut more = false;
            for (k, l) in lets.iter().enumerate() {
                if !global[k] && used.contains(&p.globals[l.1].name) {
                    global[k] = true;
                    more = true;
                    names(self.ids.get(l.3 .0..l.3 .1).unwrap_or(&[]), &mut used);
                }
            }
            if !more {
                break;
            }
        }
        let n = script.len();
        let mut at: Vec<Vec<Stmt>> = (0..=n).map(|_| vec![]).collect();
        let mut gone = vec![false; p.globals.len()];
        for ((k, g, word, _), _) in lets.into_iter().zip(global).filter(|l| !l.1) {
            gone[g] = true;
            let v = &p.globals[g];
            let k = k.min(n);
            at[k].push(Stmt { k: SK::Let(v.name.clone(), v.sp, word, v.mutable, v.ty.clone(), v.val.clone(), 0), sp: word.to(v.val.sp) });
        }
        let mut body = vec![];
        for (k, st) in script.into_iter().enumerate() {
            body.append(&mut at[k]);
            body.push(st);
        }
        body.append(&mut at[n]);
        let mut k = 0;
        p.globals.retain(|_| {
            k += 1;
            !gone[k - 1]
        });
        p.funcs.push(Func { name: "main".into(), sp: first, params: vec![], ret: None, body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 });
    }

    /// A top-level `if target.os == "ios" { items } else { items }` (spec/conditional.md): the items of the branch
    /// that holds go to `p`; the others are only parsed. `done`: an earlier branch of the chain was taken.
    fn top_if(&mut self, p: &mut Prog, done: bool) -> R<()> {
        self.bump();
        let c = self.header()?;
        let take = !done
            && match crate::cfg::eval(&c) {
                Ok(b) => b,
                Err((sp, m)) => {
                    self.errs.push(Diag::new("FDG0021", sp, m));
                    false
                }
            };
        self.branch(p, take)?;
        if self.eat("else") {
            if self.at("if") {
                return self.top_if(p, done || take);
            }
            self.branch(p, !done && !take)?;
        }
        Ok(())
    }
    fn branch(&mut self, p: &mut Prog, take: bool) -> R<()> {
        self.expect("{", "after the condition: if target.os == \"macos\" { fn ... }")?;
        let (mut skip, attrs) = (Prog::default(), self.done_attrs.len());
        self.in_branch += 1;
        while !self.at("}") && self.cur().t != T::Eof {
            let r = if take { self.item(p) } else { self.item(&mut skip) };
            if r.is_err() {
                self.in_branch -= 1;
                r?;
            }
        }
        self.in_branch -= 1;
        if !take {
            self.done_attrs.truncate(attrs);
        }
        self.expect("}", "at the end of the items")?;
        Ok(())
    }

    /// `requires x > 0` and `ensures result > x` after the signature of the function named at `on`, on its line or
    /// the lines below (spec/contracts.md); contracts of other languages are FDG0003 with a fix.
    fn clauses(&mut self, on: Span, out: &mut Vec<Clause>) -> R<()> {
        loop {
            let t = (self.cur().t.clone(), self.cur().sp);
            let next = &self.t[(self.i + 1).min(self.t.len() - 1)];
            // these words cannot stand after a signature otherwise
            let (paren, open) = (matches!(next.t, T::P("(")) && !next.nl, next.sp.s);
            let word = |w: &str| matches!(&t.0, T::Id(x) if x == w);
            let sp = t.1;
            let kind = if word("requires") || word("ensures") {
                self.bump();
                if word("requires") { REQUIRES } else { ENSURES }
            } else if word("require") || word("ensure") {
                // Eiffel
                let to = if word("require") { "requires" } else { "ensures" };
                self.errs.push(Diag::new("FDG0003", sp, format!("write `{to}`")).fix(sp.s, sp.e, to));
                self.bump();
                if word("require") { REQUIRES } else { ENSURES }
            } else if (word("pre") || t.0 == T::Kw("in")) && paren {
                // C++26 pre(x > 0), D in(x > 0)
                self.errs.push(Diag::new("FDG0003", sp, "a precondition is written `requires x > 0` after the signature").fix(sp.s, open, "requires "));
                self.bump();
                REQUIRES
            } else if (word("post") || word("out")) && paren {
                // C++26 post(r: r > 0), D out(r; r > 0): the result is called `result`
                self.bump();
                self.bump();
                let mut name = None;
                if let T::Id(n) = &self.cur().t {
                    let sep = if word("post") { ":" } else { ";" };
                    if matches!(self.t[self.i + 1].t, T::P(p) if p == sep) {
                        name = Some(n.clone());
                        self.bump();
                    }
                }
                if self.at(";") || self.at(":") {
                    self.bump();
                }
                let start = self.cur().sp.s;
                // the uses of the name, up to the closing bracket; parsing takes the text out of the tokens
                let (mut k, mut open) = (self.i, 1);
                while open > 0 && self.t[k].t != T::Eof {
                    match &self.t[k].t {
                        T::P("(") => open += 1,
                        T::P(")") => open -= 1,
                        T::Id(x) if Some(x) == name.as_ref() => {
                            let s = self.t[k].sp;
                            self.errs.push(Diag::new("FDG0003", s, "the result is called `result`").fix(s.s, s.e, "result"));
                        }
                        _ => {}
                    }
                    k += 1;
                }
                let e = self.inside(|p| p.expr())?;
                self.expect(")", "to close the bracket")?;
                self.errs.push(Diag::new("FDG0003", sp, "a postcondition is written `ensures result > 0` after the signature").fix(sp.s, start, "ensures ("));
                out.push(Clause { kind: ENSURES, sp: sp.to(self.prev()), e, on });
                continue;
            } else if word("with") && matches!(&self.t[self.i + 1].t, T::Id(x) if x == "Pre" || x == "Post") {
                // Ada: with Pre => x > 0, Post => F'Result > 0
                let mut from = self.bump().sp.s;
                loop {
                    let k = self.cur().sp;
                    let pre = matches!(&self.cur().t, T::Id(x) if x == "Pre");
                    self.bump();
                    let arrow = self.expect("=>", "after Pre or Post")?;
                    let to = if pre { "requires" } else { "ensures" };
                    let lead = if from == sp.s { "" } else { " " };
                    let d = Diag::new("FDG0003", k, format!("write `{to} x > 0` after the signature, without `with`, `,` and `=>`"));
                    self.errs.push(d.fix(from, arrow.e, format!("{lead}{to}")));
                    let e = self.header()?;
                    out.push(Clause { kind: if pre { REQUIRES } else { ENSURES }, sp: k.to(e.sp), e, on });
                    if !(self.at(",") && matches!(&self.t[self.i + 1].t, T::Id(x) if x == "Pre" || x == "Post")) {
                        break;
                    }
                    from = self.bump().sp.s;
                }
                continue;
            } else {
                return Ok(());
            };
            let e = self.header()?;
            self.message("a contract has no message; FDG1028 shows the clause and its values");
            out.push(Clause { kind, sp: sp.to(e.sp), e, on });
        }
    }

    /// Python's `assert x > 0, "message"`: the message becomes a comment, or goes if code follows on the line.
    fn message(&mut self, m: &str) {
        if !self.at(",") || self.cur().nl {
            return;
        }
        let next = &self.t[self.i + 1];
        let T::Str(text) = &next.t else { return };
        let (comma, s) = (self.cur().sp, next.sp);
        let after = &self.t[(self.i + 2).min(self.t.len() - 1)];
        let text = if after.nl || after.t == T::Eof { format!(" // {}", text.replace(['\n', '\r'], " ")) } else { String::new() };
        self.errs.push(Diag::new("FDG0003", comma.to(s), m).fix(comma.s, s.e, text));
        self.bump();
        self.bump();
    }
    /// `interface`, `impl` and `trait` are no keywords: only at the start of an item, before a name
    fn at_iface_word(&self) -> bool {
        matches!(&self.cur().t, T::Id(s) if s == "interface" || s == "impl" || s == "trait") && self.t.get(self.i + 1).is_some_and(|t| !t.nl && matches!(t.t, T::Id(_)))
    }
    /// The name after `fn`: a name, or an operator for `fn +(a: Fixed, b: Fixed) -> Fixed`.
    fn fn_name(&mut self) -> R<(String, Span)> {
        let sp = self.cur().sp;
        let op = match &self.cur().t {
            T::P(q) => *q,
            _ => return self.new_name("a function name"),
        };
        if op == "[" {
            self.bump();
            let end = self.expect("]", "after `[`: fn [](g: Grid, i: int) -> f64 reads an item, fn []=(g: Grid, i: int, x: f64) stores one")?;
            if self.at("=") && self.cur().sp.s == end.e {
                let e = self.bump().sp;
                return Ok(("[]=".into(), sp.to(e)));
            }
            return Ok(("[]".into(), sp.to(end)));
        }
        if OPS.contains(&op) {
            self.bump();
            return Ok((op.into(), sp));
        }
        let m = match op {
            "!=" => "`!=` comes from `==`: define fn ==(a: T, b: T) -> bool".to_string(),
            ">" | "<=" | ">=" => format!("`{op}` comes from `<`: define fn <(a: T, b: T) -> bool"),
            "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" => format!("`{op}` comes from `{}`: define that one", &op[..op.len() - 1]),
            "&&" | "||" | "!" | "??" | "?" | ".." => format!("`{op}` cannot be defined"),
            _ => return self.new_name("a function name"),
        };
        Err(Diag::new("FDG0002", sp, m))
    }
    /// `interface Shape { ... }` or `impl Shape for Circle { ... }` (spec/interfaces.md).
    fn iface_item(&mut self, p: &mut Prog) -> R<()> {
        let w = self.bump();
        let T::Id(word) = w.t else { unreachable!() };
        if word == "trait" {
            self.errs.push(Diag::new("FDG0003", w.sp, "write `interface`").fix(w.sp.s, w.sp.e, "interface"));
        }
        if word == "impl" {
            // also one of another file: impl shapes.Shape for Circle
            let (iface, isp) = match self.cur().t.clone() {
                T::Id(s) if s.contains('.') => (s, self.bump().sp),
                _ => self.ident("an interface name")?,
            };
            self.used_file(&iface, isp)?;
            if !self.at("for") {
                let m = format!("there are no methods; write the functions at the top level, as fn area(x: {iface}) -> f64, or implement an interface: impl Shape for {iface} {{ ... }}");
                self.errs.push(Diag::new("FDG0002", isp, m));
                if self.at("{") {
                    self.members(false)?;
                }
                return Ok(());
            }
            self.bump();
            let ty = self.ty()?;
            let funcs = self.members(false)?.into_iter().map(|x| x.0).collect();
            p.impls.push(Impl { iface, isp, ty, sp: w.sp, funcs, fns: vec![], of: None, variant: 0 });
            return Ok(());
        }
        let (name, sp) = self.new_name("an interface name")?;
        if self.at("[") || self.at("<") {
            return Err(Diag::new("FDG0002", self.cur().sp, "an interface takes no type parameters; generic functions take the interface as a constraint: fn total[T: Shape](items: [T])"));
        }
        let members = self.members(true)?.into_iter().map(|(f, default)| Member { default, f, generic: None, dispatch: None }).collect();
        p.ifaces.push(Iface { name, sp, members, en: None, impls: vec![] });
        Ok(())
    }
    /// The functions in `{ }` of an interface (`sigs`: the body may be left out) or an impl, and whether each
    /// has a body.
    fn members(&mut self, sigs: bool) -> R<Vec<(Func, bool)>> {
        self.expect("{", "to open the list of functions")?;
        let mut out = vec![];
        while !self.at("}") {
            if self.cur().t == T::Eof {
                return Err(Diag::new("FDG0002", self.cur().sp, "expected `}` at the end of the list of functions"));
            }
            if !self.eat("fn") {
                let m = if sigs { "an interface holds only functions: fn area(s: Self) -> f64" } else { "an impl holds only functions: fn area(c: Circle) -> f64 { ... }" };
                return Err(Diag::new("FDG0002", self.cur().sp, format!("{m}; found {}", show(&self.cur().t))));
            }
            let (name, sp) = self.fn_name()?;
            if self.at("[") || self.at("<") {
                return Err(Diag::new("FDG0002", self.cur().sp, "a function of an interface or impl takes no type parameters"));
            }
            let (params, ret) = self.signature(false)?;
            let mut body = vec![];
            let has = self.at("{") || self.at("=") || !sigs;
            if has {
                body = self.fn_body(ret.is_some())?;
            } else if !self.semicolons("\n") && !self.at("}") && !self.cur().nl {
                return Err(self.junk());
            }
            out.push((Func { name, sp, params, ret, body, is_test: false, ext: None, nparams: 0, locals: vec![], ret_ty: Ty::Void, env: Layout::default(), has: 0 }, has));
        }
        self.bump();
        self.semicolons("");
        Ok(out)
    }

    /// `(a: int, b: str) -> T` of a function
    #[allow(clippy::type_complexity)]
    fn signature(&mut self, clauses: bool) -> R<(Vec<(String, Span, TyEx)>, Option<TyEx>)> {
        let mut params = vec![];
        self.expect("(", "after the function name")?;
        while !self.at(")") {
            self.attributes()?;
            // `(lo, hi: int)` gives both the type
            let mut names = vec![self.ident("a parameter name")?];
            while self.at(",") && matches!(self.t.get(self.i + 1).map(|t| &t.t), Some(T::Id(_))) && matches!(self.t.get(self.i + 2).map(|t| &t.t), Some(T::P("," | ":"))) {
                self.bump();
                names.push(self.ident("a parameter name")?);
            }
            // `@workgroup(64) a, b: [float]`: of both names or of the first? It says so itself
            if let (Some(a), [first, second, ..]) = (self.attrs.first(), &names[..]) {
                let m = format!("@{} stands before one name; give each its own type, {}: T, and its own attribute if it needs one, @{}(...) {}: T", a.name, first.0, a.name, second.0);
                self.errs.push(Diag::new("FDG0015", a.sp, m));
            }
            for (_, s) in &names {
                self.attach(*s);
            }
            self.expect(":", "and a type after the parameter name")?;
            self.in_param = self.at("[");
            let ty = self.ty()?;
            self.in_param = false;
            // a table of textures of an entry point, as for fields (shader/lower.rs checks it)
            if let Some((n, sp)) = self.fixed.take() {
                self.done_attrs.extend(names.iter().map(|x| Attr { name: FIXED.into(), args: vec![n.clone()], sp, on: x.1 }));
            }
            for (n, s) in names {
                params.push((n, s, ty.clone()));
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")", "after the parameters")?;
        let ret = if self.eat("->") { Some(self.ty_before_clauses(clauses)?) } else { None };
        Ok((params, ret))
    }

    /// Type parameters `[T, U: ord]` after the name of a function or struct, also as `<T: Ord>` of other
    /// languages: the parameters, the place of the list, and whether it was written the Fledge way.
    #[allow(clippy::type_complexity)]
    fn type_params(&mut self) -> R<Option<(Vec<TParam>, Span, bool)>> {
        let angle = self.at("<");
        if !angle && !self.at("[") {
            return Ok(None);
        }
        let open = self.bump().sp;
        let close = if angle { ">" } else { "]" };
        let mut ps: Vec<TParam> = vec![];
        let mut plain = !angle;
        self.depth += 1;
        while !self.at(close) {
            let (name, sp) = self.ident("a type parameter, as in fn first[T](a: [T]) -> T?")?;
            let mut cons = vec![];
            if self.eat(":") || matches!(&self.cur().t, T::Id(x) if x == "extends") && { plain = false; self.bump(); true } {
                plain &= self.bounds(&mut cons)?;
            }
            if ps.iter().any(|p| p.name == name) {
                self.depth -= 1;
                return Err(Diag::new("FDG0004", sp, format!("type parameter `{name}` is already defined")));
            }
            ps.push(TParam { name, sp, cons, ifs: vec![] });
            if !self.eat(",") {
                break;
            }
        }
        self.depth -= 1;
        let end = self.expect(close, "after the type parameters")?;
        if ps.is_empty() {
            return Err(Diag::new("FDG0002", open.to(end), "a generic function or struct needs a type parameter, as in fn first[T](a: [T]) -> T?"));
        }
        Ok(Some((ps, open.to(end), plain)))
    }
    /// `n.Shape` where this file has no `use n`: the lexer joins only the names of files that it uses.
    fn used_file(&self, n: &str, sp: Span) -> R<()> {
        match self.t.get(self.i + 1) {
            Some(Tok { t: T::Id(x), .. }) if self.at(".") => Err(Diag::new("FDG0005", sp, format!("unknown name `{n}`; for `{x}` of {n}.fdg add `use {n}` at the top"))),
            _ => Ok(()),
        }
    }
    /// Constraints after `T:`, joined by `+` (or `&`); false if one is written as in another language.
    fn bounds(&mut self, cons: &mut Vec<(String, Span)>) -> R<bool> {
        let mut plain = true;
        loop {
            let (n, sp) = match &self.cur().t {
                T::Id(_) => {
                    let t = self.bump();
                    let T::Id(n) = t.t else { unreachable!() };
                    (n, t.sp)
                }
                _ => return Err(Diag::new("FDG0002", self.cur().sp, format!("expected a constraint after `:`: {}, found {}", CONS.iter().map(|c| c.0).collect::<Vec<_>>().join(", "), show(&self.cur().t)))),
            };
            self.used_file(&n, sp)?;
            // Comparable<T>
            if self.at("<") {
                plain = false;
                let mut open = 0;
                loop {
                    if self.at("<") {
                        open += 1;
                    } else if self.at(">") {
                        open -= 1;
                    } else if self.at(">>") && open == 1 {
                        // Comparable<T>> closes the list of type parameters too
                        self.t[self.i].t = T::P(">");
                        self.t[self.i].sp.s += 1;
                        break;
                    } else if self.at(">>") {
                        open -= 2;
                    } else if self.cur().t == T::Eof {
                        break;
                    }
                    self.bump();
                    if open <= 0 {
                        break;
                    }
                }
            }
            match if self.ifaces.contains(&n) { None } else { bound(&n) } {
                Some(Some(c)) => {
                    plain = false;
                    if !cons.iter().any(|x: &(String, Span)| x.0 == c) {
                        cons.push((c.into(), sp));
                    }
                }
                Some(None) => plain = false,
                None => cons.push((n, sp)),
            }
            if self.at("&") {
                plain = false;
            } else if !self.at("+") {
                return Ok(plain);
            }
            self.bump();
        }
    }
    /// Rust's `where T: Ord` after the parameters: its constraints go into the list of type parameters.
    #[allow(clippy::type_complexity)]
    fn where_clause(&mut self, tps: &mut Option<(Vec<TParam>, Span, bool)>) {
        if !matches!(&self.cur().t, T::Id(x) if x == "where") {
            return;
        }
        let from = self.prev().e;
        let st = self.bump().sp;
        let mut bad = false;
        while matches!(self.cur().t, T::Id(_)) {
            let (n, sp) = match self.bump() {
                Tok { t: T::Id(n), sp, .. } => (n, sp),
                _ => unreachable!(),
            };
            if !self.eat(":") {
                bad = true;
                break;
            }
            let mut cons = vec![];
            if self.bounds(&mut cons).is_err() {
                bad = true;
                break;
            }
            match tps.as_mut().and_then(|t| t.0.iter_mut().find(|p| p.name == n)) {
                Some(p) => {
                    for c in cons {
                        if !p.cons.iter().any(|x| x.0 == c.0) {
                            p.cons.push(c);
                        }
                    }
                }
                None => {
                    self.errs.push(Diag::new("FDG0005", sp, format!("unknown type parameter `{n}`")));
                    bad = true;
                }
            }
            if !self.eat(",") {
                break;
            }
        }
        let d = Diag::new("FDG0003", st, "constraints go into the type parameters: fn max[T: ord](a: T, b: T) -> T");
        self.errs.push(if bad || tps.is_none() { d } else { d.fix(from, self.cur().sp.s, " ") });
        if let Some(t) = tps {
            t.2 = false;
        }
    }
    /// The fix for type parameters written as in another language.
    #[allow(clippy::type_complexity)]
    fn canonical(&mut self, tps: &Option<(Vec<TParam>, Span, bool)>) {
        if let Some((ps, sp, false)) = tps {
            let text = show_params(ps);
            self.errs.push(Diag::new("FDG0003", *sp, format!("type parameters are written in [ ]: {text}")).fix(sp.s, sp.e, text));
        }
    }
    /// A list of types up to `close`, after its opening bracket.
    fn type_list(&mut self, close: &str) -> R<(Vec<TyEx>, Span)> {
        let mut v = vec![];
        self.depth += 1;
        self.deeper()?;
        while !self.at(close) && !(close == ">" && self.at(">>")) {
            v.push(self.ty()?);
            if !self.eat(",") {
                break;
            }
        }
        self.nest -= 1;
        self.depth -= 1;
        let end = if close == ">" && self.at(">>") {
            // the first half of `>>` in Vec<Vec<int>>
            let sp = self.cur().sp;
            self.t[self.i].t = T::P(">");
            self.t[self.i].sp.s += 1;
            Span { e: sp.s + 1, ..sp }
        } else {
            self.expect(close, "after the type arguments")?
        };
        if v.is_empty() {
            return Err(Diag::new("FDG0002", end, "expected a type"));
        }
        Ok((v, end))
    }
    /// After a name: `[` ... `]` that is followed by `(` or a struct literal `{` on this line, so it holds types.
    fn at_type_args(&self) -> bool {
        if !self.at("[") || self.cur().nl {
            return false;
        }
        let mut open = 0;
        for k in self.i..self.t.len() {
            match &self.t[k].t {
                T::P("[" | "(" | "{") => open += 1,
                T::P("]" | ")" | "}") => {
                    open -= 1;
                    if open == 0 {
                        let next = self.t.get(k + 1);
                        return next.is_some_and(|n| !n.nl && (n.t == T::P("(") || n.t == T::P("{") && !self.no_struct));
                    }
                }
                T::Id(_) | T::Kw("fn") | T::P("," | "?" | "!" | ":" | "->") => {}
                _ => return false,
            }
        }
        false
    }

    /// `const` is not a keyword, so a variable may still have that name
    fn at_const(&self) -> bool {
        matches!(&self.cur().t, T::Id(s) if s == "const") && self.t.get(self.i + 1).is_some_and(|t| !t.nl && matches!(t.t, T::Id(_)))
    }

    /// `value` is no keyword: only right before `struct`
    fn at_value_struct(&self) -> bool {
        matches!(&self.cur().t, T::Id(s) if s == "value") && self.t.get(self.i + 1).is_some_and(|t| !t.nl && matches!(t.t, T::Kw("struct")))
    }

    /// `enum` is no keyword either
    fn at_enum(&self) -> bool {
        matches!(&self.cur().t, T::Id(s) if s == "enum") && self.t.get(self.i + 1).is_some_and(|t| !t.nl && matches!(t.t, T::Id(_)))
    }
    fn enumeration(&mut self) -> R<Enum> {
        let (name, sp) = self.new_name("an enum name")?;
        self.expect("{", "after the enum name")?;
        let mut variants = vec![];
        while !self.at("}") {
            let (name, sp) = self.ident("a variant name")?;
            let mut args = vec![];
            if self.at("{") || self.at("=") {
                let m = if self.at("{") { "the values of a variant have no names: write Rect(f64, f64)" } else { "a variant has no number; use a function with `match` to get one" };
                return Err(Diag::new("FDG0002", self.cur().sp, m));
            }
            if self.eat("(") {
                while !self.at(")") {
                    let s = self.cur().sp;
                    if matches!((&self.cur().t, &self.next().t), (T::Id(_), T::P(":"))) {
                        self.bump();
                        self.bump();
                        self.errs.push(Diag::new("FDG0003", s, "the values of a variant have no names, only types").fix(s.s, self.cur().sp.s, ""));
                    }
                    args.push(self.ty()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")", "after the types of a variant")?;
            }
            variants.push(Variant { name, sp, args, tys: vec![], at: Layout::default(), vat: Layout::default() });
            if !self.semicolons(",") && !self.eat(",") && !self.at("}") && !self.cur().nl {
                return Err(Diag::new("FDG0002", self.cur().sp, "separate variants with `,` or a new line"));
            }
        }
        self.bump();
        self.semicolons("");
        if variants.is_empty() {
            return Err(Diag::new("FDG0002", sp, "an enum needs at least one variant"));
        }
        let names = variants.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(" ");
        Ok(Enum { name, sp, variants, names, value: false, vat: Layout::default() })
    }

    /// A type, with `?` and `!` after it: `int?`, `str!`, `int!ParseError`; or `!` and `!E` for a result without a value.
    fn ty(&mut self) -> R<TyEx> {
        self.ty_before_clauses(false)
    }

    fn ty_before_clauses(&mut self, clauses: bool) -> R<TyEx> {
        let st = self.cur().sp;
        let paren = self.at("(");
        let mut t = if self.eat("!") {
            let e = self.error_ty(clauses)?;
            TyEx::Res(None, e, st.to(self.prev()))
        } else {
            self.base_ty(clauses)?
        };
        loop {
            if self.at("?") && !self.cur().nl {
                self.bump();
                t = TyEx::Opt(Box::new(t), st.to(self.prev()));
            } else if self.at("!") && !self.cur().nl && (paren || matches!(t, TyEx::Name(..) | TyEx::Arr(_) | TyEx::Map(..) | TyEx::Opt(..) | TyEx::Gen(..))) {
                self.bump();
                let e = self.error_ty(clauses)?;
                t = TyEx::Res(Some(Box::new(t)), e, st.to(self.prev()));
            } else {
                return Ok(t);
            }
        }
    }
    /// The error type after `!`, if a name follows on this line.
    fn error_ty(&mut self, clauses: bool) -> R<Option<Box<TyEx>>> {
        if self.cur().nl || !matches!(self.cur().t, T::Id(_)) {
            return Ok(None);
        }
        // Let where_clause diagnose a foreign bound after a fallible return.
        // An error type named where still works without the identifier and colon.
        if clauses && self.at_any_word(&["where"]) && matches!(self.next().t, T::Id(_)) && matches!(self.t[self.i + 2].t, T::P(":")) {
            return Ok(None);
        }
        // Only a function result can end in a contract. In "int!requires {"
        // the brace opens the body, so requires must name the error type.
        if clauses && self.at_any_word(&["requires", "ensures"]) {
            let name = match &self.next().t {
                T::P("{" | "?") => true,
                // In "int!requires ensures result > 0" two names cannot
                // start an expression. Keep "requires ensures(x)" a call.
                T::Id(n) if n == "requires" || n == "ensures" => match &self.t[self.i + 2].t {
                    T::Id(n) => !matches!(n.as_str(), "requires" | "ensures" | "as"),
                    T::Int(_) | T::Float(_) | T::Str(_) | T::Fmt(..) | T::Kw("true" | "false") | T::P("!" | "~") => true,
                    _ => false,
                },
                _ => false,
            };
            if !name {
                return Ok(None);
            }
        }
        Ok(Some(Box::new(self.base_ty(clauses)?)))
    }
    /// The `; N` of `[T; N]`, an array of fixed length: a field of a struct that a shader reads has one, and a
    /// table of textures.
    fn length(&mut self, in_field: bool) -> R<()> {
        let st = self.bump().sp;
        let t = self.bump();
        let n = match t.t {
            T::Int(v) => v.to_string(),
            T::Id(s) => s,
            x => return Err(Diag::new("FDG0002", t.sp, format!("the length in [T; N] is a number or a constant, found {}", show(&x)))),
        };
        if in_field {
            self.fixed = Some((n, t.sp));
        } else {
            let d = Diag::new("FDG0002", st.to(t.sp), "[T; N] is the type of a field of a shader struct only, or a table [texture2d; N] (spec/shaders.md); other arrays are written [T]");
            self.errs.push(d.fix(st.s, t.sp.e, ""));
        }
        Ok(())
    }
    fn base_ty(&mut self, clauses: bool) -> R<TyEx> {
        if self.eat("{") {
            let sp = self.cur().sp;
            let k = self.ty()?;
            let sp = sp.to(self.prev());
            self.expect(":", "between the key type and the value type of a map")?;
            let v = self.ty()?;
            self.expect("}", "after the value type of a map")?;
            return Ok(TyEx::Map(Box::new(k), sp, Box::new(v)));
        }
        let in_field = std::mem::take(&mut self.in_field);
        let in_param = std::mem::take(&mut self.in_param);
        if self.eat("[") {
            if self.at("]") {
                // Go's []int
                let close = self.bump().sp;
                let t = self.ty()?;
                let end = self.prev().e;
                let msg = "an array is written [int]";
                self.errs.push(Diag::new("FDG0003", close, msg).fix(close.s, close.e, ""));
                self.errs.push(Diag::new("FDG0003", close, msg).fix(end, end, "]"));
                return Ok(TyEx::Arr(Box::new(t)));
            }
            self.deeper()?;
            let t = self.ty()?;
            self.nest -= 1;
            if self.at(";") {
                self.length(in_field || in_param && matches!(&t, TyEx::Name(n, _) if n == "texture2d"))?;
            }
            self.expect("]", "after the element type")?;
            return Ok(TyEx::Arr(Box::new(t)));
        }
        if self.eat("fn") {
            // fn(int, str) -> bool
            self.deeper()?;
            self.expect("(", "after `fn` in a function type, as in fn(int) -> int")?;
            let mut ps = vec![];
            while !self.at(")") {
                ps.push(self.ty()?);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(")", "after the parameter types")?;
            let r = if self.eat("->") { Some(Box::new(self.ty_before_clauses(clauses)?)) } else { None };
            self.nest -= 1;
            return Ok(TyEx::Fn(ps, r));
        }
        if self.at("(") && !matches!(self.next().t, T::P(")")) {
            // (fn(int) -> int)?: the `?` belongs to the function type, not to its result
            let st = self.bump().sp;
            self.deeper()?;
            let t = self.ty()?;
            self.nest -= 1;
            if self.at(",") {
                return Err(Diag::new("FDG0002", st.to(self.cur().sp), "there are no tuples; write a struct with a field for each value"));
            }
            self.expect(")", "after the type in parentheses")?;
            return Ok(t);
        }
        let (n, s) = self.ident("a type")?;
        if matches!(n.as_str(), "Box" | "Rc" | "Arc") && self.at("<") {
            let open = s.to(self.bump().sp);
            self.deeper()?;
            let t = self.ty()?;
            self.nest -= 1;
            let close = self.expect(">", "after the type")?;
            for sp in [open, close] {
                self.errs.push(Diag::new("FDG0003", sp, format!("no `{n}` is needed: structs and enums are already references")).fix(sp.s, sp.e, ""));
            }
            return Ok(t);
        }
        if matches!(n.as_str(), "Option" | "Optional" | "Maybe" | "Result") && self.at("<") {
            self.bump();
            self.deeper()?;
            let unit = |p: &mut Self| p.at("(") && p.t[p.i + 1].t == T::P(")") && { p.bump(); p.bump(); true };
            let val = if unit(self) { None } else { Some(Box::new(self.ty()?)) };
            let mut err = None;
            if n == "Result" && self.eat(",") {
                let e = self.ty()?;
                // a text or a general error is what `T!` holds anyway
                if !matches!(&e, TyEx::Name(x, _) if matches!(x.as_str(), "String" | "str" | "string" | "Error" | "error" | "Exception")) {
                    err = Some(Box::new(e));
                }
            }
            self.nest -= 1;
            let close = self.expect(">", "after the type")?;
            let sp = s.to(close);
            let t = match val {
                Some(v) if n != "Result" => TyEx::Opt(v, sp),
                v => TyEx::Res(v, err, sp),
            };
            let text = show_ty(&t);
            let what = if n == "Result" { "a result is written `T!`, or `T!E` with an error enum E" } else { "an optional value is written `T?`" };
            self.errs.push(Diag::new("FDG0003", sp, format!("{what}: {text}")).fix(sp.s, sp.e, text));
            return Ok(t);
        }
        if let T::Id(m) = &self.cur().t {
            // C's types of several words; the checker knows those of one word
            let cpp = ["unsigned", "signed", "long", "short", "int", "char", "double"];
            if !self.cur().nl && cpp.contains(&n.as_str()) && cpp.contains(&m.as_str()) {
                let mut all = vec![n];
                let mut sp = s;
                while let (T::Id(m), false) = (&self.cur().t, self.cur().nl) {
                    all.push(m.clone());
                    sp = sp.to(self.bump().sp);
                }
                let has = |x: &str| all.iter().any(|y| y == x);
                let right = match (has("unsigned"), has("char"), has("short"), has("long"), has("double")) {
                    (.., true) => "f64",
                    (true, true, ..) => "u8",
                    (false, true, ..) => "i8",
                    (true, _, true, ..) => "u16",
                    (_, _, true, ..) => "i16",
                    (true, _, _, true, _) => "u64",
                    (true, ..) => "u32",
                    (.., true, _) => "long",
                    _ => "int",
                };
                let more = if matches!(right, "u8" | "i8" | "u16" | "i16") { "; a variable is int" } else if right == "u32" { "; a variable is long" } else { "" };
                let d = Diag::new("FDG0002", sp, format!("`{}` is {right} in Fledge{more}", all.join(" ")));
                self.errs.push(if more == "" { Diag { code: "FDG0003", ..d }.fix(sp.s, sp.e, right) } else { d });
                return Ok(TyEx::Name(if more == "" { right } else { "?" }.into(), sp));
            }
        }
        if self.at(".") && matches!(self.next().t, T::Id(_)) {
            // a name of a file without `use`, so the checker will not know it
            self.bump();
            let (x, end) = self.ident("a type")?;
            return Ok(TyEx::Name(format!("{n}.{x}"), s.to(end)));
        }
        if self.at("[") && !self.cur().nl {
            if self.t.get(self.i + 1).is_some_and(|t| t.t == T::P("]")) {
                // Java's int[]
                self.bump();
                let end = self.bump().sp;
                let sp = s.to(end);
                self.errs.push(Diag::new("FDG0003", sp, format!("an array is written [{n}]")).fix(sp.s, sp.e, format!("[{n}]")));
                return Ok(TyEx::Arr(Box::new(TyEx::Name(n, s))));
            }
            self.bump();
            let (mut args, end) = self.type_list("]")?;
            let mut sp = s.to(end);
            if n == "map" && args.len() == 1 && !self.cur().nl && matches!(self.cur().t, T::Id(_) | T::P("[")) {
                // Go's map[string]int
                let v = self.ty()?;
                sp = s.to(self.prev());
                let t = TyEx::Map(Box::new(args.pop().unwrap()), sp, Box::new(v));
                let text = show_ty(&t);
                self.errs.push(Diag::new("FDG0003", sp, format!("this type is written {text}")).fix(sp.s, sp.e, text));
                return Ok(t);
            }
            // Python's list[int], dict[str, int], Optional[int]
            let t = match (n.as_str(), args.len()) {
                (_, k) if self.coll.is_some() && matches!(n.as_str(), "set" | "deque" | "frozenset") && coll_type(&n, k).is_some() => {
                    TyEx::Gen(format!("{}.{}", self.coll.as_ref().unwrap(), coll_type(&n, k).unwrap()), sp, args)
                }
                ("list" | "set" | "tuple", 1) => TyEx::Arr(Box::new(args.pop().unwrap())),
                ("dict", 2) => {
                    let v = args.pop().unwrap();
                    TyEx::Map(Box::new(args.pop().unwrap()), sp, Box::new(v))
                }
                ("Optional", 1) => TyEx::Opt(Box::new(args.pop().unwrap()), sp),
                _ => return Ok(TyEx::Gen(n, sp, args)),
            };
            let text = show_ty(&t);
            self.errs.push(Diag::new("FDG0003", sp, format!("this type is written {text}")).fix(sp.s, sp.e, text));
            return Ok(t);
        }
        if self.at("<") && !self.cur().nl {
            // Vec<int>, HashMap<str, int>, Pair<int, str>
            self.bump();
            let (mut args, end) = self.type_list(">")?;
            let sp = s.to(end);
            let t = match (n.as_str(), args.len()) {
                (_, k) if self.coll.is_some() && coll_type(&n, k).is_some() => TyEx::Gen(format!("{}.{}", self.coll.as_ref().unwrap(), coll_type(&n, k).unwrap()), sp, args),
                ("Vec" | "List" | "Array" | "ArrayList" | "LinkedList" | "VecDeque" | "Seq" | "Sequence" | "Slice" | "IList" | "Iterable" | "Collection" | "Set" | "HashSet" | "ReadonlyArray", 1) => TyEx::Arr(Box::new(args.pop().unwrap())),
                ("HashMap" | "Map" | "Dict" | "Dictionary" | "BTreeMap" | "TreeMap" | "Record" | "IDictionary" | "OrderedDict", 2) => {
                    let v = args.pop().unwrap();
                    let k = args.pop().unwrap();
                    TyEx::Map(Box::new(k), sp, Box::new(v))
                }
                _ => TyEx::Gen(n.clone(), sp, args),
            };
            let text = show_ty(&t);
            let what = match &t {
                TyEx::Gen(..) if self.coll.is_some() => "this type of the standard module collections is written",
                TyEx::Arr(_) if coll_type(&n, 1).is_some() || coll_type(&n, 2).is_some() => "an array is written [T], or `use collections` for its sets, deques, heaps and sorted maps",
                TyEx::Arr(_) => "an array is written [T]",
                TyEx::Map(..) => "a map is written {K: V}",
                _ => "type arguments are written in [ ]",
            };
            self.errs.push(Diag::new("FDG0003", sp, format!("{what}: {text}")).fix(sp.s, sp.e, text));
            return Ok(t);
        }
        Ok(TyEx::Name(n, s))
    }

    fn deeper(&mut self) -> R<()> {
        self.nest += 1;
        if self.nest > 200 {
            return Err(Diag::new("FDG0002", self.cur().sp, "code is nested too deeply"));
        }
        Ok(())
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        self.deeper()?;
        let open = self.expect("{", "to open a block")?;
        let mut v = vec![];
        while !self.at("}") {
            if self.cur().t == T::Eof {
                return Err(Diag::new("FDG0002", open, "this `{` is never closed"));
            }
            v.push(self.stmt(false)?);
            if !self.semicolons("\n") && !self.at("}") && !self.cur().nl {
                return Err(self.junk());
            }
        }
        self.bump();
        self.nest -= 1;
        Ok(v)
    }

    /// Skip `;`. Between two statements on one line it separates them (spec/short.md), when `instead` is a line
    /// break; elsewhere it is reported, and `instead` replaces one that separates things on a line.
    /// The body of a function: a block, or `= value` for a function that is only that value (spec/functions.md).
    fn fn_body(&mut self, ret: bool) -> R<Vec<Stmt>> {
        if !self.at("=") || self.cur().nl {
            return self.block();
        }
        let st = self.bump().sp;
        let e = self.value()?;
        let sp = st.to(self.prev());
        if !self.semicolons("\n") && self.cur().t != T::Eof && !self.cur().nl && !self.at("}") {
            return Err(self.junk());
        }
        Ok(vec![Stmt { k: if ret { SK::Return(Some(e)) } else { SK::Expr(e) }, sp }])
    }

    fn semicolons(&mut self, instead: &str) -> bool {
        let found = self.at(";");
        while self.at(";") {
            let sp = self.bump().sp;
            let last = self.cur().nl || self.at("}") || self.at(";") || self.cur().t == T::Eof;
            if instead == "\n" && !last {
                continue;
            }
            let text = if last { "" } else { instead };
            let msg = if instead == "," && !last { "`;` only separates statements; a `,` separates these" } else { "a `;` only separates two statements on one line; a line break or `}` ends a statement without it" };
            self.errs.push(Diag::new("FDG0003", sp, msg).fix(sp.s, sp.e, text));
        }
        found
    }

    fn junk(&self) -> Diag {
        let c = self.cur();
        let d = Diag::new("FDG0002", c.sp, format!("unexpected {} after the statement; start a new line", show(&c.t)));
        match &c.t {
            T::Id(s) if s == "and" => d.fix(c.sp.s, c.sp.e, "&&"),
            T::Id(s) if s == "or" => d.fix(c.sp.s, c.sp.e, "||"),
            _ => d,
        }
    }

    fn header(&mut self) -> R<Expr> {
        let old = std::mem::replace(&mut self.no_struct, true);
        let e = self.expr();
        self.no_struct = old;
        e
    }

    fn stmt(&mut self, arm: bool) -> R<Stmt> {
        let st = self.cur().sp;
        if self.at_const() {
            self.errs.push(Diag::new("FDG0003", st, "`const` works only at the top level; write `let` here").fix(st.s, st.e, "let"));
            self.t[self.i].t = T::Kw("let");
        }
        if self.at_switch() {
            self.errs.push(Diag::new("FDG0003", st, "write `match`").fix(st.s, st.e, "match"));
            self.t[self.i].t = T::Kw("match");
        }
        // spec/concurrency.md; `parallel` and `lock` are no keywords elsewhere
        let next = self.next();
        if self.at_any_word(&["parallel"]) && !next.nl && matches!(next.t, T::Kw("for") | T::P("{")) {
            let k = self.parallel()?;
            return Ok(Stmt { k, sp: st.to(self.prev()) });
        }
        if self.at_any_word(&["lock"]) && !next.nl && matches!(next.t, T::Id(_)) {
            self.bump();
            let m = self.header()?;
            if !self.at_any_word(&["as"]) {
                return Err(Diag::new("FDG0002", self.cur().sp, format!("expected `as` and a name: lock m as s {{ ... }}, found {}", show(&self.cur().t))));
            }
            self.bump();
            let (name, nsp) = self.ident("a name for the value in the mutex")?;
            let body = self.block()?;
            let k = SK::Conc(Box::new(Conc::Lock { m, name, nsp, body, id: 0 }));
            return Ok(Stmt { k, sp: st.to(self.prev()) });
        }
        let head = match &self.cur().t {
            T::Kw(k) => T::Kw(k),
            T::P(p) => T::P(p),
            _ => T::Eof, // any expression
        };
        let k = match head {
            T::Kw(kw @ ("let" | "var")) => {
                self.bump();
                let mut mutable = kw == "var";
                if let T::Id(m) = &self.cur().t {
                    if m == "mut" && matches!(self.next().t, T::Id(_)) {
                        mutable = true;
                        let m = self.bump().sp;
                        self.errs.push(Diag::new("FDG0003", m, "write `var` for a variable that changes").fix(st.s, m.e, "var"));
                    }
                }
                let (n, s) = self.ident("a variable name")?;
                let t = if self.eat(":") { Some(self.ty()?) } else { None };
                self.expect("=", "and a starting value")?;
                SK::Let(n, s, st, mutable, t, self.value()?, 0)
            }
            T::Kw("if") if matches!(self.next().t, T::Kw("let")) => self.if_let()?,
            T::Kw("if") => {
                self.bump();
                let c = self.header()?;
                let a = self.block()?;
                let b = if self.eat("else") {
                    if self.at("if") {
                        self.deeper()?;
                        let s = self.stmt(false)?;
                        self.nest -= 1;
                        vec![s]
                    } else {
                        self.block()?
                    }
                } else {
                    vec![]
                };
                SK::If(c, a, b)
            }
            T::Kw("while") => {
                self.bump();
                let c = self.header()?;
                SK::While(c, self.block()?)
            }
            T::Kw("for") => {
                let kw = self.bump().sp;
                // `for n { }`: n times, as `for _ in 0..n { }` (spec/short.md)
                let named = matches!(self.cur().t, T::Id(_)) && matches!(self.next().t, T::Kw("in") | T::P(","));
                if !named && !self.at("(") && !self.at("{") {
                    let n = self.header()?;
                    if !self.at("{") {
                        return Err(Diag::new("FDG0002", self.cur().sp, format!("`for` needs a range, an array or a count: for i in 0..10 {{ ... }}, for x in items {{ ... }} or for 10 {{ ... }}, found {}", show(&self.cur().t))));
                    }
                    let zero = ex(EK::Int(0), Span { e: n.sp.s, ..n.sp });
                    return Ok(Stmt { k: SK::For("_".into(), Span { s: kw.e, ..kw }, zero, n, self.block()?, 0), sp: st.to(self.prev()) });
                }
                let (n, s) = self.ident("a loop variable")?;
                self.expect("in", "after the loop variable")?;
                let a = self.header()?;
                if !self.at("..") {
                    if !self.at("{") {
                        return Err(Diag::new("FDG0002", self.cur().sp, format!("`for` needs a range or an array: for i in 0..10 {{ ... }} or for x in items {{ ... }}, found {}", show(&self.cur().t))));
                    }
                    let body = self.block()?;
                    return Ok(Stmt { k: SK::Each(n, s, a, body, 0), sp: st.to(self.prev()) });
                }
                self.bump();
                let b = self.header()?;
                SK::For(n, s, a, b, self.block()?, 0)
            }
            T::Kw("return") => {
                self.bump();
                if self.at("}") || self.cur().nl || self.at(";") || arm && self.at(",") {
                    SK::Return(None)
                } else {
                    SK::Return(Some(self.value()?))
                }
            }
            T::Kw("match") => SK::Match(self.matching(false)?),
            T::Kw("break") => {
                self.bump();
                SK::Break
            }
            T::Kw("continue") => {
                self.bump();
                SK::Continue
            }
            T::Kw("assert") => {
                self.bump();
                let not = self.cur().sp;
                if self.at("!") && not.s == st.e && self.next().sp.s == not.e && matches!(self.next().t, T::P("(")) {
                    // without this, Rust's `assert!(x)` would mean `assert !(x)`
                    self.errs.push(Diag::new("FDG0003", not, "Fledge has no macros; write `assert x`, or `assert !x` with a space for the opposite").fix(not.s, not.e, ""));
                    self.bump();
                }
                let e = self.expr()?;
                self.message("`assert` has no message; a false comparison shows both values");
                SK::Assert(e)
            }
            _ if self.mode().is_some() && self.next().t == T::P("{") && !self.next().nl => {
                let checked = self.mode().unwrap();
                self.bump();
                let body = self.block()?;
                self.modes.push(Mode { sp: st.to(self.prev()), checked, idle: false });
                SK::If(ex(EK::Bool(true), st), body, vec![])
            }
            T::P("{") => return Err(Diag::new("FDG0002", st, "a block or map cannot stand alone here")),
            // a word only before a name on the same line (spec/delete.md)
            _ if self.at_any_word(&["delete"]) && !self.next().nl && matches!(self.next().t, T::Id(_)) => {
                let kw = self.bump().sp;
                let e = self.expr()?;
                let sp = kw.to(e.sp);
                SK::Expr(ex(EK::Call("delete".into(), kw, vec![e], Callee::Builtin(B::Delete)), sp))
            }
            _ if self.at_any_word(&["try"]) && self.next().t == T::P("{") => {
                return Err(Diag::new("FDG0003", st, "Fledge has no exceptions: a function that can fail returns `T!`; `f()?` passes its error on, `if let x = f() { ... } else e { ... }` handles it"));
            }
            _ if self.at_any_word(&["throw", "raise"]) && !self.next().nl && matches!(self.next().t, T::Id(_) | T::Str(_) | T::Int(_)) => {
                let kw = self.bump().sp;
                if matches!(&self.cur().t, T::Id(x) if x == "new") {
                    self.bump();
                }
                let start = self.cur().sp;
                let mut e = self.expr()?;
                let msg = "Fledge has no exceptions; `fail(...)` returns an error from a function that returns `T!`";
                match &mut e.k {
                    // `Error("text")`, `ValueError("text")`: the text is the error
                    EK::Call(n, _, a, Callee::Unresolved) if a.len() == 1 && (n.ends_with("Error") || n.ends_with("Exception")) && !n.contains('.') => {
                        let x = a.pop().unwrap();
                        self.errs.push(Diag::new("FDG0003", kw, msg).fix(kw.s, x.sp.s, "fail("));
                        e = x;
                    }
                    _ => {
                        self.errs.push(Diag::new("FDG0003", kw, msg).fix(kw.s, start.s, "fail("));
                        self.errs.push(Diag::new("FDG0003", e.sp, msg).fix(e.sp.e, e.sp.e, ")"));
                    }
                }
                let sp = kw.to(e.sp);
                SK::Expr(ex(EK::Call("fail".into(), kw, vec![e], Callee::Unresolved), sp))
            }
            _ if self.incr_ahead().is_some() => {
                // `x++` and `x--` are `x += 1` and `x -= 1`: the expression ends before the two signs
                let (k, minus) = self.incr_ahead().unwrap();
                let saved = std::mem::replace(&mut self.t[k].t, T::P("}"));
                let e = self.expr();
                self.t[k].t = saved;
                let e = e?;
                if self.i != k {
                    return Err(Diag::new("FDG0002", self.cur().sp, "`x++` and `x--` are statements of their own; write `x++` in its own line, or `x + 1`"));
                }
                let at = self.bump().sp.to(self.bump().sp);
                SK::Assign(e, Some(if minus { Op::Sub } else { Op::Add }), ex(EK::Int(1), at))
            }
            _ => {
                let e = self.expr()?;
                let op = match self.cur().t {
                    T::P("=") => Some(None),
                    T::P("+=") => Some(Some(Op::Add)),
                    T::P("&=") => Some(Some(Op::BitAnd)),
                    T::P("|=") => Some(Some(Op::BitOr)),
                    T::P("^=") => Some(Some(Op::BitXor)),
                    T::P("<<=") => Some(Some(Op::Shl)),
                    T::P(">>=") => Some(Some(Op::Shr)),
                    T::P("-=") => Some(Some(Op::Sub)),
                    T::P("*=") => Some(Some(Op::Mul)),
                    T::P("/=") => Some(Some(Op::Div)),
                    T::P("%=") => Some(Some(Op::Rem)),
                    _ => None,
                };
                match op {
                    Some(op) => {
                        self.bump();
                        SK::Assign(e, op, self.value()?)
                    }
                    None => SK::Expr(e),
                }
            }
        };
        Ok(Stmt { k, sp: st.to(self.prev()) })
    }

    /// `if let x = value { ... } else e { ... }` becomes a match with the arms `?ok(x)` and `?else(e)`, which the
    /// checker names after the type of the value.
    fn if_let(&mut self) -> R<SK> {
        self.bump();
        self.bump();
        let st = self.cur().sp;
        let (mut n, mut nsp) = self.ident("a name after `if let`")?;
        if self.at("(") && matches!(n.as_str(), "Some" | "Ok") {
            // Rust's `if let Some(x) = ...`
            self.bump();
            let x = self.ident("a name")?;
            let end = self.expect(")", "after the name")?;
            self.errs.push(Diag::new("FDG0003", st.to(end), format!("write only the name: if let {} = value", x.0)).fix(st.s, end.e, x.0.clone()));
            (n, nsp) = x;
        }
        self.expect("=", "after the name: if let x = value { ... }")?;
        let on = self.header()?;
        let body = self.block()?;
        let mut other = (None, self.prev(), vec![]);
        if self.eat("else") {
            other.1 = self.prev();
            if self.at("if") {
                self.deeper()?;
                other.2 = vec![self.stmt(false)?];
                self.nest -= 1;
            } else {
                if matches!(self.cur().t, T::Id(_)) {
                    let e = self.ident("a name for the error")?;
                    other.1 = e.1;
                    other.0 = Some(vec![e]);
                }
                other.2 = self.block()?;
            }
        }
        let arm = |name: &str, names, sp: Span, body| Arm {
            pats: vec![Pat { k: PK::Name(None, name.into(), sp, names), sp }],
            body,
            value: None,
            sp,
            keys: vec![],
            rest: false,
            binds: vec![],
        };
        let ok = arm("?ok", Some(vec![(n, nsp)]), nsp, body);
        Ok(SK::Match(Match { on, arms: vec![ok, arm("?else", other.0, other.1, other.2)] }))
    }

    /// `parallel for ... { }` or `parallel { lines }`
    fn parallel(&mut self) -> R<SK> {
        self.bump();
        if self.eat("for") {
            let (name, nsp) = self.ident("a loop variable")?;
            self.expect("in", "after the loop variable")?;
            let a = self.header()?;
            let (a, b, each) = if self.eat("..") {
                let b = self.header()?;
                (a, b, false)
            } else {
                (ex(EK::Int(0), a.sp), a, true)
            };
            let body = self.block()?;
            return Ok(SK::Conc(Box::new(Conc::For { name, nsp, a, b, each, body, id: 0, end: 0, sums: vec![], keeps: Default::default(), own: Default::default() })));
        }
        let open = self.cur().sp;
        let mut lines = vec![];
        let all = self.block()?;
        let empty = all.is_empty();
        for s in all {
            let (name, ty, e) = match s.k {
                SK::Let(n, nsp, kw, mutable, t, e, _) => {
                    if mutable {
                        self.errs.push(Diag::new("FDG0012", kw, "a line of `parallel { }` is a `let` or a call; its name cannot change").fix(kw.s, kw.e, "let"));
                    }
                    (Some((n, nsp)), t, e)
                }
                SK::Expr(e) if matches!(e.k, EK::Call(..)) => (None, None, e),
                SK::Assign(Expr { k: EK::Var(n, _), .. }, ..) => {
                    let m = format!("`{n}` is from outside of `parallel {{ }}`, whose lines run at the same time and may not change it; make a new name: let {n}2 = ...");
                    self.errs.push(Diag::new("FDG0011", s.sp, m));
                    continue;
                }
                _ => {
                    self.errs.push(Diag::new("FDG0012", s.sp, "a line of `parallel { }` is a `let` or a call: let a = f(x)"));
                    continue;
                }
            };
            lines.push(Line { name, ty, e, sp: s.sp, id: 0, start: 0, end: 0 });
        }
        if empty {
            self.errs.push(Diag::new("FDG0012", open, "`parallel { }` needs lines: let a = f(x)"));
        }
        Ok(SK::Conc(Box::new(Conc::Block { lines, keeps: Default::default() })))
    }

    /// One of these names, which are no keywords.
    fn at_any_word(&self, w: &[&str]) -> bool {
        matches!(&self.cur().t, T::Id(s) if w.contains(&s.as_str()))
    }

    /// C's `switch x {` or `switch (x) {`; `switch` is an ordinary name otherwise
    fn at_switch(&self) -> bool {
        if !matches!(&self.cur().t, T::Id(s) if s == "switch" || s == "when") {
            return false;
        }
        let (mut k, mut open) = (self.i + 1, 0);
        while let Some(t) = self.t.get(k).filter(|t| !t.nl) {
            match t.t {
                T::P("(" | "[") => open += 1,
                T::P(")" | "]") => open -= 1,
                T::P("{") if open == 0 => return k > self.i + 1,
                T::P(p) if open == 0 && k == self.i + 1 || p == "=" => return false,
                _ => {}
            }
            k += 1;
        }
        false
    }

    /// The value of a `let`, an assignment or a `return`: an expression or a match.
    fn value(&mut self) -> R<Expr> {
        if self.at_switch() {
            let s = self.cur().sp;
            self.errs.push(Diag::new("FDG0003", s, "write `match`").fix(s.s, s.e, "match"));
            self.t[self.i].t = T::Kw("match");
        }
        if !self.at("match") {
            return self.expr();
        }
        let st = self.cur().sp;
        let m = self.matching(true)?;
        let e = ex(EK::Match(Box::new(m)), st.to(self.prev()));
        tall(&e)?;
        Ok(e)
    }

    /// A match, from its keyword to its `}`. With `value`, arms hold expressions.
    fn matching(&mut self, value: bool) -> R<Match> {
        self.deeper()?;
        self.bump();
        let on = self.header()?;
        let open = self.expect("{", "after the value to match")?;
        let mut arms = vec![];
        while !self.at("}") {
            let st = self.cur().sp;
            if self.cur().t == T::Eof {
                return Err(Diag::new("FDG0002", open, "this `{` is never closed"));
            }
            if matches!(&self.cur().t, T::Id(s) if s == "case") && !matches!(self.next().t, T::P(p) if p != "-") {
                self.bump();
                self.errs.push(Diag::new("FDG0003", st, "an arm is written `pattern => ...`, without `case`").fix(st.s, self.cur().sp.s, ""));
            }
            let mut pats = vec![self.pattern()?];
            loop {
                let c = self.cur().sp;
                if self.at(",") && !self.next().nl {
                    self.errs.push(Diag::new("FDG0003", c, "separate alternatives with `|`").fix(c.s, c.e, " |"));
                } else if !self.at("|") {
                    break;
                }
                self.bump();
                pats.push(self.pattern()?);
            }
            let a = self.cur().sp;
            if self.at("->") || self.at(":") {
                self.bump();
                let text = if a.s > 0 && self.prev().s == a.s && self.t[self.i - 2].sp.e == a.s { " =>" } else { "=>" };
                self.errs.push(Diag::new("FDG0003", a, "an arm is written `pattern => ...`").fix(a.s, a.e, text));
            } else if self.at("..") {
                return Err(Diag::new("FDG0002", a, "a pattern cannot be a range; use `if`"));
            } else if self.at("if") {
                return Err(Diag::new("FDG0002", a, "a pattern has no condition; put an `if` inside the arm"));
            } else {
                self.expect("=>", "after the pattern")?;
            }
            let mut arm = Arm { pats, body: vec![], value: None, sp: st, keys: vec![], rest: false, binds: vec![] };
            if self.at("{") && !(value && self.at_map()) {
                arm.body = self.block()?;
            } else if value && !matches!(self.cur().t, T::Kw("return" | "break" | "continue")) {
                arm.value = Some(self.expr()?);
            } else {
                arm.body.push(self.stmt(true)?);
            }
            // A map or struct expression ending in } is still a value arm.
            let block = arm.value.is_none() && self.t[self.i - 1].t == T::P("}");
            let more = self.semicolons(",") | self.eat(",");
            arm.sp = st.to(self.prev());
            arms.push(arm);
            if !more && !block && !self.at("}") && !self.cur().nl {
                return Err(Diag::new("FDG0002", self.cur().sp, format!("unexpected {} after an arm; separate arms with `,` or a new line", show(&self.cur().t))));
            }
        }
        self.bump();
        self.nest -= 1;
        Ok(Match { on, arms })
    }

    fn pattern(&mut self) -> R<Pat> {
        let t = self.bump();
        let sp = t.sp;
        let lit = |k, sp| Ok(Pat { k: PK::Lit(ex(k, sp)), sp });
        let (mut n, mut nsp) = match t.t {
            T::Int(v) => return lit(int(v, false, sp)?, sp),
            T::Str(s) => return lit(EK::Str(s), sp),
            T::Kw(b @ ("true" | "false")) => return lit(EK::Bool(b == "true"), sp),
            T::P("-") => {
                let v = match self.cur().t {
                    T::Int(v) => int(v, true, self.cur().sp)?,
                    _ => return Err(Diag::new("FDG0002", self.cur().sp, format!("expected an integer after `-` in a pattern, found {}", show(&self.cur().t)))),
                };
                let end = self.bump().sp;
                return lit(v, sp.to(end));
            }
            T::Kw("else") => {
                self.errs.push(Diag::new("FDG0003", sp, "the pattern for everything else is `_`").fix(sp.s, sp.e, "_"));
                return Ok(Pat { k: PK::Rest, sp });
            }
            T::Id(n) if n == "_" => return Ok(Pat { k: PK::Rest, sp }),
            T::Id(n) => (n, sp),
            T::Float(_) => return Err(Diag::new("FDG0002", sp, "a pattern cannot be an f64; use `if`")),
            t => return Err(Diag::new("FDG0002", sp, format!("expected a pattern (a variant, a literal, a constant or `_`), found {}", show(&t)))),
        };
        let mut of = None;
        if self.at(".") || self.at("::") {
            self.path(&n);
            let (v, vsp) = self.ident("a variant name")?;
            of = Some((std::mem::replace(&mut n, v), nsp));
            nsp = vsp;
        }
        let mut names = None;
        if self.at("(") && !self.cur().nl {
            self.bump();
            let mut v = vec![];
            while !self.at(")") {
                let s = self.cur().sp;
                if self.eat("..") {
                    v.push(("..".to_string(), s));
                } else {
                    let Ok(x) = self.ident("a name") else {
                        return Err(Diag::new("FDG0002", s, "a value in a pattern gets a name or `_`; compare it inside the arm"));
                    };
                    v.push(x);
                }
                if self.at("(") || self.at(".") || self.at("::") {
                    return Err(Diag::new("FDG0002", s, "patterns cannot be nested; give the value a name and match it inside the arm"));
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(")", "after the names of a pattern")?;
            names = Some(v);
        }
        Ok(Pat { k: PK::Name(of, n, nsp, names), sp: sp.to(self.prev()) })
    }

    /// Skip the `.` after an enum name. `::` is reported when all enums are known.
    fn path(&mut self, n: &str) {
        let t = self.bump();
        if t.t == T::P("::") {
            self.paths.push((n.into(), t.sp));
        }
    }

    /// Is the `{` here a map literal, not a block? Looks for `key:` at its start.
    fn at_map(&self) -> bool {
        let first = &self.next().t;
        if matches!(first, T::Kw(k) if !matches!(*k, "true" | "false")) {
            return false;
        }
        let mut open = 0;
        for (k, t) in self.t[self.i + 1..].iter().enumerate() {
            if k > 0 && t.nl && open == 0 {
                return false;
            }
            match t.t {
                T::P("(" | "[" | "{") => open += 1,
                T::P(":") if open == 0 => return true,
                T::P("}") if open == 0 => return *first == T::P("}"),
                T::P(")" | "]" | "}") => open -= 1,
                T::P("=" | ",") | T::Eof if open == 0 => return false,
                _ => {}
            }
        }
        false
    }

    fn expr(&mut self) -> R<Expr> {
        // brackets and blocks start again at 0: only the two sides of `c ? a : b` set colons_next
        let next = std::mem::take(&mut self.colons_next);
        let outer = std::mem::replace(&mut self.colons, next);
        let r = self.expr_in();
        self.colons = outer;
        r
    }
    fn expr_in(&mut self) -> R<Expr> {
        self.deeper()?;
        let mut e = self.bin(1)?;
        if self.at("?") && self.cur().nl && self.depth == 0 {
            return Err(Diag::new("FDG0002", self.cur().sp, "write `c ? a : b` on one line, or wrap it in ( )"));
        }
        if self.at("?") && self.at_ternary() {
            // `c ? a : b`: a match on the bool c, so every backend already has it
            let q = self.bump().sp;
            self.colons_next = self.colons + 1;
            let a = self.expr()?;
            let colon = self.expect(":", "between the two values of `c ? a : b`")?;
            self.colons_next = self.colons;
            let b = self.expr()?;
            let sp = e.sp.to(b.sp);
            let arm = |pk: PK, v: Expr, sp: Span| Arm { pats: vec![Pat { k: pk, sp }], body: vec![], value: Some(v), sp, keys: vec![], rest: false, binds: vec![] };
            let yes = arm(PK::Lit(ex(EK::Bool(true), q)), a, q);
            let no = arm(PK::Rest, b, colon);
            e = ex(EK::Match(Box::new(Match { on: e, arms: vec![yes, no] })), sp);
            tall(&e)?;
        }
        self.nest -= 1;
        Ok(e)
    }
    /// Is the `?` here the one of `c ? a : b`, and not `f(x)?`? A value follows on the same line, and then a `:`
    /// before the expression ends, one more than the other `c ? a : b` around it and in it need.
    fn at_ternary(&self) -> bool {
        let starts = |t: &Tok| !t.nl && matches!(t.t, T::Id(_) | T::Int(_) | T::Float(_) | T::Str(_) | T::Fmt(..) | T::Kw("true" | "false") | T::P("(" | "[" | "{" | "!" | "-" | "~"));
        if !starts(self.next()) {
            return false;
        }
        // where each $"..." that is open here starts; a part of one from before the `?` ends the expression
        let (from, mut texts) = (self.cur().sp.s, vec![]);
        // `f(x)?[0]`, `f(x)?-1` and `f(x)?(1)`: without blanks, what follows the `?` may be a value of a choice or not.
        // Beside a `?` that can only be one of a choice it is not; two such as in `f(x)?[0]==1?(2):3` both count.
        // So is a `-` with a blank after it, which is no sign: `f(x)? - 1`.
        let glued = |k: usize| self.t.get(k + 1).is_some_and(|t| self.t[k].sp.e == t.sp.s);
        let either = |k: usize| {
            glued(k - 1)
                && match self.t.get(k + 1).map(|t| &t.t) {
                    Some(T::P("(" | "[")) => glued(k),
                    Some(T::P("-")) => glued(k) || !glued(k + 1),
                    _ => false,
                }
        };
        let sure = !either(self.i);
        let (mut depth, mut open) = (0i32, self.colons);
        for (k, t) in self.t.iter().enumerate().skip(self.i + 1) {
            if depth == 0 && t.nl && self.depth == 0 {
                return false;
            }
            match t.t {
                T::P("(" | "[" | "{") => depth += 1,
                T::P(")" | "]" | "}") if depth == 0 => return false,
                T::P(")" | "]" | "}") => depth -= 1,
                // what is in a text has its own conditions, and a `?` with no value after it is the one of `f(x)?`
                T::P(_) if !texts.is_empty() => {}
                T::P("?") if depth == 0 && self.t.get(k + 1).is_some_and(starts) && !(sure && either(k)) => open += 1,
                T::P(":") if depth == 0 && open == 0 => return true,
                T::P(":") if depth == 0 => open -= 1,
                T::P("," | "=" | "=>") if depth == 0 => return false,
                T::Fmt(_, _, at) if at < from => return false,
                T::Fmt(_, _, at) if texts.last() != Some(&at) => texts.push(at),
                T::FmtEnd(_) if texts.pop().is_none() => return false,
                T::Eof => return false,
                _ => {}
            }
        }
        false
    }

    fn bin(&mut self, min: u8) -> R<Expr> {
        let mut l = self.unary()?;
        loop {
            let T::P(p) = self.cur().t else { break };
            // `a ?? b` binds tighter than comparisons and looser than the rest, and groups to the right
            let (prec, op) = match binop(p) {
                _ if p == "??" => (4, None),
                Some((prec, op)) => (if prec >= 4 { prec + 1 } else { prec }, Some(op)),
                None => break,
            };
            if prec < min {
                break;
            }
            if self.cur().nl && self.depth == 0 {
                if matches!(p, "-" ) {
                    break;
                }
                return Err(Diag::new("FDG0002", self.cur().sp, format!("put `{p}` at the end of the previous line, or wrap the expression in ( )")));
            }
            let osp = self.bump().sp;
            let Some(op) = op else {
                // a loop, as a call for each one could overflow the stack before `tall` sees them
                let mut list = vec![(osp, self.bin(prec + 1)?)];
                while self.at("??") && !(self.cur().nl && self.depth == 0) {
                    let osp = self.bump().sp;
                    list.push((osp, self.bin(prec + 1)?));
                }
                let (mut at, mut r) = list.pop().expect("one at least");
                for (osp, x) in list.into_iter().rev() {
                    let sp = x.sp.to(r.sp);
                    r = ex(EK::Call("??".into(), at, vec![x, r], Callee::Unresolved), sp);
                    tall(&r)?;
                    at = osp;
                }
                let sp = l.sp.to(r.sp);
                l = ex(EK::Call("??".into(), at, vec![l, r], Callee::Unresolved), sp);
                tall(&l)?;
                continue;
            };
            let r = self.bin(prec + 1)?;
            if op.is_cmp() {
                if let EK::Bin(o2, ..) = &l.k {
                    if o2.is_cmp() && !l.paren {
                        return Err(Diag::new("FDG0002", osp, "comparisons cannot be chained; write a < b && b < c"));
                    }
                }
            }
            let sp = l.sp.to(r.sp);
            l = ex(EK::Bin(op, Box::new(l), Box::new(r)), sp);
            tall(&l)?;
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        let st = self.cur().sp;
        if self.at("-") || self.at("!") || self.at("~") {
            let (neg, inv) = (self.at("-"), self.at("~"));
            self.bump();
            if let (true, T::Int(v)) = (neg, &self.cur().t) {
                if v >> 127 != 0 {
                    let v = int(*v, true, self.cur().sp)?;
                    let end = self.bump().sp;
                    return Ok(ex(v, st.to(end)));
                }
            }
            self.deeper()?;
            let e = self.unary()?;
            self.nest -= 1;
            let sp = st.to(e.sp);
            return Ok(match (neg, &e.k) {
                (true, EK::Int(v)) if *v >= 0 => ex(EK::Int(v.wrapping_neg()), sp),
                (true, EK::Float(v)) => ex(EK::Float(-v), sp),
                (true, _) => ex(EK::Neg(Box::new(e)), sp),
                _ if inv => ex(EK::Inv(Box::new(e)), sp),
                _ => ex(EK::Not(Box::new(e)), sp),
            });
        }
        // `spawn f(x)`: spec/concurrency.md; `spawn` is no keyword elsewhere
        let next = self.next();
        if matches!(&self.cur().t, T::Id(s) if s == "spawn") && !next.nl && matches!(next.t, T::Id(_) | T::P("(")) {
            let kw = self.bump().sp;
            self.deeper()?;
            let call = self.unary()?;
            self.nest -= 1;
            let sp = kw.to(call.sp);
            return Ok(ex(EK::Call("spawn ".into(), kw, vec![call], Callee::Unresolved), sp));
        }
        let mut e = self.primary()?;
        loop {
            if let (T::P("::"), EK::Var(n, _)) = (&self.cur().t, &e.k) {
                // Rust's HashSet::new(), VecDeque::with_capacity(n), BTreeMap::from(...): the checker gives the fix
                let next = |k: usize| self.t.get(self.i + k).map(|t| &t.t);
                if COLL_NAMES.contains(&n.as_str()) && matches!(next(1), Some(T::Id(f)) if matches!(f.as_str(), "new" | "with_capacity" | "default" | "from" | "from_iter")) && next(2) == Some(&T::P("(")) {
                    let n = n.clone();
                    self.bump();
                    let keep = matches!(self.bump().t, T::Id(f) if f.starts_with("from"));
                    self.bump();
                    let v = self.list(")")?;
                    let end = self.expect(")", "after the arguments")?;
                    let sp = e.sp.to(end);
                    e = ex(EK::Call(n, e.sp, if keep { v } else { vec![] }, Callee::Unresolved), sp);
                    continue;
                }
                if n.starts_with(|c: char| c.is_ascii_uppercase()) && matches!(next(1), Some(T::Id(f)) if f == "new") && next(2) == Some(&T::P("(")) {
                    // Rust's Point::new(1.0, 2.0): the checker gives the struct literal
                    let n = n.clone();
                    let cut = self.cur().sp.s;
                    self.bump();
                    let to = self.bump().sp.e;
                    self.errs.push(Diag::new("FDG0003", e.sp, "there is no `::new`; a struct is made as Point { x: 1.0 }").fix(cut, to, ""));
                    self.bump();
                    let v = self.list(")")?;
                    let end = self.expect(")", "after the arguments")?;
                    let sp = e.sp.to(end);
                    e = ex(EK::Call(n, e.sp, v, Callee::Unresolved), sp);
                    continue;
                }
                self.paths.push((n.clone(), self.cur().sp));
                self.t[self.i].t = T::P(".");
            }
            if self.cur().nl && self.depth == 0 && !self.at(".") {
                break;
            }
            if self.at("?") && !self.at_ternary() {
                // `f(x)?` passes an error on; the checker turns it into a match
                let q = self.bump().sp;
                let sp = e.sp.to(q);
                e = ex(EK::Call("?".into(), q, vec![e], Callee::Unresolved), sp);
            } else if self.at("[") {
                let open = self.bump().sp;
                // `a[i]`, or a slice `a[i..j]`, `a[i..]`, `a[..j]`; Python's `a[i:j]` gets a fix
                let (i, range, j) = self.inside(|p| {
                    let i = if p.at("..") || p.at(":") { None } else { Some(p.expr()?) };
                    let c = p.cur().sp;
                    let range = p.at("..") || p.at(":");
                    if p.at(":") {
                        p.errs.push(Diag::new("FDG0003", c, "a slice is written a[i..j]").fix(c.s, c.e, ".."));
                    }
                    if range {
                        p.bump();
                    }
                    let j = if range && !p.at("]") { Some(p.expr()?) } else { None };
                    Ok((i, range, j))
                })?;
                let end = self.expect("]", if range { "after the slice" } else { "after the index" })?;
                let sp = e.sp.to(end);
                e = match (i, range) {
                    (Some(i), false) => ex(EK::Index(Box::new(e), Box::new(i)), sp),
                    (i, _) => {
                        let mut v = vec![e, i.unwrap_or_else(|| ex(EK::Int(0), open))];
                        v.extend(j);
                        ex(EK::Call("slice".into(), open.to(end), v, Callee::Builtin(B::Slice)), sp)
                    }
                };
            } else if self.eat(".") {
                let (n, s) = self.ident("a field name")?;
                if self.at("(") && !self.cur().nl {
                    // the checker reports it, because the fix depends on types
                    self.bump();
                    let mut v = vec![e];
                    v.extend(self.list(")")?);
                    let sp = v[0].sp.to(self.expect(")", "after the arguments")?);
                    e = ex(EK::Call(n, s, v, Callee::Method), sp);
                    tall(&e)?;
                    continue;
                }
                let sp = e.sp.to(s);
                e = ex(EK::Field(Box::new(e), n, s, 0), sp);
            } else if matches!(&self.cur().t, T::Id(a) if a == "as") && !self.cur().nl && matches!(&self.t.get(self.i + 1).map(|t| &t.t), Some(T::Id(t)) if AS_TYPES.contains(&t.as_str())) {
                // Rust's and Swift's `x as f64`: a conversion is a call, f64(x)
                let a = self.bump().sp;
                let (t, tsp) = self.ident("a type")?;
                let t = match t.as_str() {
                    "i32" | "Int" => "int".to_string(),
                    "i64" | "usize" | "isize" => "long".to_string(),
                    "Double" | "double" => "f64".to_string(),
                    "Float" | "float" => "f32".to_string(),
                    _ => t,
                };
                self.errs.push(Diag::new("FDG0003", a, format!("a conversion is written {t}(x)")).fix(e.sp.s, e.sp.s, format!("{t}(")));
                self.errs.push(Diag::new("FDG0003", a, format!("a conversion is written {t}(x)")).fix(e.sp.e, tsp.e, ")"));
                let sp = e.sp.to(tsp);
                e = ex(EK::Call(t, tsp, vec![e], Callee::Unresolved), sp);
            } else {
                break;
            }
            tall(&e)?;
        }
        Ok(e)
    }

    /// parse with line breaks and struct literals allowed (inside brackets)
    fn inside<X>(&mut self, f: impl FnOnce(&mut Self) -> R<X>) -> R<X> {
        let old = std::mem::replace(&mut self.no_struct, false);
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        self.no_struct = old;
        r
    }

    fn list(&mut self, close: &str) -> R<Vec<Expr>> {
        self.inside(|p| {
            let mut v = vec![];
            while !p.at(close) {
                v.push(p.expr()?);
                if !p.eat(",") {
                    break;
                }
            }
            Ok(v)
        })
    }

    /// Inline function, when one starts here: `x => e`, `(a, b) => e`, or the same in the style of another language.
    fn arrow(&mut self) -> R<Option<Expr>> {
        let st = self.cur().sp;
        let id = |t: Option<&Tok>| t.is_some_and(|t| matches!(t.t, T::Id(_)));
        let next = |p: &Self, k: usize, s: &[&str]| p.t.get(p.i + k).is_some_and(|t| matches!(t.t, T::P(q) if s.contains(&q)));
        let close = match &self.cur().t {
            T::Id(_) if next(self, 1, &["=>", "->"]) => "",
            T::Id(l) if l == "lambda" && id(self.t.get(self.i + 1)) && next(self, 2, &[",", ":"]) => ":",
            T::P("|") => "|",
            T::P("(") if next(self, 1, &[")"]) && next(self, 2, &["=>", "->"]) => "()", // no parameters
            T::P("(") if id(self.t.get(self.i + 1)) => {
                let mut k = 2;
                while next(self, k, &[","]) && id(self.t.get(self.i + k + 1)) {
                    k += 2;
                }
                if !next(self, k, &[":"]) && !(next(self, k, &[")"]) && next(self, k + 1, &["=>", "->"])) {
                    return Ok(None);
                }
                ")"
            }
            _ => return Ok(None),
        };
        if close != "" {
            self.bump();
        }
        let mut ps = vec![];
        if close == "()" {
            self.bump();
        }
        while close != "()" {
            if close == "|" {
                self.eat("&");
            }
            let (n, s) = self.ident("a parameter name")?;
            ps.push((n, s, 0));
            if matches!(close, ")" | "|") && self.at(":") {
                let c = self.bump().sp;
                self.eat("&");
                self.ty()?;
                if close == ")" {
                    self.errs.push(Diag::new("FDG0003", c, "parameters of an inline function have no types").fix(c.s, self.prev().e, ""));
                }
            }
            if close == "" || !self.eat(",") {
                break;
            }
        }
        if !matches!(close, "" | "()") {
            self.expect(close, "after the parameters")?;
        }
        if matches!(close, "" | ")" | "()") {
            let a = self.cur().sp;
            if self.eat("->") {
                self.errs.push(Diag::new("FDG0003", a, "an inline function is written x => value").fix(a.s, a.e, "=>"));
            } else {
                self.expect("=>", "after the parameters")?;
            }
        } else {
            let names: Vec<&str> = ps.iter().map(|p| p.0.as_str()).collect();
            let names = if ps.len() == 1 { names[0].to_string() } else { format!("({})", names.join(", ")) };
            let sp = st.to(self.prev());
            self.errs.push(Diag::new("FDG0003", sp, "an inline function is written x => value").fix(sp.s, sp.e, format!("{names} =>")));
        }
        let open = self.cur().sp;
        let block = self.at("{") && self.t.get(self.i + 1).is_some_and(|t| matches!(t.t, T::Kw("return")));
        if block {
            self.bump();
            let sp = open.to(self.bump().sp);
            self.errs.push(Diag::new("FDG0003", sp, "the body of an inline function is one expression, without { } and `return`").fix(sp.s, sp.e, ""));
        }
        let e = self.expr()?;
        if block {
            self.semicolons("");
            let sp = self.expect("}", "after the value; an inline function holds one expression")?;
            self.errs.push(Diag::new("FDG0003", sp, "the body of an inline function is one expression, without { }").fix(sp.s, sp.e, ""));
        }
        let sp = st.to(self.prev());
        let e = ex(EK::Fun(ps, Box::new(e)), sp);
        tall(&e)?;
        Ok(Some(e))
    }

    /// A $"..." string with values in it, after its first part; it starts at `at`.
    fn format(&mut self, mut text: String, mut inner: String, at: usize, mut sp: Span) -> R<Expr> {
        let start = Span { s: at, ..sp };
        let mut parts = vec![];
        loop {
            // the text, at its place in the source
            parts.push(ex(EK::Str(text), sp));
            let open = sp.e;
            let close = open + 1 + inner.len();
            let t = inner.trim();
            if t.is_empty() || t.starts_with(':') {
                parts.push(ex(EK::Fmt(vec![]), Span { s: open, e: close + 1, ..sp })); // `{}` of another language
            } else {
                let e = self.inside(|p| p.expr());
                match (e, &self.cur().t) {
                    (Ok(e), T::Fmt(..) | T::FmtEnd(_)) => parts.push(e),
                    _ => return Err(crate::lexer::braces(open, close, &inner, sp.line)),
                }
            }
            let t = self.bump();
            sp = t.sp;
            match t.t {
                T::Fmt(a, b, _) => (text, inner) = (a, b),
                T::FmtEnd(a) => {
                    parts.push(ex(EK::Str(a), Span { e: sp.e - 1, ..sp }));
                    break;
                }
                _ => unreachable!(),
            }
        }
        let e = ex(EK::Fmt(parts), start.to(sp));
        tall(&e)?;
        Ok(e)
    }

    /// `<int>(` or `<int, str>(` follows: types in angle brackets before a call.
    fn angle_call(&self) -> bool {
        let mut k = self.i + 1;
        loop {
            match self.t.get(k).map(|t| &t.t) {
                Some(T::Id(_) | T::P("," | "[" | "]" | "?")) => k += 1,
                Some(T::P(">")) => return k > self.i + 1 && self.t.get(k + 1).is_some_and(|t| t.t == T::P("(") && !t.nl),
                _ => return false,
            }
        }
    }
    /// The call or struct literal after the type arguments of `n`.
    fn primary_named(&mut self, n: String, sp: Span) -> R<Expr> {
        if self.eat("(") {
            let v = self.list(")")?;
            let end = self.expect(")", "after the arguments")?;
            return Ok(ex(EK::Call(n, sp, v, Callee::Unresolved), sp.to(end)));
        }
        self.expect("{", "after the type arguments")?;
        let fs = self.fields()?;
        let end = self.expect("}", "after the fields")?;
        Ok(ex(EK::Struct(n, fs), sp.to(end)))
    }
    fn fields(&mut self) -> R<Vec<Init>> {
        self.inside(|p| {
            let mut v = vec![];
            while !p.at("}") {
                let (name, sp) = p.ident("a field name")?;
                // `Point { x, y }` is `Point { x: x, y: y }`
                let val = if p.at(",") || p.at("}") || p.cur().nl {
                    ex(EK::Var(name.clone(), 0), sp)
                } else {
                    p.expect(":", "and a value after the field name")?;
                    p.expr()?
                };
                v.push(Init { name, sp, idx: 0, val });
                if !p.eat(",") && !p.at("}") && !p.cur().nl {
                    return Err(Diag::new("FDG0002", p.cur().sp, "separate fields with `,`"));
                }
            }
            Ok(v)
        })
    }

    fn primary(&mut self) -> R<Expr> {
        if matches!(self.cur().t, T::Id(_) | T::P("(" | "|")) {
            if let Some(e) = self.arrow()? {
                return Ok(e);
            }
        }
        let t = self.bump();
        let sp = t.sp;
        Ok(match t.t {
            T::Int(v) => ex(int(v, false, sp)?, sp),
            T::Float(v) => ex(EK::Float(v), sp),
            T::Str(v) => ex(EK::Str(v), sp),
            T::Fmt(text, inner, at) => return self.format(text, inner, at, sp),
            T::Kw("true") => ex(EK::Bool(true), sp),
            T::Kw("false") => ex(EK::Bool(false), sp),
            T::P("(") => {
                let mut e = self.inside(|p| p.expr())?;
                let end = self.expect(")", "to close the bracket")?;
                self.around(&mut e, sp.to(end));
                e
            }
            T::P("[") => {
                let v = self.list("]")?;
                let end = self.expect("]", "after the array items")?;
                ex(EK::Array(v), sp.to(end))
            }
            T::P("{") if !self.no_struct => {
                let v = self.inside(|p| {
                    let mut v = vec![];
                    while !p.at("}") {
                        let k = p.expr()?;
                        p.expect(":", "and a value after the map key")?;
                        v.push((k, p.expr()?));
                        if !p.eat(",") {
                            break;
                        }
                    }
                    Ok(v)
                })?;
                let end = self.expect("}", "or `,` after a map item")?;
                ex(EK::Map(v), sp.to(end))
            }
            T::P("{") => return Err(Diag::new("FDG0002", sp, "expected a value, found `{`; a map literal in an `if`, `while`, `for` or `match` header must be in ( )")),
            T::Id(n) if n == "try" && !self.cur().nl && matches!(self.cur().t, T::Id(_)) => {
                // Swift's `try f()`
                let e = self.unary()?;
                let msg = "write `f()?` to pass the error on";
                self.errs.push(Diag::new("FDG0003", sp, msg).fix(sp.s, e.sp.s, ""));
                self.errs.push(Diag::new("FDG0003", e.sp, msg).fix(e.sp.e, e.sp.e, "?"));
                let all = sp.to(e.sp);
                ex(EK::Call("?".into(), e.sp, vec![e], Callee::Unresolved), all)
            }
            T::Id(n) if n == "new" && matches!(self.cur().t, T::Id(_)) && !self.cur().nl && self.t.get(self.i + 1).is_some_and(|t| matches!(t.t, T::P("(" | "<"))) => {
                // JavaScript's and Java's `new Set()`
                let next = self.cur().sp;
                self.errs.push(Diag::new("FDG0003", sp, "there is no `new`: call the function that makes the value").fix(sp.s, next.s, ""));
                if self.t.get(self.i + 1).is_some_and(|t| t.t == T::P("<")) && self.t.get(self.i + 2).is_some_and(|t| t.t == T::P(">")) {
                    // Java's diamond, new HashSet<>()
                    self.t.remove(self.i + 1);
                    self.t.remove(self.i + 1);
                }
                return self.primary();
            }
            T::Id(n) if (n == "checked" || n == "unchecked") && self.at("(") && !self.cur().nl => {
                self.bump();
                let mut e = self.inside(|p| p.expr())?;
                if self.at(",") {
                    return Err(Diag::new("FDG0002", self.cur().sp, format!("`{n}(x)` takes one expression")));
                }
                let end = self.expect(")", "to close the bracket")?;
                if !self.around(&mut e, sp.to(end)) {
                    self.modes.push(Mode { sp: e.sp, checked: n == "checked", idle: false });
                }
                e
            }
            T::Id(n) => {
                let quote = match self.cur().t {
                    T::Str(_) => self.cur().sp.s,
                    T::Fmt(_, _, at) => at,
                    _ => 0,
                };
                if matches!(n.as_str(), "f" | "F") && quote == sp.e {
                    // Python's f"..."
                    self.errs.push(Diag::new("FDG0003", sp, "a string takes values as $\"n = {n}\"").fix(sp.s, sp.e, if matches!(self.cur().t, T::Str(_)) { "$" } else { "" }));
                    return self.primary();
                }
                if self.at("!") && matches!(n.as_str(), "format" | "println" | "print") && matches!(self.next().t, T::P("(")) {
                    // Rust's format!("{}", x): the checker gives the fix, because it needs the text of x
                    self.bump();
                    self.bump();
                    let v = self.list(")")?;
                    let end = self.expect(")", "after the arguments")?;
                    return Ok(ex(EK::Call(format!("{n}!"), sp, v, Callee::Unresolved), sp.to(end)));
                }
                if self.at_type_args() {
                    // first[int](a), Pair[int, str] { ... }
                    self.bump();
                    let (args, _) = self.type_list("]")?;
                    let e = self.primary_named(n, sp)?;
                    let all = sp.to(e.sp);
                    return Ok(ex(EK::Generic(args, Box::new(e)), all));
                }
                if self.at("<") && !self.cur().nl && self.angle_call() {
                    // TypeScript's and Java's first<int>(a)
                    let open = self.bump().sp;
                    let (args, end) = self.type_list(">")?;
                    let text = format!("[{}]", args.iter().map(show_ty).collect::<Vec<_>>().join(", "));
                    self.errs.push(Diag::new("FDG0003", open.to(end), format!("type arguments are written in [ ]: {n}{text}(...)")).fix(open.s, end.e, text));
                    let e = self.primary_named(n, sp)?;
                    let all = sp.to(e.sp);
                    return Ok(ex(EK::Generic(args, Box::new(e)), all));
                }
                if self.at("(") && !self.cur().nl {
                    self.bump();
                    let v = self.list(")")?;
                    let end = self.expect(")", "after the arguments")?;
                    return Ok(ex(EK::Call(n, sp, v, Callee::Unresolved), sp.to(end)));
                }
                if self.at("!") && matches!(self.next().t, T::P("(")) {
                    let s = self.cur().sp;
                    return Err(Diag::new("FDG0002", s, "Fledge has no macros; remove `!`").fix(s.s, s.e, ""));
                }
                if self.at("{") && !self.no_struct && !self.cur().nl {
                    self.bump();
                    let fs = self.fields()?;
                    let end = self.expect("}", "after the fields")?;
                    return Ok(ex(EK::Struct(n, fs), sp.to(end)));
                }
                ex(EK::Var(n, 0), sp)
            }
            T::Kw("match") => return Err(Diag::new("FDG0002", sp, "`match` can be a value only right after `=` or `return`; store it with `let` first")),
            T::Kw("if") => return Err(Diag::new("FDG0002", sp, "`if` is a statement, not a value; declare a `var` and assign it in each branch")),
            t => return Err(Diag::new("FDG0002", sp, format!("expected a value, found {}", show(&t)))),
        })
    }
}
