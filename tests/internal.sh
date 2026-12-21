#!/bin/bash
# Who can use what: code in a folder `internal` is for the module or package that holds the folder (FDG0029), all
# other code is public, and a leading `_` in a name means nothing. The same in all modes, in packages, in tests, with
# hot reload, in what the compiler writes (json, snap, prop, reflect) and in outline.
# Usage: tests/internal.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_TOKEN FLEDGE_OFFLINE
dir=$(mktemp -d)
dir=$(cd "$dir" && pwd -P)
# Windows: native programs and Git Bash name a folder the same way (C:/...), as in tests/packages.sh
case $(uname -s) in MINGW* | MSYS*) dir=$(cygpath -m "$dir") ;; esac
watcher=
trap '[ -n "$watcher" ] && kill $watcher 2>/dev/null; touch "$dir/p/stop"; rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
mkdir -p "$dir/p" && cd "$dir/p" || exit 1

# modes FILE WANT: the same output everywhere
modes() {
    local out
    out=$("$fledge" run "$1" 2>&1); [ "$out" = "$2" ] || fail "run $1: $out"
    out=$("$fledge" run --interpret "$1" 2>&1); [ "$out" = "$2" ] || fail "run --interpret $1: $out"
    "$fledge" build "$1" -o "$dir/bin" > "$dir/log" 2>&1 && out=$("$dir/bin" 2>&1) && [ "$out" = "$2" ] || fail "build $1: $out $(cat "$dir/log")"
    "$fledge" build --release "$1" -o "$dir/bin" > "$dir/log" 2>&1 && out=$("$dir/bin" 2>&1) && [ "$out" = "$2" ] || fail "build --release $1: $out $(cat "$dir/log")"
}
# hidden FILE LINE WHOSE: FDG0029 is the only error, at line LINE, in every command
hidden() {
    local c out
    for c in check run "run --interpret" "build --release" test "test --interpret"; do
        out=$("$fledge" $c "$1" 2>&1) && fail "$c $1: accepted"
        [ "$(echo "$out" | grep -o '"code":"[A-Z0-9]*"' | sort | uniq -c | xargs)" = '1 code:FDG0029' ] || fail "$c $1: $out"
        case $out in *"only files of $3 can use this one"*'"at":"'"$2":*) ;; *) fail "$c $1: wanted $3, line $2: $out";; esac
    done
}

# --- names that begin with _ are names like any other
cat > under.fdg <<'FLEDGE'
const _MAX = 7
var _count = 1

enum _Kind { _Small, _Big(int) }

struct _Point {
	_x: int
	y: int
}

struct __Pair[A] {
	_a: A
}

fn _make(x: int) -> _Point {
	return _Point { _x: x, y: 2 }
}

fn _big(k: _Kind) -> int {
	return match k {
		_Small => 0
		_Big(n) => n
	}
}
FLEDGE
cat > names.fdg <<'FLEDGE'
use json
use under

struct Holder {
	_p: under._Point
	_list: [int]
}

fn main() {
	let p = under._make(5)
	p._x += under._MAX
	under._count += 1
	let q = under._Point { _x: p._x, y: 3 }
	print($"{q._x} {under._count} {under._big(_Big(4))} {under._big(under._Kind._Small)}")
	let h = Holder { _p: q, _list: [1, 2] }
	let text = json.write(h)
	print(text)
	let back = json.read(Holder, text)?
	print($"{back._p._x} {len(back._list)}")
	let pair = under.__Pair { _a: 2 }
	print(pair._a)
	for _ in 0..1 {
		let _unused = match q.y {
			3 => "three"
			_ => "other"
		}
		print(_unused)
	}
}
FLEDGE
modes names.fdg '12 2 4 0
{"_p":{"_x":12,"y":3},"_list":[1,2]}
12 2
2
three'
out=$("$fledge" outline under.fdg)
for n in _MAX _Kind _Big _Point _x __Pair _a _make _big; do case $out in *"$n"*) ;; *) fail "outline leaves out $n: $out";; esac; done
cat > unders.fdg <<'FLEDGE'
use prop
use under

test "snap" {
	snap("p", under._make(3))
	snap("k", under._Kind._Big(1))
	snap("pair", under.__Pair { _a: 2 })
}

test "prop" {
	let p = prop.any(under._Point)
	assert p._x == p._x
}
FLEDGE
"$fledge" test --update unders.fdg > out 2>&1 || fail "snap and prop: $(cat out)"
snap=$(grep -rhE '_x|_Big|_a' --include='*.snap*' . 2>/dev/null)
case $snap in *'_Point { _x: 3, y: 2 }'*'_Big(1)'*'__Pair { _a: 2 }'*) ;; *) fail "snap: $snap $(ls -R . | head -30)";; esac

# --- internal: for the module of the folder's name and the files beside and below
mkdir -p shapes/internal/deep shapes/round internal other/Internal shapes/internal/own/internal
cat > shapes.fdg <<'FLEDGE'
use json
use shapes/internal/area

// a public function may give a value of an internal type
fn square(x: int) -> area.Size {
	return area.make(x)
}

fn size(s: area.Size) -> int {
	return area.size(s)
}

fn read(text: str) -> area.Size! {
	return json.read(area.Size, text)
}
FLEDGE
cat > shapes/internal/area.fdg <<'FLEDGE'
use shapes/internal/deep/mul

struct Size {
	w: int
	h: int
}

fn make(x: int) -> Size {
	return Size { w: x, h: x }
}

fn size(s: Size) -> int {
	return mul.mul(s.w, s.h)
}

test "in internal" {
	assert size(make(3)) == 9
}
FLEDGE
printf 'fn mul(a: int, b: int) -> int {\n\treturn a*b\n}\n' > shapes/internal/deep/mul.fdg
printf 'use shapes/internal/area\nuse internal/all\n\nfn area_of(r: int) -> int {\n\treturn area.size(area.make(r))*all.three()\n}\n\ntest "beside" {\n\tassert area_of(1) == 3\n}\n' > shapes/round/circle.fdg
printf 'fn three() -> int {\n\treturn 3\n}\n' > internal/all.fdg
cp internal/all.fdg other/Internal/all.fdg
cp internal/all.fdg shapes/internal/own/internal/x.fdg
# outside, a value of an internal type can be kept, read, changed, stored and passed on; only its name is out of reach
cat > main.fdg <<'FLEDGE'
use internal/all
use json
use shapes
use shapes/round/circle

struct Keep[T] {
	x: T
}

fn main() {
	let s = shapes.square(4)
	s.h = 5
	let many = [s, shapes.read("{\"w\":2,\"h\":3}")?]
	let k = Keep { x: s }
	print($"{s.w} {shapes.size(s)} {shapes.size(many[1])} {shapes.size(k.x)} {all.three()} {circle.area_of(2)}")
	print(json.write(s))
}

test "outside" {
	snap("s", shapes.square(2))
}
FLEDGE
modes main.fdg '4 20 6 20 3 12
{"w":4,"h":5}'
# tests of all files run, also from a main file inside the folder or in the internal one
"$fledge" test --update main.fdg | grep -q '"passed":3,"failed":0' || fail "test main: $("$fledge" test main.fdg)"
"$fledge" test shapes/round/circle.fdg | grep -q '"passed":2,"failed":0' || fail "test circle: $("$fledge" test shapes/round/circle.fdg)"
"$fledge" test shapes/internal/area.fdg | grep -q '"passed":1,"failed":0' || fail "test area: $("$fledge" test shapes/internal/area.fdg)"
(cd shapes/internal && "$fledge" test area.fdg) | grep -q '"passed":1,"failed":0' || fail "test area from its folder"

# from outside: an error at the `use` line and no others, whatever the file uses of it
use_() { printf '%s\n\nfn main() {\n\tprint(%s)\n}\n' "$1" "$2" > "$3"; }
use_ 'use shapes/internal/area' 'area.size(area.make(2))' a.fdg
hidden a.fdg 1 '`shapes`'
use_ $'use json\nuse shapes/internal/deep/mul as m' 'm.mul(1, 2)' a.fdg
hidden a.fdg 2 '`shapes`'
# also without such a file: the error does not tell what there is
use_ 'use shapes/internal/aera' '1' a.fdg
hidden a.fdg 1 '`shapes`'
# a file system that ignores case finds shapes/internal by these names too
use_ 'use shapes/Internal/area' 'area.size(area.make(2))' a.fdg
hidden a.fdg 1 '`shapes`'
use_ 'use other/Internal/all' 'all.three()' a.fdg
hidden a.fdg 1 '`other`'
# the innermost folder counts: shapes/two.fdg does not reach the internal folder of an internal module
use_ 'use shapes/internal/own/internal/x' 'x.three()' shapes/two.fdg
hidden shapes/two.fdg 1 '`shapes/internal/own`'
# a neighbour whose name only begins the same is outside
mkdir -p shapes2 && use_ 'use shapes/internal/area' 'area.size(area.make(2))' shapes2/b.fdg
hidden shapes2/b.fdg 1 '`shapes`'
# in another file than the main one
printf 'use shapes/internal/area\n\nfn f() -> int {\n\treturn area.size(area.make(2))\n}\n' > other.fdg
use_ 'use other' 'other.f()' a.fdg
out=$("$fledge" check a.fdg)
case $out in *'"errors":[{"code":"FDG0029"'*'"file":"other.fdg","at":"1:'*) ;; *) fail "in other.fdg: $out";; esac
# the type has no name outside
printf 'use shapes\n\nfn f(s: Size) {\n}\n\nfn main() {\n}\n' > a.fdg
"$fledge" check a.fdg | grep -q FDG0005 || fail "the name of an internal type: $("$fledge" check a.fdg)"
# a `use` line in the style of another language becomes one of Fledge, and is then refused
printf 'import { make } from "./shapes/internal/area";\n\nfn main() {\n\tprint(1)\n}\n' > a.fdg
"$fledge" fix a.fdg > /dev/null
"$fledge" check a.fdg | grep -q FDG0029 || fail "import { } of an internal file: $(cat a.fdg; "$fledge" check a.fdg)"
# a folder or file that only contains the word is like any other
mkdir -p internals && cp internal/all.fdg internals/all.fdg && cp internal/all.fdg shapes/internal.fdg
use_ $'use internals/all\nuse shapes/internal' 'all.three() + internal.three()' a.fdg
[ "$("$fledge" run a.fdg 2>&1)" = 6 ] || fail "internals/ and internal.fdg: $("$fledge" run a.fdg 2>&1)"

# no message offers an internal name from outside: a forgotten `use`, outline --all
use_ 'use shapes' 'shapes.size(area.make(2))' a.fdg
out=$("$fledge" check a.fdg)
case $out in *internal*) fail "a forgotten use offers an internal file: $out";; *'"ok":false'*) ;; *) fail "accepted: $out";; esac
# but inside it does
printf 'use shapes\n\nfn f() -> int {\n\treturn area.size(shapes.square(2))\n}\n' > shapes/three.fdg
"$fledge" check shapes/three.fdg | grep -q 'write `use shapes/internal/area` at its top' || fail "a forgotten use inside: $("$fledge" check shapes/three.fdg)"
out=$("$fledge" outline --all main.fdg)
case $out in *'// file shapes/internal'*) fail "outline --all shows internal files of a module: $out";; *'// file internal/all.fdg'*) ;; *) fail "outline --all: $out";; esac
"$fledge" outline shapes/internal/area.fdg | grep -q 'fn make' || fail "outline of an internal file that is named"

# --- packages
if command -v git > /dev/null && command -v curl > /dev/null; then
    export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
    printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
    mkdir -p "$dir/geom/internal" "$dir/geom/flat/internal" "$dir/app/internal"
    cd "$dir/geom" || exit 1
    printf '[package]\nname = "geom"\nversion = "1.0.0"\n' > fledge.toml
    printf 'use internal/core\nuse flat/square\n\nfn one() -> int {\n\treturn core.one()*square.one()\n}\n' > geom.fdg
    printf 'fn one() -> int {\n\treturn 1\n}\n' | tee internal/core.fdg > flat/internal/x.fdg
    printf 'use flat/internal/x\nuse internal/core\n\nfn one() -> int {\n\treturn x.one()*core.one()\n}\n' > flat/square.fdg
    git init -q && git add -A && git commit -qm one && git tag v1.0.0
    cd "$dir/app" || exit 1
    printf 'fn one() -> int {\n\treturn 10\n}\n' > internal/core.fdg
    "$fledge" add "$dir/geom" > /dev/null || fail "fledge add"
    # each `internal/core` is the one of its own package
    printf 'use geom\nuse internal/core\n\nfn main() {\n\tprint(geom.one() + core.one())\n}\n' > main.fdg
    modes main.fdg 11
    use_ 'use geom/internal/core' 'core.one()' a.fdg
    hidden a.fdg 1 'the package `geom`'
    use_ 'use geom/flat/internal/x' 'x.one()' a.fdg
    hidden a.fdg 1 '`flat` in the package `geom`'
    "$fledge" vendor > /dev/null || fail "fledge vendor"
    hidden a.fdg 1 '`flat` in the package `geom`'
    use_ 'use deps/geom/internal/core' 'core.one()' a.fdg
    hidden a.fdg 1 '`deps/geom`'
    "$fledge" outline --all main.fdg | grep -q 'file .*geom.*internal' && fail "outline --all shows internal files of a package"
    # a package does not see the program: its missing file is missing
    cd "$dir/geom" && printf 'use internal/secret\n\nfn one() -> int {\n\treturn secret.one()\n}\n' > geom.fdg && git commit -qam two && git tag v1.0.1
    cd "$dir/app" && cp internal/core.fdg internal/secret.fdg && rm -rf deps && "$fledge" update > /dev/null || fail "fledge update"
    "$fledge" check main.fdg | grep -q '"code":"FDG0005","message":"the package `geom` has no file internal/secret.fdg' || fail "a package reaches into the program: $("$fledge" check main.fdg)"
else
    echo "SKIP internal.sh: packages (no git or curl)"
fi

# --- hot reload: an edit that reaches into internal is refused, the program runs on
cd "$dir/p" || exit 1
for flag in "" --interpret; do
    rm -f stop err state
    printf 'fn step() -> int {\n\treturn 1\n}\n' > lib.fdg
    printf 'use lib\nuse shapes\nuse time\n\nfn main() {\n\tvar n = shapes.size(shapes.square(1))\n\twhile !file_exists("stop") {\n\t\tn += lib.step()\n\t\twrite_file("state", $"{n}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
    "$fledge" watch --hot $flag w.fdg > /dev/null 2> err &
    watcher=$!
    for _ in $(seq 100); do [ -s state ] && break; sleep 0.1; done
    printf 'use shapes/internal/area\n\nfn step() -> int {\n\treturn area.size(area.make(1))\n}\n' > lib.fdg
    for _ in $(seq 100); do grep -q rejected err && break; sleep 0.1; done
    grep -q '{"hot":"rejected",.*"code":"FDG0029"' err || fail "hot reload $flag: $(cat err)"
    touch stop
    for _ in $(seq 50); do grep -q '"exit":0' err && break; sleep 0.1; done
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
done

[ $bad = 0 ] && echo "internal ok"
exit $bad
