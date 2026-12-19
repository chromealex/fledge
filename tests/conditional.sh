#!/bin/bash
# Conditional compilation (spec/conditional.md): --feature, --target-os and the errors, in all four modes.
# Usage: tests/conditional.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > p.fdg <<'FLEDGE'
const LEVEL = feature("verbose")

if feature("gpu") {
	fn backend() -> str {
		return "gpu"
	}
} else {
	fn backend() -> str {
		return "cpu"
	}
}

if target.os == "ios" {
	fn device() -> str {
		return "phone"
	}
} else {
	fn device() -> str {
		return "desk"
	}
}

fn main() {
	var s = backend() + " " + device()
	if LEVEL {
		s += " verbose"
	}
	if feature("trace") && feature("gpu") {
		s += " trace"
	}
	print(s)
}
FLEDGE
# every mode gives the same answer for the same flags
check() {
	local want=$1
	shift
	[ "$("$fledge" run "$@" p.fdg)" = "$want" ] || fail "run $*: $("$fledge" run "$@" p.fdg)"
	[ "$("$fledge" run --interpret "$@" p.fdg)" = "$want" ] || fail "interpret $*"
	for mode in "" --release; do
		"$fledge" build $mode "$@" p.fdg -o p >/dev/null || fail "build $mode $*"
		[ "$(./p)" = "$want" ] || fail "build $mode $*: $(./p)"
	done
}
check "cpu desk"
check "gpu desk" --feature gpu
check "gpu desk verbose trace" --feature gpu,verbose --feature trace
check "cpu phone" --target-os ios
# flags after the file belong to the program
[ "$("$fledge" p.fdg --feature gpu)" = "cpu desk" ] || fail "flags after the file"

# a feature in a test
cat > t.fdg <<'FLEDGE'
test "on" {
	assert feature("x")
}
FLEDGE
"$fledge" test t.fdg >/dev/null && fail "test without the feature passed"
"$fledge" test --feature x t.fdg >/dev/null || fail "test --feature x"
"$fledge" test --interpret --feature x t.fdg >/dev/null || fail "test --interpret --feature x"

# errors: each FDG0021
err() {
	printf '%s\n' "$2" > e.fdg
	out=$("$fledge" check e.fdg)
	grep -q '"FDG0021","message":"'"$1" <<<"$out" || fail "error for: $2: $out"
}
err "there is no .target.system" $'if target.system == "ios" {\n\tfn f() {}\n}\nfn main() {}'
err "there is no .target.cpu" $'fn main() {\n\tprint(target.cpu)\n}'
err "a top-level .if. can use only" $'const N = 3\nif N > 2 {\n\tfn f() {}\n}\nfn main() {}'
err "feature takes a name in quotes" $'fn main() {\n\tprint(feature(1))\n}'
# a wrong condition of literals only is an error, not a crash of the checker
for c in 'false == 0' '"a" == 1' 'true+1 > 2' '-"a" == 1' '!1' '"a"'; do
	printf 'fn main() {\n\tif %s {\n\t\tprint(1)\n\t}\n}\n' "$c" > e.fdg
	out=$("$fledge" check e.fdg 2>&1)
	grep -q '^{"ok":false.*"FDG0006"' <<<"$out" || fail "error for the condition $c: $out"
done
# a local named target hides it
cat > l.fdg <<'FLEDGE'
struct T {
	os: str
}
fn main() {
	let target = T { os: "mine" }
	print(target.os)
}
FLEDGE
[ "$("$fledge" run l.fdg)" = "mine" ] || fail "a local named target"
[ $bad = 0 ] && echo "conditional: ok"
exit $bad
