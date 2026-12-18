# Memory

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
  listed in their region and freed with it.

A loop that stores anything else into older data (a young array held in a variable, a call to a function that
keeps what it gets) frees nothing per round, as before. What it made stays until an enclosing region ends, or
until the program ends.

## Why no reference counts

Counting every reference costs time on every assignment, and freeing a large tree at once is a pause of its own.
The regions above cover the usual pattern of programs for agents: a loop makes temporary texts, arrays and
records, and keeps a small part of them. Peak memory then stays flat however long the loop runs
(tests/memory.sh checks this), and the release builds stay as fast as before.

## Cycles

Data can form cycles only through arrays, maps and structs, because they are shared and can be changed. A region
frees whole chunks without looking at the values in them, so a cycle costs nothing: it is freed with the region
that made it, or with the arena that a keep loop stored it into. No type needs a rule of its own.

## Limits

- A value stored into a long-lived container stays as long as the container, also when a later store replaces
  it (`m[k] = v` a million times with new texts keeps a million texts). Only str variables reuse their buffer.
- Texts of more than 64 KB come from `malloc` and are freed only at exit.
- The interpreter (`--interpret`) frees loop rounds and functions, but has no keep loops yet: it asks
  `Facts::cleans` only. Its hook is `own::plan`, as in the backends.

## For the compiler

`src/own.rs` finds the keep loops and the target arena of each store. The backends ask `Keep` at three places:
the loop (`tn_side_enter`, a release per round, `tn_side_exit`), each store into older data (`tn_keep_str`,
`tn_set_in`, `tn_append_in`, `tn_map_put_in`, `*_in` allocations of literals) and each push (`tn_grow_in`).
Threads that share data will need counts or a shared arena only at these points.
