#!/bin/bash
# `for r in q` over streams (spec/streams.md): a generic stream of another module in all modes, the messages for
# values that are no streams, and that long loops over csv, fs.lines and regex run in constant memory in all
# modes. SHOW=1 prints the numbers.
# tests/ok/stream_loop.fdg has the rest. Usage: tests/stream.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
want=$'a\nstop at 2\nstop at 2\n4.0\n3' # the last loop is over a parameter, which it does not stop
f=tests/stream/use_pages.fdg
"$fledge" build $f -o "$tmp/fast" >/dev/null || fail "build $f"
"$fledge" build --release $f -o "$tmp/release" >/dev/null || fail "build --release $f"
for m in "$fledge run $f" "$fledge run --interpret $f" "$tmp/fast" "$tmp/release"; do
    got=$($m | tr -d '\r')
    [ "$got" = "$want" ] || fail "$m: $got"
done

# no stream: FDG0006 with what to write
no() { # the message must have $1; the program is on stdin
    cat > "$tmp/no.fdg"
    "$fledge" check "$tmp/no.fdg" > "$tmp/out"
    grep -q FDG0006 "$tmp/out" && grep -qF "$1" "$tmp/out" || fail "expected '$1', got $(cat "$tmp/out")"
}
no 'write `fn next(s: P) -> T?`' <<< $'struct P { x: int }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tfor a in p { print(1) }\n}'
no 'takes something else' <<< $'struct P { x: int }\n\nfn next(a: int) -> int? { return a }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tfor a in p { print(1) }\n}'
no 'returns a T?, not int' <<< $'struct P { x: int }\n\nfn next(a: P) -> int { return a.x }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tfor a in p { print(a) }\n}'
no 'returns a T?, not int!' <<< $'struct P { x: int }\n\nfn next(a: P) -> int! { return a.x }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tfor a in p { print(a) }\n}'
no 'read in order: use `for`' <<< $'struct P { x: int }\n\nfn next(a: P) -> int? { return a.x }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tparallel for a in p { print(a) }\n}'
printf 'struct P { x: int }\n\nfn next(a: P) -> int? { return a.x }\n\nfn main() {\n\tlet p = P { x: 1 }\n\tfor a in p { a = 2 }\n}\n' > "$tmp/ro.fdg"
"$fledge" check "$tmp/ro.fdg" | grep -q FDG0007 || fail "a loop variable can be changed"

# the old spelling of the error of a csv reader: named, and mended by `fledge fix`
printf 'use csv\n\nfn main() {\n\tlet r = csv.reader("a")\n\tfor f in r { print(len(f)) }\n\tif r.err!="" { print(r.err) }\n}\n' > "$tmp/old.fdg"
"$fledge" check "$tmp/old.fdg" | grep -qF 'r.err is now csv.err(r)' || fail "r.err: $("$fledge" check "$tmp/old.fdg")"
"$fledge" fix "$tmp/old.fdg" > /dev/null
[ "$("$fledge" run "$tmp/old.fdg")" = 1 ] && grep -qF 'if csv.err(r)!="" { print(csv.err(r)) }' "$tmp/old.fdg" || fail "fix of r.err: $(cat "$tmp/old.fdg")"

# peak memory of 8 times as many items: the same, but for noise
python3 - "$fledge" "$tmp" <<'PY' || bad=1
import os, subprocess, sys
fledge, tmp = sys.argv[1:]
src = "tests/stream/long.fdg"
small, large = 40000, 320000
for n in (small, large):
    with open(f"{tmp}/{n}.csv", "w", newline="") as f:
        f.writelines(f'{i},"name, {i} and some more text to fill the row"\n' for i in range(n))
with open(f"{tmp}/small.txt", "w") as f:
    f.writelines(f"key{i}={i}\n" for i in range(1000))
modes = {"run": [fledge, "run", src], "interpret": [fledge, "run", "--interpret", src]}
for m, flag in (("build", []), ("release", ["--release"])):
    if subprocess.run([fledge, "build", *flag, src, "-o", f"{tmp}/long-{m}"], stdout=subprocess.PIPE).returncode:
        sys.exit(f"SKIP memory of streams: {src} does not build (no sqlite3?)" if m == "build" else "FAIL build --release")
    modes[m] = [f"{tmp}/long-{m}"]
bad = 0
for kind in ("csv", "lines", "regex"): # sqlite.next still stores a text: its loops keep all rows
    outs = set()
    for m, cmd in modes.items():
        mb = []
        for n in (small, large):
            p = subprocess.Popen([*cmd, kind, str(n), tmp], stdout=subprocess.PIPE)
            out = p.stdout.read().decode().strip()
            if not hasattr(os, "wait4"):  # Windows
                p.wait(); mb.append(0); continue
            _, st, ru = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(st)
            mb.append(ru.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10))
            if p.returncode:
                print(f"FAIL {kind} {m}: exit code {p.returncode} {out[:300]}"); bad = 1
        outs.add(out)
        if os.environ.get("SHOW"):
            print(f"{kind} {m}: {mb[0]:.1f} MB for {small}, {mb[1]:.1f} MB for {large}")
        if mb[1] > mb[0] + 6:
            print(f"FAIL {kind} {m}: peak memory grows with the stream: {mb[0]:.1f} MB for {small} items, {mb[1]:.1f} MB for {large}"); bad = 1
    if len(outs) != 1:
        print(f"FAIL {kind}: other output in some mode: {outs}"); bad = 1
sys.exit(bad)
PY
[ $bad = 0 ] && echo "streams: all passed"
exit $bad
