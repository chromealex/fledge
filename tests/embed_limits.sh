#!/bin/bash
# Limits and the sandbox of embedded programs (spec/embedding.md): builds tests/embed/limits.c and sandbox.c
# against libfledge.a and checks what they print, with bytecode and with the tree interpreter (FLEDGE_TREE=1).
# A step limit must stop a call at the same place with the same output in every run.
# Usage: tests/embed_limits.sh [path to fledge]; libfledge.a is next to it.
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
libs="-lm -lpthread"
hosts=/etc/hosts
[ "$(uname)" = Linux ] && libs="$libs -ldl"
case "$(uname -s)" in
MINGW* | MSYS*)
    libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" # what Rust's std needs
    hosts=C:/Windows/System32/drivers/etc/hosts
    root=$(cygpath -m "$root") lib=$(cygpath -m "$lib") ;;
esac
for t in limits sandbox; do
    cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/tests/embed/$t.c" "$lib" $libs -o "$dir/$t" || { echo "FAIL build $t"; exit 1; }
done

want_limits='memory grow: FDG1023
memory text: FDG1023
memory table: FDG1023
memory big array: FDG1023
memory zeroed array: FDG1023
memory small enough: ok 100000
memory near the limit: ok 1900000
memory just over: FDG1023
after the limit: ok 3000
memory after 900 stopped calls: freed
steps spin: FDG1024
steps recursion: FDG1024
steps enough: ok 610
steps of fib(15) the same twice: yes
steps counted without limits: no
same steps, same stop: yes
more steps, further: yes
stops with: FDG1024
time spin: FDG1025
stopped in time: yes
time enough: ok 55
interrupt spin: FDG1026
interrupted soon: yes
after interrupt: ok 55
stack deep: FDG1009
stack enough: ok 100
context a: ok 10
context b: ok 20
b with steps: FDG1024
a without: ok 6765
a with memory: FDG1023
b without: ok 1000000
reload: 0
reloaded with steps: FDG1024
reloaded with memory: FDG1023
reloaded with time: FDG1025
reloaded host function: ok 10
errors leak: no
crash: FDG1001'
for tree in "" 1; do
    out=$(FLEDGE_TREE=$tree "$dir/limits" "$root/tests/embed" 2>&1 | tr -d '\r')
    [ "$out" = "$want_limits" ] || { fail "limits${tree:+ (tree)}"; diff <(echo "$want_limits") <(echo "$out"); }
done

# the same step limit in separate processes and in both interpreters: the same notes, error and step count
first=
for steps in 1 2 777 54321; do
    for run in 1 2 3; do
        for tree in "" 1; do
            FLEDGE_TREE=$tree "$dir/limits" "$root/tests/embed" det $steps 2>&1 | tr -d '\r' > "$dir/det"
            [ -z "$first" ] && first=$(cat "$dir/det")
            [ $run = 1 ] && [ -z "$tree" ] && cp "$dir/det" "$dir/det.$steps"
            cmp -s "$dir/det" "$dir/det.$steps" || { fail "det $steps run $run${tree:+ (tree)} differs"; diff "$dir/det.$steps" "$dir/det" | head -5; }
        done
    done
    tail -1 "$dir/det.$steps" | grep -q "FDG1024.*steps $steps\$" || fail "det $steps: $(tail -1 "$dir/det.$steps")"
done
grep -q '^at 5300 sum ' "$dir/det.54321" || fail "det 54321 said too little: $(tail -2 "$dir/det.54321")"

want_sandbox='read: FDG0018
read with the rest: FDG0018
write: FDG0018
write with the rest: FDG0018
exists: FDG0018
exists with the rest: FDG0018
listing: FDG0018
listing with the rest: FDG0018
remove: FDG0018
remove with the rest: FDG0018
run: FDG0018
run with the rest: FDG0018
env: FDG0018
env with the rest: FDG0018
set_env: FDG0018
set_env with the rest: FDG0018
net: FDG0018
net with the rest: FDG0018
extern: FDG0018
extern with the rest: FDG0018
system: FDG0018
system with the rest: FDG0018
memory: FDG0018
memory with the rest: FDG0018
com: FDG0018
com with the rest: FDG0018
objc: FDG0018
objc with the rest: FDG0018
vk: FDG0018
vk with the rest: FDG0018
link: FDG0018
link with the rest: FDG0018
stdin: FDG1027
  {"ok":false,"runtime_error":{"code":"FDG1027","message":"capability `process` is not granted: the host allows it with fledge_allow","at":"8"}}
argv: FDG1027
sleep: FDG1027
job: FDG1027
threads: FDG1027
  {"ok":false,"runtime_error":{"code":"FDG1027","message":"`spawn` and `parallel` do not run in an embedded program","at":"30"}}
quit: FDG1016
compute: ok 13
reload with read_file: 1 FDG0018
reload: 0
sneak: FDG1027
stdin: FDG1027
reload with use: 1 FDG0018
reload with link: 1 FDG0018
use of a file: FDG0018
  {"ok":false,"errors":[{"code":"FDG0018","message":"`use secret` reads a file, which needs `read`; the host does not grant this program (fledge_allow)"}]}
use in a folder: FDG0018
  {"ok":false,"errors":[{"code":"FDG0018","message":"`use ../../etc/secret` reads a file, which needs `read`; the host does not grant this program (fledge_allow)"}]}
use with read:./data: FDG0018
  {"ok":false,"errors":[{"code":"FDG0018","message":"`use secret` reads a file, which needs `read`; the host does not grant this program (fledge_allow)"}]}
globals: FDG0017
  {"ok":false,"errors":[{"code":"FDG0017","message":"an embedded program cannot have module-level `var` or `let` yet: keep the state in a struct or array of the host"}]}
allow line: FDG0018
  {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0018","message":"`read_file` needs `read`, which the host does not grant this program (fledge_allow)","at":"3:16-25","source":"return len(read_file(\"/etc/hosts\"))"}]}
default context: FDG0018
  {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0018","message":"`read_file` needs `read`, which the host does not grant this program (fledge_allow)","at":"2:16-25","source":"return len(read_file(\"/etc/hosts\"))"}]}
unknown capability: 1
read granted: the whole file
exists granted: ok 1
listing granted: ok 1
run granted: ok 7
env granted: ok 1
extern granted: ok 1
memory granted: ok 1
com granted: ok 7
f: FDG1027
f: ok 710
f: FDG1027
f: ok 710
stdin: ok 0
threads: FDG1027
file written: no
environment changed: no'
want_sandbox=${want_sandbox//\/etc\/hosts/$hosts}
for tree in "" 1; do
    out=$(cd "$dir" && FLEDGE_TREE=$tree "$dir/sandbox" "$root/tests/embed" < /dev/null 2>&1 | tr -d '\r')
    [ "$out" = "$want_sandbox" ] || { fail "sandbox${tree:+ (tree)}"; diff <(echo "$want_sandbox") <(echo "$out"); }
done
exit $bad
