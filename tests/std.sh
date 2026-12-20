#!/bin/bash
# Errors of the standard modules that only the compiler finds. Their other tests are tests/ok/std_*.fdg.
# Usage: tests/std.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
src=$(realpath "$(dirname "$0")/..")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cd "$dir" || exit 1

# json.read and json.write of types they cannot handle are compile errors
cat > bad.fdg <<'X'
use json
struct P {
    _x: int
}
enum E { A(int), B }
struct Q {
    e: E
}
fn main() {
    let q = json.read(P, "{{}}")?
    let w = json.write(Q { e: B })
}
X
out=$("$fledge" check bad.fdg)
[ "$out" = '{"ok":true}' ] || fail "a field _x, and enums with values (spec/modules/reflect.md): $out"
printf 'use json\nfn main() {\n    let z = json.read(5, "")\n}\n' > bad.fdg
"$fledge" check bad.fdg | grep -qF 'the first argument of `json.read` is a type' || fail "not a type"
# a file json.fdg of the program is no standard module: no json.read there
printf 'fn write(x: int) -> str {\n    return "mine"\n}\n' > json.fdg
printf 'use json\nfn main() {\n    print(json.write(1))\n}\n' > mine.fdg
[ "$("$fledge" run mine.fdg)" = mine ] || fail "own json.fdg"

# time.monotonic never goes back. CLOCK_MONOTONIC of macOS does when the system corrects the wall clock, which is too
# rare for the reads below to find it. So the modules have no clock of their own besides tn_monotonic of src/runtime.c
out=$(grep -nE 'CLOCK_MONOTONIC|CLOCK_UPTIME_RAW|QueryPerformanceCounter|GetTickCount64|mach_absolute_time' "$src"/std/*.c)
[ -z "$out" ] || fail "a clock besides tn_monotonic: $out"
cat > back.fdg <<'X'
use time
fn main() {
    var last = time.monotonic()
    var back = 0
    var worst: long = 0
    for _ in 0..50_000_000 {
        let t = time.monotonic()
        if t < last {
            back += 1
            worst = max(worst, last - t)
        }
        last = t
    }
    print($"{back} steps back, {worst} ns at most")
}
X
out=$("$fledge" run back.fdg | tr -d '\r')
[ "$out" = "0 steps back, 0 ns at most" ] || fail "time.monotonic: $out"

# cli.parse prints the help, or the error to stderr, and exits
printf 'use cli\nfn main() {\n    let o = cli.options("t", "about")\n    cli.arg(o, "x", "")\n    print(cli.parse(o).values["x"])\n}\n' > c.fdg
"$fledge" build c.fdg -o c > /dev/null || fail "build cli"
[ "$(./c a)" = a ] || fail "cli arg"
./c --help > out 2> err; [ $? = 0 ] && grep -q '^about$' out && [ ! -s err ] || fail "cli help"
./c > out 2> err; [ $? = 2 ] && [ ! -s out ] && grep -q '^t: missing X$' err || fail "cli error"

# config: errors name the file, or the line of the TOML text
printf 'use config\nstruct S {\n    port: int\n    name: str\n}\nfn main() {\n    if let s = config.read(S, args()[0]) {\n        print(s.name)\n    } else e {\n        print(e)\n    }\n}\n' > cfg.fdg
printf 'port = 1\n' > a.toml; printf 'PORT=x\nNAME=n\n' > .env; printf 'port = \n' > bad.toml; printf 'x' > a.ini
want() { out=$("$fledge" run cfg.fdg "$1"); [ "$out" = "$2" ] || fail "config $1: $out"; }
want a.toml 'config a.toml: missing field `name` of S'
want .env 'config .env: `x` is not an int'
want bad.toml 'config bad.toml: toml: expected a value at line 1'
want a.ini 'config a.ini: config reads *.toml and .env files, not a.ini'
want none.toml 'config none.toml: no file none.toml'
exit $bad
