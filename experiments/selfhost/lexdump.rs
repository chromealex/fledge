//! Probe only: the same dumps as dump.fdg, from the real lexer and parser.
use fledge::ast::*;
use fledge::diag::{Diag, Span};
use fledge::lexer::{lex_from, T};
use fledge::parser::{show_ty, Parser};
use std::io::Write;
fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r") }
fn sp(s: Span) -> String { format!("{}-{}:{}", s.s, s.e, s.line) }
fn diag(d: &Diag) -> String {
    let f = d.fix.as_ref().map_or("-".into(), |f| format!("{}-{} {}", f.s, f.e, esc(&f.text)));
    format!("{} {}:{} {} FIX {}", d.code, format!("{}-{}", d.span.s, d.span.e), d.span.line, esc(&d.msg), f)
}
fn start(s: &str) -> usize { if s.starts_with("#!") { s.find('\n').unwrap_or(0) } else { 0 } }
fn list(v: &[Expr]) -> String { format!("[{}]", v.iter().map(show).collect::<Vec<_>>().join(" ")) }
fn show(e: &Expr) -> String {
    let k = match &e.k {
        EK::Int(v) => format!("Int {v}"), EK::Huge(v) => format!("Huge {v}"), EK::Float(v) => format!("Float {v:?}"),
        EK::Bool(v) => format!("Bool {v}"), EK::Str(v) => format!("Str {}", esc(v)), EK::Var(n, _) => format!("Var {n}"),
        EK::Bin(o, a, b) => format!("Bin {o:?} {} {}", show(a), show(b)),
        EK::Neg(a) => format!("Neg {}", show(a)), EK::Not(a) => format!("Not {}", show(a)), EK::Inv(a) => format!("Inv {}", show(a)),
        EK::Call(n, s, v, c) => format!("Call {n} {} {} {}", sp(*s), match c { Callee::Method => "Method", Callee::Builtin(_) => "Slice", _ => "Unresolved" }, list(v)),
        EK::Index(a, b) => format!("Index {} {}", show(a), show(b)),
        EK::Field(a, n, s, _) => format!("Field {} {n} {}", show(a), sp(*s)),
        EK::Array(v) => format!("Array {}", list(v)),
        EK::Struct(n, v) => format!("Struct {n} [{}]", v.iter().map(|i| format!("{} {} {}", i.name, sp(i.sp), show(&i.val))).collect::<Vec<_>>().join(" ")),
        EK::Map(v) => format!("Map [{}]", v.iter().map(|(a, b)| format!("{}: {}", show(a), show(b))).collect::<Vec<_>>().join(" ")),
        EK::Fun(ps, b) => format!("Fun [{}] {}", ps.iter().map(|p| format!("{} {}", p.0, sp(p.1))).collect::<Vec<_>>().join(" "), show(b)),
        EK::Fmt(v) => format!("Fmt {}", list(v)),
        EK::Generic(t, b) => format!("Generic [{}] {}", t.iter().map(show_ty).collect::<Vec<_>>().join(" "), show(b)),
        _ => "?".into(),
    };
    format!("({} {} {} {k})", sp(e.sp), e.paren, e.height)
}
fn tops(b: &[Stmt], out: &mut Vec<Span>) {
    let mut e = |x: &Expr| if !matches!(x.k, EK::Match(_)) { out.push(x.sp) };
    let mut inner: Vec<&[Stmt]> = vec![];
    for s in b {
        match &s.k {
            SK::Let(_, _, _, _, _, x, _) | SK::Expr(x) | SK::Assert(x) | SK::Return(Some(x)) => e(x),
            SK::Assign(a, _, x) => { e(a); e(x) }
            SK::If(x, a, b) => { e(x); inner.push(a); inner.push(b) }
            SK::While(x, a) | SK::Each(_, _, x, a, _) => { e(x); inner.push(a) }
            SK::For(_, _, x, y, a, _) => { e(x); e(y); inner.push(a) }
            SK::Match(m) => { e(&m.on); m.arms.iter().for_each(|a| { inner.push(&a.body); a.value.iter().for_each(&mut e) }) }
            _ => {}
        }
    }
    inner.into_iter().for_each(|b| tops(b, out));
}
fn one(src: &str, errs: &mut Vec<Diag>) -> Result<Expr, Diag> {
    let mut p = Parser::new(lex_from(src, 0, 1)?);
    let e = p.probe_expr()?;
    errs.append(&mut p.errs);
    Ok(e)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut o = std::io::BufWriter::new(std::io::stdout());
    match a[0].as_str() {
        "lex" => for f in &a[1..] {
            writeln!(o, "== {f}").unwrap();
            let src = std::fs::read_to_string(f).unwrap();
            match lex_from(&src, start(&src), 1) {
                Err(d) => writeln!(o, "ERR {}", diag(&d)).unwrap(),
                Ok(v) => for t in v {
                    let b = match &t.t {
                        T::Int(v) => format!("Int {v}"), T::Float(v) => format!("Float {v:?}"), T::Str(s) => format!("Str {}", esc(s)),
                        T::Id(s) => format!("Id {s}"), T::Kw(s) => format!("Kw {s}"), T::P(s) => format!("P {s}"),
                        T::Fmt(a, b, at) => format!("Fmt {at} {} | {}", esc(a), esc(b)), T::FmtEnd(s) => format!("FmtEnd {}", esc(s)), T::Eof => "Eof".into(),
                    };
                    writeln!(o, "{} {} {b}", sp(t.sp), t.nl).unwrap();
                },
            }
        },
        // the source of every expression of the files, separated by a byte 1
        "corpus" => {
            let mut first = true;
            for f in &a[1..] {
                let src = std::fs::read_to_string(f).unwrap();
                let Ok(t) = lex_from(&src, start(&src), 1) else { continue };
                let mut p = Parser::new(t);
                let prog = p.program();
                let mut v = vec![];
                prog.funcs.iter().chain(prog.gfuncs.iter().map(|g| &g.1)).for_each(|f| tops(&f.body, &mut v));
                prog.consts.iter().for_each(|c| v.push(c.val.sp));
                for s in v { if s.e > s.s && !src[s.s..s.e].contains('\u{1}') {
                    if !first { o.write_all(b"\x01").unwrap(); }
                    first = false;
                    o.write_all(src[s.s..s.e].as_bytes()).unwrap();
                } }
            }
        }
        "parse" => for src in std::fs::read_to_string(&a[1]).unwrap().split('\u{1}') {
            let mut errs = vec![];
            let e = one(src, &mut errs);
            for d in &errs { writeln!(o, "ERR {}", diag(d)).unwrap(); }
            match e { Ok(e) => writeln!(o, "{}", show(&e)).unwrap(), Err(d) => writeln!(o, "ERR {}", diag(&d)).unwrap() }
        },
        "bench-lex" => {
            let srcs: Vec<String> = std::fs::read_to_string(&a[2]).unwrap().trim().lines().map(|f| std::fs::read_to_string(f).unwrap()).collect();
            let (mut best, mut n) = (u128::MAX, 0);
            for _ in 0..a[1].parse::<usize>().unwrap() {
                let t = std::time::Instant::now();
                n = 0;
                for s in &srcs { if let Ok(v) = lex_from(s, start(s), 1) { n += v.len() } }
                best = best.min(t.elapsed().as_nanos());
            }
            writeln!(o, "tokens {n} ns {best}").unwrap();
        }
        _ => {
            let all = std::fs::read_to_string(&a[2]).unwrap();
            let srcs: Vec<&str> = all.split('\u{1}').collect();
            let (mut best, mut n) = (u128::MAX, 0);
            for _ in 0..a[1].parse::<usize>().unwrap() {
                let t = std::time::Instant::now();
                n = 0;
                for s in &srcs { if let Ok(e) = one(s, &mut vec![]) { n += e.height } }
                best = best.min(t.elapsed().as_nanos());
            }
            writeln!(o, "heights {n} ns {best}").unwrap();
        }
    }
}
