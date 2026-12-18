//! Threads written as in other languages (Go, Rust, JavaScript, C#): FDG0003 with the Fledge form, and a fix
//! where it is clear (spec/concurrency.md, "Errors"). A scan of the tokens of a file, before its parse errors,
//! which these lines also give, are shown.
use crate::diag::Diag;
use crate::lexer::{Tok, T};

struct Scan<'a> {
    t: &'a [Tok],
    src: &'a str,
    out: Vec<Diag>,
}

impl Scan<'_> {
    fn id(&self, i: usize, w: &str) -> bool {
        matches!(self.t.get(i), Some(Tok { t: T::Id(s), .. }) if s == w)
    }
    fn name(&self, i: usize) -> Option<&str> {
        match self.t.get(i) {
            Some(Tok { t: T::Id(s), .. }) => Some(s),
            _ => None,
        }
    }
    fn p(&self, i: usize, w: &str) -> bool {
        matches!(self.t.get(i), Some(Tok { t: T::P(s) | T::Kw(s), .. }) if *s == w)
    }
    /// on the line of the token before it
    fn same(&self, i: usize) -> bool {
        self.t.get(i).is_some_and(|t| !t.nl && t.t != T::Eof)
    }
    fn s(&self, i: usize) -> usize {
        self.t[i].sp.s
    }
    fn e(&self, i: usize) -> usize {
        self.t[i].sp.e
    }
    fn text(&self, a: usize, b: usize) -> &str {
        self.src[a..b].trim()
    }
    /// The `)` that closes the `(` at i.
    fn close(&self, i: usize) -> Option<usize> {
        let mut d = 0;
        for j in i..self.t.len() {
            if self.p(j, "(") || self.p(j, "[") || self.p(j, "{") {
                d += 1;
            } else if self.p(j, ")") || self.p(j, "]") || self.p(j, "}") {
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
    /// The arguments of the call whose `(` is at i, as text, and the index of its `)`.
    fn args(&self, i: usize) -> Option<(Vec<String>, usize)> {
        let c = self.close(i)?;
        let mut v = vec![];
        let (mut d, mut from) = (0, self.e(i));
        for j in i + 1..c {
            if self.p(j, "(") || self.p(j, "[") || self.p(j, "{") {
                d += 1;
            } else if self.p(j, ")") || self.p(j, "]") || self.p(j, "}") {
                d -= 1;
            } else if d == 0 && self.p(j, ",") {
                v.push(self.text(from, self.s(j)).to_string());
                from = self.e(j);
            }
        }
        let last = self.text(from, self.s(c));
        if !last.is_empty() {
            v.push(last.to_string());
        }
        Some((v, c))
    }
    /// After the `)` at c: `.unwrap()` or `.expect(..)`, which go too. The last token of it all.
    fn unwrap(&self, c: usize) -> usize {
        if self.p(c + 1, ".") && (self.id(c + 2, "unwrap") || self.id(c + 2, "expect")) && self.p(c + 3, "(") {
            if let Some(e) = self.close(c + 3) {
                return e;
            }
        }
        c
    }
    fn say(&mut self, a: usize, b: usize, msg: impl Into<String>, fix: Option<String>) {
        let sp = self.t[a].sp.to(self.t[b].sp);
        let mut d = Diag::new("FDG0003", sp, msg);
        if let Some(f) = fix {
            d = d.fix(sp.s, sp.e, f);
        }
        self.out.push(d);
    }

    fn at(&mut self, i: usize) {
        let Some(w) = self.name(i).map(str::to_string) else {
            // `<-c` and `c <- x`
            if self.p(i, "<") && self.p(i + 1, "-") && self.e(i) == self.s(i + 1) {
                let prefix = i == 0 || self.t[i].nl || self.p(i - 1, "=") || self.p(i - 1, "(") || self.p(i - 1, ",");
                if prefix {
                    if let Some(c) = self.name(i + 2).map(str::to_string) {
                        self.say(i, i + 2, "a value is taken from a channel with receive(c)", Some(format!("receive({c})")));
                    }
                } else if i > 0 && self.t[i - 1].nl && self.name(i - 1).is_some() {
                    let c = self.name(i - 1).unwrap().to_string();
                    let mut end = i + 2;
                    while self.same(end + 1) {
                        end += 1;
                    }
                    let x = self.text(self.s(i + 2), self.e(end)).to_string();
                    self.say(i - 1, end, "a value is sent with send(c, x)", Some(format!("send({c}, {x})")));
                }
            }
            return;
        };
        let start = i == 0 || self.t[i].nl;
        let method = i >= 2 && self.p(i - 1, ".") && self.p(i + 1, "(");
        match w.as_str() {
            "async" if self.p(i + 1, "fn") && self.same(i + 1) => {
                self.say(i, i, "there is no `async`: any function runs on its own with spawn f(x)", None);
                let sp = self.t[i].sp;
                let d = self.out.pop().unwrap();
                self.out.push(d.fix(sp.s, self.s(i + 1), ""));
            }
            "await" if self.same(i + 1) && self.name(i + 1).is_some() && (i == 0 || !self.p(i - 1, ".")) => {
                let t = self.name(i + 1).unwrap().to_string();
                self.say(i, i + 1, "a task is awaited with wait(t)", Some(format!("wait({t})")));
            }
            "await" if i >= 2 && self.p(i - 1, ".") && self.name(i - 2).is_some() => {
                let t = self.name(i - 2).unwrap().to_string();
                self.say(i - 2, i, "a task is awaited with wait(t)", Some(format!("wait({t})")));
            }
            "join" if method && self.p(i + 2, ")") && self.name(i - 2).is_some() => {
                let t = self.name(i - 2).unwrap().to_string();
                let end = self.unwrap(i + 2);
                self.say(i - 2, end, "the result of a task is wait(t)", Some(format!("wait({t})")));
            }
            "Promise" if self.p(i + 1, ".") && self.id(i + 2, "all") && self.p(i + 3, "(") => {
                let Some((a, c)) = self.args(i + 3) else { return };
                let fix = (a.len() == 1).then(|| format!("map({}, t => wait(t))", a[0]));
                self.say(i, c, "the results of tasks are map(ts, t => wait(t))", fix);
            }
            "go" if start && self.same(i + 1) && self.name(i + 1).is_some() => {
                self.say(i, i, "a function runs on its own with spawn f(x)", Some("spawn".into()));
            }
            "thread" | "std" | "tokio" if self.p(i + 1, "::") => {
                // thread::spawn(|| f(x)), std::thread::spawn(move || f(x)), tokio::spawn(f(x))
                let mut j = i;
                while self.p(j + 1, "::") && self.name(j + 2).is_some() {
                    j += 2;
                }
                if !self.id(j, "spawn") || !self.p(j + 1, "(") {
                    return;
                }
                let Some(c) = self.close(j + 1) else { return };
                let mut k = j + 2;
                if self.id(k, "move") {
                    k += 1;
                }
                let body = if self.p(k, "||") { k + 1 } else { k };
                let call = self.text(self.s(body), self.s(c)).to_string();
                let end = self.unwrap(c);
                let fix = (body < c && !call.starts_with('{')).then(|| format!("spawn {call}"));
                self.say(i, end, "a function runs on its own with spawn f(x)", fix);
            }
            "AtomicI64" | "AtomicU64" | "AtomicI32" | "AtomicUsize" | "AtomicIsize" | "Mutex" | "RwLock" if self.p(i + 1, "::") && self.id(i + 2, "new") => {
                let to = if w.starts_with("Atomic") { "atomic" } else { "mutex" };
                let how = if to == "atomic" { "an atomic counter is atomic(0)" } else { "a value shared by tasks is mutex(value), used in lock m as s { ... }" };
                self.say(i, i + 2, how, Some(to.into()));
            }
            "fetch_add" | "fetch_sub" | "load" | "store" | "compare_exchange" if method && self.name(i - 2).is_some() => {
                let a = self.name(i - 2).unwrap().to_string();
                let Some((args, c)) = self.args(i + 1) else { return };
                let end = self.unwrap(c);
                let fix = match (w.as_str(), args.len()) {
                    ("fetch_add", 1 | 2) => Some(format!("atomic_add({a}, {})", args[0])),
                    ("fetch_sub", 1 | 2) => Some(format!("atomic_add({a}, -({}))", args[0])),
                    ("load", 0 | 1) => Some(format!("atomic_get({a})")),
                    ("store", 1 | 2) => Some(format!("atomic_set({a}, {})", args[0])),
                    ("compare_exchange", 2..=4) => Some(format!("atomic_cas({a}, {}, {})", args[0], args[1])),
                    _ => None,
                };
                self.say(i - 2, end, "an atomic is used with atomic_add, atomic_get, atomic_set and atomic_cas", fix);
            }
            "make" if self.p(i + 1, "(") && self.id(i + 2, "chan") => {
                let Some((a, c)) = self.args(i + 1) else { return };
                let t = a[0].trim_start_matches("chan").trim().to_string();
                let n = a.get(1).cloned().unwrap_or("1".into());
                // c := make(chan int, 10)
                if i >= 3 && self.p(i - 1, "=") && self.p(i - 2, ":") && self.name(i - 3).is_some() && self.t[i - 3].nl {
                    let v = self.name(i - 3).unwrap().to_string();
                    self.say(i - 3, c, "a channel is made with channel(n)", Some(format!("let {v}: chan[{t}] = channel({n})")));
                } else {
                    self.say(i, c, format!("a channel is made with channel(n): let c: chan[{t}] = channel({n})"), None);
                }
            }
            "mpsc" | "sync_channel" | "crossbeam" => {
                let end = if self.p(i + 1, "::") { i + 2 } else { i };
                self.say(i, end.min(self.t.len() - 1), "a channel is made with channel(n): let c: chan[int] = channel(10), the same value for senders and receivers", None);
            }
            "chan" if self.same(i + 1) && self.name(i + 1).is_some() && !self.p(i + 1, "[") => {
                let t = self.name(i + 1).unwrap().to_string();
                self.say(i, i + 1, "the type of a channel is chan[T]", Some(format!("chan[{t}]")));
            }
            "JoinHandle" | "Promise" | "Task" | "Sender" | "Receiver" | "SyncSender" | "Future" if self.p(i + 1, "<") && self.name(i + 2).is_some() && self.p(i + 3, ">") => {
                let t = self.name(i + 2).unwrap().to_string();
                let to = if matches!(w.as_str(), "Sender" | "Receiver" | "SyncSender") { "chan" } else { "task" };
                self.say(i, i + 3, format!("this type is written {to}[T]"), Some(format!("{to}[{t}]")));
            }
            "lock" | "Lock" if method && self.name(i - 2).is_some() && self.p(i + 2, ")") => {
                let m = self.name(i - 2).unwrap().to_string();
                let end = self.unwrap(i + 2);
                self.say(i - 2, end, format!("the value of a mutex is used in a block: lock {m} as s {{ ... }}"), None);
            }
            "recv" | "try_recv" if method && self.name(i - 2).is_some() && self.p(i + 2, ")") => {
                let c = self.name(i - 2).unwrap().to_string();
                let end = self.unwrap(i + 2);
                let fix = (w == "recv").then(|| format!("receive({c})"));
                self.say(i - 2, end, "a value is taken from a channel with receive(c)", fix);
            }
            "send" if method && self.name(i - 2).is_some() => {
                let c = self.name(i - 2).unwrap().to_string();
                let Some((a, e)) = self.args(i + 1) else { return };
                let end = self.unwrap(e);
                let fix = (a.len() == 1).then(|| format!("send({c}, {})", a[0]));
                self.say(i - 2, end, "a value is sent with send(c, x)", fix);
            }
            "par_iter" | "into_par_iter" | "par_iter_mut" | "par_chunks" if method => {
                self.say(i, i, "items are spread over the cores with parallel for x in xs { ... }", None);
            }
            "select" if start && self.p(i + 1, "{") => {
                self.say(i, i, "there is no select: give each receiver its own channel, or send an enum on one channel", None);
            }
            "sync" if self.p(i + 1, ".") && matches!(self.name(i + 2), Some("WaitGroup" | "Mutex" | "RWMutex")) => {
                let msg = if self.id(i + 2, "WaitGroup") { "there is no WaitGroup: keep the tasks of spawn and wait for each" } else { "a value shared by tasks is mutex(value), used in lock m as s { ... }" };
                self.say(i, i + 2, msg, None);
            }
            _ => {}
        }
    }
}

/// The habits in tokens `t` of source `src`.
pub fn habits(t: &[Tok], src: &str) -> Vec<Diag> {
    let mut s = Scan { t, src, out: vec![] };
    for i in 0..t.len() {
        s.at(i);
    }
    s.out
}
