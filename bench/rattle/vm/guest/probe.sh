#!/bin/bash
# The quick test before the long build: compiles probe.rs with the pinned rustc and runs it as a static x86-64 program.
set -uo pipefail
cd "$(mktemp -d)"
rustc -O --target x86_64-unknown-linux-musl -Clinker=rust-lld -o probe /exchange/guest/probe.rs || exit 1
./probe; a=$?
./probe ill; b=$?
./probe trap; c=$?
echo "exit $a, ud2 $b, int3 $c (wanted 0, 132, 133)"
[ "$a $b $c" = "0 132 133" ] && echo "probe passed" || { echo "probe FAILED: do not start the bootstrap"; exit 1; }
