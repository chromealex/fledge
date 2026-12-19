//! `fledge test --coverage`: which lines ran (spec/tools.md). Each statement of the checked program gets a call
//! of the runtime's atomic add on a counter of its own in front; nothing else in the compiler or the runtime knows
//! about it, and programs that are not measured are not changed.
use crate::ast::*;
use crate::diag::{esc, Span};
use crate::lint::{walk, Node};
use crate::modules::Files;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};

pub struct Cover {
    /// offset of a statement -> its counter
    at: HashMap<usize, usize>,
    /// as long as the process: threads of the program may still count
    counts: &'static [AtomicI64],
    funcs: Vec<(String, Span, Option<usize>)>,
    /// statements that count: those of compiled code, and those of functions that nothing uses
    used: HashSet<usize>,
    /// the statement that the function in work was made from: `parallel for` counts where it stands, not once per part
    made_of: usize,
}

/// The statements a function is written with, by offset.
fn written(body: &[Stmt]) -> Vec<usize> {
    let mut v = vec![];
    walk(body, &mut |n| match n {
        Node::Stmt(s) => {
            v.push(s.sp.s);
            if let SK::Match(m) = &s.k {
                v.extend(values(m));
            }
        }
        Node::Expr(Expr { k: EK::Match(m), .. }) => v.extend(values(m)),
        _ => {}
    });
    v
}
/// `1 => "one"`: an arm of a match that gives a value counts as a statement.
fn values(m: &Match) -> impl Iterator<Item = usize> + '_ {
    m.arms.iter().filter(|a| a.value.is_some()).map(|a| a.sp.s)
}

impl Cover {
    /// Put the counters into `p`, the checked program of `files`.
    pub fn new(files: &Files, p: &mut Prog) -> Cover {
        let (mut at, mut funcs, mut groups) = (HashMap::new(), vec![], vec![]);
        for (k, f) in files.all.iter().enumerate().filter(|(k, f)| !f.std && files.derived != Some(*k)) {
            let (raw, _, _) = files.parse(f);
            for g in raw.funcs.iter().chain(raw.gfuncs.iter().map(|g| &g.1)).filter(|g| !g.is_test && g.ext.is_none()) {
                // shaders run on the GPU
                if raw.attrs.iter().any(|a| a.on.s == g.sp.s) {
                    continue;
                }
                let v = written(&g.body);
                for s in &v {
                    let n = at.len();
                    at.entry(*s).or_insert(n);
                }
                let name = if k == 0 { g.name.clone() } else { format!("{}.{}", f.path.trim_start_matches("./"), g.name) };
                funcs.push((name, g.sp, g.body.first().and_then(|s| at.get(&s.sp.s).copied())));
                groups.push((g.sp.s, v));
            }
        }
        let counts: &'static [AtomicI64] = Box::leak((0..at.len()).map(|_| AtomicI64::new(0)).collect());
        let mut c = Cover { at, counts, funcs, used: HashSet::new(), made_of: usize::MAX };
        for f in p.funcs.iter_mut().filter(|f| f.ext.is_none()) {
            c.made_of = f.sp.s;
            c.block(&mut f.body, usize::MAX);
        }
        // what an `if` on target.os left out is not there to run; a function that nothing uses is
        let there: HashSet<usize> = p.funcs.iter().map(|f| f.sp.s).collect();
        for (s, v) in groups {
            if !there.contains(&s) {
                c.used.extend(v);
            }
        }
        c
    }

    fn count(&mut self, s: usize, sp: Span) -> Option<Stmt> {
        let c = &self.counts[*self.at.get(&s)?];
        self.used.insert(s);
        let e = |k: EK, ty: Ty| Expr { k, sp, rg: ty.rg(), ty, paren: false, height: 1 };
        let args = vec![e(EK::Int(op::ATOMIC_ADD), Ty::Int), e(EK::Int(c as *const AtomicI64 as usize as i128), Ty::Long), e(EK::Int(1), Ty::Long)];
        Some(Stmt { k: SK::Expr(e(EK::Call("conc".into(), sp, args, Callee::Builtin(B::Conc)), Ty::Long)), sp })
    }

    /// `outer`: the statement around, which the checker may have made into several with the same place.
    fn block(&mut self, b: &mut Vec<Stmt>, outer: usize) {
        let mut last = outer;
        for mut s in std::mem::take(b) {
            let at = s.sp.s;
            if at != last && at != self.made_of {
                b.extend(self.count(at, s.sp));
                last = at;
            }
            match &mut s.k {
                SK::If(_, x, y) => {
                    self.block(x, at);
                    self.block(y, at);
                }
                SK::While(_, x) | SK::For(.., x, _) | SK::Each(.., x, _) => self.block(x, at),
                SK::Match(m) => self.arms(m, at),
                SK::Let(.., e, _) | SK::Assign(_, _, e) | SK::Return(Some(e)) => {
                    if let EK::Match(m) = &mut e.k {
                        self.arms(m, at);
                    }
                }
                _ => {}
            }
            b.push(s);
        }
    }
    fn arms(&mut self, m: &mut Match, at: usize) {
        for a in &mut m.arms {
            self.block(&mut a.body, at);
            if a.value.is_some() && a.sp.s != at {
                if let Some(c) = self.count(a.sp.s, a.sp) {
                    a.body.insert(0, c);
                }
            }
        }
    }

    /// For each file with code: its number, and for each line the largest and the smallest count of its statements.
    fn lines(&self, files: &Files) -> BTreeMap<usize, BTreeMap<usize, (i64, i64)>> {
        let mut all: BTreeMap<usize, BTreeMap<usize, (i64, i64)>> = BTreeMap::new();
        for s in &self.used {
            let n = self.counts[self.at[s]].load(Ordering::SeqCst);
            let k = files.at(*s);
            let line = files.src[files.all[k].base..*s].matches('\n').count() + 1;
            let e = all.entry(k).or_default().entry(line).or_insert((n, n));
            *e = (e.0.max(n), e.1.min(n));
        }
        all
    }

    /// `,"coverage":{...}` for the report of `fledge test`.
    pub fn json(&self, files: &Files) -> String {
        let (mut all, mut hit, mut list) = (0, 0, vec![]);
        for (k, lines) in self.lines(files) {
            let ran = lines.values().filter(|c| c.0 > 0).count();
            all += lines.len();
            hit += ran;
            let part = |name: &str, f: &dyn Fn(&(i64, i64)) -> bool| {
                let r = ranges(&lines, f);
                if r.is_empty() { String::new() } else { format!(",\"{name}\":[{}]", r.iter().map(|x| esc(x)).collect::<Vec<_>>().join(",")) }
            };
            let (missed, partly) = (part("missed", &|c| c.0 == 0), part("partly", &|c| c.0 > 0 && c.1 == 0));
            list.push(format!("{{\"file\":{},\"lines\":{},\"hit\":{ran}{missed}{partly}}}", esc(&files.all[k].shown), lines.len()));
        }
        format!(",\"coverage\":{{\"lines\":{all},\"hit\":{hit},\"files\":[{}]}}", list.join(","))
    }

    /// A table for people.
    pub fn text(&self, files: &Files) -> String {
        let (mut all, mut hit, mut out) = (0, 0, String::new());
        let percent = |h: usize, n: usize| if n == 0 { 100.0 } else { h as f64 * 100.0 / n as f64 };
        for (k, lines) in self.lines(files) {
            let ran = lines.values().filter(|c| c.0 > 0).count();
            all += lines.len();
            hit += ran;
            let missed = ranges(&lines, &|c| c.0 == 0).join(" ");
            out += &format!("{:5.1}%  {ran}/{}  {}{}{missed}\n", percent(ran, lines.len()), lines.len(), files.all[k].shown, if missed.is_empty() { "" } else { "  missed: " });
        }
        out + &format!("{:5.1}%  {hit}/{all}  all\n", percent(hit, all))
    }

    /// The LCOV trace format, which genhtml, Codecov, Coveralls and editors read.
    pub fn lcov(&self, files: &Files) -> String {
        let mut out = String::new();
        for (k, lines) in self.lines(files) {
            let f = &files.all[k];
            let path = std::fs::canonicalize(&f.shown).map_or(f.shown.clone(), |p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            out += &format!("TN:\nSF:{path}\n");
            let mine: Vec<_> = self.funcs.iter().filter(|g| files.at(g.1.s) == k).collect();
            let runs = |g: &Option<usize>| g.map_or(0, |i| self.counts[i].load(Ordering::SeqCst));
            mine.iter().for_each(|g| out += &format!("FN:{},{}\n", g.1.line - f.line, g.0));
            mine.iter().for_each(|g| out += &format!("FNDA:{},{}\n", runs(&g.2), g.0));
            out += &format!("FNF:{}\nFNH:{}\n", mine.len(), mine.iter().filter(|g| runs(&g.2) > 0).count());
            lines.iter().for_each(|(l, c)| out += &format!("DA:{l},{}\n", c.0));
            out += &format!("LF:{}\nLH:{}\nend_of_record\n", lines.len(), lines.values().filter(|c| c.0 > 0).count());
        }
        out
    }
}

/// The lines that fit, as "3-5" and "9"; lines without code between them do not end a range.
fn ranges(lines: &BTreeMap<usize, (i64, i64)>, fits: &dyn Fn(&(i64, i64)) -> bool) -> Vec<String> {
    let (mut v, mut open): (Vec<(usize, usize)>, bool) = (vec![], false);
    for (l, c) in lines {
        match (fits(c), open) {
            (true, true) => v.last_mut().unwrap().1 = *l,
            (true, false) => v.push((*l, *l)),
            _ => {}
        }
        open = fits(c);
    }
    v.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect()
}
