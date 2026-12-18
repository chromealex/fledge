"""Typical mistakes of coding agents, injected into logscope (bench/flagship) by repair.py.

Each mistake: id, kind, what it is, and for each language a list of (old, new) replacements in the source, or None
when the same intent is correct code in that language (nothing to repair there). `old` must occur once.
`at` (optional): text on the line an error should point to; by default the lines the change touched.
The pairs put the same slip into the same place where both languages have one; habits from other languages
are written the way an agent coming from Python, JavaScript, Java or Rust/Fledge would write them.
"""

M = []


def mk(id, kind, what, fdg, rs, at_f=None, at_r=None):
    M.append({"id": id, "kind": kind, "what": what, "fdg": fdg, "rs": rs, "at_fdg": at_f, "at_rs": at_r})


# --- types
mk("str_plus_int", "types", "a number joined to a text without converting it",
   [('fail("bad time: " + ts)', 'fail("bad time (" + len(ts) + " bytes): " + ts)')],
   [('return Err(format!("bad time: {ts}").into());', 'return Err(("bad time (".to_string() + ts.len() + " bytes): " + ts).into());')])
mk("float_times_int", "types", "an f64 multiplied by an integer literal",
   [("int(a.latency_ms * 1000.0 + 0.5)", "int(a.latency_ms * 1000 + 0.5)")],
   [("(a.latency_ms * 1000.0 + 0.5) as i32", "(a.latency_ms * 1000 + 0.5) as i32")])
mk("narrow_sum", "types", "a 32-bit integer for a sum that passes 2^31",
   [("let lat: {str: long} = {}", "let lat: {str: int} = {}")],
   [("BTreeMap<&str, (PlanOut, i64)>", "BTreeMap<&str, (PlanOut, i32)>")], at_f="lat[plan] += u.lat_us", at_r="*lat += u.lat_us")
mk("optional_as_value", "types", "the result of a search used without checking that it found something",
   [("if let m = regex.find(RE_TIMEOUT, msg) {\n\t\t\t\tlet ms", "if regex.is_match(RE_TIMEOUT, msg) {\n\t\t\t\tlet m = regex.find(RE_TIMEOUT, msg)\n\t\t\t\tlet ms")],
   [("if let Some(c) = RE_TIMEOUT.captures(msg) {\n                let ms", "if RE_TIMEOUT.is_match(msg) {\n                let c = RE_TIMEOUT.captures(msg);\n                let ms")],
   at_f="int(m.groups[1])", at_r="c[1].parse()")
mk("swapped_args", "types", "two arguments in the wrong order",
   [("let info = info_of(users, id)", "let info = info_of(id, users)")],
   [("let (plan, country) = info_of(users, id);", "let (plan, country) = info_of(id, users);")])
mk("missing_arg", "types", "an argument left out",
   [("routes: route_rows(a, o.routes)", "routes: route_rows(a)")],
   [("routes: route_rows(&a, o.routes),", "routes: route_rows(&a),")])
mk("no_return", "types", "the value at the end of a function not returned",
   [("\t}\n\treturn part\n}\n\nfn merge_app", "\t}\n\tpart\n}\n\nfn merge_app")],
   [("        }\n    }\n    part\n}\n\nfn read_app", "        }\n    }\n    part;\n}\n\nfn read_app")],
   at_f="\tpart", at_r="part;")
mk("missing_field", "types", "a field left out of a struct literal",
   [("part.hours[hour] = HourAcc { requests: 0, errors: 0 }", "part.hours[hour] = HourAcc { requests: 0 }")],
   [("            requests: v.requests,\n            errors: v.errors,\n        })", "            requests: v.requests,\n        })")],
   at_r="HourOut {")
mk("char_vs_text", "types", "a byte compared with a one-letter text",
   [("ts[4] != '-'", "ts[4] != \"-\"")],
   [("b[4] != b'-'", "b[4] != '-'")])

# --- names
mk("field_typo", "names", "a misspelt field",
   [("\tr.requests += 1\n\tr.bytes", "\tr.request += 1\n\tr.bytes")],
   [("        r.requests += 1;\n        r.bytes", "        r.request += 1;\n        r.bytes")])
mk("fn_typo", "names", "a misspelt function of the program",
   [("parts[c] = scan_app(rows,", "parts[c] = scan_apps(rows,")],
   [(".map(|c| scan_app(c, o))", ".map(|c| scan_apps(c, o))")])
mk("missing_import", "names", "the import of the regex library left out",
   [("use regex\n", "")],
   [("use regex::Regex;\n", "")], at_f="regex.", at_r="Regex")
mk("undefined_var", "names", "a variable that was never defined",
   [("\tpush(r.lat, us)\n", "\tpush(r.lat, latency)\n")],
   [("        r.lat.push(us);\n", "        r.lat.push(latency);\n")])

# --- habits from other languages
mk("method_call", "habits", "a method call (Fledge: Rust/Python habit; Rust: Python's startswith)",
   [('if starts_with(msg, "timeout") {', 'if msg.starts_with("timeout") {')],
   [('if msg.starts_with("timeout") {', 'if msg.startswith("timeout") {')])
mk("len_habit", "habits", "length the way another language writes it (Fledge: row.len(); Rust: len(row))",
   [("if len(row) != 5 {", "if row.len() != 5 {")],
   [("if row.len() != 5 {", "if len(row) != 5 {")])
mk("semicolons", "habits", "semicolon habits (Fledge: added; Rust: left out)",
   [("\t\tpart.lines += 1\n\t\tif len(row)", "\t\tpart.lines += 1;\n\t\tif len(row)")],
   [("        part.lines += 1;\n        if row.len()", "        part.lines += 1\n        if row.len()")],
   at_r="part.lines += 1")
mk("mutability", "habits", "mutability marker (Fledge: Rust's let mut; Rust: mut left out)",
   [("var start = t[0]", "let mut start = t[0]")],
   [("let mut start = t[0];", "let start = t[0];")], at_r="start = w[1]")
mk("null", "habits", "null from Java or JavaScript",
   [("\t}\n\treturn none\n}", "\t}\n\treturn null\n}")],
   [("if o.dir.is_empty() {\n        return Err(USAGE.into());", "if o.dir == null {\n        return Err(USAGE.into());")])
mk("increment", "habits", "x++ from C or Java",
   [("\t\tpart.lines += 1\n\t\tif let a", "\t\tpart.lines++\n\t\tif let a")],
   [("        part.lines += 1;\n        let Ok(a)", "        part.lines++;\n        let Ok(a)")])
mk("python_bool_ops", "habits", "not and and from Python",
   [("if !o.bots && regex.is_match(RE_BOT, a.ua) {", "if not o.bots and regex.is_match(RE_BOT, a.ua) {")],
   [("if !o.bots && RE_BOT.is_match(&a.ua) {", "if not o.bots and RE_BOT.is_match(&a.ua) {")])
mk("js_strict_eq", "habits", "!== from JavaScript",
   [('if a.user != "-" {', 'if a.user !== "-" {')],
   [('if a.user != "-" {', 'if a.user !== "-" {')])
mk("closure_syntax", "habits", "the closure syntax of the other language (Fledge: Rust's |h|; Rust: JavaScript's =>)",
   [("map(hours, h => HourOut {", "map(hours, |h| HourOut {")],
   [(".map(|(h, v)| HourOut {", ".map((h, v) => HourOut {")])
mk("missing_interpolation", "habits", "braces in a text that is not formatted (Fledge: no $; Rust: no format!)",
   [('return method + " " + regex.replace(RE_ID, base, "/:id")', 'let r = regex.replace(RE_ID, base, "/:id")\n\treturn "{method} {r}"')],
   [('format!("{method} {}", RE_ID.replace_all(base, "/:id"))', 'let r = RE_ID.replace_all(base, "/:id");\n    "{method} {r}".to_string()')],
   at_f="{method}", at_r="{method}")
mk("append", "habits", "append from Python",
   [("\tpush(r.lat, us)\n", "\tr.lat.append(us)\n")],
   [("        r.lat.push(us);\n", "        r.lat.append(us);\n")])
mk("unwrap", "habits", "Rust's unwrap() (correct Rust, a habit in Fledge)",
   [("let p = cli.parse_args(o, words)?", "let p = cli.parse_args(o, words).unwrap()")],
   None)
mk("python_parallel", "habits", "parallel loop of another library (Fledge: rayon's par_iter; Rust: rayon prelude not imported)",
   [("parallel for c in 0..CHUNKS {\n\t\tparts[c] = scan_app", "for c in (0..CHUNKS).par_iter() {\n\t\tparts[c] = scan_app")],
   [("use rayon::prelude::*;\n", "")], at_r="par_")

# --- errors
mk("unhandled_error", "errors", "a call that can fail, used without handling the error",
   [("let a = read_access(o)?", "let a = read_access(o)")],
   [("let a = read_access(o)?;", "let a = read_access(o);")], at_f="a.", at_r="a.")
mk("unhandled_error2", "errors", "the result of parsing a file used without handling the error",
   [('let rows = csv.parse(read_file(o.dir + "/app.csv"))?', 'let rows = csv.parse(read_file(o.dir + "/app.csv"))')],
   [("let rows = rd.records().collect::<Result<Vec<_>, _>>()?;", "let rows = rd.records().collect::<Result<Vec<_>, _>>();")], at_f="rows", at_r="rows")
mk("question_mark_misplaced", "errors", "? in a function that does not return an error",
   [("if let secs = parse_ts(a.ts) {\n\t\t\t\tadd_access(part, a, secs)\n\t\t\t} else {\n\t\t\t\tpart.bad += 1\n\t\t\t}", "add_access(part, a, parse_ts(a.ts)?)")],
   [("match parse_ts(&a.ts) {\n            Ok(secs) => part.add(&a, secs),\n            Err(_) => part.bad += 1,\n        }", "part.add(&a, parse_ts(&a.ts)?);")])
mk("bad_regex", "errors", "a regex with an unclosed group",
   [(r'@"slow query \((\d+) ms\): ', r'@"slow query \((\d+ ms\): ')],
   [(r'r"slow query \((\d+) ms\): ', r'r"slow query \((\d+ ms\): ')], at_f="RE_SLOW", at_r="RE_SLOW")
mk("regex_escape", "errors", "a regex in a plain string, so \\d is an escape",
   [('const RE_ID = @"/\\d+"', 'const RE_ID = "/\\d+"')],
   [('Regex::new(r"/\\d+")', 'Regex::new("/\\d+")')])

# --- logic and run-time
mk("last_index", "logic", "off by one: the item after the last",
   [("push(durs, t[len(t) - 1] - start)", "push(durs, t[len(t)] - start)")],
   [("durs.push(t[t.len() - 1] - start);", "durs.push(t[t.len()] - start);")])
mk("percentile_bound", "logic", "off by one in a percentile index",
   [("fn pct(sorted: [int], p: int) -> int {\n\tif len(sorted) == 0 {\n\t\treturn 0\n\t}\n\treturn sorted[(len(sorted) - 1) * p / 100]",
     "fn pct(sorted: [int], p: int) -> int {\n\tif len(sorted) == 0 {\n\t\treturn 0\n\t}\n\treturn sorted[len(sorted) * p / 100]")],
   [("sorted[(sorted.len() - 1) * p / 100]", "sorted[sorted.len() * p / 100]")])
mk("missing_key", "logic", "a counter incremented before its key exists",
   [("part.status[a.status] = get(part.status, a.status, 0) + 1", "part.status[a.status] += 1")],
   [("*self.status.entry(a.status).or_default() += 1;", "*self.status.get_mut(&a.status).unwrap() += 1;")])
mk("wrong_comparison", "logic", "> where >= was meant (a silent logic error)",
   [("let err = a.status >= 500", "let err = a.status > 500")],
   [("let err = a.status >= 500;", "let err = a.status > 500;")])

# --- ownership and borrowing (Rust only: the same code is right in Fledge, which shares or copies)
mk("borrow_missing", "ownership", "a value passed where a reference is expected",
   None, [("let o = parse_options(&words)?;", "let o = parse_options(words)?;")])
mk("move_out_of_borrow", "ownership", "a field moved out of a borrowed struct",
   None, [("self.users.entry(a.user.clone())", "self.users.entry(a.user)")])
mk("lifetime", "ownership", "references returned without a lifetime",
   None, [("fn info_of<'a>(users: &'a HashMap<String, UserInfo>, id: &str) -> (&'a str, &'a str) {",
           "fn info_of(users: &HashMap<String, UserInfo>, id: &str) -> (&str, &str) {")])
mk("string_vs_str", "ownership", "a String where a &str is expected",
   None, [("route_of(&a.method, &a.path)", "route_of(a.method, &a.path)")])
mk("mut_self", "ownership", "a method that changes its struct through &self",
   None, [("fn add(&mut self, a: &Access, secs: i64) {", "fn add(&self, a: &Access, secs: i64) {")], at_r="self.")

# --- threads
mk("sort_shared", "threads", "sorting data that other threads read (Fledge: no copy; Rust: no clone)",
   [("let t = copy(a.users[ids[i]].times)", "let t = a.users[ids[i]].times")],
   [("let mut t = u.times.clone();", "let mut t = u.times;")], at_f="sort(t)", at_r="u.times")
mk("shared_merge", "threads", "merging into one shared result from a parallel loop",
   [("\tlet parts = array(CHUNKS, new_access_part())\n\tparallel for c in 0..CHUNKS {\n\t\tparts[c] = scan_access(lines, n * c / CHUNKS, n * (c + 1) / CHUNKS, o)\n\t}\n\tlet all = new_access_part()\n\tfor p in parts {\n\t\tmerge_access(all, p)\n\t}",
     "\tlet all = new_access_part()\n\tparallel for c in 0..CHUNKS {\n\t\tmerge_access(all, scan_access(lines, n * c / CHUNKS, n * (c + 1) / CHUNKS, o))\n\t}")],
   [("    Ok(lines\n        .par_chunks(chunk)\n        .map(|c| scan_access(c, o))\n        .reduce(AccessPart::default, AccessPart::merge))",
     "    let mut all = AccessPart::default();\n    lines\n        .par_chunks(chunk)\n        .for_each(|c| all = std::mem::take(&mut all).merge(scan_access(c, o)));\n    Ok(all)")],
   at_f="merge_access(all", at_r="all =")
mk("parallel_counter", "threads", "a plain counter increased from a parallel loop",
   [("\tlet empty: [long] = []", "\tvar count = 0\n\tlet empty: [long] = []"),
    ("\t\tlens[i] = durs\n", "\t\tcount += len(durs)\n\t\tlens[i] = durs\n"),
    ("\t\tsessions: n\n", "\t\tsessions: long(count)\n")],
   [("    let mut all: Vec<i64> = a\n        .users\n        .par_iter()", "    let mut count = 0;\n    let mut all: Vec<i64> = a\n        .users\n        .par_iter()"),
    ("            durs.push(t[t.len() - 1] - start);\n            durs\n", "            durs.push(t[t.len() - 1] - start);\n            count += durs.len();\n            durs\n"),
    ("        sessions: n,\n", "        sessions: count as i64,\n")],
   at_f="count +=", at_r="count +=")

# --- Fledge only: Rust habits that are errors in Fledge, or rules of its own
mk("shadowing", "fledge rules", "a name defined twice in one block (shadowing, fine in Rust)",
   [('\tlet rows = csv.parse(read_file(o.dir + "/app.csv"))?', '\tlet rows = read_file(o.dir + "/app.csv")\n\tlet rows = csv.parse(rows)?')],
   None, at_f="let rows = csv")
mk("assign_param", "fledge rules", "assignment to a parameter (Rust: without mut)",
   [("\tvar base = path\n\tlet q = find(path, \"?\")\n\tif q >= 0 {\n\t\tbase = path[..q]\n\t}\n\treturn method + \" \" + regex.replace(RE_ID, base, \"/:id\")",
     "\tlet q = find(path, \"?\")\n\tif q >= 0 {\n\t\tpath = path[..q]\n\t}\n\treturn method + \" \" + regex.replace(RE_ID, path, \"/:id\")")],
   [("    let base = path.split_once('?').map_or(path, |(b, _)| b);\n    format!(\"{method} {}\", RE_ID.replace_all(base, \"/:id\"))",
     "    if let Some((b, _)) = path.split_once('?') {\n        path = b;\n    }\n    format!(\"{method} {}\", RE_ID.replace_all(path, \"/:id\"))")],
   at_f="path = path", at_r="path = b")
mk("untyped_empty", "fledge rules", "an empty collection without a type",
   [("\tlet out: [UserOut] = []\n", "\tlet out = []\n")],
   [("let mut ids: Vec<(&String, &UserAcc)> = a.users.iter().collect();", "let mut ids = a.users.iter().collect();")])
