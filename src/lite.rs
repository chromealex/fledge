//! `fledge run --interpret FILE` in a program of its own, `fledge-interp`: the front end, the interpreter and the
//! runtime, without the compilers. A process of `fledge` holds pages of Cranelift and the C backend that an
//! interpreted script never uses.
//!
//! Users only know `fledge`: it looks for `fledge-interp` beside itself or in ../libexec and becomes it (exec, so the
//! process, its files and its signals stay the same). Without that file, or with one of another build, `fledge` runs
//! the script itself, with the same result. On Windows a process cannot become another, and two would take more
//! memory than one, so there `fledge` always runs the script itself.
use crate::modules::Files;
use crate::{diag, interp};
use std::ffi::{CString, OsString};
use std::sync::atomic::Ordering;

/// Tells this build from others.
const ID: &str = fledge_build_id::ID;
/// Set for `fledge` when it is started again by a `fledge-interp` of another build.
const AGAIN: &str = "FLEDGE_NO_INTERP";

/// `fledge run --interpret FILE ARGS` with the few flags that matter to it.
pub struct Command {
    file: String,
    args: Vec<CString>,
    time: bool,
    trace: bool,
    /// see Files::contracts
    contracts: u8,
}

/// The command, if `args` is one that this file runs. All others, also wrong ones, are for main.rs.
pub fn command(args: &[OsString]) -> Option<Command> {
    if args.first()? != "run" {
        return None;
    }
    let mut c = Command { file: String::new(), args: vec![], time: false, trace: false, contracts: 2 };
    let (mut interpret, mut all, mut i) = (false, false, 1);
    loop {
        match args.get(i)?.to_str()? {
            "--interpret" if !interpret => interpret = true,
            "--time" if !c.time => c.time = true,
            "--trace" if !c.trace => c.trace = true,
            "--no-contracts" if c.contracts == 2 => c.contracts = 0,
            "--contracts=all" if !all => all = true,
            f if f.starts_with('-') || f.is_empty() => return None,
            f => {
                c.file = f.to_string();
                break;
            }
        }
        i += 1;
    }
    if !interpret || all && c.contracts == 0 {
        return None;
    }
    c.args = args[i + 1..].iter().map(|a| CString::new(os_bytes(a)).ok()).collect::<Option<_>>()?;
    Some(c)
}

/// The bytes of an argument: as they are on Unix, as UTF-8 on Windows (where the runtime expects UTF-8).
pub fn os_bytes(a: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    return std::os::unix::ffi::OsStrExt::as_bytes(a).to_vec();
    #[cfg(not(unix))]
    a.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
fn exec(file: &std::path::Path, args: impl Iterator<Item = OsString>, env: Option<&str>) {
    use std::os::unix::process::CommandExt;
    let mut c = std::process::Command::new(file);
    c.args(args);
    if let Some(a) = std::env::args_os().next() {
        c.arg0(a); // the name that `ps` shows
    }
    if let Some(e) = env {
        c.env(e, "1");
    }
    let _ = c.exec(); // comes back only when it fails
}

/// Become `fledge-interp`, which gets the same arguments. Returns when that cannot be.
pub fn hand_over(args: &[OsString]) {
    if std::env::var_os(AGAIN).is_some() {
        unsafe { std::env::remove_var(AGAIN) }; // before any thread starts
        return;
    }
    #[cfg(unix)]
    {
        let Some(me) = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok()) else { return };
        let Some(dir) = me.parent() else { return };
        for f in [dir.join("fledge-interp"), dir.join("../libexec/fledge-interp")] {
            if f.is_file() {
                return exec(&f, [ID.into(), me.clone().into_os_string()].into_iter().chain(args.iter().cloned()), None);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = args;
}

/// The main function of `fledge-interp`: the arguments are ID, the path of `fledge`, and those of `fledge`.
pub fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let [id, _fledge, rest @ ..] = &args[..] {
        if id == ID {
            if let Some(c) = command(rest) {
                run(c)
            }
        }
        #[cfg(unix)]
        if id.len() == ID.len() {
            exec(std::path::Path::new(_fledge), rest.iter().cloned(), Some(AGAIN));
        }
    }
    eprintln!("fledge-interp is a part of fledge; run `fledge run --interpret FILE`");
    std::process::exit(2)
}

/// Runs the program; the same steps as for the other commands in main.rs.
pub fn run(c: Command) -> ! {
    if c.trace {
        crate::TRACE.store(true, Ordering::Relaxed);
    }
    crate::modules::TIME.store(c.time, Ordering::Relaxed);
    let t0 = std::time::Instant::now();
    let mut files = Files::read(&c.file, Default::default()).unwrap_or_else(|e| crate::die(e));
    files.contracts = c.contracts;
    files.lean = true;
    let fail = |files: &Files, e: &[diag::Diag]| -> ! {
        println!("{}", diag::report(files, e));
        crate::exit(1)
    };
    let mut prog = files.front().unwrap_or_else(|e| fail(&files, &e));
    let errs = files.certain(&prog);
    if !errs.is_empty() {
        fail(&files, &errs)
    }
    if c.time {
        eprintln!("check: {:.3} ms", t0.elapsed().as_secs_f64() * 1e3);
    }
    let warns = diag::warnings(&files);
    if !warns.is_empty() {
        eprintln!("{{\"ok\":true{warns}}}");
    }
    if !prog.native.js.is_empty() {
        let names: Vec<&str> = prog.native.js.iter().map(|j| j.0.as_str()).collect();
        let m = format!("this program links JavaScript ({}): build it with `fledge build --target wasm32-browser` and run the .mjs in a page or node", names.join(", "));
        println!("{{\"ok\":false,\"errors\":[{{\"code\":\"FDG0017\",\"message\":{}}}]}}", diag::esc(&m));
        crate::exit(1)
    }
    if !c.trace {
        crate::lift::direct_arguments(&mut prog);
        crate::own::text_updates(&mut prog);
    }
    interp::run(&prog, &c.args, c.time, None);
    crate::exit(0) // freeing the program would take longer
}
