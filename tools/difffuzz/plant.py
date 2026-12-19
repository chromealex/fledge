#!/usr/bin/env python3
"""Shows that the fuzzers find bugs: builds a compiler with known bugs planted in it, and runs each fuzzer until it
has found its own.

    plant.py [--out target/plant] [--findings findings/plant] [--minutes 15]       exits 1 when a planted bug is not found in that time

The source is a copy of the commit of this worktree (OUT/src); nothing here is changed. When a place to plant a bug in
is gone, it stops with the name of the file: choose another place there.
"""
import argparse
import glob
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
from final import asan_build  # noqa: E402

# file, text, text with the bug
BUGS = [
    # x < 3 is x <= 3 in release builds
    ("src/cgen.rs", '            _ => {\n                let o = match op {\n                    Op::Eq => "==", Op::Ne => "!=", Op::Lt => "<",',
     '            _ => {\n                let o = match op {\n                    Op::Lt if r.trim_matches([\'(\', \')\']) == "3" => "<=",\n                    Op::Eq => "==", Op::Ne => "!=", Op::Lt => "<",'),
    # str(77) reads memory that is not there, in every mode; str of -9 to -1 reads freed memory, which only ASan sees
    ("src/runtime.c", "static int tn_fmt_int(char *b, int64_t x) {\n", '''static int tn_fmt_int(char *b, int64_t x) {
    if (x == 77) (void)*(volatile char *)0x1234560;
    if (x < 0 && x > -10) { char *volatile t = malloc(40); free(t); (void)*(volatile char *)t; }
'''),
    # a data race without any effect
    ("src/runtime.c", "static char *tn_part_guarded(tn_group *g, int64_t p) {\n", '''static char *tn_part_guarded(tn_group *g, int64_t p) {
    static volatile int64_t planted;
    planted++;
'''),
    ("src/lexer.rs", "        let c = b[i];\n        if c == b'\\n' {\n            line += 1;\n            nl = true;\n", '''        let c = b[i];
        if c == b'%' && b.get(i + 1) == Some(&b'%') { panic!("planted") }
        if c == b'\\n' {
            line += 1;
            nl = true;
'''),
    # a bug of old that the front-end fuzzer once could not find: the fix for a template with an unclosed ${
    ("src/lexer.rs", "let z = r.find('}').unwrap_or(r.len());", "let z = r.find('}').unwrap_or(r.len() - 1);"),
    ("src/lsp.rs", "        let word = &src[p.sp.s..p.sp.e];\n", '        let word = &src[p.sp.s..p.sp.e];\n        if word.len() == 11 { panic!("planted") }\n'),
    # an edit that makes a function store into older data goes on without a restart
    ("src/hot.rs", "        if a.keeps != b.keeps {\n", "        if a.keeps && !b.keeps {\n"),
    ("src/hot.rs", "        if strict && (a.pure", "        if strict && !b.keeps && (a.pure"),
]
# what is looked for: name, fuzzer, regular expression in a finding (the signature for programs). It must fit only the
# planted bug: a real one found meanwhile proves nothing
WANT = [
    ("wrong result of release builds", "diff", r"^noasm-(out|rc|err)\S*_release-(out|rc|err)\S*$"),
    ("bad access in all modes, reported as a stack overflow", "diff", r"fast-crash-FAULT-OUTSIDE-STACK.*jit-crash-FAULT-OUTSIDE-STACK.*release-crash-FAULT.*tree-crash-FAULT.*vm-crash-FAULT"),
    ("use of freed memory that does not fault, release build", "diff", r"^asan-crash-[^_]*AddressSanitizer"),
    ("use of freed memory that does not fault, VM", "diff", r"vmasan-crash-[^_]*AddressSanitizer"),
    ("data race without effect", "diff", r"tsan-crash-SUMMARY: ThreadSanitizer: data race .*in tn_part_guarded"),
    ("data race in parallel code", "race", r"SUMMARY: ThreadSanitizer: data race .*in tn_part_guarded"),
    ("bad access in the decoders", "dec", r"^== jit: .*FAULT-OUTSIDE-STACK"),
    ("panic of the lexer", "front", r"^planted$"),
    ("panic in the fix for an unclosed template", "front", r"byte range starts at 2 but ends at 1|not a char boundary"),
    ("panic of the language server", "lsp", r"^planted$"),
    ("an edit that should restart the program", "hot", r"SELFCHECK failed|FDG1009|FDG1033"),
]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "plant"))
    ap.add_argument("--findings", default=os.path.join(ROOT, "findings", "plant"), help="outside of target, which people empty")
    ap.add_argument("--minutes", type=float, default=15)
    ap.add_argument("--built", action="store_true", help="OUT has the compilers already")
    a = ap.parse_args()
    a.out = os.path.abspath(a.out)
    src, run = os.path.join(a.out, "src"), os.path.abspath(a.findings)
    fledge, asan = os.path.join(a.out, "fledge"), os.path.join(a.out, "fledge-asan")
    if not a.built:
        shutil.rmtree(src, ignore_errors=True)
        os.makedirs(a.out, exist_ok=True)
        head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
        subprocess.run(["git", "clone", "-q", "--shared", "--no-checkout", ROOT, src], check=True)
        subprocess.run(["git", "checkout", "-q", "--detach", head], cwd=src, check=True)
        for f, old, new in BUGS:
            p = os.path.join(src, f)
            with open(p, encoding="utf-8") as fh:
                s = fh.read()
            if s.count(old) != 1:
                sys.exit(f"plant: {f} has {s.count(old)} places like {old.strip()[:60]!r}, not 1")
            with open(p, "w", encoding="utf-8") as fh:
                fh.write(s.replace(old, new))
        target = os.path.join(a.out, "build")
        subprocess.run(["cargo", "build", "--release", "--target-dir", target], cwd=src, check=True)
        shutil.copy(os.path.join(target, "release", "fledge"), fledge)
        asan_build(src, target, asan)
    shutil.rmtree(run, ignore_errors=True)
    env = dict(os.environ, FLEDGE_CACHE=os.path.join(a.out, "cache"))
    procs = []
    for kind, cmd in {"diff": ["run.py", "--jobs", "4", "--no-reduce", "--asan-every", "3", "--tsan-every", "3"] + (["--asan-fledge", asan] if os.path.exists(asan) else []),
                      "race": ["racefuzz.py"], "dec": ["decfuzz.py"], "front": ["parsefuzz.py"], "lsp": ["lspfuzz.py"], "hot": ["hotfuzz.py"]}.items():
        os.makedirs(os.path.join(run, kind))
        with open(os.path.join(run, kind + ".log"), "w") as log:
            procs.append((kind, subprocess.Popen([sys.executable, os.path.join(HERE, cmd[0])] + cmd[1:] + ["--hours", "10", "--fledge", fledge, "--out", os.path.join(run, kind)],
                                                 stdout=log, stderr=log, env=env, cwd=ROOT, start_new_session=True)))
    found, t0 = {}, time.time()
    try:
        while len(found) < len(WANT) and time.time() - t0 < a.minutes * 60:
            time.sleep(3)
            for name, kind, rx in WANT:
                if name in found:
                    continue
                for f in glob.glob(os.path.join(run, kind, "findings", "*", "signature") if kind == "diff" else os.path.join(run, kind, "findings", "*.txt")):
                    with open(f, errors="replace") as fh:
                        if re.search(rx, fh.read(), re.M):
                            found[name] = time.time() - t0
                            print(f"found after {found[name]:4.0f} s: {name} ({f})", flush=True)
                            break
    finally:
        for _, p in procs:
            if p.poll() is None:
                os.killpg(p.pid, 15)  # the group of this fuzzer
    missing = [n for n, _, _ in WANT if n not in found]
    for n in missing:
        print(f"NOT FOUND in {a.minutes:g} minutes: {n}")
    print(f"{len(found)} of {len(WANT)} planted bugs found")
    sys.exit(1 if missing else 0)


if __name__ == "__main__":
    main()
