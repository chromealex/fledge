#!/bin/bash
# The http server against raw requests (tests/net/check.py), in all modes. Local only.
# Usage: tests/net.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
. "$here/lib/skip.sh"
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
bad=0
pid=
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
port() { python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
# for a server that was just started: as long as it runs, up to 2 minutes (the first start of a new program is slow on macOS)
wait_port() { local end=$((SECONDS+120)); while [ $SECONDS -lt $end ] && kill -0 $! 2>/dev/null; do python3 -c "import socket,sys; socket.create_connection(('127.0.0.1',$1),timeout=1)" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
# the module tests: tests in the file, then all of it as one program, in all modes but the interpreter, which
# cannot give Fledge functions to C (http.start, jobs.every)
files=("$here"/net/ok/*.fdg)
# std/http.c and std/websocket.c carry the same block of sockets and threads (release builds paste both in one file)
block() { sed -n '/^\/\/ ---- sockets, threads and libraries/,/^#endif \/\/ FDG_NET_COMPAT/p' "$1"; }
[ -n "$(block "$here/../std/http.c")" ] && [ "$(block "$here/../std/http.c")" = "$(block "$here/../std/websocket.c")" ] ||
    { echo "FAIL the socket blocks of std/http.c and std/websocket.c differ"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
# Windows: a folder that native programs and Git Bash name the same way (C:/...), so that no path is translated
[ -n "$win" ] && dir=$(cygpath -m "$dir")
for f in "${files[@]}"; do
    if grep -q '^use \(sqlite\|zip\)$' "$f" && lib_missing "$("$fledge" test "$f" 2>&1)"; then
        echo "SKIP $f: no C library $lib"
        continue
    fi
    "$fledge" test "$f" > "$dir/log" 2>/dev/null || { echo "FAIL test $f: $(cat "$dir/log")"; bad=1; }
    python3 "$here/../tools/tests_to_main.py" "$f" "$dir/all.fdg"
    "$fledge" run "$dir/all.fdg" > "$dir/run" 2>/dev/null || { echo "FAIL run $f"; bad=1; }
    for mode in "" --release; do
        "$fledge" build $mode "$dir/all.fdg" -o "$dir/all" > /dev/null && "$dir/all" > "$dir/out" 2>/dev/null && cmp -s "$dir/run" "$dir/out" || { echo "FAIL build $mode $f"; bad=1; }
    done
done
"$fledge" run --interpret "$here/net/server.fdg" 0 2>&1 | grep -q 'cannot give a function value to C' || { echo "FAIL interpreter message"; bad=1; }
"$fledge" build "$here/net/server.fdg" -o "$dir/debug" > /dev/null || { echo "FAIL build"; exit 1; }
"$fledge" build --release "$here/net/server.fdg" -o "$dir/release" > /dev/null || { echo "FAIL build --release"; exit 1; }
for mode in run debug release; do
    p=$(port); p2=$(port)
    if [ $mode = run ]; then "$fledge" run "$here/net/server.fdg" $p $p2 2> "$dir/err" & else "$dir/$mode" $p $p2 2> "$dir/err" & fi
    pid=$!
    wait_port $p || { echo "FAIL $mode: server did not start"; bad=1; kill $pid; continue; }
    python3 "$here/net/check.py" $p || { echo "FAIL $mode"; bad=1; }
    # RFC 9112 framing, request smuggling, limits and timeouts; once is enough, the C code is the same
    [ $mode = release ] && { python3 "$here/net/conformance.py" $p $p2 || { echo "FAIL conformance"; bad=1; }; }
    grep -q '"code":"FDG1001".*"request":"GET /crash"' "$dir/err" || { echo "FAIL $mode: no error line for /crash: $(head -c 300 "$dir/err")"; bad=1; }
    grep -q '"code":"FDG1009"' "$dir/err" || { echo "FAIL $mode: no FDG1009 for /deep"; bad=1; }
    kill $pid; wait $pid 2>/dev/null; pid=
done
# the threads of servers: `main` may wait for a handler, and a thread that ends gives its memory back
for f in wait threads; do "$fledge" build --release "$here/net/$f.fdg" -o "$dir/$f" > "$dir/log" || { echo "FAIL build $f: $(cat "$dir/log")"; bad=1; }; done
python3 "$here/net/threads.py" "$dir/wait" "$dir/threads" || { echo "FAIL threads of servers"; bad=1; }
# the other side closes the connection while the program writes; below also with TLS
[ -n "$win" ] && echo "SKIP closed connections: Windows has no SIGPIPE" || {
    "$fledge" build --release "$here/net/peer.fdg" -o "$dir/peer" > "$dir/log" || { echo "FAIL build peer: $(cat "$dir/log")"; bad=1; }
    python3 "$here/net/peer.py" "$dir/peer" || { echo "FAIL closed connections"; bad=1; }
}
# clients that still send after the last answer, as an upload that got a 413
"$fledge" build --release "$here/net/late.fdg" -o "$dir/late" > "$dir/log" || { echo "FAIL build late: $(cat "$dir/log")"; bad=1; }
python3 "$here/net/late.py" "$dir/late" || { echo "FAIL late clients"; bad=1; }
# handlers that wait hold no thread
"$fledge" build --release "$here/net/waits.fdg" -o "$dir/waits" > "$dir/log" || { echo "FAIL build waits: $(cat "$dir/log")"; bad=1; }
python3 "$here/net/waits.py" "$dir/waits" || { echo "FAIL handlers that wait"; bad=1; }
# the client against answers the Fledge server does not give; also through libcurl, which takes requests through a
# proxy, and the module tests once more that way
"$fledge" build --release "$here/net/client.fdg" -o "$dir/client" > "$dir/log" || { echo "FAIL build client: $(cat "$dir/log")"; bad=1; }
python3 "$here/net/client.py" "$dir/client" || { echo "FAIL client"; bad=1; }
python3 "$here/net/client.py" "$dir/client" FLEDGE_HTTP_LIBCURL=1 || { echo "FAIL client through libcurl"; bad=1; }
FLEDGE_HTTP_LIBCURL=1 "$fledge" test "$here/net/ok/http_test.fdg" > "$dir/log" 2>/dev/null || { echo "FAIL http_test through libcurl: $(cat "$dir/log")"; bad=1; }
# websocket server against Node's WebSocket client, when Node 22 or newer is there
if command -v node > /dev/null && node -e 'process.exit(typeof WebSocket === "function" ? 0 : 1)'; then
    p=$(port)
    "$fledge" run "$here/net/ws_server.fdg" $p 2> "$dir/err" &
    pid=$!
    wait_port $p && [ "$(node "$here/net/ws_client.mjs" $p)" = ok ] || { echo "FAIL websocket with node: $(cat "$dir/err")"; bad=1; }
    kill $pid; wait $pid 2>/dev/null; pid=
else
    echo "SKIP websocket with node: no Node 22 or newer"
fi
# HTTPS and wss:// with a self-signed certificate, against curl, openssl s_client and the modules themselves
ossl=/opt/homebrew/opt/openssl@3/bin/openssl; [ -x $ossl ] || ossl=openssl
if ! "$ossl" version 2>/dev/null | grep -q '^OpenSSL [34]'; then
    echo "SKIP tls: no OpenSSL 3 or 4"
elif [ -n "$win" ] && "$fledge" run "$here/net/tls.fdg" serve 0 0 /no /no 2>&1 | grep -q 'OpenSSL 3 was not found'; then
    echo "SKIP tls: Git Bash has the program openssl, but matching OpenSSL DLLs are not on PATH"
else
    MSYS_NO_PATHCONV=1 "$ossl" req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$dir/key.pem" -out "$dir/cert.pem" -days 2 \
        -subj /CN=localhost -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" 2> /dev/null
    [ -n "$win" ] || python3 "$here/net/peer.py" "$dir/peer" "$dir/cert.pem" "$dir/key.pem" || { echo "FAIL closed connections with TLS"; bad=1; }
    python3 "$here/net/late.py" "$dir/late" "$dir/cert.pem" "$dir/key.pem" || { echo "FAIL late clients with TLS"; bad=1; }
    python3 "$here/net/waits.py" "$dir/waits" "$dir/cert.pem" "$dir/key.pem" || { echo "FAIL handlers that wait with TLS"; bad=1; }
    "$fledge" build --release "$here/net/tls.fdg" -o "$dir/tls" > /dev/null || { echo "FAIL build tls"; bad=1; }
    p=$(port); p2=$(port)
    "$dir/tls" serve $p $p2 "$dir/cert.pem" "$dir/key.pem" 2> "$dir/err" &
    pid=$!
    wait_port $p && wait_port $p2 || { echo "FAIL tls server did not start: $(cat "$dir/err")"; bad=1; }
    u=https://localhost:$p
    [ "$(curl -s --cacert "$dir/cert.pem" "$u/x?y=1")" = "tls GET /x?y=1 0" ] || { echo "FAIL curl https"; bad=1; }
    [ "$(curl -s --cacert "$dir/cert.pem" -d hello "$u/p")" = "tls POST /p 5" ] || { echo "FAIL curl https post"; bad=1; }
    # keep-alive: three requests, one connection
    [ "$(curl -s -v --cacert "$dir/cert.pem" "$u/1" "$u/2" "$u/3" 2>&1 | grep -c 'Re-using\|Reusing')" -ge 2 ] || { echo "FAIL https keep-alive"; bad=1; }
    curl -s -o /dev/null --cacert "$dir/cert.pem" "$u/" 2> /dev/null; curl -s "$u/" > /dev/null 2>&1 && { echo "FAIL https without the CA"; bad=1; }
    a=$("$ossl" s_client -connect 127.0.0.1:$p -alpn h2,http/1.1 < /dev/null 2>&1)
    echo "$a" | grep -q 'ALPN protocol: http/1.1' || { echo "FAIL ALPN: $(echo "$a" | grep -i alpn)"; bad=1; }
    echo "$a" | grep -q 'TLSv1.3' || { echo "FAIL not TLS 1.3"; bad=1; }
    "$ossl" s_client -connect 127.0.0.1:$p -tls1_2 < /dev/null 2>&1 | grep -q 'ECDHE' || { echo "FAIL TLS 1.2 with ECDHE"; bad=1; }
    "$ossl" s_client -connect 127.0.0.1:$p -tls1_1 < /dev/null > /dev/null 2>&1 && { echo "FAIL TLS 1.1 accepted"; bad=1; }
    "$ossl" s_client -connect 127.0.0.1:$p -tls1_2 -cipher AES128-SHA256 < /dev/null > /dev/null 2>&1 && { echo "FAIL a cipher without forward secrecy accepted"; bad=1; }
    # plain HTTP on the TLS port gets no answer, and the server goes on
    printf 'GET / HTTP/1.1\r\nHost: x\r\n\r\n' | nc -w 2 127.0.0.1 $p | grep -q HTTP && { echo "FAIL plain HTTP on TLS"; bad=1; }
    want=$'200 tls GET /a?b=1 0\ntls POST /p 1000000\nwss: hello\n1000005\nwss: by address'
    [ "$(SSL_CERT_FILE="$dir/cert.pem" "$fledge" run "$here/net/tls.fdg" client $p $p2 2>&1)" = "$want" ] || { echo "FAIL tls client: $(SSL_CERT_FILE="$dir/cert.pem" "$fledge" run "$here/net/tls.fdg" client $p $p2 2>&1)"; bad=1; }
    "$fledge" run "$here/net/tls.fdg" client $p $p2 2>&1 | grep -qi 'certificate' || { echo "FAIL an unknown certificate was trusted"; bad=1; }
    kill $pid; wait $pid 2>/dev/null; pid=
    # mail with STARTTLS and with smtps://, and the certificate is checked
    for mode in starttls smtps; do
        p=$(port)
        rm -rf "$dir/tmails"; mkdir -p "$dir/tmails"
        python3 "$here/net/smtp.py" $p "$dir/tmails" "$dir/cert.pem" "$dir/key.pem" $mode &
        pid=$!
        wait_port $p || { echo "FAIL smtp $mode server did not start"; bad=1; }
        scheme=smtp; [ $mode = smtps ] && scheme=smtps
        want=$'sent\nrefused\nlogin failed\nthe message has no recipient'
        got=$(SSL_CERT_FILE="$dir/cert.pem" "$fledge" run "$here/net/send_mail.fdg" $p $scheme 2>&1)
        [ "$got" = "$want" ] || { echo "FAIL mail $mode: $got"; bad=1; }
        head -1 "$dir/tmails/1.eml" 2>/dev/null | grep -qU '^TLS' || { echo "FAIL mail $mode not over TLS"; bad=1; }
        "$fledge" run "$here/net/send_mail.fdg" $p $scheme 2>&1 | grep -qi 'certificate' || { echo "FAIL mail $mode: an unknown certificate was trusted"; bad=1; }
        kill $pid; wait $pid 2>/dev/null; pid=
    done
fi
# mail to a local SMTP server
p=$(port)
mkdir -p "$dir/mails"
python3 "$here/net/smtp.py" $p "$dir/mails" &
pid=$!
wait_port $p || { echo "FAIL smtp server did not start"; bad=1; }
want=$'sent\nrefused\nlogin failed\nthe message has no recipient'
got=$("$fledge" run "$here/net/send_mail.fdg" $p 2>&1); [ "$got" = "$want" ] || { echo "FAIL mail run: $got"; bad=1; }
got=$("$fledge" build --release "$here/net/send_mail.fdg" -o "$dir/mail" 2>&1) && got=$("$dir/mail" $p 2>&1); [ "$got" = "$want" ] || { echo "FAIL mail release: $got"; bad=1; }
m="$dir/mails/1.eml"
# -U: grep on Windows would take the CR of each line away first
grep -qU 'RCPT <you@example.com>,<them@example.com>' "$m" && grep -qU 'Subject: =?UTF-8?B?R3LDvMOfZQ==?=' "$m" &&
    grep -qU '^\.\.dot line' "$m" && grep -qU $'^line one\r$' "$m" || { echo "FAIL mail text: $(cat "$m")"; bad=1; }
# names, long lines, many recipients: a server of its own, so that the files count from 1
kill $pid; wait $pid 2>/dev/null; pid=
p=$(port)
mkdir -p "$dir/forms"
python3 "$here/net/smtp.py" $p "$dir/forms" &
pid=$!
wait_port $p || { echo "FAIL smtp server did not start"; bad=1; }
no='write an address as a@example.com or Name <a@example.com>'
want=$'ok\nok\nok\nok\nthe message has a zero byte, which mail cannot carry\n'"$no"$'\n'"$no"
got=$("$fledge" run "$here/net/mail_forms.fdg" $p 2>&1); [ "$got" = "$want" ] || { echo "FAIL mail forms: $got"; bad=1; }
python3 "$here/net/mail_forms.py" "$dir"/forms/*.eml || bad=1
kill $pid; wait $pid 2>/dev/null; pid=
exit $bad
