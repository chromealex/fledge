#!/bin/bash
# The oldest C compilers that README.md names build what `fledge build` gives them on a user's machine: every test of
# tests/ok as a debug and a release build, which must print what `fledge run` prints, and programs with the other
# standard modules. A newer compiler hides a builtin or flag that the old one does not have.
# Usage: tests/old_cc.sh [path to fledge]   OLD_CC="gcc-11 clang-14": the compilers; those not installed are skipped
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
[ "$(uname)" = Linux ] || { echo "SKIP old_cc: the old compilers come with Linux systems"; exit 0; }
export fledge dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
fail() { echo "FAIL $cc: $*"; touch "$dir/failed"; }
export -f fail
# one program: one SOURCE NAME RUN, with RUN=1 its output is compared
one() {
    local f=$1 n=$2 mode out
    for mode in "" --release; do
        "$fledge" build $mode "$f" -o "$dir/$n.$cc" > "$dir/$n.log" 2>&1 || { fail "build $mode $n: $(head -c 900 "$dir/$n.log")"; continue; }
        [ "$3" = 1 ] || continue
        "$dir/$n.$cc" > "$dir/$n.out" 2>&1 < /dev/null || fail "$n $mode ends with an error: $(tail -c 300 "$dir/$n.out")"
        cmp -s "$dir/$n.run" "$dir/$n.out" || fail "$n $mode prints something else than fledge run"
    done
    rm -f "$dir/$n.$cc"
}
export -f one
for f in tests/ok/*.fdg; do
    grep -q '^link \|extern fn' "$f" && continue # needs C files of its own
    n=$(basename "$f" .fdg)
    python3 tools/tests_to_main.py "$f" "$dir/$n.fdg"
    "$fledge" run "$dir/$n.fdg" > "$dir/$n.run" 2>&1 < /dev/null || { cc=run fail "$n"; continue; }
    echo "$dir/$n.fdg $n 1"
done > "$dir/list"
for f in tests/net/server.fdg tests/net/tls.fdg tests/net/ws_server.fdg tests/net/send_mail.fdg; do echo "$f $(basename "$f" .fdg) 0"; done >> "$dir/list"
# sqlite with http: the C of several modules in one file
if printf '#include <sqlite3.h>\nint main(void) { return 0; }\n' | cc -x c - -o "$dir/t" -lsqlite3 2> /dev/null; then
    python3 tools/tests_to_main.py tests/net/ok/sqlite_handler_test.fdg "$dir/sqlite_http.fdg"
    echo "$dir/sqlite_http.fdg sqlite_http 0" >> "$dir/list"
else
    echo "SKIP sqlite: no libsqlite3-dev"
fi
# crypto has instructions of the processor that an old compiler may not know
if printf '#include <sodium.h>\nint main(void) { return sodium_init(); }\n' | cc -x c - -o "$dir/t" -lsodium 2> /dev/null; then
    python3 tools/tests_to_main.py tests/data/crypto_test.fdg "$dir/crypto_test.fdg"
    "$fledge" run "$dir/crypto_test.fdg" > "$dir/crypto_test.run" 2>&1 < /dev/null || { cc=run fail crypto; }
    echo "$dir/crypto_test.fdg crypto_test 1" >> "$dir/list"
else
    echo "SKIP crypto: no libsodium-dev"
fi
[ "$(wc -l < "$dir/list")" -gt 60 ] || { cc=list fail "only $(wc -l < "$dir/list") programs"; }
for cc in ${OLD_CC:-gcc-11 clang-14}; do
    real=$(command -v "$cc") || { echo "SKIP $cc: not installed"; continue; }
    # a PATH on which this is the only compiler; its name says which of the two it is
    mkdir "$dir/bin"
    ln -s /usr/bin/* "$dir/bin/"
    rm -f "$dir"/bin/{cc,gcc,clang}
    ln -s "$real" "$dir/bin/cc"
    ln -s "$real" "$dir/bin/${cc%-*}"
    export cc
    PATH=$dir/bin FLEDGE_CACHE=$dir/cache xargs -P 4 -L 1 bash -c 'one "$@"' one < "$dir/list"
    rm -rf "$dir/bin" "$dir/cache"
    echo "$cc: $(wc -l < "$dir/list") programs"
done
[ ! -e "$dir/failed" ] && echo "old_cc: ok"
[ ! -e "$dir/failed" ]
