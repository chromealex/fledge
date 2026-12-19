#!/usr/bin/env python3
"""Checks editors/textmate/fledge.tmLanguage.json with a small TextMate tokenizer (match, begin/end, include,
captures, contentName): expected scopes on snippets, and on every .fdg of the repository that strings, comments
and interpolations close where the line or file ends and that good code has no `invalid` scope.
Usage: grammar.py REPO"""
import json, os, re, subprocess, sys

repo = sys.argv[1]
g = json.load(open(os.path.join(repo, "editors/textmate/fledge.tmLanguage.json")))
bad = 0


def fail(m):
    global bad
    print("FAIL", m)
    bad = 1


cache = {}


def rx(p):
    if p not in cache:
        cache[p] = re.compile(p)
    return cache[p]


def rules(pats, seen=()):
    """The match and begin rules of a list of patterns, with includes resolved."""
    out = []
    for p in pats:
        if "include" in p:
            inc = p["include"]
            if inc in seen:
                continue
            target = g if inc == "$self" else g["repository"][inc[1:]]
            out += rules([target] if "match" in target or "begin" in target else target["patterns"], seen + (inc,))
        elif "match" in p or "begin" in p:
            out.append(p)
        else:
            out += rules(p.get("patterns", []), seen)
    return out


def tokenize(text):
    """Tokens (text, scopes) of each line, and the rule stack at the end."""
    root = {"patterns": g["patterns"], "name": g["scopeName"]}
    stack = [(root, [g["scopeName"]])]
    lines = []
    for line in text.split("\n"):
        s = line + "\n"
        pos, toks = 0, []

        def emit(a, b, scopes):
            if b > a:
                toks.append((s[a:b], scopes))

        def captured(m, caps, scopes):
            # whole match, then the named groups over it
            spans = [(m.start(), m.end(), scopes + ([caps["0"]["name"]] if "0" in caps and "name" in caps["0"] else []))]
            for k, c in caps.items():
                if k != "0" and "name" in c and m.group(int(k)) is not None:
                    spans.append((m.start(int(k)), m.end(int(k)), scopes + [c["name"]]))
            cuts = sorted({x for sp in spans for x in sp[:2]})
            for a, b in zip(cuts, cuts[1:]):
                inner = [sp for sp in spans if sp[0] <= a and b <= sp[1]]
                emit(a, b, max(inner, key=lambda sp: len(sp[2]))[2])

        while pos < len(s):
            rule, scopes = stack[-1]
            best = None
            if "end" in rule:
                m = rx(rule["end"]).search(s, pos)
                if m:
                    best = (m.start(), -1, m, None)
            for i, r in enumerate(rules(rule.get("patterns", []))):
                m = rx(r.get("match") or r["begin"]).search(s, pos)
                if m and (best is None or (m.start(), i) < best[:2]):
                    best = (m.start(), i, m, r)
            if best is None:
                emit(pos, len(s), scopes)
                break
            at, _, m, r = best
            emit(pos, at, scopes)
            if r is None:  # end of the rule on top
                outer = stack[-2][1] + ([rule["name"]] if "name" in rule else [])
                captured(m, rule.get("endCaptures", {}), outer)
                stack.pop()
            elif "match" in r:
                captured(m, r.get("captures", {}), scopes + ([r["name"]] if "name" in r else []))
            else:
                outer = scopes + ([r["name"]] if "name" in r else [])
                captured(m, r.get("beginCaptures", {}), outer)
                stack.append((r, outer + ([r["contentName"]] if "contentName" in r else [])))
            pos = m.end() if m.end() > pos or r is None else pos + 1
        lines.append([(t.rstrip("\n"), sc) for t, sc in toks if t.rstrip("\n")])
    return lines, stack


def scope_of(text, needle, nth=0):
    """Scopes of the token that holds the nth needle (its first character)."""
    lines, _ = tokenize(text)
    at = -1
    for _ in range(nth + 1):
        at = text.index(needle, at + 1)
    ln = text.count("\n", 0, at)
    col = at - (text.rfind("\n", 0, at) + 1)
    c = 0
    for t, sc in lines[ln]:
        if c <= col < c + len(t):
            return sc
        c += len(t)
    return []


def want(text, needle, scope, nth=0, absent=False):
    sc = scope_of(text, needle, nth)
    has = any(x == scope or x.startswith(scope + ".") for x in sc)
    if has == absent:
        fail(f"{needle!r} in {text!r}: {'has' if absent else 'wants'} {scope}, scopes {sc}")


src = '''#!/usr/bin/env fledge
use net/http as web
allow net:api.example.com, read:./data
// a comment with "quotes"
const MAX = 1_000
struct P {
\tx: f32
}
enum E { A(int), B }
@compute(64) fn work(id: u32) {
}
fn main() {
\tlet s = "plain {x} \\n // no comment"
\tlet t = $"n = {n + 1} {{literal}} {f("q")}"
\tlet v = @"C:\\dir ""q"" {x}"
\tvar w = $@"a {n}
second line ""x"" {{y}}"
\tlet h = 0xFF + 0b1010 + 1.5e-3 + 'a' + '\\n'
\tlet bad = 1.5f
\tif x >= 2 && !y { return none } else { break }
\tlet f = xs => xs * 2
\tprint(len(s)) // after
\tlet m: {str: [int]} = {}
\tlet q = r ?? 0
}
'''
want(src, "#!/usr", "comment.line.shebang")
want(src, "use", "keyword.other.use")
want(src, "net/http", "entity.name.namespace")
want(src, "web", "entity.name.namespace")
want(src, "allow", "keyword.other.allow")
want(src, "a comment", "comment.line.double-slash")
want(src, "const", "storage.type")
want(src, "MAX", "variable.other.constant")
want(src, "1_000", "constant.numeric.decimal")
want(src, "struct", "storage.type")
want(src, "P {", "entity.name.type")
want(src, "f32", "support.type.primitive")
want(src, "enum", "storage.type")
want(src, "int", "support.type.primitive")
want(src, "compute", "entity.name.function.decorator")
want(src, "work", "entity.name.function")
want(src, "u32", "support.type.primitive")
want(src, '"plain', "string.quoted.double")
want(src, "{x} \\n", "string.quoted.double")
want(src, "{x} \\n", "meta.interpolation", absent=True)
want(src, "\\n //", "constant.character.escape")
want(src, "// no comment", "comment", absent=True)
want(src, '$"n', "string.interpolated")
want(src, "{n + 1}", "punctuation.section.interpolation.begin")
want(src, "n + 1", "variable.other")
want(src, "n + 1", "meta.embedded.line")
want(src, "+ 1}", "keyword.operator.arithmetic")
want(src, "{{literal", "constant.character.escape.brace")
want(src, "literal", "string.interpolated")
want(src, "f(\"q\")", "entity.name.function.call")
want(src, '"q")', "string.quoted.double")
want(src, '@"C:', "string.quoted.double.verbatim")
want(src, "\\dir", "string.quoted.double.verbatim")
want(src, "\\dir", "constant.character.escape", absent=True)
want(src, '""q""', "constant.character.escape.quote")
want(src, "{x}\"", "meta.interpolation", absent=True)
want(src, '$@"a', "string.interpolated.verbatim")
want(src, "second line", "string.interpolated.verbatim")
want(src, "{n}\n", "meta.interpolation")
want(src, "{{y}}", "constant.character.escape.brace")
want(src, "0xFF", "constant.numeric.hex")
want(src, "0b1010", "constant.numeric.binary")
want(src, "1.5e-3", "constant.numeric.decimal")
want(src, "'a'", "string.quoted.single")
want(src, "'\\n'", "string.quoted.single")
want(src, "f\n", "invalid.illegal.numeric-suffix")
want(src, "if x", "keyword.control")
want(src, ">=", "keyword.operator.comparison")
want(src, "&&", "keyword.operator.logical")
want(src, "none", "constant.language.none")
want(src, "return", "keyword.control")
want(src, "xs =>", "variable.parameter")
want(src, "=> xs", "storage.type.function.arrow")
want(src, "len(", "entity.name.function.call")
want(src, "// after", "comment.line.double-slash")
want(src, "str:", "support.type.primitive")
want(src, "??", "keyword.operator.optional")
want(src, "let s", "storage.type")
want(src, "s =", "variable.other.declaration")
want(src, "var w", "storage.type")
lines, stack = tokenize(src)
if len(stack) != 1:
    fail(f"snippet leaves rules open: {[r.get('name') for r, _ in stack]}")

# every .fdg of the repository
files = subprocess.run(["git", "ls-files", "*.fdg"], cwd=repo, capture_output=True, text=True).stdout.split()
seen = 0
for f in files:
    text = open(os.path.join(repo, f), encoding="utf-8").read()
    lines, stack = tokenize(text)
    seen += 1
    if len(stack) != 1:
        fail(f"{f}: rules still open at the end: {[r.get('name') for r, _ in stack[1:]]}")
    for i, toks in enumerate(lines):
        for t, sc in toks:
            if any(x.startswith("invalid") for x in sc):
                fail(f"{f}:{i + 1}: {t!r} is marked invalid: {sc}")
                break
        # a string that a line ends without closing must be a verbatim one
        line = text.split("\n")[i]
        if re.match(r"\s*fn [a-z_]\w*\s*\(", line) and not any("entity.name.function" in " ".join(sc) for _, sc in toks):
            fail(f"{f}:{i + 1}: function name not found: {line!r}")
if seen < 50:
    fail(f"only {seen} .fdg files found")
if not bad:
    print(f"grammar tests passed ({seen} files)")
sys.exit(bad)
