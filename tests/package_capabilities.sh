#!/bin/bash
# Capabilities of packages (spec/packages.md): code of a package that uses the network, files, other programs, C and so
# on without naming it in `capabilities` of its fledge.toml does not compile (FDG0028), however it gets there; the
# program's own code is not affected. Local repositories only. Usage: tests/package_capabilities.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
command -v git > /dev/null || { echo "SKIP package_capabilities: no git"; exit 0; }
win=; case $(uname -s) in MINGW* | MSYS*) win=1 ;; esac
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
dir=$(cd "$tmp" && pwd -P); [ -n "$win" ] && dir=$(cygpath -m "$dir")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_TOKEN FLEDGE_OFFLINE
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
bad=0
fail() { echo "FAIL $*"; bad=1; }

# package $1 with capabilities $2, more lines of fledge.toml $3, its file from stdin; other files are there before
pkg() {
    mkdir -p "$dir/src/$1"; cat > "$dir/src/$1/$1.fdg"
    { printf '[package]\nname = "%s"\nversion = "1.0.0"\n' "$1"; [ -n "$2" ] && printf 'capabilities = "%s"\n' "$2"; printf '%s' "$3"; } > "$dir/src/$1/fledge.toml"
    (cd "$dir/src/$1" && { [ -d .git ] || git init -q; } && git add -A && git commit -q --allow-empty -m x && git tag -f v1.0.0 > /dev/null)
}
# a new program that uses package $1; its main file from stdin, or one that only has the `use` line
app() {
    rm -rf "$dir/app"; mkdir -p "$dir/app"; cd "$dir/app" || exit 1
    out=$("$fledge" add "$dir/src/$1" 2>&1) || fail "add $1: $out"
    if [ -t 0 ] || [ -n "$2" ]; then printf 'use %s\n\nfn main() {\n\tprint(1)\n}\n' "$1" > main.fdg; else cat > main.fdg; fi
}
# $1: name of the case; $2: the capability that is missing; $3: what the message names. The package from stdin.
needs() {
    pkg p "" ""; app p only; out=$("$fledge" check main.fdg 2>&1)
    case $out in *'"code":"FDG0028"'*"package \`p\`"*"$3"*"needs \`$2\`"*"capabilities = \\\"$2\\\""*) ;; *) fail "$1: wanted FDG0028 with $3 and $2: $out" ;; esac
    pkg p "$2" "" < "$dir/keep"; app p only; out=$("$fledge" check main.fdg 2>&1)
    case $out in *'"ok":true'*) ;; *) fail "$1, declared: $out" ;; esac
}
try() { cat > "$dir/keep"; needs "$@" < "$dir/keep"; }

try "a built-in" read "read_file" <<'E'
fn f() -> str {
	return read_file("x")
}
E
try "a standard function" read "fs.list" <<'E'
use fs

fn f() -> int {
	return len(fs.list(".")??[])
}
E
try "write" write "write_file" <<'E'
fn f() {
	write_file("x", "y")
}
E
try "network" net "http.get" <<'E'
use http

fn f() -> int {
	if let r = http.get("https://example.invalid/") {
		return r.status
	}
	return 0
}
E
try "another program" process "process.run" <<'E'
use process

fn f() -> int {
	if let o = process.run("ls", []) {
		return o.code
	}
	return 0
}
E
try "environment" env "process.env" <<'E'
use process

fn f() -> str {
	return process.env("HOME")??""
}
E
# the same without the `use` line, which standard modules don't need: the check looks at what the code calls
try "a standard function without use" read "fs.list" <<'E'
fn f() -> int {
	return len(fs.list(".")??[])
}
E
try "network without use" net "http.get" <<'E'
fn f() -> int {
	if let r = http.get("https://example.invalid/") {
		return r.status
	}
	return 0
}
E
try "another program without use" process "process.run" <<'E'
fn f() -> int {
	if let o = process.run("ls", []) {
		return o.code
	}
	return 0
}
E
try "environment without use, as a value" env "process.env" <<'E'
fn g(get: fn(str) -> str?) -> str {
	return get("HOME")??""
}

fn f() -> str {
	return g(process.env)
}
E
try "an extern fn" ffi "extern fn" <<'E'
extern fn getpid() -> i32

fn f() -> int {
	return int(getpid())
}
E
try "a library" ffi "link" <<'E'
link "z"

fn f() -> int {
	return 1
}
E
try "module c" ffi "c." <<'E'
use c

fn f() {
	let p = c.alloc(16)
	c.free(p)
}
E
try "another name for a module" read "fs.list" <<'E'
use fs as helper

fn f() -> int {
	return len(helper.list(".")??[])
}
E
try "a standard function as a value" read "fs.list" <<'E'
use fs

fn f() -> int {
	let g = fs.list
	return len(g(".")??[])
}
E
try "a built-in in a closure" read "read_file" <<'E'
fn f() -> fn(str) -> str {
	return p => read_file(p)
}
E
try "a global" read "read_file" <<'E'
let text = read_file("x")

fn f() -> str {
	return text
}
E
try "a generic function" read "read_file" <<'E'
fn f[T: eq](x: T) -> str {
	return read_file("x")+str(x)
}

fn g() -> str {
	return f(1)
}
E
try "a test" read "read_file" <<'E'
fn f() -> int {
	return 1
}

test "reads" {
	assert len(read_file("x"))>0
}
E
try "a function nothing calls" process "process.shell" <<'E'
use process

fn f() -> int {
	return 1
}

fn unused() {
	if let o = process.shell("true") {
		print(o.out)
	}
}
E

# no capability needed: the list of things that a program with `allow none` may do as well
pkg p "" "" <<'E'
use json
use time

struct P {
	x: int
}

fn f() -> str {
	return json.write(P { x: len(args()) })+str(time.now())
}
E
app p only; case $("$fledge" check main.fdg) in *'"ok":true'*) ;; *) fail "a package that needs nothing: $("$fledge" check main.fdg)" ;; esac

# a file of the package other than its first one; every command; place and text of the error
echo 'fn f() -> int {
	return 1
}' > "$dir/x"
mkdir -p "$dir/src/p/more"; printf 'fn r() -> str {\n\treturn read_file("x")\n}\n' > "$dir/src/p/more/io.fdg"
pkg p "net" "" < "$dir/x"
app p <<'E'
use p
use p/more/io

fn main() {
	print(p.f())
	write_file("y", "the program itself may")
}

test "one" {
	assert p.f()==1
}
E
for c in check run test build "build --release" "run --interpret"; do
    out=$("$fledge" $c main.fdg 2>&1) && fail "$c takes a package with an undeclared capability"
    case $out in *'"code":"FDG0028"'*'more/io.fdg'*'"at":"2:'*) ;; *) fail "$c: $out" ;; esac
    case $out in *'capabilities = \"net, read\"'*) ;; *) fail "$c: the line to write: $out" ;; esac
done
[ -e y ] && fail "a program that does not compile ran"
sums() { find "$FLEDGE_HOME" "$dir/src" -name '*.fdg' -exec cksum {} + -o -name fledge.toml -exec cksum {} +; }
b=$(sums); "$fledge" fix main.fdg > /dev/null 2>&1; [ "$(sums)" = "$b" ] || fail "fledge fix changed a package"
grep -q 'allow' main.fdg && fail "fledge fix wrote an allow line: $(cat main.fdg)"
rm -rf "$dir/src/p/more"

# who declares: the package whose code makes the call, not the one that calls it
pkg low "" "" <<'E'
fn r() -> int {
	return len(read_file("main.fdg"))
}
E
pkg high "" $'\n[dependencies]\nlow = { git = "'"$dir/src/low"$'", version = "1.0.0" }\n' <<'E'
use low

fn r() -> int {
	return low.r()
}
E
app high only; out=$("$fledge" check main.fdg)
case $out in *"package \`high\`"*) fail "the caller is blamed: $out" ;; *FDG0028*"package \`low\`"*) ;; *) fail "nested: $out" ;; esac
pkg low "read" "" <<'E'
fn r() -> int {
	return len(read_file("main.fdg"))
}
E
app high <<'E'
use high

fn main() {
	print(high.r()>0)
}
E
case $out in *'"new_capabilities":["low: read"]'*'"all_capabilities":["read: low"]'*) ;; *) fail "add does not show what comes with it: $out" ;; esac
[ "$("$fledge" run main.fdg)" = true ] || fail "nested, declared: $("$fledge" run main.fdg)"
grep -q '^capabilities = "read"' fledge.lock || fail "the lock does not say it: $(cat fledge.lock)"

# a function that the program gives to a package counts where it is written: in the program
pkg each "" "" <<'E'
fn twice(f: fn(str) -> str, x: str) -> str {
	return f(f(x))
}
E
app each <<'E'
use each
use fs

fn main() {
	write_file("a", "b")
	write_file("b", "end")
	print(each.twice(p => read_file(p), "a"))
	let f = fs.list
	print(each.twice(p => str(len(f(".")??[])>0), "a"))
}
E
[ "$("$fledge" run main.fdg)" = "end
true" ] || fail "a function of the program: $("$fledge" run main.fdg)"

# `fs` is read and write; names are checked; values are not taken
pkg p "fs" "" <<'E'
fn f() {
	write_file("x", read_file("y"))
}
E
app p only; case $("$fledge" check main.fdg) in *'"ok":true'*) ;; *) fail "fs: $("$fledge" check main.fdg)" ;; esac
for c in network net:example.com all 'read; write'; do
    pkg p "$c" "" < "$dir/x"; rm -rf "$dir/app"; mkdir -p "$dir/app"; cd "$dir/app" || exit 1
    out=$("$fledge" add "$dir/src/p" 2>&1) && fail "capability '$c' was taken"; case $out in *FDG0027*"is no capability name"*) ;; *) fail "capability '$c': $out" ;; esac
done

# an index or a lock that hides a capability
pkg p "net, process" "" < "$dir/x"
e=$("$fledge" hash "$dir/src/p@v1.0.0" | sed 's/.*"entry":\({.*}\)}$/\1/'); mkdir -p "$dir/idx/packages"
index() { printf '{"name":"p","versions":[%s]}' "$1" > "$dir/idx/packages/p.json"; rm -rf "$dir/app"; mkdir -p "$dir/app"; cd "$dir/app" || exit 1; }
file="file://$dir/idx/"; [ -n "$win" ] && file="file:///$dir/idx/"
index "$e"; out=$(FLEDGE_INDEX=$file "$fledge" add p 2>&1) || fail "add from an index: $out"
sed -i.b 's/^capabilities = .*/capabilities = "net"/' fledge.lock
out=$(FLEDGE_INDEX=$file "$fledge" fetch 2>&1) && fail "a lock that hides a capability"; case $out in *FDG0027*"declares the capabilities net, process"*) ;; *) fail "lock: $out" ;; esac
index "$(printf '%s' "$e" | sed 's/"capabilities":\[[^]]*\]/"capabilities":["net"]/')"
out=$(FLEDGE_INDEX=$file "$fledge" add p 2>&1) && fail "an index that hides a capability"; case $out in *FDG0027*"declares the capabilities net, process"*) ;; *) fail "index: $out" ;; esac

# the author learns it before the users do
pkg p "" "" <<'E'
fn f() -> str {
	return read_file("x")
}
E
cd "$dir/src/p" || exit 1
out=$("$fledge" publish --dry-run 2>&1) && fail "publish --dry-run takes an undeclared capability"; case $out in *FDG0028*read_file*) ;; *) fail "publish: $out" ;; esac

# a program with `allow` still says itself what its packages may do
pkg p "read" "" <<'E'
fn f() -> bool {
	return file_exists("x")
}
E
app p <<'E'
use p

allow net

fn main() {
	print(p.f())
}
E
case $("$fledge" check main.fdg) in *FDG0018*) ;; *) fail "allow: $("$fledge" check main.fdg)" ;; esac

[ $bad = 0 ] && echo "package capabilities: all passed"
exit $bad
