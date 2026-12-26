//! Bindings of a library for other languages (experimental, spec/mobile.md), made from the header that `--lib`
//! writes, so that they follow src/export.rs: numbers, bool, enums without values, str and arrays of numbers cross;
//! other functions are listed as a comment (call them through the header).
//! - `--jni pkg.Class` with an Android library: JNI functions and the Java class that declares them.
//! - `--lib` with wasm32-browser: C functions with flat arguments that JavaScript can call, and their JS.
use std::fmt::Write;

/// A C type of the header as JNI and Java see it.
#[derive(Clone, PartialEq)]
enum J {
    /// jint, int, ... : the JNI type, the Java type, the C type
    Num(&'static str, &'static str, String),
    Bool,
    Str,
    /// an array of numbers: the C item type, the JNI letter name (Float), the Java item type
    Arr(String, &'static str, &'static str),
    Void,
}

fn num(c: &str) -> Option<(&'static str, &'static str)> {
    Some(match c {
        "int32_t" | "uint32_t" => ("jint", "int"),
        "int64_t" | "uint64_t" => ("jlong", "long"),
        "int16_t" | "uint16_t" => ("jshort", "short"),
        "int8_t" | "uint8_t" => ("jbyte", "byte"),
        "double" => ("jdouble", "double"),
        "float" => ("jfloat", "float"),
        _ => return None,
    })
}

/// Enums without values are `typedef uint8_t Shape;` in the header.
fn kind(c: &str, enums: &[(String, String)]) -> Option<J> {
    let c = c.trim();
    if let Some((_, base)) = enums.iter().find(|(n, _)| n == c) {
        return kind(base, enums);
    }
    if let Some((j, t)) = num(c) {
        return Some(J::Num(j, t, c.into()));
    }
    Some(match c {
        "bool" => J::Bool,
        "fl_str" => J::Str,
        "void" => J::Void,
        _ => {
            let item = c.strip_prefix("fl_arr_")?;
            let ci = match item {
                "int" => "int32_t",
                "long" => "int64_t",
                "f64" => "double",
                "f32" => "float",
                "u8" | "byte" => "uint8_t",
                "i8" | "sbyte" => "int8_t",
                "short" | "i16" => "int16_t",
                _ => return None,
            };
            let (j, t) = num(ci)?;
            let name = &j[1..]; // "float" from jfloat
            let cap: &'static str = match name {
                "int" => "Int",
                "long" => "Long",
                "short" => "Short",
                "byte" => "Byte",
                "double" => "Double",
                _ => "Float",
            };
            J::Arr(format!("{c}|{ci}"), cap, t)
        }
    })
}

fn jni_name(s: &str) -> String {
    // JNI escapes: _ is _1
    s.chars().map(|c| if c == '_' { "_1".to_string() } else if c == '.' { "_".to_string() } else { c.to_string() }).collect()
}

/// A function of the header: result type, name, parameters (type, name).
type Proto = (String, String, Vec<(String, String)>);

/// The enums (name, C type) and functions of a header of src/export.rs.
fn parse(header: &str) -> (Vec<(String, String)>, Vec<Proto>) {
    let mut enums: Vec<(String, String)> = vec![];
    let mut protos: Vec<Proto> = vec![];
    for l in header.lines() {
        let l = l.trim();
        if let Some(t) = l.strip_prefix("typedef ") {
            // typedef uint8_t Shape;
            let t = t.trim_end_matches(';');
            if let Some((base, name)) = t.rsplit_once(' ') {
                if num(base).is_some() {
                    enums.push((name.to_string(), base.to_string()));
                }
            }
            continue;
        }
        if l.starts_with('#') || l.starts_with("/*") || l.starts_with('*') || l.starts_with("static") || !l.contains('(') {
            continue;
        }
        let Some(semi) = l.find(");") else { continue };
        let sig = &l[..semi + 1];
        let Some(open) = sig.find('(') else { continue };
        let head = sig[..open].trim();
        let Some(sp) = head.rfind([' ', '*']) else { continue };
        let (ret, name) = (head[..sp + 1].trim().to_string(), head[sp + 1..].to_string());
        let args = &sig[open + 1..sig.len() - 1];
        let mut ps = vec![];
        if args.trim() != "void" && !args.trim().is_empty() {
            for a in args.split(',') {
                let a = a.trim();
                let Some(sp) = a.rfind([' ', '*']) else { continue };
                ps.push((a[..sp + 1].trim().to_string(), a[sp + 1..].to_string()));
            }
        }
        protos.push((ret, name, ps));
    }
    (enums, protos)
}

/// The JNI C file and the Java file for `class` (com.example.Physics) from the header text of library `stem`.
pub fn jni(header: &str, stem: &str, class: &str) -> Result<(String, String), String> {
    let (pkg, cls) = match class.rsplit_once('.') {
        Some((p, c)) => (p, c),
        None => ("", class),
    };
    if cls.is_empty() || !class.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !p.starts_with(|c: char| c.is_ascii_digit())) {
        return Err(format!("--jni takes a Java class name such as com.example.Physics, not `{class}`"));
    }
    let (enums, protos) = parse(header);
    let mut c = String::new();
    let _ = writeln!(c, "/* JNI functions of {class} for the Fledge library {stem}, made by `fledge build --lib shared --jni`. Do not edit. */");
    let _ = writeln!(c, "#include <jni.h>\n#include <stdlib.h>\n#include \"{stem}.h\"\n");
    let mut java = String::new();
    if !pkg.is_empty() {
        let _ = writeln!(java, "package {pkg};\n");
    }
    let _ = writeln!(java, "/** The Fledge library {stem}, made by `fledge build --lib shared --jni {class}`. Do not edit. */");
    let _ = writeln!(java, "public final class {cls} {{\n    static {{ System.loadLibrary(\"{stem}\"); }}\n    private {cls}() {{}}\n");
    let mut skipped = vec![];
    let mangled = format!("Java_{}_", jni_name(class));
    let lib_fns = fledge::export::LIB_FUNCTIONS.map(|f| format!("{stem}_{f}"));
    for (ret, name, ps) in &protos {
        if name == &format!("{stem}_error") {
            let _ = writeln!(c, "JNIEXPORT jstring JNICALL {mangled}error(JNIEnv *env, jclass cls) {{\n\t(void)cls;\n\tconst char *e = {name}();\n\treturn e ? (*env)->NewStringUTF(env, e) : NULL;\n}}\n");
            let _ = writeln!(java, "    /** After a call on this thread: null, the text of `fail`, or the JSON of a runtime error. */\n    public static native String error();");
            continue;
        }
        if name == &format!("{stem}_error_code") {
            let _ = writeln!(c, "JNIEXPORT jint JNICALL {mangled}errorCode(JNIEnv *env, jclass cls) {{\n\t(void)env; (void)cls;\n\treturn {name}();\n}}\n");
            let _ = writeln!(java, "    public static native int errorCode();");
            continue;
        }
        if lib_fns.contains(name) {
            continue;
        }
        let r = kind(ret, &enums);
        let pk: Option<Vec<J>> = ps.iter().map(|(t, _)| kind(t, &enums).filter(|k| *k != J::Void)).collect();
        let (Some(r), Some(pk)) = (r, pk) else {
            skipped.push(name.clone());
            continue;
        };
        if matches!(r, J::Arr(..)) {
            skipped.push(name.clone());
            continue;
        }
        let jt = |k: &J| -> (String, String) {
            match k {
                J::Num(j, t, _) => (j.to_string(), t.to_string()),
                J::Bool => ("jboolean".into(), "boolean".into()),
                J::Str => ("jstring".into(), "String".into()),
                J::Arr(_, cap, t) => (format!("j{}Array", cap.to_lowercase()), format!("{t}[]")),
                J::Void => ("void".into(), "void".into()),
            }
        };
        let (rj, rjava) = jt(&r);
        let mut cps = String::new();
        let mut jps = vec![];
        let mut pre = String::new();
        let mut post = String::new();
        let mut args = vec![];
        for (k, (kk, (_, pn))) in pk.iter().zip(ps).enumerate() {
            let (j, t) = jt(kk);
            let _ = write!(cps, ", {j} p{k}");
            jps.push(format!("{t} {pn}"));
            match kk {
                J::Num(_, _, ct) => args.push(format!("({ct})p{k}")),
                J::Bool => args.push(format!("p{k} != 0")),
                J::Str => {
                    let _ = writeln!(pre, "\tconst char *s{k} = p{k} ? (*env)->GetStringUTFChars(env, p{k}, NULL) : \"\";");
                    let _ = writeln!(post, "\tif (p{k}) (*env)->ReleaseStringUTFChars(env, p{k}, s{k});");
                    args.push(format!("fl_cstr(s{k})"));
                }
                J::Arr(both, cap, _) => {
                    let (cty, ci) = both.split_once('|').unwrap();
                    // the items in place (or a copy that is written back): Fledge changes them as C would see
                    let _ = writeln!(pre, "\tj{l} *e{k} = p{k} ? (*env)->Get{cap}ArrayElements(env, p{k}, NULL) : NULL;\n\tjsize n{k} = p{k} ? (*env)->GetArrayLength(env, p{k}) : 0;", l = cap.to_lowercase());
                    let _ = writeln!(post, "\tif (p{k}) (*env)->Release{cap}ArrayElements(env, p{k}, e{k}, 0);");
                    args.push(format!("({cty}){{ ({ci} *)e{k}, n{k} }}"));
                }
                J::Void => {}
            }
        }
        let call = format!("{name}({})", args.join(", "));
        let _ = writeln!(c, "JNIEXPORT {rj} JNICALL {mangled}{}(JNIEnv *env, jclass cls{cps}) {{\n\t(void)env; (void)cls;", jni_name(name));
        c.push_str(&pre);
        match &r {
            J::Void => {
                let _ = writeln!(c, "\t{call};");
                c.push_str(&post);
            }
            J::Str => {
                let _ = writeln!(c, "\tfl_str r = {call};");
                c.push_str(&post);
                c.push_str("\treturn r.ptr ? (*env)->NewStringUTF(env, r.ptr) : NULL;\n");
            }
            J::Bool => {
                let _ = writeln!(c, "\tjboolean r = {call} ? JNI_TRUE : JNI_FALSE;");
                c.push_str(&post);
                c.push_str("\treturn r;\n");
            }
            _ => {
                let _ = writeln!(c, "\t{rj} r = ({rj}){call};");
                c.push_str(&post);
                c.push_str("\treturn r;\n");
            }
        }
        c.push_str("}\n\n");
        let _ = writeln!(java, "    public static native {rjava} {name}({});", jps.join(", "));
    }
    if !skipped.is_empty() {
        let _ = writeln!(java, "\n    // Not here (structs, function values, `?` and `!` results): {}. Call them from C through {stem}.h.", skipped.join(", "));
    }
    java.push_str("}\n");
    Ok((c, java))
}

/// For the browser: C functions with flat arguments (`fljs_NAME`, exported from the wasm module) and the JavaScript
/// module that loads the library and calls them with JS values. Gives (C, JS, names of the C functions).
pub fn js(header: &str, stem: &str, wasm_file: &str) -> (String, String, Vec<String>) {
    let (enums, protos) = parse(header);
    let mut c = format!("/* functions of {stem} for JavaScript (fledge build --target wasm32-browser --lib) */\n");
    // a text may hold a zero byte: its length goes with it
    c.push_str("static int32_t fljs_n;\n__attribute__((export_name(\"fljs_text_len\"))) int32_t fljs_text_len(void) { return fljs_n; }\n");
    let mut fns = String::new();
    let mut names = vec!["fljs_text_len".to_string()];
    let mut skipped = vec![];
    let lib_fns = fledge::export::LIB_FUNCTIONS.map(|f| format!("{stem}_{f}"));
    // the typed array of a C item type
    let typed = |ci: &str| match ci {
        "float" => "Float32Array",
        "double" => "Float64Array",
        "int64_t" => "BigInt64Array",
        "int16_t" => "Int16Array",
        "int8_t" => "Int8Array",
        "uint8_t" => "Uint8Array",
        _ => "Int32Array",
    };
    for (ret, name, ps) in &protos {
        if name == &format!("{stem}_error") {
            let _ = writeln!(c, "__attribute__((export_name(\"fljs_error\"))) const char *fljs_error(void) {{ return {name}(); }}");
            names.push("fljs_error".to_string());
            fns.push_str("\t\t/** null after a call that worked, else the text of `fail` or the JSON of a runtime error */\n\t\terror: () => cstr(x.fljs_error()),\n");
            continue;
        }
        if lib_fns.contains(name) {
            continue;
        }
        let r = kind(ret, &enums);
        let pk: Option<Vec<J>> = ps.iter().map(|(t, _)| kind(t, &enums).filter(|k| *k != J::Void)).collect();
        let (Some(r), Some(pk)) = (r, pk) else {
            skipped.push(name.clone());
            continue;
        };
        if matches!(r, J::Arr(..)) {
            skipped.push(name.clone());
            continue;
        }
        let cret = match &r {
            J::Num(_, _, ct) => ct.clone(),
            J::Bool => "int32_t".into(),
            J::Str => "const char *".into(),
            _ => "void".into(),
        };
        let mut cps = vec![];
        let mut args = vec![];
        let mut jps = vec![];
        let mut pre = String::new();
        let mut post = String::new();
        let mut jargs = vec![];
        for (k, (kk, (_, pn))) in pk.iter().zip(ps).enumerate() {
            let pn = format!("{pn}_");
            jps.push(pn.clone());
            match kk {
                J::Num(_, _, ct) => {
                    cps.push(format!("{ct} p{k}"));
                    args.push(format!("p{k}"));
                    jargs.push(if ct.contains("64") { format!("BigInt({pn})") } else { pn.clone() });
                }
                J::Bool => {
                    cps.push(format!("int32_t p{k}"));
                    args.push(format!("p{k} != 0"));
                    jargs.push(format!("{pn} ? 1 : 0"));
                }
                J::Str => {
                    cps.push(format!("const char *p{k}, int32_t n{k}"));
                    args.push(format!("(fl_str){{ p{k}, n{k} }}"));
                    let _ = writeln!(pre, "\t\t\tconst s{k} = enc.encode({pn}), m{k} = x.malloc(s{k}.length + 1);\n\t\t\tu8(m{k}, s{k}.length + 1).set([...s{k}, 0]);");
                    let _ = writeln!(post, "\t\t\tx.free(m{k});");
                    jargs.push(format!("m{k}, s{k}.length"));
                }
                J::Arr(both, _, _) => {
                    let (cty, ci) = both.split_once('|').unwrap();
                    let t = typed(ci);
                    cps.push(format!("{ci} *p{k}, int32_t n{k}"));
                    args.push(format!("({cty}){{ p{k}, n{k} }}"));
                    // the items are copied in and back: Fledge changes them in place, as C sees them
                    let _ = writeln!(pre, "\t\t\tconst a{k} = ArrayBuffer.isView({pn}) ? {pn} : {t}.from({pn}), m{k} = x.malloc(a{k}.byteLength || 1);\n\t\t\tnew {t}(x.memory.buffer, m{k}, a{k}.length).set(a{k});");
                    let _ = writeln!(post, "\t\t\ta{k}.set(new {t}(x.memory.buffer, m{k}, a{k}.length));\n\t\t\tx.free(m{k});");
                    jargs.push(format!("m{k}, a{k}.length"));
                }
                J::Void => {}
            }
        }
        let call = format!("{name}({})", args.join(", "));
        let body = match &r {
            J::Void => format!("{call};"),
            J::Str => format!("fl_str r = {call}; fljs_n = (int32_t)r.len; return r.ptr;"),
            J::Bool => format!("return {call} ? 1 : 0;"),
            _ => format!("return {call};"),
        };
        let _ = writeln!(c, "__attribute__((export_name(\"fljs_{name}\"))) {cret} fljs_{name}({}) {{ {body} }}", if cps.is_empty() { "void".into() } else { cps.join(", ") });
        names.push(format!("fljs_{name}"));
        let conv = match &r {
            J::Str => "r ? dec.decode(u8(r, x.fljs_text_len())) : null",
            J::Bool => "r !== 0",
            // wasm gives an i64 with a sign
            J::Num(_, _, ct) if ct == "uint64_t" => "BigInt.asUintN(64, r)",
            _ => "r",
        };
        let _ = writeln!(fns, "\t\t{name}({}) {{\n{pre}\t\t\tconst r = x.fljs_{name}({});\n{post}\t\t\treturn {conv};\n\t\t}},", jps.join(", "), jargs.join(", "));
    }
    let note = if skipped.is_empty() { String::new() } else { format!("// Not here (structs, function values, `?` and `!` results): {}.\n", skipped.join(", ")) };
    let js = JS.replace("PROGRAM.wasm", wasm_file).replace("STEM", stem).replace("\t\t// FUNCTIONS\n", &fns).replace("// NOTE\n", &note);
    (c, js, names)
}

/// The JavaScript module of a library for the browser; FUNCTIONS are filled in.
const JS: &str = include_str!("wasm_lib.mjs");
