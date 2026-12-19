"""The mistakes of bench/zero/repair/mutations.py written into logstat.rs (Rattle's Rust dialect, also plain Rust).

Same ids, same places in the program. `None`: the program has no such place, or the same code is correct here (the
reason is in WHY). What rustc says about the same files (bench.py control) is only a guess for Rattle until its own
compiler has run.
"""
import importlib.util, os

_p = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "zero", "repair", "mutations.py")
_s = importlib.util.spec_from_file_location("zero_mutations", _p)
_m = importlib.util.module_from_spec(_s)
_s.loader.exec_module(_m)

# id: (list of (old, new), text on the line an error should point to, or None for the changed lines)
RS = {
    "str_plus_int": ([('println!("lines {}", stat.lines);', 'println!("{}", "lines ".to_string() + stat.lines);')], None),
    "narrow_sum": ([("    bytes: i64,\n", "    bytes: i32,\n")], "stat.bytes"),
    "swapped_args": ([("pct(&times, 50)", "pct(50, &times)")], None),
    "missing_arg": ([("pct(&times, 90)", "pct(&times)")], None),
    "no_return": ([("    sorted[(sorted.len() - 1) * p / 100]\n", "    sorted[(sorted.len() - 1) * p / 100];\n")], None),
    "missing_field": ([("bytes: 0, max_ms: 0 }", "bytes: 0 }")], None),
    "char_vs_text": None,
    "optional_as_value": None,
    "field_typo": ([("    stat.lines += 1;\n", "    stat.line += 1;\n")], None),
    "fn_typo": ([("add_line(&mut stat, status", "add_lines(&mut stat, status")], None),
    "undefined_var": ([("times.push(ms)", "times.push(latency)")], None),
    "method_call": ([("if f.len() != 3 {", "if len(f) != 3 {")], None),
    "semicolons": ([("    stat.lines += 1;\n", "    stat.lines += 1\n")], None),
    "mutability": ([("let mut stat = Stat {", "let stat = Stat {")], "&mut stat"),
    "null": ([("        return 0;\n", "        return null;\n")], None),
    "increment": ([("    stat.lines += 1;\n", "    stat.lines++;\n")], None),
    "compound_assign": None,
    "python_bool_ops": ([("status < 0 || bytes < 0 || ms < 0", "status < 0 or bytes < 0 or ms < 0")], None),
    "js_strict_eq": ([("if sorted.len() == 0 {", "if sorted.len() === 0 {")], None),
    "append": ([("times.push(ms)", "times.append(ms)")], None),
    "unwrap": None,
    "untyped_empty": ([("let f: Vec<&str> = ", "let f = ")], None),
    "unhandled_error": ([("let status = parse_num(f[0]).unwrap_or(-1);", "let status = parse_num(f[0]);")], "status"),
    "propagate": ([("let status = parse_num(f[0]).unwrap_or(-1);", "let status = parse_num(f[0])?;")], None),
    "unchecked_write": None,
    "past_end": ([("parse_num(f[2])", "parse_num(f[3])")], None),
    "wrong_comparison": ([("if status >= 500 {", "if status > 500 {")], None),
    "assign_param": ([("    text.parse()", "    text = text.trim();\n    text.parse()")], None),
    "shadowing": None,
}

WHY = {
    "char_vs_text": "the program compares no byte (Zero only)",
    "optional_as_value": "the program has no optional value (Zero only)",
    "compound_assign": "+= is correct here (Zero only)",
    "unwrap": "unwrap() is correct here",
    "unchecked_write": "println! returns nothing (Zero only)",
    "shadowing": "defining a name again is correct here",
}

# semicolons: left out instead of added. method_call: len(f), the habit from Python and Go, as .len() is correct
# here. untyped_empty: the type of a collected list, as an empty one gets its type from the first push.

M = []
for m in _m.M:
    rs = RS[m["id"]]
    M.append({"id": m["id"], "kind": m["kind"], "what": m["what"], "rs": rs and rs[0], "at": rs and rs[1],
              "both": bool(m["fdg"] and rs), "why": WHY.get(m["id"])})
assert len(RS) == len(M)
