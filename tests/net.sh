#!/bin/bash
# The http server against raw requests (tests/net/check.py), in all modes. Local only.
# Usage: tests/net.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
bad=0
pid=
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
port() { python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
wait_port() { for _ in $(seq 100); do python3 -c "import socket,sys; socket.create_connection(('127.0.0.1',$1),timeout=1)" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
"$fledge" build "$here/net/server.fdg" -o "$dir/debug" > /dev/null || { echo "FAIL build"; exit 1; }
"$fledge" build --release "$here/net/server.fdg" -o "$dir/release" > /dev/null || { echo "FAIL build --release"; exit 1; }
for mode in run debug release; do
    p=$(port)
    if [ $mode = run ]; then "$fledge" run "$here/net/server.fdg" $p 2> "$dir/err" & else "$dir/$mode" $p 2> "$dir/err" & fi
    pid=$!
    wait_port $p || { echo "FAIL $mode: server did not start"; bad=1; kill $pid; continue; }
    python3 "$here/net/check.py" $p || { echo "FAIL $mode"; bad=1; }
    grep -q '"code":"FDG1001".*"request":"GET /crash"' "$dir/err" || { echo "FAIL $mode: no error line for /crash: $(head -c 300 "$dir/err")"; bad=1; }
    grep -q '"code":"FDG1009"' "$dir/err" || { echo "FAIL $mode: no FDG1009 for /deep"; bad=1; }
    kill $pid; wait $pid 2>/dev/null; pid=
done
exit $bad
