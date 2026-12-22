#!/bin/bash
# `fledge run --interpret` becomes fledge-interp (src/lite.rs) and reads only what it needs of the standard modules
# (src/lean.rs). Neither may be seen: the same output, errors and exit codes as without them.
# Usage: tests/interp_lite.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

# 1. the errors of the compiler: those of `fledge check`, which reads whole modules
python3 - "$tmp" <<'PY' | tr -d '\r' > "$tmp/list" || fail "no examples"
import re, sys
for i, m in enumerate(re.finditer(r"^```wrong\n(.*?)^```", open("spec/codes.md", encoding="utf-8").read(), re.M | re.S)):
    f = f"{sys.argv[1]}/w{i}.fdg"
    open(f, "w", encoding="utf-8").write(m[1])
    print(f)
PY
n=0
while read -r f; do
    a=$("$fledge" check "$f" 2>/dev/null); [ $? = 1 ] || continue
    b=$("$fledge" run --interpret "$f" 2>/dev/null < /dev/null); code=$?
    [ "$a" = "$b" ] && [ $code = 1 ] || fail "$(cat "$f"): check says $a, run --interpret (exit $code) $b"
    n=$((n + 1))
done < "$tmp/list"
[ $n -ge 30 ] || fail "only $n examples with compile errors"
# errors that name what a module has, though the program calls none of it
i=0
for src in 'use json\nprint(json.pars("1"))' 'use collections\nlet s = collections.set([1])\nprint(collections.set_length(s))' \
    'use time\nprint(time._offset(1))' 'use random\nrandom.shufle([1])' 'print(math.sine(1.0))' 'use fs\nprint(1 + "a")' \
    'use c\nextern fn now() -> int = "fdg_time_now"\nprint(time.now() + now())'; do
    i=$((i + 1)); printf "$src\n" > "$tmp/e$i.fdg"
    a=$("$fledge" check "$tmp/e$i.fdg" 2>/dev/null); ca=$?
    b=$("$fledge" run --interpret "$tmp/e$i.fdg" 2>/dev/null); cb=$?
    [ $ca = 0 ] && [ $i = 7 ] && continue
    [ "$a" = "$b" ] && [ $ca = 1 ] && [ $cb = 1 ] || fail "e$i: check ($ca) $a, run --interpret ($cb) $b"
done

# 2. what the compiler calls by itself stays: streams, random, sizes of collections, math.sin with math.cos
cat > "$tmp/made.fdg" <<'FLEDGE'
use collections
use csv
use json
use math
use random

struct P {
	x: int
	y: [str]
}

var a = [1, 2, 3]
random.seed(1)
random.shuffle(a)
print(len(a))
print(random.pick([7]))
let s = collections.set_of([1, 1, 2])
print(len(s))
print($"{math.sin(0.5)} {math.cos(0.5)}")
print(json.write(json.read(P, "{\"x\":1,\"y\":[\"a\"]}")?))
write_file("t.csv", "a,b\n1,2\n")
for r in csv.open("t.csv")? {
	print(join(r, ";"))
}
FLEDGE
(cd "$tmp" && "$fledge" run made.fdg > jit 2>&1; echo $? >> jit; "$fledge" run --interpret made.fdg > interp 2>&1; echo $? >> interp)
cmp -s "$tmp/jit" "$tmp/interp" && [ "$(tail -1 "$tmp/jit")" = 0 ] || fail "made.fdg: run: $(cat "$tmp/jit"), run --interpret: $(cat "$tmp/interp")"

# 3. the second program
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP fledge-interp: Windows has no exec, fledge runs the script itself"; exit $bad ;; esac
interp=$(dirname "$fledge")/fledge-interp
[ -x "$interp" ] || { fail "no $interp"; exit 1; }
printf 'print(join(args(), "|"))\nprint(read_input())\nexit(7)\n' > "$tmp/p.fdg"
want=$'--time||a b\nin'
try() { # name, fledge
    local out; out=$(printf in | "$2" run --interpret "$tmp/p.fdg" --time "" "a b" 2>&1); local code=$?
    [ "$out" = "$want" ] && [ $code = 7 ] || fail "$1: exit $code, $out"
}
try "beside fledge" "$fledge"
mkdir -p "$tmp/i/bin" "$tmp/i/libexec" "$tmp/link"
cp "$fledge" "$tmp/i/bin/fledge"
try "without fledge-interp" "$tmp/i/bin/fledge"
printf '#!/bin/sh\nshift 2\necho "other $*"\n' > "$tmp/i/libexec/fledge-interp"; chmod +x "$tmp/i/libexec/fledge-interp"
ln -s "$tmp/i/bin/fledge" "$tmp/link/fledge"
[ "$("$tmp/link/fledge" run --interpret x.fdg 1)" = "other run --interpret x.fdg 1" ] || fail "fledge does not start ../libexec/fledge-interp"
# one of another build gives the script back
printf '#!/bin/sh\nshift\nexec "%s" 0123456789abcdef "$@"\n' "$interp" > "$tmp/i/libexec/fledge-interp"
try "fledge-interp of another build" "$tmp/link/fledge"
cp "$interp" "$tmp/i/libexec/fledge-interp"
try "../libexec/fledge-interp" "$tmp/link/fledge"
# for the log: Linux counts the peak of a process also before exec, macOS does not
printf 'print("hi")\n' > "$tmp/h.fdg"
rm "$tmp/i/libexec/fledge-interp"
cat > "$tmp/peak.c" <<'C'
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int n, char **a) {
	(void)n;
	if (!fork()) { freopen("/dev/null", "w", stdout); execv(a[1], a + 1); _exit(1); }
	struct rusage r; wait4(-1, 0, 0, &r);
#ifdef __APPLE__
	r.ru_maxrss /= 1024;
#endif
	printf("%.2f MB", r.ru_maxrss / 1024.0);
}
C
cc "$tmp/peak.c" -o "$tmp/peak" || fail "cc peak.c" # a small program: on Linux the peak of the one that forks counts too
peak() { "$tmp/peak" "$@"; }
p="peak memory of hello: $(peak "$fledge" run --interpret "$tmp/h.fdg"), without fledge-interp $(peak "$tmp/i/bin/fledge" run --interpret "$tmp/h.fdg")"
# run.sh shows only SKIP lines of a script that passes
[ "$(uname -s)" = Darwin ] && echo "$p" || echo "SKIP a limit for the memory: only macOS counts it from the exec on; here the $p"
out=$("$interp" x.fdg 2>&1); [ $? = 2 ] && [[ "$out" == *"is a part of fledge"* ]] || fail "fledge-interp alone: $out"
# the list that keeps the start-up code together names the functions of this build: a new version, dependency or rustc
# renames all; with another rustc than the one in its first line it does nothing, which costs memory but is no error
archs=
[ "$(uname -s)" = Darwin ] && { archs=$(lipo -archs "$interp") || fail "lipo cannot read $interp"; }
if [[ "$archs" == *arm64* ]]; then
    list=tools/fledge-interp.order
    if [ "$(head -1 $list)" = "# $(rustc --version 2>/dev/null)" ]; then
        have=$(nm "$interp" | awk '{ print $NF }' | sort -u | comm -12 - <(sort -u $list) | wc -l)
        [ $((have * 2)) -ge "$(wc -l < $list)" ] || fail "$list: only $have of its functions exist: run tools/order_interp.sh"
    else
        echo "SKIP $list: made with $(head -1 $list)"
    fi
fi
[ $bad = 0 ] && echo "interp_lite: ok ($n error examples)"
exit $bad
