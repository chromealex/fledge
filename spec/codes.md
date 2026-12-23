# Error codes

`fledge explain FDG0005` prints one entry. FDG0xxx: compile errors (`fledge check`), FDG1xxx: runtime errors
(exit code 101, or a failed test), FDG2xxx: warnings (the program still runs). Every error is JSON with
`code`, `message`, its place `at` (`"12:5-9"`: line 12, columns 5 to 9; spec/tools.md), and a `fix` where one is obvious: `fledge fix FILE` applies it.
An entry shows what the code means, a wrong example that gives it, the fixed one, and whether `fledge fix` repairs it.
tests/explain.sh runs every example; an entry stays at most 120 tokens.

## FDG0000 the command failed

The command could not do its work: no such file, no `fn main()` for `run` or `build`, a wrong flag, no C compiler for `build --release`. Exit code 2.

```wrong
fn hello() {
	print("hi")
}
```

```right
fn main() {
	print("hi")
}
```

fledge fix: no

## FDG0001 bad literal

An invalid character, number, string or char literal. For backslashes, as in a regex or a path, use a verbatim string `@"..."`.

```wrong
fn main() {
	let p = "\d+"
	print(p)
}
```

```right
fn main() {
	let p = @"\d+"
	print(p)
}
```

fledge fix: yes

## FDG0002 syntax error

The code does not parse: a block without `{`, an unclosed bracket, a global `let`, a `const` that is not made of literals. The message says what was expected.

```wrong
fn main() {
	let n = 1
	if n>0 print(n)
}
```

```right
fn main() {
	let n = 1
	if n>0 {
		print(n)
	}
}
```

fledge fix: no

## FDG0003 habit from another language

Code written the way another language spells it: `;` at the end of a line, `let mut`, `null`, `s.trim()`, `Option<T>`. The message names the Fledge way.

```wrong
fn main() {
	let mut n = 1
	print(n)
}
```

```right
fn main() {
	var n = 1
	print(n)
}
```

fledge fix: yes

## FDG0004 defined twice

Two functions, types, constants, fields or variables with one name in the same scope. An inner block may reuse a name.

```wrong
fn f() -> int {
	return 1
}
fn f() -> int {
	return 2
}
fn main() {
	print(f())
}
```

```right
fn f() -> int {
	return 1
}
fn g() -> int {
	return 2
}
fn main() {
	print(f()+g())
}
```

fledge fix: no

## FDG0005 unknown name

An unknown variable, function, type, field or module. The message names the closest known name; a file of the program needs `use NAME`.

```wrong
fn main() {
	print(lenght("ab"))
}
```

```right
fn main() {
	print(len("ab"))
}
```

fledge fix: no

## FDG0006 wrong type

A value of the wrong type, or a wrong number of arguments. Convert with `int(x)`, `f64(x)`, `str(x)`; `fledge outline FILE` shows function headers.
`for` over a struct: `fledge spec streams`.

```wrong
fn main() {
	let n: int = "5"
	print(n)
}
```

```right
fn main() {
	let n: int = int("5")
	print(n)
}
```

fledge fix: no

## FDG0007 read-only

Assignment to a `let`, a parameter, a loop variable or a constant. Declare it with `var`, or copy a parameter into a `var`.

```wrong
fn main() {
	let n = 1
	n = 2
	print(n)
}
```

```right
fn main() {
	var n = 1
	n = 2
	print(n)
}
```

fledge fix: yes

## FDG0008 flow

A path without `return`, an unused value, `break` outside a loop, or a `match` that misses a case (add `_ =>`).

```wrong
fn sign(x: int) -> int {
	if x>0 {
		return 1
	}
}
fn main() {}
```

```right
fn sign(x: int) -> int {
	if x>0 {
		return 1
	}
	return 0
}
fn main() {}
```

fledge fix: no

## FDG0009 missing C code

A library, C file or C function of `link` or `extern fn` was not found by `run`, `test` or `build` (`check` does not look). Install the library or fix the name.

```wrong
extern fn nosuch(x: int) -> int
fn main() {
	print(nosuch(1))
}
```

```right
extern fn abs(x: int) -> int
fn main() {
	print(abs(-1))
}
```

fledge fix: no

## FDG0010 literal rejected by its module

A literal argument that its module checks at compile time, such as a regex pattern, is invalid. The message says why.

```wrong
use regex
fn main() {
	print(regex.is_match("(a", "abc"))
}
```

```right
use regex
fn main() {
	print(regex.is_match("(a)", "abc"))
}
```

fledge fix: no

## FDG0011 data race

Parallel code changes shared data, possibly through another name. Write one slot per item or use a copy.

```wrong
fn main() {
	var xs: [int] = []
	parallel for i in 0..9 {
		push(xs, i)
	}
}
```

```right
fn main() {
	var xs = array(9, 0)
	parallel for i in 0..9 {
		xs[i] = i
	}
}
```

fledge fix: no

## FDG0012 misuse of threads

Check `spawn`, channels, locks and captures. A `parallel for` cannot break or return. See `fledge spec concurrency`.

```wrong
fn main() {
	parallel for i in 0..10 {
		break
	}
}
```

```right
fn main() {
	parallel for i in 0..10 {
		print(i)
	}
}
```

fledge fix: no

## FDG0013 not for the GPU

A shader function, or one it calls, uses what GPUs lack: `str`, maps, `long`, recursion, `print`. Keep GPU code to numbers, vectors and buffers.

```wrong
@compute(64)
fn k(out: [f32]) {
	print("hi")
}
fn main() {}
```

```right
@compute(64)
fn k(out: [f32]) {
	out[0] = 1.0
}
fn main() {}
```

fledge fix: no

## FDG0014 GPU buffer layout

A struct of a GPU buffer would differ between Metal, WGSL, SPIR-V and HLSL: `vec3` takes 16 bytes. The fix adds padding fields.

```wrong
struct P {
	v: vec3
}
@compute(64)
fn k(ps: [P]) {}
fn main() {}
```

```right
struct P {
	v: vec3, _pad0: float
}
@compute(64)
fn k(ps: [P]) {}
fn main() {}
```

fledge fix: yes

## FDG0015 wrong shader attribute

An unknown `@` attribute, a wrong entry point, or a builtin name of another shading language. Use `@compute(N)`, `@vertex`, `@fragment`, `@builtin(NAME)`, `@location(N)`.

```wrong
@kernel
fn k() {}
fn main() {}
```

```right
@compute(64)
fn k() {}
fn main() {}
```

fledge fix: no

## FDG0016 generic type argument

A type argument lacks the constraint the generic code needs, or cannot be inferred (give it: `f[int](x)`), or an interface has no fitting `impl`.

```wrong
fn big[T](a: T, b: T) -> bool {
	return a>b
}
fn main() {}
```

```right
fn big[T: ord](a: T, b: T) -> bool {
	return a>b
}
fn main() {}
```

fledge fix: yes

## FDG0017 not for wasm32

A `--target wasm32-*` build uses what WebAssembly lacks: http, websocket, process, sqlite, window, `link` of a C library.

```wrong
use http
fn main() {
	print(http.get("https://x.org")?.status)
}
```

```right
fn main() {
	print("ok")
}
```

fledge fix: no

## FDG0018 capability not allowed

The program has `allow` lines, and a call needs a capability they do not name (spec/permissions.md). Add it to the `allow` line.

```wrong
allow read:./data
fn main() {
	write_file("out.txt", "hi")
}
```

```right
allow read:./data, write
fn main() {
	write_file("out.txt", "hi")
}
```

fledge fix: yes

## FDG0019 cannot cross to C

An `@export fn` whose types C cannot take or give (maps, nested arrays, generics), a C name used twice or one of the runtime, or a `@c struct` with a field C cannot lay out. See `fledge spec export`.

```wrong
@export fn count(m: {str: int}) -> int {
	return len(m)
}
```

```right
@export fn count(keys: [str]) -> int {
	return len(keys)
}
```

fledge fix: no

## FDG0020 global read before it is set

The globals are set in order before `main`; a value read one that is set later, also through a function it calls. Set that global first.

```wrong
var total = start+1
var start = 5
fn main() {
	print(total)
}
```

```right
var start = 5
var total = start+1
fn main() {
	print(total)
}
```

fledge fix: no

## FDG0021 unknown build name

A `target.` name that does not exist, `feature` without a name in quotes, or a top-level `if` on other names (spec/conditional.md).

```wrong
fn main() {
	print(target.cpu)
}
```

```right
fn main() {
	print(target.arch)
}
```

fledge fix: no

## FDG0022 value struct field

A `value struct` holds only numbers, bool, enums without values, vectors and other value structs. Drop `value` to share the data instead.

```wrong
value struct Name {
	text: str
}
fn main() {}
```

```right
struct Name {
	text: str
}
fn main() {}
```

fledge fix: no

## FDG0023 shader feature the target lacks

WGSL and GLSL ES lack ray queries, mesh shaders, texture tables, 64-bit integers; GLSL ES buffers f16. Use `--target msl`, `spirv` or `hlsl`, or a smaller type.

```wrong
@compute(64)
fn k(out: [long]) {
	out[0] = 5
}
```

```right
@compute(64)
fn k(out: [int]) {
	out[0] = 5
}
```

fledge fix: no

## FDG0024 a contract always fails

A `requires`, `ensures` or `invariant` is false in every run of `main` (spec/contracts.md). Pass a value that it allows, or correct the clause.

```wrong
fn root(n: int) -> int requires n>=0 {
	return n
}
fn main() {
	print(root(-4))
}
```

```right
fn root(n: int) -> int requires n>=0 {
	return n
}
fn main() {
	print(root(4))
}
```

fledge fix: no

## FDG0025 package command failed

The package, version or index could not be had, or versions do not fit together; the message names who asks for what.

```wrong
[dependencies]
geom = { git = "../geom", version = "2.0.0" }
```

```right
[dependencies]
geom = { git = "../geom", version = "1.1.0" }
```

fledge fix: no

## FDG0026 package contents differ

A package is not what fledge.lock recorded: a tag moved, or files were changed. A released version never changes: ask its author for a new one.

```wrong
[dependencies]
geom = { git = "../geom", version = "1.0.0" }
```

```right
[dependencies]
geom = { git = "../geom", version = "1.1.0" }
```

fledge fix: no

## FDG0027 package data refused

A name, address, hash, path or size in fledge.toml, fledge.lock, an index or a package breaks the rules of spec/packages.md.

```wrong
[dependencies]
geom = { git = "http://a.example/geom", version = "1.0.0" }
```

```right
[dependencies]
geom = { git = "../geom", version = "1.0.0" }
```

fledge fix: no

## FDG0028 capability not declared

A package uses files, the network, C and so on (names: `fledge spec permissions`) without saying so. Its author adds the name to `capabilities` of its fledge.toml.

```wrong
[package]
name = "geom"
version = "1.0.0"
```

```right
[package]
name = "geom"
version = "1.0.0"
capabilities = "read"
```

fledge fix: no

## FDG0029 internal code

`use` of a file in an `internal` folder from outside its module or package (spec/packages.md), or of what a standard module keeps for itself: undocumented C functions, and functions and fields with a `ptr`. `fledge spec NAME` shows its functions.

```wrong
use shapes/internal/round

fn main() {
	print(round.half(3.0))
}
```

```right
fn main() {
	print(3.0/2.0)
}
```

fledge fix: no

## FDG0030 index always out of range

The index or slice is outside in every run that gets there. Correct it, or the check before it. `fledge test` leaves it to the run.

```wrong
fn third(f: [int]) -> int {
	if len(f)!=3 {
		return 0
	}
	return f[3]
}
```

```right
fn third(f: [int]) -> int {
	if len(f)!=3 {
		return 0
	}
	return f[2]
}
```

fledge fix: no

## FDG0031 no tests to run

`fledge test` found no `test` in the file and the files it uses, or none that fits `--filter` and `--in`. Nothing was run. Exit code 2. `fledge run` runs `main`.

```wrong
fn double(x: int) -> int { return x*2 }
```

```right
fn double(x: int) -> int { return x*2 }

test "double" {
	assert double(2)==4
}
```

fledge fix: no

## FDG0032 shared array initializer

Give each slot a shallow copy or a new literal. To share a row explicitly, use `map(range(0, n), i => row)`.

```wrong
fn main() {
	let row = [0]
	print(array(2, row)[0][0])
}
```

```right
fn main() {
	let row = [0]
	print(array(2, copy(row))[0][0])
}
```

fledge fix: no

## FDG0033 not proved

A contract, `assert` or int arithmetic of a `@verify` function may fail; the message gives an input
(spec/verify.md). Add a `requires`, or correct the code.

```wrong
@verify
fn inc(a: int) -> int ensures result>a {
	return a+1
}
```

```right
@verify
fn inc(a: int) -> int requires a<1000 ensures result>a {
	return a+1
}
```

fledge fix: no

## FDG0034 not supported in @verify

This version does not prove floats, maps with str keys, function values or parallel code (spec/verify.md lists
all). Move such code to a function without `@verify`.

```wrong
@verify
fn size(s: {str: int}) -> int {
	return len(s)
}
```

```right
@verify
fn size(s: [int]) -> int {
	return len(s)
}
```

fledge fix: no

## FDG0035 delete of something else

`delete` frees a struct, array or map (`fledge spec delete`). Numbers, texts, enums and value structs need none.

```wrong
fn main() {
	let s = "text"
	delete s
}
```

```right
struct P {
	s: str
}
fn main() {
	let p = P { s: "text" }
	delete p
}
```

fledge fix: no

## FDG0036 variable used after delete

The variable still names the deleted struct. Read what you need first, or give the variable a new value.

```wrong
struct P {
	x: int
}
fn main() {
	let p = P { x: 1 }
	delete p
	print(p.x)
}
```

```right
struct P {
	x: int
}
fn main() {
	let p = P { x: 1 }
	print(p.x)
	delete p
}
```

fledge fix: no

## FDG1001 index out of range

At run time an index was below 0 or not below `len(x)`. Check `i < len(xs)` first.

```wrong
fn show(xs: [int], i: int) {
	print(xs[i])
}
fn main() {
	show([1, 2], 2)
}
```

```right
fn main() {
	let xs = [1, 2]
	for i in 0..len(xs) {
		print(xs[i])
	}
}
```

fledge fix: no

## FDG1002 division by zero

Integer `/` or `%` by 0 at run time (floats give inf or NaN). Check the divisor first.

```wrong
fn main() {
	let n = len(args())
	print(10/n)
}
```

```right
fn main() {
	let n = len(args())
	if n!=0 {
		print(10/n)
	}
}
```

fledge fix: no

## FDG1003 division overflow

The smallest int or long divided by -1 at run time. Use a wider type.

```wrong
fn main() {
	let m = -2147483647-len(args())-1
	let d = len(args())-1
	print(m/d)
}
```

```right
fn main() {
	let m = -2147483647-len(args())-1
	let d = len(args())-1
	print(long(m)/d)
}
```

fledge fix: no

## FDG1004 pop from an empty array

`pop(xs)` of an empty array at run time. Check `len(xs) > 0` first.

```wrong
fn main() {
	var xs: [int] = []
	print(pop(xs))
}
```

```right
fn main() {
	var xs: [int] = []
	if len(xs)>0 {
		print(pop(xs))
	}
}
```

fledge fix: no

## FDG1005 bad size

A negative or too large size for `array`, `range` or a channel at run time. Check the size first.

```wrong
fn main() {
	let n = len(args())-1
	print(len(array(n, 0)))
}
```

```right
fn main() {
	let n = max(len(args())-1, 0)
	print(len(array(n, 0)))
}
```

fledge fix: no

## FDG1006 bad slice

`x[a..b]` with `a > b` or `b > len(x)` at run time. Keep `0 <= a <= b <= len(x)`.

```wrong
fn main() {
	let s = "abc"
	print(s[2..len(args())])
}
```

```right
fn main() {
	let s = "abc"
	print(s[1..2])
}
```

fledge fix: no

## FDG1007 bad chr

`chr(n)` of a number outside 0 to 255: it makes one byte. For Unicode see `fledge spec unicode`.

```wrong
fn main() {
	let n = 300+len(args())
	print(chr(n))
}
```

```right
fn main() {
	let n = 65+len(args())
	print(chr(n))
}
```

fledge fix: no

## FDG1008 failed assert

An `assert` was false; the error shows both sides of a comparison. Fix the code it checks, or the assertion.

```wrong
fn main() {
	assert len(args())==1
}
```

```right
fn main() {
	assert len(args())==0
}
```

fledge fix: no

## FDG1009 stack overflow

Recursion too deep at run time. End the recursion, or loop with an array as a stack.

```wrong
fn down(n: int) -> int {
	return down(n+1)
}
fn main() {
	print(down(0))
}
```

```right
fn down(n: int) -> int {
	if n==0 {
		return 0
	}
	return down(n-1)
}
fn main() {
	print(down(9))
}
```

fledge fix: no

## FDG1010 out of memory

The system gave no more memory, or an array or str would pass 2147483647 items. Work on parts (`fledge spec memory`).

```wrong
fn main() {
	let mb = join(array(1000000, "x"), "")
	print(len(join(array(3000, mb), "")))
}
```

```right
fn main() {
	let mb = join(array(1000000, "x"), "")
	print(3000*long(len(mb)))
}
```

fledge fix: no

## FDG1011 missing map key

`m[k]` of a key that is not there, also in `m[k] += 1`. Use `get(m, k, default)` or check `has(m, k)`.

```wrong
fn main() {
	let m = {"a": 1}
	print(m["b"])
}
```

```right
fn main() {
	let m = {"a": 1}
	print(get(m, "b", 0))
}
```

fledge fix: no

## FDG1012 empty separator

`split(s, "")` or `replace(s, "", x)` at run time. Give a separator; for the bytes of a str use `for c in s`.

```wrong
fn main() {
	print(len(split("abc", "")))
}
```

```right
fn main() {
	print(len(split("a,b", ",")))
}
```

fledge fix: no

## FDG1013 min or max of an empty array

`min(xs)` or `max(xs)` of an empty array at run time. Check `len(xs) > 0` first.

```wrong
fn main() {
	let xs: [int] = []
	print(max(xs))
}
```

```right
fn main() {
	let xs: [int] = []
	if len(xs)>0 {
		print(max(xs))
	}
}
```

fledge fix: no

## FDG1014 file or input error

A file could not be read or written, or standard input failed. Check `file_exists(path)`; `use fs` returns errors as values.

```wrong
fn main() {
	print(read_file("/no/such/file"))
}
```

```right
fn main() {
	let p = "/no/such/file"
	if file_exists(p) {
		print(read_file(p))
	}
}
```

fledge fix: no

## FDG1015 not a number

`int(s)`, `long(s)` or `f64(s)` of a text that is not a number or is out of range. Check with `is_int(s)`, `is_long(s)`, `is_f64(s)`.

```wrong
fn main() {
	print(int("12x"))
}
```

```right
fn main() {
	let s = "12x"
	if is_int(s) {
		print(int(s))
	}
}
```

fledge fix: no

## FDG1016 exit in a test

A test called `exit`, maybe through the tested code. Let that code return a value or an error instead.

```wrong
fn check(n: int) {
	if n<0 {
		exit(1)
	}
}
test "negative" {
	check(-1)
}
```

```right
fn check(n: int) -> bool {
	return n>=0
}
test "negative" {
	assert !check(-1)
}
```

fledge fix: no

## FDG1017 integer overflow

The value does not fit its type. Widen before arithmetic with `long(x)`. Use `unchecked(a*31+b)` for intentional wraparound. See spec/numbers.md for `checked`.

```wrong
fn main() {
	let n = 2147483647+len(args())
	print(n+1)
}
```

```right
fn main() {
	let n = 2147483647+long(len(args()))
	print(n+1)
}
```

fledge fix: no

## FDG1018 error not handled

`?` on an error or `none`, or a `fail`, reached `main` or a test. Handle it: `f() ?? default`, or `if let x = f() { } else e { }`.

```wrong
fn f() -> int! {
	fail("no")
}
fn main() {
	print(f()?)
}
```

```right
fn f() -> int! {
	fail("no")
}
fn main() {
	print(f()??0)
}
```

fledge fix: no

## FDG1019 closed channel

`send` on, or `close` of, a closed channel. Close a channel once, after the last `send`.

```wrong
fn main() {
	let c: chan[int] = channel(1)
	close(c)
	send(c, 1)
}
```

```right
fn main() {
	let c: chan[int] = channel(1)
	send(c, 1)
	close(c)
}
```

fledge fix: no

## FDG1020 deadlock

Every thread waits: a `receive` nobody sends to, a `wait` on a waiting task, a lock taken twice. Send, or `close` the channel so `receive` gives `none`.

```wrong
fn main() {
	let c: chan[int] = channel(1)
	print(receive(c)??0)
}
```

```right
fn main() {
	let c: chan[int] = channel(1)
	close(c)
	print(receive(c)??0)
}
```

fledge fix: no

## FDG1021 no more threads

Too many `spawn` tasks alive at once. Use `parallel for`, or `wait` in groups.

```wrong
fn w(i: int) -> int {
	return i
}
fn main() {
	for i in 0..100000 {
		let t = spawn w(i)
	}
}
```

```right
fn w(i: int) -> int {
	return i
}
fn main() {
	parallel for i in 0..100000 {
		w(i)
	}
}
```

fledge fix: no

## FDG1022 snapshot differs

`snap(name, x)`: x is not what `__snapshots__/` holds for name. Check the `"diff"`; if the new text is right, `fledge test --update`.

```wrong
fn main() {
	snap("n", 1)
	snap("n", 2)
}
```

```right
fn main() {
	snap("a", 1)
	snap("b", 2)
}
```

fledge fix: no

## FDG1023 memory limit

An embedded call holds more memory than `fledge_set_memory` allows (spec/embedding.md). All it made is freed. Keep less, or the host raises the limit.

```wrong
fn main() {
	var xs: [int] = []
	while true {
		push(xs, 1)
	}
}
```

```right
fn main() {
	var xs: [int] = []
	for i in 0..1000 {
		push(xs, i)
	}
}
```

fledge fix: no

## FDG1024 step limit

An embedded call takes more steps (calls and loop rounds) than `fledge_set_steps` allows. It stops at the same place in every run. Do less per call, or the host raises the limit.

```wrong
fn main() {
	var i = 0
	while true {
		i += 1
	}
}
```

```right
fn main() {
	var i = 0
	while i<1000 {
		i += 1
	}
}
```

fledge fix: no

## FDG1025 time limit

An embedded call runs longer than `fledge_set_time` allows. Do less per call, or the host raises the limit.

```wrong
fn main() {
	var i = 0
	while true {
		i += 1
	}
}
```

```right
fn main() {
	var i = 0
	while i<1000 {
		i += 1
	}
}
```

fledge fix: no

## FDG1026 stopped by the host

The host called `fledge_interrupt` while an embedded call ran (spec/embedding.md). Nothing to fix in the program, unless it ran too long.

```wrong
fn main() {
	var i = 0
	while true {
		i += 1
	}
}
```

```right
fn main() {
	var i = 0
	while i<1000 {
		i += 1
	}
}
```

fledge fix: no

## FDG1027 outside what is allowed

At run time a path, host, port or variable was outside what the `allow` lines (or `--allow`) name. Allow it, or stay inside.

```wrong
allow read:./data
fn main() {
	print(file_exists("secret.txt"))
}
```

```right
allow read:./data
fn main() {
	print(file_exists("data/notes.txt"))
}
```

fledge fix: no

## FDG1028 contract broken

A `requires`, `ensures` or `invariant` is false. For `requires`, "line" is the call to fix.

```wrong
fn f(n: int) -> int requires n>0 {
	return n
}
fn main() {
	print(f(len(args())))
}
```

```right
fn f(n: int) -> int requires n>0 {
	return n
}
fn main() {
	print(f(1))
}
```

fledge fix: no

## FDG1029 a frozen value was changed

A value made by `freeze` is read-only; a store into it stops the program. Change a copy.

```wrong
fn main() {
	let xs = freeze([1, 2, 3])
	xs[0] = 5
	print(xs[0])
}
```

```right
fn main() {
	let xs = freeze([1, 2, 3])
	let c = copy(xs)
	c[0] = 5
	print(c[0])
}
```

fledge fix: no

## FDG1030 a job graph used wrongly

`job(g, f, after)` names a job not added before it, or the graph is running.

```wrong
fn hi() {
	print("hi")
}
fn main() {
	let g = graph()
	job(g, hi, [3])
	run(g)
}
```

```right
fn hi() {
	print("hi")
}
fn main() {
	let g = graph()
	let a = job(g, hi)
	job(g, hi, [a])
	run(g)
}
```

fledge fix: no

## FDG1031 expired library result

A value a library gave expires two calls later. Copy or `X_keep()` it.

```wrong
@export fn id(s: str) -> str {
	return s
}
// host.c
fl_str s = id(fl_cstr("a"));
id(s);
id(s);
```

```right
@export fn id(s: str) -> str {
	return s
}
// host.c
fl_str s = id(fl_cstr("a"));
main_keep();
id(s);
id(s);
```

fledge fix: no

## FDG1032 DLL function missing

A function of `fledge bind` is not in its DLL. Check `com.has(dll, name)`.

```wrong
use dwm
fn main() {
	dwm.Flush()
}
// file: dwm.fdg
fn Flush() {
}
```

```right
use com
use dwm
fn main() {
	if com.has("dwmapi.dll", "Flush") {
		dwm.Flush()
	}
}
// file: dwm.fdg
fn Flush() {
}
```

fledge fix: no

## FDG1033 bad memory access

C code the program calls used a wrong pointer; without any it is a bug in Fledge: report it. It ends the whole program, servers and tests too: run servers under something that restarts them.

```wrong
use c
extern fn strlen(s: ptr) -> long
fn main() {
	print(strlen(c.null()))
}
```

```right
extern fn strlen(s: str) -> long
fn main() {
	print(strlen("ab"))
}
```

fledge fix: no

## FDG1034 duplicate item

Each parallel write needs a distinct struct or row.

```wrong
struct P {
	x: int
}
fn main() {
	let same = P { x: 0 }
	parallel for p in [same, same] { p.x++ }
}
```

```right
struct P {
	x: int
}
fn main() {
	parallel for p in array(2, P { x: 0 }) { p.x++ }
}
```

fledge fix: no

## FDG1035 used after delete

A struct was used after `delete`, deleted twice, or deleted by a part of `parallel` that did not make it.

```wrong
struct P { x: int }
fn main() {
	let p = P { x: 1 }
	let q = p
	delete p
	print(q.x)
}
```

```right
struct P { x: int }
fn main() {
	let p = P { x: 1 }
	print(p.x)
	delete p
}
```

fledge fix: no

## FDG2001 a file hides a standard module

A file of the program has the name of a standard module, so `use NAME` loads the file. Rename it if you meant the module.

```wrong
use json
fn main() {
	print(json.two())
}
// file: json.fdg
fn two() -> int {
	return 2
}
```

```right
use myjson
fn main() {
	print(myjson.two())
}
// file: myjson.fdg
fn two() -> int {
	return 2
}
```

fledge fix: no

## FDG2002 braces in a plain string

A plain string holds `{name}` of a variable in scope; only `$"..."` strings put values in.

```wrong
fn main() {
	let n = 1
	print("n = {n}")
}
```

```right
fn main() {
	let n = 1
	print($"n = {n}")
}
```

fledge fix: yes

## FDG2003 f32 literal loses digits

A literal has more digits than an f32 keeps (about 7). Use f64, or write fewer digits.

```wrong
fn main() {
	let x: f32 = 3.14159265358979
	print(x)
}
```

```right
fn main() {
	let x: f64 = 3.14159265358979
	print(x)
}
```

fledge fix: yes

## FDG2004 change to a lost copy

A copy of a value struct is changed and not read afterwards; the original stays. Change the original.

```wrong
value struct P {
	x: int
}
fn main() {
	let a = [P { x: 1 }]
	var p = a[0]
	p.x = 2
}
```

```right
value struct P {
	x: int
}
fn main() {
	let a = [P { x: 1 }]
	a[0].x = 2
}
```

fledge fix: no

## FDG2005 int sum passes 32 bits

A loop adds past 2147483647 (FDG1017). Use `long`.

```wrong
fn main() {
	var total = 0
	for i in 0..3000 {
		total += 1000000
	}
	print(total)
}
```

```right
fn main() {
	var total: long = 0
	for i in 0..3000 {
		total += 1000000
	}
	print(total)
}
```

fledge fix: yes

## FDG2006 last round past the end

The last round goes past the end, as `a[i+1]` in `0..len(a)`. End it earlier. Not found: `while`, reads behind an `if`.

```wrong
fn f(a: [int]) {
	for i in 0..len(a)+1 {
		print(a[i])
	}
}
```

```right
fn f(a: [int]) {
	for i in 0..len(a) {
		print(a[i])
	}
}
```

fledge fix: yes

## FDG2101 unused variable

Only from `fledge lint`. A variable is never read: often the wrong name was used below. Remove it, or write `let _ = f()` to say that the value does not matter. The fix keeps calls.

```wrong
fn main() {
	let half = 4/2
	let name = "tea"
	print(half)
}
```

```right
fn main() {
	let half = 4/2
	print(half)
}
```

fledge fix: yes

## FDG2102 unused module

Only from `fledge lint`. Nothing in the file uses this `use` line. Not reported when loading the module may do something.

```wrong
use time
fn main() {
	print(1)
}
```

```right
fn main() {
	print(1)
}
```

fledge fix: yes

## FDG2103 a var that never changes

Only from `fledge lint`. A number, bool or str declared with `var` is never assigned again. Use `let`, or assign it where you meant to.

```wrong
fn main() {
	var n = 4
	print(n)
}
```

```right
fn main() {
	let n = 4
	print(n)
}
```

fledge fix: yes

## FDG2104 result not used

Only from `fledge lint`. The built-in returns a new value and changes nothing, and the statement drops that value.

```wrong
fn main() {
	var s = " a "
	s += "b "
	trim(s)
	print(s)
}
```

```right
fn main() {
	var s = " a "
	s += "b "
	s = trim(s)
	print(s)
}
```

fledge fix: no

## FDG2105 both sides the same

Only from `fledge lint`. A value is compared with itself or assigned to itself: one side should be another name.

```wrong
fn main() {
	let n = len(args())
	let m = 2
	if n==n {
		print(m)
	}
}
```

```right
fn main() {
	let n = len(args())
	let m = 2
	if n==m {
		print(m)
	}
}
```

fledge fix: no

## FDG2106 condition always true or false

Only from `fledge lint`. The values the two sides can have decide the comparison before it runs.

```wrong
fn main() {
	let names = args()
	if len(names)<0 {
		print("none")
	}
}
```

```right
fn main() {
	let names = args()
	if len(names)==0 {
		print("none")
	}
}
```

fledge fix: no

## FDG2107 condition tested twice

Only from `fledge lint`. An `else if` repeats an earlier condition, so its branch never runs.

```wrong
fn main() {
	let n = len(args())
	if n==1 {
		print("one")
	} else if n==1 {
		print("two")
	}
}
```

```right
fn main() {
	let n = len(args())
	if n==1 {
		print("one")
	} else if n==2 {
		print("two")
	}
}
```

fledge fix: no

## FDG2108 loop without end

Only from `fledge lint`. The condition uses only local variables that the loop never changes, and nothing leaves the loop. `while true` is fine.

```wrong
fn main() {
	let n = len(args())
	let i = 0
	while i<n {
		print(i)
	}
}
```

```right
fn main() {
	let n = len(args())
	var i = 0
	while i<n {
		print(i)
		i++
	}
}
```

fledge fix: no

## FDG2109 function never called

Only from `fledge lint`. No file of the program names this function. Only for a main file that has `fn main`.

```wrong
fn twice(n: int) -> int {
	return n*2
}
fn main() {
	print(4)
}
```

```right
fn twice(n: int) -> int {
	return n*2
}
fn main() {
	print(twice(2))
}
```

fledge fix: no

## FDG2111 checked or unchecked without effect

Only from `fledge lint`. Nothing inside can overflow, or it does the same without the word: a long always wraps.

```wrong
fn main() {
	let n = long(len(args()))
	print(unchecked(n*31))
}
```

```right
fn main() {
	let n = long(len(args()))
	print(n*31)
}
```

fledge fix: no

## FDG2112 no SMT solver

A `@verify` function is not proved: z3 was not found (spec/verify.md). Its contracts are checked when it runs.
Install z3 or set `FLEDGE_Z3`.

```wrong
@verify
fn one() -> int ensures result==1 {
	return 1
}
```

```right
fn one() -> int ensures result==1 {
	return 1
}
```

fledge fix: no
