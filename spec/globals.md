# Globals: module-level state

EXPERIMENTAL: may change in a 1.x release. For engines and tools that keep
state between calls: entity tables, caches, counters, settings read once.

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
  Other files reach it as `world.frame` after `use world`; names beginning with `_` stay in their file.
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
- A local of the same name hides the global. A `const` is still the way for values known before the program runs.

## Memory

Globals live as long as the program. A store into a global is a store into older data (spec/memory.md): what is
stored stays until the program ends, and a loop or function that stores into a global does not free its rounds.
Replacing a value (`log = []`) does not free the old one; reuse arrays and maps when a loop runs for hours.

## How it is compiled

The globals of all files are the fields of one struct, which the runtime allocates once with zeros
(`tn_globals`); every use is a field of it. The values are set by one function per file, called at the start of
`main` and of each test. The memory regions see an ordinary store into older data, so no backend has rules of its
own. Cost: one load of the block's address per use (a static in release builds), nothing when a program has no
globals.
