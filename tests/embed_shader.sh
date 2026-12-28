#!/bin/bash
# The shader compiler at run time: fledge_shader of include/fledge.h (tests/embed/shader.c). Its code is the one that
# `fledge shader` writes, errors have their lines, no text crashes it, and threads do not see each other.
# FLEDGE_SHADER_LIB=libfledge_shader.a: the same with the small library of tools/shaderlib; FLEDGE_SHADER_LIB=build
# builds that first (1.5 minutes).
# Usage: tests/embed_shader.sh [path to fledge]; libfledge.a is next to it.
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
lib=${FLEDGE_SHADER_LIB:-$(dirname "$fledge")/libfledge.a}
if [ "$lib" = build ]; then
    bash "$root/tools/shaderlib/build.sh" "$dir" > "$dir/log" 2>&1 || { echo "FAIL tools/shaderlib/build.sh"; tail -20 "$dir/log"; exit 1; }
    lib=$dir/libfledge_shader.a
fi
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
libs="-lm"
[ "$(uname)" = Linux ] && libs="$libs -lpthread -ldl"
case "$(uname -s)" in MINGW* | MSYS*) libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32 -lpthread" ;; esac
cc -O2 -Wall -Wextra -Werror -I"$root/include" "$root/tests/embed/shader.c" "$lib" $libs -o "$dir/host" || { echo "FAIL build"; exit 1; }
cd "$dir" || exit 1
# a file that only the disk has: the library must not find it
echo 'const X = 1' > shader_on_disk.fdg
./host . > out 2> err; code=$?
tr -d '\r' < out > lf
cat > want <<'END'
an error in the shader: no code 0 {"ok":false,"file":"shader.fdg","errors":[{"code":"FDG0006","message":"this is a int, but the function returns vec4","at":"3:9-10","source":"return 1"},{"code":"FDG0006","message":"the returned value must be vec4, found int","at":"3:9-10","source":"return 1"}]}
an error in another file: no code 0 {"ok":false,"file":"water.fdg","errors":[{"code":"FDG0005","message":"unknown name `d`","file":"common.fdg","at":"3:9-10","source":"return d"}]}
a file that was not given: no code 0 {"ok":false,"file":"shader.fdg","errors":[{"code":"FDG0005","message":"there is no file comon.fdg; did you mean `use common`?","at":"1:1-10","source":"use comon","fix":{"at":"1:5-10","replace_with":"common"}}]}
a file on disk: no code 0 {"ok":false,"file":"shader.fdg","errors":[{"code":"FDG0005","message":"there is no file shader_on_disk.fdg; paths start in the folder of the main file, and this fledge has no standard module shader_on_disk (`fledge spec shader_on_disk` lists them)","at":"1:1-19","source":"use shader_on_disk"}]}
no such entry: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"there is no entry point `nothing`"}]}
what the target lacks: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"entry point `clear` cannot be GLSL ES: GLSL ES 300: GLSL 300 es doesn't support the required feature(s): BUFFER_STORAGE | COMPUTE_SHADER | DYNAMIC_ARRAY_SIZE"}]}
no such target: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"there is no target `cg`; there are TARGETS"}]}
no target: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"the target is NULL"}]}
no source: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"the source is NULL"}]}
not UTF-8: no code 0 {"ok":false,"errors":[{"code":"FDG0000","message":"the source is not UTF-8"}]}
wrong results on 6 threads: 0
END
sed -i.bak 's/there are msl, [^"]*"/there are TARGETS"/' lf
if [ $code != 0 ] || ! cmp -s want lf || [ -s err ]; then
    echo "FAIL shader: exit $code"; diff want lf; cat err; exit 1
fi

# the same source on disk gives the same code from the command
mkdir -p src/lib
sed -n '/^static const char \*graph/,/;$/p' "$root/tests/embed/shader.c" | sed -n 's/^    "\(.*\)\\n";*$/\1/p' | sed 's/\\t/	/g; s/\\"/"/g' > src/shader.fdg
printf 'fn twice(c: vec4) -> vec4 {\n\treturn c*2.0\n}\n' > src/common.fdg
printf 'fn wave(x: float) -> float {\n\treturn sin(x)\n}\n' > src/lib/noise.fdg
for t in msl spirv wgsl hlsl webgl2 hlsl50 resources; do
    how=$t
    [ $t = resources ] && how="msl --resources"
    "$fledge" shader src/shader.fdg --target $how --entry shade -o cli.$t > log || { echo "FAIL fledge shader --target $t"; cat log; exit 1; }
    cmp cli.$t lib.$t || { echo "FAIL $t: the library and the command give different code"; exit 1; }
done
grep -q '"name":"shade","stage"' lib.resources || { echo "FAIL the list of resources: $(cat lib.resources)"; exit 1; }
echo "shaders at run time: 6 targets"
