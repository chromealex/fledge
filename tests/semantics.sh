#!/bin/bash
# The exact rules of spec/numbers.md, spec/values.md and spec/concurrency.md: each program of tests/semantics prints
# the text of its .out file, byte for byte, in every mode (run, the bytecode VM, the closure interpreter, build,
# build --release) and with 1 and 8 threads. The .out files are the same on every system, so a system that computes
# another bit fails too. errors.fdg runs once per case of errors.cases: the error code and line are compared.
# Usage: tests/semantics.sh [path to fledge] [--update]   (--update writes the .out files from `run --interpret`)
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/semantics" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
# runs program $2 (with arguments) in mode $1; the programs of build and release are made by `make`
make() {
    "$fledge" build "$1" -o "$dir/build" >"$dir/log" 2>&1 || fail "build $1: $(head -c 600 "$dir/log")"
    "$fledge" build --release "$1" -o "$dir/release" >"$dir/log" 2>&1 || fail "build --release $1: $(head -c 600 "$dir/log")"
}
go() {
    local mode=$1 f=$2; shift 2
    case $mode in
        run) "$fledge" run "$f" "$@" ;;
        vm) "$fledge" run --interpret "$f" "$@" ;;
        tree) FLEDGE_TREE=1 "$fledge" run --interpret "$f" "$@" ;;
        *) "$dir/$mode" "$@" ;;
    esac 2>&1 | tr -d '\r'
}
# one line per case: its name, then what it printed or the code and line of its error
cases() {
    for c in $(cat "$here/errors.cases"); do
        printf '%s: ' "$c"
        go "$1" "$here/errors.fdg" "$c" | sed -E 's/.*"code":"(FDG[0-9]+)".*"(at|line)":"?([0-9]+).*/\1 line \3/' | head -1
    done
}
modes="run vm tree build release"
[ "$2" = --update ] && modes=
for f in "$here"/*.fdg; do
    name=${f##*/}; name=${name%.fdg}
    show() { if [ "$name" = errors ]; then cases "$1"; else go "$1" "$f"; fi; }
    [ -n "$modes" ] || { show vm >"$here/$name.out"; continue; }
    make "$f"
    for mode in $modes; do
        for threads in 1 8; do
            FLEDGE_THREADS=$threads show "$mode" >"$dir/out"
            tr -d '\r' <"$here/$name.out" | cmp -s - "$dir/out" ||
                fail "$name, $mode, $threads threads (- wanted, + got): $(tr -d '\r' <"$here/$name.out" | diff -U0 - "$dir/out" | grep '^[-+][^-+]' | awk '{ n[substr($0, 1, 1)]++ } n[substr($0, 1, 1)] <= 4')"
        done
    done
done
# An implicit shared fill must be diagnosed even when the element type
# only becomes known at a generic call. Both choices belong in the message.
for value in row table item maybe 'make()' 'items[0]' 'repeat(row)'; do
    expr="array(2, $value)"
    [ "$value" = 'repeat(row)' ] && expr=$value
    cat > "$dir/shared.fdg" <<FDG
struct Item { n: int }
fn make() -> [int] { return [1] }
fn repeat[T](x: T) -> [T] { return array(2, x) }
fn main() {
    let row = [1]
    let table = {"key": 1}
    let item = Item { n: 1 }
    let maybe: [int]? = row
    let items = [row]
    print(len($expr))
}
FDG
    out=$("$fledge" check "$dir/shared.fdg" 2>&1) && fail "accepted shared fill of $value"
    case "$out" in
        *FDG0032*"map(range("* ) ;;
        *) fail "shared fill of $value: $out" ;;
    esac
    if [ "$value" = row ]; then
        case "$out" in *'copy(row)'*) ;; *) fail "missing copy of row: $out" ;; esac
    fi
done
[ $bad = 0 ] && echo "semantics: all passed"
exit $bad
