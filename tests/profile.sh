#!/bin/bash
# fledge profile (spec/profile.md) and fledge_set_profiling. Shares of time differ from run to run, so the limits
# are wide. Usage: tests/profile.sh [path to fledge]; libfledge.a is next to it.
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
root=$PWD
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
py=$(command -v python3 || command -v python)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp tests/devtools/prof.fdg tests/devtools/proflib.fdg "$tmp"
cd "$tmp" || exit 1

"$fledge" run prof.fdg > want || fail "run prof.fdg"
"$fledge" profile -o o.json -o o.folded -o o.trace.json prof.fdg > got 2> err || fail "profile: $(head -c 600 err)"
cmp -s want got || fail "the output of the program changed: $(head -c 300 got)"
"$py" - <<'P' || fail "profile: $(head -c 1500 err)"
import json, collections
p = json.loads(open("err").read().splitlines()[-1])["profile"]
f = {x["name"]: x for x in p["functions"]}
assert p["samples"] > 20 and p["seconds"] > 0 and p["cpu_seconds"] > 0, "samples"
assert f["heavy"]["at"] == "3" and f["heavy"]["file"].endswith("prof.fdg"), f["heavy"]
assert f["heavy"]["self"] > 20, f["heavy"]
assert f["fib"]["self"] > 1 and f["fib"]["total"] >= f["fib"]["self"], f["fib"]
assert f["main"]["total"] > 40 and f["main"]["self"] < 10, f["main"]
assert f["texts"]["file"].endswith("proflib.fdg") and f["texts"]["at"] == "6", f["texts"]
assert f["light"]["total"] > f["light"]["self"] + 1, f["light"]
assert p["outside"] < 10, p["outside"]
l = p["lines"][0]
assert any(x["at"] in ("5", "6") and x["source"] in ("for i in 1..n {", "s += sqrt(f64(i))*1.5/f64(i+1)") for x in p["lines"][:3]), p["lines"]
s = collections.Counter()
for line in open("o.folded"):
    stack, ns = line.rsplit(" ", 1)
    s[stack] += int(ns)
assert s["main;light;heavy"] > 0 and s["main;heavy"] > s["main;light;heavy"], s.most_common(9)
assert any(k.startswith("main;fib;fib;fib;fib") for k in s), s.most_common(9)
assert any(k.startswith("main;texts;below") for k in s), s.most_common(9)
# fib calls only itself
assert not any(a == "fib" and b != "fib" for k in s for a, b in zip(k.split(";"), k.split(";")[1:])), s.most_common(9)
j = json.load(open("o.json"))
q = j["profiles"][0]
assert q["type"] == "sampled" and len(q["samples"]) == len(q["weights"]) and sum(q["weights"]) == q["endValue"] == sum(s.values())
assert all(i < len(j["shared"]["frames"]) for x in q["samples"] for i in x)
assert j["$schema"] == "https://www.speedscope.app/file-format-schema.json" and q["unit"] == "nanoseconds" and q["startValue"] == 0
assert q["name"] == "prof.fdg", q["name"]
assert all(set(f) == {"name"} and isinstance(f["name"], str) for f in j["shared"]["frames"])
# the Chrome trace: complete events that nest, and the same time for each stack as the folded file
t = json.load(open("o.trace.json"))["traceEvents"]
x = [e for e in t if e["ph"] == "X"]
assert all(e["pid"] == 1 and e["tid"] == 1 and e["dur"] >= 0 and e["ts"] >= 0 for e in x), x[:3]
open_ = []
leaf = collections.Counter()
for e in sorted(x, key=lambda e: (e["ts"], -e["dur"])):
    while open_ and e["ts"] >= open_[-1]["ts"] + open_[-1]["dur"] - 0.01:
        open_.pop()
    assert not open_ or e["ts"] + e["dur"] <= open_[-1]["ts"] + open_[-1]["dur"] + 0.01, (open_[-1], e)
    if open_:
        open_[-1]["kids"] = open_[-1].get("kids", 0) + e["dur"]
    open_.append(e)
    e["stack"] = ";".join(o["name"] for o in open_)
for e in x:
    leaf[e["stack"]] += e["dur"] - e.get("kids", 0)
for k, ns in s.items():
    assert abs(leaf[k] - ns / 1000) < 2, (k, leaf[k], ns)
assert abs(max(e["ts"] + e["dur"] for e in x) - sum(s.values()) / 1000) < 2
P

# the program ends by itself with an error, with exit, or is stopped: the result is there
"$fledge" profile prof.fdg x > got 2> err; [ $? = 3 ] || fail "exit code of exit(3)"
tail -1 err | grep -q '^{"profile":{' || fail "exit(3): $(tail -1 err | head -c 300)"
printf 'fn main() {\n\tlet a = [1]\n\tvar n = 0\n\tfor i in 0..50000000 {\n\t\tn ^= i\n\t}\n\tprint(a[n|1])\n}\n' > stop.fdg
"$fledge" profile stop.fdg > got 2> err; [ $? = 101 ] || fail "exit code of a runtime error"
grep -q FDG1001 err && tail -1 err | grep -q '^{"profile":{' || fail "runtime error: $(head -c 600 err)"
printf 'fn main() {\n\tprint("up")\n\tvar n = 0\n\twhile n != 1000 {\n\t\tn = (n*31+7)%%1000\n\t}\n}\n' > on.fdg
"$fledge" profile --text --seconds 0.5 on.fdg > got 2> err || fail "--seconds: exit code"
[ "$(tr -d '\r' < got)" = up ] || fail "--seconds: output: $(cat got)"
grep -q " samples" err || fail "--seconds: $(cat err)"
# --text: a program that ends by itself after its loop, so that the samples are in the loop however long compiling
# took on a busy machine (--seconds counts from the start, compiling included)
printf 'fn main() {\n\tvar n = 0\n\tvar i = 0\n\twhile i < 100000000 {\n\t\tn = (n*31+i)%%1000\n\t\ti += 1\n\t}\n\tprint(n)\n}\n' > loop.fdg
"$fledge" profile --text loop.fdg > got 2> err || fail "--text: exit code"
grep -q 'main  loop.fdg:1' err && grep -q 'loop.fdg:[4-6]  ' err || fail "--text: $(cat err)"
if [ -z "$win" ]; then
    "$fledge" profile on.fdg > got 2> err & pid=$!
    sleep 1; kill -INT $pid 2>/dev/null; kill -TERM $pid; wait $pid; c=$?
    { [ $c = 130 ] || [ $c = 143 ]; } && grep -q '^{"profile":{' err || fail "stopped from outside: $c $(head -c 300 err)"
fi
for a in "" "--interpret prof.fdg" "--seconds x prof.fdg" "-o"; do
    "$fledge" profile $a > got 2>&1; [ $? = 2 ] || fail "profile $a: $(head -c 200 got)"
done

# embedded programs
if [ -z "$win" ] && [ -f "$(dirname "$fledge")/libfledge.a" ]; then
    libs="-lm -lpthread"; [ "$(uname)" = Linux ] && libs="$libs -ldl"
    cc -O2 -Wall -I"$root/include" "$root/tests/embed/profile.c" "$(dirname "$fledge")/libfledge.a" $libs -o embed || fail "build profile.c"
    for t in "" 1; do
        # FLEDGE_TREE=1: the tree interpreter, whose calls are not seen
        [ -n "$t" ] && { FLEDGE_TREE=1 ./embed | grep -q '^FAIL' && fail "embed, tree"; continue; }
        out=$(./embed) || fail "embed: $out"
        "$py" - "$out" <<'P' || fail "embed: $out"
import sys
s = dict(l.rsplit(" ", 1) for l in sys.argv[1].splitlines() if " " in l)
s = {k: int(v) for k, v in s.items()}
assert s["work;add"] > s["add"] > 0, s
assert any(k.startswith("work;sorted;") and k.endswith("key;add") for k in s), s
P
    done
fi
[ $bad = 0 ] && echo "profile ok"
exit $bad
