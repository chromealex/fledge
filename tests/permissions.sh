#!/bin/bash
# Capabilities (EXPERIMENTAL, spec/permissions.md): `allow` lines, --allow, FDG0018 at compile time, FDG1027 at run
# time, in all four modes (run, run --interpret, build, build --release), with attempts to get around them:
# `..`, links, links that lead nowhere, redirects, file:// URLs, extern fn, link, use c, process.
# Local only: the net and llm cases talk to servers on 127.0.0.1. Usage: tests/permissions.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL ANTHROPIC_API_KEY OPENAI_API_KEY LLM_MODEL
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac

# ---- compile time ----
# check FILE [--allow LIST]: prints the codes of the errors
codes() { "$fledge" check "$@" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(" ".join(e["code"] for e in d.get("errors", [])) or "ok")'; }
want_codes() { # NAME WANT FILE [ARGS]
    local name=$1 want=$2; shift 2
    local got; got=$(codes "$@")
    [ "$got" = "$want" ] || fail "$name: want $want, got $got: $("$fledge" check "$@" | head -c 600)"
}
cat > legacy.fdg <<'EOF'
use fs
use process
fn main() {
	print(read_file("legacy.fdg") != "")
	print(len(fs.list(".") ?? []) > 0)
}
EOF
want_codes "no allow line: everything, as before" ok legacy.fdg
want_codes "--allow none limits a program without allow lines" "FDG0018 FDG0018" legacy.fdg --allow none
want_codes "--allow read covers both" ok legacy.fdg --allow read
want_codes "--allow all" ok legacy.fdg --allow all
cat > undeclared.fdg <<'EOF'
use fs
use process
use http
use llm
use c
allow read:./data
extern fn system(cmd: str) -> int
link "m"
fn main() {
	print(read_file("data/a.txt"))
	write_file("data/b.txt", "x")
	let r = process.shell("cat /etc/passwd")
	print(process.env("HOME") ?? "")
	let f = fs.remove
	let g = http.get("http://example.com")
	let a = llm.ask("hi")
}
fn peek(p: ptr) -> [u8] {
	return c.bytes(p, 4)
}
EOF
want_codes "every undeclared use" "FDG0018 FDG0018 FDG0018 FDG0018 FDG0018 FDG0018 FDG0018 FDG0018 FDG0018" undeclared.fdg
cp undeclared.fdg fixed.fdg
"$fledge" fix fixed.fdg > /dev/null
grep -q '^allow read:./data, ffi, write, process, env, net, llm$' fixed.fdg || fail "fix adds to the allow line: $(grep '^allow' fixed.fdg)"
want_codes "after fix" ok fixed.fdg
cp legacy.fdg migrate.fdg
"$fledge" fix --allow none migrate.fdg > /dev/null
[ "$(sed -n 3p migrate.fdg)" = "allow read" ] || fail "fix --allow none writes the allow line: $(head -4 migrate.fdg)"
want_codes "migrated" ok migrate.fdg
printf 'use sqlite\nallow env\nfn main() {\n\tlet db = sqlite.open(":memory:")\n}\n' > mem.fdg
want_codes "an in-memory database needs no fs" ok mem.fdg
printf 'use sqlite\nallow env\nfn main() {\n\tlet db = sqlite.open("x.db")\n}\n' > file_db.fdg
want_codes "a database file needs fs" FDG0018 file_db.fdg
printf 'allow nett\nfn main() {\n}\n' > typo.fdg
"$fledge" check typo.fdg | grep -q 'did you mean `net`' || fail "a misspelt capability: $("$fledge" check typo.fdg)"
printf 'allow net,\nfn main() {\n}\n' > comma.fdg
want_codes "a missing capability after a comma" FDG0002 comma.fdg
printf 'allow process:x\nfn main() {\n}\n' > arg.fdg
want_codes "process takes no value" FDG0002 arg.fdg
printf 'fn main() {\n}\nallow net\n' > low.fdg
want_codes "allow below the items" FDG0002 low.fdg
printf 'use lib\nfn main() {\n\tlib.f()\n}\n' > two.fdg
printf 'allow net\nfn f() {\n}\n' > lib.fdg
want_codes "allow in another file" FDG0002 two.fdg
printf 'allow ffi\nextern fn strlen(s: str) -> long\nfn main() {\n\tprint(strlen("abc") == 3)\n}\n' > ffi.fdg
want_codes "ffi declared" ok ffi.fdg
"$fledge" run ffi.fdg --allow none | grep -q true || fail "arguments after the file are the program's"

lib=$(dirname "$fledge")/libfledge.a
# Windows: native programs and Git Bash name a folder the same way (C:/...), so that no argument is translated
[ -n "$win" ] && { dir=$(cygpath -m "$dir"); here=$(cygpath -m "$here"); lib=$(cygpath -m "$lib"); export MSYS2_ARG_CONV_EXCL='*'; }
# link TARGET NAME: a symbolic link. Windows makes them for administrators or in developer mode only; tests/permissions_paths.sh
# tries junctions, which every user can make. Without links `links` is empty.
links=1
link() {
    rm -f "$2"
    if [ -z "$win" ]; then ln -s "$1" "$2"; return; fi
    local kind=; [ -d "$(dirname "$2")/$1" ] && kind=/D
    cmd /d /c mklink $kind "${2//\//\\}" "${1//\//\\}" > /dev/null 2>&1
}
# out FILE: without the \r of Windows
out() { tr -d '\r' < "$1" > "$1.lf"; mv "$1.lf" "$1"; }

# ---- run time, in all four modes ----
# modes FILE [--allow LIST] -- ARGS: output and exit code of each mode in o.MODE
modes() {
    local f=$1; shift
    local allow=()
    while [ "$1" != "--" ]; do allow+=("$1"); shift; done
    shift
    "$fledge" run "${allow[@]}" "$f" "$@" > o.run 2>&1; echo $? >> o.run
    "$fledge" run --interpret "${allow[@]}" "$f" "$@" > o.interpret 2>&1; echo $? >> o.interpret
    "$fledge" build "${allow[@]}" "$f" -o bin_fast > /dev/null && ./bin_fast "$@" > o.build 2>&1; echo $? >> o.build
    "$fledge" build --release "${allow[@]}" "$f" -o bin_release > /dev/null && ./bin_release "$@" > o.release 2>&1; echo $? >> o.release
    for m in run interpret build release; do out o.$m; done
}
# expect NAME PATTERN: every mode printed a line matching PATTERN (a grep -E pattern; the exit code is the last line)
expect() {
    for m in run interpret build release; do
        grep -qE "$2" o.$m || fail "$1 ($m): $(head -c 500 o.$m)"
    done
}
denied='"code":"FDG1027"'
mkdir -p data other
echo inside > data/a.txt
echo secret > secret.txt
echo other > other/o.txt
link ../secret.txt data/link && link ../other data/ldir && link ../escaped.txt data/dangle ||
    { [ -n "$win" ] && links= && echo "SKIP permissions through symbolic links: this user may not make them"; }

cat > read.fdg <<'EOF'
allow read:./data
fn main() {
	print(read_file(args()[0]))
}
EOF
modes read.fdg -- data/a.txt; expect "read inside" '^inside$'
modes read.fdg -- secret.txt; expect "read outside" "$denied"
modes read.fdg -- data/../secret.txt; expect "read with .." "$denied"
modes read.fdg -- "$dir/secret.txt"; expect "read by absolute path" "$denied"
[ -n "$links" ] && { modes read.fdg -- data/link; expect "read through a link to a file outside" "$denied"; }
[ -n "$links" ] && { modes read.fdg -- data/ldir/o.txt; expect "read through a link to a folder outside" "$denied"; }
modes read.fdg --allow read:./other -- other/o.txt; expect "--allow adds" '^other$'
modes read.fdg --allow all -- secret.txt; expect "--allow all" '^secret$'

cat > write.fdg <<'EOF'
allow fs:./data
fn main() {
	write_file(args()[0], "x")
	print("wrote")
}
EOF
modes write.fdg -- data/new.txt; expect "write inside" '^wrote$'
modes write.fdg -- out.txt; expect "write outside" "$denied"
modes write.fdg -- data/../out.txt; expect "write with .." "$denied"
[ -n "$links" ] && { modes write.fdg -- data/dangle; expect "write through a link that leads nowhere" "$denied"; }
[ -e escaped.txt ] && fail "a link that leads nowhere made a file outside"
modes write.fdg -- data/nothere/../../out.txt; expect "write with .. below a missing folder" "$denied"
[ -e out.txt ] && fail "a write outside happened"

cat > fsops.fdg <<'EOF'
use fs
allow fs:./data
fn main() {
	let a = args()
	if a[0] == "rename" {
		if let _ = fs.rename(a[1], a[2]) {} else { print("error") }
	} else if a[0] == "copy" {
		if let _ = fs.copy(a[1], a[2]) {} else { print("error") }
	} else if a[0] == "remove" {
		if let _ = fs.remove(a[1]) {} else { print("error") }
	} else if a[0] == "list" {
		print(len(fs.list(a[1]) ?? []))
	} else if a[0] == "temp" {
		print(fs.temp_file() ?? "error")
	}
	print("done")
}
EOF
modes fsops.fdg -- rename data/a.txt moved.txt; expect "rename to outside" "$denied"
modes fsops.fdg -- copy secret.txt data/c.txt; expect "copy from outside" "$denied"
modes fsops.fdg -- list .; expect "list outside" "$denied"
modes fsops.fdg -- list data; expect "list inside" '^done$'
modes fsops.fdg -- temp; expect "temporary file outside" "$denied"
if [ -n "$links" ]; then
link data/a.txt inlink
modes fsops.fdg -- remove inlink; expect "remove a link outside that leads inside" "$denied"
[ -L inlink ] || fail "a link outside was removed"
for m in 1 2 3 4; do link ../secret.txt data/out$m; done
"$fledge" run fsops.fdg remove data/out1 > o 2>&1; out o; grep -q '^done$' o || fail "remove a link inside that leads outside: $(cat o)"
[ -e data/out1 ] && fail "the link inside was not removed"
[ -e secret.txt ] || fail "removing a link removed what it led to"
fi

cat > env.fdg <<'EOF'
use process
allow env:HOME, env:FLEDGE_T*
fn main() {
	print(process.env(args()[0]) ?? "-")
}
EOF
export FLEDGE_TEST_VAR=yes
modes env.fdg -- FLEDGE_TEST_VAR; expect "env by prefix" '^yes$'
modes env.fdg -- PATH; expect "env not allowed" "$denied"

cat > cd.fdg <<'EOF'
use process
allow read:./data
fn main() {
	if let _ = process.cd(args()[0]) {} else { print("error") }
	print(read_file(args()[1]))
}
EOF
modes cd.fdg -- data a.txt; expect "after cd, paths are checked where they lead" '^inside$'
modes cd.fdg -- other o.txt; expect "cd outside" "$denied"

cat > db.fdg <<'EOF'
use sqlite
allow fs:./data
fn main() {
	if let db = sqlite.open(args()[0]) {
		print("opened")
		if let _ = sqlite.run(db, "ATTACH 'escaped.db' AS e", []) { print("attached") } else e { print("no attach") }
	} else e {
		print(e)
	}
}
EOF
modes db.fdg -- data/x.db; expect "a database inside" '^opened$'
expect "no ATTACH with limits" '^no attach$'
[ -e escaped.db ] && fail "ATTACH made a file outside"
modes db.fdg -- x.db; expect "a database outside" "$denied"
modes db.fdg -- "file:x.db?mode=rwc"; expect "a database outside, as a URI" "$denied"

# net: a local server with a page and a redirect to another name of the same machine
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
cat > server.py <<EOF
import socketserver
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
class H(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/redir":
            self.send_response(302); self.send_header("Location", "http://localhost:$port/"); self.send_header("Content-Length", "0"); self.end_headers()
        else:
            self.send_response(200); self.send_header("Content-Length", "2"); self.end_headers(); self.wfile.write(b"ok")
    def log_message(self, *a): pass
class Server(ThreadingHTTPServer):
    def server_bind(self):  # HTTPServer's asks DNS for the name of this machine, which can take longer than the test waits
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]
Server(("127.0.0.1", $port), H).serve_forever()
EOF
python3 server.py &
pid=$!
for _ in $(seq 100); do python3 -c "import socket; socket.create_connection(('127.0.0.1',$port),timeout=1)" 2>/dev/null && break; sleep 0.1; done
cat > net.fdg <<'EOF'
use http
allow net:127.0.0.1
fn main() {
	if let r = http.get(args()[0]) { print($"{r.status} {r.body}") } else e { print("error " + e) }
}
EOF
modes net.fdg -- "http://127.0.0.1:$port/"; expect "net to an allowed host" '^200 ok$'
modes net.fdg -- "http://localhost:$port/"; expect "net to another host" "$denied"
modes net.fdg -- "http://127.0.0.1:$port/redir"; expect "a redirect to another host" "$denied"
modes net.fdg -- "file://127.0.0.1/etc/hosts"; expect "file:// with an allowed host" '^error '
modes net.fdg --allow read:./data -- "http://user@localhost:$port/"; expect "user@ in the URL" "$denied"
cat > netport.fdg <<'EOF'
use http
allow net:127.0.0.1:1
fn main() {
	if let r = http.get(args()[0]) { print($"{r.status} {r.body}") } else e { print("error " + e) }
}
EOF
modes netport.fdg -- "http://127.0.0.1:$port/"; expect "net to another port" "$denied"
cat > serve.fdg <<'EOF'
use http
allow net:127.0.0.1
fn main() {
	if let s = http.start(0, r => http.text(200, "hi")) {
		print("started")
		http.stop(s)
	} else e {
		print(e)
	}
}
EOF
for m in "" --release; do
    rm -f o srv srv.exe
    "$fledge" build $m serve.fdg -o srv > o && ./srv > o 2>&1; out o
    grep -q "$denied" o || fail "serve without net:*: $(cat o)"
    rm -f o srv srv.exe
    "$fledge" build $m serve.fdg --allow 'net:*:0' -o srv > o && ./srv > o 2>&1; out o
    grep -q '^started$' o || fail "serve with net:*:0: $(cat o)"
done
kill $pid 2>/dev/null; wait $pid 2>/dev/null; pid=

# llm: the module reaches its provider with `allow llm` alone; the mock of tests/llm stands in for it
python3 "$here/llm/mock.py" $port &
pid=$!
for _ in $(seq 100); do python3 -c "import socket; socket.create_connection(('127.0.0.1',$port),timeout=1)" 2>/dev/null && break; sleep 0.1; done
cat > ask.fdg <<EOF
use llm
allow llm
fn main() {
	var o = llm.options()
	o.base_url = "http://127.0.0.1:$port"
	o.key = "test-key"
	o.provider = "anthropic"
	if let r = llm.chat([llm.user("hello")], o) { print(r.text) } else e { print(e) }
}
EOF
modes ask.fdg -- ; expect "llm without net" '^Hi there$'
sed 's/^allow llm$/allow net:example.com/' ask.fdg > ask2.fdg
want_codes "llm needs llm, not only net" FDG0018 ask2.fdg
kill $pid 2>/dev/null; wait $pid 2>/dev/null; pid=

# embedding: nothing is allowed until the host grants it
[ -f "$lib" ] || echo "SKIP permissions of embedded programs: no $lib"
if [ -f "$lib" ]; then
    libs="-lm"
    [ "$(uname)" = Linux ] && libs="$libs -lpthread -ldl"
    [ -n "$win" ] && libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" # what Rust's std needs
    cat > host.c <<'EOF'
#include <stdio.h>
#include "fledge.h"
static const char *src = "use fs\nfn get(p: str) -> str {\n\treturn read_file(p)\n}\nfn n() -> int {\n\treturn len(fs.list(\".\") ?? [])\n}\n";
int main(void) {
    char *err = 0;
    fledge_program *p = fledge_compile(src, &err);
    printf("default: %s\n", p ? "compiled" : err);
    fledge_free_error(err); err = 0;
    if (fledge_allow(0, "bogus", &err) != 1) printf("bogus accepted\n");
    fledge_free_error(err); err = 0;
    fledge_allow(0, "read:./data", 0);
    p = fledge_compile(src, &err);
    if (!p) { printf("granted: %s\n", err); return 1; }
    fledge_value a = fledge_str("data/a.txt"), r;
    int c = fledge_call(p, "get", &a, 1, &r, &err);
    printf("inside: %d %s", c, c ? err : r.s);
    fledge_free_error(err); err = 0;
    a = fledge_str("secret.txt");
    c = fledge_call(p, "get", &a, 1, &r, &err);
    printf("outside: %d %s\n", c, c ? err : r.s);
    fledge_free_error(err); err = 0;
    c = fledge_call(p, "n", 0, 0, &r, &err);
    printf("list: %d %s\n", c, c ? err : "listed");
    fledge_free(p);
    return 0;
}
EOF
    cc -I"$here/../include" host.c "$lib" $libs -o host 2> log || fail "build the host: $(head -5 log)"
    ./host > o 2>&1; out o
    grep -q '^default: .*FDG0018' o || fail "embedded programs get nothing by default: $(cat o)"
    grep -q '^inside: 0 inside$' o || fail "embedded, granted: $(cat o)"
    grep -q '^outside: 101 .*FDG1027' o || fail "embedded, outside the grant: $(cat o)"
    grep -q '^list: 101 .*FDG1027' o || fail "embedded, list outside the grant: $(cat o)"
    grep -q 'bogus accepted' o && fail "fledge_allow takes a bad list"
else
    fail "no $lib"
fi
exit $bad
