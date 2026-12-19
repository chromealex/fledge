#!/bin/bash
# Files of a program with the name of a standard module: they come before it in the program (with warning
# FDG2001), never inside standard modules. And the bench programs of crypto and postgres check from any folder.
# Usage: tests/std_shadow.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

# all modes: run, run --interpret, build, build --release; $1 the program, $2 the output it must give
modes() {
    for mode in "" --interpret; do
        out=$("$fledge" run $mode "$1" 2> "$dir/err")
        [ "$out" = "$2" ] || fail "run $mode $1: $out $(cat "$dir/err")"
    done
    for mode in "" --release; do
        "$fledge" build $mode "$1" -o "$dir/bin" > "$dir/log" 2>&1 || { fail "build $mode $1: $(cat "$dir/log")"; continue; }
        out=$("$dir/bin")
        [ "$out" = "$2" ] || fail "build $mode $1: $out"
    done
}

# 1. `use image` inside std/window.fdg loads the standard image, not image.fdg of the program
mkdir -p "$dir/a"
printf 'fn nothing() -> int {\n    return 1\n}\n' > "$dir/a/image.fdg"
cat > "$dir/a/main.fdg" <<'EOF'
use window
fn main() {
    let w = window.offscreen(4, 3)?
    window.clear(w, window.rgb(1, 2, 3))
    print(len(w.pixels))
}
EOF
"$fledge" check "$dir/a/main.fdg" | grep -q '^{"ok":true}$' || fail "check std use: $("$fledge" check "$dir/a/main.fdg")"
modes "$dir/a/main.fdg" 48

# 2. a file of the program with the name of a standard module: it comes first, with warning FDG2001
mkdir -p "$dir/b"
printf 'fn seven() -> int {\n    return 7\n}\n' > "$dir/b/random.fdg"
printf 'use random\nfn main() {\n    print(random.seven())\n}\n' > "$dir/b/main.fdg"
out=$("$fledge" check "$dir/b/main.fdg")
echo "$out" | grep -q '^{"ok":true,"warnings":\[{"code":"FDG2001","message":"random.fdg of this program hides the standard module random' || fail "check warning: $out"
"$fledge" run "$dir/b/main.fdg" 2>&1 >/dev/null | grep -q '"FDG2001"' || fail "run: no warning on stderr"
"$fledge" build "$dir/b/main.fdg" -o "$dir/bin" | grep -q '"output":.*"FDG2001"' || fail "build: no warning"
modes "$dir/b/main.fdg" 7
# the same when the shadowing file is used from another file of the program, and std is used next to it
mkdir -p "$dir/c"
printf 'fn nothing() -> int {\n    return 3\n}\n' > "$dir/c/image.fdg"
printf 'use image\nfn three() -> int {\n    return image.nothing()\n}\n' > "$dir/c/lib.fdg"
cat > "$dir/c/main.fdg" <<'EOF'
use lib
use window
fn main() {
    let w = window.offscreen(2, 2)?
    print(lib.three() + len(w.pixels))
}
EOF
modes "$dir/c/main.fdg" 19

# 3. the bench programs of crypto and postgres check, from the top folder and from their own
cd "$here/.." || exit 1
for f in bench/modules/crypto/*.fdg bench/modules/postgres/*.fdg; do
    [ "$("$fledge" check "$f")" = '{"ok":true}' ] || fail "check $f: $("$fledge" check "$f")"
    [ "$(cd "$(dirname "$f")" && "$fledge" check "$(basename "$f")")" = '{"ok":true}' ] || fail "check $f from its folder"
done
# a module this fledge does not have says so
printf 'use nosuchmodule\nfn main() {\n}\n' > "$dir/e.fdg"
"$fledge" check "$dir/e.fdg" | grep -q 'this fledge has no standard module nosuchmodule' || fail "no module: $("$fledge" check "$dir/e.fdg")"

# 4. a standard module without its `use` line; a file of the program and a name of the file's own come first
mkdir -p "$dir/f" "$dir/g"
printf 'fn main() {\n\tprint(math.max(1, 2)+len(json.write([math.floor(1.5)])))\n}\n' > "$dir/f/std.fdg"
[ "$("$fledge" check "$dir/f/std.fdg")" = '{"ok":true}' ] || fail "no use: $("$fledge" check "$dir/f/std.fdg")"
modes "$dir/f/std.fdg" 5
"$fledge" lint "$dir/f/std.fdg" | grep -q '"code"' && fail "lint without use: $("$fledge" lint "$dir/f/std.fdg")"
printf 'allow read:./data\n\nfn main() {\n\tprint(str(http.get("http://localhost:1/").status))\n}\n' > "$dir/f/net.fdg"
"$fledge" check "$dir/f/net.fdg" | grep -q '"ok":false' || fail "no use: allow does not hold"
# functions that the compiler makes, each alone in its program
printf 'struct P {\n\tx: int\n}\n\nfn main() {\n\tif let p = json.read(P, "{\\"x\\":3}") {\n\t\tprint(p.x)\n\t}\n}\n' > "$dir/f/read.fdg"
modes "$dir/f/read.fdg" 3
printf 'struct P {\n\tx: int\n}\n\nfn main() {\n\tprint(reflect.name(P)+str(len(reflect.encode(P { x: 1 }))))\n}\n' > "$dir/f/made.fdg"
modes "$dir/f/made.fdg" P4
printf 'struct P {\n\tx: int\n}\n\nfn main() {\n\tif let p = config.read(P, "none.toml") {\n\t\tprint(p.x)\n\t} else {\n\t\tprint("no file")\n\t}\n}\n' > "$dir/f/conf.fdg"
modes "$dir/f/conf.fdg" "no file"
# a field has the name of the module
printf 'struct Hit {\n\tmath: int\n\ttime: f64\n}\n\nfn main() {\n\tlet h = Hit { math: 3, time: math.sin(0.0) }\n\tprint(f64(h.math)+math.sqrt(4.0)+h.time)\n}\n' > "$dir/f/field.fdg"
modes "$dir/f/field.fdg" 5.0
# what a program may do is the same with and without the line: the same errors
for call in 'fs.write("x", "y")' 'process.run("ls", [])' 'process.env("HOME")' 'http.get("http://localhost:1/")'; do
    for head in "use ${call%%.*}" ''; do
        printf '%s\n' 'allow read:./data' "$head" 'fn main() {' "    let r = $call" '}' > "$dir/f/may.fdg"
        "$fledge" check "$dir/f/may.fdg" | grep -q '"FDG0018"' || fail "allow, $head $call: $("$fledge" check "$dir/f/may.fdg")"
    done
done
printf 'struct M {\n\tsqrt: f64\n}\n\nfn main() {\n\tlet math = M { sqrt: 3.0 }\n\tprint(math.sqrt)\n}\n' > "$dir/f/own.fdg"
modes "$dir/f/own.fdg" 3.0
printf 'use math as m\n\nfn main() {\n\tprint(m.sqrt(4.0)+m.sin(0.0))\n}\n' > "$dir/f/as.fdg"
modes "$dir/f/as.fdg" 2.0
# math.fdg of the program has no sqrt: an error, not the built-in
printf 'fn half(x: f64) -> f64 {\n\treturn x/2.0\n}\n' > "$dir/g/math.fdg"
for head in 'use math\n\n' ''; do
    printf "${head}fn main() {\\n\\tprint(math.sqrt(4.0))\\n}\\n" > "$dir/g/main.fdg"
    "$fledge" check "$dir/g/main.fdg" | grep -q '"FDG000[35]"' || fail "own math.fdg: $("$fledge" check "$dir/g/main.fdg")"
done

[ $bad = 0 ] && echo "std_shadow: all passed"
exit $bad
