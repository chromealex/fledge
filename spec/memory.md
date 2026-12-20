# Memory

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Fledge has no garbage collector and no pauses. The compiler decides when memory is freed; the program never
waits for a collector, and freeing costs the same at every point of the run.

## Regions

Each thread allocates from a bump allocator: a stack of chunks, where making a value only moves a pointer.
Memory is given back by regions, never one value at a time:

- **Loop rounds.** When nothing a round made can be reached after it, the next round starts where the last one
  started (one compare and one store per round).
- **Functions** that return a number, bool or plain enum free everything they made when they return.
- **Keep loops.** A round that stores values into data that is older than the round (an outer array, map,
  struct or variable) still frees everything else. Such a round runs in a side arena, and every store puts its
  value into the arena of the data it goes into:
  - a str is copied there if it is younger (texts never change, so nobody can tell the copy apart);
  - a struct, array or enum literal is made there directly, and its parts are kept the same way;
  - a value read from older data is old enough already;
  - a push, a map store or a text that grows with `+=` takes its new memory from that arena;
  - a str variable set in such a loop keeps one buffer, which the next value overwrites as long as nothing has
    read the old one.
- **Large data.** Items of arrays and tables of maps of more than 4 KB come from `malloc` or `mmap`. They are
  listed in their region and freed with it. The region is always that of the array or map they belong to. Builds
  with `--emit-c` and `-fsanitize=address` stop with a message where that is not so; tests/memory.sh makes them.

- **Replaced values.** A store in such a loop that replaces a text, array, map, struct or enum in older data
  (`w.labels[i] = ...`, `w.focus = Ent { ... }`, `m[k] = ...`, `w.ents = []`) frees the old value with its parts
  when this run of the loop made it, and the memory is used again from the next round on. Memory then stays flat
  however often a long-lived array, map, field or variable is overwritten (a game loop of 10^7 frames). Data that a
  push or a map outgrows is freed the same way. The rules that make this safe:
  - a text that the loop made and stores into older data is copied, so the store owns it alone (literals and
    texts from before the loop are not freed, so they need no copy);
  - a store that runs once per run of the loop (followed by `return`, or by `break` of the loop) frees nothing;
  - a value of another type read from older data and stored again (`w.focus = w.ents[3]`) has two places: the
    function never frees values of that type;
  - "made by this run" is checked by address against the arena below the loop, so values made before the loop
    began, or by an earlier call, are never freed;
  - what a round read stays valid until the round ends, also a value it replaced: that is freed at the start of the
    next round, with the parts it has then; values of the round are gone then, and functions it
    called cannot keep anything (a call that stores into older data makes the loop an ordinary one).
  Texts of more than 4 KB and items of old arrays and maps that are not overwritten (`pop`, `remove`) are not
  freed this way.

A loop that stores anything else into older data (a young array held in a variable, a call to a function that
keeps what it gets, a `parallel for` whose slots or items get texts, arrays or structs) frees nothing per round, as before. What it made stays until an enclosing region ends, or
until the program ends.

This matters for functions that a loop calls each frame, and for callbacks from C alike. `g.items = []` in such a
function leaves the old array behind at every call: 4 KB for 500 ints, about 0.8 GB an hour at 60 frames a second. So
does a loop that replaces the array itself but also calls a function that stores into older data, and a local array
that grows in a function it was passed to.
A function or callback that stores into older data also keeps what it makes for itself.

These ways keep memory flat (tests/memory/frame_calls.fdg):
- empty an array of numbers with `pop` and fill it again: it keeps its room (texts in it still add up);
- let an array of the program grow in place;
- replace values in the loop itself, when it calls nothing that stores into older data;
- make what is only for the frame in a function that stores nothing, and grow a local array in the function that made it:

```
struct Game {
	title: str
}
fn total(n: int) -> int { // stores nothing, so its array is freed when it returns
	let xs: [int] = []
	for i in 0..n {
		push(xs, i)
	}
	return len(xs)
}
fn frame(g: Game) { // a callback that made the array here would keep it: 40 KB a frame
	g.title = $"total {total(5000)}"
}
```

## Objective-C objects

An `objc.id` (spec/modules/objc.md) is a pointer to an object with a reference count of its own. The region that
takes one lists it in its arena and releases it when the region ends. So the rules above decide its life:

- results of methods of the families alloc, new, copy, mutableCopy and init are given to the region (+1); for others
  the region takes a reference (+0), as under ARC;
- an object stored into older data by a keep loop gets a reference of the older arena, given back when the loop
  overwrites the place;
- a function or loop round that frees what it made and takes objects has an autorelease pool, drained at its end
  after its objects; a loop or function that frees nothing has none, and objects stay as long as other data does;
- a copy for another thread has a reference of that thread's region;
- a callback from C runs in an arena of its own, so what it stores does not end with the code below it; it takes a
  reference of its object arguments when it may store something. It skips arguments that it never uses or
  only tests with `objc.is_nil` or `objc.key`, including through direct calls.
  Large data that it makes for an older array or map goes into a table instead of a region (tn_loose_add in
  src/runtime.c), which frees it when a loop replaces the array or map and when their region ends. Blocks of up to
  4 KB that an array outgrows in a callback stay until the program ends, like all that callbacks store; see the ways
  that keep memory flat under "Replaced values".
  A debug library frees such large data at the next call, without keeping it for FDG1031.

## Why no reference counts

Counting every reference costs time on every assignment, and freeing a large tree at once is a pause of its own.
The regions above cover the usual pattern of programs for agents: a loop makes temporary texts, arrays and
records, and keeps a small part of them. Peak memory then stays flat however long the loop runs
(tests/memory.sh checks this), and the release builds stay as fast as before.

## Cycles

Data can form cycles only through arrays, maps and structs, because they are shared and can be changed. A region
frees whole chunks without looking at the values in them, so a cycle costs nothing: it is freed with the region
that made it, or with the arena that a keep loop stored it into. No type needs a rule of its own.

Data with a cycle in it cannot be copied to another thread (`spawn f(x)`, `send`, `wait`, `lock`): the copy follows the
cycle and stops with FDG1009, "stack overflow". Pass indices into an array instead of references.

## Limits

- A value stored into a long-lived container stays as long as the container when the store is not in a keep loop
  (see "Replaced values"), or when the loop also stores a value of its type read from older data.
- Values that a loop inside another such loop replaces in data older than both (levels outside, frames inside) are freed
  in the rounds of the inner loop, unless the round of the outer loop has something around the inner one that may hold
  such a value: a variable or the array of a `for x in` whose type is or contains a type that is freed, or a function
  value. Then they are freed at the next round of the outer loop, and until then memory grows with the rounds of the
  inner one. A loop in a function of its own frees them in each of its rounds.
- `+=` on a text in a field, an array item or a map value (`d.text += "..."`) makes a new text each time, so building a
  long text that way takes time and memory that grow with the square of its length. Collect it in a local variable,
  which grows in place, or in an array and `join` it at the end, and store the result.
- Texts of more than 64 KB come from `malloc` and are freed only at exit.
- The interpreter (`--interpret`) frees loop rounds and functions, but has no keep loops yet: it asks
  `Facts::cleans` only. Its hook is `own::plan`, as in the backends; with keep loops it needs `Keep::drops` and
  `Keep::reuse` too (tn_side_enter_f, tn_side_round, tn_drop_in, tn_keep_new, tn_map_put_drop).

## For the compiler

`src/own.rs` finds the keep loops and the target arena of each store. The backends ask `Keep` at three places:
the loop (`tn_side_enter`, a release per round, `tn_side_exit`), each store into older data (`tn_keep_str`,
`tn_set_in`, `tn_append_in`, `tn_map_put_in`, `*_in` allocations of literals) and each push (`tn_grow_in`).
Loops that free replaced values (`Keep::reuse`) enter with `tn_side_enter_f`, call `tn_side_round` at the start of
each round, call `tn_drop_in` with the shape of the old value (`own::shape`) before a store of `Keep::drops`, and
keep texts with `tn_keep_new`, map values with `tn_map_put_drop`. Threads that share data will need counts or a shared arena only at these points.
