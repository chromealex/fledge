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
# the module tests: tests in the file, then all of it as one program, in all modes but the interpreter, which
# cannot give Fledge functions to C (http.start, jobs.every)
files=("$here"/net/ok/*.fdg)
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
# Windows: http, mail and websocket are not ported yet (their calls fail with a message); jobs is
[ -n "$win" ] && files=("$here"/net/ok/jobs_test.fdg) && echo "SKIP http and websocket tests: not ported to Windows yet"
for f in "${files[@]}"; do
    "$fledge" test "$f" > "$dir/log" 2>/dev/null || { echo "FAIL test $f: $(cat "$dir/log")"; bad=1; }
    python3 "$here/../tools/tests_to_main.py" "$f" "$dir/all.fdg"
    "$fledge" run "$dir/all.fdg" > "$dir/run" 2>/dev/null || { echo "FAIL run $f"; bad=1; }
    for mode in "" --release; do
        "$fledge" build $mode "$dir/all.fdg" -o "$dir/all" > /dev/null && "$dir/all" > "$dir/out" 2>/dev/null && cmp -s "$dir/run" "$dir/out" || { echo "FAIL build $mode $f"; bad=1; }
    done
done
[ -n "$win" ] && exit $bad
"$fledge" run --interpret "$here/net/server.fdg" 0 2>&1 | grep -q 'cannot give a function value to C' || { echo "FAIL interpreter message"; bad=1; }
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
# websocket server against Node's WebSocket client, when Node 22 or newer is there
if command -v node > /dev/null && node -e 'process.exit(typeof WebSocket === "function" ? 0 : 1)'; then
    p=$(port)
    "$fledge" run "$here/net/ws_server.fdg" $p 2> "$dir/err" &
    pid=$!
    wait_port $p && [ "$(node "$here/net/ws_client.mjs" $p)" = ok ] || { echo "FAIL websocket with node: $(cat "$dir/err")"; bad=1; }
    kill $pid; wait $pid 2>/dev/null; pid=
fi
# mail to a local SMTP server
p=$(port)
mkdir -p "$dir/mails"
python3 "$here/net/smtp.py" $p "$dir/mails" &
pid=$!
wait_port $p || { echo "FAIL smtp server did not start"; bad=1; }
want=$'sent\nrefused\nlogin failed\nthe message has no recipient'
[ "$("$fledge" run "$here/net/send_mail.fdg" $p 2>&1)" = "$want" ] || { echo "FAIL mail run"; bad=1; }
"$fledge" build --release "$here/net/send_mail.fdg" -o "$dir/mail" > /dev/null && [ "$("$dir/mail" $p 2>&1)" = "$want" ] || { echo "FAIL mail release"; bad=1; }
m="$dir/mails/1.eml"
grep -q 'RCPT <you@example.com>,<them@example.com>' "$m" && grep -q 'Subject: =?UTF-8?B?R3LDvMOfZQ==?=' "$m" &&
    grep -q '^\.\.dot line' "$m" && grep -q $'^line one\r$' "$m" || { echo "FAIL mail text: $(cat "$m")"; bad=1; }
kill $pid; wait $pid 2>/dev/null; pid=
exit $bad
