#!/usr/bin/env python3
"""Moves what a standard module keeps for itself from std/NAME.fdg to std/NAME/internal/core.fdg, and takes the `_`
off its names. Private: names with `_`, and C functions that spec/modules/NAME.md does not name.
Usage: tools/std_internal.py [--apply] FLEDGE OUT [NAME...]   writes the new std to the folder OUT; FLEDGE reads it from there
(FLEDGE_STD=OUT) and says where a name needs the name of its file in front. Nothing in std/ changes
without --apply, which then moves the files into std/, the names in C_TABLE of src/caps.rs, the list INTERNAL of
src/stdlib.rs, and takes the lines for FLEDGE_STD out."""
import json, os, re, shutil, subprocess, sys, tempfile

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
# C functions that the code the compiler makes calls (src/derive.rs)
KEEP = {"prop": "gen_", "json": "_numeric_rows"}
# modules that are also packages of one file (tools/std_packages.py): they stay whole, with their `_`
WHOLE = {"fixed", "html", "url", "vector"}
# names that need another one than the one without `_`: MODULE: {OLD: NEW}
RENAME = {
    "cli": {"_find": "_find_option"},
    "llm": {"_get": "_get_text", "_int": "_small_int"},
    "crypto": {"_in": "_buffer_at"},
    "json": {"_len": "_out_len", "_int": "_write_int"},
    "log": {"_log": "_put_line"},
    "regex": {"_match": "_make_match"},
    "unicode": {"_len": "_count_clusters"},
    "url": {"_lower": "_lower_ascii"},
    "window": {"_img": "_pictures"},
    "zip": {"_long": "_to_long"},
}
ITEM = re.compile(r"^(?:@\w+.*\n)*(?:extern )?(fn|value struct|struct|enum|interface|const|let|var) (\w+|[^\w\s(]+)", re.M)
WORD = re.compile(r"[A-Za-z_]\w*")
PRIV = re.compile(r"(?<![A-Za-z0-9_])_[A-Za-z]\w*")


GLUED = set()  # texts of items that follow the one before without an empty line


def items(text):
    """[(kind, name, text)]: every top-level item with the comment lines above it; `use` and `link` lines and the
    comment at the start of the file are the head."""
    lines = text.split("\n")
    out, buf, k = [], [], 0
    head = []
    while k < len(lines) and (lines[k].startswith("//") or not lines[k].strip() or re.match(r"(use|link) ", lines[k])):
        # a comment directly above an item belongs to the item
        j = k
        while j < len(lines) and lines[j].startswith("//"):
            j += 1
        if j > k and j < len(lines) and lines[j].strip() and not re.match(r"(use|link) ", lines[j]):
            break
        head += lines[k:max(j, k + 1)]
        k = max(j, k + 1)
    while k < len(lines):
        l = lines[k]
        buf.append(l)
        k += 1
        if not l.strip() or l.startswith("//") or l.startswith("@"):
            continue
        if l.rstrip().endswith(("{", "(", "[")) or (not l.startswith("extern") and "{" not in l and l.startswith("fn ")):
            while k < len(lines):
                buf.append(lines[k])
                k += 1
                if re.match(r"[}\])]", buf[-1]):
                    break
        m = ITEM.search("\n".join(x for x in buf if not x.startswith("//")))
        if not m:
            raise SystemExit(f"no item: {buf}")
        out.append((m[1], m[2], "\n".join(buf).strip("\n")))
        if out[1:] and buf[0].strip():
            GLUED.add(out[-1][2])
        buf = []
    if any(x.strip() for x in buf):
        raise SystemExit(f"text after the last item: {buf}")
    return "\n".join(head).strip("\n"), out


def is_c(text):
    return any(l.startswith("extern fn") for l in text.split("\n"))


def plan(name):
    src = open(f"{ROOT}/std/{name}.fdg").read()
    for old, new in RENAME.get(name, {}).items():
        src = re.sub(rf"(?<![A-Za-z0-9_]){old}(?![A-Za-z0-9_])", new, src)
    page = open(f"{ROOT}/spec/modules/{name}.md").read()
    head, its = items(src)
    raw = name in ("c", "com", "js", "objc", "vk", "webgl", "webgpu")
    own = {n for _, n, t in its if not n.startswith(KEEP.get(name, " ")) and (n.startswith("_") or is_c(t) and not raw and name != "math" and not re.search(rf"\b{n}\b", page))}
    return head, its, own


STR = re.compile(r'(\$?)"(?:[^"\\\n]|\\.)*"')


def bare(text):
    """Takes the `_` off all names in text; in a string only inside the {} of $"..."."""
    cut = lambda s: PRIV.sub(lambda m: m[0][1:], s)
    out, at = [], 0
    for m in STR.finditer(text):
        out.append(cut(text[at:m.start()]))
        out.append(re.sub(r"\{[^{}]*\}", lambda h: cut(h[0]), m[0]) if m[1] else m[0])
        at = m.end()
    return "".join(out) + cut(text[at:])


def builtins():
    """built-in functions, conversions and keywords: a name without `_` must not hide one its file uses"""
    a, l = open(f"{ROOT}/src/ast.rs").read(), open(f"{ROOT}/src/lexer.rs").read()
    pick = lambda s, at: set(re.findall(r'"(\w+)"', s[s.index(at):].split("];")[0]))
    return pick(a, "const BUILTINS:"), pick(l, "const KEYWORDS:")


def clashes(name, its, own):
    """names that would meet another one in the same file or the same struct"""
    core = [n for n in own]
    out = [f"{name}.{n}" for n in core if n.startswith("_") and n[1:] in own]
    calls, words = builtins()
    calls |= {"int", "long", "str", "f64", "f32", "bool"}
    inside = "\n".join(t for _, n, t in its if n in own)
    for n in own:
        b = n.lstrip("_")
        if b != n and (b in words or b in calls and re.search(rf"(?<![\w.]){b}\(", inside)):
            out.append(f"{name}.{n} (hides the built-in `{b}`)")
    for kind, n, t in its:
        if "struct" in kind:
            f = re.findall(r"^\s+(\w+):", t, re.M)
            out += [f"{name}.{n}.{x}" for x in f if x.startswith("_") and x[1:] in f]
    return out


MARK = "// ---- generated by tools/vkgen.py"


def generator(out):
    """tools/vkgen.py writes std/vk.fdg: its start moves to the split files too, and what it makes calls core."""
    shutil.copy(f"{out}/vk/internal/core.fdg", f"{ROOT}/tools/vk_core.fdg")
    open(f"{ROOT}/tools/vk_head.fdg", "w").write(open(f"{out}/vk.fdg").read().split(MARK)[0].rstrip("\n") + "\n")
    p = f"{ROOT}/tools/vkgen.py"
    t = re.sub(r'(?<=[ "\\t])_(alloc|off|put\w*|get\w*)(?=[("])', r"core.\1", open(p).read()).replace("\\t_put32(", "\\tcore.put32(").replace("\\t_putbits(", "\\tcore.putbits(")
    a = '    chead = open(root + "/tools/vk_head.c").read()\n'
    if t.count(a) != 1:
        raise SystemExit("tools/vkgen.py: its main changed, see generator()")
    t = t.replace(a, a + '    shutil.copy(root + "/tools/vk_core.fdg", root + "/std/vk/internal/core.fdg")  # what the module keeps for itself\n')
    t = t.replace("import re\nimport sys\n", "import re\nimport shutil\nimport sys\n")
    open(p, "w").write(t)


def apply(out, owned):
    if "vk" in owned:
        generator(out)
    for name in owned:
        os.makedirs(f"{ROOT}/std/{name}/internal", exist_ok=True)
        for f in (f"{name}.fdg", f"{name}/internal/core.fdg"):
            shutil.copy(f"{out}/{f}", f"{ROOT}/std/{f}")
    p = f"{ROOT}/src/caps.rs"
    t = open(p).read()
    a = t.index("const C_TABLE:")
    b = t.index("\n];", a)

    def entry(m):
        return re.sub(r"(?<!\w)_\w+", lambda w: RENAME.get(m[1], {}).get(w[0], w[0])[1:], m[0]) if m[1] in owned else m[0]
    body = re.sub(r'\("(\w+)", "[^"]*"', entry, t[a:b])
    open(p, "w").write(t[:a] + body + t[b:])
    p = f"{ROOT}/src/stdlib.rs"
    t = open(p).read()
    t = "".join(l for l in t.splitlines(True) if "// SCRATCH" not in l)
    t = t.replace("INTERNAL: &[Module] = &[\n", "INTERNAL: &[Module] = &[\n" + "".join(f'    internal!("{n}"),\n' for n in sorted(owned)))
    open(p, "w").write(t)


def main():
    do = "--apply" in sys.argv
    if do:
        sys.argv.remove("--apply")
    fledge, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
    names = sys.argv[3:] or sorted(f[:-4] for f in os.listdir(f"{ROOT}/std") if f.endswith(".fdg") and f[:-4] not in WHOLE)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    for f in os.listdir(f"{ROOT}/std"):
        if f.endswith(".fdg"):
            shutil.copy(f"{ROOT}/std/{f}", out)
    taken, parts = [], {}
    for name in names:
        head, its, own = plan(name)
        if own:
            parts[name] = (head, its, own)
            taken += clashes(name, its, own)
    split = {}
    for name, (head, its, own) in parts.items():
        uses = [l for l in head.split("\n") if l.startswith("use ")]
        links = [l for l in head.split("\n") if l.startswith("link ")]
        about = "\n".join(l for l in head.split("\n") if not re.match(r"(use|link) ", l)).strip("\n")
        files = []
        for inside in (False, True):
            body = []
            for _, n, t in its:
                if (n in own) != inside:
                    continue
                glued = t in GLUED
                if not inside:  # its own private functions are in core now
                    for p in own:
                        t = re.sub(rf"(?<![A-Za-z0-9_])(?<!(?<!\.)\.){p}(?![A-Za-z0-9_]|: )", f"core.{p}", t)  # not a field of that name
                body.append(("\n" if glued else "\n\n") + t)
            text = "".join(body).strip("\n")
            for other in parts:  # `_img._fits` of another module
                for u in uses:
                    m = re.fullmatch(rf"use {other}(?: as (\w+))?", u)
                    if m:
                        alias = m[1] or other
                        for p in parts[other][2]:
                            text = re.sub(rf"(?<![A-Za-z0-9_.]){alias}\.{p}(?![A-Za-z0-9_])", f"{other}_core.{p}", text)
            if inside:  # `key()` of the public file, which the function `_key` of core would hide once it has no `_`
                public = {n for _, n, _ in its} - own
                for n in {p[1:] for p in own if p.startswith("_")} & public:
                    text = re.sub(rf"(?<![A-Za-z0-9_.])(?<!fn ){n}\(", f"{name}.{n}(", text)
            text = bare(text)
            mine = [u for u in uses if re.search(rf"\b{u.split()[-1].split('/')[-1].lstrip('_')}\.", text)]
            mine += [f"use {o}/internal/core as {o}_core" for o in parts if f"{o}_core." in text]
            mine = [PRIV.sub(lambda m: m[0][1:], u) for u in mine]
            if inside:
                top = f"// What std/{name}.fdg keeps for itself."
                files.append([top, links, mine, text])
            else:
                files.append([about, [], [f"use {name}/internal/core"] + mine, text])
        # a module used only for its C code (mail uses http): the line stays, beside the C functions
        kept = {u for _, _, us, _ in files for u in us}
        files[1][2] += [u for u in uses if PRIV.sub(lambda m: m[0][1:], u) not in kept]
        split[name] = files
    parts = split
    for n in taken:
        print(f"{n}: its name without `_` is there already, rename it first")

    def write():
        for name, files in parts.items():
            for path, (top, links, uses, text) in zip((f"{out}/{name}.fdg", f"{out}/{name}/internal/core.fdg"), files):
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w") as f:
                    f.write("\n\n".join(x for x in (top, "\n".join(uses), "\n".join(links), text) if x) + "\n")
    # `fledge check` says which names of core are in NAME.fdg: they get its name in front
    env = dict(os.environ, FLEDGE_STD=out)
    tmp = tempfile.mkdtemp()
    for turn in range(60):
        write()
        changed, left = 0, []
        for name, files in parts.items():
            probe = f"{tmp}/{name}_probe.fdg"
            with open(probe, "w") as f:
                f.write(f"use {name} as m\nfn main() {{\n}}\n")
            r = subprocess.run([fledge, "check", probe], env=env, capture_output=True, text=True)
            os.remove(probe)
            for e in json.loads(r.stdout or r.stderr).get("errors", []):
                left.append((name, e))
            here = {n for n in re.findall(ITEM, files[0][3])}
            public = {n for _, n in here}
            core = open(f"{out}/{name}/internal/core.fdg").read().split("\n")
            edits = {}
            for n, e in left:
                if n != name or "core" not in e.get("file", "core") or e["code"] not in ("FDG0005",):
                    continue
                m = re.match(r"(\d+):(\d+)-(\d+)", e.get("at", ""))
                if not m:
                    continue
                for row in [int(m[1])] + e.get("more_lines", []):
                    edits.setdefault(row, set()).add(re.search(r"`([\w.]+)`", e["message"])[1])
            for row, words in edits.items():
                if row > len(core):
                    continue
                for w in words & public:
                    core[row - 1], k = re.subn(rf"(?<![A-Za-z0-9_\"])(?<!(?<!\.)\.){w}(?![A-Za-z0-9_\"])", f"{name}.{w}", core[row - 1])
                    changed += k
            if edits:
                text = "\n".join(core)
                i = text.index("\n\n", 0)
                body = files[1][3].split("\n")
                files[1][3] = "\n".join(core[-len(body) - 1:-1])
                if any(f"{name}." in l.split("//")[0] for l in core) and f"use {name}" not in files[1][2]:
                    files[1][2].insert(0, f"use {name}")
        if not changed:
            break
    for name, e in left:
        print(name, json.dumps(e)[:400])
    print(f"{len(parts)} modules, {len(left)} errors left, {len(taken)} names to change first")
    if left or taken:
        raise SystemExit(1)
    for name in parts:
        for f in (f"{out}/{name}.fdg", f"{out}/{name}/internal/core.fdg"):
            subprocess.run([fledge, "fmt", f], env=env, check=True, capture_output=True)
    if do:
        apply(out, set(parts))


main()
