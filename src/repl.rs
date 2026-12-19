//! `fledge eval`, `fledge repl` and `fledge watch`.
//!
//! Eval and repl put what they are given into a program: `use` lines and items at the top, statements into
//! `fn main()`. The last statement, if it has a value, is stored in a variable and printed. The repl keeps
//! everything that worked and runs the whole program again for each input, in a child process so that a runtime
//! error does not end the session. The output of the earlier inputs, which comes again, is left out.
use crate::ast::{Prog, Ty, SK};
use crate::modules::Files;
use std::collections::HashMap;
use std::ffi::CString;
use std::io::{BufRead, IsTerminal, Write};

/// Brackets still open at the end of `text`, and whether its last line goes on after an operator or comma.
fn open(text: &str) -> (i32, bool) {
    let b = text.as_bytes();
    let (mut depth, mut i, mut last) = (0, 0, b'\n');
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' if b[i.saturating_sub(2)..i].contains(&b'@') => {
                // a @"..." string may go on over lines; "" is a quote in it
                i += 1;
                while i < b.len() && (b[i] != b'"' || b.get(i + 1) == Some(&b'"')) {
                    i += 1 + (b[i] == b'"') as usize;
                }
                if i >= b.len() {
                    return (depth + 1, false);
                }
                last = c;
            }
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() && b[i] != c && b[i] != b'\n' {
                    i += 1 + (b[i] == b'\\') as usize;
                }
                last = c;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'(' | b'[' | b'{' => (depth, last) = (depth + 1, c),
            b')' | b']' | b'}' => (depth, last) = (depth - 1, c),
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ => last = c,
        }
        i += 1;
    }
    (depth, matches!(last, b'+' | b'-' | b'*' | b'/' | b'%' | b'=' | b'<' | b'>' | b'&' | b'|' | b'^' | b',' | b'.' | b':' | b'!' | b'~'))
}

/// Is this input complete, so that the repl can take it?
fn complete(text: &str) -> bool {
    let (d, on) = open(text);
    d <= 0 && !on
}

/// Top-level pieces of `src`: items, `use` lines and statements, without comments that stand alone.
/// A piece of input, and the line of the input where it starts.
type Piece = (String, usize);

fn chunks(src: &str) -> Vec<Piece> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut at = 1;
    let mut push = |cur: &mut String, at: usize| {
        // lines that are empty or only comments do not count
        let skip = cur.lines().take_while(|l| l.trim().is_empty() || l.trim().starts_with("//")).count();
        if skip < cur.lines().count() {
            out.push((cur.lines().skip(skip).collect::<Vec<_>>().join("\n").trim_end().to_string(), at + skip));
        }
        cur.clear();
    };
    for (n, line) in src.lines().enumerate() {
        if cur.is_empty() {
            at = n + 1;
        }
        cur.push_str(line);
        cur.push('\n');
        if complete(&cur) {
            push(&mut cur, at);
        }
    }
    push(&mut cur, at);
    out
}

enum Kind {
    Use,
    /// an item, by a key that a new item of the same kind and name replaces
    Item(String),
    Stmt,
}
fn kind(c: &str) -> Kind {
    let code = c.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("//")).unwrap_or("");
    let mut w = code.split_whitespace();
    let first = w.next().unwrap_or("");
    let name: String = w.next().unwrap_or("").chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    match first {
        "use" => Kind::Use,
        "fn" | "struct" | "enum" | "const" => Kind::Item(format!("{first} {name}")),
        "test" => Kind::Item(code.to_string()),
        _ => Kind::Stmt,
    }
}

/// A program made from pieces, and where each piece starts.
struct Built {
    src: String,
    /// first line and number of lines of each piece
    /// first line, number of lines, and line in its input of each piece
    parts: Vec<(usize, usize, usize)>,
}
impl Built {
    fn new(uses: &[Piece], items: &[(String, Piece)], stmts: &[Piece]) -> Built {
        let mut b = Built { src: String::new(), parts: vec![] };
        let mut line = 1;
        let mut add = |b: &mut Built, text: &str, part: Option<usize>| {
            let n = text.lines().count().max(1);
            // `let __v0 =` stands on a line of its own, so that the value keeps its lines and columns
            let head = text.starts_with("let __v") && text.lines().next().is_some_and(|l| l.ends_with('=')) && n > 1;
            if let Some(at) = part {
                b.parts.push((line + head as usize, n - head as usize, at));
            }
            b.src.push_str(text);
            b.src.push('\n');
            line += n;
        };
        for u in uses {
            add(&mut b, &u.0, Some(u.1));
        }
        for (_, i) in items {
            add(&mut b, &i.0, Some(i.1));
        }
        let main = items.iter().any(|i| i.0 == "fn main");
        if !main || !stmts.is_empty() {
            add(&mut b, "fn main() {", None);
            for s in stmts {
                add(&mut b, &s.0, Some(s.1));
            }
            add(&mut b, "}", None);
        }
        b
    }
    /// The line in its input of line `l` of the program.
    fn line(&self, l: usize) -> usize {
        match self.parts.iter().rev().find(|p| p.0 <= l && l < p.0 + p.1) {
            Some(p) => l - p.0 + p.2,
            None => l,
        }
    }
}

/// Values print as Fledge would write them, as far as that goes; `depth` stops at data that contains itself.
/// Braces in the strings of this code are doubled, because `{x}` would put a value in.
fn show(p: &Prog, t: &Ty, x: &str, depth: usize, top: bool) -> Option<String> {
    if depth > 4 {
        return Some("\"...\"".into());
    }
    let y = format!("x{depth}");
    Some(match t {
        Ty::Void | Ty::Err => return None,
        Ty::Str if top => x.to_string(),
        Ty::Str => format!("\"\\\"\" + {x} + \"\\\"\""),
        Ty::Arr(t) => format!("\"[\" + join(map({x}, {y} => {}), \", \") + \"]\"", show(p, t, &y, depth + 1, false)?),
        Ty::Map(k, v) => format!(
            "\"{{\" + join(map(keys({x}), {y} => {} + \": \" + {}), \", \") + \"}}\"",
            show(p, k, &y, depth + 1, false)?,
            show(p, v, &format!("{x}[{y}]"), depth + 1, false)?
        ),
        Ty::Struct(s) => {
            let s = &p.structs[*s];
            let name = crate::ast::own_name(&s.name);
            let mut parts = vec![];
            for (i, f) in s.fields.iter().enumerate() {
                parts.push(format!("\"{}: \" + {}", f.0, show(p, &s.tys[i].val(), &format!("{x}.{}", f.0), depth + 1, false)?));
            }
            if parts.is_empty() {
                format!("\"{name} {{}}\"")
            } else {
                format!("\"{name} {{ \" + {} + \" }}\"", parts.join(" + \", \" + "))
            }
        }
        Ty::Enum(e, 0) => format!("\"{}(...)\"", p.enums[*e].name),
        _ => format!("str({x})"),
    })
}

/// Statements that print the value of `var`, a local of main.
fn printer(p: &Prog, var: &str) -> Option<String> {
    let main = p.funcs.iter().find(|f| f.name == "main" && !f.is_test)?;
    let id = main.body.iter().find_map(|s| match &s.k {
        SK::Let(n, _, _, _, _, _, id) if n == var => Some(*id),
        _ => None,
    })?;
    let t = &main.locals[id];
    let Ty::Enum(e, 0) = t else { return Some(format!("print({})", show(p, t, var, 0, true)?)) };
    // a variant with values: its name and the values
    let arms: Option<Vec<String>> = p.enums[*e]
        .variants
        .iter()
        .map(|v| {
            if v.tys.is_empty() {
                return Some(format!("    {} => print(\"{}\")", v.name, v.name));
            }
            let names: Vec<String> = (0..v.tys.len()).map(|i| format!("v{i}")).collect();
            let vals: Option<Vec<String>> = v.tys.iter().zip(&names).map(|(t, n)| show(p, &t.val(), n, 1, false)).collect();
            Some(format!("    {}({}) => print(\"{}(\" + {} + \")\")", v.name, names.join(", "), v.name, vals?.join(" + \", \" + ")))
        })
        .collect();
    Some(format!("match {var} {{\n{}\n}}", arms?.join("\n")))
}

fn check(name: &str, b: &Built) -> (Files, Result<Prog, Vec<crate::diag::Diag>>) {
    let mut files = Files::read(name, HashMap::from([(name.to_string(), b.src.clone())])).unwrap_or_else(|e| crate::die(e));
    let r = files.front();
    (files, r)
}

/// Marks where the value is printed, in the output of the repl's child process.
const MARK: &[u8] = b"\x01fledge-value\x01\n";
const MARK_CODE: &str = "print(chr(1) + \"fledge-value\" + chr(1))";

#[cfg(unix)]
extern "C" {
    fn fork() -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn dup2(from: i32, to: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

/// Windows has no fork: the child is `fledge __child`, which reads the program from a file, as file `name`
/// (see child() in main.rs).
#[cfg(windows)]
fn run_child(_: &Prog, b: &Built, name: &str, capture: bool, stdin_null: bool, args: &[CString], interpret: bool) -> (Vec<u8>, Vec<u8>, i32) {
    use std::process::{Command, Stdio};
    let src = std::env::temp_dir().join(format!("fledge-child-{}.fdg", std::process::id()));
    if std::fs::write(&src, &b.src).is_err() {
        crate::die("cannot write a temporary file".into());
    }
    let exe = std::env::current_exe().unwrap_or_else(|e| crate::die(format!("cannot find fledge: {e}")));
    let mut c = Command::new(exe);
    c.arg("__child").arg(if interpret { "1" } else { "0" }).arg(name).arg(&src);
    c.args(args.iter().map(|a| a.to_string_lossy().into_owned()));
    c.stdout(if capture { Stdio::piped() } else { Stdio::inherit() }).stderr(Stdio::piped());
    c.stdin(if stdin_null { Stdio::null() } else { Stdio::inherit() });
    let _ = std::io::stdout().flush();
    let o = c.output().unwrap_or_else(|e| crate::die(format!("cannot start a process: {e}")));
    let _ = std::fs::remove_file(&src);
    (o.stdout, o.stderr, o.status.code().unwrap_or(101))
}

/// Run `p` in a child process. Gives its standard output (when `capture`), its standard error and its exit code.
#[cfg(unix)]
fn run_child(p: &Prog, _: &Built, _: &str, capture: bool, stdin_null: bool, args: &[CString], interpret: bool) -> (Vec<u8>, Vec<u8>, i32) {
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd};
    let (mut out, mut err) = ([0i32; 2], [0i32; 2]);
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    let null = std::fs::File::open("/dev/null").ok();
    unsafe {
        if (capture && pipe(out.as_mut_ptr()) != 0) || pipe(err.as_mut_ptr()) != 0 {
            crate::die("cannot make a pipe".into());
        }
        let pid = fork();
        if pid < 0 {
            crate::die("cannot start a process".into());
        }
        if pid == 0 {
            if capture {
                close(out[0]);
                dup2(out[1], 1);
            }
            close(err[0]);
            dup2(err[1], 2);
            if let (true, Some(n)) = (stdin_null, &null) {
                dup2(n.as_raw_fd(), 0);
            }
            if interpret {
                crate::interp::run(p, args, false, None);
            } else {
                crate::run_jit(p, args, false, None);
            }
            _exit(0);
        }
        let mut o = vec![];
        if capture {
            close(out[1]);
            let _ = std::fs::File::from_raw_fd(out[0]).read_to_end(&mut o);
        }
        close(err[1]);
        let mut e = vec![];
        let _ = std::fs::File::from_raw_fd(err[0]).read_to_end(&mut e);
        let mut st = 0;
        waitpid(pid, &mut st, 0);
        let code = if st & 0x7f == 0 { (st >> 8) & 0xff } else { 128 + (st & 0x7f) };
        (o, e, code)
    }
}

/// The lines of a runtime error of the program `b`, counted in their piece.
fn runtime_lines(e: &[u8], b: &Built, name: &str) -> Vec<u8> {
    let s = String::from_utf8_lossy(e);
    let other = s.contains("\"file\":") && !s.contains(&format!("\"file\":{}", crate::diag::esc(name)));
    match s.find("\"at\":\"") {
        Some(at) if !other => {
            let n: String = s[at + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
            let l = n.parse().map_or(0, |l| b.line(l));
            format!("{}\"at\":\"{l}{}", &s[..at], &s[at + 6 + n.len()..]).into_bytes()
        }
        _ => e.to_vec(),
    }
}

/// What a session keeps.
#[derive(Clone, Default)]
struct Session {
    name: String,
    uses: Vec<Piece>,
    items: Vec<(String, Piece)>,
    stmts: Vec<Piece>,
    values: usize,
    /// output of the statements kept so far, which comes again on every run
    skip: usize,
    interpret: bool,
}

impl Session {
    /// Take some input. `repl`: keep what works, and run in a child that does not read standard input.
    /// Returns the exit code: 0, 1 for errors in the input, else that of the program.
    fn take(&mut self, text: &str, repl: bool, args: &[CString]) -> i32 {
        let mut next = self.clone();
        let mut value = None;
        let all = chunks(text);
        // the value of the last statement is printed, also when items come after it
        let last = all.iter().rposition(|c| matches!(kind(&c.0), Kind::Stmt));
        for (i, c) in all.iter().enumerate() {
            match kind(&c.0) {
                Kind::Use if !next.uses.iter().any(|u| u.0 == c.0) => next.uses.push(c.clone()),
                Kind::Use => {}
                Kind::Item(k) => match next.items.iter_mut().find(|i| i.0 == k) {
                    Some(old) => old.1 = c.clone(),
                    None => next.items.push((k, c.clone())),
                },
                Kind::Stmt if Some(i) == last => value = Some(c.clone()),
                Kind::Stmt => next.stmts.push(c.clone()),
            }
        }
        let mut first_errs = None;
        if let Some(v) = &value {
            // as a value, which is printed
            let var = format!("__v{}", next.values);
            let mut stmts = next.stmts.clone();
            stmts.push((format!("let {var} =\n{}", v.0), v.1));
            let b = Built::new(&next.uses, &next.items, &stmts);
            match check(&self.name, &b) {
                (_, Ok(p)) => {
                    if let Some(show) = printer(&p, &var) {
                        let kept = stmts.clone();
                        if repl {
                            stmts.push((MARK_CODE.into(), 0));
                        }
                        stmts.push((show, 0));
                        let b = Built::new(&next.uses, &next.items, &stmts);
                        if let (_, Ok(p)) = check(&self.name, &b) {
                            next.stmts = kept;
                            next.values += 1;
                            return self.go(next, &p, &b, repl, args);
                        }
                    }
                }
                (files, Err(e)) => {
                    // a syntax error says that this is no value; else the error is about the value
                    if !e.iter().any(|d| matches!(d.code, "FDG0001" | "FDG0002" | "FDG0003")) {
                        first_errs = Some(crate::diag::report_lines(&files, &e, &|l| b.line(l)));
                    }
                }
            }
            next.stmts.push(v.clone());
        }
        let b = Built::new(&next.uses, &next.items, &next.stmts);
        match check(&self.name, &b) {
            (_, Ok(p)) if value.is_none() && next.stmts.len() == self.stmts.len() && !(next.items.iter().any(|i| i.0 == "fn main") && !repl) => {
                // only items: nothing to run
                let _ = p;
                *self = next;
                0
            }
            (_, Ok(p)) => self.go(next, &p, &b, repl, args),
            (files, Err(e)) => {
                println!("{}", first_errs.unwrap_or_else(|| crate::diag::report_lines(&files, &e, &|l| b.line(l))));
                1
            }
        }
    }
    /// Run `p`, made from `next`, and keep `next` if it works.
    fn go(&mut self, next: Session, p: &Prog, b: &Built, repl: bool, args: &[CString]) -> i32 {
        let (out, err, code) = run_child(p, b, &self.name, repl, repl, args, self.interpret);
        let mut o = std::io::stdout().lock();
        let (before, value) = match out.windows(MARK.len()).position(|w| w == MARK) {
            Some(at) => (&out[..at], &out[at + MARK.len()..]),
            None => (&out[..], &[][..]),
        };
        let _ = o.write_all(&before[self.skip.min(before.len())..]);
        let _ = o.write_all(value);
        let _ = o.flush();
        let _ = std::io::stderr().write_all(&runtime_lines(&err, b, &self.name));
        if code == 0 {
            *self = Session { skip: before.len(), ..next };
        }
        code
    }
}

/// `fledge eval CODE [ARGS]`
pub fn eval(code: &str, args: &[CString], interpret: bool) -> ! {
    let mut s = Session { name: "eval".into(), interpret, ..Default::default() };
    std::process::exit(s.take(code, false, args))
}

/// `fledge repl`: reads input from standard input until it ends.
pub fn repl(interpret: bool) {
    let mut s = Session { name: "repl".into(), interpret, ..Default::default() };
    let tty = std::io::stdin().is_terminal();
    let mut input = std::io::stdin().lock();
    let mut text = String::new();
    loop {
        if tty {
            print!("{}", if text.is_empty() { "> " } else { ". " });
            let _ = std::io::stdout().flush();
        }
        let mut line = String::new();
        if input.read_line(&mut line).unwrap_or(0) == 0 {
            if !text.trim().is_empty() {
                s.take(&text, true, &[]);
            }
            return;
        }
        text.push_str(&line);
        if complete(&text) {
            if !text.trim().is_empty() {
                s.take(&text, true, &[]);
            }
            text.clear();
        }
    }
}

/// `fledge watch FILE [CMD] [ARGS]`: run the command again whenever a file of the program changes.
/// Looks at the files every 100 ms (fledge::hot::Watch), which works on every system.
pub fn watch(file: &str, cmd: &str, rest: &[String], interpret: bool, hot: bool) -> ! {
    let exe = std::env::current_exe().unwrap_or_else(|e| crate::die(format!("cannot find fledge itself: {e}")));
    let mut files = fledge::hot::Watch::new(file);
    loop {
        let mut before = files.read().1;
        let flags = [interpret.then_some("--interpret"), hot.then_some("--hot")];
        let mut run = std::process::Command::new(&exe);
        if hot {
            run.env(fledge::hot::WATCHED, "1");
        }
        let mut child = run.arg(cmd).args(flags.into_iter().flatten()).arg(file).args(rest).spawn().unwrap_or_else(|e| crate::die(format!("cannot run fledge: {e}")));
        let mut done = false;
        loop {
            std::thread::sleep(files.wait);
            if !done {
                if let Ok(Some(st)) = child.try_wait() {
                    done = true;
                    let code = match st.code() {
                        // --hot: it has errors
                        Some(fledge::hot::NOT_STARTED) if hot => "1".to_string(),
                        Some(c) => c.to_string(),
                        None => "null".to_string(),
                    };
                    eprintln!("{{\"watch\":{},\"exit\":{code},\"files\":{}}}", crate::diag::esc(cmd), before.len());
                    // --hot: the program found a change it cannot take while it runs (src/hot.rs)
                    if hot && st.code() == Some(fledge::hot::RESTART) {
                        break;
                    }
                    // --hot: changes up to now are in the run that ended; the next change starts a new one. But a program
                    // with errors never ran, and a change saved while it was compiled counts.
                    if hot && st.code() != Some(fledge::hot::NOT_STARTED) {
                        before = files.read().1;
                    }
                }
            }
            // --hot: the program reloads itself while it runs
            if (done || !hot) && files
                .look(&before, true, &mut |d| {
                    std::thread::sleep(d);
                    false
                })
                .is_some() {
                if !done {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                break;
            }
        }
    }
}
