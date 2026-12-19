#!/usr/bin/env python3
"""Agent repair without an LLM: inject the mistakes of mutations.py into logscope, one at a time, and see what the
tools of each language do with them.

  python3 bench/flagship/repair.py [ID...]
  python3 bench/flagship/repair.py --check       only whether every mistake fits the programs (tests/bench.sh)

For each mistake and language:
- detected: a compile error (Fledge: `fledge check`; Rust: `cargo build`), else a run-time error, else a wrong
  report on the test data, else no effect. Rust code that compiles is also given to clippy.
- right line: the first error points to the line of the mistake (or to the use named by `at` in mutations.py).
- tokens: size of what the compiler prints (Fledge: the JSON of check; Rust: the rendered messages of cargo),
  o200k_base.
- fixed: after ONE run of a fix tool the program compiles and prints the right report. Tools: `fledge fix`;
  for Rust `cargo fix --broken-code`, `cargo clippy --fix --broken-code`, and every suggestion of the compiler
  errors applied as rustfix would apply it: only MachineApplicable ones, or also MaybeIncorrect ones.
Writes bench/flagship/repair.json and prints a summary.
"""
import atexit, signal
import json, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
DATA = os.path.join(HERE, "data", "medium")
ARGS = [DATA, "--since", "2026-03-14T06"]
ENV = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"], CARGO_TERM_COLOR="never")
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)
sys.path.insert(0, HERE)
from mutations import M

TMP = tempfile.mkdtemp(prefix="flagship-repair-")
atexit.register(shutil.rmtree, TMP, ignore_errors=True)
for s in {signal.SIGTERM, getattr(signal, "SIGHUP", signal.SIGTERM)}:  # Windows has no SIGHUP
    signal.signal(s, lambda n, _: sys.exit(128 + n))  # so that the folder goes also after a kill
FDIR = os.path.join(TMP, "fdg")
RDIR = os.path.join(TMP, "rs")
FSRC = os.path.join(FDIR, "logscope.fdg")
RSRC = os.path.join(RDIR, "src", "main.rs")
F_ORIG = open(os.path.join(HERE, "fdg", "logscope.fdg")).read()
R_ORIG = open(os.path.join(HERE, "rs", "src", "main.rs")).read()


def sh(cmd, cwd=None, timeout=600):
    try:
        return subprocess.run(cmd, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(cmd, 124, "", "timeout")


def tokens(text):
    p = os.path.join(TMP, "tok.txt")
    open(p, "w").write(text)
    r = sh(["node", os.path.join(ROOT, "bench", "tokens.cjs"), "--raw", p])
    return int(r.stdout.split()[1])


def mutate(src, pairs):
    """the new source and the lines (1-based) that the change touched"""
    lines = set()
    for old, new in pairs:
        if src.count(old) != 1:
            raise SystemExit(f"not exactly once: {old!r} ({src.count(old)} times)")
        i = src.index(old)
        first = src[:i].count("\n") + 1
        src = src[:i] + new + src[i + len(old):]
        lines |= set(range(first, first + max(new.count("\n"), 0) + 1))
    return src, lines


def check_texts():
    """every mistake still fits its program, checked before anything runs: fledge fmt may have changed the program"""
    bad = []
    for m in M:
        for lang, orig in (("fdg", F_ORIG), ("rs", R_ORIG)):
            try:
                src, _ = mutate(orig, m[lang] or [])
                if m[lang] and m["at_" + lang] and m["at_" + lang] not in src:
                    raise SystemExit(f"no line has {m['at_' + lang]!r}")
            except SystemExit as e:
                bad.append(f"{m['id']}, {lang}: {e}")
    if bad:
        raise SystemExit("mutations.py does not fit the programs:\n" + "\n".join(bad))


def right_line(src, line, lines, at):
    """line (or any of a list of lines) is one the change touched, or holds the text `at`"""
    if isinstance(line, list):
        return any(right_line(src, l, lines, at) for l in line)
    if line is None:
        return False
    text = src.split("\n")[line - 1] if 0 < line <= src.count("\n") + 1 else ""
    return line in lines or bool(at) and at in text


def f_run_line(out):
    """line of a run-time error of Fledge"""
    m = re.search(r'"runtime_error":\{.*?"at":"(\d+)', out)
    return int(m.group(1)) if m else None


def r_run_line(err):
    """line of the first panic of Rust"""
    m = re.search(r"panicked at src/main.rs:(\d+)", err)
    return int(m.group(1)) if m else None


# ---------- Fledge
def f_check(src):
    open(FSRC, "w").write(src)
    r = sh([FLEDGE, "check", "logscope.fdg"], cwd=FDIR)  # relative, as an agent runs it
    try:
        j = json.loads(r.stdout)
    except ValueError:
        j = {"ok": False, "errors": [{"at": None}]}
    return j, r.stdout


def f_run():
    r = sh([FLEDGE, "run", "logscope.fdg", *ARGS], cwd=FDIR, timeout=300)
    return r.returncode, r.stdout, r.stderr


def f_fix(src):
    open(FSRC, "w").write(src)
    sh([FLEDGE, "fix", "logscope.fdg"], cwd=FDIR)
    return open(FSRC).read()


# ---------- Rust
def r_build(src, tool="build"):
    open(RSRC, "w").write(src)
    r = sh(["cargo", tool, "--offline", "--message-format=json"], cwd=RDIR)
    msgs = []
    for l in r.stdout.splitlines():
        try:
            j = json.loads(l)
        except ValueError:
            continue
        if j.get("reason") == "compiler-message":
            msgs.append(j["message"])
    return r.returncode == 0, msgs


def r_errors(msgs):
    return [m for m in msgs if m["level"] == "error" and m["spans"]]


def r_line(m):
    for s in m["spans"]:
        if s["is_primary"]:
            return s["line_start"]
    return m["spans"][0]["line_start"] if m["spans"] else None


def r_lines(m):
    """all lines the message marks, primary or labelled (rustc shows them all)"""
    return [s["line_start"] for s in m["spans"]]


def r_run():
    exe = os.path.join(RDIR, "target", "debug", "logscope")
    r = sh([exe, *ARGS], timeout=600)
    return r.returncode, r.stdout, r.stderr


def rustfix(src, msgs, allowed):
    """apply the first suggestion of every error, as rustfix does, if its applicability is allowed"""
    b = src.encode()
    edits = []
    diags = r_errors(msgs) or [m for m in msgs if m["level"] == "warning" and m["spans"]]
    for m in diags:
        for c in [m, *m["children"]]:
            spans = [s for s in c["spans"] if s.get("suggested_replacement") is not None
                     and s.get("suggestion_applicability") in allowed]
            if spans:
                edits += [(s["byte_start"], s["byte_end"], s["suggested_replacement"]) for s in spans]
                break
    edits = sorted(set(edits), key=lambda e: (e[0], e[1]), reverse=True)  # the same edit once, as rustfix
    last = None
    for s, e, t in edits:
        if last is not None and e > last:
            continue  # overlaps an edit already made
        b = b[:s] + t.encode() + b[e:]
        last = s
    return b.decode(), len(edits)


def r_tool_fix(src, tool):
    open(RSRC, "w").write(src)
    cmd = ["cargo", "fix"] if tool == "fix" else ["cargo", "clippy", "--fix"]
    sh([*cmd, "--offline", "--allow-no-vcs", "--allow-dirty", "--broken-code"], cwd=RDIR)
    return open(RSRC).read()


def outcome_f(src, ref):
    j, _ = f_check(src)
    if not j.get("ok"):
        return "compile error"
    code, out, err = f_run()
    return "fixed" if code == 0 and out == ref else ("run-time error" if code else "wrong report")


def outcome_r(src, ref):
    ok, _ = r_build(src)
    if not ok:
        return "compile error"
    code, out, err = r_run()
    return "fixed" if code == 0 and out == ref else ("run-time error" if code else "wrong report")


def main():
    check_texts()
    if sys.argv[1:] == ["--check"]:
        return
    if not os.path.exists(os.path.join(DATA, "access.jsonl")):
        subprocess.run([sys.executable, os.path.join(HERE, "gen.py"), DATA, "--access", "200000", "--app", "100000",
                        "--users", "5000"], check=True)
    os.makedirs(FDIR)
    shutil.copytree(os.path.join(HERE, "rs"), RDIR, ignore=shutil.ignore_patterns("target"))
    open(FSRC, "w").write(F_ORIG)
    code, f_ref, err = f_run()
    assert code == 0, err
    ok, msgs = r_build(R_ORIG)
    assert ok, msgs
    code, r_ref, err = r_run()
    assert code == 0 and r_ref == f_ref, "the two versions differ on the test data"
    only = [a for a in sys.argv[1:]]
    results = []
    for m in M:
        if only and m["id"] not in only:
            continue
        res = {"id": m["id"], "kind": m["kind"], "what": m["what"]}
        if m["fdg"]:
            src, lines = mutate(F_ORIG, m["fdg"])
            j, out = f_check(src)
            errs = j.get("errors", [])
            f = {"compile_error": not j.get("ok"), "errors": len(errs), "warnings": len(j.get("warnings", [])),
                 "tokens": tokens(out), "fixes_offered": sum(1 for e in errs + j.get("warnings", []) if e.get("fix"))}
            first = (errs or j.get("warnings") or [{}])[0]
            # "at" is "LINE:COL-END" (spec/tools.md)
            at_line = int(first["at"].split(":")[0].split("-")[0]) if first.get("at") else None
            f["right_line"] = right_line(src, at_line, lines, m["at_fdg"])
            f["first_error"] = (errs[0].get("code", "") + " " + errs[0].get("message", "")) if errs else ""
            if f["compile_error"]:
                f["detected"] = "compile error"
            else:
                code, o, e = f_run()
                f["run"] = "no effect" if code == 0 and o == f_ref else ("run-time error" if code else "wrong report")
                f["detected"] = "warning" if f["warnings"] else f["run"]
                f["run_error"] = e[:300]
                if code and not f["warnings"]:
                    f["right_line"] = right_line(src, f_run_line(o + e), lines, m["at_fdg"])
            if f["detected"] != "no effect" or f["warnings"]:
                f["fledge fix"] = outcome_f(f_fix(src), f_ref)
            res["fdg"] = f
            print(m["id"], "fdg", f["detected"], f["right_line"], f.get("fledge fix"), flush=True)
        if m["rs"]:
            src, lines = mutate(R_ORIG, m["rs"])
            ok, msgs = r_build(src)
            errs = r_errors(msgs)
            rendered = "".join(x.get("rendered") or "" for x in msgs)
            r = {"compile_error": not ok, "errors": len(errs), "warnings": sum(1 for x in msgs if x["level"] == "warning"),
                 "tokens": tokens(rendered) if rendered else 0,
                 "fixes_offered": sum(1 for x in errs if any(s.get("suggested_replacement") is not None
                                                            for c in [x, *x["children"]] for s in c["spans"]))}
            first = (errs or [x for x in msgs if x["level"] == "warning" and x["spans"]] or [None])[0]
            r["right_line"] = right_line(src, r_lines(first) if first else None, lines, m["at_rs"])
            r["first_error"] = ((errs[0].get("code") or {}).get("code", "") + " " + errs[0]["message"]) if errs else ""
            if not ok:
                r["detected"] = "compile error"
            else:
                code, o, e = r_run()
                r["run"] = "no effect" if code == 0 and o == r_ref else ("run-time error" if code else "wrong report")
                r["detected"] = "warning" if r["warnings"] else r["run"]
                r["run_error"] = e[:300]
                if code and not r["warnings"]:
                    r["right_line"] = right_line(src, r_run_line(e), lines, m["at_rs"])
                cok, cmsgs = r_build(src, "clippy")
                r["clippy"] = [x["message"] for x in cmsgs if x["level"] in ("warning", "error") and x["spans"]
                               and right_line(src, r_line(x), lines, m["at_rs"])]
            if r["detected"] != "no effect" or r["warnings"]:
                r["cargo fix"] = outcome_r(r_tool_fix(src, "fix"), r_ref)
                r["clippy --fix"] = outcome_r(r_tool_fix(src, "clippy"), r_ref)
                ok2, msgs2 = r_build(src)
                s1, n1 = rustfix(src, msgs2, {"MachineApplicable"})
                r["machine-applicable"] = outcome_r(s1, r_ref) if n1 else "no suggestion"
                s2, n2 = rustfix(src, msgs2, {"MachineApplicable", "MaybeIncorrect"})
                r["any suggestion"] = outcome_r(s2, r_ref) if n2 else "no suggestion"
            res["rs"] = r
            print(m["id"], "rs", r["detected"], r["right_line"], r.get("cargo fix"), r.get("clippy --fix"),
                  r.get("machine-applicable"), r.get("any suggestion"), flush=True)
        results.append(res)
        if only:
            print(json.dumps(res, indent=1))
    if not only:
        json.dump(results, open(os.path.join(HERE, "repair.json"), "w"), indent=1)


main()
