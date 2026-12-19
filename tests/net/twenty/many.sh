#!/bin/bash
# many.sh FLEDGE ROUNDS ATONCE CONFORMANCE.py..: runs each check ROUNDS times, ATONCE at a time, each with its own server
f=$1; n=$2; k=$3; shift 3; d=$(mktemp -d); case "$(uname -s)" in MINGW* | MSYS*) d=$(cygpath -m "$d") ;; esac
"$f" build --release tests/net/server.fdg -o "$d/srv" > "$d/b" || { cat "$d/b"; exit 1; }
port() { python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
one() { local p q i s; p=$(port); q=$(port); "$d/srv" $p $q > /dev/null 2>&1 & s=$!
    for i in $(seq 100); do python3 -c "import socket; socket.create_connection(('127.0.0.1',$p),timeout=1)" 2> /dev/null && break; sleep 0.1; done
    python3 "$1" $p $q > "$2" 2>&1; echo "rc $?" >> "$2"; kill $s; wait $s 2> /dev/null; }
for c; do for ((r = 0; r < n; r += k)); do ps=(); for ((j = 0; j < k; j++)); do one "$c" "$d/o$r.$j" & ps+=($!); done; wait "${ps[@]}"; done
    echo "$c: $(cat "$d"/o* | grep -c '^rc 0') of $n passed"; cat "$d"/o* | grep FAIL | sort | uniq -c; rm -f "$d"/o*; done
