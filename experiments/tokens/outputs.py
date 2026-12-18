#!/usr/bin/env python3
"""What an agent reads besides the program: SPEC.md, `fledge spec` pages, compiler errors, `fledge outline`,
`fledge fix` and `fledge test` output, in tokens.

  NODE_PATH=/path/to/node_modules python3 experiments/tokens/outputs.py [--fledge PATH] [--out NAME.json]
Errors come from the 46 mistakes of bench/flagship/mutations.py, injected into logscope one at a time
(as bench/flagship/repair.py does), and from tests/err/*.fdg-style files where they exist.
"""
import glob
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "bench", "flagship"))
import toks  # noqa: E402
from mutations import M  # noqa: E402

FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
if "--fledge" in sys.argv:
    FLEDGE = sys.argv[sys.argv.index("--fledge") + 1]
ENV = dict(os.environ)
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)


def run(args, cwd=None):
    r = subprocess.run([FLEDGE] + args, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=300)
    return r.stdout + r.stderr


def mutate(src, pairs):
    for old, new in pairs:
        if src.count(old) != 1:
            return None
        src = src.replace(old, new)
    return src


def errors():
    """{id: check output} for every mistake that is a compile error in Fledge."""
    tmp = tempfile.mkdtemp(prefix="tokens-err-")
    orig = open(os.path.join(ROOT, "bench", "flagship", "fdg", "logscope.fdg")).read()
    out = {}
    for m in M:
        if not m["fdg"]:
            continue
        src = mutate(orig, m["fdg"])
        if src is None:
            continue
        open(os.path.join(tmp, "logscope.fdg"), "w").write(src)
        o = run(["check", "logscope.fdg"], cwd=tmp).strip()
        if '"ok":true' in o.replace(" ", "")[:12]:
            continue
        out[m["id"]] = o
    # the error cases of the test suite: tests/err/*.fdg give a file each
    for f in sorted(glob.glob(os.path.join(ROOT, "tests", "err", "*.fdg"))):
        d = tempfile.mkdtemp(prefix="tokens-err-")
        shutil.copy(f, d)
        o = run(["check", os.path.basename(f)], cwd=d).strip()
        if o.startswith("{") and '"errors"' in o:
            out["tests/err/" + os.path.basename(f)] = o
    shutil.rmtree(tmp)
    return out


def spec_pages():
    """{name: text} of SPEC.md and every `fledge spec NAME` page."""
    pages = {"SPEC.md": open(os.path.join(ROOT, "SPEC.md")).read()}
    listing = run(["spec"])
    pages["fledge spec (list)"] = listing
    names = set()
    for f in glob.glob(os.path.join(ROOT, "spec", "*.md")) + glob.glob(os.path.join(ROOT, "spec", "modules", "*.md")):
        n = os.path.basename(f)[:-3]
        if n != "README":
            names.add(n)
    for n in sorted(names):
        t = run(["spec", n])
        if t and "FDG0000" not in t[:200]:
            pages["spec " + n] = t
    return pages


def main():
    res = {}
    texts = {}
    errs = errors()
    for k, v in errs.items():
        texts["err:" + k] = v
    pages = spec_pages()
    for k, v in pages.items():
        texts["spec:" + k] = v
    # outline, test, fix
    big = os.path.join(ROOT, "bench", "big", "fdg")
    texts["outline:minidb (all 9 files)"] = "".join(run(["outline", f]) for f in sorted(glob.glob(big + "/*.fdg")))
    texts["file:minidb (all 9 files)"] = "".join(open(f).read() for f in sorted(glob.glob(big + "/*.fdg")))
    texts["outline:logscope"] = run(["outline", os.path.join(ROOT, "bench", "flagship", "fdg", "logscope.fdg")])
    texts["file:logscope"] = open(os.path.join(ROOT, "bench", "flagship", "fdg", "logscope.fdg")).read()
    texts["outline --calls:minidb exec.row_count"] = run(["outline", "--calls", "exec.row_count", "main.fdg"], cwd=big)
    texts["test:minidb (13 pass)"] = run(["test", "main.fdg"], cwd=big)
    texts["test:logscope (3 pass)"] = run(["test", "logscope.fdg"], cwd=os.path.join(ROOT, "bench", "flagship", "fdg"))
    for f in sorted(glob.glob(os.path.join(ROOT, "tests", "ok", "*.fdg")))[:400]:
        texts["test:tests/ok/" + os.path.basename(f)] = run(["test", f])
    # one failing test
    tmp = tempfile.mkdtemp(prefix="tokens-test-")
    src = open(os.path.join(ROOT, "bench", "flagship", "fdg", "logscope.fdg")).read()
    open(os.path.join(tmp, "logscope.fdg"), "w").write(src.replace('assert pct([5], 99) == 5', 'assert pct([5], 99) == 6'))
    texts["test:logscope, 1 failing"] = run(["test", "logscope.fdg"], cwd=tmp)
    # fix: the mistakes that have a fix
    orig = open(os.path.join(ROOT, "bench", "flagship", "fdg", "logscope.fdg")).read()
    for m in M:
        if not m["fdg"] or "err:" + m["id"] not in texts or '"fix"' not in texts["err:" + m["id"]]:
            continue
        s = mutate(orig, m["fdg"])
        open(os.path.join(tmp, "logscope.fdg"), "w").write(s)
        texts["fix:" + m["id"]] = run(["fix", "logscope.fdg"], cwd=tmp)
    shutil.rmtree(tmp)
    cnt = toks.count(texts)
    for k, v in texts.items():
        res[k] = {"o200k": cnt[k][0], "cl100k": cnt[k][1], "bytes": len(v)}
    summary = {}
    for kind in ("err", "spec", "outline", "test", "fix", "file"):
        vals = [res[k]["o200k"] for k in res if k.startswith(kind + ":")]
        if vals:
            summary[kind] = {"n": len(vals), "median": statistics.median(vals), "mean": round(statistics.mean(vals), 1),
                             "sum": sum(vals)}
    flag = [res[k]["o200k"] for k in res if k.startswith("err:") and not k.startswith("err:tests/")]
    if flag:
        summary["err logscope"] = {"n": len(flag), "median": statistics.median(flag), "mean": round(statistics.mean(flag), 1)}
    name = "outputs.json"
    if "--out" in sys.argv:
        name = sys.argv[sys.argv.index("--out") + 1]
    json.dump({"summary": summary, "items": res, "texts": texts}, open(os.path.join(HERE, name), "w"), indent=1)
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
