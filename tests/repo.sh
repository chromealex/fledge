#!/bin/bash
# The repository holds sources only: no build output and no file over 5 MB. Every test script stands in tests/parts. ci.yml has the jobs of tools/ci_jobs.py.
cd "$(dirname "$0")/.." || exit 1
bad=0
# one process for all files: a `wc` for each took minutes on a busy machine
git ls-files -z 2>/dev/null | python3 -c '
import os, sys
from fnmatch import fnmatchcase
bad = 0
for f in sys.stdin.buffer.read().split(b"\0"):
    f = os.fsdecode(f)
    if not os.path.isfile(f): continue
    if any(fnmatchcase(f, p) for p in ("target/*", "*/target/*", "*/node_modules/*", "*.o", "*.a", "*.dylib", "*.so", "*.exe")):
        print("build output in git:", f); bad = 1
    size = os.path.getsize(f)
    if size > 5242880: print(f"file over 5 MB in git: {f} ({size} bytes)"); bad = 1
sys.exit(bad)' || bad=1
bash tests/run.sh --check-parts || bad=1
python3 tools/ci_jobs.py --test || bad=1
exit $bad
