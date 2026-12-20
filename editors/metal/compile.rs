// Private bridge for the macOS example. Keep the compiler inside the host.
use fledge::{diag, modules::Files, shader};
use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};

fn translate(src: &str, entry: &str) -> Result<String, String> {
    let name = "kernel.fdg";
    let mut files = Files::read(name, HashMap::from([(name.to_owned(), src.to_owned())]))?;
    files.gpu = true;
    let prog = files.checked().map_err(|e| diag::report(&files, &e))?;
    if files.all.iter().filter(|f| !f.std).count() != 1 {
        return Err("Supply a single self-contained kernel".into());
    }
    let bytes = shader::compile(&prog, shader::Target::Msl, Some(entry))?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

// Called only with valid UTF-8 strings from runtime.m.
#[no_mangle]
pub unsafe extern "C" fn fdg_translate(src: *const c_char, entry: *const c_char, ok: *mut bool) -> *mut c_char {
    let result = std::panic::catch_unwind(|| {
        translate(CStr::from_ptr(src).to_str().unwrap(), CStr::from_ptr(entry).to_str().unwrap())
    }).unwrap_or_else(|_| Err("Fledge compilation failed".into()));
    *ok = result.is_ok();
    CString::new(result.unwrap_or_else(|e| e)).unwrap_or_default().into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn fdg_release_text(text: *mut c_char) {
    drop(CString::from_raw(text));
}
