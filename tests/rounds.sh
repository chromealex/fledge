#!/bin/bash
# Programs of tests/rounds whose loops run for ever in real use (servers, frames): peak memory after N and after 4 N
# rounds. The line `// rounds: N, flat` says that it stays the same; `// rounds: N, grows: why` is growth that is known
# (spec/memory.md, "Limits"). Both are checked, so a repair has to change the line.
# Add // check interpreters for the same check in the VM and tree interpreter.
# A line `// package: NAME` puts the files of packages/NAME beside the program.
# Usage: tests/rounds.sh [path to fledge] [name...]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
shift
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/rounds.sh: no peak memory on Windows"; exit 0 ;; esac
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
peak() {
    python3 - "$@" <<'EOF'
import http.client, json, os, subprocess, sys, time
web = os.path.basename(sys.argv[1]) == "web" # a server, which writes its port to a file; here are its clients
port = sys.argv[1] + ".port"
p = subprocess.Popen(sys.argv[1:] + [port] * web, stdin=subprocess.PIPE if web else None, stdout=subprocess.DEVNULL)
if web:
    for _ in range(600):
        if os.path.exists(port) and open(port).read().endswith("\n"): break
        time.sleep(0.05)
    c = http.client.HTTPConnection("127.0.0.1", int(open(port).read()))
    os.remove(port)
    for i in range(int(sys.argv[2])):
        c.request("POST", "/", json.dumps({"id": i, "name": "0123456789" * 500, "tags": ["a", "b"]}))
        r = c.getresponse()
        if r.status != 200 or len(r.read()) < 5000: sys.exit("web: wrong answer")
    c.close()
    p.stdin.close()
_, status, r = os.wait4(p.pid, 0)
print(r.ru_maxrss // (1024 if sys.platform == "darwin" else 1) if status == 0 else "failed")
EOF
}
compare() {
    local label=$1 a b is
    shift
    a=$(peak "$@" "$count")
    b=$(peak "$@" $((4 * count)))
    if ! [[ $a =~ ^[0-9]+$ && $b =~ ^[0-9]+$ ]]; then
        echo "FAIL $label does not run"
        bad=1
        return
    fi
    # KB. The allocator and the threads of a server vary by some MB.
    [ $((b - a)) -gt 10000 ] && is=grows || is=flat
    echo "$label: $((a / 1024)) MB after $count rounds, $((b / 1024)) MB after $((4 * count)): $is"
    [ "$is" = "$want" ] || { echo "FAIL $label: $is, but the program says $want"; bad=1; }
}
for f in "$here"/rounds/*.fdg; do
    n=$(basename "$f" .fdg)
    [ $# = 0 ] || [[ " $* " == *" $n "* ]] || continue
    want=$(sed -n 's|^// rounds: [0-9]*, \([a-z]*\).*|\1|p' "$f")
    count=$(sed -n 's|^// rounds: \([0-9]*\),.*|\1|p' "$f")
    pack=$(sed -n 's|^// package: ||p' "$f")
    if [ -n "$pack" ]; then
        mkdir -p "$dir/src" && cp "$here/../packages/$pack"/*.fdg "$f" "$dir/src" || bad=1
        f=$dir/src/$(basename "$f")
    fi
    "$fledge" build --release "$f" -o "$dir/$n" > "$dir/log" 2>&1 || { echo "FAIL build $n: $(cat "$dir/log")"; bad=1; continue; }
    compare "$n" "$dir/$n"
    if grep -q '^// check interpreters$' "$f"; then
        compare "$n VM" env -u FLEDGE_TREE "$fledge" run --interpret "$f"
        compare "$n Tree" env FLEDGE_TREE=1 "$fledge" run --interpret "$f"
    fi
done
[ $bad = 0 ] && echo "rounds ok"
exit $bad
