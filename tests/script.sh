#!/bin/bash
# `fledge FILE ARGS` and files that start with `#!/usr/bin/env fledge`.
# Usage: tests/script.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
same() { [ "$2" = "$3" ] || { echo "FAIL $1: got"; echo "$2"; echo "wanted"; echo "$3"; bad=1; }; }

printf '#!/usr/bin/env fledge\nuse lib\n// prints its arguments\nfn main() {\n    print(lib.twice(len(args())))\n    for a in args() {\n        print(a)\n    }\n}\n' > hello
printf '#!/usr/bin/env fledge\nfn twice(x: int) -> int {\n    return x * 2\n}\ntest "twice" {\n    assert twice(2) == 4\n}\n' > lib.fdg
chmod +x hello
same "file as command" "$("$fledge" hello a --release -o x)" "$(printf '8\na\n--release\n-o\nx')"
same "run" "$("$fledge" run hello b)" "$(printf '2\nb')"
cp hello hello.fdg
same ".fdg" "$("$fledge" hello.fdg)" "0"
same "check" "$("$fledge" check hello)" '{"ok":true}'
same "test" "$("$fledge" test --all lib.fdg)" '{"ok":true,"passed":1,"failed":0,"tests":[{"name":"twice","ok":true}]}'
same "outline" "$("$fledge" outline hello)" "$(printf '#!/usr/bin/env fledge\nuse lib\n// prints its arguments\nfn main()')"
mkdir bin && ln -s "$fledge" bin/fledge
same "#! line" "$(PATH="$PWD/bin:$PATH" ./hello q)" "$(printf '2\nq')"
"$fledge" build hello.fdg -o built > /dev/null && same "build" "$(./built z)" "$(printf '2\nz')"

# lines count from the first line of the file, the `#!` line too
printf '#!/usr/bin/env fledge\nfn main() {\n    print([1][3 - len(args())])\n}\n' > e.fdg
same "runtime error" "$("$fledge" e.fdg 2>&1)" '{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 3 is out of range for length 1","at":"3"}}'
# fix keeps the line, also when it moves a `use` to the top
printf '#!/usr/bin/env fledge\nfn main() {\n    let mut x = lib.twice(1);\n    print(x)\n}\nuse lib\n' > f.fdg
"$fledge" fix f.fdg > /dev/null
same "fix" "$(cat f.fdg)" "$(printf '#!/usr/bin/env fledge\nuse lib\nfn main() {\n    var x = lib.twice(1)\n    print(x)\n}')"
same "fixed runs" "$("$fledge" f.fdg)" "2"
# only on the first line
printf 'fn main() {\n}\n#!/usr/bin/env fledge\n' > g.fdg
"$fledge" check g.fdg > out && { echo "FAIL #! below the first line is accepted"; bad=1; }
exit $bad
