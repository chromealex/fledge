#!/bin/bash
# The regex engine (std/regex.c) against 5500 cases whose matches come from Rust's regex crate: random patterns
# with groups, classes, UTF-8, flags, lazy and counted repeats, anchors and word edges (the last 1500 have the
# form prefix, literal, suffix, for the inner-literal search). Also with a tiny cache of DFA states, so that
# clearing it and the fallback to the Pike VM are tested, with groups found only by the Pike VM (not the
# backtracker), and with the sanitizers if possible.
here=$(realpath "$(dirname "$0")")
. "$here/lib/skip.sh"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
# the engine uses the vector memmem of the runtime ("simd" block of src/runtime.c)
{ cat "$here/asm/prelude.h"; sed -n '/---- simd begin/,/---- simd end/p' "$here/../src/runtime.c"; } > "$dir/simd.h"
inc="-include $dir/simd.h"
cc $inc -O2 -w "$here/regex/engine.c" -o "$dir/engine" && "$dir/engine" "$here/regex/cases.txt" || bad=1
FLEDGE_NO_ASM=1 "$dir/engine" "$here/regex/cases.txt" || bad=1 # the prefilters without vector code
cc $inc -O1 -w -DRX_BT_BITS=0 "$here/regex/engine.c" -o "$dir/pike" && "$dir/pike" "$here/regex/cases.txt" || bad=1 # groups by the Pike VM only
cc $inc -O1 -w -DRX_DFA_MEM=12000 "$here/regex/engine.c" -o "$dir/small" && "$dir/small" "$here/regex/cases.txt" || bad=1
if cc_takes cc -fsanitize=address,undefined; then
    cc $inc -O1 -w -fsanitize=address,undefined "$here/regex/engine.c" -o "$dir/asan" && "$dir/asan" "$here/regex/cases.txt" > "$dir/log" 2>&1 || { echo "FAIL regex_engine with sanitizers"; tail -20 "$dir/log"; bad=1; }
else
    echo "SKIP regex_engine sanitizers: cc has no ASan here"
fi
exit $bad
