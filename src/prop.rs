//! Property tests (spec/modules/prop.md): a test that draws values with `prop` runs many times, each time with
//! other random choices. When a case fails, its row of choices (std/prop.c) is made shorter and smaller for as
//! long as the test still fails the same way, so the values it shows are a small counterexample.
//! The JIT and the interpreter both run tests through this; it sees a test only as a call that may fail.
use std::ffi::{c_char, CStr};

#[allow(clashing_extern_declarations)] // interp.rs declares them with its types
extern "C" {
    fn fledge_prop_start(seed: u64, size: i64, replay: *const u64, n: i64);
    fn fledge_prop_stop();
    fn fledge_prop_used(out: *mut *const u64) -> i64;
    fn fledge_prop_notes() -> *const c_char;
    fn fledge_prop_wanted() -> i64;
    fn fledge_prop_rejected() -> i32;
    fn tn_quiet(on: i32);
    fn tn_tasks_over() -> i32;
    fn tn_mark() -> *mut u8;
    fn tn_release(m: *mut u8);
    fn tn_del_close(i: i64);
}

/// `fledge test --seed N --cases N`
#[derive(Clone, Copy, Default)]
pub struct Opts {
    pub seed: Option<u64>,
    pub cases: Option<i64>,
}

/// What a test gave: its error as JSON, if it failed, and more fields for its line of the report.
pub struct Outcome {
    pub err: Option<String>,
    pub extra: String,
}

/// Cases per test without `prop.cases` or `--cases`.
pub const CASES: i64 = 100;
/// Runs of a failing test while shrinking.
const SHRINK_RUNS: usize = 2000;

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A seed for this run of `fledge test`: short, so that it is easy to pass back with --seed.
pub fn new_seed() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    mix(t ^ (std::process::id() as u64) << 32) % 1_000_000_000
}

/// The code and place of an error: shrinking keeps only cases that fail the same way.
fn kind(e: &str) -> String {
    let field = |k: &str| e.find(k).map(|i| e[i..].split([',', '}']).next().unwrap_or("").to_string()).unwrap_or_default();
    format!("{}{}{}", field("\"code\":"), field("\"file\":"), field("\"at\":"))
}

struct Runner<'a> {
    run: &'a mut dyn FnMut() -> *const c_char,
    size: i64,
    runs: usize,
}
impl Runner<'_> {
    /// One run of the test; its error, if any.
    fn once(&mut self) -> Option<String> {
        let r = (self.run)();
        let err = (!r.is_null()).then(|| unsafe { CStr::from_ptr(r) }.to_string_lossy().into_owned());
        if err.is_some() {
            // the next run sets the globals again, which its tasks may still read
            unsafe { tn_tasks_over() };
        }
        err
    }
    /// The choices of the last run.
    fn used() -> Vec<u64> {
        let mut p = std::ptr::null();
        let n = unsafe { fledge_prop_used(&mut p) };
        if n == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(p, n as usize) }.to_vec() }
    }
    /// A quiet run with these choices: the choices it used and its error, if it failed as `want`.
    fn replay(&mut self, choices: &[u64], want: &str) -> Option<(Vec<u64>, String)> {
        self.runs += 1;
        let m = unsafe { tn_mark() };
        unsafe { fledge_prop_start(0, self.size, choices.as_ptr(), choices.len() as i64) };
        let r = self.once();
        let used = Self::used();
        unsafe { free(m) };
        let e = r?;
        (unsafe { fledge_prop_rejected() } == 0 && kind(&e) == want).then_some((used, e))
    }
    /// Shorter, else smaller at the first difference.
    fn simpler(a: &[u64], b: &[u64]) -> bool {
        (a.len(), a) < (b.len(), b)
    }
    /// Try `c`; keep it in `best` if it fails the same way and is simpler.
    fn attempt(&mut self, c: &[u64], best: &mut Vec<u64>, want: &str) -> bool {
        if self.runs >= SHRINK_RUNS {
            return false;
        }
        match self.replay(c, want) {
            Some((used, _)) if Self::simpler(&used, best) => {
                *best = used;
                true
            }
            _ => false,
        }
    }
    /// The simplest row of choices found that still fails as `want`.
    fn shrink(&mut self, mut best: Vec<u64>, want: &str) -> (Vec<u64>, usize) {
        let mut steps = 0;
        loop {
            let before = best.clone();
            // leave out blocks of choices: an item of an array with its "one more" choice, a variant's values
            for k in [8, 6, 5, 4, 3, 2, 1] {
                let mut i = best.len().saturating_sub(k);
                loop {
                    if i + k <= best.len() {
                        let c: Vec<u64> = best[..i].iter().chain(&best[i + k..]).copied().collect();
                        if self.attempt(&c, &mut best, want) {
                            steps += 1;
                        }
                    }
                    if i == 0 {
                        break;
                    }
                    i -= 1;
                }
            }
            // set blocks to 0
            for k in [8, 4, 2, 1] {
                let mut i = 0;
                while i + k <= best.len() {
                    if best[i..i + k].iter().any(|&x| x > 0) {
                        let mut c = best.clone();
                        c[i..i + k].iter_mut().for_each(|x| *x = 0);
                        if self.attempt(&c, &mut best, want) {
                            steps += 1;
                        }
                    }
                    i += 1;
                }
            }
            // each choice as small as it can be, by halves
            let mut i = 0;
            while i < best.len() {
                let (n, mut lo, mut hi) = (best.len(), 0, best[i]);
                if hi > 0 {
                    let mut c = best.clone();
                    c[i] = 0;
                    if self.attempt(&c, &mut best, want) {
                        steps += 1;
                        hi = 0;
                    }
                }
                while lo + 1 < hi && i < best.len() && best.len() == n {
                    let mid = lo + (hi - lo) / 2;
                    let mut c = best.clone();
                    c[i] = mid;
                    if self.attempt(&c, &mut best, want) {
                        steps += 1;
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                i += 1;
            }
            // choices of the same value at once, for values that must stay equal: [5, 5] to [0, 0]
            let mut vals: Vec<u64> = best.iter().copied().filter(|&x| x > 0).collect();
            vals.sort_unstable();
            vals.dedup_by(|a, b| a == b);
            for v in vals.into_iter().rev() {
                if best.iter().filter(|&&x| x == v).count() < 2 {
                    continue;
                }
                let (n, mut lo, mut hi) = (best.len(), 0, v);
                // the first try is 0
                let mut mid = 0;
                while best.len() == n && best.contains(&hi) {
                    let c: Vec<u64> = best.iter().map(|&x| if x == hi { mid } else { x }).collect();
                    if self.attempt(&c, &mut best, want) {
                        steps += 1;
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                    if lo + 1 >= hi {
                        break;
                    }
                    mid = lo + (hi - lo) / 2;
                }
            }
            // one choice smaller and the next one as large as it can be: from an edge value to the class before it
            for i in 0..best.len().saturating_sub(1) {
                if i + 1 < best.len() && best[i] > 0 {
                    let mut c = best.clone();
                    c[i] -= 1;
                    c[i + 1] = u64::MAX;
                    if self.attempt(&c, &mut best, want) {
                        steps += 1;
                    }
                }
            }
            // two neighbours in order: sorts the items of an array where only their set matters
            for i in 0..best.len().saturating_sub(1) {
                if i + 1 < best.len() && best[i] > best[i + 1] {
                    let mut c = best.clone();
                    c.swap(i, i + 1);
                    if self.attempt(&c, &mut best, want) {
                        steps += 1;
                    }
                }
            }
            if best == before || self.runs >= SHRINK_RUNS {
                return (best, steps);
            }
        }
    }
}

/// Runs a test once; if it draws values with `prop`, runs it as a property test.
/// Frees what a case made, and the lists of its deleted structs (src/delete.rs)
unsafe fn free(m: *mut u8) {
    tn_release(m);
    tn_del_close(-1);
}
pub fn test(run: &mut dyn FnMut() -> *const c_char, o: Opts, list_all: bool) -> Outcome {
    let base = o.seed.unwrap_or_else(new_seed);
    let seed = |k: i64| mix(base ^ mix(k as u64));
    let mut r = Runner { run, size: 0, runs: 0 };
    let m = unsafe { tn_mark() };
    unsafe { fledge_prop_start(seed(0), 0, std::ptr::null(), 0) };
    let mut err = r.once();
    let first = Runner::used();
    if first.is_empty() && unsafe { fledge_prop_rejected() } == 0 {
        unsafe { fledge_prop_stop() };
        return Outcome { err, extra: String::new() };
    }
    let cases = match unsafe { fledge_prop_wanted() } {
        0 => o.cases.unwrap_or(CASES),
        n => n,
    }
    .max(1);
    let (mut passed, mut dropped, mut k) = (0i64, 0i64, 0i64);
    let mut choices = first;
    loop {
        if unsafe { fledge_prop_rejected() } != 0 {
            dropped += 1;
        } else if err.is_some() {
            break;
        } else {
            passed += 1;
        }
        if passed >= cases {
            break;
        }
        if dropped > 10 * cases + 100 {
            unsafe { fledge_prop_stop() };
            let e = format!("{{\"code\":\"FDG1008\",\"message\":\"prop.assume dropped {dropped} cases and kept {passed}; draw values that fit instead of dropping them\"}}");
            return Outcome { err: Some(e), extra: format!(",\"seed\":{base}") };
        }
        k += 1;
        r.size = (k * 100 / cases).min(100);
        unsafe { free(m) };
        unsafe { tn_quiet(1) };
        unsafe { fledge_prop_start(seed(k), r.size, std::ptr::null(), 0) };
        err = r.once();
        choices = Runner::used();
        unsafe { tn_quiet(0) };
    }
    let Some(e) = err else {
        unsafe { free(m) };
        unsafe { fledge_prop_stop() };
        let extra = if list_all { format!(",\"cases\":{passed}") } else { String::new() };
        return Outcome { err: None, extra };
    };
    unsafe { free(m) };
    // shrink quietly, then run the simplest case once more with its output
    let want = kind(&e);
    unsafe { tn_quiet(1) };
    let (best, steps) = r.shrink(choices, &want);
    unsafe { tn_quiet(0) };
    unsafe { fledge_prop_start(0, r.size, best.as_ptr(), best.len() as i64) };
    let e = r.once().unwrap_or(e);
    let notes = unsafe { CStr::from_ptr(fledge_prop_notes()) }.to_string_lossy().into_owned();
    unsafe { fledge_prop_stop() };
    Outcome { err: Some(e), extra: format!(",\"seed\":{base},\"case\":{},\"shrinks\":{steps},\"input\":[{notes}]", k + 1) }
}
