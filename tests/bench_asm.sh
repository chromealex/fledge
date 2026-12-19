#!/bin/bash
# The assembly programs of bench/ print the same as the Fledge and C versions next to them. Each system runs those
# written for it: ARM64 code on macOS and Linux, x86-64 code on Linux when nasm is there.
# Usage: tests/bench_asm.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
system=$(uname -s)-$(uname -m)
# the Apple assembly, on Linux in ELF syntax, as arm_asm in bench/run.py does it
elf() {
    [ "$system" = Darwin-arm64 ] && { cat "$1"; return; }
    sed -E -e 's/(^|[^A-Za-z0-9_])_(main|printf|malloc|calloc)/\1\2/g' -e 's/([A-Za-z0-9_]+)@PAGEOFF/:lo12:\1/g; s/@PAGE//g' \
        -e 's/\.section __TEXT,__(cstring|literal8).*/.section .rodata/; s/\.section __DATA,__data/.data/' "$1"
}
check() { # check NAME WHAT: runs $dir/p
    got=$("$dir/p" 2>&1) || { echo "FAIL bench_asm $1 $2: exit code $?"; bad=1; }
    [ "$got" = "$want" ] || { echo "FAIL bench_asm $1 $2: '$got', Fledge prints '$want'"; bad=1; }
}
[ "$system" = Linux-x86_64 ] && ! command -v nasm > /dev/null && echo "SKIP bench_asm: no nasm"
for c in bench/*/*.c; do
    p=${c%.c}
    name=$(basename "$p")
    [ -f "$p.asm" ] || [ -f "$p.arm64.s" ] || continue
    asm=()
    case $system in
        Darwin-arm64 | Linux-aarch64) asm=("$p".arm64*.s) ;;
        Linux-x86_64) command -v nasm > /dev/null && [ -f "$p.asm" ] && asm=("$p.asm") ;;
    esac
    [ ${#asm[@]} = 0 ] && continue
    "$fledge" build --release "$p.fdg" -o "$dir/f" > "$dir/log" 2>&1 || { echo "FAIL bench_asm $name: $(head -c 300 "$dir/log")"; bad=1; continue; }
    want=$("$dir/f")
    clang -O2 "$c" -o "$dir/p" -lm && check "$name" C
    for s in "${asm[@]}"; do
        case $s in
            *.asm) nasm -f elf64 "$s" -o "$dir/p.o" && cc "$dir/p.o" -o "$dir/p" || bad=1 ;;
            *) elf "$s" > "$dir/p.s" && clang "$dir/p.s" -o "$dir/p" -lm || bad=1 ;;
        esac
        check "$name" "${s#"$p"}"
    done
done
exit $bad
