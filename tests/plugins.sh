#!/bin/bash
# Cross the Fledge interface boundary using two separately built providers.
set -eu
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp "$here"/plugins/* "$tmp/"
cd "$tmp"
dir=$(pwd -P)
compiler=${CC:-cc}
libs=()
provider_flags=()
case $(uname -s) in
    Darwin) ext=.dylib; flags=(-dynamiclib -fPIC) ;;
    MINGW*|MSYS*|CYGWIN*) ext=.dll; flags=(-shared); provider_flags=(-static); dir=$(cygpath -m "$dir"); compiler=${CC:-gcc} ;;
    *) ext=.so; flags=(-shared -fPIC); libs=(-ldl -pthread) ;;
esac
# An independently compiled provider must work unchanged with today's adapter.
cxx=${CXX:-$(command -v c++ || command -v g++ || command -v clang++)}
# Windows loads dependencies only from the plugin directory and System32.
# Link the test provider's C++ runtime into its DLL.
# Provider ABI 1 is frozen for 1.x (spec/interfaces.md): provider_v1.cpp stays as it is.
python3 - "$here/plugins/provider_v1.cpp" "$here/../src/bind/plugin.rs" <<'PY' || { echo "FAIL frozen provider ABI 1 changed"; exit 1; }
import hashlib, sys
got = hashlib.sha256(open(sys.argv[1], "rb").read().replace(b"\r", b"")).hexdigest()[:16]
if got != "33c78cc885474d73":
    raise SystemExit(f"provider_v1.cpp: {got}")
if "#define FDG_PLUGIN_ABI 1u" not in open(sys.argv[2], encoding="utf-8").read():
    raise SystemExit("src/bind/plugin.rs: FDG_PLUGIN_ABI is not 1")
PY
"$cxx" -std=c++11 -O2 -Wall -Wextra -Werror "${flags[@]}" ${provider_flags[@]+"${provider_flags[@]}"} provider_v1.cpp -o "v1$ext"
bind() { "$fledge" bind adapter.fdg --plugin api.fdg Transform; }
reject() {
    if "$fledge" bind failed.fdg --plugin bad.fdg Transform >out 2>&1; then
        echo "accepted unsupported plugin: $(cat bad.fdg)"
        exit 1
    fi
    grep -qF "$1" out || { cat out; exit 1; }
    test ! -f failed.fdg && test ! -f failed.c && test ! -f failed.h
}
echo 'interface Empty {}' >bad.fdg
reject 'no interface'
echo 'interface Transform {} interface Transform {}' >bad.fdg
reject 'duplicate interface'
echo 'interface Transform { fn f(x: Self) -> int }' >bad.fdg
reject 'fallible'
echo 'interface Transform { fn f(x: Self, y: str) -> int! }' >bad.fdg
reject 'int, long or f64'
echo 'interface Transform { fn f(x: Self) -> str! }' >bad.fdg
reject 'int, long or f64'
echo 'interface Transform { fn f(x: Self) -> int! { return 1 } }' >bad.fdg
reject 'no default'
echo 'interface Transform { fn f(x: Self, a: int, b: int, c: int, d: int, e: int) -> int! }' >bad.fdg
reject 'four scalar inputs'
echo 'keep' >adapter.h
if bind >out 2>&1; then echo "overwrote a user header"; exit 1; fi
test "$(cat adapter.h)" = keep
test ! -f adapter.c && test ! -f adapter.fdg
mv adapter.h saved.h
bind
cp adapter.fdg first
bind
cmp first adapter.fdg
for src in api adapter host; do "$fledge" fmt --check "$src.fdg"; done
"$fledge" check host.fdg
"$fledge" build host.fdg -o fast
"$fledge" build --release host.fdg -o native
# A real same-size ABI mismatch from a renamed method. The loader must
# reject it before calling create, even though its C parameter types match.
mkdir changed
sed 's/fn apply(/fn apply_v2(/' api.fdg >changed/api.fdg
"$fledge" bind changed/adapter.fdg --plugin changed/api.fdg Transform
cp provider.c changed/
"$compiler" -std=c11 -O2 -Wall -Wextra -Werror "${flags[@]}" changed/provider.c -o "changed$ext"
for variant in one:ONE two:SECOND query:NO_QUERY version:BAD_VERSION size:BAD_SIZE sig:BAD_SIGNATURE method:BAD_METHOD create:FAIL_CREATE; do
    "$compiler" -std=c11 -O2 -Wall -Wextra -Werror "${flags[@]}" -D"${variant#*:}" provider.c -o "${variant%:*}$ext"
done
"$compiler" -std=c11 -O2 -Wall -Wextra -Werror lifetime.c -o lifetime ${libs[@]+"${libs[@]}"}
./lifetime "$dir/one$ext"
try() {
    : >events
    "$@" "$dir" "$ext" >out || { cat out; exit 1; }
    tr -d '\r' <out | grep -qx 'plugins ok' || { cat out; exit 1; }
    test "$(cat events)" = ABaAba || { echo "wrong lifetimes: $(cat events)"; exit 1; }
}
try ./fast
try ./native
try "$fledge" run host.fdg
try "$fledge" run --interpret host.fdg
echo 'plugins ok'
