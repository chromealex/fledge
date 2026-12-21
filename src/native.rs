//! C code that a program brings along: libraries named by `link "z"`, C files named by `link "tiny.c"`, and the
//! C functions of `extern fn`. `fledge run` and `fledge test` load them into the compiler; builds link them.
use crate::ast::Prog;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::Command;

#[cfg(unix)]
mod sys {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    extern "C" {
        fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    const RTLD_NOW: c_int = 2;
    #[cfg(target_os = "macos")]
    const RTLD_GLOBAL: c_int = 8;
    #[cfg(not(target_os = "macos"))]
    const RTLD_GLOBAL: c_int = 0x100;
    #[cfg(target_os = "macos")]
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    #[cfg(not(target_os = "macos"))]
    const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();

    pub fn open(path: &str) -> bool {
        let c = CString::new(path).unwrap();
        !unsafe { dlopen(c.as_ptr(), RTLD_NOW | RTLD_GLOBAL) }.is_null()
    }
    /// Whether the library could be loaded, without loading it (macOS: libraries of the system are in the dyld
    /// cache, not on disk).
    #[cfg(target_os = "macos")]
    pub fn loadable(path: &str) -> bool {
        extern "C" {
            fn dlopen_preflight(path: *const c_char) -> bool;
        }
        let c = CString::new(path).unwrap();
        unsafe { dlopen_preflight(c.as_ptr()) }
    }
    pub fn last_error() -> String {
        let e = unsafe { dlerror() };
        if e.is_null() { String::new() } else { unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned() }
    }
    pub fn loaded_path(_: &str) -> Option<String> {
        None
    }
    /// The address of a C function in this process and the libraries loaded so far.
    pub fn lookup(name: &str) -> Option<*const u8> {
        let c = CString::new(name).ok()?;
        let p = unsafe { dlsym(RTLD_DEFAULT, c.as_ptr()) };
        (!p.is_null()).then_some(p as *const u8)
    }
}

/// wasm32 (the playground): no libraries to load.
#[cfg(target_family = "wasm")]
mod sys {
    pub fn open(_: &str) -> bool {
        false
    }
    pub fn last_error() -> String {
        "wasm32 cannot load libraries".into()
    }
    pub fn loaded_path(_: &str) -> Option<String> {
        None
    }
    /// Only for `load`: calls go through these wrappers (fn symbol in interp.rs).
    pub fn lookup(name: &str) -> Option<*const u8> {
        crate::stdlib::STD_WRAPS.iter().find(|s| s.0 == name).map(|s| s.1 as *const u8)
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::{c_void, CString};
    type Module = *mut c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> Module;
        fn GetProcAddress(m: Module, name: *const i8) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn K32EnumProcessModules(p: *mut c_void, mods: *mut Module, size: u32, needed: *mut u32) -> i32;
        fn GetLastError() -> u32;
        fn GetModuleHandleW(name: *const u16) -> Module;
        fn GetModuleFileNameW(m: Module, buf: *mut u16, size: u32) -> u32;
    }
    pub fn open(path: &str) -> bool {
        let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
        !unsafe { LoadLibraryW(w.as_ptr()) }.is_null()
    }
    pub fn last_error() -> String {
        format!("Windows error {}", unsafe { GetLastError() })
    }
    /// The full path of a DLL loaded as `name`.
    pub fn loaded_path(name: &str) -> Option<String> {
        let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let m = unsafe { GetModuleHandleW(w.as_ptr()) };
        if m.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let n = unsafe { GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
    }
    // <math.h> as gcc links it into built programs (libmingwex first, then the C runtime DLL): the same functions
    // for fledge run, the interpreter and fledge build, so that they give the same last bits
    macro_rules! libm {
        ($($n:ident),*) => {
            #[allow(clashing_extern_declarations)]
            extern "C" { $(fn $n();)* }
            const LIBM: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
        };
    }
    libm!(sin, cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh, asinh, acosh, atanh, exp, exp2, expm1, log, log2,
        log10, log1p, pow, sqrt, cbrt, hypot, fabs, fmod, fmin, fmax, ceil, floor, trunc, round, rint, nearbyint,
        copysign, erf, erfc, tgamma, lgamma, sinf, cosf, tanf, asinf, acosf, atanf, atan2f, sinhf, coshf, tanhf,
        asinhf, acoshf, atanhf, expf, exp2f, expm1f, logf, log2f, log10f, log1pf, powf, sqrtf, cbrtf, hypotf, fabsf,
        fmodf, fminf, fmaxf, ceilf, floorf, truncf, roundf, rintf, nearbyintf, copysignf, erff, erfcf, tgammaf,
        lgammaf, ldexp, ldexpf, frexp, modf);
    /// The address of a C function in this program or any DLL it has loaded (the C runtime, and those of `link`).
    pub fn lookup(name: &str) -> Option<*const u8> {
        if let Some((_, f)) = LIBM.iter().find(|(n, _)| *n == name) {
            return Some(*f as *const u8);
        }
        let c = CString::new(name).ok()?;
        let mut mods: Vec<Module> = vec![std::ptr::null_mut(); 1024];
        let mut need = 0u32;
        let size = (mods.len() * std::mem::size_of::<Module>()) as u32;
        if unsafe { K32EnumProcessModules(GetCurrentProcess(), mods.as_mut_ptr(), size, &mut need) } == 0 {
            return None;
        }
        mods.truncate((need as usize / std::mem::size_of::<Module>()).min(mods.len()));
        mods.iter().map(|m| unsafe { GetProcAddress(*m, c.as_ptr().cast()) }).find(|p| !p.is_null()).map(|p| p as *const u8)
    }
}
use sys::{last_error, open};

/// C functions that a program embedding Fledge gives by address (embed.rs, fledge_extern), by symbol.
static HOST: std::sync::Mutex<Vec<(String, usize)>> = std::sync::Mutex::new(vec![]);
pub fn register(name: &str, addr: *const u8) {
    let mut h = HOST.lock().unwrap_or_else(|e| e.into_inner());
    h.retain(|x| x.0 != name);
    h.push((name.to_string(), addr as usize));
}
/// The address of a C function: of the host, in this process, or in the libraries loaded so far.
pub fn lookup(name: &str) -> Option<*const u8> {
    if name.starts_with("__fledge_x") {
        let h = HOST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = h.iter().find(|x| x.0 == name) {
            return Some(x.1 as *const u8);
        }
    }
    sys::lookup(name)
}

const MAC: bool = cfg!(target_os = "macos");
const WIN: bool = cfg!(windows);
const EXT: &str = if MAC { "dylib" } else if WIN { "dll" } else { "so" };

/// Folders with library `name` that the system does not search by itself: from pkg-config, and Homebrew on macOS.
fn dirs(name: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    // pkg-config takes tens of milliseconds a run, which `fledge run` would pay before every program: ask it only
    // when the library is in none of the usual places (Homebrew on macOS, the system folders on Linux)
    let found = if MAC {
        // the system's libcurl, not Homebrew's: it is on every Mac, and std/http.c opens that one when it is not linked
        #[cfg(target_os = "macos")]
        if name == "curl" && sys::loadable("/usr/lib/libcurl.4.dylib") {
            return v;
        }
        let brew = brew_dirs(name);
        if !brew.is_empty() {
            return brew;
        }
        #[cfg(target_os = "macos")]
        let system = sys::loadable(&format!("/usr/lib/lib{name}.dylib")); // zlib, sqlite3, curl, iconv
        #[cfg(not(target_os = "macos"))]
        let system = false;
        system
    } else {
        !WIN && LINUX_DIRS.iter().any(|d| (0..10).map(|k| format!("lib{name}.so.{k}")).chain([format!("lib{name}.so")]).any(|f| Path::new(d).join(f).exists()))
    };
    if found {
        return v;
    }
    for n in [name.to_string(), format!("lib{name}")] {
        if let Ok(o) = Command::new("pkg-config").args(["--libs-only-L", &n]).output() {
            if o.status.success() {
                v.extend(String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|w| w.strip_prefix("-L")).map(String::from));
                break;
            }
        }
    }
    if MAC {
        v.extend(brew_dirs(name));
    }
    let mut seen = std::collections::HashSet::new();
    if WIN {
        // MinGW: an import library in lib/, the DLL in bin/ next to it
        v.retain(|d| ["a", "dll.a", "lib"].iter().any(|x| Path::new(d).join(format!("lib{name}.{x}")).exists()) && seen.insert(d.clone()));
    } else {
        v.retain(|d| Path::new(d).join(format!("lib{name}.{EXT}")).exists() && seen.insert(d.clone()));
    }
    v
}


/// Homebrew folders with libNAME.dylib.
fn brew_dirs(name: &str) -> Vec<String> {
    let mut v = vec![];
    // Homebrew for this processor; the other one may be there too, for Rosetta
    for brew in [if cfg!(target_arch = "aarch64") { "/opt/homebrew" } else { "/usr/local" }] {
        // keg-only formulas such as sqlite and zlib are not linked into lib/
        for e in std::fs::read_dir(format!("{brew}/opt")).into_iter().flatten().flatten() {
            let d = e.path().join("lib");
            if d.join(format!("lib{name}.dylib")).exists() {
                v.push(d.to_string_lossy().into_owned());
            }
        }
        v.push(format!("{brew}/lib"));
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|d| Path::new(d).join(format!("lib{name}.{EXT}")).exists() && seen.insert(d.clone()));
    v
}

/// `link "Metal.framework"`: the name of an Apple framework.
fn framework(lib: &str) -> Option<&str> {
    lib.strip_suffix(".framework")
}
/// Load an Apple framework of the system into this process.
fn open_framework(name: &str) -> Result<(), String> {
    if !MAC {
        return Err(format!("`link \"{name}.framework\"`: frameworks exist only on macOS and iOS"));
    }
    for d in ["/System/Library/Frameworks", "/Library/Frameworks"] {
        if open(&format!("{d}/{name}.framework/{name}")) {
            return Ok(());
        }
    }
    Err(format!("framework `{name}` ({name}.framework) was not found in /System/Library/Frameworks"))
}

/// The files libNAME-<number>.dll in folder `dir`, newest number first.
fn win_versioned(dir: &str, name: &str) -> Vec<String> {
    let pre = format!("lib{name}-").to_ascii_lowercase();
    let mut found: Vec<(u32, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let f = e.file_name().to_string_lossy().to_ascii_lowercase();
        let n = f.strip_prefix(&pre)?.strip_suffix(".dll")?.parse().ok()?;
        Some((n, e.path().to_string_lossy().into_owned()))
    }).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Load library `name` into this process, so that its functions can be found by name.
/// Returns the file that was loaded, as the system found it.
fn open_lib(name: &str, dirs: &[String]) -> Result<String, String> {
    let mut tried: Vec<String> = dirs.iter().map(|d| format!("{d}/lib{name}.{EXT}")).collect();
    tried.push(format!("lib{name}.{EXT}"));
    if WIN {
        // zlib1.dll, libpng16-16.dll: names with a version; DLLs are found on PATH and next to the program
        let files = [format!("{name}.dll"), format!("lib{name}-1.dll"), format!("{name}1.dll"), format!("lib{name}-0.dll")];
        tried.extend(dirs.iter().flat_map(|d| files.iter().map(move |f| format!("{d}/../bin/{f}"))));
        tried.extend(files);
        // libsodium-26.dll of MSYS2: any number after the dash, in the same folders
        let path = std::env::var("PATH").unwrap_or_default();
        let bins = dirs.iter().map(|d| format!("{d}/../bin")).chain(path.split(';').map(String::from));
        tried.extend(bins.flat_map(|d| win_versioned(&d, name)));
    }
    if !MAC {
        tried.extend((0..10).map(|k| format!("lib{name}.so.{k}"))); // without the package for developers
    }
    if let Some(p) = tried.into_iter().find(|p| open(p)) {
        return Ok(p);
    }
    Err(format!("C library `{name}` (lib{name}.{EXT}) was not found; install it (macOS: brew install NAME; Linux: apt install lib{name}-dev or the like; Windows: put its DLL on PATH) or check the name in `link \"{name}\"`"))
}

/// Before `fledge run` and `fledge test`: load the libraries and C files, and make sure every C function is there.
pub fn load(p: &Prog) -> Result<(), String> {
    for lib in &p.native.libs {
        if let Some(fw) = framework(lib) {
            open_framework(fw)?;
            continue;
        }
        open_lib(lib, &dirs(lib))?;
    }
    if !p.native.cfiles.is_empty() {
        let so = shared(p)?;
        if !open(&so) {
            return Err(format!("cannot load the C files of the program: {}", last_error()));
        }
    }
    for f in &p.funcs {
        let Some(x) = &f.ext else { continue };
        if crate::stdlib::STD_SYMS.iter().any(|s| s.0 == x.sym) {
            continue;
        }
        if lookup(&x.sym).is_none() {
            let hint = if p.native.libs.is_empty() && p.native.cfiles.is_empty() {
                "; name its library at the top of the file: link \"NAME\" (as for -lNAME), or its C file: link \"file.c\""
            } else {
                "; check its name and the `link` lines"
            };
            return Err(format!("C function `{}` of `extern fn {}` was not found{hint}", x.sym, f.name));
        }
    }
    Ok(())
}

/// The C files of the program as one shared library, compiled once and kept in a cache by their contents.
fn shared(p: &Prog) -> Result<String, String> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for f in &p.native.cfiles {
        f.hash(&mut h);
        std::fs::read(f).map_err(|e| format!("cannot read {f}: {e}"))?.hash(&mut h);
    }
    p.native.libs.hash(&mut h);
    // an x86-64 fledge under Rosetta shares the cache with an arm64 one
    std::env::consts::ARCH.hash(&mut h);
    let dir = std::env::temp_dir().join("fledge-c");
    let _ = std::fs::create_dir_all(&dir);
    let so = dir.join(format!("{:016x}.{EXT}", h.finish()));
    let so_s = so.to_string_lossy().into_owned();
    if so.exists() {
        return Ok(so_s);
    }
    let tmp = format!("{so_s}.{}", std::process::id());
    let mut a: Vec<String> = ["-shared", "-fPIC", "-O2", "-w", "-o", &tmp].map(String::from).to_vec();
    if MAC {
        a.extend(["-undefined", "dynamic_lookup"].map(String::from)); // functions of the libraries, loaded before
        // the architecture of this fledge, which may differ from the machine's (Rosetta)
        a.extend(["-arch", if cfg!(target_arch = "x86_64") { "x86_64" } else { "arm64" }].map(String::from));
    }
    a.extend(p.native.cfiles.iter().cloned());
    if WIN {
        // a DLL cannot leave functions open: name the libraries it uses
        for lib in &p.native.libs {
            a.extend(win_link(lib)?);
        }
    }
    crate::cc(crate::CCS, &a)?;
    std::fs::rename(&tmp, &so).map_err(|e| e.to_string())?;
    Ok(so_s)
}

/// Arguments for the C compiler that links a program: its C files and libraries. `opt`: optimisation of the C files.
pub fn link_args(p: &Prog, opt: &str) -> Result<Vec<String>, String> {
    let mut a = vec![];
    if !p.native.cfiles.is_empty() {
        a.push(opt.to_string());
        a.extend(p.native.cfiles.iter().cloned());
    }
    for lib in &p.native.libs {
        if let Some(fw) = framework(lib) {
            open_framework(fw)?;
            a.extend(["-framework".to_string(), fw.to_string()]);
            continue;
        }
        if WIN {
            a.extend(win_link(lib)?);
            continue;
        }
        let dirs = dirs(lib);
        open_lib(lib, &dirs)?;
        a.extend(dirs.iter().map(|d| format!("-L{d}")));
        a.push(if MAC || WIN || has_dev_link(lib, &dirs) { format!("-l{lib}") } else { versioned(lib).unwrap_or(format!("-l{lib}")) });
    }
    Ok(a)
}

/// Windows: -L and -l when there is an import library (MinGW's libNAME.dll.a), else the DLL itself, which GNU ld
/// links directly; many DLLs come without an import library.
fn win_link(lib: &str) -> Result<Vec<String>, String> {
    let dirs = dirs(lib);
    let file = open_lib(lib, &dirs)?;
    if !dirs.is_empty() {
        return Ok(dirs.iter().map(|d| format!("-L{d}")).chain([format!("-l{lib}")]).collect());
    }
    let path = sys::loaded_path(&file);
    if let Some(bin) = path.as_deref().and_then(|p| Path::new(p).parent()).filter(|p| p.ends_with("bin")) {
        // MSYS2 packages the MinGW import library next to bin even without
        // pkg-config. Prefer it to passing a DLL directly to the linker.
        let import = bin.join("../lib").join(format!("lib{lib}.dll.a"));
        if import.is_file() {
            return Ok(vec![import.to_string_lossy().into_owned()]);
        }
    }
    Ok(vec![path.unwrap_or(format!("-l{lib}"))])
}

const LINUX_DIRS: &[&str] = &["/usr/local/lib", "/usr/lib", "/usr/lib64", "/lib", "/lib64", "/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/aarch64-linux-gnu"];

/// Is there a libNAME.so, which `-lNAME` needs? Without the package for developers there is only libNAME.so.1.
fn has_dev_link(lib: &str, dirs: &[String]) -> bool {
    !dirs.is_empty() || LINUX_DIRS.iter().any(|d| Path::new(d).join(format!("lib{lib}.so")).exists())
}
/// `-l:libNAME.so.1`, which GNU ld and lld understand.
fn versioned(lib: &str) -> Option<String> {
    LINUX_DIRS.iter().find_map(|d| (0..10).map(|k| format!("lib{lib}.so.{k}")).find(|f| Path::new(d).join(f).exists())).map(|f| format!("-l:{f}"))
}

#[test]
fn win_versioned_names() {
    let d = std::env::temp_dir().join(format!("fledge-dll-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for f in ["libsodium-23.dll", "libSodium-26.dll", "libsodium-x.dll", "libsodium.dll", "libsodiumx-1.dll"] {
        std::fs::write(d.join(f), "").unwrap();
    }
    let got: Vec<String> = win_versioned(&d.to_string_lossy(), "sodium").iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into_owned()).collect();
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(got, ["libSodium-26.dll", "libsodium-23.dll"]);
    assert!(win_versioned("/no/such/folder", "sodium").is_empty());
}
