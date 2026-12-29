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
python3 - "$here"/../std/*.fdg "$here"/../std/*/internal/core.fdg <<'EOF' || bad=1
import re, sys
zero = {"llm.piece block", "objc.new_class extra", "webgpu.vertex_attribute offset",
        "webgpu.render_bundle_encoder_set_index_buffer_all offset", "webgpu.render_pass_encoder_set_index_buffer_all offset"}
seen, bad = set(), 0
for f in sys.argv[1:]:
    m = f.split("/std/")[-1][:-4].split("/")[0]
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
# private NAME TEXT: `check` of the program on standard input has one error, FDG0029, with TEXT in it
private() {
    cat > p.fdg
    "$fledge" check p.fdg | python3 -c '
import json, sys
e = json.load(sys.stdin).get("errors", [])
ok = len(e) == 1 and e[0]["code"] == "FDG0029" and sys.argv[1] in e[0]["message"]
sys.exit(not ok)' "$2" || fail "$1: $("$fledge" check p.fdg | head -c 600)"
}
# every C function of every standard module, except the documented ones and those of C interfaces: one in the
# module's own file is private by FDG0029; one in its internal folder is no part of the module
for f in "$here"/../std/*.fdg; do
    m=$(basename "$f" .fdg) core="$here/../std/$(basename "$f" .fdg)/internal/core.fdg"
    case $m in c | com | gl | js | objc | vk | webgl | webgpu | math) continue ;; esac
    for part in "$f" "$core"; do
        [ -f "$part" ] || continue
        grep -oE '^extern fn [A-Za-z_0-9]+' "$part" | awk '{print $3}' > names
        # a public function of the same name is another one
        if [ "$part" = "$core" ]; then
            grep -vxFf <(grep -oE '^(extern )?fn [A-Za-z_0-9]+' "$f" | awk '{print $NF}') names > n2; mv n2 names
        fi
        [ -s names ] || continue
        { echo "use $m"; echo "fn main() {"; while read -r n; do echo "	let f_$n = $m.$n"; done < names; echo "}"; } > all.fdg
        "$fledge" check all.fdg | python3 -c '
import json, sys
m, spec, core = sys.argv[1], open(sys.argv[2], encoding="utf-8").read(), sys.argv[3] == "core"
names = open("names").read().split()
want = "FDG0005" if core else "FDG0029"
got = set()
for e in json.load(sys.stdin).get("errors", []):
    if e["code"] == want:
        got |= {int(x) - 3 for x in [e["at"].split(":")[0]] + e.get("more_lines", [])}
for i, n in enumerate(names):
    public = not core and (m + "." + n + "(" in spec or "`" + n + "(" in spec)
    if (i in got) == public:
        print("FAIL", m + "." + n, "is", "private but documented" if public else "open")
        sys.exit(1)' "$m" "$here/../spec/modules/$m.md" "$([ "$part" = "$core" ] && echo core)" || bad=1
    done
    [ -f "$core" ] && private "std/$m/internal" "the standard module \`$m\`" <<< "use $m/internal/core

fn main() {
}"
done
private "a call" 'the standard module `zip`' <<'FLEDGE'
use zip/internal/core

fn main() {
	print(core.mkdir("d", 493))
}
FLEDGE
for use in 'print(w.h==w.h)' 'let h = w.h' 'w.h = w.h' 'let x = [w][0].h' 'let a = map([1], x => w.h==w.h)'; do
    printf 'use window\n\nfn main() {\n\tlet w = window.offscreen(4, 4)?\n\t%s\n}\n' "$use" > f.fdg
    "$fledge" check f.fdg | grep -q '"errors":\[{"code":"FDG0029","message":"field `h` holds a C pointer' || fail "$use: $("$fledge" check f.fdg)"
done
private "a literal" 'field `h` holds a C pointer' <<'FLEDGE'
use window
use c

fn main() {
	let w = window.Window { width: 1, height: 1, pixels: [0], h: c.null() }
}
FLEDGE
private "in a generic function" 'field `f`' <<'FLEDGE'
use csv

fn both[T](x: T, r: csv.Reader) -> T {
	let f = r.f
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
printf 'use lib\n\nfn main() {\n\tlet r = lib._open("x")?\n\tprint(r.f==r.f)\n}\n' > f.fdg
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
