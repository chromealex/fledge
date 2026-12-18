#!/usr/bin/env python3
"""Where the tokens of Fledge, Rust and Python programs go: by lexical category and by construct.

  NODE_PATH=/path/to/node_modules python3 experiments/tokens/breakdown.py
Writes experiments/tokens/breakdown.json. Code is counted without comments and blank lines (as bench/tokens.cjs),
except in the "comments" figures.
"""
import collections
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import corpus  # noqa: E402
import lex  # noqa: E402
import toks as tk  # noqa: E402

ENCS = ["o200k", "cl100k"]


def strip_comments(src, lang):
    cats, _ = lex.lex(src, lang)
    out = "".join(ch for ch, c in zip(src, cats) if c != "comment")
    lines = [l.rstrip() for l in out.split("\n")]
    if lang == "py":  # docstrings that stand alone are comments too
        text = "\n".join(lines)
        text = re.sub(r'(?m)^\s*("""|\'\'\')[\s\S]*?\1\s*$', "", text)
        lines = text.split("\n")
    return "\n".join(l for l in lines if l.strip()) + "\n"


# ---- constructs: every line of code gets one kind ----
KINDS = ["import", "fn header", "type decl", "binding", "assignment", "if / else", "loop header", "match",
         "return", "call statement", "struct literal", "closing", "test / assert", "error handling", "other"]


def struct_literal_lines(lines, lang):
    """Indexes of lines that are inside a multi-line struct literal (Fledge and Rust), not its first line."""
    inside = set()
    if lang == "py":
        return inside
    stack = []  # per open brace: is it a struct literal?
    for i, line in enumerate(lines):
        code = re.sub(r'"(\\.|[^"\\])*"', '""', line)
        if stack and stack[-1]:
            inside.add(i)
        for m in re.finditer(r"[{}]", code):
            if m.group(0) == "{":
                before = code[:m.start()]
                lit = bool(re.search(r"\b[A-Z]\w*\s*$", before)) and not re.search(
                    r"\b(struct|enum|impl|trait|match|union)\b", before)
                stack.append(lit)
            elif stack:
                stack.pop()
    return inside


def kind(line, lang, in_lit, in_struct):
    s = line.strip()
    if in_lit:
        return "struct literal"
    if re.fullmatch(r"[)}\]]+[,;)]*\)?;?", s) or s in ("}", "})", "});", "},", ");"):
        return "closing"
    if in_struct:
        return "type decl"
    w = re.match(r"(pub\s+)?(\w+)", s)
    first = w.group(2) if w else ""
    if lang == "py":
        if first in ("import", "from"):
            return "import"
        if first == "def":
            return "fn header"
        if first == "class" or s.startswith("@"):
            return "type decl"
        if first in ("if", "elif", "else"):
            return "if / else"
        if first in ("for", "while"):
            return "loop header"
        if first == "return":
            return "return"
        if first in ("try", "except", "raise", "finally", "with"):
            return "error handling"
        if first == "assert":
            return "test / assert"
        if first == "match" or first == "case":
            return "match"
        if re.match(r"[\w.\[\]\"', ]+\s*([-+*/%|&^]|//)?=[^=]", s):
            return "assignment"
    else:
        if first in ("use", "mod", "extern") and not s.startswith("extern fn"):
            return "import"
        if first == "fn" or s.startswith("extern fn") or re.match(r"(pub\s+)?(async\s+)?fn\b", s):
            return "fn header"
        if first in ("struct", "enum", "impl", "trait", "type") or s.startswith("#["):
            return "type decl"
        if first in ("let", "var", "const", "static"):
            if re.match(r"let\s+(Ok|Some|Err)\(", s) or " else {" in s:
                return "error handling"
            return "binding"
        if first in ("if", "else") or s.startswith("} else"):
            if re.match(r"(\}\s*else\s+)?if\s+let\b", s) or re.match(r"\}?\s*else\s+\w+\s*\{", s) and lang == "fdg" and not s.startswith("} else if"):
                return "error handling"
            return "if / else"
        if first in ("for", "while", "loop", "parallel"):
            return "loop header"
        if first == "match" or "=>" in s:
            return "match"
        if first == "return" or (lang == "rs" and re.match(r"(Ok|Some)\(", s)):
            return "return"
        if first in ("test", "assert") or s.startswith("#[test]") or s.startswith("assert"):
            return "test / assert"
        if first == "fail" or s.startswith("Err(") or s.startswith("return Err"):
            return "error handling"
        if re.match(r"[\w.\[\]*]+(\[[^\]]*\])?\s*([-+*/%|&^]|<<|>>)?=[^=]", s):
            return "assignment"
    if re.match(r"[\w.]+(::\w+)*!?\(.*\)[?;]*$", s) or re.match(r"[\w.]+\s*\(", s):
        return "call statement"
    return "other"


def struct_body_lines(lines, lang):
    out = set()
    if lang == "py":
        return out
    depth_at = None
    depth = 0
    for i, line in enumerate(lines):
        s = line.strip()
        if depth_at is None and re.match(r"(pub\s+)?(struct|enum)\s+\w+.*\{\s*$", s):
            depth_at = depth
            depth += 1
            continue
        opens, closes = s.count("{"), s.count("}")
        if depth_at is not None and depth > depth_at:
            out.add(i)
        depth += opens - closes
        if depth_at is not None and depth <= depth_at:
            depth_at = None
            out.discard(i)
    return out


def analyse(path, lang, text):
    """Tokens of the code of one file by category, keyword and construct, for both encodings."""
    ps = tk.pieces({"x": text})["x"]
    cats, words = lex.lex(text, lang)
    lines = text.split("\n")
    lit = struct_literal_lines(lines, lang)
    body = struct_body_lines(lines, lang)
    line_kind = [kind(l, lang, i in lit, i in body) for i, l in enumerate(lines)]
    line_of = []
    for i, l in enumerate(lines):
        line_of += [i] * (len(l) + 1)
    res = {}
    for enc in ENCS:
        by_cat, by_kw, by_kind = collections.Counter(), collections.Counter(), collections.Counter()
        pos = 0
        for p in ps[enc]:
            j = pos
            while j < pos + len(p) and text[j] in " \t\r\n":
                j += 1
            if j < pos + len(p):
                c = cats[j]
                if c == "keyword":
                    by_kw[words[j]] += 1
                ln = line_of[j]
            else:
                c = "layout"
                ln = line_of[min(pos, len(line_of) - 1)]
            by_cat[c] += 1
            by_kind[line_kind[ln] if ln < len(line_kind) else "other"] += 1
            pos += len(p)
        res[enc] = {"total": len(ps[enc]), "cat": dict(by_cat), "kw": dict(by_kw), "kind": dict(by_kind)}
    res["lines"] = len([l for l in lines if l.strip()])
    res["kind_lines"] = dict(collections.Counter(k for k, l in zip(line_kind, lines) if l.strip()))
    return res


def add(a, b):
    if isinstance(b, dict):
        for k, v in b.items():
            a[k] = add(a.get(k, {} if isinstance(v, dict) else 0), v)
        return a
    return a + b


def main():
    out = {"groups": {}, "pairs": {}, "files": {}}
    raw = {}
    for gname, langs in corpus.groups().items():
        out["groups"][gname] = {}
        for lang, files in langs.items():
            agg = {}
            for f in files:
                src = open(f).read()
                code = strip_comments(src, lang)
                r = analyse(f, lang, code)
                out["files"][corpus.rel(f)] = {"o200k": r["o200k"]["total"], "cl100k": r["cl100k"]["total"], "lines": r["lines"]}
                raw[corpus.rel(f)] = src
                agg = add(agg, r)
            if files:
                out["groups"][gname][lang] = agg
    # comments: whole files against code only
    rc = tk.count(raw)
    for f, (o, c) in rc.items():
        out["files"][f]["o200k_with_comments"] = o
        out["files"][f]["cl100k_with_comments"] = c
    for name, f, r, p in corpus.pairs():
        out["pairs"][name] = {}
        for lang, files in (("fdg", f), ("rs", r), ("py", p)):
            if files:
                out["pairs"][name][lang] = {e: sum(out["files"][corpus.rel(x)][e] for x in files) for e in ("o200k", "cl100k", "lines")}
    json.dump(out, open(os.path.join(HERE, "breakdown.json"), "w"), indent=1, sort_keys=True)
    print("wrote breakdown.json")


if __name__ == "__main__":
    main()
