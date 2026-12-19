#!/bin/bash
# Values replaced in long-lived data are freed (spec/memory.md, "Replaced values"): the game loop of
# tests/memory/game_loop.fdg must have the same peak memory for 200000 and 2000000 frames (within 4 MB) in release
# and fast builds and with `fledge run`. The interpreter has no keep loops yet (spec/memory.md, Limits).
# Usage: tests/replaced.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
case "$fledge" in /*) ;; *) fledge=$PWD/$fledge ;; esac
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
# peak memory in KB of a command
peak() {
    python3 - "$@" <<'PY'
import os, subprocess, sys
p = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL)
if sys.platform == "win32":  # no wait4: the peak working set, which the handle still gives after the end
    import ctypes
    if p.wait(): sys.exit(1)
    class Counters(ctypes.Structure):
        _fields_ = [("cb", ctypes.c_uint32), ("faults", ctypes.c_uint32)] + [(n, ctypes.c_size_t) for n in ("peak", "size", "a", "b", "c", "d", "e", "f")]
    c = Counters()
    if not ctypes.WinDLL("psapi").GetProcessMemoryInfo(ctypes.c_void_p(int(p._handle)), ctypes.byref(c), ctypes.sizeof(c)): sys.exit(1)
    print(c.peak // 1024)
    sys.exit()
_, st, r = os.wait4(p.pid, 0)
if st: sys.exit(1)
print(int(r.ru_maxrss / (1 << 10 if sys.platform == "darwin" else 1)))
PY
}
f=tests/memory/game_loop.fdg
"$fledge" build --release "$f" -o "$tmp/release" >/dev/null 2>&1 || fail "build --release $f"
"$fledge" build "$f" -o "$tmp/fast" >/dev/null 2>&1 || fail "build $f"
want=$("$fledge" run --interpret "$f" 30000) || fail "run --interpret $f"
for mode in release fast run; do
    case $mode in run) cmd=("$fledge" run "$f") ;; *) cmd=("$tmp/$mode") ;; esac
    got=$("${cmd[@]}" 30000) || { fail "$mode $f"; continue; }
    [ "$got" = "$want" ] || fail "$mode $f: output differs from the interpreter"
    a=$(peak "${cmd[@]}" 200000) || { fail "$mode $f 200000"; continue; }
    b=$(peak "${cmd[@]}" 2000000) || { fail "$mode $f 2000000"; continue; }
    echo "game_loop $mode: $((a / 1024)) MB for 200000 frames, $((b / 1024)) MB for 2000000"
    [ $((b - a)) -le 4096 ] || fail "game_loop $mode: memory grows with frames: $a KB, then $b KB"
done
[ $bad = 0 ] && echo "replaced tests passed"
exit $bad
