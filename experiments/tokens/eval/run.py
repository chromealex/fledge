#!/usr/bin/env python3
"""Agent accuracy runs of the compact syntax (zero fields, field-init shorthand, grouped types, x++),
adapted from experiments/indent/eval/run.py of the exp-indent branch. The answers are checked with the
compiler of branch claude/tokens-syntax (FLEDGE=path), which takes both the old and the compact syntax.

  run.py prepare TASK VARIANT RUN   # makes runs/TASK/VARIANT-RUN/{in,out}; prints the in dir
  run.py check TASK VARIANT RUN     # checks out/; writes result.json; prints the feedback for the agent
  run.py summary                    # results.json + table on stdout
"""
import difflib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
CORPUS = os.path.join(HERE, "corpus")
FLEDGE = os.environ.get("FLEDGE", os.path.join(ROOT, "target", "release", "fledge"))
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, HERE)
import compact  # noqa: E402
from tasks import TASKS  # noqa: E402


def expand(src):
    """Grouped names back to one type each (`a, b: T` -> `a: T, b: T`), so the greps of tasks.py match."""
    def params(m):
        head, inner = m.group(1), m.group(2)
        parts, depth, cur = [], 0, ""
        for ch in inner:
            if ch in "([{":
                depth += 1
            elif ch in ")]}":
                depth -= 1
            if ch == "," and depth == 0:
                parts.append(cur.strip())
                cur = ""
            else:
                cur += ch
        if cur.strip():
            parts.append(cur.strip())
        out, pend = [], []
        for p in parts:
            if ":" in p:
                n, t = p.split(":", 1)
                out += [f"{x}:{t}" for x in pend] + [p]
                pend = []
            else:
                pend.append(p)
        out += pend
        return head + "(" + ", ".join(out) + ")"
    src = re.sub(r"(?m)^((?:pub )?fn \w+(?:\[[^\]]*\])?)\(([^\n]*)\)(?= ->| \{|$)", params, src)
    return re.sub(r"(?m)^(\s+)(\w+(?:, \w+)+): ([^\n]+)$",
                  lambda m: "\n".join(f"{m.group(1)}{n}: {m.group(3)}" for n in m.group(2).split(", ")), src)

TASK = {t["id"]: t for t in TASKS}
FOOTER = """
How to work: read SPEC.md (the language) and the .fdg files in this folder ({dir}); main.fdg is the
main file. You cannot run or compile anything: do not use Bash or any other tool except Read and Write,
and read no files outside this folder. Write every file you change, complete (not a diff, not an
excerpt), to {out}/ under its own name, e.g. {out}/exec.fdg. Do not write files you did not change.
Then answer with one line: the names of the files you wrote.
"""


def start_code(t):
    """The braces source of every file at the start of the task (planted bugs applied)."""
    files = {}
    for name in sorted(os.listdir(CORPUS)):
        if name.endswith(".fdg.txt"):  # stored as .txt so that tests/fmt.sh leaves the 4-space corpus alone
            files[name[:-4]] = open(os.path.join(CORPUS, name)).read()
    for f, old, new in t.get("plant", []):
        assert files[f].count(old) == 1, (t["id"], old)
        files[f] = files[f].replace(old, new)
    return files


def run_dir(tid, variant, run):
    return os.path.join(HERE, "runs", tid, f"{variant}-{run}")


def prepare(tid, variant, run):
    t = TASK[tid]
    d = run_dir(tid, variant, run)
    inp, out = os.path.join(d, "in"), os.path.join(d, "out")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(inp)
    os.makedirs(out)
    files = start_code(t)
    conv = (lambda s: s) if variant == "braces" else compact.to_compact
    for name, text in files.items():
        open(os.path.join(inp, name), "w").write(conv(text))
    shutil.copy(os.path.join(HERE, f"spec_{variant}.md"), os.path.join(inp, "SPEC.md"))
    text = t["text"]
    if t.get("diff"):
        after = dict(files)
        for f, old, new in t["diff"]:
            assert after[f].count(old) == 1, (tid, old)
            after[f] = after[f].replace(old, new)
        for f in sorted(after):
            if after[f] != files[f]:
                a, b = conv(files[f]).split("\n"), conv(after[f]).split("\n")
                text += "\n\n```diff\n" + "\n".join(difflib.unified_diff(
                    a, b, f"a/{f}", f"b/{f}", lineterm="", n=3)) + "\n```"
    open(os.path.join(inp, "TASK.md"), "w").write(
        "# Task\n\n" + text + "\n" + FOOTER.format(dir=inp, out=out))
    print(inp)


def _sh(args, cwd):
    p = subprocess.run(args, cwd=cwd, capture_output=True, text=True, timeout=600)
    return p.returncode, p.stdout


def _map_at(v, m):
    """"240:8-30" / "240:8-241:3" / "240" (spec/tools.md) with its lines mapped by m."""
    import re
    ml = lambda l: str(m[int(l) - 1]) if 0 < int(l) <= len(m) else l
    return re.sub(r"(^|-)(\d+)(?=:|$)", lambda g: g[1] + ml(g[2]), v)


def _map_lines(obj, maps, file=None):
    """Error line numbers of the braces files back to the agent's indent files."""
    if isinstance(obj, list):
        return [_map_lines(x, maps, file) for x in obj]
    if not isinstance(obj, dict):
        return obj
    file = obj.get("file", file)
    out = {}
    for k, v in obj.items():
        if k == "at" and isinstance(v, str) and file in maps:
            out[k] = _map_at(v, maps[file])
        elif k == "more_lines" and isinstance(v, list) and file in maps:
            m = maps[file]
            out[k] = [m[x - 1] if 0 < x <= len(m) else x for x in v]
        else:
            out[k] = _map_lines(v, maps, file)
    return out


def check(tid, variant, run, quiet=False):
    t = TASK[tid]
    d = run_dir(tid, variant, run)
    out = os.path.join(d, "out")
    files = start_code(t)
    written = sorted(f for f in os.listdir(out) if f.endswith(".fdg")) if os.path.isdir(out) else []
    maps = {}
    leaked = 0  # lone } lines in indent answers
    for f in written:
        files[f] = open(os.path.join(out, f)).read()
    # the answers are kept as NAME.fdg.txt after a run (tests/fmt.sh checks every tracked .fdg)
    for f in sorted(os.listdir(out)) if not written and os.path.isdir(out) else []:
        if f.endswith(".fdg.txt"):
            written.append(f[:-4])
            files[f[:-4]] = open(os.path.join(out, f)).read()
    if variant != "braces":  # the files the agent did not write are in the compact syntax too
        for f in files:
            if f not in written:
                files[f] = compact.to_compact(files[f])
    work = tempfile.mkdtemp(prefix="fdgeval")
    for f, text in files.items():
        open(os.path.join(work, f), "w").write(text)
    res = {"task": tid, "variant": variant, "run": run, "written": written, "leaked_braces": leaked}
    code, txt = _sh([FLEDGE, "check", "main.fdg"], work)
    try:
        chk = json.loads(txt.strip().split("\n")[-1])
    except Exception:
        chk = {"ok": False, "raw": txt[-2000:]}
    res["compiles"] = bool(chk.get("ok"))
    feedback = []
    if not res["compiles"]:
        feedback.append("fledge check main.fdg:\n" + json.dumps(_map_lines(chk, maps)))
    code, txt = _sh([FLEDGE, "test", "--all", "main.fdg"], work)
    try:
        tst = json.loads(txt.strip().split("\n")[-1])
    except Exception:
        tst = {"ok": False}
    res["visible_tests_ok"] = bool(tst.get("ok"))
    if res["compiles"] and not res["visible_tests_ok"]:
        bad = [x for x in tst.get("tests", []) if not x.get("ok")]
        feedback.append("fledge test main.fdg, failed tests:\n" + json.dumps(_map_lines(bad, maps)))
    names = [(x["name"], x.get("file"), x.get("ok")) for x in tst.get("tests", [])]
    ok = res["compiles"] and res["visible_tests_ok"]
    why = []
    if not ok:
        why.append("compile or visible tests")
    if ok and t.get("golden"):
        code, txt = _sh([FLEDGE, "run", "main.fdg"], work)
        gold = open(os.path.join(HERE, "golden.txt")).read()
        if txt != gold:
            ok = False
            why.append("output changed")
    for f, rx, must in t.get("grep", []):
        if bool(re.search(rx, expand(files[f]))) != must:
            ok = False
            why.append(f"grep {f} {rx} {'missing' if must else 'present'}")
    if t.get("newtest"):
        name, f = t["newtest"]
        if (name, f, True) not in names:
            ok = False
            why.append("new test missing or failing")
    if t.get("hidden") and res["compiles"]:
        open(os.path.join(work, "main.fdg"), "a").write(
            '\ntest "hidden acceptance" {\n' + t["hidden"] + "}\n")
        code, txt = _sh([FLEDGE, "test", "--all", "main.fdg"], work)
        try:
            h = json.loads(txt.strip().split("\n")[-1])
            hid = [x for x in h.get("tests", []) if x["name"] == "hidden acceptance"]
            hok = bool(hid and hid[0]["ok"])
            if not hok:
                res["hidden_error"] = hid[0].get("error") if hid else h
        except Exception:
            hok = False
            res["hidden_error"] = txt[-1000:]
        if not hok:
            ok = False
            why.append("acceptance test")
    elif t.get("hidden"):
        ok = False
    res["passed"] = ok
    res["why"] = why
    shutil.rmtree(work)
    rounds = json.load(open(os.path.join(d, "rounds.json"))) if os.path.exists(os.path.join(d, "rounds.json")) else []
    rounds.append({k: res[k] for k in ("compiles", "visible_tests_ok", "passed")})
    json.dump(rounds, open(os.path.join(d, "rounds.json"), "w"))
    json.dump(res, open(os.path.join(d, "result.json"), "w"), indent=1)
    if not quiet:
        print(json.dumps({k: res[k] for k in ("compiles", "visible_tests_ok", "passed", "why", "leaked_braces")}))
        if feedback:
            print("FEEDBACK:\n" + "\n".join(feedback))
    return res


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "prepare":
        prepare(sys.argv[2], sys.argv[3], sys.argv[4])
    elif cmd == "check":
        check(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        print(__doc__)
