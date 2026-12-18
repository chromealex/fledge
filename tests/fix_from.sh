#!/bin/bash
# `fledge fix` on loops, function headers, struct fields and library calls written as in other languages
# (src/foreign.rs, foreign_call in src/check.rs), and the pages spec/from/*.md checked against the compiler.
# Usage: tests/fix_from.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
# BEFORE AFTER: whole files; the fixes turn one into the other, and it compiles
file() {
    printf "$1" > a.fdg; printf "$2" > b.fdg
    "$fledge" fix a.fdg > out; cmp -s a.fdg b.fdg && "$fledge" check a.fdg > /dev/null || { echo "FAIL $1"; cat out; diff a.fdg b.fdg; bad=1; }
}
# STATEMENTS AFTER: the same inside main
body() {
    file "fn main() {\n\tlet xs = [1, 2]\n\tlet m = {\"a\": 1}\n\tlet s = \"4\"\n$1\n}\n" "fn main() {\n\tlet xs = [1, 2]\n\tlet m = {\"a\": 1}\n\tlet s = \"4\"\n$2\n}\n"
}
# STATEMENTS: an FDG0003 error without a fix
nofix() {
    printf "fn main() {\n\tlet xs = [1, 2]\n\tlet m = {\"a\": 1}\n$1\n}\n" > a.fdg
    "$fledge" check a.fdg > out && { echo "FAIL accepted: $1"; bad=1; }
    grep -q '"code":"FDG0003"' out && ! grep -q '"fix"' out || { echo "FAIL $1"; cat out; bad=1; }
}

# loops
body '\tfor (int i = 0; i < len(xs); i++) {\n\t\tprint(xs[i])\n\t}' '\tfor i in 0..len(xs) {\n\t\tprint(xs[i])\n\t}'
body '\tfor (let j = 1; j <= 3; ++j) {\n\t\tprint(j)\n\t}' '\tfor j in 1..4 {\n\t\tprint(j)\n\t}'
body '\tfor (var j = 0; j <= len(xs); j += 1) {\n\t\tprint(j)\n\t}' '\tfor j in 0..len(xs) + 1 {\n\t\tprint(j)\n\t}'
body '\tfor k := 0; k < 2; k = k + 1 {\n\t\tprint(k)\n\t}' '\tfor k in 0..2 {\n\t\tprint(k)\n\t}'
body '\tfor (const x of xs) {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tforeach (var x in xs) {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor (int x : xs) {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor (auto& x : xs) {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor _, x := range xs {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor (x in xs) {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor x in xs.iter() {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor x in &xs {\n\t\tprint(x)\n\t}' '\tfor x in xs {\n\t\tprint(x)\n\t}'
body '\tfor i, x in enumerate(xs) {\n\t\tprint(i + x)\n\t}' '\tfor i in 0..len(xs) {\n\t\tlet x = xs[i]\n\t\tprint(i + x)\n\t}'
body '\tfor (i, x) in xs.iter().enumerate() {\n\t\tprint(i + x)\n\t}' '\tfor i in 0..len(xs) {\n\t\tlet x = xs[i]\n\t\tprint(i + x)\n\t}'
body '\tfor (i, _) in xs.iter().enumerate() {\n\t\tprint(i)\n\t}' '\tfor i in 0..len(xs) {\n\t\tprint(i)\n\t}'
body '\tfor ((i, x) in xs.withIndex()) {\n\t\tprint(i + x)\n\t}' '\tfor i in 0..len(xs) {\n\t\tlet x = xs[i]\n\t\tprint(i + x)\n\t}'
body '\tfor (i, x) in xs.enumerated() {\n\t\tprint(i + x)\n\t}' '\tfor i in 0..len(xs) {\n\t\tlet x = xs[i]\n\t\tprint(i + x)\n\t}'
body '\tfor k, v in m.items() {\n\t\tprint(k)\n\t\tprint(v)\n\t}' '\tfor k in keys(m) {\n\t\tlet v = m[k]\n\t\tprint(k)\n\t\tprint(v)\n\t}'
body '\tfor (k, v) in &m {\n\t\tprint(v)\n\t}' '\tfor k in keys(m) {\n\t\tlet v = m[k]\n\t\tprint(v)\n\t}'
body '\tfor ((k, v) in m) {\n\t\tprint(v)\n\t}' '\tfor k in keys(m) {\n\t\tlet v = m[k]\n\t\tprint(v)\n\t}'
body '\tfor i in 0..<3 {\n\t\tprint(i)\n\t}' '\tfor i in 0..3 {\n\t\tprint(i)\n\t}'
body '\tfor i in 0...3 {\n\t\tprint(i)\n\t}' '\tfor i in 0..4 {\n\t\tprint(i)\n\t}'
body '\tfor i in 0..=len(xs) {\n\t\tprint(i)\n\t}' '\tfor i in 0..len(xs) + 1 {\n\t\tprint(i)\n\t}'
body '\tfor (i in 0 until 3) {\n\t\tprint(i)\n\t}' '\tfor i in 0..3 {\n\t\tprint(i)\n\t}'
body '\tfor (i in 1..3) {\n\t\tprint(i)\n\t}' '\tfor i in 1..4 {\n\t\tprint(i)\n\t}'
body '\tvar n = 3\n\tfor n > 0 {\n\t\tn -= 1\n\t}' '\tvar n = 3\n\twhile n > 0 {\n\t\tn -= 1\n\t}'
body '\tfor {\n\t\tbreak\n\t}' '\twhile true {\n\t\tbreak\n\t}'
nofix '\tfor (int i = len(xs) - 1; i >= 0; i--) {\n\t\tprint(i)\n\t}'
nofix '\tfor i, x := range xs {\n\t\tprint(i + x)\n\t}'
# names called range, and Fledge's own loops, stay
file 'fn main() {\n\tfor range in [2, 10] {\n\t\tprint(range)\n\t}\n\tfor i in 0..2 {\n\t\tprint(i)\n\t}\n}\n' 'fn main() {\n\tfor range in [2, 10] {\n\t\tprint(range)\n\t}\n\tfor i in 0..2 {\n\t\tprint(i)\n\t}\n}\n'

# function headers
file 'function add(a: number, b: number): number {\n\treturn a + b\n}\nfn main() {\n\tprint(add(1.0, 2.0))\n}\n' 'fn add(a: f64, b: f64) -> f64 {\n\treturn a + b\n}\nfn main() {\n\tprint(add(1.0, 2.0))\n}\n'
file 'func sub(a int, b int) int {\n\treturn a - b\n}\nfunc main() {\n\tprint(sub(1, 2))\n}\n' 'fn sub(a: int, b: int) -> int {\n\treturn a - b\n}\nfn main() {\n\tprint(sub(1, 2))\n}\n'
file 'fun mul(a: Int, b: Int): Int {\n\treturn a * b\n}\nfun main() {\n\tprint(mul(2, 3))\n}\n' 'fn mul(a: int, b: int) -> int {\n\treturn a * b\n}\nfn main() {\n\tprint(mul(2, 3))\n}\n'
file 'def neg(a: int) -> int {\n\treturn -a\n}\nfn main() {\n\tprint(neg(1))\n}\n' 'fn neg(a: int) -> int {\n\treturn -a\n}\nfn main() {\n\tprint(neg(1))\n}\n'
file 'pub fn id(a: &str) -> String {\n\treturn a.to_string()\n}\nfn main() {\n\tprint(id("x"))\n}\n' 'fn id(a: str) -> str {\n\treturn str(a)\n}\nfn main() {\n\tprint(id("x"))\n}\n'
file 'static int twice(int a) {\n\treturn a * 2\n}\npublic static void main(String[] args) {\n\tprint(twice(2))\n}\n' 'fn twice(a: int) -> int {\n\treturn a * 2\n}\nfn main() {\n\tprint(twice(2))\n}\n'
file 'func plus(_ a: Int, to b: Int) -> Int {\n\treturn a + b\n}\nfn main() {\n\tprint(plus(1, 2))\n}\n' 'fn plus(a: int, b: int) -> int {\n\treturn a + b\n}\nfn main() {\n\tprint(plus(1, 2))\n}\n'
file 'int main(void) {\n\tprint(1)\n}\n' 'fn main() {\n\tprint(1)\n}\n'

# structs
file 'pub struct P {\n\tpub x: i32,\n\tpub y: i32,\n}\nfn main() {\n\tprint(P { x: 1, y: 2 }.x)\n}\n' 'struct P {\n\tx: i32,\n\ty: i32,\n}\nfn main() {\n\tprint(P { x: 1, y: 2 }.x)\n}\n'
file 'struct Q {\n\tint a;\n\tString s;\n}\nfn main() {\n\tprint(Q { a: 1, s: "a" }.a)\n}\n' 'struct Q {\n\ta: int\n\ts: str\n}\nfn main() {\n\tprint(Q { a: 1, s: "a" }.a)\n}\n'
file 'type R struct {\n\tName string\n\tAge  int\n}\nfn main() {\n\tprint(R { Name: "a", Age: 3 }.Age)\n}\n' 'struct R {\n\tName: str\n\tAge: int\n}\nfn main() {\n\tprint(R { Name: "a", Age: 3 }.Age)\n}\n'
file 'struct S {\n\tvar x: Double\n\tlet y: Int\n}\nfn main() {\n\tprint(S { x: 1.0, y: 2 }.y)\n}\n' 'struct S {\n\tx: f64\n\ty: int\n}\nfn main() {\n\tprint(S { x: 1.0, y: 2 }.y)\n}\n'

# calls of other libraries, constructors
body '\tlet n = Integer.parseInt(s) + parseInt(s) + int.Parse(s) + strconv.Atoi(s)\n\tconsole.log(n)\n\tSystem.out.println(s)\n\tConsole.WriteLine(n, s)\n\tfmt.Println()' '\tlet n = int(s) + int(s) + int(s) + int(s)\n\tprint(n)\n\tprint(s)\n\tprint($"{n} {s}")\n\tprint("")'
body '\tlet x = Double.parseDouble("1.5") + parseFloat(s) + Math.max(1.0, 2.0) + Math.Sqrt(4.0)\n\tprint(x)' '\tlet x = f64("1.5") + f64(s) + max(1.0, 2.0) + sqrt(4.0)\n\tprint(x)'
body '\tlet w = strings.Split("a,b", ",")\n\tprint(string.Join("-", w) + strings.ToUpper(s) + s.ToLower() + s.Trim())' '\tlet w = split("a,b", ",")\n\tprint(join(w, "-") + upper(s) + lower(s) + trim(s))'
body '\tif s.isEmpty() || xs.is_empty() || !m.isEmpty() {\n\t\tprint(s.clone())\n\t}' '\tif (len(s) == 0) || (len(xs) == 0) || !(len(m) == 0) {\n\t\tprint(s)\n\t}'
body '\tlet c = xs.clone()\n\tc.add(3)\n\tprint(len(Object.keys(m)))\n\tSystem.exit(0)' '\tlet c = copy(xs)\n\tpush(c, 3)\n\tprint(len(keys(m)))\n\texit(0)'
file 'struct Point {\n\tx: f64\n\ty: f64\n}\nfn main() {\n\tlet p = Point(1.0, 2.0)\n\tlet q = new Point(2.0, 3.0)\n\tlet r = Point::new(3.0, 4.0)\n\tprint(p.x + q.y + r.x)\n}\n' 'struct Point {\n\tx: f64\n\ty: f64\n}\nfn main() {\n\tlet p = Point { x: 1.0, y: 2.0 }\n\tlet q = Point { x: 2.0, y: 3.0 }\n\tlet r = Point { x: 3.0, y: 4.0 }\n\tprint(p.x + q.y + r.x)\n}\n'

# values chosen by a condition, conversions, declarations, Go types, small words
file 'fn sign(n: int) -> str {\n\treturn n > 0 ? "plus" : "minus"\n}\nfn main() {\n\tlet n = 3\n\tlet a = n > 2 ? 1 : 2\n\tlet b = 1 if n > 2 else 2\n\tlet c = if (n > 2) 1 else 2\n\tlet d = if n > 2 { 1 } else { 2 }\n\tlet o: int? = none\n\tlet e = o ?: 5\n\tprint(sign(a + b + c + d + e))\n}\n' 'fn sign(n: int) -> str {\n\treturn match n > 0 { true => "plus", false => "minus" }\n}\nfn main() {\n\tlet n = 3\n\tlet a = match n > 2 { true => 1, false => 2 }\n\tlet b = match n > 2 { true => 1, false => 2 }\n\tlet c = match n > 2 { true => 1, false => 2 }\n\tlet d = match n > 2 { true => 1, false => 2 }\n\tlet o: int? = none\n\tlet e = o ?? 5\n\tprint(sign(a + b + c + d + e))\n}\n'
body '\tlet x = 2.5\n\tlet f = x as int + len(xs) as i64\n\tvar g int = 5\n\th := 6\n\tprint(f + g + h)' '\tlet x = 2.5\n\tlet f = int(x) + long(len(xs))\n\tvar g: int = 5\n\tlet h = 6\n\tprint(f + g + h)'
body '\tval n = 2\n\tlocal k = 3\n\tint a = 5\n\tString t = "x"\n\tint[] ys = [1]\n\tfinal double d = 2.5\n\tList<String> w = ["a"]\n\tprint(n + k + a + len(t) + len(ys) + len(w))\n\tprint(d)' '\tlet n = 2\n\tlet k = 3\n\tvar a: int = 5\n\tvar t: str = "x"\n\tvar ys: [int] = [1]\n\tlet d: double = 2.5\n\tvar w: [str] = ["a"]\n\tprint(n + k + a + len(t) + len(ys) + len(w))\n\tprint(d)'
body '\tlet ys: []int = [1]\n\tlet w: map[string]int = {"a": 1}\n\tprint(len(ys) + len(w))' '\tlet ys: [int] = [1]\n\tlet w: {str: int} = {"a": 1}\n\tprint(len(ys) + len(w))'
body '\tloop {\n\t\tbreak\n\t}\n\tif len(xs) ~= 3 {\n\t\tprint(1)\n\t} elif len(xs) > 1 {\n\t\tprint(2)\n\t} elsif len(xs) > 0 {\n\t\tprint(3)\n\t}' '\twhile true {\n\t\tbreak\n\t}\n\tif len(xs) != 3 {\n\t\tprint(1)\n\t} else if len(xs) > 1 {\n\t\tprint(2)\n\t} else if len(xs) > 0 {\n\t\tprint(3)\n\t}'
body '\tm.insert("b", 2)\n\tm.put("c", 3)\n\tprint(len(m), "x")\n\tprint()\n\tconsole.log("a", "b")' '\tm["b"] = 2\n\tm["c"] = 3\n\tprint($"{len(m)} x")\n\tprint("")\n\tprint("a b")'
body '\tlet n = 3\n\tprintf("%%d items: %%s {a}\\n", n, s)\n\tlet t = fmt.Sprintf("n=%%v", n) + String.format("%%s!", s) + sprintf("%%d", n)\n\tfmt.Printf("%%d\\n", n)\n\tprint(t)' '\tlet n = 3\n\tprint($"{n} items: {s} {{a}}")\n\tlet t = $"n={n}" + $"{s}!" + $"{n}"\n\tprint($"{n}")\n\tprint(t)'
file 'fn f(n: int) -> str {\n\treturn when (n) {\n\t\t1 -> "one"\n\t\telse -> "many"\n\t}\n}\nfn main() {\n\tprint(f(2))\n}\n' 'fn f(n: int) -> str {\n\treturn match (n) {\n\t\t1 => "one"\n\t\t_ => "many"\n\t}\n}\nfn main() {\n\tprint(f(2))\n}\n'

# the ports made by agents from the pages (experiments/from) still print what the originals print
for p in python:orders javascript:logs rust:ledger go:words csharp:grades java:library c:maze lua:quest php:cart swift:todo ruby:events; do
    "$fledge" run "$root/experiments/from/ports/${p%%:*}.fdg" 2>&1 | cmp -s - "$root/experiments/from/expected/${p#*:}.txt" || { echo "FAIL port ${p%%:*}"; bad=1; }
done
# the pages: each is `fledge spec from-NAME`, and its code compiles
for p in python:python js:javascript ts:javascript rust:rust go:go csharp:csharp java:java kotlin:java c:c cpp:c lua:lua php:php swift:swift ruby:ruby; do
    "$fledge" spec "from-${p%%:*}" | cmp -s - "$root/spec/from/${p#*:}.md" || { echo "FAIL fledge spec from-${p%%:*}"; bad=1; }
done
python3 "$root/tools/from_check.py" "$fledge" "$root"/spec/from/*.md > out || { grep FAIL out; bad=1; }
[ $bad = 0 ] && echo "fix_from: all passed"
exit $bad
