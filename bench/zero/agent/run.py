#!/usr/bin/env python3
"""Agent accuracy test, Fledge against Zero 0.3.4: setup and checking (the agents themselves are run by hand,
as fresh subagents that may only read and write files in their folder).

  python3 bench/zero/agent/run.py setup             makes target/agent/TASK/LANG/{docs/,TASK.md,out/}
  python3 bench/zero/agent/run.py check TASK LANG   builds and runs out/main.fdg or out/main.0; prints JSON with
                                                    "ok" and "feedback" (what the compiler said, given back to the agent)
Docs: Fledge SPEC.md, spec/errors.md, spec/strings.md; Zero the version-matched skills `zero skills get
language|stdlib|testing|diagnostics` (docs/zero/, copied from zero 0.3.4).
"""
import json, os, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
ZERO = os.environ.get("ZERO", os.path.expanduser("~/Projects/zero-lang/v0.3.4/zero"))
WORK = os.path.join(ROOT, "target", "agent")
sys.path.insert(0, HERE)
from tasks import TASKS

DOCS = {"fledge": [os.path.join(ROOT, "SPEC.md"), os.path.join(ROOT, "spec", "errors.md"), os.path.join(ROOT, "spec", "strings.md")],
        "zero": [os.path.join(HERE, "docs", "zero", f) for f in ("language.md", "stdlib.md", "testing.md", "diagnostics.md")]}
EXT = {"fledge": "fdg", "zero": "0"}
NAME = {"fledge": "Fledge", "zero": "Zero (zerolang 0.3.4)"}
ENV = dict(os.environ)
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)


def task_md(lang, text):
    return (f"# Task\n\nWrite a complete {NAME[lang]} program in `out/main.{EXT[lang]}`.\n\n{text}\n\n"
            "The program takes no arguments and input, and prints exactly the requested output to standard output, "
            "ending with a line break.\n\nThe language reference is in `docs/`. "
            + ("The program is built as the only source file of a package (src/main.0, compiled to a native "
               "executable with `zero build`), so write one file with `pub fn main(world: World) -> Void raises`.\n"
               if lang == "zero" else "It is built with `fledge build --release out/main.fdg`.\n"))


def setup():
    for name, text, _ in TASKS:
        for lang in EXT:
            d = os.path.join(WORK, name, lang)
            shutil.rmtree(d, ignore_errors=True)
            os.makedirs(os.path.join(d, "docs"))
            os.makedirs(os.path.join(d, "out"))
            for f in DOCS[lang]:
                shutil.copy(f, os.path.join(d, "docs"))
            open(os.path.join(d, "TASK.md"), "w").write(task_md(lang, text))
    print(WORK)


def sh(cmd, cwd=None):
    return subprocess.run(cmd, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=120)


def check(name, lang):
    d = os.path.join(WORK, name, lang)
    src = os.path.join(d, "out", "main." + EXT[lang])
    want = next(f for n, _, f in TASKS if n == name)()
    exe = os.path.join(d, "main.exe")
    if os.path.exists(exe):
        os.remove(exe)
    if not os.path.exists(src):
        return {"ok": False, "stage": "missing", "feedback": "no out/main." + EXT[lang]}
    if lang == "fledge":
        r = sh([FLEDGE, "check", "out/main.fdg"], cwd=d)
        if r.returncode:
            return {"ok": False, "stage": "compile", "feedback": r.stdout + r.stderr}
        r = sh([FLEDGE, "build", "--release", "out/main.fdg", "-o", exe], cwd=d)
        if r.returncode:
            return {"ok": False, "stage": "compile", "feedback": r.stdout + r.stderr}
    else:
        p = os.path.join(d, "pkg")
        shutil.rmtree(p, ignore_errors=True)
        os.makedirs(os.path.join(p, "src"))
        shutil.copy(src, os.path.join(p, "src", "main.0"))
        open(os.path.join(p, "zero.toml"), "w").write(
            '[package]\nname = "main"\nversion = "0.1.0"\nlicense = "MIT"\n\n[targets.cli]\nkind = "exe"\n'
            'main = "src/main.0"\ndefaultTarget = "host"\ndevTarget = "host"\nreleaseProfile = "release-fast"\n\n[deps]\n')
        # import creates the graph store from the source (the first `zero check` of a fresh package needs it)
        r = sh([ZERO, "import", "."], cwd=p)
        if r.returncode:
            return {"ok": False, "stage": "compile", "feedback": (r.stdout + r.stderr).replace("zero import", "zero check")}
        r = sh([ZERO, "check"], cwd=p)
        if r.returncode:
            return {"ok": False, "stage": "compile", "feedback": r.stdout + r.stderr}
        r = sh([ZERO, "build", "--profile", "release-fast", "--out", exe], cwd=p)
        if r.returncode or not os.path.exists(exe):
            return {"ok": False, "stage": "compile", "feedback": r.stdout + r.stderr}
    r = sh([exe])
    if r.returncode:
        return {"ok": False, "stage": "run", "feedback": f"exit code {r.returncode}\n{r.stdout}{r.stderr}"}
    if r.stdout != want:
        return {"ok": False, "stage": "output", "feedback": f"wrong output:\n{r.stdout}"}
    return {"ok": True, "stage": "pass", "feedback": ""}


if __name__ == "__main__":
    if sys.argv[1] == "setup":
        setup()
    else:
        print(json.dumps(check(sys.argv[2], sys.argv[3])))
