#!/bin/bash
# `impl shapes.Shape for T`: an interface of another file or of a package (spec/interfaces.md), in all modes; types of
# one name in several files; `internal/`; what fmt, outline, query, impact and verify say; errors of wrong names.
# Usage: tests/iface_files.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_TOKEN FLEDGE_OFFLINE
dir=$(mktemp -d)
dir=$(cd "$dir" && pwd -P)
# Windows: native programs and Git Bash name a folder the same way (C:/...), as in tests/packages.sh
case $(uname -s) in MINGW* | MSYS*) dir=$(cygpath -m "$dir") ;; esac
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
mkdir -p "$dir/p/internal" "$dir/p/lib/internal" && cd "$dir/p" || exit 1

# modes FILE WANT: the same output everywhere
modes() {
    local out m
    for m in "run" "run --interpret"; do
        out=$("$fledge" $m "$1" 2>&1); [ "$out" = "$2" ] || fail "$m $1: $out"
    done
    for m in "build" "build --release"; do
        "$fledge" $m "$1" -o "$dir/bin" > "$dir/log" 2>&1 && out=$("$dir/bin" 2>&1) && [ "$out" = "$2" ] || fail "$m $1: $out $(cat "$dir/log")"
    done
}
# has TEXT PART WHAT
has() { case $1 in *"$2"*) ;; *) fail "$3: no $2 in: $1" ;; esac; }

cat > shapes.fdg <<'FLEDGE'
interface Shape {
	fn area(s: Self) -> f64
	fn name(s: Self) -> str {
		return "shape"
	}
}

interface Sum {
	fn +(a: Self, b: Self) -> Self
}

struct Item {
	n: int
}

impl Shape for Item {
	fn area(d: Item) -> f64 {
		return f64(d.n)
	}
}

fn total[T: Shape](items: [T]) -> f64 {
	return sum(items, x => area(x))
}
FLEDGE
cat > round.fdg <<'FLEDGE'
use shapes

struct Item {
	r: f64
}

impl shapes.Shape for Item {
	fn area(c: Item) -> f64 {
		return c.r*2.0
	}
	fn name(c: Item) -> str {
		return "round"
	}
}
FLEDGE
# three types called Item; the one beside the interface keeps its name in a match
cat > main.fdg <<'FLEDGE'
use round
use shapes as sh

struct Item {
	w: f64
}

fn +(a: Item, b: Item) -> Item {
	return Item { w: a.w+b.w }
}

impl sh.Sum for Item {
}

impl sh.Shape for Item {
	fn area(x: Self) -> f64 {
		return x.w
	}
}

impl sh.Shape for int {
	fn area(x: int) -> f64 {
		return f64(x)
	}
}

fn twice[T: sh.Shape+sh.Sum](x: T) -> f64 {
	return sh.area(x+x)
}

fn kind(s: sh.Shape) -> str {
	return match s {
		main_Item(x) => $"main {x.w}"
		round_Item(x) => $"round {x.r}"
		Item(x) => $"own {x.n}"
		_ => "other"
	}
}

fn run() -> str {
	let all: [sh.Shape] = [Item { w: 1.5 }, round.Item { r: 2.0 }, sh.Item { n: 3 }, 7]
	let parts = map(all, s => $"{kind(s)} {sh.name(s)} {sh.area(s)}")
	return $"{join(parts, ", ")}; {sh.total(all)} {sh.total([1, 2])} {twice(Item { w: 4.0 })}"
}

fn main() {
	print(run())
}

test "dynamic" {
	assert ends_with(run(), "15.5 3.0 8.0")
}

test "static" {
	assert sh.area(round.Item { r: 1.0 })==2.0
}
FLEDGE
modes main.fdg 'main 1.5 shape 1.5, round 2.0 round 4.0, own 3 shape 3.0, other shape 7.0; 15.5 3.0 8.0'
for m in "test" "test --interpret"; do has "$("$fledge" $m main.fdg)" '"ok":true,"passed":2' "$m"; done

# --- tools
for f in *.fdg; do cp "$f" "$dir/before"; "$fledge" fmt "$f" > /dev/null; cmp -s "$f" "$dir/before" || fail "fmt changed $f: $(diff "$dir/before" "$f")"; done
has "$("$fledge" outline main.fdg)" 'impl sh.Shape for Item' outline
has "$("$fledge" api main.fdg)" '"impl sh.Shape for int"' api
has "$("$fledge" query uses Shape main.fdg)" '"text":"impl shapes.Shape for Item {"' "query uses"
has "$("$fledge" query uses Shape main.fdg)" '"text":"impl sh.Shape for int {"' "query uses, another name"
has "$("$fledge" query uses Shape main.fdg)" '"text":"fn twice[T: sh.Shape+sh.Sum](x: T) -> f64 {"' "query uses, a constraint"
has "$("$fledge" query tests round.fdg:9 main.fdg)" '"tests":[{"name":"static","file":"main.fdg","at":"54"},{"name":"dynamic","file":"main.fdg","at":"50"}]' "query tests"
has "$("$fledge" impact main.fdg:22 main.fdg)" '"name":"dynamic"' impact
has "$("$fledge" verify --changed main.fdg:22 main.fdg)" '"selected":1,"of":2,"passed":1' "verify --changed"

# --- wrong names: wrong LINE CODE MESSAGE [FIXED]
wrong() {
    printf 'use shapes\n\nstruct P {\n\tx: int\n}\n\n%b' "$1" > a.fdg
    local out; out=$("$fledge" check a.fdg) && fail "accepted: $1"
    has "$out" "\"code\":\"$2\",\"message\":\"$3" "$1"
    [ -z "$4" ] || has "$out" "\"replace_with\":\"$4\"" "$1"
}
body=' {\n\tfn area(p: P) -> f64 {\n\t\treturn 1.0\n\t}\n}\n'
wrong "impl shapes.Shap for P$body" FDG0005 'unknown interface `shapes.Shap`; did you mean `shapes.Shape`?' shapes.Shape
wrong "impl shapes.Item for P$body" FDG0005 'unknown interface `shapes.Item`'
wrong "impl nofile.Shape for P$body" FDG0005 'unknown name `nofile`; for `Shape` of nofile.fdg add `use nofile` at the top'
wrong 'fn f[T: nofile.Shape](x: T) {\n}\n' FDG0005 'unknown name `nofile`'
wrong "impl Shape for P$body" FDG0005 'unknown interface `Shape`'
wrong "impl shapes.Shape$body" FDG0002 'there are no methods'
wrong "impl 5 for P$body" FDG0002 'expected'
wrong 'interface shapes.Q {\n\tfn q(s: Self) -> int\n}\n' FDG0002 'expected an interface name, found `shapes.Q`, a name of another file'
wrong "impl shapes.Shape for P {\n}\n" FDG0016 '`impl shapes.Shape for P` lacks fn area(s: P) -> f64'
wrong 'impl shapes.Shape for shapes.Item {\n\tfn area(p: Self) -> f64 {\n\t\treturn 1.0\n\t}\n}\n' FDG0004 '`shapes.Shape` is already implemented for shapes.Item'

# --- internal/: an interface there is for its own module only
printf 'interface Secret {\n\tfn key(s: Self) -> int\n}\n' | tee internal/own.fdg > lib/internal/x.fdg
printf 'use internal/own\n\nstruct P {\n\tx: int\n}\n\nimpl own.Secret for P {\n\tfn key(p: P) -> int {\n\t\treturn p.x\n\t}\n}\n\nfn main() {\n\tprint(own.key(P { x: 5 }))\n}\n' > a.fdg
modes a.fdg 5
sed 's#use internal/own#use lib/internal/x as own#' a.fdg > b.fdg
out=$("$fledge" check b.fdg) && fail "an interface in lib/internal is accepted"
has "$out" '"code":"FDG0029"' internal

# --- an interface of a package
if command -v git > /dev/null && command -v curl > /dev/null; then
    export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
    printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
    mkdir -p "$dir/geom/internal" "$dir/app" && cd "$dir/geom" || exit 1
    printf '[package]\nname = "geom"\nversion = "1.0.0"\n' > fledge.toml
    cp "$dir/p/shapes.fdg" geom.fdg
    printf 'interface Secret {\n\tfn key(s: Self) -> int\n}\n' > internal/x.fdg
    git init -q && git add -A && git commit -qm one && git tag v1.0.0
    cd "$dir/app" || exit 1
    "$fledge" add "$dir/geom" > /dev/null || fail "fledge add"
    printf 'use geom\n\nstruct Item {\n\tw: f64\n}\n\nimpl geom.Shape for Item {\n\tfn area(x: Item) -> f64 {\n\t\treturn x.w\n\t}\n}\n\nfn main() {\n\tlet all: [geom.Shape] = [Item { w: 1.5 }, geom.Item { n: 2 }]\n\tprint(geom.total(all))\n}\n' > main.fdg
    modes main.fdg 3.5
    sed -e 's#^use geom#use geom/internal/x as geom#' main.fdg > b.fdg
    out=$("$fledge" check b.fdg) && fail "an interface in internal/ of a package is accepted"
    has "$out" '"code":"FDG0029"' "internal of a package"
else
    echo "SKIP iface_files.sh: packages (no git or curl)"
fi
# a function that returns Self inside another type than `?` works through generics only, and says so on a value
cat > "$dir/self_arr.fdg" <<'FLEDGE'
interface Twice {
	fn twice(a: Self) -> [Self]
}
struct One {
	n: int
}
impl Twice for One {
	fn twice(a: One) -> [One] = [a, a]
}
fn main() {
	let t: Twice = One { n: 1 }
	print(len(twice(t)))
}
FLEDGE
has "$("$fledge" check "$dir/self_arr.fdg")" 'returns Self inside another type, which a Twice value cannot give' "[Self] on a value"
[ $bad = 0 ] && echo "iface_files: all passed"
exit $bad
