# Error codes

`fledge explain FDG0005` prints one entry. FDG0xxx: compile errors (`fledge check`), FDG1xxx: runtime errors
(exit code 101, or a failed test), FDG2xxx: warnings (the program still runs). Every error is JSON with
`code`, `message`, its place `at` (`"12:5-9"`: line 12, columns 5 to 9; spec/tools.md), and a `fix` where one is obvious: `fledge fix FILE` applies it.

## FDG0000 the command failed

The command itself could not do its work: missing or unreadable file, no `fn main()` for `run` or `build`,
a wrong flag, no C compiler for `build --release`, a shader that cannot be compiled. Exit code 2 (1 for shaders).

```text
fledge run nothere.fdg
```

Fix: check the file name and flags (`fledge --help`); install clang or gcc for `build --release`.

## FDG0001 bad literal

An invalid character, number, string or character literal.

```
fn main() {
	let p = "\d+"
}
```

Fix: `@"\d+"` for text with backslashes; a number like `1.5`, not `1.5f`.

## FDG0002 syntax error

The code does not parse, or a `const` cannot be computed at compile time.

```
fn main() {
	let x = (1+2
}
```

Fix: close the bracket. A `const` holds only literals, operators and earlier constants.

## FDG0003 habit from another language

`;`, `let mut`, `s.trim()`, `null`, `x++`, `&&=`, `Option<T>` and the like. Nearly always has a fix.

```
fn main() {
	let mut n = 1
	print(n)
}
```

Fix: `var n = 1`; run `fledge fix FILE`.

## FDG0004 defined twice

A function, type, constant, field or variable has the name of another one in the same scope.

```
fn f() {}
fn f() {}
fn main() {}
```

Fix: rename one. A name may be reused in an inner block, not in the same block.

## FDG0005 unknown name

An unknown variable, type, field, function or module.

```
fn main() {
	print(lenght("ab"))
}
```

Fix: the error names the closest known name when there is one; `use NAME` for a module.

## FDG0006 wrong type

A value of the wrong type, or a wrong number of arguments.

```
fn main() {
	let n: int = "5"
}
```

Fix: convert with `int(x)`, `f64(x)`, `str(x)`; check the function's header with `fledge outline`.

## FDG0007 read-only

Assignment to a `let`, a parameter, a loop variable or a constant.

```
fn main() {
	let n = 1
	n = 2
}
```

Fix: `var n = 1`; copy a parameter into a `var` to change it.

## FDG0008 flow

A missing `return`, a value that is not used, `break` outside a loop, a `match` that misses a case or has one
that is never reached.

```
fn sign(x: int) -> int {
	if x>0 {
		return 1
	}
}
fn main() {}
```

Fix: return on every path; cover every case of a `match` (or `_ =>`); use or drop the value.

## FDG0009 missing C code

A library, C file or C function of `link` or `extern fn` is not there.

```
link "nosuchlib"
extern fn nosuch(x: int) -> int
fn main() {
	print(nosuch(1))
}
```

`fledge check` does not look for C code; `run`, `test` and `build` do.

Fix: install the library (spec/modules/README.md), or correct the name.

## FDG0010 literal rejected by its module

A literal argument that its module checks at compile time, such as a regex pattern.

```
use regex
fn main() {
	print(regex.is_match("(a", "abc"))
}
```

Fix: correct the literal; the message says what is wrong with it.

## FDG0011 data race in parallel code

`parallel` code changes data another thread may read. See `fledge spec concurrency`.

```
fn main() {
	var xs: [int] = []
	parallel for i in 0..10 {
		push(xs, i)
	}
}
```

Fix: write a slot of an array made before the loop, `out[i] = ...`, or add to a `long` sum.

## FDG0012 misuse of threads

Wrong use of `spawn`, `parallel`, channels or locks, or a `ptr` or function value sent to another thread.

```
fn main() {
	parallel for i in 0..10 {
		break
	}
}
```

Fix: see `fledge spec concurrency`; no `break` or `return` in `parallel for`, `spawn f(x)` takes a call.

## FDG0013 not for the GPU

A shader function, or a function it calls, uses something the GPU does not have: `str`, maps, `long`,
recursion, `print` and the like. See `fledge spec shaders`.

```
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
	print("hi")
}
fn main() {}
```

Fix: keep GPU code to numbers, vectors, matrices and the buffers of the entry point.

## FDG0014 buffer layout differs between GPU targets

A struct used in a GPU buffer has a field whose alignment differs between Metal, WGSL, SPIR-V and HLSL.

```
struct P {
	a: float
	v: vec3
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, ps: [P]) {}
fn main() {}
```

Fix: the fix adds padding fields (`_pad0: float`) or reorders; `vec3` needs 16-byte alignment.

## FDG0015 wrong shader attribute

An unknown `@` attribute, a wrong entry point, or a builtin name of another shading language.

```
@kernel
fn k() {}
fn main() {}
```

Fix: `@compute(N)`, `@vertex`, `@fragment`, `@builtin(NAME)` or `@location(N)`.

## FDG0016 generic type argument

A type argument of a generic lacks the constraint it needs, or cannot be inferred.

```
fn big[T](a: T, b: T) -> bool {
	return a>b
}
fn main() {}
```

Fix: add the constraint, `fn big[T: ord](a: T, b: T)`, or give the type: `f[int](x)`. See `fledge spec generics`.

## FDG1001 index out of range

```
fn main() {
	let xs = [1, 2]
	print(xs[len(args())+2])
}
```

Fix: check `i < len(xs)`, or use `find`/`get`.

## FDG1002 division by zero

Integer `/` or `%` by 0. Floats give inf or NaN instead.

```
fn main() {
	print(10/len(args()))
}
```

Fix: check the divisor first.

## FDG1003 division overflow

The smallest int (or long) divided by -1.

```
fn main() {
	let m = -2147483647-len(args())-1
	print(m/-1)
}
```

Fix: use a wider type, `long(m) / -1`.

## FDG1004 pop from an empty array

```
fn main() {
	let xs: [int] = []
	print(pop(xs))
}
```

Fix: check `len(xs) > 0` first.

## FDG1005 bad size

A negative or too large size for `array`, `range` or a channel.

```
fn main() {
	let xs = array(len(args())-1, 0)
}
```

Fix: check the size first.

## FDG1006 bad slice

`x[a..b]` with `a > b` or `b > len(x)`.

```
fn main() {
	print("abc"[2+len(args())..1])
}
```

Fix: keep `0 <= a <= b <= len(x)`.

## FDG1007 bad chr

`chr(n)` of a number outside 0 to 255.

```
fn main() {
	print(chr(300+len(args())))
}
```

Fix: `chr` makes one byte; for Unicode text see `fledge spec unicode`.

## FDG1008 failed assert

`assert` was false. The error shows both sides of a comparison.

```
fn main() {
	assert len(args())==1
}
```

Fix: the assertion or the code it checks.

## FDG1009 stack overflow

Recursion too deep (in release builds endless recursion may become an endless loop instead).

```
fn down(n: int) -> int {
	return down(n+1)+1
}
fn main() {
	print(down(0))
}
```

Fix: end the recursion, or use a loop and an array as a stack.

## FDG1010 out of memory

The system gave no more memory, or an array or str would pass 2147483647 items.

```text
let s = join(array(3000, big), "")   // big: a str of 1 MB
```

Fix: work on parts, or free memory by doing the work in a function or loop round (`fledge spec memory`).

## FDG1011 missing map key

`m[k]` of a key that is not there, also in `m[k] += 1`.

```
fn main() {
	let m = {"a": 1}
	print(m["b"])
}
```

Fix: `get(m, k, default)`, or `if has(m, k)`.

## FDG1012 empty separator

`split(s, "")` or `replace(s, "", x)`.

```
fn main() {
	print(len(split("abc", "")))
}
```

Fix: give a separator that is not empty; bytes of a str: `for c in s`.

## FDG1013 min or max of an empty array

```
fn main() {
	let xs: [int] = []
	print(max(xs))
}
```

Fix: check `len(xs) > 0` first.

## FDG1014 file or input error

A file cannot be read or written, or standard input fails.

```
fn main() {
	print(read_file("/no/such/file"))
}
```

Fix: check `file_exists(path)`; `fs` functions return errors as values (`fledge spec fs`).

## FDG1015 not a number

`int(s)`, `long(s)`, `f64(s)` of a text that is not a number, or out of range.

```
fn main() {
	print(int("12x"))
}
```

Fix: check with `is_int(s)`, `is_long(s)`, `is_f64(s)` first.

## FDG1016 exit in a test

`exit` was called in a test.

```
test "quits" {
	exit(0)
}
```

Fix: let the tested function return a value instead of exiting.

## FDG1017 integer overflow

An `int` `+ - *` left 32 bits, or a value does not fit its type (`int(x)` of a long, storing into `[u8]`).

```
fn main() {
	let n = 2147483647+len(args())
	print(n+1)
}
```

Fix: use `long` for sums, products, times and sizes.

## FDG1018 error not handled

`?` on an error or `none`, or `fail`, reached `main` or a test.

```
fn half(n: int) -> int! {
	if n%2!=0 {
		fail("odd")
	}
	return n/2
}
fn main() {
	print(half(3)?)
}
```

Fix: handle it: `if let x = f() { } else e { }` or `f() ?? default`. See `fledge spec errors`.

## FDG1019 closed channel

`send` on, or `close` of, a channel that is closed.

```
fn main() {
	let c: chan[int] = channel(1)
	close(c)
	send(c, 1)
}
```

Fix: close a channel once, after the last `send`.

## FDG1020 deadlock

Every thread waits: a `receive` nobody sends to, a `wait` on a waiting task, a lock taken twice.

```
fn main() {
	let c: chan[int] = channel(1)
	print(receive(c)??0)
}
```

Fix: send, or close the channel when done so `receive` gives `none`.

## FDG1021 no more threads

The system gives no more threads for `spawn`.

```text
for i in 0..1000000 { let t = spawn work(i) }   // a million tasks alive at once
```

Fix: use `parallel for`, or wait for tasks in groups.

## FDG2001 a file hides a standard module

A file of the program has the name of a standard module, so `use NAME` loads the file.

```text
json.fdg next to main.fdg, and `use json` in main.fdg
```

Fix: rename the file if you meant the standard module.

## FDG2002 braces in a plain string

A plain string holds `{name}` of a variable in scope; plain strings do not interpolate.

```
fn main() {
	let n = 1
	print("n = {n}")
}
```

Fix: `$"n = {n}"`.

## FDG2003 f32 literal loses digits

A literal has more digits than an f32 keeps.

```
fn main() {
	let x: f32 = 3.14159265358979
	print(x)
}
```

Fix: write fewer digits, or use f64.
