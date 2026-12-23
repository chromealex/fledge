#!/bin/bash
# tools/fledge.order still applies on macOS: the names of Rust functions carry a hash of the crate that changes with
# the version of rustc (rust-toolchain.toml), a new dependency or the version of Fledge, and the linker silently skips
# names it does not find. Then `fledge run` of hello world touches more pages of the binary (3.7 against 6 MB). At least
# 40% of the listed names must be in the binary (59% on 22 Dec: inlining drops some); below that, run tools/order.sh.
# Usage: tests/link_order.sh [fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
[ "$(uname -s)" = Darwin ] || { echo "SKIP link_order.sh: the order file is for the linker of macOS"; exit 0; }
# the names hold a hash of the rustc for one processor. Ask the binary: `uname -m` says x86_64 in a shell under Rosetta
archs=$(lipo -archs "$fledge") || { echo "FAIL link_order.sh: lipo cannot read $fledge"; exit 1; }
case "$archs" in *arm64*) ;; *) echo "SKIP link_order.sh: $fledge is not for arm64, and tools/fledge.order is written for arm64"; exit 0 ;; esac
[ -f tools/fledge.order ] || { echo "SKIP link_order.sh: no tools/fledge.order"; exit 0; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
nm "$fledge" 2> /dev/null | awk '{ print $NF }' | sort -u > "$tmp/have"
sort -u tools/fledge.order > "$tmp/want"
want=$(wc -l < "$tmp/want"); have=$(comm -12 "$tmp/want" "$tmp/have" | wc -l)
want=$((want)); have=$((have)); pct=$((have * 100 / want))
printf 'print("hello")\n' > "$tmp/hello.fdg"
rss=$(/usr/bin/time -l "$fledge" run --interpret "$tmp/hello.fdg" 2>&1 > /dev/null | awk '/maximum resident/ { printf "%.1f", $1 / 1048576 }')
echo "link_order: $have of $want names of tools/fledge.order are in $fledge ($pct%); hello in the interpreter: $rss MB"
if [ "$pct" -lt 40 ]; then
    echo "FAIL link_order.sh: only $pct% of tools/fledge.order is in the binary: is rustc the version of rust-toolchain.toml ($(rustc --version 2>/dev/null))? Else run tools/order.sh and commit"
    exit 1
fi
echo "link_order: ok"
