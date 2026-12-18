#!/bin/bash
# Checks `fledge fmt`: tabs per block level, strings untouched, idempotent, and every .fdg of the repo formatted.
# Usage: tests/fmt.sh [path to fledge]
repo=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

# spaces become one tab per level; blanks at line ends and extra empty lines at the end go
printf 'fn main() {\n  let n = 1   \n  if n > 0 {\n          print(n)\n  } else {\n    print(0)\n  }\n  let x = n +\n2\n  let v = [\n      1,\n  ]\n}\n\n\n' > a.fdg
printf 'fn main() {\n\tlet n = 1\n\tif n>0 {\n\t\tprint(n)\n\t} else {\n\t\tprint(0)\n\t}\n\tlet x = n +\n\t\t2\n\tlet v = [\n\t\t1,\n\t]\n}\n' > want.fdg
out=$("$fledge" fmt --check a.fdg) && fail "--check accepted a.fdg"
[ "$out" = '{"ok":false,"unformatted":["a.fdg"]}' ] || fail "--check output: $out"
"$fledge" fmt a.fdg > /dev/null
cmp -s a.fdg want.fdg || { fail "fmt"; diff a.fdg want.fdg; }
cp a.fdg once.fdg; "$fledge" fmt a.fdg > /dev/null
cmp -s a.fdg once.fdg || fail "fmt is not idempotent"
[ "$("$fledge" fmt --check a.fdg)" = '{"ok":true,"formatted":[]}' ] || fail "--check after fmt"

# verbatim strings over lines keep every byte, also blanks and braces; code after them is formatted
printf 'fn main() {\n    let n = 2\n    let s = $@"a {n}  \n      {{ ""x""   \n  }}"\n        print(s)  \n    print("{ x" + @"\\" + $"{n} {{")\n}\n' > v.fdg
printf 'fn main() {\n\tlet n = 2\n\tlet s = $@"a {n}  \n      {{ ""x""   \n  }}"\n\tprint(s)\n\tprint("{ x"+@"\\"+$"{n} {{")\n}\n' > vwant.fdg
before=$("$fledge" run v.fdg)
"$fledge" fmt v.fdg > /dev/null
cmp -s v.fdg vwant.fdg || { fail "verbatim string"; diff v.fdg vwant.fdg; }
[ "$("$fledge" run v.fdg)" = "$before" ] || fail "fmt changed what v.fdg prints"
cp v.fdg once.fdg; "$fledge" fmt v.fdg > /dev/null
cmp -s v.fdg once.fdg || fail "fmt of v.fdg is not idempotent"

# no blanks around binary operators; they stay around assignments, `=>`, `->`, after `,` and in `a- -b`
printf 'fn f(a, b: int) -> int {\n\tvar x = a + b * (a - -b) %% 7\n\tx += a << 2 | b\n\tx++\n\tif x >= 3 && !(a == b) || x %% 4 != 1 { x -= 1 } // a + b\n\treturn match x { 1 | 2 => -x, _ => x / 2 }\n}\nfn main() { print(f(5, 3) + 1 > 2) }\n' > o.fdg
printf 'fn f(a, b: int) -> int {\n\tvar x = a+b*(a- -b)%%7\n\tx += a<<2|b\n\tx++\n\tif x>=3&&!(a==b)||x%%4!=1 { x -= 1 } // a + b\n\treturn match x { 1|2 => -x, _ => x/2 }\n}\nfn main() { print(f(5, 3)+1>2) }\n' > owant.fdg
before=$("$fledge" run o.fdg)
"$fledge" fmt o.fdg > /dev/null
cmp -s o.fdg owant.fdg || { fail "operators"; diff o.fdg owant.fdg; }
[ "$("$fledge" run o.fdg)" = "$before" ] || fail "fmt changed what o.fdg prints"

# tabs are blanks everywhere, and a column counts a tab as one character
printf 'fn main() {\n\tlet\tx =\t1\n\tprint(x +\t"a")\n}\n' > t.fdg
"$fledge" check t.fdg | grep -qF '"at":"3:8-' || { fail "column after tabs"; "$fledge" check t.fdg; }

# every .fdg of the repository is formatted
cd "$repo" || exit 1
out=$(git ls-files -z '*.fdg' | xargs -0 "$fledge" fmt --check) || fail "files not formatted (run fledge fmt): $out"
[ $bad = 0 ] && echo "fmt tests passed"
exit $bad
