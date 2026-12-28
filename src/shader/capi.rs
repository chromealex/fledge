//! `fledge_shader` of include/fledge.h: the shader compiler inside a game. It needs no disk, shares no state between
//! calls, and is all there is in the small library of tools/shaderlib.
use super::Target;
use crate::modules::Files;
use std::alloc::{alloc, dealloc, Layout};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};

/// `fledge_shader_file`
#[repr(C)]
pub struct File {
    name: *const c_char,
    source: *const c_char,
}
/// `fledge_shader_options`
#[repr(C)]
pub struct Options {
    target: *const c_char,
    entry: *const c_char,
    features: *const c_char,
    name: *const c_char,
    files: *const File,
    file_count: i32,
    entry_main: i32,
    resources: i32,
}

/// What a call does, with owned values: it runs on a thread of its own.
pub struct Job {
    pub source: String,
    pub target: String,
    pub entry: Option<String>,
    pub features: Vec<String>,
    /// the name of the source in errors, `NAME.fdg`
    pub name: String,
    /// `a/b.fdg` and its text, for `use a/b`
    pub files: HashMap<String, String>,
    pub entry_main: bool,
    pub resources: bool,
}

fn json(code: &str, msg: &str) -> String {
    format!("{{\"ok\":false,\"errors\":[{{\"code\":\"{code}\",\"message\":{}}}]}}", crate::diag::esc(msg))
}

/// Shader code, or the JSON of `fledge check` with the errors.
pub fn run(j: Job) -> Result<Vec<u8>, String> {
    let Some(t) = Target::parse(&j.target) else {
        return Err(json("FDG0000", &format!("there is no target `{}`; there are {}", j.target, super::TARGETS)));
    };
    if j.entry_main && (t != Target::Spirv || j.entry.is_none()) {
        return Err(json("FDG0000", "entry_main needs the target spirv and an entry"));
    }
    crate::cfg::with_features(j.features, || {
        let mut files = Files::in_memory(&j.name, j.source, j.files);
        files.gpu = true;
        let prog = files.checked().map_err(|e| crate::diag::report(&files, &e))?;
        let code = match &j.entry {
            n if j.resources => super::resources(&prog, t, n.as_deref()).map(String::into_bytes),
            Some(n) if j.entry_main => super::spirv_main(&prog, n),
            n => super::compile(&prog, t, n.as_deref()),
        };
        code.map_err(|e| match e.strip_prefix("FDG0023: ") {
            Some(m) => json("FDG0023", m),
            None => json("FDG0000", &e),
        })
    })
}

/// The stack of the compiler: nested code and long sums recurse, and the thread of the caller may have little.
const STACK: usize = 64 << 20;

fn guarded(j: Job) -> Result<Vec<u8>, String> {
    let bug = || json("FDG0000", "the shader compiler failed on this source; please report it");
    let quiet = move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(j)));
    if cfg!(target_family = "wasm") {
        return quiet().unwrap_or_else(|_| Err(bug()));
    }
    match std::thread::Builder::new().name("fledge shader".into()).stack_size(STACK).spawn(quiet) {
        Ok(t) => t.join().unwrap_or_else(Err).unwrap_or_else(|_| Err(bug())),
        Err(e) => Err(json("FDG0000", &format!("cannot start the shader compiler: {e}"))),
    }
}

/// Memory for the host: the length in front, 16 bytes aligned (SPIR-V is read as words), a zero byte behind.
const HEAD: usize = 16;
fn layout(n: usize) -> Layout {
    Layout::from_size_align(HEAD + n + 1, HEAD).unwrap()
}
fn give(b: &[u8]) -> *mut c_void {
    // SAFETY: the block has room for the length, `b` and the zero byte
    unsafe {
        let p = alloc(layout(b.len()));
        if p.is_null() {
            std::alloc::handle_alloc_error(layout(b.len()));
        }
        (p as *mut usize).write(b.len());
        std::ptr::copy_nonoverlapping(b.as_ptr(), p.add(HEAD), b.len());
        p.add(HEAD + b.len()).write(0);
        p.add(HEAD) as *mut c_void
    }
}

/// A text of the host: none for NULL.
unsafe fn text(p: *const c_char, what: &str) -> Result<Option<String>, String> {
    if p.is_null() {
        return Ok(None);
    }
    match CStr::from_ptr(p).to_str() {
        Ok(s) => Ok(Some(s.to_string())),
        Err(_) => Err(json("FDG0000", &format!("{what} is not UTF-8"))),
    }
}
fn with_ending(n: &str) -> String {
    let n = n.strip_prefix("./").unwrap_or(n);
    if n.ends_with(".fdg") { n.to_string() } else { format!("{n}.fdg") }
}
unsafe fn job(source: *const c_char, o: *const Options) -> Result<Job, String> {
    let need = |s: Option<String>, what: &str| s.ok_or_else(|| json("FDG0000", &format!("{what} is NULL")));
    let source = need(text(source, "the source")?, "the source")?;
    let o = o.as_ref().ok_or_else(|| json("FDG0000", "the options are NULL"))?;
    let mut files = HashMap::new();
    for i in 0..if o.files.is_null() { 0 } else { o.file_count.max(0) as usize } {
        let f = &*o.files.add(i);
        let name = need(text(f.name, "the name of a file")?, "the name of a file")?;
        let source = need(text(f.source, &format!("the file {name}"))?, &format!("the file {name}"))?;
        files.insert(with_ending(&name), source);
    }
    Ok(Job {
        source,
        target: need(text(o.target, "the target")?, "the target")?,
        entry: text(o.entry, "the entry")?.filter(|e| !e.is_empty()),
        features: text(o.features, "the list of features")?.unwrap_or_default().split(',').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect(),
        name: with_ending(&text(o.name, "the name")?.filter(|n| !n.is_empty()).unwrap_or_else(|| "shader".into())),
        files,
        entry_main: o.entry_main != 0,
        resources: o.resources != 0,
    })
}

/// See include/fledge.h.
///
/// # Safety
/// The pointers are NULL or valid, texts end in a zero byte, and `files` has `file_count` items.
#[no_mangle]
pub unsafe extern "C" fn fledge_shader(source: *const c_char, options: *const Options, length: *mut usize, error: *mut *mut c_char) -> *mut c_void {
    let r = job(source, options).and_then(guarded);
    if !error.is_null() {
        *error = match &r {
            Ok(_) => std::ptr::null_mut(),
            Err(e) => give(e.as_bytes()) as *mut c_char,
        };
    }
    if !length.is_null() {
        *length = r.as_ref().map_or(0, |b| b.len());
    }
    r.map_or(std::ptr::null_mut(), |b| give(&b))
}
/// Frees what `fledge_shader` gave: the code or the error.
///
/// # Safety
/// `p` is NULL or came from `fledge_shader`, once.
#[no_mangle]
pub unsafe extern "C" fn fledge_shader_free(p: *mut c_void) {
    if !p.is_null() {
        let p = (p as *mut u8).sub(HEAD);
        dealloc(p, layout((p as *const usize).read()));
    }
}
