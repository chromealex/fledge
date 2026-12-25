//! Capabilities (EXPERIMENTAL, spec/permissions.md): what a program may do outside itself. The main file declares
//! them in its header, `allow net:api.example.com, read:./data`; `fledge run --allow LIST` grants more, and an
//! embedding host grants them with `fledge_allow`. Without any of these a program may do everything, as before.
//!
//! Compile time: a use of a standard function, a built-in or an `extern fn` that needs a capability the program
//! does not have is FDG0018, with a fix that adds it to the `allow` line. Run time: the C runtime gets the list
//! (`tn_caps_set`) and checks paths, hosts and names where the work is done (FDG1027).
use crate::stdlib::module_of;
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::modules::Files;

pub const READ: u8 = 1;
pub const WRITE: u8 = 2;
pub const NET: u8 = 4;
pub const PROCESS: u8 = 8;
pub const ENV: u8 = 16;
pub const FFI: u8 = 32;
pub const LLM: u8 = 64;
pub const DEVICE: u8 = 128;
pub const ALL: u8 = 255;

/// Names in `allow` lines and --allow, what they give, and whether they take `:ARG`.
pub const NAMES: &[(&str, u8, bool)] = &[
    ("fs", READ | WRITE, true),
    ("read", READ, true),
    ("write", WRITE, true),
    ("net", NET, true),
    ("process", PROCESS, false),
    ("env", ENV, true),
    ("ffi", FFI, false),
    ("llm", LLM, false),
    ("device", DEVICE, false),
];

/// The capabilities that public functions of standard modules need: module, functions, capabilities.
/// For others it is what their calls need (C_TABLE below). A module whose functions all need it has "*".
const TABLE: &[(&str, &str, u8)] = &[
    ("audio", "read", READ),
    ("audio", "write", WRITE),
    ("audio", "play record", DEVICE),
    ("c", "*", FFI),
    ("com", "*", FFI),
    ("config", "reader", READ),
    ("collections", "*", 0),
    ("csv", "open", READ),
    ("fixed", "*", 0),
    ("fs", "list walk walk_info info exists is_dir lines read", READ),
    ("fs", "make_dir remove rename temp_file temp_dir", WRITE),
    ("fs", "copy", READ | WRITE),
    ("html", "*", 0),
    ("http", "serve serve_with start start_with send open get post", NET),
    ("http", "start_tls serve_tls", NET | READ),
    ("image", "read", READ),
    ("image", "write", WRITE),
    ("json", "*", 0),
    ("llm", "ask chat stream run", LLM),
    ("js", "*", FFI),
    ("log", "to_file", WRITE),
    ("mail", "send", NET),
    ("objc", "*", FFI),
    ("postgres", "open open_pool", NET),
    ("process", "run pipe shell", PROCESS),
    ("process", "env set_env unset_env", ENV),
    ("process", "cd", READ),
    ("simd", "*", 0),
    ("sqlite", "open", READ | WRITE),
    ("url", "*", 0),
    ("vector", "*", 0),
    ("vk", "*", FFI),
    ("webgl", "*", FFI),
    ("webgpu", "*", FFI),
    ("websocket", "serve start connect", NET),
    ("websocket", "start_tls serve_tls", NET | READ),
    ("window", "open open_gpu", DEVICE),
    ("window", "offscreen", 0),
    ("zip", "list read read_all read_max read_all_max", READ),
    ("zip", "extract extract_max", READ | WRITE),
    ("zip", "write", WRITE),
];

/// The C functions of every standard module and the capabilities they need: module, functions, capabilities.
/// Each one is named here, also those that need none: a test below fails when one is missing.
const C_TABLE: &[(&str, &str, u8)] = &[
    ("audio", "_load", READ),
    ("audio", "_write_wav", WRITE),
    ("audio", "_play _record", DEVICE),
    ("audio", "_error _null _frames _channels _rate _take _tone _noise _mix _gain playing stop _sleep", 0),
    ("c", "*", FFI),
    ("cli", "_eprint", 0),
    ("com", "*", FFI),
    ("crypto", "sodium_init sodium_bin2hex sodium_bin2base64 sodium_memcmp randombytes_buf crypto_hash_sha512 \
        _sha256 _blake2b _at _room _in _finished crypto_auth_hmacsha256_statebytes \
        crypto_auth_hmacsha256_init crypto_auth_hmacsha256_update crypto_auth_hmacsha256_final \
        crypto_auth_hmacsha512_statebytes crypto_auth_hmacsha512_init crypto_auth_hmacsha512_update \
        crypto_auth_hmacsha512_final crypto_pwhash_argon2id_str crypto_pwhash_argon2id_str_verify \
        crypto_pwhash_argon2id_opslimit_interactive crypto_pwhash_argon2id_memlimit_interactive \
        crypto_sign_ed25519_keypair crypto_sign_ed25519_detached crypto_sign_ed25519_verify_detached \
        crypto_secretbox_xchacha20poly1305_easy crypto_secretbox_xchacha20poly1305_open_easy", 0),
    ("csv", "_file", READ),
    ("csv", "_oserror _row _field _where _system _close _none _is_null", 0),
    ("encoding", "_base64 _hex _from_base64 _from_hex _bad _put _cget _is_utf8 _f32_bits _f64_bits _f32_from \
        _f64_from _bget", 0),
    ("fs", "_list _files _stat _kind _is_link _lines", READ),
    ("fs", "_mkdir _unlink _rmdir _remove_tree _rename _write _temp", WRITE),
    ("fs", "_copy _clone", READ | WRITE),
    ("fs", "_read", READ),
    ("fs", "_text _error _last_errno _system _line _next_line _lines_close _null _read_failed _files_close _files_next _file", 0),
    ("http", "_send _open _serve _start", NET),
    ("http", "_read _stream_error _close _keep _start_error _port _stop", 0),
    ("image", "_load", READ),
    ("image", "_write", WRITE),
    ("image", "_decode _encode _encode_small _buf_w _buf_h _buf_len _buf_take _resize _gray _paste _crop _fill _is_null \
        _error", 0),
    ("inflate", "_new _free _null _is_null _guess _all _step _copy _used _made _status _text _exact _into_text", 0),
    ("js", "*", FFI),
    ("json", "_out _raw _text _int _item _field _key _end _take \
        _plain _closing _unescape _rows _number _whole _same _slot", 0),
    ("jobs", "_add _cancel wait count", 0),
    ("llm", "_getenv", ENV),
    ("llm", "_net", LLM),
    ("llm", "_get _text _count_l _valid _quote _piece _buf _add _whole _drop _size _add_range _add_quoted", 0),
    ("log", "_to", WRITE),
    ("log", "_enabled _set_level _set_json _is_json _why _time _line", 0),
    ("mail", "_send", NET),
    ("math", "sin cos tan asin acos atan atan2 pow exp log log2 log10 ceil trunc round hypot sinf cosf tanf \
        asinf acosf atanf atan2f powf expf logf log2f log10f ceilf truncf roundf hypotf _sin2 _cos2 _sin2f _cos2f", 0),
    ("objc", "*", FFI),
    ("postgres", "PQconnectdb PQreset _nb_connect _nb_reset", NET),
    ("postgres", "PQstatus PQfinish PQerrorMessage PQexec PQprepare PQexecPrepared PQresultStatus \
        PQresultErrorMessage PQclear PQntuples PQnfields PQfname PQftype PQgetvalue PQgetisnull \
        PQcmdTuples PQlibVersion _null _is_null _params _param _params_free _one _allow _batch _result _was_reset _results_free \
        _slots _take _give _find _number _mark _forget _all_closed _hold _resume _tx _tx_reading _tx_begin _tx_end _keep _conn_is _keep_pool _can_wait _nb_exec _nb_exec_prepared _nb_prepare _nb_result _late _unnamed \
        PQsendQuery PQsendQueryPrepared PQsetSingleRowMode _chunks PQgetResult", 0),
    ("process", "_cd", READ),
    ("process", "_run", PROCESS),
    ("process", "_has_env _env _set_env _unset_env", ENV),
    ("process", "_out _err _why pid cwd", 0),
    ("prop", "_draw _note _cases _reject _int _long _f64 gen_int gen_long gen_u64 gen_f64 gen_f32 gen_index \
        gen_in _more", 0),
    ("random", "seed bits f64 _int _shuffle _index", 0),
    ("reflect", "_f64_bits _f64_from _f32_bits _f32_from", 0),
    ("regex", "_error _groups _group _run _take _count _step _replace _same", 0),
    ("sqlite", "sqlite3_open_v2", READ | WRITE),
    ("sqlite", "sqlite3_close_v2 sqlite3_errmsg sqlite3_busy_timeout sqlite3_exec sqlite3_prepare_v2 \
        sqlite3_finalize sqlite3_reset sqlite3_clear_bindings sqlite3_step sqlite3_bind_parameter_count \
        sqlite3_bind_null sqlite3_bind_int64 sqlite3_bind_double sqlite3_bind_text sqlite3_bind_blob \
        sqlite3_column_count sqlite3_column_type sqlite3_column_int64 sqlite3_column_double \
        sqlite3_column_text sqlite3_column_blob sqlite3_column_bytes sqlite3_column_name \
        sqlite3_changes64 sqlite3_last_insert_rowid sqlite3_libversion free _null _is_null _transient _keep \
        _dup _blank _copy _allow _limited sqlite3_limit _cache_get _cache_put _cache_take _cache_pop \
        sqlite3_get_autocommit sqlite3_set_last_insert_rowid db_new db_gen db_free c_enter c_leave leave_row leave_insert cache_at changes row_other db_handle \
        db_cache db_row db_last rows_new rows_gen rows_st late db_keep", 0),
    ("terminal", "_isatty _color_on _size _raw _strip _codes _progress write set_color key", 0),
    ("time", "now monotonic sleep make duration _offset _split _format _parse", 0),
    ("unicode", "_len _width _change _starts _codes is_letter is_digit is_space", 0),
    ("vk", "*", FFI),
    ("webgl", "*", FFI),
    ("webgpu", "*", FFI),
    ("websocket", "_connect _serve _start", NET),
    ("websocket", "_receive _send _close _is_open _start_error _port _stop", 0),
    ("window", "_open _open_gpu", DEVICE),
    ("window", "_null _bytes _frame _close _key _mouse _button _feed_key _feed_mouse _clear _pixel _rect _line _circle \
        _text _error _native_kind _native_ptr _pixel_size _resized time", 0),
    ("zip", "zip_open _is_link", READ),
    ("zip", "_mkdir", WRITE),
    ("zip", "zlibVersion deflateInit2_ deflate deflateEnd _zsize _stream _gzip_room _gzip \
        _feed _out_room _out_text _room _room_text _fread _msg _stream_free _copy _drop _in_place _is_null zip_close zip_discard \
        zip_strerror zip_error_init_with_code zip_error_strerror zip_error_fini zip_get_num_entries \
        zip_get_name zip_name_locate zip_stat_index zip_fopen_index zip_fread zip_fclose \
        zip_source_buffer zip_source_free zip_file_add _allow _odd", 0),
];

/// The C functions that a program may call itself, because they are documented. All others are for the code of
/// their module, which checks what it gives them. The modules in `raw` are C interfaces as a whole.
const C_PUBLIC: &[(&str, &str)] = &[
    ("audio", "playing stop"),
    ("jobs", "wait count"),
    ("math", "*"),
    ("process", "pid cwd"),
    ("random", "seed bits f64"),
    ("terminal", "write set_color key"),
    ("time", "now monotonic sleep make duration"),
    ("unicode", "is_letter is_digit is_space"),
    ("window", "time"),
];
/// Whether a program works with the C pointers of this standard module itself.
pub fn raw(module: &str) -> bool {
    matches!(module, "c" | "com" | "js" | "objc" | "vk" | "webgl" | "webgpu")
}
/// Whether a value of type `t` holds a C pointer. `wrapped`: what an enum made for `T?` or `T!` holds.
fn holds_ptr(t: &Ty, wrapped: &dyn Fn(usize) -> Vec<Ty>) -> bool {
    match t {
        Ty::Ptr => true,
        Ty::Arr(x) => holds_ptr(x, wrapped),
        Ty::Map(k, v) => holds_ptr(k, wrapped) || holds_ptr(v, wrapped),
        Ty::Fn(a, r) => a.iter().any(|x| holds_ptr(x, wrapped)) || holds_ptr(r, wrapped),
        Ty::Enum(i, _) => wrapped(*i).iter().any(|x| holds_ptr(x, wrapped)),
        _ => false,
    }
}
/// Whether a function of a standard module is only for the standard modules: C functions that are not documented,
/// and functions that take or give C pointers. `types`: its parameters and its result.
pub fn own_function(module: &str, name: &str, c: bool, types: &[Ty], wrapped: &dyn Fn(usize) -> Vec<Ty>) -> bool {
    let module = module_of(module);
    let public = || C_PUBLIC.iter().any(|t| t.0 == module && (t.1 == "*" || t.1.split(' ').any(|n| n == name)));
    !raw(module) && (c && !public() || types.iter().any(|t| holds_ptr(t, wrapped)))
}
/// The same for a field of type `t` of a struct of a standard module.
pub fn own_field(module: &str, owner: &str, t: &Ty, wrapped: &dyn Fn(usize) -> Vec<Ty>) -> bool {
    let module = module_of(module);
    // window.native gives these, for the module of a GPU API
    !raw(module) && (module, owner) != ("window", "Native") && holds_ptr(t, wrapped)
}

/// What function `name` of standard module `module` needs, when a table names it: the C functions with `c`.
fn listed(module: &str, name: &str, c: bool) -> Option<u8> {
    let module = module_of(module);
    let of = |t: &&(&str, &str, u8)| t.0 == module && (t.1 == "*" || t.1.split_whitespace().any(|n| n == name));
    if c { C_TABLE } else { TABLE }.iter().filter(of).map(|t| t.2).reduce(|a, b| a | b)
}

/// The name in the source: without the file, or the types of an instance.
fn plain(name: &str) -> &str {
    let n = name.split('[').next().unwrap_or(name);
    n.rsplit('.').next().unwrap_or(n)
}

/// What each function of the program needs, for those of the standard modules: as a table above says, else all
/// that its calls need. 0 for functions of the program itself.
/// Without `table`, the one of public functions does not count (for the test below).
fn std_needs(files: &Files, p: &Prog, table: bool) -> Vec<u8> {
    let mut out = vec![0; p.funcs.len()];
    let mut open = vec![];
    for (k, f) in p.funcs.iter().enumerate() {
        let file = &files.all[files.at(f.sp.s)];
        if !file.std {
            continue;
        }
        let name = plain(&f.name);
        let known = if table { listed(&file.path, name, false) } else { None };
        if let Some(bits) = known.or_else(|| f.ext.as_ref().and_then(|_| listed(&file.path, name, true))) {
            out[k] = bits;
            continue;
        }
        let mut calls = vec![];
        let mut on = |e: &Expr| match target(e) {
            Some(Target::User(i, ..)) => calls.push(i),
            Some(Target::Builtin(bits, ..)) => out[k] |= bits,
            None => {}
        };
        f.body.iter().for_each(|s| each_stmt_expr(s, &mut on));
        open.push((k, calls));
    }
    loop {
        let mut more = false;
        for (k, calls) in &open {
            let bits = calls.iter().fold(out[*k], |a, i| a | out[*i]);
            more |= bits != out[*k];
            out[*k] = bits;
        }
        if !more {
            return out;
        }
    }
}

/// What an expression uses: a function, with its place and the first argument of a call, or a built-in that
/// needs a capability.
enum Target<'a> {
    User(usize, Span, Option<&'a Expr>),
    Builtin(u8, &'static str, Span),
}
fn target(e: &Expr) -> Option<Target<'_>> {
    match &e.k {
        EK::Call(_, sp, args, Callee::User(i)) => Some(Target::User(*i, *sp, args.first())),
        EK::Closure(i, _) | EK::Func(i) if *i != LAMBDA => Some(Target::User(*i, e.sp, None)),
        EK::Call(_, sp, _, Callee::Builtin(b)) => match b {
            B::ReadFile => Some(Target::Builtin(READ, "read_file", *sp)),
            B::FileExists => Some(Target::Builtin(READ, "file_exists", *sp)),
            B::WriteFile => Some(Target::Builtin(WRITE, "write_file", *sp)),
            _ => None,
        },
        _ => None,
    }
}

/// A use of something that needs a capability, outside the standard modules.
pub struct Use {
    pub bits: u8,
    /// for messages: "`fs.list`"
    pub what: String,
    pub sp: Span,
    /// the file it is in: an index of `Files::all`
    pub file: usize,
}

/// Numbers of what an embedded program may not do, for tn_panic (FDG1027): what needs `process` but is no file,
/// host or program that the runtime checks, and threads, which an embedded program never has.
pub const NO_PROCESS: i64 = 0;
pub const NO_THREADS: i64 = 1;
/// Built-ins and C functions of the standard modules that an embedded program with the capabilities `have` may not
/// call: the rest is refused by `check` below when it compiles, or checked in the runtime.
pub fn embed_denies(b: B, have: u8) -> Option<i64> {
    match b {
        B::ReadInput | B::Args if have & PROCESS == 0 => Some(NO_PROCESS),
        B::Conc => Some(NO_THREADS),
        _ => None,
    }
}
pub fn embed_denies_c(module: &str, sym: &str, have: u8) -> bool {
    let module = module_of(module);
    have & PROCESS == 0 && (matches!(module, "jobs" | "terminal") || matches!(sym, "fdg_time_sleep" | "fdg_audio_sleep"))
}

/// The shortest name that gives all of `bits`, for messages and fixes.
pub fn name_of(bits: u8) -> &'static str {
    NAMES.iter().find(|n| n.1 == bits).or_else(|| NAMES.iter().find(|n| n.1 & bits == bits)).map_or("fs", |n| n.0)
}

/// One capability as written: `net`, `read:./data`.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub arg: Option<String>,
    pub bits: u8,
}
impl Item {
    pub fn text(&self) -> String {
        match &self.arg {
            Some(a) if a.contains([',', ' ', '"']) => format!("{}:\"{}\"", self.name, a.replace('"', "")),
            Some(a) => format!("{}:{a}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Parse a list of capabilities: `net:api.example.com, read:./data, process`. `cli`: also `all` and `none`.
/// An argument with a comma or a space goes in quotes: `read:"my data"`. Errors: the message and where it
/// starts in `text`.
pub fn parse(text: &str, cli: bool) -> Result<Vec<Item>, (String, usize, usize)> {
    let mut out = vec![];
    let b = text.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b'\t') {
            *i += 1;
        }
    };
    loop {
        skip(&mut i);
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = &text[start..i];
        if name.is_empty() {
            let m = if i >= b.len() { "a capability is missing after the comma".to_string() } else { format!("`{}` is no capability name", text[i..].split([',', ' ']).next().unwrap_or("")) };
            return Err((m, start, (start + 1).min(text.len())));
        }
        let arg = if i < b.len() && b[i] == b':' {
            i += 1;
            let a0 = i;
            let a = if i < b.len() && b[i] == b'"' {
                let Some(e) = text[i + 1..].find('"') else { return Err(("a quote is not closed".into(), i, text.len())) };
                let a = text[i + 1..i + 1 + e].to_string();
                i += e + 2;
                a
            } else {
                while i < b.len() && b[i] != b',' {
                    i += 1;
                }
                text[a0..i].trim().to_string()
            };
            if a.is_empty() {
                return Err((format!("`{name}:` needs a value after the colon, or no colon"), start, i));
            }
            Some(a)
        } else {
            None
        };
        if cli && (name == "all" || name == "none") && arg.is_none() {
            out.push(Item { name: name.into(), arg: None, bits: if name == "all" { ALL } else { 0 } });
        } else {
            match NAMES.iter().find(|n| n.0 == name) {
                None => {
                    let all: Vec<&str> = NAMES.iter().map(|n| n.0).collect();
                    let near = crate::check::nearest(name, all.iter().copied()).map_or(String::new(), |n| format!("; did you mean `{n}`?"));
                    return Err((format!("`{name}` is no capability; there are {}{near}", all.join(", ")), start, start + name.len()));
                }
                Some(n) if !n.2 && arg.is_some() => return Err((format!("`{name}` takes no value after a colon"), start, i)),
                Some(n) => out.push(Item { name: name.into(), arg, bits: n.1 }),
            }
        }
        skip(&mut i);
        if i >= b.len() {
            return Ok(out);
        }
        if b[i] != b',' {
            return Err(("capabilities are separated by commas: allow net, read:./data".into(), i, i + 1));
        }
        i += 1;
    }
}

/// What the program may do, from its `allow` line, `--allow` and the host.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// `allow` lines of the main file: their items, the span of the last line's list (where a fix adds more)
    pub declared: Option<(Vec<Item>, Span)>,
    /// from `fledge run --allow LIST`
    pub cli: Option<Vec<Item>>,
    /// an embedded program: only what the host grants counts, also when there is none
    pub host: Option<Vec<Item>>,
    /// an embedded program: where the declarations that the host added begin (embed.rs); its C functions are its own
    pub host_at: Option<usize>,
}
impl Policy {
    /// Whether anything is restricted at all.
    pub fn strict(&self) -> bool {
        if self.cli.as_ref().is_some_and(|c| c.iter().any(|i| i.name == "all")) {
            return false;
        }
        self.declared.is_some() || self.cli.is_some() || self.host.is_some()
    }
    fn items(&self) -> Vec<&Item> {
        match &self.host {
            Some(h) => h.iter().collect(),
            None => self.declared.iter().flat_map(|d| &d.0).chain(self.cli.iter().flatten()).collect(),
        }
    }
    pub fn bits(&self) -> u8 {
        if !self.strict() {
            return ALL;
        }
        self.items().iter().fold(0, |a, i| a | i.bits)
    }
    /// The list for the runtime (`tn_caps_set`), or None when everything is allowed.
    pub fn spec(&self) -> Option<String> {
        if !self.strict() {
            return None;
        }
        Some(self.items().iter().filter(|i| i.name != "none").map(|i| i.text()).collect::<Vec<_>>().join(","))
    }
}

/// Every use of something that needs a capability, in the order of the source: in functions, tests, instances of
/// generics, initialisers of module-level variables and contracts, which are all code of functions by now.
pub fn uses(files: &Files, p: &Prog) -> Vec<Use> {
    let needs = std_needs(files, p, true);
    let mut out = vec![];
    // by the place of the use: the initialisers of all files are in one function
    let mut add = |bits: u8, sp: Span, what: &dyn Fn() -> String| {
        let file = files.at(sp.s);
        if bits != 0 && !files.all[file].std {
            out.push(Use { bits, what: what(), sp, file });
        }
    };
    for (path, sp) in &p.links {
        add(FFI, *sp, &|| format!("`link \"{path}\"`"));
    }
    for f in &p.funcs {
        if f.ext.is_some() {
            add(FFI, f.sp, &|| format!("`extern fn {}`", f.name));
            continue;
        }
        let mut on = |e: &Expr| match target(e) {
            Some(Target::Builtin(bits, n, sp)) => add(bits, sp, &|| format!("`{n}`")),
            Some(Target::User(i, sp, first)) if needs[i] != 0 => {
                let g = &p.funcs[i];
                let m = module_of(&files.all[files.at(g.sp.s)].path);
                // an in-memory database touches no file
                if m == "sqlite" && matches!(first.map(|a| &a.k), Some(EK::Str(s)) if s == ":memory:" || s.is_empty()) {
                    return;
                }
                // what the compiler makes, such as the reader of config.read(T, path), has the name in the source
                add(needs[i], sp, &|| if m == crate::derive::PATH { format!("`{}`", files.src.get(sp.s..sp.e).unwrap_or(&g.name)) } else { format!("`{m}.{}`", plain(&g.name)) });
            }
            _ => {}
        };
        f.body.iter().for_each(|s| each_stmt_expr(s, &mut on));
    }
    out.sort_by_key(|u| (u.sp.s, u.bits));
    out.dedup_by(|a, b| (a.sp.s, a.bits, &a.what) == (b.sp.s, b.bits, &b.what));
    out
}

/// Uses of what the program lacks, as FDG0018 errors with a fix for the first use of each capability.
pub fn check(files: &Files, p: &Prog, pol: &Policy) -> Vec<Diag> {
    let have = pol.bits();
    if have == ALL {
        return vec![];
    }
    let mut errs = vec![];
    let mut fixed = 0u8;
    let mut need = |bits: u8, what: &str, sp: Span, errs: &mut Vec<Diag>| {
        let miss = bits & !have;
        if miss == 0 {
            return;
        }
        let name = name_of(miss);
        let mut d = if pol.host.is_some() {
            Diag::new("FDG0018", sp, format!("{what} needs `{name}`, which the host does not grant this program (fledge_allow)"))
        } else {
            Diag::new("FDG0018", sp, format!("{what} needs `{name}`, which this program does not allow; add it to the `allow` line at the top of the main file"))
        };
        if pol.host.is_none() && fixed & miss != miss {
            fixed |= miss;
            d = match &pol.declared {
                Some((_, at)) => d.fix(at.e, at.e, format!(", {name}")),
                None => {
                    let (at, after) = files.allow_room();
                    d.fix(at, at, if after { format!("\nallow {name}") } else { format!("allow {name}\n") })
                }
            };
        }
        errs.push(d);
    };
    for u in uses(files, p) {
        // the C functions that the host declared (embed.rs)
        if u.file == 0 && pol.host_at.is_some_and(|at| u.sp.s >= at) {
            continue;
        }
        need(u.bits, &u.what, u.sp, &mut errs);
    }
    errs
}

/// The names that give `bits`, the fewest: `fs` for read and write.
fn names_of(bits: u8) -> Vec<&'static str> {
    let mut left = bits;
    let mut out = vec![];
    for n in NAMES {
        if n.1 & bits == n.1 && n.1 & left != 0 {
            left &= !n.1;
            out.push(n.0);
        }
    }
    out
}

/// Uses in the files of packages of what their fledge.toml does not declare (FDG0028), the first of each package and
/// capability. The package whose code has the use must declare it, not the one that calls it.
pub fn undeclared(files: &Files, p: &Prog) -> Vec<Diag> {
    let mut seen: Vec<(String, u8)> = vec![];
    let mut errs = vec![];
    for u in uses(files, p) {
        let Some((id, name, list, have)) = files.package_of(u.file) else { continue };
        let miss = u.bits & !have & !seen.iter().filter(|s| s.0 == id).fold(0, |a, s| a | s.1);
        if miss == 0 {
            continue;
        }
        errs.push(missing(&name, &list, miss, &u));
        seen.push((id, miss));
    }
    errs
}
/// The same for the files of the project itself, before it is published as package `name`.
pub fn undeclared_own(files: &Files, p: &Prog, name: &str, list: &[String], have: u8) -> Vec<Diag> {
    let own = uses(files, p).into_iter().filter(|u| files.package_of(u.file).is_none() && u.bits & !have != 0);
    own.map(|u| missing(name, list, u.bits & !have, &u)).collect()
}
fn missing(name: &str, list: &[String], miss: u8, u: &Use) -> Diag {
    let add = names_of(miss);
    let mut all: Vec<&str> = list.iter().map(|s| s.as_str()).chain(add.iter().copied()).collect();
    all.sort();
    Diag::new("FDG0028", u.sp, format!("package `{name}` uses {}, which needs `{}`, but its fledge.toml does not declare that; its author adds: capabilities = \"{}\"", u.what, add.join(", "), all.join(", ")))
}

/// Calls `f` for every expression in `s`, inner ones too, without changing anything.
fn each_stmt_expr(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
    let block = |b: &[Stmt], f: &mut dyn FnMut(&Expr)| b.iter().for_each(|s| each_stmt_expr(s, f));
    match &s.k {
        SK::Let(.., e, _) | SK::Expr(e) | SK::Assert(e) | SK::Return(Some(e)) => each_expr(e, f),
        SK::Assign(l, _, r) => {
            each_expr(l, f);
            each_expr(r, f);
        }
        SK::If(c, x, y) => {
            each_expr(c, f);
            block(x, f);
            block(y, f);
        }
        SK::While(c, x) => {
            each_expr(c, f);
            block(x, f);
        }
        SK::For(_, _, a, b, x, _) => {
            each_expr(a, f);
            each_expr(b, f);
            block(x, f);
        }
        SK::Each(_, _, e, x, _) => {
            each_expr(e, f);
            block(x, f);
        }
        SK::Match(m) => each_match(m, f),
        SK::Conc(c) => match &**c {
            Conc::For { a, b, body, .. } => {
                each_expr(a, f);
                each_expr(b, f);
                block(body, f);
            }
            Conc::Block { lines, .. } => lines.iter().for_each(|l| each_expr(&l.e, f)),
            Conc::Lock { m, body, .. } => {
                each_expr(m, f);
                block(body, f);
            }
        },
        SK::Return(None) | SK::Break | SK::Continue => {}
    }
}
fn each_match(m: &Match, f: &mut dyn FnMut(&Expr)) {
    each_expr(&m.on, f);
    for a in &m.arms {
        a.body.iter().for_each(|s| each_stmt_expr(s, f));
        if let Some(v) = &a.value {
            each_expr(v, f);
        }
    }
}
fn each_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.k {
        EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) | EK::Cap(x, _) | EK::Fun(_, x) | EK::Generic(_, x) => each_expr(x, f),
        EK::Bin(_, l, r) | EK::Index(l, r) => {
            each_expr(l, f);
            each_expr(r, f);
        }
        EK::Call(_, _, a, _) | EK::Array(a) | EK::Variant(_, _, a) | EK::Fmt(a) | EK::Closure(_, a) => a.iter().for_each(|x| each_expr(x, f)),
        EK::CallFn(g, a) => {
            each_expr(g, f);
            a.iter().for_each(|x| each_expr(x, f));
        }
        EK::Struct(_, v) => v.iter().for_each(|i| each_expr(&i.val, f)),
        EK::Map(v) => v.iter().for_each(|(k, x)| {
            each_expr(k, f);
            each_expr(x, f);
        }),
        EK::Match(m) => each_match(m, f),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::MODULES;

    fn names(t: &[(&'static str, &'static str, u8)], module: &str) -> Vec<&'static str> {
        t.iter().filter(|t| t.0 == module).flat_map(|t| t.1.split_whitespace()).collect()
    }
    #[test]
    fn every_module_and_c_function_has_an_entry() {
        for m in MODULES {
            let core = crate::stdlib::INTERNAL.iter().filter(|i| module_of(i.name) == m.name).flat_map(|i| i.src.lines());
            let c: Vec<&str> = m.src.lines().chain(core).filter_map(|l| l.strip_prefix("extern fn ")?.split('(').next()).collect();
            let known = names(C_TABLE, m.name);
            assert!(!known.is_empty() || !names(TABLE, m.name).is_empty(), "std module {} has no entry in src/caps.rs", m.name);
            for f in &c {
                assert!(listed(m.name, f, true).is_some(), "C function {f} of std/{}.fdg has no entry in C_TABLE of src/caps.rs", m.name);
            }
            for f in known.iter().filter(|f| **f != "*") {
                assert!(c.contains(f), "C_TABLE of src/caps.rs names {f}, which std/{}.fdg does not have", m.name);
                assert!(known.iter().filter(|g| *g == f).count() == 1, "C_TABLE of src/caps.rs names {f} of {} twice", m.name);
            }
        }
        for (module, names) in C_PUBLIC {
            let m = MODULES.iter().find(|m| m.name == *module).unwrap();
            for f in names.split(' ').filter(|f| *f != "*") {
                assert!(listed(module, f, true).is_some(), "C_PUBLIC of src/caps.rs names {module}.{f}, which does not exist");
                assert!(m.spec.contains(&format!("{f}(")), "spec/modules/{module}.md does not say what {f} does");
            }
        }
        for t in TABLE.iter().chain(C_TABLE) {
            assert!(MODULES.iter().any(|m| m.name == t.0), "src/caps.rs names a module {} that does not exist", t.0);
        }
    }
    /// The table of public functions says at least what their calls need.
    #[test]
    fn public_functions_name_what_they_call() {
        let dir = std::env::temp_dir().join(format!("fledge-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.fdg");
        let uses: String = MODULES.iter().map(|m| format!("use {}\n", m.name)).collect();
        std::fs::write(&main, uses + "fn main() {\n}\n").unwrap();
        let mut files = Files::read(main.to_str().unwrap(), Default::default()).unwrap();
        let p = files.front().unwrap_or_else(|e| panic!("{e:?}"));
        std::fs::remove_dir_all(&dir).unwrap();
        let calls = std_needs(&files, &p, false);
        let (mut seen, mut wrong) = (0, vec![]);
        for (f, bits) in p.funcs.iter().zip(calls) {
            let m = module_of(&files.all[files.at(f.sp.s)].path);
            let Some(says) = listed(m, plain(&f.name), false) else { continue };
            seen += 1;
            // `llm` covers all that the module does; only a window on the screen needs a device
            // `fs.remove` of a folder lists it, where the runtime checks `read`; `zip.write` opens its file to write
            let bits = if matches!((m, f.name.as_str()), ("fs", "remove") | ("zip", "write")) { bits & !READ } else { bits };
            if says & LLM == 0 && (m, f.name.as_str()) != ("window", "offscreen") {
                if bits & !says != 0 {
                    wrong.push(format!("{m}.{} calls what needs `{}`", f.name, name_of(bits & !says)));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(seen > 50);
    }
}
