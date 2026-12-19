#!/bin/bash
# Checks arguments, standard input, exit codes and error reports in all modes.
# Usage: tests/io.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac # Windows: arguments are UTF-16, no /dev/full

cat > p.fdg <<'FLEDGE'
fn main() {
    let a = args()
    if len(a) == 0 {
        print("no args")
        return
    }
    let c = a[0]
    if c == "args" {
        for i in 1..len(a) {
            print(str(len(a[i])) + ":" + a[i])
        }
    } else if c == "input" {
        let s = read_input()
        print(str(len(s)) + ":" + s + ":" + str(read_input() == s))
    } else if c == "copy" {
        write_file(a[1], read_input())
        print(read_file(a[1]) == read_input())
    } else if c == "exit" {
        print("before")
        exit(int(a[1]))
        print("after")
    } else if c == "read" {
        print("before")
        print(read_file(a[1]))
    } else if c == "write" {
        write_file(a[1], "x")
    } else if c == "nul" {
        print(file_exists("a" + chr(0)))
    } else if c == "int" {
        print(int(a[1]))
    } else if c == "float" {
        print(f64(a[1]))
    }
}
FLEDGE

# check NAME WANTED-CODE WANTED-STDOUT WANTED-STDERR ARGS...   (stdin comes from the file `in`)
check() {
    local name=$1 code=$2 out=$3 err=$4; shift 4
    "${cmd[@]}" "$@" < in > out 2> err; local got=$?
    if [ $got != "$code" ] || [ "$(LC_ALL=C tr '\0' '@' < out)" != "$out" ] || [ "$(cat err)" != "$err" ]; then
        echo "FAIL [$mode] $name: exit code $got"; head -c 600 out err; bad=1
    fi
}
rt() { printf '{"ok":false,"runtime_error":{"code":"%s","message":"%s","at":"%s"}}' "$1" "$2" "$3"; }

"$fledge" build p.fdg -o fast > /dev/null && "$fledge" build --release p.fdg -o release > /dev/null || { echo "FAIL build"; exit 1; }
for mode in run interpret build release; do
    case $mode in run) cmd=("$fledge" run p.fdg);; interpret) cmd=("$fledge" run --interpret p.fdg);; build) cmd=(./fast);; *) cmd=(./release);; esac
    : > in
    check "no args" 0 "no args" ""
    check "args" 0 $'1:a\n0:\n3:b c\n6:--time\n9:--release\n2:-o\n6:--help\n2:--\n2:é' "" args a "" "b c" --time --release -o --help -- é
    [ -z "$win" ] && check "args bytes" 0 $'2:\xff\xfe' "" args $'\xff\xfe'
    check "empty input" 0 "0::true" "" input
    printf 'a\0b\n\xff' > in
    check "binary input" 0 $'5:a@b\n\xff:true' "" input
    head -c 3000000 /dev/urandom > in
    check "copy" 0 "true" "" copy big
    cmp -s in big || { echo "FAIL [$mode] copy differs"; bad=1; }
    printf 'xyz' | "${cmd[@]}" input > out; [ "$(cat out)" = "3:xyz:true" ] || { echo "FAIL [$mode] pipe"; bad=1; }
    "${cmd[@]}" input <&- > out; [ "$(cat out)" = "0::true" ] || { echo "FAIL [$mode] closed input"; bad=1; }
    [ -n "$win" ] || { "${cmd[@]}" input < . 2> err; [ $? = 101 ] && [ "$(cat err)" = "$(rt FDG1014 'cannot read standard input: Is a directory' 13)" ] || { echo "FAIL [$mode] directory as input"; bad=1; }; }
    : > in
    for c in "0 0" "3 3" "255 255" "256 255" "-1 255"; do
        check "exit ${c% *}" "${c#* }" "before" "" exit "${c% *}"
    done
    check "missing file" 101 "before" "$(rt FDG1014 'cannot read `no\"pe`: No such file or directory' 24)" read 'no"pe'
    check "read a directory" 101 "before" "$(rt FDG1014 'cannot read `.`: Is a directory' 24)" read .
    check "write a directory" 101 "" "$(rt FDG1014 'cannot write `.`: Is a directory' 26)" write .
    check "write no folder" 101 "" "$(rt FDG1014 'cannot write `no/x`: No such file or directory' 26)" write no/x
    [ -e /dev/full ] && [ -z "$win" ] || { [ -n "$fulltold" ] || echo "SKIP full disk: no /dev/full here"; fulltold=1; }
    [ -e /dev/full ] && [ -z "$win" ] && check "full disk" 101 "" "$(rt FDG1014 'cannot write `/dev/full`: No space left on device' 26)" write /dev/full  # no /dev/full on macOS
    check "NUL in path" 101 "" "$(rt FDG1014 'cannot check `a\u0000`: the path contains a NUL byte' 28)" nul
    [ -z "$win" ] && check "bad UTF-8 in path" 101 "before" "$(rt FDG1014 'cannot read `�é`: No such file or directory' 24)" read $'\xffé'
    check "bad int" 101 "" "$(rt FDG1015 '`12x` is not a valid int' 30)" int 12x
    check "empty int" 101 "" "$(rt FDG1015 '`` is not a valid int' 30)" int ""
    check "large int" 101 "" "$(rt FDG1015 '`9223372036854775808` is out of range for int' 30)" int 9223372036854775808
    check "bad float" 101 "" "$(rt FDG1015 '`nan` is not a valid f64' 32)" float nan
    check "large float" 101 "" "$(rt FDG1015 '`-1e999` is out of range for f64' 32)" float -1e999
    long=$(printf 'é%.0s' {1..2000})
    "${cmd[@]}" int "$long" 2> err; python3 -c 'import json; e=json.load(open("err"))["runtime_error"]; assert e["code"]=="FDG1015" and len(e["message"])<600' || { echo "FAIL [$mode] long text"; bad=1; }
    # a sparse file far larger than memory
    truncate -s 4T huge 2> /dev/null && check "huge file" 101 "before" "$(rt FDG1010 'out of memory' 24)" read huge
    rm -f huge
done

# compiler flags still work before the file name, and only there
for a in "--time run p.fdg args -o" "run --time p.fdg args -o"; do
    $fledge $a < /dev/null > out 2> err
    [ "$(cat out)" = "2:-o" ] && grep -q '^codegen: ' err || { echo "FAIL flags: $a"; bad=1; }
done
$fledge build p.fdg --release -o late > /dev/null && [ -x late ] || { echo "FAIL flags after the file in build"; bad=1; }

# exit inside a test fails that test only
cat > t.fdg <<'FLEDGE'
fn quit(n: int) {
    exit(n)
}
test "a" {
    quit(0)
}
test "b" {
    assert len(args()) == 0
}
test "c" {
    print(read_file("/nope"))
}
FLEDGE
want='{"ok":false,"passed":1,"failed":2,"tests":[{"name":"a","ok":false,"error":{"code":"FDG1016","message":"exit(0) was called inside a test","at":"2"}},{"name":"c","ok":false,"error":{"code":"FDG1014","message":"cannot read `/nope`: No such file or directory","at":"11"}}]}'
for i in "" --interpret; do
    got=$("$fledge" test $i t.fdg < /dev/null); code=$?
    [ "$got" = "$want" ] && [ $code = 1 ] || { echo "FAIL exit in a test $i: $code $got"; bad=1; }
done

[ $bad = 0 ] && echo "io: all checks passed"
exit $bad
