#!/bin/bash
# The packages in packages/: format, lint, no capabilities, and their tests with run and the interpreter.
# An app that installs each from its folder in a git repository with all of packages/ (`fledge add URL --path
# packages/NAME`, as from the repository of Fledge) also compiles, so no file depends on where the package lies.
# Usage: tests/algorithms.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
root=$(pwd -P)
command -v git > /dev/null || { echo "SKIP algorithms: no git"; exit 0; }
dir=$(mktemp -d); dir=$(cd "$dir" && pwd -P)
command -v cygpath > /dev/null && dir=$(cygpath -m "$dir")
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_OFFLINE
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
file="file://$dir"; case $dir in /*) ;; *) file="file:///$dir" ;; esac
bad=0
fail() { echo "FAIL $*"; bad=1; }
# every file by itself, as many at once as there are cores
one() {
	out=$("$fledge" fmt --check "$1") || echo "FAIL $1: $out"
	out=$("$fledge" lint "$1") || echo "FAIL $1: $out"
	for mode in "" --interpret; do
		out=$("$fledge" test $mode "$1" 2>&1) || echo "FAIL $1 $mode: $out"
	done
}
export -f one; export fledge
cores=$(getconf _NPROCESSORS_ONLN 2> /dev/null || echo 2)
printf '%s\0' "$root"/packages/*/*.fdg | xargs -0 -n 1 -P "$cores" bash -c 'one "$1"' _ > "$dir/files"
[ -s "$dir/files" ] && { cat "$dir/files"; bad=1; }
mkdir -p "$dir/repo"; cp -R packages "$dir/repo/"
(cd "$dir/repo" && git init -q && git add -A && git commit -qm packages) || fail "git"
for p in packages/*/; do
	n=$(basename "$p")
	for f in fledge.toml README.md LICENSE "$n.fdg"; do [ -f "$p$f" ] || fail "$n has no $f"; done
	grep -qx 'capabilities = ""' "$p/fledge.toml" || fail "$n asks for capabilities"
	mkdir -p "$dir/app_$n"
	cd "$dir/app_$n" || exit 1
	printf '[package]\nname = "app"\nversion = "0.1.0"\n' > fledge.toml
	out=$("$fledge" add "$file/repo" --path "packages/$n" 2>&1) || fail "$n: fledge add --path: $out"
	grep -q "path = \"packages/$n\"" fledge.lock || fail "$n: fledge.lock has no path: $(cat fledge.lock)"
	uses=
	for f in "$root/$p"*.fdg; do
		m=$(basename "$f" .fdg)
		[ "$m" = "$n" ] && uses="use $n
$uses" || uses="${uses}use $n/$m
"
	done
	printf '%s\nfn main() {\n\tprint("ok")\n}\n' "$uses" > app.fdg
	out=$("$fledge" run app.fdg 2>&1); [ "$out" = ok ] || fail "$n as an installed package: $out"
	cd "$root" || exit 1
done
exit $bad
