//! Stack for expressions that are nested deeply, as in code that a program wrote: `a+a+...` with thousands of
//! terms is a tree of that height, and the later steps walk it recursively. The parser refuses what is taller
//! than `MAX`; from `TALL` on those steps run on a thread with a large stack. Nothing else changes: an ordinary
//! program costs one load of a flag per step.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The highest expression: the parser gives an error for more. The playground of the website has only the stack that a
/// browser gives to WebAssembly: in WebKit, `a&&a&&...` fails from 70 links on, `(a+(a+...` from 82 levels on and
/// `else if` from 173 on (more in the next run, less on a phone), in Chromium `a&&a&&...` from 440 on. The page turns
/// what still fails into a message (tools/site/play.js).
pub const MAX: usize = if cfg!(target_arch = "wasm32") { 50 } else { 10_000 };
/// The longest chain of `else if`.
pub const ELSE: usize = if cfg!(target_arch = "wasm32") { 85 } else { 10_000 };
/// The deepest nesting of brackets, blocks and types.
pub const NEST: usize = if cfg!(target_arch = "wasm32") { 50 } else { 200 };
/// What an error says about a limit: "more than 10000 links".
pub fn more(than: usize, what: &str) -> String {
    let here = if cfg!(target_arch = "wasm32") { format!(", the limit of this playground; the installed compiler takes {}", if what == "levels" { 200 } else { 10_000 }) } else { String::new() };
    format!("more than {than} {what}{here}")
}
/// For clang, which stops at 256 brackets inside of each other; gcc has no limit and does not know the flag.
pub const BRACKETS: &str = "-fbracket-depth=65536";
/// Up to this height every walk fits into 512 KB, the stack of a thread of a host program on macOS.
const TALL: usize = 32;
/// Ten times what `MAX` levels need. Only reserved: the system gives memory as far as the stack is used.
const STACK: usize = 512 << 20;

static SEEN: AtomicBool = AtomicBool::new(false);
thread_local! {
    static LARGE: Cell<bool> = const { Cell::new(false) };
}

/// There is an expression, or code inside of code, of this height; false if that is too much.
pub fn fits(height: usize) -> bool {
    if height > TALL {
        SEEN.store(true, Relaxed);
    }
    height <= MAX
}

/// Whether there is code that deep.
pub fn seen() -> bool {
    SEEN.load(Relaxed)
}

/// The stack for the threads that compile functions side by side.
pub fn stack() -> usize {
    if SEEN.load(Relaxed) { STACK } else { 8 << 20 }
}

/// Runs `f`, with a large stack if a tall expression was read and this thread has none yet.
pub fn deep<R>(f: impl FnOnce() -> R) -> R {
    if SEEN.load(Relaxed) { large(f) } else { f() }
}

/// Runs `f` with a large stack.
pub fn large<R>(f: impl FnOnce() -> R) -> R {
    if LARGE.get() {
        return f();
    }
    struct Moved<T>(T);
    // This thread does nothing until `f` is done, and the compiler keeps nothing in thread-local variables.
    unsafe impl<T> Send for Moved<T> {}
    let (mut job, mut out) = (Some(f), None);
    let both = Moved((&mut job, &mut out));
    let done = std::thread::scope(|s| {
        let run = move || {
            let both = both; // whole, not its parts, which are not Send
            LARGE.set(true);
            *both.0 .1 = both.0 .0.take().map(|f| f());
        };
        let t = std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, run).ok()?;
        t.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        Some(())
    });
    match (done, job) {
        // the system refuses a stack of this size: this one has to do
        (None, Some(f)) => f(),
        _ => out.expect("the thread has run"),
    }
}

/// A C compiler: it walks the code recursively too, so for deep code it gets the largest stack the system allows.
/// Windows has no such setting; there its own stack has to do.
pub fn cc(path: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(path);
    #[cfg(unix)]
    if SEEN.load(Relaxed) {
        use std::os::unix::process::CommandExt;
        extern "C" {
            fn getrlimit(what: i32, limit: *mut [u64; 2]) -> i32;
            fn setrlimit(what: i32, limit: *const [u64; 2]) -> i32;
        }
        const RLIMIT_STACK: i32 = 3; // on Linux, Android and Apple's systems
        let more = || {
            // SAFETY: the two calls only use `limit`, {soft, hard}; they may be called between fork and exec.
            // When they fail, the limit stays as it was.
            unsafe {
                let mut limit = [0u64; 2];
                if getrlimit(RLIMIT_STACK, &mut limit) == 0 && limit[0] < STACK as u64 {
                    limit[0] = limit[1].min(STACK as u64);
                    setrlimit(RLIMIT_STACK, &limit);
                }
            }
            Ok(())
        };
        // SAFETY: `more` allocates nothing and takes no lock
        unsafe { cmd.pre_exec(more) };
    }
    cmd
}
