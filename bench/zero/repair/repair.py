#!/usr/bin/env python3
"""Agent repair without an LLM, Fledge against Zero: inject the mistakes of mutations.py into logstat one at a time.

  python3 bench/zero/repair/repair.py [ID...]       (ZERO=path/to/zero, default ~/Projects/zero-lang/v0.3.4/zero)
  python3 bench/zero/repair/repair.py --check       only whether every mistake fits the programs (tests/bench.sh)

For each mistake and language:
- detected: compile error (Fledge `fledge check`; Zero `zero check`, then `zero build`, which rejects code the
  backend cannot compile), else run-time error, else wrong output, else no effect.
- right line: the first error names a line the change touched (or the line holding `at`).
- tokens (o200k_base): Fledge's JSON from check; Zero's readable text from `zero check` (what its docs tell agents
  to read) and its `zero check --json`.
- fixed: after ONE run of the fix tool the program builds and prints the right output. Fledge: `fledge fix`.
  Zero has no fixer that writes; `zero fix --plan --json` is recorded, and counted as fixed only if it carries
  a concrete edit (it never did here).
Writes bench/zero/repair/repair.json.
"""
import json, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
ZERO = os.environ.get("ZERO", os.path.expanduser("~/Projects/zero-lang/v0.3.4/zero"))
ENV = dict(os.environ)
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)
sys.path.insert(0, HERE)
from mutations import M

TMP = tempfile.mkdtemp(prefix="zero-repair-")
F_ORIG = open(os.path.join(HERE, "logstat.fdg")).read()
Z_ORIG = open(os.path.join(HERE, "logstat.0")).read()
FDIR, ZDIR = os.path.join(TMP, "fdg"), os.path.join(TMP, "zero")
os.makedirs(FDIR)
os.makedirs(os.path.join(ZDIR, "src"))
open(os.path.join(ZDIR, "zero.toml"), "w").write(
    '[package]\nname = "logstat"\nversion = "0.1.0"\nlicense = "MIT"\n\n[targets.cli]\nkind = "exe"\n'
    'main = "src/main.0"\ndefaultTarget = "host"\ndevTarget = "host"\nreleaseProfile = "release-fast"\n\n[deps]\n')
ZSRC = os.path.join(ZDIR, "src", "main.0")
FSRC = os.path.join(FDIR, "logstat.fdg")


def sh(cmd, cwd=None, timeout=120):
    try:
        return subprocess.run(cmd, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(cmd, 124, "", "timeout")


def tokens(text):
    p = os.path.join(TMP, "tok.txt")
    open(p, "w").write(text)
    return int(sh(["node", os.path.join(ROOT, "bench", "tokens.cjs"), "--raw", p]).stdout.split()[1])


def mutate(src, pairs):
    lines = set()
    for old, new in pairs:
        if src.count(old) != 1:
            raise SystemExit(f"not exactly once: {old!r} ({src.count(old)} times)")
        i = src.index(old)
        first = src[:i].count("\n") + 1
        src = src[:i] + new + src[i + len(old):]
        lines |= set(range(first, first + new.count("\n") + 1))
    return src, lines


def check_texts():
    """every mistake still fits its program, checked before anything runs: fledge fmt may have changed the program"""
    bad = []
    for m in M:
        for lang, orig in (("fdg", F_ORIG), ("zero", Z_ORIG)):
            try:
                src, _ = mutate(orig, m[lang] or [])
                if m[lang] and m["at_" + lang] and m["at_" + lang] not in src:
                    raise SystemExit(f"no line has {m['at_' + lang]!r}")
            except SystemExit as e:
                bad.append(f"{m['id']}, {lang}: {e}")
    if bad:
        raise SystemExit("mutations.py does not fit the programs:\n" + "\n".join(bad))


def right_line(src, line, lines, at):
    if line is None:
        return False
    text = src.split("\n")[line - 1] if 0 < line <= src.count("\n") + 1 else ""
    return line in lines or bool(at) and at in text


# ---------- Fledge
def f_state(src):
    """(kind, first error line, json text, output) of a Fledge program"""
    open(FSRC, "w").write(src)
    r = sh([FLEDGE, "check", "logstat.fdg"], cwd=FDIR)
    try:
        j = json.loads(r.stdout)
    except ValueError:
        j = {"ok": False, "errors": [{}]}
    if not j.get("ok"):
        e = (j.get("errors") or [{}])[0]
        at = e.get("at", "")
        return "compile error", e.get("line") or (int(at.split(":")[0]) if at else None), r.stdout, None
    r = sh([FLEDGE, "run", "logstat.fdg"], cwd=FDIR)
    if r.returncode:
        m = re.search(r'"(?:at|line)":"?(\d+)', r.stdout + r.stderr)
        return "run-time error", int(m.group(1)) if m else None, r.stdout + r.stderr, None
    return ("no effect" if r.stdout == F_OUT else "wrong output"), None, j and r.stdout, r.stdout


def f_fixed(src):
    open(FSRC, "w").write(src)
    sh([FLEDGE, "fix", "logstat.fdg"], cwd=FDIR)
    kind, _, _, out = f_state(open(FSRC).read())
    return kind == "no effect"


# ---------- Zero
def z_reset():
    open(ZSRC, "w").write(Z_ORIG)
    for p in (".zero", "zero.graph"):
        shutil.rmtree(os.path.join(ZDIR, p), ignore_errors=True)
        if os.path.exists(os.path.join(ZDIR, p)):
            os.remove(os.path.join(ZDIR, p))
    r = sh([ZERO, "import", "."], cwd=ZDIR)
    assert r.returncode == 0, r.stdout + r.stderr


def z_line(text):
    m = re.search(r"\.0:(\d+):\d+ [A-Z]+\d+", text) or re.search(r":(\d+):\d+ [A-Z]+\d+", text)
    return int(m.group(1)) if m else None


def z_state(src):
    """(kind, first error line, readable text, json text, output) of a Zero program; the package graph is the
    correct program, and the agent's edit is the .0 file, which check and build bring into the graph"""
    z_reset()
    open(ZSRC, "w").write(src)
    r = sh([ZERO, "check"], cwd=ZDIR)
    if r.returncode:
        j = sh([ZERO, "check", "--json"], cwd=ZDIR)
        return "compile error", z_line(r.stdout + r.stderr), r.stdout + r.stderr, j.stdout, None
    exe = os.path.join(TMP, "logstat-z")
    if os.path.exists(exe):
        os.remove(exe)
    r = sh([ZERO, "build", "--profile", "release-fast", "--out", exe], cwd=ZDIR)
    if r.returncode or not os.path.exists(exe):
        j = sh([ZERO, "build", "--json", "--profile", "release-fast", "--out", exe], cwd=ZDIR)
        return "compile error (build)", z_line(r.stdout + r.stderr), r.stdout + r.stderr, j.stdout, None
    r = sh([exe])
    if r.returncode:
        return "run-time error", None, r.stdout + r.stderr, "", None
    return ("no effect" if r.stdout == Z_OUT else "wrong output"), None, "", "", r.stdout


def z_plan():
    r = sh([ZERO, "fix", "--plan", "--json"], cwd=ZDIR)
    try:
        j = json.loads(r.stdout)
    except ValueError:
        return {"raw": r.stdout[:500]}
    reps = [d.get("repair", {}) for d in j.get("diagnostics", [])]
    edits = [k for k in j if k not in ("schemaVersion", "ok", "diagnostics", "mode", "writes", "repositoryGraph")]
    return {"repairs": [x.get("id") for x in reps], "safety": [d.get("fixSafety") for d in j.get("diagnostics", [])],
            "other_fields": edits, "tokens": tokens(r.stdout)}


check_texts()
if sys.argv[1:] == ["--check"]:
    sys.exit()
open(FSRC, "w").write(F_ORIG)
F_OUT = sh([FLEDGE, "run", "logstat.fdg"], cwd=FDIR).stdout
z_reset()
_k, _l, _t, _j, Z_OUT = None, None, None, None, None
exe = os.path.join(TMP, "logstat-z")
sh([ZERO, "build", "--profile", "release-fast", "--out", exe], cwd=ZDIR)
Z_OUT = sh([exe]).stdout
assert F_OUT == Z_OUT and F_OUT, (F_OUT, Z_OUT)

ids = sys.argv[1:]
results = []
for m in M:
    if ids and m["id"] not in ids:
        continue
    row = {k: m[k] for k in ("id", "kind", "what")}
    if m["fdg"]:
        src, lines = mutate(F_ORIG, m["fdg"])
        kind, line, text, _ = f_state(src)
        row["fdg"] = {"result": kind, "line_ok": right_line(src, line, lines, m["at_fdg"]) if "error" in kind else None,
                      "tokens": tokens(text) if "error" in kind else None,
                      "fixed": f_fixed(src) if kind != "no effect" else None}
    if m["zero"]:
        src, lines = mutate(Z_ORIG, m["zero"])
        kind, line, text, jtext, _ = z_state(src)
        row["zero"] = {"result": kind, "line_ok": right_line(src, line, lines, m["at_zero"]) if "error" in kind else None,
                       "tokens": tokens(text) if text else None, "json_tokens": tokens(jtext) if jtext else None,
                       "fix_plan": z_plan() if "compile" in kind else None, "fixed": False if kind != "no effect" else None,
                       "message": text.strip().split("\n")[0][:160] if text else ""}
    results.append(row)
    print(json.dumps(row), flush=True)
if not ids:
    json.dump(results, open(os.path.join(HERE, "repair.json"), "w"), indent=1)
shutil.rmtree(TMP, ignore_errors=True)
