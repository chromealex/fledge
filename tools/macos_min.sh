#!/bin/bash
# The oldest macOS that fledge binaries run on must be the documented one: MACOSX_DEPLOYMENT_TARGET of
# .cargo/config.toml, which README.md names too. Reads the minimum from each Mach-O file, of any architecture.
# Usage: tools/macos_min.sh BINARY...      (macOS; exit 1 if one differs)
cd "$(dirname "$0")/.." || exit 1
want=$(sed -n 's/^MACOSX_DEPLOYMENT_TARGET = "\(.*\)"/\1/p' .cargo/config.toml)
[ -n "$want" ] || { echo "macos_min: no MACOSX_DEPLOYMENT_TARGET in .cargo/config.toml"; exit 1; }
[ $# -gt 0 ] || { echo "usage: tools/macos_min.sh BINARY..."; exit 2; }
bad=0
grep -q "need macOS $want or later" README.md || { echo "FAIL README.md does not say \"need macOS $want or later\""; bad=1; }
for b in "$@"; do
    # LC_BUILD_VERSION has minos, the older LC_VERSION_MIN_MACOSX has version; one line per architecture
    got=$(otool -l "$b" | awk '/cmd LC_BUILD_VERSION/ {k = "minos"} /cmd LC_VERSION_MIN_MACOSX/ {k = "version"} k != "" && $1 == k {print $2; k = ""}' | sort -u | tr '\n' ' ')
    if [ "$got" = "$want " ]; then echo "$(lipo -archs "$b"): macOS $want"
    else echo "FAIL $b ($(lipo -archs "$b")) needs macOS ${got:-?}, documented is $want"; bad=1; fi
done
exit $bad
