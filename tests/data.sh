#!/bin/bash
# Tests of the standard modules on system C libraries (sqlite, postgres, zip, crypto): tests/data/*_test.fdg,
# through test, run, run --interpret, build and build --release, like tests/ok. A file whose library is not installed is skipped
# with a message, so machines without libsqlite3, libpq, libzip or libsodium still pass.
# Usage: tests/data.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
. tests/lib/skip.sh
fledge=$(realpath "${1:-target/release/fledge}")
tmp=$(mktemp -d)
bad=0
fail() { echo "FAIL $*"; bad=1; }
# A PostgreSQL server of our own, without root: initdb into a temporary folder, a Unix socket there, a free port.
# How to reach it goes to a file of this run (tests/data/postgres_test.fdg reads /tmp/fledge-postgres-url, which is
# changed to it below): with one shared file, two runs at once would both use the server of the last one to start.
pgbin=$(dirname "$(command -v pg_ctl 2>/dev/null || ls /opt/homebrew/opt/postgresql@*/bin/pg_ctl /usr/local/opt/postgresql@*/bin/pg_ctl /usr/lib/postgresql/*/bin/pg_ctl 2>/dev/null | tail -1)" 2>/dev/null)
pgdir=$(mktemp -d /tmp/fdgpg.XXXXXX)
url_file=$pgdir/url
stop_pg() { [ -f "$pgdir/data/postmaster.pid" ] && LC_ALL=C "$pgbin/pg_ctl" -D "$pgdir/data" -m immediate stop >/dev/null 2>&1; rm -rf "$pgdir"; }
trap 'stop_pg; rm -rf "$tmp"' EXIT
if [ ! -x "$pgbin/initdb" ]; then
    echo "SKIP tests/data/postgres_test.fdg: no PostgreSQL server programs (initdb, pg_ctl)"
elif [ "$(id -u)" = 0 ]; then
    echo "SKIP tests/data/postgres_test.fdg: running as root, which the PostgreSQL server refuses"
else
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
    # Windows: pg_ctl starts the server through cmd, which keeps the quotes of '' and has no Unix socket here: TCP on 127.0.0.1
    # also TCP on 127.0.0.1: tests/data/postgres_threads.fdg connects to localhost, whose name it looks up
    opts="-p $port -k $pgdir -c listen_addresses=127.0.0.1" host=$pgdir
    case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) opts="-p $port -c listen_addresses=127.0.0.1" host=127.0.0.1 ;; esac
    if LC_ALL=C "$pgbin/initdb" -D "$pgdir/data" -A trust -U fledge -E UTF8 --no-locale >"$pgdir/initdb.log" 2>&1 &&
       LC_ALL=C "$pgbin/pg_ctl" -D "$pgdir/data" -o "$opts" -l "$pgdir/log" -w start >/dev/null 2>&1; then
        echo "host=$host port=$port user=fledge dbname=postgres" > "$url_file"
        echo "postgres: a test server in $pgdir, port $port"
    else
        fail "the PostgreSQL server did not start: $(tail -3 "$pgdir/initdb.log"; tail -3 "$pgdir/log" 2>&1)"
    fi
fi
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
for f in tests/data/*_test.fdg; do
    if grep -q '"/tmp/fledge-postgres-url"' "$f"; then # the server of this run
        mkdir -p "$tmp/pg"
        sed "s#\"/tmp/fledge-postgres-url\"#\"$(cygpath -m "$url_file" 2>/dev/null || echo "$url_file")\"#" "$f" > "$tmp/pg/${f##*/}"
        f=$tmp/pg/${f##*/}
    fi
    if [ -n "$win" ] && grep -q '"/tmp/' "$f"; then # Windows has no /tmp: the same tests with a folder that exists
        mkdir -p "$tmp/w"
        sed "s#\"/tmp/#\"$(cygpath -m "$tmp/w")/#g" "$f" > "$tmp/w/${f##*/}"
        f=$tmp/w/${f##*/}
    fi
    out=$("$fledge" test "$f" 2>&1)
    if lib_missing "$out"; then
        echo "SKIP $f: no C library $lib"
        continue
    fi
    grep -q '"ok":true' <<<"$out" || { fail "test $f: $out"; continue; }
    python3 tools/tests_to_main.py "$f" "$tmp/all.fdg"
    "$fledge" run "$tmp/all.fdg" >"$tmp/run" 2>&1 || fail "run $f: $(cat "$tmp/run")"
    "$fledge" run --interpret "$tmp/all.fdg" >"$tmp/interp" 2>&1 || fail "run --interpret $f: $(cat "$tmp/interp")"
    cmp -s "$tmp/run" "$tmp/interp" || fail "run --interpret $f: output differs from run"
    for mode in "" --release; do
        if "$fledge" build $mode "$tmp/all.fdg" -o "$tmp/all" >"$tmp/log" 2>&1; then
            "$tmp/all" >"$tmp/out" 2>&1 || fail "build $mode $f: $(cat "$tmp/out")"
            cmp -s "$tmp/run" "$tmp/out" || fail "build $mode $f: output differs from run"
        else
            fail "build $mode $f: $(head -c 600 "$tmp/log")"
        fi
    done
done
# http handler threads sharing a postgres Db (compiled modes only: the interpreter cannot give a handler to C)
if [ -f "$url_file" ]; then
    export FLEDGE_TEST_DNS_DELAY_MS=2500 # std/postgres.c: names of servers are looked up this slowly
    out=$("$fledge" run tests/data/postgres_threads.fdg "$url_file" 2>&1)
    [ "$out" = true ] || fail "run tests/data/postgres_threads.fdg: $out"
    for mode in "" --release; do
        if "$fledge" build $mode tests/data/postgres_threads.fdg -o "$tmp/threads" >"$tmp/log" 2>&1; then
            out=$("$tmp/threads" "$url_file" 2>&1)
            [ "$out" = true ] || fail "build $mode tests/data/postgres_threads.fdg: $out"
        else
            fail "build $mode tests/data/postgres_threads.fdg: $(head -c 600 "$tmp/log")"
        fi
    done
    # transactions of requests; some of them stop with a runtime error, which the server writes to stderr
    for mode in "" --release; do
        if "$fledge" build $mode tests/data/postgres_transactions.fdg -o "$tmp/transactions" >"$tmp/log" 2>&1; then
            out=$("$tmp/transactions" "$url_file" 2>"$tmp/log")
            [ "$out" = true ] || {
                fail "build $mode tests/data/postgres_transactions.fdg: $out $(tail -c 600 "$tmp/log")"
                # Windows once refused a connection for want of buffers or ports: who had them?
                [ -n "$win" ] && netstat -ano | awk '$1=="TCP"{c[$4" of pid "$5]++} $1=="UDP"{c["UDP of pid "$4]++} END{for(s in c) print c[s], s}' | sort -rn | head -8
            }
        else
            fail "build $mode tests/data/postgres_transactions.fdg: $(head -c 600 "$tmp/log")"
        fi
    done
fi
exit $bad
