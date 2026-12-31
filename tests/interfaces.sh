#!/bin/bash
# Errors of operators and interfaces (spec/interfaces.md, EXPERIMENTAL): code and message of each wrong program.
# Usage: tests/interfaces.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
pre='interface Shape {\n\tfn area(s: Self) -> f64\n\tfn name(s: Self) -> str {\n\t\treturn "shape"\n\t}\n}\nstruct C {\n\tr: f64\n}\nstruct P {\n\tx: long\n}\n'
area='impl Shape for C {\n\tfn area(c: C) -> f64 {\n\t\treturn c.r\n\t}\n}\n'
# bad TEXT CODE MESSAGE: the program (after $pre) has an error with this code and message
bad() {
	printf "$pre$1" > a.fdg
	"$fledge" check a.fdg > out && { echo "FAIL accepted: $1"; bad=1; }
	grep -q "\"code\":\"$2\"" out && grep -qF -- "$3" out || { echo "FAIL $1"; cat out; bad=1; }
}
bad 'impl Shape for C {\n}\n' FDG0016 '`impl Shape for C` lacks fn area(s: C) -> f64'
bad 'impl Shape for C {\n\tfn area(c: C) -> int {\n\t\treturn 1\n\t}\n}\n' FDG0016 '`area` of `impl Shape for C` must be fn area(s: C) -> f64, as in the interface'
bad "$area"'impl Shape for P {\n\tfn area(p: P) -> f64 {\n\t\treturn 1.0\n\t}\n\tfn size(p: P) -> int {\n\t\treturn 1\n\t}\n}\n' FDG0016 '`size` is not a function of Shape; write it outside the impl'
bad 'impl Shap for C {\n\tfn area(c: C) -> f64 {\n\t\treturn 1.0\n\t}\n}\n' FDG0005 'unknown interface `Shap`; did you mean `Shape`?'
bad 'interface Holder {\n\tfn fill(s: Self, a: long, b: long)\n}\nimpl Holder for P {\n\tfn fill(s: P, a: long) {\n\t\ts.x = a\n\t}\n}\nfn main() {\n\tfill(P { x: 1 }, 2, 3)\n}\n' FDG0016 '`fill` of `impl Holder for P` must be fn fill('
bad "$area$area" FDG0004 '`Shape` is already implemented for C'
bad "$area"'fn main() {\n\tprint(area(P { x: 1 }))\n}\n' FDG0016 'P does not implement Shape, so `area` cannot take it; add `impl Shape for P { ... }`'
bad "$area"'fn main() {\n\tlet s: Shape = P { x: 1 }\n}\n' FDG0006 '`s` must be Shape, found P'
bad "$area"'fn f[T: Shape](x: T) -> f64 {\n\treturn area(x)\n}\nfn main() {\n\tprint(f(P { x: 1 }))\n}\n' FDG0016 '`T` of `f` must implement Shape; P does not'
bad "$area"'fn f[T](x: T) -> f64 {\n\treturn area(x)\n}\n' FDG0016 '`area` needs `T` to implement Shape; add the constraint: T: Shape'
bad 'interface Q {\n\tfn q(a: int) -> int\n}\n' FDG0006 'the first parameter of a function of an interface is the value itself, of type Self'
bad 'interface Q[T] {\n\tfn q(a: Self) -> int\n}\n' FDG0002 'an interface takes no type parameters'
bad 'trait Q {\n\tfn q(s: Self) -> int\n}\n' FDG0003 'write `interface`'
bad 'impl C {\n\tfn area(c: C) -> f64 {\n\t\treturn 1.0\n\t}\n}\n' FDG0002 'there are no methods'
bad "$area"'impl Shape for P {\n\tfn area(p: P) -> f64 {\n\t\treturn 1.0\n\t}\n}\nfn main() {\n\tlet s: Shape = P { x: 1 }\n\tmatch s {\n\t\tC(c) => print(c.r)\n\t\tP(p) => print(p.x)\n\t}\n}\n' FDG0008 'a `match` on a value of an interface needs `_ => ...`'
bad "$area"'extern fn f(s: Shape)\n' FDG0006 'C takes numbers, bool, str, ptr, function values, and arrays of numbers or ptr, not Shape'
two='interface A {\n\tfn tag(s: Self) -> str\n}\ninterface B {\n\tfn tag(s: Self) -> str\n}\nimpl A for P {\n\tfn tag(p: P) -> str {\n\t\treturn "a"\n\t}\n}\nimpl B for P {\n\tfn tag(p: P) -> str {\n\t\treturn "b"\n\t}\n}\n'
bad "$two"'fn main() {\n\tprint(tag(P { x: 1 }))\n}\n' FDG0016 'P has a function `tag` of A and B; say which with a value of the interface: let x: A = ...'
bad "$two"'fn f[T: A + B](x: T) -> str {\n\treturn tag(x)\n}\n' FDG0016 'T has a function `tag` of A and B; call it in a function with one of them: fn f[T: A](x: T)'
bad "$(echo "$two" | sed 's/tag(s: Self)/tag(s: Self, o: Self)/g; s/tag(p: P)/tag(p: P, o: P)/g')"'fn main() {\n\tprint(tag(P { x: 1 }, P { x: 1 }))\n}\n' FDG0016 'P has a function `tag` of A and B; call it in a function with one of them: fn f[T: A](x: T)'
# operators
bad 'fn +(a: P, b: P) -> P {\n\treturn P { x: a.x + b.x }\n}\nfn main() {\n\tlet a = P { x: 1 }\n\tprint((a - a).x)\n}\n' FDG0006 'there is no operator `-` for P; define it: fn -(a: P, b: P) -> P'
bad 'fn main() {\n\tlet a = P { x: 1 }\n\tprint(a >= a)\n}\n' FDG0006 'there is no operator `>=` for P; define it: fn <(a: P, b: P) -> bool (`>=` comes from `<`)'
bad 'fn +(a: P, b: P) -> P {\n\treturn a\n}\nfn +(a: P, b: P) -> P {\n\treturn a\n}\n' FDG0004 'operator `+` of (P, P) is already defined'
bad 'fn +(a: int, b: int) -> int {\n\treturn 1\n}\n' FDG0006 '`+` of numbers, bool and str is built in'
bad 'fn +(a: P) -> P {\n\treturn a\n}\n' FDG0006 '`+` takes two parameters'
bad 'fn !=(a: P, b: P) -> bool {\n\treturn true\n}\n' FDG0002 '`!=` comes from `==`'
bad 'fn ==(a: P, b: P) -> int {\n\treturn 1\n}\n' FDG0006 '`==` takes two values of one type and returns bool'
bad 'fn +[T](a: T, b: T) -> T {\n\treturn a\n}\n' FDG0002 'an operator cannot be generic'
bad 'fn [](p: P, i: int) -> long {\n\treturn p.x\n}\nfn main() {\n\tlet p = P { x: 1 }\n\tp[0] = 5\n}\n' FDG0006 'P has `[]` to read items but no `[]=` to store them'
bad 'fn *(a: P, k: long) -> P {\n\treturn P { x: a.x * k }\n}\nfn main() {\n\tlet p = P { x: 1 }\n\tprint((p * "a").x)\n}\n' FDG0006 'there is no operator `*` for P and str; there is `*` for (P, long)'
# programs that work: an interface named like another language's constraint, and the interface page
printf 'interface Num {\n\tfn *(a: Self, b: Self) -> Self\n}\nimpl Num for long {}\nfn sq[T: Num](x: T) -> T {\n\treturn x * x\n}\nfn main() {\n\tprint(sq(long(7)))\n}\n' > a.fdg
[ "$("$fledge" run a.fdg 2>&1)" = 49 ] || { echo "FAIL interface Num"; "$fledge" run a.fdg; bad=1; }
"$fledge" spec interfaces | grep -q '^# Operators and interfaces' || { echo "FAIL fledge spec interfaces"; bad=1; }
[ $bad = 0 ] && echo "interfaces: all passed"
exit $bad
