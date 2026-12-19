#!/bin/bash
# Checks programs of several files: all modes, runtime errors in other files, errors and fixes, outline.
# Usage: tests/modules.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

# all modes give the same output
cd "$here/modules/shop" || exit 1
[ "$("$fledge" check main.fdg)" = '{"ok":true}' ] || fail "check shop"
"$fledge" run main.fdg > "$dir/out" 2>&1; cmp "$dir/out" want.txt || fail "run shop"
"$fledge" run --interpret main.fdg > "$dir/out" 2>&1; cmp "$dir/out" want.txt || fail "run --interpret shop"
[ "$("$fledge" test --interpret main.fdg)" = "$("$fledge" test main.fdg)" ] || fail "test --interpret shop"
for mode in "" --release; do
    "$fledge" build $mode main.fdg -o "$dir/shop" > "$dir/log" && "$dir/shop" > "$dir/out" 2>&1
    cmp "$dir/out" want.txt || { fail "build $mode shop"; cat "$dir/log"; }
done
# tests of all files, with their names; also from another file and from a subfolder
# (--all: the passing ones too; the main file is not named)
want='{"ok":true,"passed":3,"failed":0,"tests":[{"name":"constants of other files","ok":true},{"name":"norm","file":"shapes.fdg","ok":true},{"name":"total","file":"data/store.fdg","ok":true}]}'
[ "$("$fledge" test --all main.fdg)" = "$want" ] || fail "test shop"
[ "$("$fledge" test main.fdg)" = '{"ok":true,"passed":3,"failed":0}' ] || fail "test shop, short"
"$fledge" test shapes.fdg | grep -q '"ok":true,"passed":3' || fail "test shapes"
(cd data && "$fledge" test --all store.fdg) | grep -q '"ok":true,"passed":3.*"file":"../shapes.fdg"' || fail "test store"
(cd data && "$fledge" test money.fdg) | grep -q '^{"ok":false,"passed":0,"failed":0,"errors":\[{"code":"FDG0031"' || fail "test money, which has no test"
[ "$("$fledge" run data/money.fdg)" = "1 coins" ] || fail "run money"
"$fledge" build main.fdg -o shapes.fdg | grep -q 'would overwrite shapes.fdg' || fail "overwrite"

# runtime errors name the file and its own line
cd "$here/modules/crash" || exit 1
"$fledge" build main.fdg -o "$dir/fast" > /dev/null && "$fledge" build --release main.fdg -o "$dir/release" > /dev/null || fail "build crash"
crash() {
    local want="{\"ok\":false,\"runtime_error\":{\"code\":\"$2\",$3}}"
    for cmd in "$fledge run main.fdg" "$fledge run --interpret main.fdg" "$dir/fast" "$dir/release"; do
        $cmd "$1" > "$dir/out" 2> "$dir/err"; local code=$?
        [ $code = 101 ] && [ "$(cat "$dir/err")" = "$want" ] || { fail "$cmd $1: exit code $code"; cat "$dir/err"; }
    done
}
crash index FDG1001 '"message":"index 3 is out of range for length 3","file":"deep/inner.fdg","at":"2"'
crash key FDG1011 '"message":"key \"\"line\":7\" is not in the map","file":"deep/inner.fdg","at":"5"'
crash assert FDG1008 '"message":"assertion failed","file":"deep/inner.fdg","at":"8","left":"a","right":"b"'
crash small FDG1017 '"message":"300 does not fit in u8","file":"deep/inner.fdg","at":"12"'
crash divide FDG1002 '"message":"division by zero","file":"other.fdg","at":"4"'
crash overflow FDG1017 '"message":"int overflow: the result does not fit in 32 bits; use long","file":"other.fdg","at":"7"'
crash number FDG1015 '"message":"`x` is not a valid int","file":"other.fdg","at":"10"'
crash slice FDG1006 '"message":"slice end 9 is out of range for length 3","file":"other.fdg","at":"13"'
crash here FDG1001 '"message":"index 3 is out of range for length 3","at":"14"'
"$fledge" test main.fdg > "$dir/out" && fail "crash passes"
"$fledge" test --interpret main.fdg > "$dir/out2"; cmp -s "$dir/out" "$dir/out2" || fail "test --interpret crash"
grep -qF '{"name":"fails in another file","ok":false,"error":{"code":"FDG1008","message":"assertion failed","file":"deep/inner.fdg","at":"8","left":"\"line\":7","right":"b"}},{"name":"fails here","file":"other.fdg","ok":false,"error":{"code":"FDG1008","message":"assertion failed","file":"other.fdg","at":"16","left":"2","right":"3"}}' "$dir/out" || { fail "test crash"; cat "$dir/out"; }

# all test programs as files of one program: equal names of types, functions and main do not mix
mkdir "$dir/all"; cp "$here"/ok/*.fdg "$dir/all"; cd "$dir/all" || exit 1
# Windows: no /tmp, and tests/ok_windows in place of POSIX-only files (as in tests/run.sh)
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) cp "$here"/ok_windows/*.fdg . && sed -i "s#/tmp/#$(cygpath -m "$dir")/#g" *.fdg ;; esac
names=$(basename -s .fdg *.fdg)
{ for n in $names; do echo "use $n"; done; echo "fn main() {"; for n in $names; do echo "    $n.main()"; done; echo "}"; } > everything.fdg
for n in $names; do "$fledge" run "$n.fdg"; done > "$dir/one" 2>&1
"$fledge" test everything.fdg | grep -q '"ok":true' || fail "test of all files"
"$fledge" run everything.fdg > "$dir/run" 2>&1; cmp -s "$dir/one" "$dir/run" || fail "run of all files: $(diff "$dir/one" "$dir/run" | head -6)"
"$fledge" run --interpret everything.fdg > "$dir/run" 2>&1; cmp "$dir/one" "$dir/run" || fail "run --interpret of all files"
"$fledge" build --release everything.fdg -o all > "$dir/log" && ./all > "$dir/out" 2>&1
cmp "$dir/one" "$dir/out" || { fail "release build of all files"; head -c 600 "$dir/log"; }

# errors and fixes, in a small folder
mkdir "$dir/e" "$dir/e/net"; cd "$dir/e" || exit 1
cat > shapes.fdg <<'FLEDGE'
const MAX = 10
enum Shape { Circle(f64), Dot }
struct Point { x: int, y: int }
fn area(s: Shape) -> f64 { return 1.0 }
fn find(x: int) -> int { return x }
fn _help() { }
FLEDGE
cat > net/http.fdg <<'FLEDGE'
struct Conn {
    _id: int
    url: str
}
enum Code { Dot, Other }
fn open(url: str) -> Conn { return Conn { _id: 1, url: url } }
FLEDGE
end=$'\nfn main() {\n}\n'
# fixed BEFORE AFTER
fixed() {
    printf '%s' "$1$end" > a.fdg; printf '%s' "$2$end" > b.fdg
    "$fledge" fix a.fdg > out || { fail "not fixed: $1"; cat out; return; }
    cmp -s a.fdg b.fdg || { fail "$1"; diff a.fdg b.fdg; }
}
# wrong PROGRAM CODE LINE TEXT: the only error is this one, without a fix
wrong() {
    printf '%s' "$1$end" > a.fdg
    "$fledge" check a.fdg > out && fail "accepted: $1"
    grep -qF "\"code\":\"$2\",\"message\":\"" out && grep -qF "\"at\":\"$3:" out && grep -qF -- "$4" out && ! grep -q '"fix"\|},{' out || { fail "$1"; cat out; }
}
use=$'use shapes\nfn f() {\n    print(shapes.area(Dot))\n}'
for habit in 'import shapes' 'use shapes;' 'mod shapes;' 'pub mod shapes;' '#include "shapes.h"' '#include "shapes.fdg"' 'use crate::shapes;' 'import "./shapes"' 'import * as shapes from "./shapes";' 'from . import shapes' 'use ./shapes' 'use shapes.fdg' 'from shapes import area' 'use shapes::area;' 'use shapes::{area, Shape};' 'import { area } from "./shapes";' 'use shape'; do
    fixed "$habit${use#use shapes}" "$use"
done
fixed $'from shapes import area\nfn f() {\n    print(area(Dot))\n}' "$use"
fixed $'use shapes\nfn f() {\n    print(shapes::area(shapes::Shape::Dot))\n}' $'use shapes\nfn f() {\n    print(shapes.area(shapes.Shape.Dot))\n}'
fixed $'fn f() {\n    print(shapes.area(Dot))\n}' "$use"
fixed $'use shapes as s\nfn f() {\n    print(shapes.area(Dot))\n}' $'use shapes as s\nfn f() {\n    print(s.area(Dot))\n}'
fixed $'fn f(s: shapes.Shape) {\n    print(s.area())\n}' $'use shapes\nfn f(s: shapes.Shape) {\n    print(shapes.area(s))\n}'
fixed $'use net::http;\nuse shapes\nuse shapes' $'use net/http\nuse shapes'
fixed 'import net.http as web' 'use net/http as web'
fixed 'from net import http' 'use net/http'
fixed $'#include <stdio.h>\nuse std::fs;\nuse shapes' 'use shapes'
fixed $'const A = 1\nuse shapes' $'use shapes\nconst A = 1'
fixed $'use shapes\nfn f(p: Point) -> shapes.Shap {\n    return Circle(1.0)\n}' $'use shapes\nfn f(p: shapes.Point) -> shapes.Shape {\n    return Circle(1.0)\n}'
# `find` would silently be the built-in
wrong 'from shapes import find' FDG0002 1 'write `use shapes`'
wrong 'use shapes::*;' FDG0002 1 'write `use shapes`'
wrong 'from shapes import nothing' FDG0002 1 'write `use shapes`'
wrong 'import physics' FDG0005 1 'there is no file physics.fdg; `use NAME` is for your own files'
fixed 'import math' 'use math'
wrong 'use circles' FDG0005 1 'there is no file circles.fdg'
wrong $'use circles\nfn f(c: circles.C) {\n    print(circles.area(c))\n}' FDG0005 1 'there is no file circles.fdg'
wrong $'use shapes\nuse net/shapes' FDG0004 2 'another file above is already called `shapes`'
wrong $'use shapes\nuse shapes as s' FDG0004 2 'shapes.fdg is already used above, as `shapes`'
wrong $'use shapes\nfn shapes() { }' FDG0004 2 '`shapes` is the name of a file here'
wrong $'use shapes\nfn f(shapes: int) { }' FDG0004 2 '`shapes` is the name of a file here'
printf '%s\n' $'use shapes\nfn f() {\n    shapes._help()\n}' > a.fdg
[ "$("$fledge" check a.fdg)" = '{"ok":true}' ] || fail "public underscore member"
printf '%s\n' $'use net/http\nfn f(c: http.Conn) {\n    print(c._id)\n}' > a.fdg
[ "$("$fledge" check a.fdg)" = '{"ok":true}' ] || fail "public underscore member"
printf '%s\n' $'use net/http\nfn f() {\n    let c = http.Conn { _id: 1, url: "" }\n}' > a.fdg
[ "$("$fledge" check a.fdg)" = '{"ok":true}' ] || fail "public underscore member"
wrong $'use shapes\nfn f() {\n    print(shapes.volume(3))\n}' FDG0005 3 '`fledge outline shapes.fdg` shows what there is'
wrong $'use shapes\nfn f() {\n    print(shapes)\n}' FDG0005 3 'write `shapes.` and the name of an item'
wrong $'use shapes\nfn f() {\n    shapes.MAX = 3\n}' FDG0007 3 '`shapes.MAX` is a constant'
wrong $'use shapes\nuse net/http\nfn f() {\n    let x = Dot\n}' FDG0005 4 'several enums have a variant `Dot`; write '
fixed $'use shapes\nfn f() {\n    let x: int = shapes.area(Dot)\n}' $'use shapes\nfn f() {\n    let x: int = int(shapes.area(Dot))\n}'
wrong $'use shapes\nfn f(s: shapes.Shape) {\n    match s {\n        Circle(_) => {}\n    }\n}' FDG0008 3 'does not cover: Dot'

# constants of files in a circle, an error in another file, one that cannot be parsed
printf 'use b\nconst X = b.Y + 1\nconst Z = 1\nfn main() { print(X) }\n' > a.fdg
printf 'use a\nconst Y = a.Z\n' > b.fdg
[ "$("$fledge" run a.fdg)" = 2 ] || fail "constants"
printf 'use a\nconst Y = a.X\n' > b.fdg
"$fledge" check a.fdg | grep -q 'the value of `b.Y` needs this constant' || "$fledge" check a.fdg | grep -q 'the value of `a.X` needs this constant' || fail "constants in a circle"
printf 'use a\n\nconst Y: int = "a"\nfn f(n: usize) { }\n' > b.fdg
"$fledge" check a.fdg | grep -qF '"file":"a.fdg","errors":[{"code":"FDG0006","message":"`Y` must be int, found str","file":"b.fdg","at":"3:16-' || fail "error in b"
printf 'const Y = 1\nfn f(n: usize) { }\n' > b.fdg
[ "$("$fledge" fix a.fdg)" = '{"ok":true,"fixed":1,"changed":["b.fdg"]}' ] && grep -q 'n: long' b.fdg || fail "fix in b"
printf 'use b\nfn main() { print(b.Y) }\nfn g() -> int { return "" }\n' > a.fdg; printf 'const Y = \n' > b.fdg
"$fledge" check a.fdg | grep -q '"errors":\[{"code":"FDG0002","message":"expected a value[^}]*"file":"b.fdg"[^}]*}\]' || fail "syntax error in b"
printf 'use c\nfn main() {\n    print(c.x(1))\n}\n' > a.fdg; printf 'use nofile\nfn x(n: int) -> int { return n }\n' > c.fdg
"$fledge" check a.fdg | grep -q '"errors":\[{"code":"FDG0005","message":"there is no file nofile.fdg[^}]*"file":"c.fdg","at":"1:' || fail "missing file in c"

# outline
cd "$here/modules/shop" || exit 1
cat > "$dir/want" <<'FLEDGE'
// Areas and points.
use data/store
const _extra = 5
// at most this many, from another file that uses this one
const MAX = store.LIMIT+_extra
// a point in meters
struct Point {
	x: int  // to the right
	y: int
}
enum Shape { Circle(f64), Square(f64), Dot }
enum Kind { Small, Big }
// area of a shape,
// in square meters
fn area(s: Shape) -> f64
fn norm(p: Point) -> int
fn _sq(x: int) -> int
FLEDGE
"$fledge" outline shapes.fdg | cmp - "$dir/want" || fail "outline"
"$fledge" outline data/store.fdg data/money.fdg > "$dir/out"
grep -q '^// file data/money.fdg$' "$dir/out" && grep -qF 'struct Store { count: int, _items: {str: int} }' "$dir/out" || { fail "outline of two files"; cat "$dir/out"; }
[ "$("$fledge" outline --all main.fdg | grep -c '^// file')" = 4 ] || fail "outline --all"
cat > "$dir/e/o.fdg" <<'FLEDGE'
fn f(
    a: int,
    m: {str: [int]},
) -> {str: int} {
    return {}
}
struct _Hidden { a: int }
enum E {
    A(int, {str: int})
    B
}
fn _g() { }
fn unfinished(a: int) -> [int] {
FLEDGE
[ "$("$fledge" outline "$dir/e/o.fdg")" = $'fn f(a: int, m: {str: [int]}) -> {str: int}\nstruct _Hidden { a: int }\nenum E { A(int, {str: int}), B }\nfn _g()\nfn unfinished(a: int) -> [int]' ] || fail "outline of an unfinished file"
calls() { [ "$("$fledge" outline --calls "$1" main.fdg)" = "$2" ] || { fail "calls $1"; "$fledge" outline --calls "$1" main.fdg; }; }
calls shapes.MAX '{"ok":true,"name":"shapes.MAX","defined":{"file":"shapes.fdg","line":6,"text":"const MAX = store.LIMIT+_extra"},"uses":[{"file":"main.fdg","line":6,"text":"const DOUBLE = shapes.MAX*2"},{"file":"main.fdg","line":55,"text":"shapes.MAX => print(\"max\")"}]}'
calls scale '{"ok":true,"name":"scale","defined":{"file":"main.fdg","line":22,"text":"fn scale(n: int) -> int {"},"uses":[{"file":"data/store.fdg","line":24,"text":"return main.scale(sum)/money.RATE"}]}'
calls less '{"ok":true,"name":"data/money.less","defined":{"file":"data/money.fdg","line":8,"text":"fn less(a: int, b: int) -> bool {"},"uses":[{"file":"main.fdg","line":63,"text":"sort_by(prices, cash.less)"}]}'
calls shapes.are '{"ok":false,"errors":[{"code":"FDG0005","message":"no function, type or constant `shapes.are` in this program; did you mean `shapes.area`?"}]}'
[ $bad = 0 ] && echo "module tests passed"
exit $bad
