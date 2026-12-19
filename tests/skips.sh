#!/bin/bash
# The rule of tests/lib/skip.sh: what a test leaves out on this machine it says in a line that starts with `SKIP `,
# and only a missing tool or library is a reason, not any failure.
# Usage: tests/skips.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
. tests/lib/skip.sh
fledge=$(realpath "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

cc_takes cc -O1 || fail "cc_takes: cc -O1"
cc_takes cc -fno-such-flag && fail "cc_takes: a flag that cc does not know"
cc_takes no-such-compiler && fail "cc_takes: no compiler"

# what the compiler says about a library that is nowhere
printf 'link "fledge_no_such_lib"\n\nextern fn f() -> int\n\nfn main() {\n\tprint(f())\n}\n' > "$dir/a.fdg"
out=$("$fledge" run "$dir/a.fdg" 2>&1)
CI= lib_missing "$out" && [ "$lib" = fledge_no_such_lib ] || fail "lib_missing does not see a missing library in: $out"
CI=true lib_missing "$out" && fail "lib_missing lets a runner of CI go without a library"
# the linker finds it: the compiler is wrong, so nothing is missing (libm is everywhere)
lib_missing "${out//fledge_no_such_lib/m}" && fail "lib_missing believes a compiler that does not find libm"
# another error is no reason
lib_missing '{"ok":false,"errors":[{"code":"FDG0005","message":"the key was not found"}]}' && fail "lib_missing takes any error"

# words for a skip that tests/run.sh would not count
grep -nE "echo \"[^\"]*(skipped|skipping|not tested|[Ss]kip )" tests/*.sh | grep -v '^tests/skips.sh' | grep -vE 'echo "(SKIP|FAIL) ' && fail "a skip that does not start with SKIP"
[ $bad = 0 ] && echo "skips ok"
exit $bad
