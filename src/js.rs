//! JavaScript interop for `fledge build --target wasm32-browser` (experimental, spec/interop.md): the glue that turns
//! the wasm imports of `extern fn`s of linked .js files and the exports of `@export fn`s into JavaScript calls,
//! converting texts, arrays, handles and function values on the way.
use fledge::ast::{Ext, Prog, Ty};
use std::fmt::Write;

pub struct Glue {
    /// `import * as j0 from "./x.js"` lines, at the top of the glue
    pub imports: String,
    /// the interop runtime and `imports.js`, inside `start`
    pub setup: String,
    /// the object of exported functions that `start` gives
    pub exports: String,
}

/// The name of a type in the glue (see F.in and F.out in js_glue.mjs).
fn code(t: &Ty) -> Option<String> {
    Some(match t {
        Ty::Int => "i32".into(),
        Ty::U32 => "u32".into(),
        Ty::Long => "i64".into(),
        Ty::U64 => "u64".into(),
        Ty::Float => "f64".into(),
        Ty::F32 => "f32".into(),
        Ty::Bool => "bool".into(),
        Ty::I8 => "i8".into(),
        Ty::U8 => "u8".into(),
        Ty::I16 => "i16".into(),
        Ty::U16 => "u16".into(),
        Ty::Ptr => "ptr".into(),
        Ty::Str => "str".into(),
        Ty::Void => "void".into(),
        Ty::Arr(x) => match code(x)?.as_str() {
            "str" | "void" => return None,
            c if c.starts_with('[') => return None,
            c => format!("[{c}"),
        },
        _ => return None,
    })
}

fn quoted(t: &Ty) -> Option<String> {
    code(t).map(|c| format!("\"{c}\""))
}

/// JavaScript value of wasm parameter `a` (and `n`, the length of a text or array) of type `t`.
fn param(t: &Ty, a: &str, n: &str) -> Option<String> {
    Some(match t {
        Ty::U32 => format!("{a} >>> 0"),
        Ty::Long => format!("Number({a})"),
        // wasm gives an i64 with a sign
        Ty::U64 => format!("Number(BigInt.asUintN(64, {a}))"),
        Ty::Bool => format!("{a} !== 0"),
        Ty::Ptr => format!("H.get({a})"),
        Ty::Str => format!("F.text({a}, {n})"),
        Ty::Arr(x) => format!("F.view(\"{}\", {a}, {n})", code(x)?),
        Ty::Fn(ps, r) => {
            let ps: Option<Vec<String>> = ps.iter().map(quoted).collect();
            format!("F.fn({a}, [{}], {})", ps?.join(", "), quoted(r)?)
        }
        t => {
            code(t)?;
            a.to_string()
        }
    })
}

/// The wasm value of the result `r` of a JavaScript function, for a Fledge result of type `t`.
fn result(t: &Ty, r: &str) -> Option<String> {
    Some(match t {
        Ty::Int => format!("{r} | 0"),
        Ty::U32 => format!("{r} >>> 0"),
        // the value must fit its type, as C gives it
        Ty::I8 => format!("{r} << 24 >> 24"),
        Ty::I16 => format!("{r} << 16 >> 16"),
        Ty::U8 => format!("{r} & 255"),
        Ty::U16 => format!("{r} & 65535"),
        Ty::Float | Ty::F32 => format!("+{r}"),
        Ty::Bool => format!("{r} ? 1 : 0"),
        Ty::Ptr => format!("H.put({r})"),
        t => format!("F.in({}, {r})", quoted(t)?),
    })
}

/// The names of the functions a wasm module imports from the module "js" (its import section).
pub fn imports(wasm: &[u8]) -> Vec<String> {
    fn leb(b: &[u8], i: &mut usize) -> usize {
        let (mut v, mut sh) = (0usize, 0);
        while *i < b.len() {
            let x = b[*i];
            *i += 1;
            v |= ((x & 0x7f) as usize) << sh;
            sh += 7;
            if x & 0x80 == 0 {
                break;
            }
        }
        v
    }
    let mut out = vec![];
    let mut i = 8;
    while i < wasm.len() {
        let id = wasm[i];
        i += 1;
        let size = leb(wasm, &mut i);
        let end = (i + size).min(wasm.len());
        if id == 2 {
            let n = leb(wasm, &mut i);
            for _ in 0..n {
                let mut name = || {
                    let l = leb(wasm, &mut i);
                    let s = String::from_utf8_lossy(&wasm[i.min(end)..(i + l).min(end)]).into_owned();
                    i += l;
                    s
                };
                let (m, f) = (name(), name());
                let kind = wasm.get(i).copied().unwrap_or(0);
                i += 1;
                match kind {
                    0 => {
                        leb(wasm, &mut i);
                    }
                    1 => {
                        i += 1;
                        let flags = leb(wasm, &mut i);
                        leb(wasm, &mut i);
                        if flags & 1 != 0 {
                            leb(wasm, &mut i);
                        }
                    }
                    2 => {
                        let flags = leb(wasm, &mut i);
                        leb(wasm, &mut i);
                        if flags & 1 != 0 {
                            leb(wasm, &mut i);
                        }
                    }
                    3 => i += 2,
                    _ => {
                        leb(wasm, &mut i);
                        leb(wasm, &mut i);
                    }
                }
                if m == "js" {
                    out.push(f);
                }
            }
        }
        i = end;
    }
    out
}

/// The parameters of the wasm import `x` and the statements that call `call` with them, converted. None: a type has no
/// value in JavaScript.
fn import(x: &Ext, call: &str) -> Option<(String, String)> {
    let (mut ps, mut args) = (vec![], vec![]);
    for (i, t) in x.params.iter().enumerate() {
        let (a, n) = (format!("a{i}"), format!("n{i}"));
        ps.push(a.clone());
        if matches!(t, Ty::Str | Ty::Arr(_)) {
            ps.push(n.clone());
        }
        args.push(param(t, &a, &n)?);
    }
    let call = format!("{call}({})", args.join(", "));
    let body = if x.ret == Ty::Void { format!("{call};") } else { format!("const r = {call}; return {};", result(&x.ret, "r")?) };
    Some((ps.join(", "), body))
}

fn no_value(f: &str) -> String {
    format!("`extern fn {f}` cannot be a JavaScript function: its types have no value in JavaScript")
}

/// Puts `pre` in front of the names of the JavaScript functions of `p`; gives the names there were.
pub fn own_names(p: &mut Prog, pre: &str) -> Vec<(String, String)> {
    let mut own: Vec<(String, String)> = vec![];
    for x in p.funcs.iter_mut().filter_map(|f| f.ext.as_mut()) {
        if p.native.js_syms.contains(&x.sym) && !x.sym.starts_with("fledge_js_") {
            let name = format!("{pre}{}", x.sym);
            if !own.iter().any(|o| o.0 == name) {
                own.push((name.clone(), x.sym.clone()));
            }
            x.sym = name;
        }
    }
    // the C generator passes the length of a text or array to these
    p.native.js_syms.extend(own.iter().map(|o| o.0.clone()));
    own
}

/// How often `text` has the word `name`.
fn words(text: &str, name: &str) -> usize {
    let part = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$');
    let b = text.as_bytes();
    text.match_indices(name).filter(|(i, _)| !part(i.checked_sub(1).and_then(|k| b.get(k))) && !part(b.get(i + name.len()))).count()
}

/// Whether the C `c` calls the imported function `name`: each has a function of its own around it, which may be all.
fn called(c: &str, name: &str) -> bool {
    let call = format!("x_{name}(");
    let Some(l) = c.lines().find(|l| l.starts_with("static ") && l.contains(&call)) else { return c.matches(&call).count() > 1 };
    let around = l.split('(').next().and_then(|h| h.rsplit([' ', '*']).next()).unwrap_or("");
    let own = c.lines().filter(|l| l.starts_with("static ") && l.split('(').next().is_some_and(|h| h.ends_with(around))).count();
    words(c, around) > own
}

/// The text of a linked module without `export` and without the functions, each in a line of its own, that neither
/// `used` nor the rest of the module names: std/webgpu.js has hundreds.
fn needed(text: &str, used: &[&str]) -> String {
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.contains("fledge_js_") && !l.trim_start().starts_with("//")).collect();
    loop {
        let all = lines.join("\n");
        let before = lines.len();
        lines.retain(|l| {
            let name = l.strip_prefix("export const ").filter(|_| l.ends_with(';')).and_then(|r| r.split([' ', '=']).next());
            name.is_none_or(|n| used.contains(&n) || words(&all, n) > words(l, n))
        });
        if lines.len() == before {
            return lines.iter().map(|l| format!("\t\t{}\n", l.strip_prefix("export ").unwrap_or(l))).collect();
        }
    }
}

/// The JavaScript of a library for Emscripten (`emcc --js-library`): the linked modules and the imports of its C `c`
/// inside one object, `PREjs`. `own`: see `own_names`.
pub fn library(p: &Prog, own: &[(String, String)], c: &str, pre: &str) -> Result<Option<String>, String> {
    if p.native.js.is_empty() {
        return Ok(None);
    }
    let used: Vec<&(String, String)> = own.iter().filter(|o| called(c, &o.0)).collect();
    let (mut modules, mut imports, mut entries) = (String::new(), String::new(), String::new());
    for (k, (file, text)) in p.native.js.iter().enumerate() {
        if text.lines().any(|l| l.starts_with("import ")) {
            return Err(format!("{file}: a JavaScript file of a library for Emscripten cannot `import` another: put the code into one file"));
        }
        let names = fledge::modules::js_exports(text);
        let here: Vec<&str> = used.iter().map(|u| u.1.as_str()).filter(|n| names.iter().any(|x| x == n)).collect();
        let _ = writeln!(modules, "\tconst j{k} = (() => {{\n{}\t\treturn {{ {} }};\n\t}})();", needed(text, &here), here.join(", "));
        for (name, js) in used.iter().filter(|u| here.contains(&u.1.as_str())) {
            let f = p.funcs.iter().find(|f| f.ext.as_ref().is_some_and(|x| x.sym == *name)).unwrap();
            let (ps, body) = import(f.ext.as_ref().unwrap(), &format!("j{k}.{js}")).ok_or_else(|| no_value(&f.name))?;
            let _ = writeln!(imports, "\t\t{js}({ps}) {{ {body} }},");
            let _ = writeln!(entries, "\t{name}__deps: [\"$PREjs\"],\n\t{name}: ({ps}) => PREjs.{js}({ps}),");
        }
    }
    let glue = include_str!("js_glue.mjs").replace("\t/*FLEDGE_JS_IMPORTS*/\n", "");
    let text = include_str!("js_emscripten.js").replace("/*GLUE*/\n", &glue).replace("/*ENTRIES*/\n", &entries).replace("/*IMPORTS*/\n", &imports);
    Ok(Some(text.replace("PRE", pre).replace("/*MODULES*/\n", &modules)))
}

/// `used`: the functions the module imports (see `imports`).
pub fn glue(p: &Prog, used: &[String]) -> Result<Glue, String> {
    let mut imports = String::new();
    let mods: Vec<Vec<String>> = p.native.js.iter().map(|(_, t)| fledge::modules::js_exports(t)).collect();
    for (k, (n, _)) in p.native.js.iter().enumerate() {
        let _ = writeln!(imports, "import * as j{k} from \"./{n}\";");
    }
    let mut table = String::new();
    let mut done = std::collections::HashSet::new();
    for f in &p.funcs {
        let Some(x) = &f.ext else { continue };
        if !p.native.js_syms.contains(&x.sym) || !used.contains(&x.sym) || !done.insert(x.sym.clone()) {
            continue;
        }
        if x.sym.starts_with("fledge_js_") {
            continue; // given by the glue itself (builtins)
        }
        let k = mods.iter().position(|m| m.contains(&x.sym)).unwrap();
        let (ps, body) = import(x, &format!("j{k}.{}", x.sym)).ok_or_else(|| no_value(&f.name))?;
        let _ = writeln!(table, "\t\t{}({ps}) {{ {body} }},", x.sym);
    }
    let setup = format!("{}\timports.js = {{\n\t\t...builtins,\n{table}\t}};\n", include_str!("js_glue.mjs").replace("\t/*FLEDGE_JS_IMPORTS*/\n", ""));
    let mut exports = String::from("{\n");
    for a in p.attrs.iter().filter(|a| a.name == "export") {
        let Some(f) = p.funcs.iter().find(|f| f.sp == a.on && f.ext.is_none()) else { continue };
        let name = a.args.first().cloned().unwrap_or_else(|| f.name.clone());
        let bad = || format!("`@export fn {}` cannot be called from JavaScript: it takes and gives numbers, bool, str, ptr and arrays of numbers", f.name);
        let ps: Option<Vec<String>> = f.locals[..f.nparams].iter().map(quoted).collect();
        let ps = ps.ok_or_else(bad)?;
        let r = quoted(&f.ret_ty).ok_or_else(bad)?;
        let _ = writeln!(exports, "\t\t{name}: (...a) => F.call(inst.exports.{name}, [{}], {r}, a, []),", ps.join(", "));
    }
    exports += "\t}";
    Ok(Glue { imports, setup, exports })
}
