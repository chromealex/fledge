"""Tasks of the agent test of operators and interfaces: each asks for one program, main.fdg, whose output must be
exactly `out`. The agent sees SPEC.md, spec/interfaces.md, spec/generics.md and TASK.md, and cannot run anything."""

TASKS = {
    "t1-money": ("""Write a struct `Money` with one field `cents: long`. Give it the operators `+` and `-` (Money with
Money), `*` (Money times long), `==` and `<`. Write `fn show(m: Money) -> str` that gives "12.05" for 1205 cents
(always two digits after the dot; only non-negative amounts are shown). In main: let a = 12.50, b = 3.75 (as
Money); print show(a + b), show(a - b), show(b * 3), then print whether a < b, a > b, a == a, a != b (each with
print, which writes true or false), then sum the prices 1.99, 0.01, 10.00 with `+=` into a total starting at
0 and print show(total).""",
     "16.25\n8.75\n11.25\nfalse\ntrue\ntrue\ntrue\n12.00\n"),
    "t2-shapes": ("""Write an interface `Shape` with `area` (f64) and `perimeter` (f64), and a function `label` with a
default that returns "shape". Implement it for `Circle` (radius r; use 3.0 for pi), `Square` (side a) and
`Rect` (w, h); only Square gives its own label, "square". In main, make an array of Shape values holding
Circle r=1, Square a=2, Rect w=2 h=5, in this order; for each print `<label> <area> <perimeter>` (print the
f64 values as str(x) gives them), then print the sum of all areas.""",
     "shape 3.0 6.0\nsquare 4.0 8.0\nshape 10.0 14.0\n17.0\n"),
    "t3-best": ("""Write an interface `Scored` with `fn score(x: Self) -> int`. Implement it for `Player` (name: str,
points: int; score is points) and for `Team` (players: [Player]; score is the sum of their points). Write ONE
generic function `best` that takes an array of any type that implements Scored and returns the item with the
highest score (the first one on ties). In main print the name of the best of three players
(ann 7, bob 9, cy 9), then the score of the best of two teams: [ann 7, bob 9] and [cy 9, dan 1, eve 8].""",
     "bob\n18\n"),
    "t4-vec": ("""Write a struct `Vec3` (x, y, z: f64) with operators `+`, `-` (both Vec3 with Vec3), `*` (Vec3 times
f64), unary `-` and `==`, and functions dot and length (sqrt of dot with itself). In main: a = (1, 2, 2),
b = (3, 0, 4). Print length(a), length(b), dot(a, b). Then start p at (0, 0, 0) and add a to it four times
with `+=`; print p.x, p.y, p.z. Print whether -a + a == (0, 0, 0). Print length(a * 2.0 - b).""",
     "3.0\n5.0\n11.0\n4.0\n8.0\n8.0\ntrue\n4.123105625617661\n"),
    "t5-grid": ("""Write a struct `Grid` with width w, height h and cells: [int] (w*h items, row after row). Give it
the operators `[]` reading the cell at index i, and `[]=` storing it, so that `g[i]` and `g[i] = v` work, and a
function `at(g: Grid, x: int, y: int) -> int`. In main make a 3x2 grid of zeros, set g[0] = 5, add 2 to g[4]
three times with `+=`, then set every cell i to g[i] + i in a loop over all cells. Print all cells, one per line,
then print at(g, 1, 1).""",
     "5\n1\n2\n3\n10\n5\n10\n"),
    "t6-logger": ("""Write an interface `Logger` with `fn log(l: Self, msg: str)`, `fn lines(l: Self) -> int`, and
a default `fn warn(l: Self, msg: str)` that logs "WARN " + msg. Implement it for `MemLog` (keeps every message
in an array; lines is how many it has) and `CountLog` (keeps only a count; lines is the count; its log does
nothing else). Write `fn run(all: [Logger])` that logs "start" to each, then warns "low disk" to each. In main
create one MemLog and one CountLog, call run with both, then print the lines of each, and print every message
the MemLog kept, one per line.""",
     "2\n2\nstart\nWARN low disk\n"),
    "t7-power": ("""Write an interface `Num` that lists the operator `*` (two values of the type, giving the type).
Implement it for `long` and for a struct `Mod7` (v: int; product is (a.v * b.v) % 7). Write ONE generic function
`power` that takes x of any type T that implements Num, an exponent n: int >= 0 and the value `one` of T, and
returns x to the power n by repeated multiplication. In main print power(long(3), 13, long(1)), then the v of
power(Mod7 { v: 3 }, 13, Mod7 { v: 1 }), then the v of power(Mod7 { v: 5 }, 0, Mod7 { v: 1 }).""",
     "1594323\n3\n1\n"),
    "t8-events": ("""Write an interface `Event` with `fn describe(e: Self) -> str`. Implement it for `Click`
(x, y: int; "click at X,Y"), `Key` (code: str; "key CODE") and `Tick` (no fields would be an empty struct, so give
it n: int; "tick N"). In main build an array of Event values: Click 3,4; Key "a"; Tick 1; Click 0,0; Key "b".
Print describe of each. Then count how many of them are Clicks with a `match` on the value and print the count.""",
     "click at 3,4\nkey a\ntick 1\nclick at 0,0\nkey b\n2\n"),
}
