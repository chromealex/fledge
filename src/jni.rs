//! `--jni pkg.Class` with an Android library (experimental, spec/mobile.md): JNI functions for the exported
//! functions of the header that `--lib` writes, and the Java class that declares them. Made from the header itself,
//! so that it follows src/export.rs: numbers, bool, enums without values, str and arrays of numbers cross; other
//! functions are listed in the class as a comment (call them from your own JNI C through the header).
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

/// The JNI C file and the Java file for `class` (com.example.Physics) from the header text of library `stem`.
pub fn emit(header: &str, stem: &str, class: &str) -> Result<(String, String), String> {
    let (pkg, cls) = match class.rsplit_once('.') {
        Some((p, c)) => (p, c),
        None => ("", class),
    };
    if cls.is_empty() || !class.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !p.starts_with(|c: char| c.is_ascii_digit())) {
        return Err(format!("--jni takes a Java class name such as com.example.Physics, not `{class}`"));
    }
    let mut enums: Vec<(String, String)> = vec![];
    let mut protos: Vec<(String, String, Vec<(String, String)>)> = vec![];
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
        let Some(sp) = head.rfind(|c: char| c == ' ' || c == '*') else { continue };
        let (ret, name) = (head[..sp + 1].trim().to_string(), head[sp + 1..].to_string());
        let args = &sig[open + 1..sig.len() - 1];
        let mut ps = vec![];
        if args.trim() != "void" && !args.trim().is_empty() {
            for a in args.split(',') {
                let a = a.trim();
                let Some(sp) = a.rfind(|c: char| c == ' ' || c == '*') else { continue };
                ps.push((a[..sp + 1].trim().to_string(), a[sp + 1..].to_string()));
            }
        }
        protos.push((ret, name, ps));
    }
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
    let lib_fns = ["init", "keep", "thread_end", "error", "error_code", "on_error"].map(|f| format!("{stem}_{f}"));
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
