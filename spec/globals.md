# Globals: module-level state

For engines and tools that keep state between calls: entity tables, caches, counters, settings read once.

```text
var frame = 0                       // a `var` can be changed by every function of the file
var log: [str] = []                 // the type is needed when the value does not show it
let tiles = load_tiles("map.txt")   // a `let` is set once; its items and fields can still change

fn tick() {
	frame += 1
	push(log, $"frame {frame}")
}
```

- A global is written outside functions, with `var` or `let`, a value and, if the value does not show it, a type.
  Other files reach it as `world.frame` after `use world`.
- **Set once, in order.** Before `main` runs, and again before each test, the globals get their values: the files
  that the main file uses first, the main file last, each from top to bottom. A value may call functions; reading a
  global before it is set, also inside a called function, is FDG0020.
- **Changed on the main thread only.** Code that runs on another thread (`parallel`, a `spawn`ed function and what
  it calls) may read a constant `let`, one that the program only reads: a number, bool, str or value struct, or an
  array or map of them, used by index, field, `len`, `for` and the built-ins that read, never changed or given to a
  function. Lookup tables are such globals. Other globals there are FDG0012: copy the value into a local before
  `parallel`, or pass it to the task. A function value that goes to another thread (a handler of `http`, a job,
  `spawn f()` of a variable) may read a `let` that nothing in the program changes.
- **Libraries** (`fledge build --lib`, spec/export.md) may have such `let` globals; they are set once, at the first
  call, and stay until the process ends.
- **Constant tables** (EXPERIMENTAL): `const PRIMES = [2, 3, 5]`, at least one item, each of literals, operators and earlier
  constants. The program only reads it (`PRIMES[i]`, `len`, `for`, built-ins that read), on any thread and in shaders;
  anything else is FDG0007: `copy(PRIMES)` gives an array of your own.
- A local of the same name hides the global. A `const` is still the way for values known before the program runs.

## Memory

Globals live as long as the program. A [store into older data](memory.md) may keep memory for the rest
of the run. Replacing a global does not by itself prove that the old value can be freed. A caller might
still hold a row of the previous array.

Both interpreters can reclaim the preceding round of a counted loop such as
`for i in 0..n { log = [str(i)] }` when the assignment is the entire body. They keep the last result
and leave the original intact if the loop is empty. The right side must keep nothing elsewhere
and have no access to globals, including through other functions. A helper returning `[log[0]]` needs
the previous value even though it has no side effects. Indirect calls, user externs, early exits
from the assignment and hot reload rule out this optimization.

The right side must be pure, with one exception. A `match` on a generated `json.read` result,
including `json.read([int], text) ?? []`, may use the standard reader's private scratch space.
The input and arm values must still be pure, with no statements in the arms. The interpreter
checks that the entire call graph stays within generated readers and the standard JSON module,
including a fixed set of built-in scanners. A user function with the same name does not qualify.

## How it is compiled

The globals of all files are the fields of one struct, which the runtime allocates once with zeros
(`tn_globals`); every use is a field of it. The values are set by one function per file, called at the start of
`main` and of each test. The compiler sees a store into older data.
Each use loads the block address once. Release builds use a static address. Programs without globals
pay no cost.
