//! `fledge build --target` for phones (experimental, spec/mobile.md): iOS on devices and in the simulator, with
//! the clang of Xcode, and Android with the clang of the NDK. The C of a release build, in units as on this machine;
//! the runtime unit is compiled for the target too (the one inside the compiler is for this machine).
use fledge::{ast, cgen, modules::Files, stdlib};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Os {
    Ios,
    IosSim,
    Android,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub os: Os,
    /// "arm64" or "x86_64"
    pub arch: &'static str,
    /// the Android API level, 0 for iOS
    pub api: u32,
}

pub const TARGETS: &str = "aarch64-apple-ios, aarch64-apple-ios-sim, x86_64-apple-ios-sim, aarch64-linux-android, x86_64-linux-android (an API level may follow: aarch64-linux-android28); ios and android for all of them";

/// The lowest Android API level: Android 7.0, what most apps still support.
pub const ANDROID_API: u32 = 24;

impl Target {
    /// What clang is told with --target.
    pub fn triple(&self) -> String {
        match self.os {
            Os::Ios => format!("arm64-apple-ios{}", ios_min()),
            Os::IosSim => format!("{}-apple-ios{}-simulator", self.arch, ios_min()),
            Os::Android => format!("{}-linux-android{}", if self.arch == "arm64" { "aarch64" } else { "x86_64" }, self.api),
        }
    }
    /// The name Rust and this compiler give it.
    pub fn name(&self) -> String {
        let a = if self.arch == "arm64" { "aarch64" } else { "x86_64" };
        match self.os {
            Os::Ios => "aarch64-apple-ios".into(),
            Os::IosSim => format!("{a}-apple-ios-sim"),
            Os::Android => format!("{a}-linux-android"),
        }
    }
    /// The folder Android puts the library of this ABI in: jniLibs/arm64-v8a.
    pub fn abi(&self) -> &'static str {
        if self.arch == "arm64" { "arm64-v8a" } else { "x86_64" }
    }
}

/// The targets a --target value names; None when it is not one of these.
pub fn parse(t: &str) -> Option<Vec<Target>> {
    let t1 = |os, arch| Target { os, arch, api: 0 };
    let api = |s: &str| -> Option<u32> {
        if s.is_empty() {
            return Some(ANDROID_API);
        }
        s.parse().ok().filter(|n| (21..100).contains(n))
    };
    Some(match t {
        "ios" => vec![t1(Os::Ios, "arm64"), t1(Os::IosSim, "arm64"), t1(Os::IosSim, "x86_64")],
        "aarch64-apple-ios" | "arm64-apple-ios" => vec![t1(Os::Ios, "arm64")],
        "ios-sim" => vec![t1(Os::IosSim, "arm64"), t1(Os::IosSim, "x86_64")],
        "aarch64-apple-ios-sim" | "arm64-apple-ios-simulator" => vec![t1(Os::IosSim, "arm64")],
        "x86_64-apple-ios" | "x86_64-apple-ios-sim" | "x86_64-apple-ios-simulator" => vec![t1(Os::IosSim, "x86_64")],
        "android" => vec![Target { os: Os::Android, arch: "arm64", api: ANDROID_API }, Target { os: Os::Android, arch: "x86_64", api: ANDROID_API }],
        _ => {
            let (arch, rest) = if let Some(r) = t.strip_prefix("aarch64-linux-android") {
                ("arm64", r)
            } else if let Some(r) = t.strip_prefix("x86_64-linux-android") {
                ("x86_64", r)
            } else if let Some(r) = t.strip_prefix("android") {
                // android28: both ABIs at that level
                let api = api(r)?;
                return Some(vec![Target { os: Os::Android, arch: "arm64", api }, Target { os: Os::Android, arch: "x86_64", api }]);
            } else {
                return None;
            };
            vec![Target { os: Os::Android, arch, api: api(rest)? }]
        }
    })
}

/// The lowest iOS version: IPHONEOS_DEPLOYMENT_TARGET, else 13.0 (Metal 3 era phones and every Xcode still builds it).
fn ios_min() -> String {
    std::env::var("IPHONEOS_DEPLOYMENT_TARGET").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "13.0".into())
}

/// Standard modules that phones lack in this compiler, and why.
const MISSING: &[(&str, &str)] = &[
    ("audio", "the vendored miniaudio, which is built only for this machine"),
    ("image", "the vendored stb library, which is built only for this machine"),
];

/// FDG0017 when the program needs what the target lacks.
pub fn check(files: &Files, ts: &[Target]) -> Result<(), String> {
    let mut bad: Vec<String> = vec![];
    for f in files.all.iter().filter(|f| f.std) {
        if let Some((m, why)) = MISSING.iter().find(|m| m.0 == f.path) {
            bad.push(format!("`use {m}` (needs {why})"));
        }
        if f.path == "process" {
            if let Some(t) = ts.iter().find(|t| t.os == Os::Android && t.api < 28) {
                bad.push(format!("`use process` below Android API 28 (posix_spawn); use --target {}28", t.name()));
            }
        }
    }
    if bad.is_empty() {
        return Ok(());
    }
    Err(format!("FDG0017: {} builds cannot have {}; build without --target for this machine, or leave these out", ts[0].name(), bad.join(", ")))
}

/// A C compiler for a target: the program, the flags that pick the target, and the archiver.
pub struct Tool {
    pub cc: PathBuf,
    pub flags: Vec<String>,
    pub ar: PathBuf,
}

fn xcrun(args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new("xcrun").args(args).output().map_err(|e| format!("xcrun: {e}; iOS builds need Xcode (xcode-select --install is not enough)"))?;
    if !o.status.success() {
        return Err(format!("xcrun {} failed: {}; iOS builds need Xcode with the iOS platform", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// The folder of the Android NDK: ANDROID_NDK_HOME, ANDROID_NDK_ROOT, ANDROID_NDK, else the newest NDK of the SDK
/// (ANDROID_HOME, ANDROID_SDK_ROOT, ~/Library/Android/sdk, ~/Android/Sdk).
pub fn ndk() -> Result<PathBuf, String> {
    let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let ok = |d: &Path| d.join("toolchains/llvm/prebuilt").is_dir();
    for n in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "ANDROID_NDK", "ANDROID_NDK_LATEST_HOME"] {
        if let Some(d) = env(n) {
            if ok(&d) {
                return Ok(d);
            }
        }
    }
    let mut sdks: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].iter().filter_map(|n| env(n)).collect();
    if let Some(h) = env("HOME") {
        sdks.extend([h.join("Library/Android/sdk"), h.join("Android/Sdk")]);
    }
    for s in sdks {
        let mut found: Vec<PathBuf> = std::fs::read_dir(s.join("ndk")).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| ok(p)).collect();
        // 27.0.12077973 and the like: the newest first
        found.sort_by_key(|p| p.file_name().unwrap().to_string_lossy().split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>());
        if let Some(d) = found.pop() {
            return Ok(d);
        }
        if ok(&s.join("ndk-bundle")) {
            return Ok(s.join("ndk-bundle"));
        }
    }
    Err("no Android NDK found: install one with Android Studio (SDK Manager, NDK) or sdkmanager \"ndk;27.0.12077973\", or set ANDROID_NDK_HOME to its folder".into())
}

pub fn tool(t: &Target) -> Result<Tool, String> {
    match t.os {
        Os::Ios | Os::IosSim => {
            let sdk = if t.os == Os::Ios { "iphoneos" } else { "iphonesimulator" };
            let cc = PathBuf::from(xcrun(&["--sdk", sdk, "--find", "clang"])?);
            let root = xcrun(&["--sdk", sdk, "--show-sdk-path"])?;
            let ar = PathBuf::from(xcrun(&["--sdk", sdk, "--find", "ar"])?);
            Ok(Tool { cc, flags: vec![format!("--target={}", t.triple()), "-isysroot".into(), root], ar })
        }
        Os::Android => {
            let ndk = ndk()?;
            let pre = ndk.join("toolchains/llvm/prebuilt");
            // darwin-x86_64 (also on arm Macs), linux-x86_64, windows-x86_64
            let host = std::fs::read_dir(&pre).map_err(|e| format!("{}: {e}", pre.display()))?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.join("bin").is_dir()).ok_or(format!("{} has no toolchain", pre.display()))?;
            let exe = if cfg!(windows) { ".exe" } else { "" };
            let cc = host.join(format!("bin/clang{exe}"));
            if !cc.is_file() {
                return Err(format!("{} is missing", cc.display()));
            }
            Ok(Tool { cc, flags: vec![format!("--target={}", t.triple())], ar: host.join(format!("bin/llvm-ar{exe}")) })
        }
    }
}

fn run(cmd: &mut std::process::Command) -> Result<(), String> {
    let o = cmd.output().map_err(|e| format!("{}: {e}", cmd.get_program().to_string_lossy()))?;
    if !o.status.success() {
        return Err(format!("{} failed: {}{}", cmd.get_program().to_string_lossy(), String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout)));
    }
    Ok(())
}

/// Flags of every unit: those of build_release in main.rs.
const FLAGS: &[&str] = &["-O3", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-fbracket-depth=8192", "-w", "-fno-unwind-tables", "-fno-asynchronous-unwind-tables", "-fPIC", "-fno-common"];

/// Object files of the program for one target: its units and the runtime unit, compiled in parallel and kept in
/// the cache of release builds.
pub fn objects(units: &cgen::Units, runtime: &str, tool: &Tool, dir: &Path, extra: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut flags: Vec<String> = tool.flags.clone();
    flags.extend(FLAGS.iter().map(|s| s.to_string()));
    flags.extend(extra.iter().cloned());
    let version = std::process::Command::new(&tool.cc).arg("--version").output().map_err(|e| format!("{}: {e}", tool.cc.display()))?.stdout;
    let mut id = tool.cc.to_string_lossy().into_owned().into_bytes();
    id.extend(&version);
    id.extend(flags.join(" ").bytes());
    let cache = crate::cache_dir();
    // the runtime unit, then the units of the program
    let rt = format!("#define TN_UNIT_RT 1\n{runtime}");
    let texts: Vec<[&str; 2]> = std::iter::once(["", rt.as_str()]).chain(units.units.iter().enumerate().map(|(i, u)| [units.start_of(i), u])).collect();
    let tag = format!("{:08x}", crate::hash(&[&id]) as u32);
    let objs: Vec<PathBuf> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| match &cache {
            Some(d) => d.join(format!("{:032x}.o", crate::hash_joined(crate::hash(&[&id]), text))),
            None => dir.join(format!("{tag}-u{i}.o")),
        })
        .collect();
    let todo: Vec<usize> = (0..texts.len()).filter(|i| cache.is_none() || !crate::touch(&objs[*i])).collect();
    let jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let errs = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..jobs.min(todo.len()) {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&i) = todo.get(k) else { break };
                let src = dir.join(format!("{tag}-u{i}.c"));
                let tmp = objs[i].with_extension(format!("{}.{i}.tmp", std::process::id()));
                let r = crate::write_joined(&src, texts[i]).map_err(|e| e.to_string()).and_then(|_| {
                    run(std::process::Command::new(&tool.cc).args(&flags).arg("-c").arg(&src).arg("-o").arg(&tmp))?;
                    std::fs::rename(&tmp, &objs[i]).map_err(|e| e.to_string())
                });
                if let Err(e) = r {
                    let _ = std::fs::remove_file(&tmp);
                    errs.lock().unwrap().push(e);
                }
            });
        }
    });
    if let Some(e) = errs.into_inner().unwrap().into_iter().next() {
        return Err(e);
    }
    Ok(objs)
}

/// The C of the program in units, with the C of the standard modules it uses.
pub fn units(p: &ast::Prog, runtime: &str, keep: Option<&str>) -> Result<cgen::Units, String> {
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    if let Some(keep) = keep {
        std::fs::write(keep, &cgen::emit(p, runtime, &std_c, true).units[0]).map_err(|e| format!("cannot write {keep}: {e}"))?;
    }
    Ok(cgen::emit(p, runtime, &std_c, false))
}

/// C files of `link "x.c"`, compiled for the target.
fn cfiles(p: &ast::Prog, tool: &Tool, dir: &Path, tag: &str) -> Result<Vec<PathBuf>, String> {
    let mut v = vec![];
    for (i, c) in p.native.cfiles.iter().enumerate() {
        let o = dir.join(format!("{tag}-c{i}.o"));
        run(std::process::Command::new(&tool.cc).args(&tool.flags).args(["-O3", "-w", "-fPIC", "-c"]).arg(c).arg("-o").arg(&o))?;
        v.push(o);
    }
    Ok(v)
}

/// What every link for the target adds: the libraries of `link` (found in the SDK or NDK of the target) and libm.
pub fn libs(p: &ast::Prog, t: &Target) -> Vec<String> {
    let mut v: Vec<String> = p.native.libs.iter().flat_map(|l| match l.strip_suffix(".framework") {
        Some(f) => vec!["-framework".to_string(), f.to_string()],
        None => vec![format!("-l{l}")],
    }).collect();
    v.push("-lm".into());
    if t.os == Os::Android {
        // 16 KB pages, which Google Play asks of new apps from Android 15 on
        v.push("-Wl,-z,max-page-size=16384".into());
        v.push("-ldl".into());
    }
    v
}

/// `fledge build --target T FILE`: a program for one target (to run in the simulator or with adb).
pub fn build_exe(p: &ast::Prog, dir: &Path, out: &str, t: &Target, keep: Option<&str>, runtime: &str, time: bool) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let units = units(p, runtime, keep)?;
    let tool = tool(t)?;
    let mut objs = objects(&units, runtime, &tool, dir, &[])?;
    objs.extend(cfiles(p, &tool, dir, "x")?);
    let mut cmd = std::process::Command::new(&tool.cc);
    cmd.args(&tool.flags).args(&objs).args(libs(p, t)).args(["-O3", "-o", out]);
    if t.os == Os::Android {
        cmd.arg("-pie");
    }
    run(&mut cmd)?;
    if time {
        eprintln!("build for {}: {:.3} ms", t.name(), t0.elapsed().as_secs_f64() * 1e3);
    }
    Ok(())
}

/// Builds one library of a target: (target, output file, folder for temporary files, JNI class) to the JSON of
/// build_lib in main.rs.
pub type BuildLib<'a> = dyn Fn(&Target, &Path, &Path, Option<&str>) -> Result<String, String> + 'a;

/// `fledge build --target T --lib static|shared`: one library for one target, as on this machine (with the header
/// next to it); for `ios` an xcframework of the device and the simulators, for `android` a folder with jniLibs/ABI/,
/// include/ and, with --jni, java/. Gives the JSON to print.
pub fn package(ts: &[Target], stem: &str, out: Option<&str>, shared: bool, jni: Option<&str>, dir: &Path, build: &BuildLib) -> Result<String, String> {
    let apple = ts.iter().any(|t| t.os != Os::Android);
    if apple && ts.iter().any(|t| t.os == Os::Android) {
        return Err("one --target is iOS or Android".into());
    }
    if apple && shared {
        return Err("iOS libraries are static here: --lib static (an xcframework with --target ios); an app links them into its own code".into());
    }
    let ext = if shared { "so" } else { "a" };
    let java = |hdr: &Path, base: &Path| -> Result<Option<PathBuf>, String> {
        let Some(class) = jni else { return Ok(None) };
        let h = std::fs::read_to_string(hdr).map_err(|e| format!("{}: {e}", hdr.display()))?;
        let (_, j) = crate::bind_c::jni(&h, stem, class)?;
        let f = base.join(format!("{}.java", class.replace('.', "/")));
        std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&f, j).map_err(|e| format!("{}: {e}", f.display()))?;
        Ok(Some(f))
    };
    let sub = |name: &str| -> Result<PathBuf, String> {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        Ok(d)
    };
    if ts.len() == 1 {
        let t = &ts[0];
        let o: PathBuf = out.map(PathBuf::from).unwrap_or_else(|| format!("lib{stem}.{ext}").into());
        if let Some(p) = o.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let r = build(t, &o, &sub("t0")?, jni)?;
        let hdr = o.with_file_name(format!("{stem}.h"));
        let j = java(&hdr, o.parent().unwrap_or(Path::new("")))?;
        return Ok(with(&r, &[("target", t.name())], j));
    }
    if !apple {
        // jniLibs/arm64-v8a/libNAME.so and so on: the folders an Android project (Gradle) takes as they are
        let root: PathBuf = out.map(PathBuf::from).unwrap_or_else(|| format!("{stem}-android").into());
        let mut first = String::new();
        for (i, t) in ts.iter().enumerate() {
            let d = root.join("jniLibs").join(t.abi());
            std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
            let r = build(t, &d.join(format!("lib{stem}.{ext}")), &sub(&format!("t{i}"))?, jni)?;
            if i == 0 {
                first = r;
            }
            // the header goes to include/
            let h = d.join(format!("{stem}.h"));
            let inc = root.join("include");
            std::fs::create_dir_all(&inc).map_err(|e| e.to_string())?;
            std::fs::rename(&h, inc.join(format!("{stem}.h"))).map_err(|e| format!("{}: {e}", h.display()))?;
        }
        let j = java(&root.join("include").join(format!("{stem}.h")), &root.join("java"))?;
        let abis: Vec<String> = ts.iter().map(|t| t.abi().to_string()).collect();
        return Ok(with(&first, &[("output", root.to_string_lossy().into_owned()), ("header", root.join("include").join(format!("{stem}.h")).to_string_lossy().into_owned()), ("abis", abis.join(","))], j));
    }
    // iOS: a static library per target; the simulators' in one fat file; then the xcframework
    let root: PathBuf = out.map(PathBuf::from).unwrap_or_else(|| format!("{stem}.xcframework").into());
    let mut first = String::new();
    let mut slices: Vec<(Os, PathBuf)> = vec![];
    for (i, t) in ts.iter().enumerate() {
        let d = sub(&format!("lib{i}"))?;
        let a = d.join(format!("lib{stem}.a"));
        let r = build(t, &a, &sub(&format!("t{i}"))?, None)?;
        if i == 0 {
            first = r;
        }
        slices.push((t.os, a));
    }
    let hdrs = sub("Headers")?;
    std::fs::copy(slices[0].1.with_file_name(format!("{stem}.h")), hdrs.join(format!("{stem}.h"))).map_err(|e| e.to_string())?;
    // `import NAME` in Swift
    std::fs::write(hdrs.join("module.modulemap"), format!("module {stem} {{\n    header \"{stem}.h\"\n    export *\n}}\n")).map_err(|e| e.to_string())?;
    let mut libs: Vec<PathBuf> = slices.iter().filter(|s| s.0 == Os::Ios).map(|s| s.1.clone()).collect();
    let sims: Vec<&PathBuf> = slices.iter().filter(|s| s.0 == Os::IosSim).map(|s| &s.1).collect();
    if sims.len() > 1 {
        let fat = sub("sim")?.join(format!("lib{stem}.a"));
        run(std::process::Command::new(xcrun(&["--find", "lipo"])?).arg("-create").args(&sims).arg("-output").arg(&fat))?;
        libs.push(fat);
    } else {
        libs.extend(sims.into_iter().cloned());
    }
    let _ = std::fs::remove_dir_all(&root);
    let mut cmd = std::process::Command::new("xcodebuild");
    cmd.arg("-create-xcframework");
    for l in &libs {
        cmd.arg("-library").arg(l).arg("-headers").arg(&hdrs);
    }
    run(cmd.arg("-output").arg(&root))?;
    Ok(with(&first, &[("output", root.to_string_lossy().into_owned()), ("header", String::new())], None))
}

/// The JSON of build_lib with some fields replaced or added (an empty value removes the field).
fn with(json: &str, set: &[(&str, String)], java: Option<PathBuf>) -> String {
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    // the fields of build_lib: "ok", "output", "header", "link" (an array): split at top-level commas
    let mut fields: Vec<(String, String)> = vec![];
    let mut push = |f: &str| {
        if let Some((k, v)) = f.split_once(':') {
            fields.push((k.trim().trim_matches('"').to_string(), v.trim().to_string()));
        }
    };
    let (mut depth, mut start, mut instr, mut esc) = (0, 0, false, false);
    for (i, c) in body.char_indices() {
        if instr {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                instr = false;
            }
            continue;
        }
        match c {
            '"' => instr = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&body[start..]);
    for (k, v) in set {
        fields.retain(|f| f.0 != *k);
        if !v.is_empty() {
            fields.push((k.to_string(), fledge::diag::esc(v)));
        }
    }
    if let Some(j) = java {
        fields.push(("java".into(), fledge::diag::esc(&j.to_string_lossy())));
    }
    format!("{{{}}}", fields.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect::<Vec<_>>().join(","))
}

/// `fledge build --target wasm32-emscripten --lib static`: the C of the library, for emcc, its header, and what its C
/// calls in JavaScript as an Emscripten library (src/js.rs). Gives the JSON.
pub fn emscripten_lib(p: &mut ast::Prog, stem: &str, out: Option<&str>, names: Option<String>, runtime: &str) -> Result<String, String> {
    if fledge::export::exports(p).is_empty() {
        return Err("this program has no `@export fn`: mark the functions that C calls, as in `@export fn add(a: int, b: int) -> int`".into());
    }
    crate::no_globals(p)?;
    if !p.native.cfiles.is_empty() {
        return Err(format!("a library for Emscripten is one C file: give {} to emcc yourself and leave out its `link` line", p.native.cfiles.join(", ")));
    }
    let out: PathBuf = out.map(PathBuf::from).unwrap_or_else(|| format!("{stem}.c").into());
    if out.extension().is_none_or(|e| e != "c") {
        return Err(format!("--target wasm32-emscripten writes C: -o must end in .c, not `{}`", out.display()));
    }
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    let pre = names.clone().unwrap_or(format!("{stem}_"));
    // a program may have several Fledge libraries, each with its own objects of JavaScript: no name of one is in another
    let own = crate::js::own_names(p, &pre);
    let head = format!("#ifndef __wasi__\n#define __wasi__ 1 // the runtime for WebAssembly\n#endif\n#define TN_JS 1\n#define TN_JS_LIB 1\n{runtime}");
    let lib = fledge::export::Lib { prefix: pre.clone(), names: names.unwrap_or_default(), shared: false, windows: false, debug: false };
    let mut u = cgen::emit_with(p, &head, &std_c, true, None, false, Some((&lib, stem)));
    let c = u.units.swap_remove(0).replace("fledge_js_", &format!("{pre}js_"));
    let js = crate::js::library(p, &own, &c, &pre)?;
    let file = |ext: &str| out.with_extension(ext);
    let mut wrote = vec![(out.clone(), &c), (file("h"), &u.header)];
    if let Some(js) = &js {
        wrote.push((file("js"), js));
    }
    for (path, text) in &wrote {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let e = |p: &Path| fledge::diag::esc(&p.to_string_lossy());
    let js = js.map(|_| format!(",\"js\":{}", e(&file("js")))).unwrap_or_default();
    Ok(format!("{{\"ok\":true,\"output\":{}{js},\"header\":{},\"target\":\"wasm32-emscripten\"}}", e(&out), e(&file("h"))))
}

/// `fledge build --target wasm32-browser --lib shared`: the library as a wasm module (a WASI reactor) whose exports
/// JavaScript calls, NAME.mjs that loads it and converts JS values (src/bind_c.rs), and the C header. Gives the JSON.
pub fn web_lib(p: &ast::Prog, stem: &str, dir: &Path, out: Option<&str>, keep: Option<&str>, runtime: &str) -> Result<String, String> {
    if fledge::export::exports(p).is_empty() {
        return Err("this program has no `@export fn`: mark the functions that JavaScript calls, as in `@export fn add(a: int, b: int) -> int`".into());
    }
    let out: PathBuf = out.map(PathBuf::from).unwrap_or_else(|| format!("{stem}.wasm").into());
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut std_c = String::new();
    for (name, code) in stdlib::STD_C.iter().filter(|m| p.native.std.iter().any(|n| n == m.0)) {
        std_c += &format!("\n// std/{name}.c\n{code}");
    }
    crate::no_globals(p)?;
    if !p.native.js.is_empty() {
        return Err("a library for the browser cannot link JavaScript (`link \"x.js\"`) yet; build a program: leave out --lib".into());
    }
    let pre = format!("{stem}_");
    let lib = fledge::export::Lib { prefix: pre.clone(), names: String::new(), shared: true, windows: false, debug: false };
    let u = cgen::emit_with(p, runtime, &std_c, true, None, false, Some((&lib, stem)));
    let file = out.file_name().unwrap().to_string_lossy().into_owned();
    let (shim, js, names) = crate::bind_c::js(&u.header, stem, &file);
    let c = format!("{}\n{shim}", u.units[0]);
    if let Some(keep) = keep {
        std::fs::write(keep, &c).map_err(|e| format!("cannot write {keep}: {e}"))?;
    }
    let src = dir.join("lib.c");
    std::fs::write(&src, &c).map_err(|e| e.to_string())?;
    let sdk = crate::wasm::sdk()?;
    let mut cmd = std::process::Command::new(sdk.join("bin/clang"));
    cmd.arg("--target=wasm32-wasip1").arg(format!("--sysroot={}", sdk.join("share/wasi-sysroot").display()));
    cmd.args(["-O3", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-fbracket-depth=8192", "-w", "-mexec-model=reactor"]);
    // runtime errors through setjmp/longjmp: the wasm exceptions every browser has, as wasm32-browser programs
    cmd.args(["-mllvm", "-wasm-enable-sjlj", "-mllvm", "-wasm-use-legacy-eh=true"]);
    cmd.args(["-Wl,-z,stack-size=1048576", "-Wl,--stack-first", "-Wl,--strip-all", "-Wl,--export=malloc", "-Wl,--export=free"]);
    for n in fledge::export::symbols(p, &pre, "").iter().chain(&names) {
        cmd.arg(format!("-Wl,--export={n}"));
    }
    cmd.arg(&src).args(&p.native.cfiles).args(["-lsetjmp", "-o"]).arg(&out);
    run(&mut cmd)?;
    let glue = out.with_extension("mjs");
    std::fs::write(&glue, js).map_err(|e| format!("{}: {e}", glue.display()))?;
    let header = out.with_file_name(format!("{stem}.h"));
    std::fs::write(&header, &u.header).map_err(|e| format!("{}: {e}", header.display()))?;
    let e = |p: &Path| fledge::diag::esc(&p.to_string_lossy());
    Ok(format!("{{\"ok\":true,\"output\":{},\"js\":{},\"header\":{},\"target\":\"wasm32-browser\"}}", e(&out), e(&glue), e(&header)))
}
