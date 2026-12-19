#!/bin/bash
# What the standard modules keep for themselves: C functions and fields with C pointers (FDG0029), the same in all
# commands, and what they check before C code gets it: each wrong value is an error (exit code 101) in every mode.
# Usage: tests/std_private.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

# ---- texts that C reads ----
# C of a module gets a text in place, without a zero byte at its end, when the next parameter is its length: a long
# or u64 named n, m, len, pn or something_n (src/check.rs; only in std, never in programs). Any other number after a text has to be listed here: the
# C function then gets a copy with the zero byte.
python3 - "$here"/../std/*.fdg <<'EOF' || bad=1
import re, sys
zero = {"llm._piece openai", "objc._new_class extra", "webgpu.vertex_attribute offset",
        "webgpu.render_bundle_encoder_set_index_buffer_all offset", "webgpu.render_pass_encoder_set_index_buffer_all offset"}
seen, bad = set(), 0
for f in sys.argv[1:]:
    m = f.split("/")[-1][:-4]
    for name, params in re.findall(r"^extern fn (\w+)\((.*?)\)", open(f, encoding="utf-8").read(), re.M):
        ps = [tuple(x.strip() for x in p.split(":", 1)) for p in params.split(",") if ":" in p]
        for (_, t), (n, u) in zip(ps, ps[1:]):
            if t != "str" or u not in ("long", "u64") or re.fullmatch(r"n|m|len|pn|\w+_n", n):
                continue
            seen.add(f"{m}.{name} {n}")
for x in sorted(seen - zero):
    bad = print("FAIL", x, "comes after a text: name it n if it is the length of the text, or list it in tests/std_private.sh") or 1
for x in sorted(zero - seen):
    bad = print("FAIL", x, "is listed in tests/std_private.sh, but there is no such parameter") or 1
sys.exit(bad)
EOF

# ---- compile time ----
# a public field is documented, or tests/std_private/fields.txt says that it may change
python3 "$here/std_private/fields.py" || bad=1
# private NAME TEXT: `check` of the program on standard input has one error, FDG0029, with TEXT in it
private() {
    cat > p.fdg
    "$fledge" check p.fdg | python3 -c '
import json, sys
e = json.load(sys.stdin).get("errors", [])
ok = len(e) == 1 and e[0]["code"] == "FDG0029" and sys.argv[1] in e[0]["message"]
sys.exit(not ok)' "$2" || fail "$1: $("$fledge" check p.fdg | head -c 600)"
}
# every C function of every standard module, except the documented ones and those of C interfaces
for f in "$here"/../std/*.fdg; do
    m=$(basename "$f" .fdg)
    case $m in c | com | js | objc | vk | webgl | webgpu | math) continue ;; esac
    want=$(grep -cE '^extern fn [A-Za-z_0-9]+' "$f")
    [ "$want" = 0 ] && continue
    names=$m.names # a file for each module, counted: with a full disk the list of the module before could stay, or an empty one
    grep -oE '^extern fn [A-Za-z_0-9]+' "$f" | awk '{print $3}' > "$names"
    got=$(grep -c . "$names")
    [ "$got" = "$want" ] || { fail "$m: wrote ${got:-no} names of its $want C functions (is the disk full?)"; continue; }
    python3 - "$fledge" "$m" "$here/../spec/modules/$m.md" <<'X' || bad=1
import json, subprocess, sys
fledge, m, spec = sys.argv[1], sys.argv[2], open(sys.argv[3], encoding="utf-8").read()
names = open(m + ".names").read().split()
for at in range(0, len(names), 40):  # `check` shows the first 50 errors
    part = names[at:at + 40]
    with open("all.fdg", "w") as f:
        f.write(f"use {m}\nfn main() {{\n" + "".join(f"\tlet f_{n} = {m}.{n}\n" for n in part) + "}\n")
    out = json.loads(subprocess.run([fledge, "check", "all.fdg"], capture_output=True, text=True).stdout)
    got = {int(e["at"].split(":")[0]) - 3 for e in out.get("errors", []) if e["code"] == "FDG0029"}
    for i, n in enumerate(part):
        public = not n.startswith("_") and (m + "." + n + "(" in spec or "`" + n + "(" in spec)
        if (i in got) == public:
            print("FAIL", m + "." + n, "is", "private but documented" if public else "open")
            sys.exit(1)
X
done
private "a call" '`zip.mkdir` is only for the code of the standard module `zip`' <<'FLEDGE'
use zip

fn main() {
	print(zip.mkdir("d", 493))
}
FLEDGE
private "a function that gives a pointer" '`sqlite._stmt`' <<'FLEDGE'
use sqlite

fn main() {
	let db = sqlite.open(":memory:")?
	sqlite._stmt(db, "select 1")?
}
FLEDGE
private "under another name" '`s._blob`' <<'FLEDGE'
use sqlite as s

fn main() {
	let f = s._blob
}
FLEDGE
for use in 'print(w._h==w._h)' 'let h = w._h' 'w._h = w._h' 'let x = [w][0]._h' 'let a = map([1], x => w._h==w._h)'; do
    printf 'use window\n\nfn main() {\n\tlet w = window.offscreen(4, 4)?\n\t%s\n}\n' "$use" > f.fdg
    "$fledge" check f.fdg | grep -q '"errors":\[{"code":"FDG0029","message":"field `_h` holds a C pointer' || fail "$use: $("$fledge" check f.fdg)"
done
private "a literal" 'field `_h` holds a C pointer' <<'FLEDGE'
use window
use c

fn main() {
	let w = window.Window { width: 1, height: 1, pixels: [0], _h: c.null() }
}
FLEDGE
private "in a generic function" 'field `_f`' <<'FLEDGE'
use csv

fn both[T](x: T, r: csv.Reader) -> T {
	let f = r._f
	return x
}

fn main() {
	both(1, csv.reader("a"))
}
FLEDGE
cat > lib.fdg <<'FLEDGE'
use csv

fn _open(path: str) -> csv.Reader! {
	return csv.open(path)?
}
FLEDGE
printf 'use lib\n\nfn main() {\n\tlet r = lib._open("x")?\n\tprint(r._f==r._f)\n}\n' > f.fdg
"$fledge" check f.fdg | grep -q 'FDG0029' || fail "through another file: $("$fledge" check f.fdg)"
# own code may have the same names, and the modules c and vk stay open
cat > own.fdg <<'FLEDGE'
use c

struct Window {
	_h: ptr
}

fn _open(h: ptr) -> ptr {
	return h
}

fn main() {
	let w = Window { _h: _open(c.null()) }
	print(c.is_null(w._h))
}
FLEDGE
[ "$("$fledge" run own.fdg)" = true ] || fail "own names: $("$fledge" run own.fdg 2>&1)"
# a helper of a module needs what it calls
cat > caps.fdg <<'FLEDGE'
allow env
use log
use vk

fn main() {
	let up = vk.null
	log.to_file("x.log")?
}
FLEDGE
[ "$("$fledge" check caps.fdg | grep -o '"message":"[^ ]* needs [^,]*' | tr '\n' ' ')" = '"message":"`vk.null` needs `ffi` "message":"`log.to_file` needs `write` ' ] || fail "capabilities: $("$fledge" check caps.fdg)"

# ---- run time ----
cp "$here/std_private/cases.fdg" .
n=$(grep -c '^	if k==' cases.fdg)
"$fledge" build cases.fdg -o fast > out || fail "build: $(cat out)"
"$fledge" build --release cases.fdg -o release --emit-c cases.c > out || fail "build --release: $(cat out)"
progs=("$fledge run cases.fdg" "$fledge run --interpret cases.fdg" ./fast ./release)
for k in $(seq 1 "$n"); do
    # the line of the case ends in a comment with what it must do: an error, or the last line of the output
    want=$(grep "^	if k==$k " cases.fdg | sed 's/.*\/\/ //')
    for p in "${progs[@]}"; do
        $p "$k" > out 2> err; code=$?
        case $want in
        error) [ $code = 101 ] && grep -q '"runtime_error"' err ;;
        *) [ $code = 0 ] && [ "$(tail -1 out)" = "$want" ] ;;
        esac || fail "case $k, $p: exit code $code, want $want: $(tail -1 out) $(head -c 300 err)"
    done
done
[ $bad = 0 ] && echo "std private tests passed"
exit $bad
