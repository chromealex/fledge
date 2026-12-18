"""Typical mistakes of coding agents (the kinds of bench/flagship/mutations.py), injected into logstat, a small
program written in both Fledge and Zero (logstat.fdg, logstat.0). logscope itself cannot be written in Zero 0.3.4
(no heap, floats, maps, regex or threads in its compiled subset), so the mistakes are adapted to this program.

Each mistake: id, kind, what, and for each language a list of (old, new) replacements, or None when the language
has no such place or the same code is correct there. `old` must occur once. `at`: text on the line an error
should point to; by default the lines the change touched.
"""

M = []


def mk(id, kind, what, fdg, zero, at_f=None, at_z=None):
    M.append({"id": id, "kind": kind, "what": what, "fdg": fdg, "zero": zero, "at_fdg": at_f, "at_zero": at_z})


# --- types
mk("str_plus_int", "types", "a number joined to a text without converting it",
   [('print($"lines {stat.lines}")', 'print("lines " + stat.lines)')],
   [('check world.out.write("lines ")', 'check world.out.write("lines " + stat.lines)')])
mk("narrow_sum", "types", "a 32-bit integer for a sum of bytes",
   [("\tbytes: long\n", "\tbytes: int\n")],
   [("    bytes: i64,\n", "    bytes: i32,\n")], at_f="stat.bytes", at_z="stat.bytes")
mk("swapped_args", "types", "two arguments in the wrong order",
   [("pct(times, 50)", "pct(50, times)")],
   [("pct(times, count, 50)", "pct(count, times, 50)")])
mk("missing_arg", "types", "an argument left out",
   [("pct(times, 90)", "pct(times)")],
   [("pct(times, count, 90)", "pct(times, 90)")])
mk("no_return", "types", "the value at the end of a function not returned",
   [("\treturn sorted[(len(sorted) - 1) * p / 100]", "\tsorted[(len(sorted) - 1) * p / 100]")],
   [("    return sorted[(len - 1) * p / 100]", "    sorted[(len - 1) * p / 100]")])
mk("missing_field", "types", "a field left out of a struct literal",
   [("bytes: 0, max_ms: 0 }", "bytes: 0 }")],
   [("bytes: 0, max_ms: 0 }", "bytes: 0 }")])
mk("char_vs_text", "types", "a byte compared with a one-letter text",
   None,
   [("text[stop] != 10", 'text[stop] != "\\n"')])
mk("optional_as_value", "types", "an optional result read without checking that it is there",
   None,
   [("        if text.has {\n            check world.out.write(text.value)\n        }\n",
     "        check world.out.write(text.value)\n")])

# --- names
mk("field_typo", "names", "a misspelt field",
   [("\tstat.lines += 1\n", "\tstat.line += 1\n")],
   [("stat.lines = stat.lines + 1", "stat.lines = stat.line + 1")])
mk("fn_typo", "names", "a misspelt function of the program",
   [("add_line(stat, status", "add_lines(stat, status")],
   [("add_line(&mut stat", "add_lines(&mut stat")])
mk("undefined_var", "names", "a variable that was never defined",
   [("push(times, ms)", "push(times, latency)")],
   [("push(times, count, ms)", "push(times, count, latency)")])

# --- habits from other languages
mk("method_call", "habits", "a method call for the length",
   [("if len(f) != 3 {", "if f.len() != 3 {")],
   [("let n: usize = std.mem.len(text)", "let n: usize = text.len()")])
mk("semicolons", "habits", "a semicolon at the end of a statement",
   [("\t\t\tstat.bad += 1\n\t\t} else {", "\t\t\tstat.bad += 1;\n\t\t} else {")],
   [("            stat.bad = stat.bad + 1\n        } else {", "            stat.bad = stat.bad + 1;\n        } else {")])
mk("mutability", "habits", "Rust's let mut",
   [("let stat = Stat {", "let mut stat = Stat {")],
   [("var count: usize = 0", "let mut count: usize = 0")])
mk("null", "habits", "null from Java or JavaScript",
   [("\t\treturn 0\n\t}\n\treturn sorted", "\t\treturn null\n\t}\n\treturn sorted")],
   [("        return 0\n    }\n    return sorted", "        return null\n    }\n    return sorted")])
mk("increment", "habits", "x++ from C or Java",
   [("\tstat.lines += 1\n", "\tstat.lines++\n")],
   [("stat.lines = stat.lines + 1", "stat.lines++")])
mk("compound_assign", "habits", "+= (correct Fledge, a habit in Zero)",
   None,
   [("stat.lines = stat.lines + 1", "stat.lines += 1")])
mk("python_bool_ops", "habits", "or from Python",
   [("status < 0 || bytes < 0 || ms < 0", "status < 0 or bytes < 0 or ms < 0")],
   [("status < 0 || bytes < 0 || ms < 0", "status < 0 or bytes < 0 or ms < 0")])
mk("js_strict_eq", "habits", "=== from JavaScript",
   [("if len(sorted) == 0 {", "if len(sorted) === 0 {")],
   [("if len == 0 {", "if len === 0 {")])
mk("append", "habits", "append from Python",
   [("push(times, ms)", "times.append(ms)")],
   [("count = std.collections.push(times, count, ms)", "times.append(ms)")])
mk("unwrap", "habits", "Rust's unwrap()",
   [("let status = parse_num(f[0]) ?? -1", "let status = parse_num(f[0]).unwrap()")],
   [("let status: i32 = rescue parse_num(text, start, a) err -1", "let status: i32 = parse_num(text, start, a).unwrap()")])
mk("untyped_empty", "habits", "a collection declared without its type",
   [("let times: [int] = []", "let times = []")],
   [("var times: [64]i32 = [0; 64]", "var times = [0; 64]")])

# --- errors
mk("unhandled_error", "errors", "a call that can fail, used without handling the error",
   [("let status = parse_num(f[0]) ?? -1", "let status = parse_num(f[0])")],
   [("let status: i32 = rescue parse_num(text, start, a) err -1", "let status: i32 = parse_num(text, start, a)")],
   at_f="status < 0")
mk("propagate", "errors", "an error passed up where it should be handled (a bad line ends the program)",
   [("let status = parse_num(f[0]) ?? -1", "let status = parse_num(f[0])?")],
   [("let status: i32 = rescue parse_num(text, start, a) err -1", "let status: i32 = check parse_num(text, start, a)")])
mk("unchecked_write", "errors", "a write that can fail, without check (Zero only)",
   None,
   [('check world.out.write("bad ")', 'world.out.write("bad ")')])

# --- logic and run-time
mk("past_end", "logic", "off by one: one item past the end",
   [("parse_num(f[2])", "parse_num(f[3])")],
   [("parse_num(text, b + 1, stop)", "parse_num(text, b + 1, stop + 1)")])
mk("wrong_comparison", "logic", "> where >= was meant (a silent logic error)",
   [("if status >= 500 {", "if status > 500 {")],
   [("if status >= 500 {", "if status > 500 {")])

# --- rules
mk("assign_param", "rules", "assignment to a parameter",
   [("\tif !is_int(text) {", "\ttext = trim(text)\n\tif !is_int(text) {")],
   [("    var i: usize = start\n    while i < stop && text[i] != 32 {\n        i = i + 1\n    }\n    return i",
     "    while start < stop && text[start] != 32 {\n        start = start + 1\n    }\n    return start")],
   at_z="start = start + 1")
mk("shadowing", "rules", "a name defined twice in one block",
   [("\tlet times: [int] = []\n", "\tlet times = 0\n\tlet times: [int] = []\n")],
   [("    let n: usize = std.mem.len(text)\n", "    let n: usize = 0\n    let n: usize = std.mem.len(text)\n")])
