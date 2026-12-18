//! Capabilities: what an embedded program may do outside its own memory, when the host grants it (embed.rs,
//! spec/embedding.md). A program gets none unless the host allows them. The numbers are those of FDG1027 in
//! tn_panic (runtime.c). The permissions agent may own this table: names and what needs them live only here.
use crate::ast::B;

/// fs: files and folders; net: the network; process: other programs, the terminal, windows, devices, standard
/// input, sleeping; env: environment variables; ffi: C code (`extern fn` of the program, `link`, `use c`).
pub const NAMES: [&str; 5] = ["fs", "net", "process", "env", "ffi"];
pub const FS: usize = 0;
pub const NET: usize = 1;
pub const PROCESS: usize = 2;
pub const ENV: usize = 3;
pub const FFI: usize = 4;
/// Not a capability: `spawn` and `parallel` do not run in embedded programs (FDG1027 says so).
pub const THREADS: usize = 5;

/// The bits of a list of names such as "fs,net" (spaces allowed); "all" is every one. None for an unknown name.
pub fn bits(names: &str) -> Option<u32> {
    let mut b = 0;
    for n in names.split([',', ' ']).map(str::trim).filter(|n| !n.is_empty()) {
        b |= match n {
            "all" => (1 << NAMES.len()) - 1,
            _ => 1 << NAMES.iter().position(|x| *x == n)?,
        };
    }
    Some(b)
}

/// The capability a built-in needs, if any.
pub fn of_builtin(b: B) -> Option<usize> {
    match b {
        B::ReadFile | B::WriteFile | B::FileExists => Some(FS),
        B::ReadInput | B::Args => Some(PROCESS),
        B::Conc => Some(THREADS),
        _ => None,
    }
}

/// The capability that C function `sym` needs, declared in standard module `module` (None: in a file of the
/// program, which is `ffi`). None as the result: it only computes.
pub fn of_extern(module: Option<&str>, sym: &str) -> Option<usize> {
    let Some(module) = module else { return Some(FFI) };
    // functions of a module that differ from the rest of it
    match sym {
        "fdg_process_has_env" | "fdg_process_env" | "fdg_process_set_env" | "fdg_process_unset_env" | "getenv" => return Some(ENV),
        "fdg_llm_get" => return Some(NET),
        "fdg_time_sleep" | "fdg_audio_sleep" | "fdg_audio_play" | "fdg_audio_record" | "fdg_audio_playing" | "fdg_audio_stop" => return Some(PROCESS),
        "fdg_log_to" | "fdg_csv_open" | "fdg_image_load" | "fdg_image_write" | "fdg_audio_load" | "fdg_audio_write_wav" | "zip_open" | "mkdir" => return Some(FS),
        _ => {}
    }
    match module.rsplit('/').next().unwrap_or(module) {
        "fs" | "sqlite" => Some(FS),
        "http" | "websocket" | "mail" | "postgres" => Some(NET),
        "process" | "terminal" | "window" | "jobs" => Some(PROCESS),
        "c" => Some(FFI),
        // the rest only computes: math, json, regex, encoding, unicode, url, html, collections, vector, random,
        // time, crypto, csv, config, image, audio, zip, log, cli, llm (but the functions above)
        _ => None,
    }
}
