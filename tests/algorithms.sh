#!/bin/bash
# The packages in packages/: format, lint, no capabilities, and their tests with run, the interpreter and --release.
# An app that installs each from a git repository also compiles, so no file depends on where the package lies.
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
for p in packages/*/; do
	n=$(basename "$p")
	for f in fledge.toml README.md LICENSE "$n.fdg"; do [ -f "$p$f" ] || fail "$n has no $f"; done
	grep -qx 'capabilities = ""' "$p/fledge.toml" || fail "$n asks for capabilities"
	mkdir -p "$dir/src/$n" "$dir/app_$n"
	cp -R "$p." "$dir/src/$n/"
	(cd "$dir/src/$n" && git init -q && git add -A && git commit -qm "$n" && git tag "v$(sed -n 's/^version = "\(.*\)"/\1/p' fledge.toml)") || fail "$n: git"
	cd "$dir/app_$n" || exit 1
	printf '[package]\nname = "app"\nversion = "0.1.0"\n' > fledge.toml
	out=$("$fledge" add "$file/src/$n" 2>&1) || fail "$n: fledge add: $out"
	uses=
	for f in "$root/$p"*.fdg; do
		m=$(basename "$f" .fdg)
		out=$("$fledge" fmt --check "$f") || fail "$f: $out"
		out=$("$fledge" lint "$f") || fail "$f: $out"
		case $out in '{"ok":true}' | *'"warnings":[]'*) ;; *) fail "$f: $out" ;; esac
		for mode in "" --interpret --release; do
			out=$("$fledge" test $mode "$f" 2>&1) || fail "$f $mode: $out"
		done
		[ "$m" = "$n" ] && uses="use $n
$uses" || uses="${uses}use $n/$m
"
	done
	printf '%s\nfn main() {\n\tprint("ok")\n}\n' "$uses" > app.fdg
	out=$("$fledge" run app.fdg 2>&1); [ "$out" = ok ] || fail "$n as an installed package: $out"
	cd "$root" || exit 1
done
exit $bad
