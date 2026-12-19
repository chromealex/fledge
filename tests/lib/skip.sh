# For the tests that can do without a tool or library of this machine (read with `.`). The rule: a test leaves a step
# out only when it has checked that this one tool is missing, prints one line that starts with `SKIP ` and names it
# (tests/run.sh lists and counts them), and any other error fails.

# cc_takes CC FLAGS..: does CC build and run an empty program with FLAGS? So a failure of the real program is an error.
cc_takes() {
    local cc=$1 d r; shift
    d=$(mktemp -d)
    printf 'int main(void) { return 0; }\n' > "$d/t.c"
    "$cc" "$d/t.c" -o "$d/t" "$@" > /dev/null 2>&1 && "$d/t" > /dev/null 2>&1; r=$?
    rm -rf "$d"
    return $r
}

# lib_missing OUTPUT: does the compiler say in OUTPUT that a C library is missing, and does the linker not find it
# either? Sets lib to its name. Never in CI: our runners have every library (.github/workflows/ci.yml), or a module
# that is broken on a system would look like one that was left out. One exception for now: zip on Windows, which does not
# work there yet (spec/stability.md, Systems).
lib_missing() {
    lib=$(sed -n 's/.*C library `\([^`]*\)` ([^)]*) was not found.*/\1/p' <<<"$1" | head -1)
    case "$CI:$lib:$(uname -s)" in :* | *:zip:MINGW* | *:zip:MSYS*) ;; *) return 1 ;; esac
    [ -n "$lib" ] && ! cc_takes cc -L/opt/homebrew/lib -L/usr/local/lib "-l$lib"
}
