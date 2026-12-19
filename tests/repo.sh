#!/bin/bash
# The repository holds sources only: no build output and no file over 5 MB. Every test script stands in tests/parts. ci.yml has the jobs of tools/ci_jobs.py.
cd "$(dirname "$0")/.." || exit 1
bad=0
while IFS= read -r f; do
    [ -f "$f" ] || continue
    case "$f" in
        target/*|*/target/*|*/node_modules/*|*.o|*.a|*.dylib|*.so|*.exe) echo "build output in git: $f"; bad=1 ;;
    esac
    size=$(wc -c < "$f")
    [ "$size" -gt 5242880 ] && { echo "file over 5 MB in git: $f ($size bytes)"; bad=1; }
done < <(git ls-files 2>/dev/null)
bash tests/run.sh --check-parts || bad=1
python3 tools/ci_jobs.py --test || bad=1
exit $bad
