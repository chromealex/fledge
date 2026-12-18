#!/usr/bin/env python3
"""What each proposed change would save: every Fledge file of the corpus is rewritten as if the change existed,
and the tokens are counted before and after (code without comments, as breakdown.py).

  NODE_PATH=/path/to/node_modules python3 experiments/tokens/proposals.py
Writes experiments/tokens/proposals.json. The rewrites are regular expressions over formatted code (tabs, one
statement per line); they find most places, not all, so the savings are a lower bound.
`--show NAME` prints the first rewritten places of one proposal, to check them by eye.
"""
import collections
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import breakdown  # noqa: E402
import corpus  # noqa: E402
import toks  # noqa: E402

ZERO = r'(?:0|0\.0|""|\[\]|\{\}|false|none)'
STR = r'"(?:\\.|[^"\\])*"'


def literal_spans(src):
    """(start, end) of the inside of every struct literal `Name { ... }` (not declarations)."""
    out = []
    for m in re.finditer(r"\b([A-Z]\w*(?:\[[\w, ]+\])?)\s*\{", src):
        line_start = src.rfind("\n", 0, m.start()) + 1
        before = src[line_start:m.start()]
        if re.search(r"\b(struct|enum|match|fn)\b", before) or re.search(r"\b(if|while|for)\b[^({]*$", before):
            continue
        depth, k = 1, m.end()
        while k < len(src) and depth:
            ch = src[k]
            if ch == '"':
                k += 1
                while k < len(src) and src[k] != '"':
                    k += 2 if src[k] == "\\" else 1
            elif ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            k += 1
        out.append((m.end(), k - 1))
    return out


def in_literals(src, fn):
    """Applies fn to the inside of every struct literal, innermost first."""
    spans = literal_spans(src)
    for a, b in sorted(spans, key=lambda s: -s[0]):
        inner = src[a:b]
        if any(a < x < b for x, _ in spans):  # has a nested literal: only treat the parts outside of it
            continue
        src = src[:a] + fn(inner) + src[b:]
    return src


def p_field_init(src):
    """`Point { x: x, y: y }` -> `Point { x, y }`"""
    return in_literals(src, lambda s: re.sub(r"\b(\w+): \1\b(?=\s*(,|\n|\s*$))", r"\1", s))


def p_zero_fields(src):
    """fields left out of a struct literal are zero: `Acc { n: 0, xs: [], name: "" }` -> `Acc {}`"""
    def f(s):
        if "\n" in s:
            s2 = re.sub(r"(?m)^\s*\w+: " + ZERO + r",?\s*\n", "", s)
            s2 = re.sub(r"(?<=[{\s,])\w+: " + ZERO + r"(, |,?(?=\s*$))", "", s2)
        else:
            s2 = re.sub(r"\s*\b\w+: " + ZERO + r"(,|(?=\s*$))", "", s)
            s2 = " " + s2.strip(" ,") + " " if s2.strip(" ,") else ""
        if not s2.strip():
            return ""
        return s2
    return in_literals(src, f)


def p_implicit_return(src):
    """the last statement of a function body is its value: `return x` at the end of a fn -> `x`"""
    lines = src.split("\n")
    in_fn = False
    for i, l in enumerate(lines):
        if re.match(r"(pub\s+)?fn\s", l) and l.rstrip().endswith("{") and "->" in l:
            in_fn = True
            continue
        if l == "}" and in_fn:
            in_fn = False
            j = i - 1
            while j >= 0 and (lines[j].startswith("\t\t") or re.fullmatch(r"\t[)}\]]+.*", lines[j])):
                j -= 1
            if j >= 0 and lines[j].startswith("\treturn "):
                lines[j] = "\t" + lines[j][len("\treturn "):]
        elif not l.startswith("\t") and l.strip():
            in_fn = False
    return "\n".join(lines)


def p_if_expr(src):
    """`if` gives a value: `if c {\\n return a\\n}\\nreturn b` -> `return if c { a } else { b }`;
    `var x = a` + `if c {\\n x = b\\n}` -> `let x = if c { b } else { a }`"""
    src = re.sub(r"(?m)^(\t+)if ([^\n{]+) \{\n\1\treturn ([^\n]+)\n\1\}\n\1return ([^\n]+)$",
                 r"\1return if \2 { \3 } else { \4 }", src)
    src = re.sub(r"(?m)^(\t+)if ([^\n{]+) \{\n\1\treturn ([^\n]+)\n\1\} else \{\n\1\treturn ([^\n]+)\n\1\}$",
                 r"\1return if \2 { \3 } else { \4 }", src)

    def var(m):
        ind, name, a, cond, b = m.group(1), m.group(2), m.group(3), m.group(4), m.group(5)
        return f"{ind}let {name} = if {cond} {{ {b} }} else {{ {a} }}"
    return re.sub(r"(?m)^(\t+)var (\w+) = ([^\n]+)\n\1if ([^\n{]+) \{\n\1\t\2 = ([^\n]+)\n\1\}$", var, src)


def p_for_kv(src):
    """`for k in keys(m) {` + `let v = m[k]` -> `for k, v in m {`"""
    return re.sub(r"(?m)^(\t*)for (\w+) in keys\(([^()\n]+)\) \{\n\1\tlet (\w+) = \3\[\2\]\n",
                  r"\1for \2, \4 in \3 {\n", src)


def p_for_map(src):
    """a map in `for` gives its keys: `for k in keys(m)` -> `for k in m` (after for_kv)"""
    return re.sub(r"\bfor (\w+) in keys\(([^()\n]+)\)", r"for \1 in \2", p_for_kv(src))


def p_map_default(src):
    """`if !has(m, k) {\\n m[k] = v\\n}` -> `m[k] ??= v` (store v when the key is missing)"""
    return re.sub(r"(?m)^(\t*)if !has\(([^,\n]+), ([^\n]+)\) \{\n\1\t\2\[\3\] = ([^\n]+)\n\1\}$",
                  r"\1\2[\3] ??= \4", src)


def p_grouped_types(src):
    """`a: long` + `b: long` fields -> `a, b: long`; `(lo: int, hi: int)` -> `(lo, hi: int)`"""
    def fields(m):
        rows = [re.match(r"(\t+)(\w+): (.+)", l) for l in m.group(0).rstrip("\n").split("\n")]
        out, i = [], 0
        while i < len(rows):
            j = i
            while j + 1 < len(rows) and rows[j + 1].group(3) == rows[i].group(3):
                j += 1
            out.append(rows[i].group(1) + ", ".join(r.group(2) for r in rows[i:j + 1]) + ": " + rows[i].group(3))
            i = j + 1
        return "\n".join(out) + "\n"
    src = re.sub(r"(?m)(?<=^struct )([^\n]*\{\n)((?:\t\w+: [^\n=]+\n)+)(?=\})",
                 lambda m: m.group(1) + fields(re.match(r"[\s\S]*", m.group(2))), src)

    def params(m):
        head = m.group(0)
        for _ in range(6):
            head = re.sub(r"(?<=[(,] )(\w+): ([\w\[\]{}:?.]+(?: \w+)*?), (\w+): \2(?=[,)])", r"\1, \3: \2", head)
            head = re.sub(r"(?<=\()(\w+): ([\w\[\]{}:?.]+(?: \w+)*?), (\w+): \2(?=[,)])", r"\1, \3: \2", head)
        return head
    return re.sub(r"(?m)^(pub )?fn [^\n]*", params, src)


def p_walrus(src):
    """`let x = e` -> `x := e`"""
    return re.sub(r"\blet (\w+) = ", r"\1 := ", src)


def p_tight_ops(src):
    """no spaces around binary operators (already allowed; a style of `fledge fmt`)"""
    out = []
    for line in src.split("\n"):
        parts = re.split(r"(" + STR + r")", line)
        for k in range(0, len(parts), 2):
            parts[k] = re.sub(r" (==|!=|<=|>=|\+=|-=|\*=|/=|%=|&&|\|\||\?\?|[-+*/%<>=]) (?=\S)", r"\1", parts[k])
        out.append("".join(parts))
    return "\n".join(out)


def p_interp(src):
    """`"a" + x + "b"` -> `$"a{x}b"` (already allowed; a style)"""
    item = r'(?:' + STR + r'|str\([\w.\[\]]+\)|[a-z_][\w.]*(?:\[[\w.]+\])?)(?![\w.(\[])'
    chain = re.compile(r'(?<![\w.\]\)] [-+*/] )(?<![\w.])' + item + r'(?: \+ ' + item + r')+(?! [-+*/%])')

    def rep(m):
        parts = m.group(0).split(" + ")
        if not any(p.startswith('"') for p in parts) or all(p.startswith('"') for p in parts):
            return m.group(0)
        if any(p.startswith('"') and ("{" in p or "}" in p) for p in parts):
            return m.group(0)
        out = ""
        for p in parts:
            if p.startswith('"'):
                out += p[1:-1]
            else:
                inner = re.fullmatch(r"str\((.+)\)", p)
                out += "{" + (inner.group(1) if inner else p) + "}"
        return '$"' + out + '"'
    lines = []
    for line in src.split("\n"):
        lines.append(line if '$"' in line or '@"' in line else chain.sub(rep, line))
    return "\n".join(lines)


BUILTINS = ["len", "push", "pop", "has", "get", "keys", "split", "join", "find", "contains", "replace", "trim",
            "upper", "lower", "starts_with", "ends_with", "insert", "remove", "sort", "sort_by", "map", "filter",
            "any", "all", "count", "sum", "min", "max", "copy", "reverse", "unique", "str", "int", "long"]


def p_ufcs(src):
    """method-call syntax for built-ins: `len(xs)` -> `xs.len()`, `push(out, x)` -> `out.push(x)`"""
    names = "|".join(sorted(BUILTINS, key=len, reverse=True))
    pat = re.compile(r"(?<![\w.])(" + names + r")\(([\w.]+(?:\[[\w.]+\])?)(\)|, )")

    def rep(m):
        return f"{m.group(2)}.{m.group(1)}(" + (")" if m.group(3) == ")" else "")
    for _ in range(3):
        src = pat.sub(rep, src)
    return src


def p_incr(src):
    """`x += 1` -> `x++`, `x -= 1` -> `x--` (today FDG0002)"""
    return re.sub(r"(?m)^(\t*)(\S[^\n=]*?) ([+-])= 1$", lambda m: f"{m.group(1)}{m.group(2)}{m.group(3)*2}", src)


def p_short_names(src):
    """shorter built-in names: starts_with/ends_with -> starts/ends, read_file/write_file -> read/write,
    file_exists -> exists, read_input -> input, sort_by -> sortby"""
    for a, b in [("starts_with", "starts"), ("ends_with", "ends"), ("read_file", "read"), ("write_file", "write"),
                 ("file_exists", "exists"), ("read_input", "input")]:
        src = re.sub(r"(?<![\w.])" + a + r"\(", b + "(", src)
    return src


def p_for_each(src):
    """`for i in 0..len(a) {` whose body uses i only as `a[i]` -> `for x in a {` (already allowed; a style)"""
    lines = src.split("\n")
    i = 0
    while i < len(lines):
        m = re.match(r"(\t*)(parallel )?for (\w+) in 0\.\.len\(([\w.]+)\) \{$", lines[i])
        if m and not m.group(2):
            ind, var, arr = m.group(1), m.group(3), m.group(4)
            j = i + 1
            while j < len(lines) and lines[j] != ind + "}":
                j += 1
            body = "\n".join(lines[i + 1:j])
            uses = re.findall(r"(?<![\w.])" + re.escape(var) + r"\b", body)
            idx = re.findall(re.escape(arr) + r"\[" + re.escape(var) + r"\]", body)
            assigned = re.search(re.escape(arr) + r"\[" + re.escape(var) + r"\]\s*([-+*/]?=)[^=]", body)
            if uses and len(uses) == len(idx) and not assigned:
                name = "it"
                lines[i] = f"{ind}for {name} in {arr} {{"
                for k in range(i + 1, j):
                    lines[k] = lines[k].replace(f"{arr}[{var}]", name)
        i += 1
    return "\n".join(lines)


def p_destructure(src):
    """`let a = p.a` + `let b = p.b` -> `let {a, b} = p`"""
    def rep(m):
        rows = re.findall(r"let (\w+) = ([\w.]+)\.(\w+)", m.group(0))
        if any(r[0] != r[2] for r in rows) or len({r[1] for r in rows}) != 1:
            return m.group(0)
        ind = re.match(r"\t*", m.group(0)).group(0)
        return f"{ind}let {{{', '.join(r[0] for r in rows)}}} = {rows[0][1]}\n"
    return re.sub(r"(?m)(?:^(\t*)let (\w+) = ([\w.]+)\.\2\n)(?:\1let (\w+) = \3\.\4\n)+", rep, src)


def split_args(s):
    out, depth, cur, q = [], 0, "", False
    for ch in s:
        if q:
            cur += ch
            if ch == '"':
                q = False
            continue
        if ch == '"':
            q = True
        if ch in "([{":
            depth += 1
        if ch in ")]}":
            if depth == 0:
                break
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def default_args(files_src):
    """Default arguments: for each function of a program, trailing parameters that every call passes as the same
    literal could get that literal as default. Returns {file: rewritten src}."""
    defs = {}
    for src in files_src.values():
        for m in re.finditer(r"(?m)^(?:pub\s+)?fn (\w+)\(", src):
            defs[m.group(1)] = []
    if not defs:
        return files_src
    calls = collections.defaultdict(list)
    for f, src in files_src.items():
        for m in re.finditer(r"(?<![\w.])(?:\w+\.)?(\w+)\(", src):
            if m.group(1) in defs and not src[max(0, m.start() - 3):m.start()].endswith("fn "):
                args = split_args(src[m.end():])
                calls[m.group(1)].append((f, m.end(), args))
    drop = {}
    for name, cs in calls.items():
        if len(cs) < 2:
            continue
        n = min(len(a) for _, _, a in cs)
        if n == 0 or any(len(a) != len(cs[0][2]) for _, _, a in cs):
            continue
        k = 0
        while k < n:
            vals = {a[len(a) - 1 - k] for _, _, a in cs}
            if len(vals) == 1 and re.fullmatch(r"-?\d+(\.\d+)?|true|false|" + STR, next(iter(vals))):
                k += 1
            else:
                break
        if k:
            drop[name] = k
    out = dict(files_src)
    for name, k in drop.items():
        for f, pos, args in sorted(calls[name], key=lambda c: -c[1]):
            src = out[f]
            # rewrite the argument text from pos: drop the last k arguments
            depth, j, q = 0, pos, False
            while j < len(src):
                ch = src[j]
                if q:
                    if ch == '"':
                        q = False
                elif ch == '"':
                    q = True
                elif ch in "([{":
                    depth += 1
                elif ch in ")]}":
                    if depth == 0:
                        break
                    depth -= 1
                j += 1
            keep = args[:len(args) - k]
            out[f] = src[:pos] + ", ".join(keep) + src[j:]
    return out


PROPOSALS = [
    ("zero_fields", p_zero_fields, "syntax", "struct literal fields left out are zero: `Acc {}`"),
    ("field_init", p_field_init, "syntax", "field-init shorthand: `Point { x, y }`"),
    ("implicit_return", p_implicit_return, "syntax", "last expression of a fn is its value"),
    ("if_expr", p_if_expr, "syntax", "`if` as an expression: `return if c { a } else { b }`"),
    ("for_kv", p_for_kv, "syntax", "`for k, v in m` over a map"),
    ("for_map", p_for_map, "syntax", "`for k in m` gives keys (with for_kv)"),
    ("map_default", p_map_default, "syntax", "`m[k] ??= v` stores v when k is missing"),
    ("grouped_types", p_grouped_types, "syntax", "`a, b: long` in fields and parameters"),
    ("default_args", None, "syntax", "default arguments for trailing literal parameters"),
    ("destructure", p_destructure, "syntax", "`let {a, b} = p`"),
    ("incr", p_incr, "syntax", "`x++` / `x--`"),
    ("walrus", p_walrus, "syntax", "`x := e` for `let x = e`"),
    ("ufcs", p_ufcs, "syntax", "method-call syntax for built-ins: `xs.len()`"),
    ("short_names", p_short_names, "library", "shorter built-in names (starts, ends, read, write, exists, input)"),
    ("tight_ops", p_tight_ops, "style", "no spaces around operators (already legal)"),
    ("interp", p_interp, "style", "`$\"a{x}\"` instead of `\"a\" + str(x)` (already legal)"),
    ("for_each", p_for_each, "style", "`for x in a` instead of an index loop (already legal)"),
]


def corpus_texts():
    """{group: {file: code}} of all Fledge files, comments stripped."""
    out = {}
    for gname, langs in corpus.groups().items():
        out[gname] = {corpus.rel(f): breakdown.strip_comments(open(f).read(), "fdg") for f in langs["fdg"]}
    return out


def apply(name, fn, files):
    if name == "default_args":
        return default_args(files)
    return {f: fn(s) for f, s in files.items()}


def main():
    texts = corpus_texts()
    if "--show" in sys.argv:
        name = sys.argv[sys.argv.index("--show") + 1]
        fn = dict((p[0], p[1]) for p in PROPOSALS)[name]
        import difflib
        shown = 0
        for g, files in texts.items():
            new = apply(name, fn, files)
            for f in files:
                if new[f] != files[f]:
                    for d in difflib.unified_diff(files[f].split("\n"), new[f].split("\n"), f, f, n=0, lineterm=""):
                        print(d)
                        shown += 1
                    if shown > 80:
                        return
        return
    flat = {f"{g}|{f}": s for g, files in texts.items() for f, s in files.items()}
    base = toks.count(flat)
    res = {"base": {}, "proposals": {}}
    for g in texts:
        res["base"][g] = [sum(base[k][e] for k in flat if k.startswith(g + "|")) for e in (0, 1)]
    res["base"]["all"] = [sum(v[e] for v in base.values()) for e in (0, 1)]
    for name, fn, kind, desc in PROPOSALS:
        new = {}
        for g, files in texts.items():
            for f, s in apply(name, fn, files).items():
                new[f"{g}|{f}"] = s
        changed = sum(1 for k in flat if new[k] != flat[k])
        cnt = toks.count(new)
        r = {"kind": kind, "desc": desc, "files_changed": changed, "groups": {}}
        for g in list(texts) + ["all"]:
            keys = [k for k in flat if g == "all" or k.startswith(g + "|")]
            b = [sum(base[k][e] for k in keys) for e in (0, 1)]
            a = [sum(cnt[k][e] for k in keys) for e in (0, 1)]
            r["groups"][g] = {"saved": [b[e] - a[e] for e in (0, 1)],
                              "pct": [round(100.0 * (b[e] - a[e]) / b[e], 2) if b[e] else 0 for e in (0, 1)]}
        res["proposals"][name] = r
        print(f"{name:16} {kind:8} all {r['groups']['all']['pct'][0]:5.2f}% o200k {r['groups']['all']['pct'][1]:5.2f}% cl100k"
              f"  logscope {r['groups']['logscope']['pct'][0]:5.2f}%  minidb {r['groups']['minidb']['pct'][0]:5.2f}%")
    # all syntax proposals at once (in this order), as one program
    combo = dict(flat)
    for name, fn, kind, desc in PROPOSALS:
        if kind == "syntax" and name not in ("walrus", "ufcs"):
            byg = collections.defaultdict(dict)
            for k, s in combo.items():
                g, f = k.split("|", 1)
                byg[g][f] = s
            for g, files in byg.items():
                for f, s in apply(name, fn, files).items():
                    combo[f"{g}|{f}"] = s
    cnt = toks.count(combo)
    r = {"groups": {}}
    for g in list(texts) + ["all"]:
        keys = [k for k in flat if g == "all" or k.startswith(g + "|")]
        b = [sum(base[k][e] for k in keys) for e in (0, 1)]
        a = [sum(cnt[k][e] for k in keys) for e in (0, 1)]
        r["groups"][g] = {"saved": [b[e] - a[e] for e in (0, 1)], "pct": [round(100.0 * (b[e] - a[e]) / b[e], 2) for e in (0, 1)]}
    res["combined_syntax"] = r
    print("combined syntax (without walrus, ufcs):", r["groups"]["all"]["pct"], "logscope", r["groups"]["logscope"]["pct"])
    json.dump(res, open(os.path.join(HERE, "proposals.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
