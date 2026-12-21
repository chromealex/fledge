#!/usr/bin/env python3
"""Checks the entries of `fledge explain`: the `## FDGxxxx` sections of spec/codes.md.

Usage: explain_check.py [--fmt] FLEDGE [CODE...]
--fmt: first rewrite the examples in spec/codes.md as `fledge fmt` writes them.
Prints `FAIL ...` lines and exits 1 if any check fails:
- every code that src/, std/ or include/ can give has an entry, and no entry is of a code that nothing gives;
- an entry is `## FDGxxxx title`, text, a ```wrong block, a ```right block and `fledge fix: yes` or `no`;
- the wrong example gives exactly its code (compile codes and warnings from `fledge check`, FDG0000 and FDG0009
  from `fledge run`, runtime codes from `fledge run`, or `fledge test` when it has tests);
- both examples are as `fledge fmt` writes them;
- the right example gives no code at all: `fledge check` is clean and `fledge run` (or `test`) succeeds;
- `fledge fix: yes`: `fledge fix` turns the wrong example into the right one (after `fledge fmt`);
  `no`: the code is still there after `fledge fix`;
- FDG21xx come from `fledge lint` and are repaired by `fledge lint --fix`, so these are used in place of check and fix;
- an entry is at most 120 tokens (o200k_base, via gpt-tokenizer in Node, if installed: npm install --no-save
  gpt-tokenizer, or NODE_PATH) and always at most 560 bytes.
An example that starts with `[` is a fledge.toml: `fledge fetch` (FDG0026: `fledge update` after the tag v1.0.0 of
../geom moved) shows its code, next to a git repository ../geom with the versions 1.0.0 and 1.1.0 (FDG0026: only those it names).
FDG0028: the example is the fledge.toml of geom, whose code reads a file; `fledge check` of a program that uses it.
In an example, a line `// file: NAME.fdg` starts another file of the program; the first file is main.fdg.
A line `// host.c` ends the Fledge code of a library (`@export fn`): the lines after it are the body of `main` of a
C host, which includes <stdio.h> and main.h; the example is built with `fledge build --lib static` (a debug
library, which writes runtime errors to stderr) and the host is compiled with cc and run.
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAX_TOKENS, MAX_BYTES = 120, 560
# wrong examples that are only compiled: running them would harm the machine, or only an embedded program with
# limits gives the code (spec/embedding.md)
EMBEDDED = "given only by an embedded program"
NOT_RUN = {
    "FDG1021": "would start threads until the system has no more",
    "FDG1023": EMBEDDED, "FDG1024": EMBEDDED, "FDG1025": EMBEDDED, "FDG1026": EMBEDDED,
    "FDG1032": "needs Windows and the bindings `fledge bind` writes (tests/com.sh)",
}
# codes that only a build or a shader for another target gives: the command that shows them
BUILD = {"FDG0017": ["build", "--target", "wasm32-wasi"], "FDG0023": ["shader", "--target", "wgsl"], "FDG0031": ["test"]}

bad = False


def fail(msg):
    global bad
    bad = True
    print("FAIL " + msg)


def used_codes():
    """The codes the compiler, runtime and standard modules can give."""
    out = set()
    for d in ("src", "std", "include"):
        for path in glob.glob(os.path.join(ROOT, d, "**", "*"), recursive=True):
            if os.path.isfile(path) and not path.endswith(".md"):
                out |= set(re.findall(r"FDG\d{4}", open(path, encoding="utf-8", errors="replace").read()))
    # runtime errors made from a number: tn_panic(N, ...), tn_fail(N, ...) and `case N:` in tn_panic; FDG1(N % 100)
    cs = [os.path.join(ROOT, "src", "runtime.c")] + glob.glob(os.path.join(ROOT, "std", "*.c"))
    for path in cs:
        text = open(path, encoding="utf-8", errors="replace").read()
        for n in re.findall(r"\btn_(?:fail|panic)\((\d+)", text):
            out.add("FDG1%03d" % (int(n) % 100))
        m = re.search(r"void tn_panic\(.*?\n}\n", text, re.S)
        if m:
            for n in re.findall(r"case (\d+):", m.group(0)):
                out.add("FDG1%03d" % (int(n) % 100))
    return out


def parse(code, text):
    """(title, wrong, right, fix) of an entry, or None after reporting what is wrong."""
    lines = text.split("\n")
    if not re.match(r"## %s \S" % code, lines[0]):
        fail(f"{code}: the first line should be `## {code} title`: {lines[0]!r}")
        return None
    blocks = dict(re.findall(r"^```(wrong|right)\n(.*?)^```$", text, re.M | re.S))
    if set(blocks) != {"wrong", "right"} or len(re.findall(r"^```\w", text, re.M)) != 2:
        fail(f"{code}: needs exactly one ```wrong and one ```right block")
        return None
    fix = re.findall(r"^fledge fix: (yes|no)$", text, re.M)
    if len(fix) != 1 or not text.rstrip("\n").endswith(f"fledge fix: {fix[0]}"):
        fail(f"{code}: the last line should be `fledge fix: yes` or `fledge fix: no`")
        return None
    return lines[0], blocks["wrong"], blocks["right"], fix[0] == "yes"


def split_host(example):
    """(Fledge code, lines of the C host or None)."""
    lines = example.split("\n")
    if "// host.c" not in lines:
        return example, None
    k = lines.index("// host.c")
    return "\n".join(lines[:k]), "\n".join(lines[k + 1:]).rstrip("\n")


def write(dirname, example):
    """Writes the files of an example; returns the path of the main file."""
    shutil.rmtree(dirname, ignore_errors=True)
    os.makedirs(dirname)
    example, host = split_host(example)
    if host is not None:
        body = "".join("\t" + l + "\n" for l in host.split("\n"))
        with open(os.path.join(dirname, "host.c"), "w", encoding="utf-8") as f:
            f.write(f'#include <stdio.h>\n#include "main.h"\nint main(void) {{\n{body}\treturn 0;\n}}\n')
    name, files = "main.fdg", {}
    for line in example.split("\n"):
        m = re.match(r"// file: (\S+\.fdg)$", line)
        if m:
            name = m.group(1)
            files.setdefault(name, "")
            continue
        files[name] = files.get(name, "") + line + "\n"
    for n, src in files.items():
        with open(os.path.join(dirname, n), "w", encoding="utf-8", newline="\n") as f:
            f.write(src.rstrip("\n") + "\n")
    return os.path.join(dirname, "main.fdg")


def fledge(*args, cwd):
    env = dict(os.environ)
    env.pop("ANTHROPIC_BASE_URL", None)
    env.pop("OPENAI_BASE_URL", None)
    # examples run as on a machine of a programmer: in CI (GitHub sets CI=true) snap() would write no snapshot
    env.pop("CI", None)
    env.pop("FLEDGE_SNAP", None)
    try:
        r = subprocess.run([FLEDGE, *args], cwd=cwd, env=env, capture_output=True, text=True, timeout=120,
                           stdin=subprocess.DEVNULL)
        return r.returncode, r.stdout + r.stderr
    except subprocess.TimeoutExpired:
        return -1, "timed out"


def git(repo, *args):
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", *args], cwd=repo,
                   check=True, capture_output=True, stdin=subprocess.DEVNULL)


def package_example(code, toml, d):
    """(exit code, output) of the package command for an example that is a fledge.toml."""
    shutil.rmtree(d, ignore_errors=True)
    repo, app = os.path.join(d, "geom"), os.path.join(d, "app")
    os.makedirs(repo)
    os.makedirs(app)
    git(repo, "init", "-q")

    own = toml if code == "FDG0028" else None

    def version(v, text):
        for name, t in (("fledge.toml", own or f'[package]\nname = "geom"\nversion = "{v}"\n'), ("geom.fdg", text)):
            with open(os.path.join(repo, name), "w", encoding="utf-8", newline="\n") as f:
                f.write(t)
        git(repo, "add", "-A")
        git(repo, "commit", "-qm", v)
        git(repo, "tag", "-f", "v" + v)

    def project(text):
        with open(os.path.join(app, "fledge.toml"), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)

    one = 'fn one() -> str {\n\treturn read_file("x")\n}\n'
    version("1.0.0", one if own else "fn one() -> int {\n\treturn 1\n}\n")
    os.environ["FLEDGE_HOME"] = os.path.join(d, "home")
    try:
        if own:
            project('[dependencies]\ngeom = { git = "../geom", version = "1.0.0" }\n')
            rc, out = fledge("fetch", cwd=app)
            with open(os.path.join(app, "main.fdg"), "w", encoding="utf-8", newline="\n") as f:
                f.write("use geom\n\nfn main() {\n\tprint(1)\n}\n")
            return fledge("check", "main.fdg", cwd=app) if rc == 0 else (rc, "fetch: " + out)
        if code == "FDG0026":
            project('[dependencies]\ngeom = { git = "../geom", version = "1.0.0" }\n')
            rc, out = fledge("fetch", cwd=app)
            if rc != 0:
                return rc, "first fetch: " + out
            version("1.0.0", "fn one() -> int {\n\treturn 2\n}\n")
        if code != "FDG0026" or "1.1.0" in toml:
            version("1.1.0", "fn one() -> int {\n\treturn 3\n}\n")
        project(toml)
        return fledge("update" if code == "FDG0026" else "fetch", cwd=app)
    finally:
        del os.environ["FLEDGE_HOME"]


def codes_of(out):
    return set(re.findall(r'"code":"(FDG\d{4})"', out))


def host_run(cwd):
    """Builds main.fdg as a debug library, and host.c with it, and runs that: (exit code, output)."""
    rc, out = fledge("build", "--lib", "static", "main.fdg", "-o", "libmain.a", cwd=cwd)
    if rc != 0:
        return rc, out
    link = json.loads(out.strip().splitlines()[-1])["link"]
    cc = shutil.which("cc") or shutil.which("gcc") or "clang"
    r = subprocess.run([cc, "-I.", "host.c", "libmain.a", *link, "-pthread", "-o", "host"], cwd=cwd, capture_output=True, text=True)
    if r.returncode != 0:
        return r.returncode, r.stdout + r.stderr
    try:
        r = subprocess.run([os.path.join(cwd, "host")], cwd=cwd, capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return -1, "timed out"
    return r.returncode, r.stdout + r.stderr


def gives(code, main, cwd):
    """The codes of the example in main, run the way that shows `code`."""
    if os.path.exists(os.path.join(cwd, "host.c")):
        rc, out = host_run(cwd)
        return codes_of(out), out
    src = open(main, encoding="utf-8").read()
    has_test = re.search(r"^test ", src, re.M)
    if code in BUILD:
        rc, out = fledge(*BUILD[code], main, cwd=cwd)
        return codes_of(out), out
    if code.startswith("FDG21"):
        rc, out = fledge("lint", main, cwd=cwd)
        return codes_of(out), out
    if code.startswith(("FDG0", "FDG2")) and code not in ("FDG0000", "FDG0009"):
        rc, out = fledge("check", main, cwd=cwd)
        return codes_of(out), out
    rc, out = fledge("test" if has_test else "run", main, cwd=cwd)
    return codes_of(out), out


def formatted(example, d):
    """The example as `fledge fmt` writes it."""
    example, host = split_host(example)
    if host is not None:
        return formatted(example, d) + "\n// host.c\n" + host
    if example.startswith("["):
        return example.rstrip("\n")
    write(d, example)
    # glob gives d\main.fdg on Windows
    is_main = lambda f: os.path.basename(f) == "main.fdg"
    files = sorted(glob.glob(os.path.join(d, "*.fdg")), key=lambda f: (not is_main(f), f))
    fledge("fmt", *files, cwd=d)
    parts = []
    for f in files:
        src = open(f, encoding="utf-8").read().rstrip("\n")
        parts.append(src if is_main(f) else f"// file: {os.path.basename(f)}\n{src}")
    return "\n".join(parts)


def fmt_page(path, tmp):
    text = open(path, encoding="utf-8").read()
    new = re.sub(r"^```(wrong|right)\n(.*?)^```$", lambda m: f"```{m.group(1)}\n{formatted(m.group(2), os.path.join(tmp, 'fmt'))}\n```",
                 text, flags=re.M | re.S)
    if new != text:
        open(path, "w", encoding="utf-8", newline="\n").write(new)
        print(f"formatted {path}")


# proofs of @verify (spec/verify.md) need z3: FDG2112 is shown as on a machine without it, the others need it
PROOF = ("FDG0033", "FDG0034")
NO_Z3 = "FDG2112"


def check_entry(code, text, tmp):
    if code in PROOF and not shutil.which(os.environ.get("FLEDGE_Z3", "z3")):
        return
    if code == NO_Z3:
        old = os.environ.get("FLEDGE_Z3")
        os.environ["FLEDGE_Z3"] = os.path.join(tmp, "no-z3")
        try:
            return check_entry_(code, text, tmp)
        finally:
            if old is None:
                del os.environ["FLEDGE_Z3"]
            else:
                os.environ["FLEDGE_Z3"] = old
    return check_entry_(code, text, tmp)


def check_entry_(code, text, tmp):
    if len(text.encode()) > MAX_BYTES:
        fail(f"{code}: {len(text.encode())} bytes, at most {MAX_BYTES}")
    p = parse(code, text)
    if not p:
        return
    _, wrong, right, fixable = p
    d = os.path.join(tmp, code)
    for kind, ex in (("wrong", wrong), ("right", right)):
        if ex.rstrip("\n") != formatted(ex, d + "m"):
            fail(f"{code}: the {kind} example is not as `fledge fmt` writes it (tools/explain_check.py --fmt FLEDGE {code})")
    if wrong.startswith("["):
        rc, out = package_example(code, wrong, d + "w")
        if rc == 0 or codes_of(out) != {code}:
            fail(f"{code}: wrong example gives {sorted(codes_of(out)) or 'no code'}, not exactly {code}: {out[:300]}")
        rc, out = package_example(code, right, d + "r")
        if rc != 0 or codes_of(out):
            fail(f"{code}: right example: {out[:300]}")
        if fixable:
            fail(f"{code}: `fledge fix` does not change a fledge.toml")
        return
    # the wrong example gives exactly its code
    main = write(d + "w", wrong)
    if code in NOT_RUN:
        rc, out = fledge("check", main, cwd=d + "w")
        if rc != 0 or codes_of(out):
            fail(f"{code}: wrong example (not run: {NOT_RUN[code]}) should compile: {out[:300]}")
    else:
        got, out = gives(code, main, d + "w")
        if got != {code}:
            fail(f"{code}: wrong example gives {sorted(got) or 'no code'}, not exactly {code}: {out[:300]}")
    # the right example is clean and runs
    main = write(d + "r", right)
    rc, out = fledge("check", main, cwd=d + "r")
    if code.startswith("FDG21") and rc == 0:
        rc, out = fledge("lint", main, cwd=d + "r")
    if rc != 0 or codes_of(out):
        fail(f"{code}: right example: fledge check: {out[:300]}")
    else:
        has_test = re.search(r"^test ", right, re.M)
        has_main = re.search(r"^fn main\(", right, re.M)
        if split_host(right)[1] is not None:
            rc, out = host_run(d + "r")
            if rc != 0 or codes_of(out):
                fail(f"{code}: right example: the host: {out[:300]}")
        for cmd in (["test"] if has_test else []) + (["run"] if has_main else []):
            rc, out = fledge(cmd, main, cwd=d + "r")
            if rc != 0 or codes_of(out):
                fail(f"{code}: right example: fledge {cmd}: {out[:300]}")
    # fledge fix: yes means it turns wrong into right; no means the code stays
    main = write(d + "f", wrong)
    fledge(*(["lint", "--fix"] if code.startswith("FDG21") else ["fix"]), main, cwd=d + "f")
    fledge("fmt", *glob.glob(os.path.join(d + "f", "*.fdg")), cwd=d + "f")
    fixed = open(main, encoding="utf-8").read()
    want = open(write(d + "r", right), encoding="utf-8").read()
    if fixable and fixed != want:
        fail(f"{code}: `fledge fix: yes`, but fix gives\n{fixed}instead of\n{want}")
    if not fixable:
        if code in NOT_RUN:
            return
        got, out = gives(code, main, d + "f")
        if code not in got:
            fail(f"{code}: `fledge fix: no`, but fix repairs the wrong example; change it to `yes`")


def tokens(texts):
    """{code: o200k tokens}, or None when gpt-tokenizer is not installed."""
    js = ("const e=require('gpt-tokenizer/encoding/o200k_base');const t=JSON.parse(require('fs').readFileSync(0,'utf8'));"
          "const o={};for(const k in t)o[k]=e.encode(t[k]).length;console.log(JSON.stringify(o))")
    env = dict(os.environ)
    paths = [env.get("NODE_PATH", ""), os.path.join(ROOT, "node_modules")]
    env["NODE_PATH"] = os.pathsep.join(p for p in paths if p)
    try:
        r = subprocess.run(["node", "-e", js], input=json.dumps(texts), capture_output=True, text=True, env=env)
    except FileNotFoundError:
        return None
    return json.loads(r.stdout) if r.returncode == 0 else None


def main():
    global FLEDGE
    args = sys.argv[1:]
    do_fmt = "--fmt" in args
    args = [a for a in args if a != "--fmt"]
    FLEDGE = os.path.realpath(args[0])
    only = set(args[1:])
    os.chdir(ROOT)
    page = "spec/codes.md"
    used = used_codes()
    tmp = tempfile.mkdtemp()
    try:
        if do_fmt:
            fmt_page(page, tmp)
        sections = re.split(r"\n(?=## FDG)", open(page, encoding="utf-8").read())[1:]
        entries = {t[3:10]: t.rstrip("\n") + "\n" for t in sections}
        if len(entries) != len(sections):
            fail(f"{page}: a code has two entries")
        for c in sorted(used - set(entries)):
            fail(f"{c} can be given but has no entry in {page}")
        for c in sorted(set(entries) - used):
            fail(f"{page}: nothing gives {c}")
        for c in sorted(entries):
            if not only or c in only:
                check_entry(c, entries[c], tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    n = tokens(entries)
    if n is None:
        print("SKIP token count: no node with gpt-tokenizer (npm install --no-save gpt-tokenizer)")
    else:
        for c in sorted(n):
            if n[c] > MAX_TOKENS:
                fail(f"{c}: {n[c]} tokens, at most {MAX_TOKENS}")
        v = sorted(n.values())
        print(f"entries: {len(v)}, tokens: median {v[len(v) // 2]}, max {v[-1]}, total {sum(v)}")
    print(f"codes: {len(used & set(entries))} of {len(used)} have an entry")
    sys.exit(1 if bad else 0)


main()
