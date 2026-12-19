#!/bin/bash
# Features of the language inside each other, in every mode; tools/difffuzz/combofuzz.py makes random ones.
# combos/names: two files whose structs, enums, interfaces and functions have the same names.
# combos/derive: json and reflect of enums whose first or every variant holds a value, in T?, arrays, maps, structs.
# Usage: tests/combos.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*" | head -c 600; echo; bad=1; }
same() { # file: prints the same in every mode, into $dir/run
    "$fledge" run "$1" > "$dir/run" 2>&1 || fail "run $1: $(tail -3 "$dir/run")"
    "$fledge" run --interpret "$1" > "$dir/vm" 2>&1
    cmp -s "$dir/run" "$dir/vm" || fail "--interpret $1: $(diff "$dir/run" "$dir/vm" | head -4)"
    "$fledge" build --release "$1" -o "$dir/prog" > "$dir/log" 2>&1 && "$dir/prog" 2>&1 | tr -d '\r' > "$dir/rel"
    cmp -s "$dir/run" "$dir/rel" || fail "release $1: $(head -c 300 "$dir/log")"
}
same "$here/combos/names/ops.fdg"
cmp "$dir/run" "$here/combos/names/want.txt" || fail "names"
for f in "$here"/combos/derive/*.fdg; do
    same "$f"
    grep -q '^ERR\|^BAD\|false$' "$dir/run" && fail "${f##*/}: $(grep -m3 '^ERR\|^BAD\|false$' "$dir/run")"
    [ "$(grep -c ' true$' "$dir/run")" = 14 ] || fail "${f##*/}: $(grep -c ' true$' "$dir/run") of 14 values came back"
done
# combofuzz, seed 106312: the release build once gave something else, and not again in thousands of runs
same "$here/combos/seed106312/main.fdg"
[ "$(cat "$dir/run")" = "$(printf '2.5\nb\n2\n{"Two":[0]}')" ] || fail "seed106312: $(cat "$dir/run")"
# what check says
cd "$dir" || exit 1
says() { # file text, expected part of the output
    printf '%b' "$1" > e.fdg
    "$fledge" check e.fdg > out 2>&1
    grep -qF -e "$2" out || fail "$1: $(cat out)"
}
ok='{"ok":true}'
says 'use json\nenum E { A(E, E) }\nfn main() {\n\tprint(if_ok(json.read(E, "1") ?? none_of()))\n}\nfn if_ok(e: E) -> int {\n\treturn 1\n}\nfn none_of() -> E {\n\treturn none_of()\n}\n' 'json cannot read `E`: each value of it holds another E, without end'
says 'use reflect\nfn f(b: [u8]) -> int! {\n\treturn len(reflect.encode(reflect.decode(int, b)?))+len(reflect.encode(reflect.decode(int, b) ?? 1))\n}\nfn main() {\n}\n' "$ok"
says 'use reflect\nfn main() {\n\tprint(len(reflect.encode(5 ?? 1)))\n}\n' '"code":"FDG0006","message":"`??` gives the value on its left'
says 'use reflect\nfn main() {\n\tprint(len(reflect.encode(nothing) ?? 1))\n}\n' 'unknown name `nothing`'
says 'use json\nstruct R {\n\tx: int\n}\nfn main() {\n\tprint(json.write(json.read([int?], "[null, 1]") ?? []))\n}\n' "$ok"
says 'struct Box[T] {\n\tv: T\n}\nfn f() -> Box[int]! {\n\treturn Box { v: 1 }\n}\nenum E { Bad }\nfn g() -> Box[str]!E {\n\treturn Box { v: "" }\n}\nfn main() {\n}\n' "$ok"
# an instance of a generic struct as the type to read
says 'use json\nuse reflect\nstruct Box[T] {\n\tv: T\n}\nfn f() -> int! {\n\tlet b = json.read(Box[int], "{}")?\n\tlet c = reflect.decode([Box[str]], reflect.encode([Box { v: "a" }]))?\n\treturn b.v+len(c[0].v)\n}\nfn main() {\n\tprint(f() ?? 0)\n}\n' "$ok"
# a match that names every type of an interface still has its `_`: more types may come
says 'interface A {\n\tfn f(s: Self) -> int\n}\nstruct P {\n\tx: int\n}\nimpl A for P {\n\tfn f(p: P) -> int {\n\t\treturn 1\n\t}\n}\nfn main() {\n\tlet xs: [A] = [P { x: 1 }]\n\tlet k = match xs[0] {\n\t\tP(p) => p.x\n\t\t_ => 5\n\t}\n\tprint(k)\n}\n' "$ok"
says 'use json\nfn main() {\n\tprint(json.read(int?, "1"))\n}\n' 'put the `T?` into a struct'
says 'struct Box[T] {\n\tv: T\n}\nfn f() -> Box[int]! {\n\treturn Box { v: 1 }\n}\nfn main() {\n}\n' "$ok"
if command -v python3 > /dev/null; then
    out=$(python3 "$here/../tools/difffuzz/combofuzz.py" --fledge "$fledge" --programs 16 --seed 1 --release-every 1000000 --out "$dir/combo" 2>&1) || fail "combofuzz: $out"
else
    echo "SKIP combofuzz: no python3"
fi
[ $bad = 0 ] && echo "features inside each other: ok"
exit $bad
