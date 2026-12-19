//! `fledge dap`: a Debug Adapter Protocol server for editors (spec/debugging.md). It stands in front of
//! lldb-dap: a `launch` whose `program` is a .fdg file builds it with `fledge build -g` first, then lldb-dap
//! runs the binary with the formatters of editors/lldb/fledge.py loaded. Everything else passes through.
use crate::lsp::{obj, parse, read_msg, s, J};
use std::io::{BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// The lldb formatters, written next to the debug builds.
pub const FORMATTERS: &str = include_str!("../editors/lldb/fledge.py");

/// The lldb-dap to run: FLEDGE_LLDB_DAP, else the one of Xcode on macOS, else lldb-dap or lldb-vscode on the PATH.
pub(crate) fn lldb_dap() -> Option<String> {
    if let Some(p) = std::env::var_os("FLEDGE_LLDB_DAP").filter(|p| !p.is_empty()) {
        return Some(p.to_string_lossy().into_owned());
    }
    if cfg!(target_os = "macos") {
        if let Ok(o) = Command::new("xcrun").args(["-f", "lldb-dap"]).stderr(Stdio::null()).output() {
            let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !p.is_empty() {
                return Some(p);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    let mut names = vec!["lldb-dap".to_string(), "lldb-vscode".to_string()];
    for v in (14..=30).rev() {
        names.push(format!("lldb-dap-{v}"));
        names.push(format!("lldb-vscode-{v}"));
    }
    names.iter().find_map(|n| std::env::split_paths(&path).map(|d| d.join(n)).find(|p| p.is_file())).map(|p| p.to_string_lossy().into_owned())
}

fn frame(m: &J) -> Vec<u8> {
    let body = m.to_string();
    let mut o = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    o.extend(body.as_bytes());
    o
}

/// Where the binary and the formatters of a debug build of `file` go.
fn out_dir() -> std::path::PathBuf {
    let d = std::env::var_os("FLEDGE_DEBUG_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("fledge-debug-{}", std::process::id())));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Build `file` with `fledge build -g` (`--release -g` with `release`); the binary, or the error to show.
fn build(file: &str, release: bool, dir: &std::path::Path) -> Result<String, String> {
    let stem = std::path::Path::new(file).file_stem().map_or("program".into(), |s| s.to_string_lossy().into_owned());
    let out = dir.join(stem);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = Command::new(exe);
    c.arg("build").arg("-g");
    if release {
        c.arg("--release");
    }
    let o = c.arg(file).arg("-o").arg(&out).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        // the first error message of the JSON report, with its line
        let msg = parse(text.trim()).ok().and_then(|j| {
            let e = j.get("errors").arr().first()?.clone();
            let line = e.get("at").str().and_then(crate::diag::parse_at).map_or(String::new(), |a| format!(", line {}", a.line));
            let f = e.get("file").str().map_or(String::new(), |f| format!(" in {f}"));
            Some(format!("{}{f}{line}: {}", e.get("code").str().unwrap_or(""), e.get("message").str().unwrap_or("")))
        });
        return Err(format!("fledge build -g {file} failed: {}", msg.unwrap_or(text)));
    }
    Ok(out.to_string_lossy().into_owned())
}

/// Change a `launch` of a .fdg program into a launch of its debug build. Err: the message for the editor.
fn launch(m: &mut J, dir: &std::path::Path, py: &str) -> Result<(), String> {
    let J::Obj(top) = m else { return Ok(()) };
    let Some((_, J::Obj(args))) = top.iter_mut().find(|x| x.0 == "arguments") else { return Ok(()) };
    let get = |args: &Vec<(String, J)>, k: &str| args.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or(J::Null);
    let program = get(args, "program").str().unwrap_or("").to_string();
    if program.ends_with(".fdg") {
        let release = get(args, "release") == J::Bool(true);
        let bin = build(&program, release, dir)?;
        args.retain(|x| x.0 != "program");
        args.push(("program".into(), s(bin)));
    }
    // the formatters first, then the commands of the launch configuration
    let mut init = vec![s(format!("command script import {}", crate::diag::esc(py)))];
    init.extend(get(args, "initCommands").arr().iter().cloned());
    args.retain(|x| x.0 != "initCommands");
    args.push(("initCommands".into(), J::Arr(init)));
    Ok(())
}

/// `pathFormat` is optional in the protocol, with "path" as its default, but the lldb-dap of Xcode 26.6 refuses an
/// `initialize` without it.
fn initialize(m: &mut J) {
    let J::Obj(top) = m else { return };
    if let Some((_, J::Obj(args))) = top.iter_mut().find(|x| x.0 == "arguments") {
        if !args.iter().any(|x| x.0 == "pathFormat") {
            args.push(("pathFormat".into(), s("path")));
        }
    }
}

/// `fledge dap`: serve over standard input and output until the editor or lldb-dap ends.
pub fn serve() -> i32 {
    let Some(dap) = lldb_dap() else {
        eprintln!("fledge dap: lldb-dap is not installed; install Xcode (macOS) or LLVM's lldb-dap, or set FLEDGE_LLDB_DAP");
        return 2;
    };
    let mut child = match Command::new(&dap).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("fledge dap: cannot start {dap}: {e}");
            return 2;
        }
    };
    let dir = out_dir();
    let py = dir.join("fledge.py");
    let _ = std::fs::write(&py, FORMATTERS);
    let py = py.to_string_lossy().into_owned();
    let mut to_dap = child.stdin.take().unwrap();
    let mut from_dap = child.stdout.take().unwrap();
    let out = Arc::new(Mutex::new(std::io::stdout()));
    // lldb-dap to the editor, as it is
    let o2 = out.clone();
    let back = std::thread::spawn(move || {
        let mut buf = [0u8; 1 << 16];
        loop {
            match from_dap.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut o = o2.lock().unwrap();
                    if o.write_all(&buf[..n]).and_then(|_| o.flush()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let stdin = std::io::stdin();
    let mut r = BufReader::new(stdin.lock());
    while let Some(text) = read_msg(&mut r) {
        let mut m = match parse(&text) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if m.get("type").str() == Some("request") && m.get("command").str() == Some("initialize") {
            initialize(&mut m);
        }
        if m.get("type").str() == Some("request") && m.get("command").str() == Some("launch") {
            if let Err(e) = launch(&mut m, &dir, &py) {
                let reply = obj(vec![
                    ("seq", J::Num(0.0)),
                    ("type", s("response")),
                    ("request_seq", m.get("seq").clone()),
                    ("success", J::Bool(false)),
                    ("command", s("launch")),
                    ("message", s(e.clone())),
                    ("body", obj(vec![("error", obj(vec![("id", J::Num(1.0)), ("format", s(e.replace('{', "{{").replace('}', "}}"))), ("showUser", J::Bool(true))]))])),
                ]);
                let mut o = out.lock().unwrap();
                let _ = o.write_all(&frame(&reply)).and_then(|_| o.flush());
                continue;
            }
        }
        if to_dap.write_all(&frame(&m)).and_then(|_| to_dap.flush()).is_err() {
            break;
        }
    }
    drop(to_dap);
    let code = child.wait().map_or(1, |s| s.code().unwrap_or(1));
    let _ = back.join();
    if std::env::var_os("FLEDGE_DEBUG_DIR").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    code
}
