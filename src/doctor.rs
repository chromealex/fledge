//! `fledge doctor`: what this machine has for Fledge and what is missing, with the way to get it. It only looks:
//! it writes, downloads and changes nothing, and shows no values of variables, and no user names or passwords of URLs.
use crate::diag::esc;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What only the `fledge` command knows (the library has no native builds).
pub struct Host {
    pub cache: Option<PathBuf>,
    pub wasi: Result<PathBuf, String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Is {
    Ok,
    /// something does not work without it
    Missing,
    /// only for what `fix` says
    Optional,
    /// found, but older than what Fledge supports; it may work
    Old,
}
struct Check {
    name: &'static str,
    is: Is,
    found: String,
    fix: String,
}

/// Where object files of release builds are kept, see `cache_dir` in main.rs; None when switched off.
pub fn cache_path() -> Option<PathBuf> {
    let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    match env("FLEDGE_CACHE") {
        Some(d) if d.as_os_str() == "off" => None,
        Some(d) => Some(d),
        None if cfg!(target_os = "macos") => Some(env("HOME")?.join("Library/Caches/fledge")),
        None if cfg!(windows) => Some(env("LOCALAPPDATA")?.join("fledge")),
        None => Some(env("XDG_CACHE_HOME").or_else(|| Some(env("HOME")?.join(".cache")))?.join("fledge")),
    }
}

/// Text to show: the home folder is `~`, and what looks like a credential is `***`.
fn mask(s: &str) -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    let s = if home.len() > 1 { s.replace(&home, "~") } else { s.to_string() };
    let mut out = String::new();
    for part in s.split_inclusive(|c: char| c.is_whitespace() || "\"'`,()<>".contains(c)) {
        out += &mask_word(part);
    }
    out
}
fn mask_word(w: &str) -> String {
    let mut w = w.to_string();
    // https://user:secret@host/path and https://host/path?token=secret
    if let Some(i) = w.find("://") {
        let end = w[i + 3..].find(['/', '?', '#']).map_or(w.len(), |e| i + 3 + e);
        if let Some(a) = w[i + 3..end].rfind('@') {
            w.replace_range(i + 3..i + 3 + a, "***");
        }
        if let Some(q) = w.find('?') {
            let tail = w.len() - w.trim_end_matches(|c: char| c.is_whitespace() || "\"'`,()<>".contains(c)).len();
            w.replace_range(q + 1..w.len() - tail, "***");
        }
    }
    const KEYS: [&str; 8] = ["ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "sk-", "xoxb-", "AKIA"];
    for k in KEYS {
        if let Some(i) = w.find(k).filter(|i| w.len() - i >= k.len() + 12 && !w[..*i].ends_with(|c: char| c.is_ascii_alphanumeric())) {
            let end = w[i..].find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-').map_or(w.len(), |e| i + e);
            w.replace_range(i..end, "***");
        }
    }
    w
}

fn which(name: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&name)).find(|p| p.is_file())
}
/// The first line a program prints, or None when it cannot run.
fn says(cmd: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string())
}
fn tool(names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| which(n).and_then(|p| Some(format!("{} ({})", p.display(), says(&p, &["--version"])?))))
}

/// Is this first line of `cc --version` of a GCC before 11 or a clang before 14, the oldest ones that are tested on
/// Linux (README.md)? Apple's clang has numbers of its own.
fn old(line: &str) -> bool {
    let major = |s: &str| s.trim_start().split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<u32>().ok());
    if let Some((who, v)) = line.split_once("clang version ") {
        return !who.contains("Apple") && major(v).is_some_and(|n| n < 14);
    }
    // cc (Ubuntu 9.4.0-1ubuntu1~20.04) 9.4.0; gcc (GCC) 8.5.0 20210514 (Red Hat 8.5.0-4)
    line.split_once(" (").and_then(|(_, r)| r.split_once(") ")).and_then(|(_, v)| major(v)).is_some_and(|n| n < 11)
}

fn checks(h: &Host) -> Vec<Check> {
    let mut v = vec![];
    fn push(v: &mut Vec<Check>, name: &'static str, found: Option<String>, none: Is, fix: &str) {
        v.push(match found {
            Some(found) => Check { name, is: Is::Ok, found, fix: String::new() },
            None => Check { name, is: none, found: String::new(), fix: fix.into() },
        })
    }
    let mut add = |name, found: Option<String>, none: Is, fix: &str| push(&mut v, name, found, none, fix);
    let commit = option_env!("FLEDGE_COMMIT").filter(|c| !c.is_empty()).map_or(String::new(), |c| format!(" ({c})"));
    let me = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok());
    let mut about = format!("fledge {}{commit}, {}-{}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    if let Some(m) = &me {
        about += &format!(", {}", m.display());
    }
    add("fledge", Some(about), Is::Ok, "");
    let on_path = which("fledge");
    let other = on_path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()).filter(|p| Some(p) != me.as_ref());
    match (&on_path, other) {
        (_, Some(o)) => add("path", None, Is::Optional, &format!("another fledge comes first in PATH: {}; scripts with `#!/usr/bin/env fledge` run that one", o.display())),
        (None, _) => add("path", None, Is::Optional, "no fledge in PATH; scripts with `#!/usr/bin/env fledge` need it there"),
        _ => add("path", Some("this fledge is the one in PATH".into()), Is::Ok, ""),
    }
    // without the command line tools, `cc`, `clang` and `git` of macOS only open a window that offers to install them
    let mac = cfg!(target_os = "macos");
    let xcode = if mac { says(Path::new("/usr/bin/xcode-select"), &["-p"]) } else { None };
    let usable = !mac || xcode.is_some();
    let ours = |names: &[&str]| if usable { tool(names) } else { None };
    let get = if mac { "run `xcode-select --install`" } else if cfg!(windows) { "install MinGW-w64 gcc and put it in PATH" } else { "install clang or gcc with your package manager" };
    add("c-compiler", ours(crate::CCS), Is::Missing, &format!("`fledge build` needs a C compiler: {get}; run and test work without"));
    let best: &[&str] = if cfg!(windows) { crate::CCS } else { &["clang", "gcc", "cc"] };
    add("release-compiler", ours(best), Is::Missing, &format!("`fledge build --release` needs clang or gcc: {get}"));
    if cfg!(target_os = "linux") {
        for c in v.iter_mut().filter(|c| c.name.ends_with("-compiler") && c.is == Is::Ok) {
            // `found` is PATH (first line of --version)
            let Some((path, line)) = c.found.split_once(" (") else { continue };
            if old(line.strip_suffix(')').unwrap_or(line)) {
                let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
                c.fix = format!("older than GCC 11 and clang 14, the oldest that Fledge supports: install a newer gcc or clang with your package manager, so that `{name}` is the newer one");
                c.is = Is::Old;
            }
        }
    }
    let mut add = |name, found: Option<String>, none: Is, fix: &str| push(&mut v, name, found, none, fix);
    if mac {
        add("macos-sdk", xcode.as_ref().and_then(|_| says(Path::new("/usr/bin/xcrun"), &["--show-sdk-path"])), Is::Missing, "run `xcode-select --install`");
        add("metal", xcode.as_ref().and_then(|_| says(Path::new("/usr/bin/xcrun"), &["-f", "metal"])), Is::Optional, "only to compile the output of `fledge shader --target msl` ahead of time: install Xcode");
    }
    add("wasi-sdk", h.wasi.as_ref().ok().map(|p| p.display().to_string()), Is::Optional, "only for `fledge build --target wasm32-wasi` or `wasm32-browser`: unpack a release of https://github.com/WebAssembly/wasi-sdk in /opt/wasi-sdk, or set WASI_SDK_PATH");
    add("debugger", if usable { crate::dap::lldb_dap() } else { None }, Is::Optional, "only for `fledge dap` (debugging in an editor): install lldb-dap (Xcode on macOS, the lldb package elsewhere)");
    add("git", ours(&["git"]), Is::Optional, "only for packages (`fledge add`, `fledge fetch`): install git");
    match &h.cache {
        None => add("cache", Some("off (FLEDGE_CACHE)".into()), Is::Ok, ""),
        Some(d) => match std::fs::metadata(d) {
            Ok(m) if m.is_dir() && !m.permissions().readonly() => {
                let (mut n, mut size) = (0, 0);
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    if let Ok(m) = e.metadata() {
                        (n, size) = (n + 1, size + m.len());
                    }
                }
                add("cache", Some(format!("{}: {n} files, {:.1} MB", d.display(), size as f64 / 1e6)), Is::Ok, "")
            }
            Ok(_) => add("cache", None, Is::Missing, &format!("{} is no folder that can be written; repair it, or set FLEDGE_CACHE to another one or to off", d.display())),
            Err(_) => add("cache", Some(format!("{}: not there yet; the first build makes it", d.display())), Is::Ok, ""),
        },
    }
    package(&mut add);
    let mut set: Vec<String> = std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()).filter(|k| k.starts_with("FLEDGE_")).collect();
    set.sort();
    add("variables", Some(if set.is_empty() { "no FLEDGE_* variable is set".into() } else { format!("set: {}", set.join(", ")) }), Is::Ok, "");
    v
}

/// The fledge.toml of this folder or one above, and whether its packages are here. Nothing is fetched.
fn package(add: &mut dyn FnMut(&'static str, Option<String>, Is, &str)) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let Some(root) = cwd.ancestors().find(|d| d.join("fledge.toml").is_file()) else {
        return add("package", Some("no fledge.toml here; only packages need one".into()), Is::Ok, "");
    };
    let read = |f: &str| std::fs::read_to_string(root.join(f)).map_err(|e| format!("cannot read {f}: {e}"));
    let m = match read("fledge.toml").and_then(|t| crate::pkg::parse_manifest(&t, "fledge.toml")) {
        Ok(m) => m,
        Err(e) => return add("package", None, Is::Missing, &format!("repair fledge.toml: {e}")),
    };
    if root.join("fledge.lock").exists() {
        if let Err(e) = read("fledge.lock").and_then(|t| crate::pkg::parse_lock(&t)) {
            return add("package", None, Is::Missing, &format!("fledge.lock cannot be read ({e}); restore it, or delete it and run `fledge fetch`"));
        }
    }
    let p = crate::pkg::Packages::find(&cwd).unwrap_or_default();
    if p.missing.is_empty() {
        return add("package", Some(format!("{}: {} dependencies, all here", root.join("fledge.toml").display(), m.deps.len())), Is::Ok, "");
    }
    let mut why: Vec<String> = p.missing.iter().map(|(n, w)| format!("{n}: {w}")).collect();
    why.sort();
    add("package", None, Is::Missing, &why.join("; "))
}

pub fn cli(args: &[String], h: &Host) -> i32 {
    let text = match args {
        [] => false,
        [a] if a == "--text" => true,
        _ => crate::die("usage: fledge doctor [--text]".into()),
    };
    let all = checks(h);
    let ok = all.iter().all(|c| c.is != Is::Missing);
    let word = |c: &Check| match c.is {
        Is::Ok => "ok",
        Is::Missing => "missing",
        Is::Optional => "optional",
        Is::Old => "old",
    };
    if text {
        for c in &all {
            println!("{:<9} {:<17} {}", word(c), c.name, mask(&if c.is == Is::Old { format!("{}: {}", c.found, c.fix) } else { format!("{}{}", c.found, c.fix) }));
        }
    } else {
        let one = |c: &Check| {
            let part = |k: &str, t: &str| if t.is_empty() { String::new() } else { format!(",\"{k}\":{}", esc(&mask(t))) };
            format!("{{\"name\":\"{}\",\"status\":\"{}\"{}{}}}", c.name, word(c), part("found", &c.found), part("fix", &c.fix))
        };
        println!("{{\"ok\":{ok},\"checks\":[{}]}}", all.iter().map(one).collect::<Vec<_>>().join(","));
    }
    !ok as i32
}

#[cfg(test)]
mod tests {
    use super::{mask, old};
    #[test]
    fn old_compilers() {
        for l in ["cc (Ubuntu 9.4.0-1ubuntu1~20.04.2) 9.4.0", "gcc (GCC) 8.5.0 20210514 (Red Hat 8.5.0-4)", "gcc (Debian 10.2.1-6) 10.2.1 20210110", "Debian clang version 11.0.1-2", "clang version 13.0.0 (https://github.com/llvm/llvm-project 24c8eaec9467)"] {
            assert!(old(l), "{l}");
        }
        for l in ["cc (Ubuntu 11.4.0-1ubuntu1~22.04) 11.4.0", "gcc (GCC) 11.3.1 20220421 (Red Hat 11.3.1-2)", "gcc (Debian 12.2.0-14) 12.2.0", "Ubuntu clang version 14.0.0-1ubuntu1", "clang version 18.1.8", "Apple clang version 13.0.0 (clang-1300.0.29.3)", "some other compiler 3.1", ""] {
            assert!(!old(l), "{l}");
        }
    }
    #[test]
    fn secrets() {
        assert_eq!(mask("at https://ann:hunter2@git.example/x.git, or"), "at https://***@git.example/x.git, or");
        assert_eq!(mask("\"https://git.example/x?token=abc\""), "\"https://git.example/x?***\"");
        assert_eq!(mask("key ghp_0123456789abcdefgh in"), "key *** in");
        assert_eq!(mask("wasi-sdk-25.0-arm64-macos /opt/wasi-sdk"), "wasi-sdk-25.0-arm64-macos /opt/wasi-sdk");
        assert_eq!(mask("git@github.com:a/b.git"), "git@github.com:a/b.git");
    }
}
