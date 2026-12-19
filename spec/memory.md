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

- **Calls that store into their arguments.** A function whose only stores into data it did not make are of such
  values (texts, numbers, literals) is called from a keep loop like a store: the loop gives it the arena of the
  oldest data it passes (`tn_ks`), and the function puts what it stores into that data there. So
  `for line in lines { add(totals, parse(line)) }` frees each parsed line.
- **Long temporaries.** A text read by `read_file` (or trimmed, replaced, upper- or lower-cased from one) that only
  one `split`, `trim`, `replace`, `upper` or `lower` sees is freed right after that call. Files of 2 MB and more are
  read into pages of their own, which go back to the system when they are freed.
- **Split loops.** `for x in split(s, sep)` makes each piece in its round, without the array of all pieces; a
  piece that the round stores into older data is kept like any value made in the round.
- **Returns from keep loops.** A `return` inside keep loops ends their arenas when the value is a number, a
  plain value, a text (copied below them first), `[]` or `{}` (made below them) or data from outside them. A
  loop with a `return` of an array or struct made in a round is no keep loop.
- **Results of standard C.** `encoding` writes its results in place in a Fledge text, and the libsodium
  functions of `crypto` read their texts in place: no copies of large data.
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
  - what a round read stays valid until the round ends; values of the round are gone then, and functions it
    called keep nothing of it: a loop that calls a function storing into older data (`Keep::calls`) frees no
    replaced values.
  Texts of more than 4 KB and items of old arrays and maps that are not overwritten (`pop`, `remove`) are not
  freed this way.

A loop that stores anything else into older data (a young array held in a variable, a call to a function that
keeps what it gets in other ways) frees nothing per round, as before. What it made stays until an enclosing region ends, or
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

- A value stored into a long-lived container stays as long as the container when the store is not in a keep loop
  (see "Replaced values"), or when the loop also stores a value of its type read from older data.
- Texts of more than 64 KB come from `malloc` and are freed only at exit.
- The interpreter (`--interpret`) frees loop rounds and functions, but has no keep loops yet: it asks
  `Facts::cleans` only. Its hook is `own::plan`, as in the backends; with keep loops it needs `Keep::drops` and
  `Keep::reuse` too (tn_side_enter_f, tn_side_round, tn_drop_in, tn_keep_new, tn_map_put_drop).

## For the compiler

`src/own.rs` finds the keep loops and the target arena of each store. The backends ask `Keep` at four places:
the loop (`tn_side_enter`, a release per round, `tn_side_exit`), each store into older data (`tn_keep_str`,
`tn_set_in`, `tn_append_in`, `tn_map_put_in`, `*_in` allocations of literals), each push (`tn_grow_in`), and each
call of a function of `Facts::pkeep` (`tn_ks = side` before it; the function takes it first, and
`own::Target::Outer` stands for it).
Loops that free replaced values (`Keep::reuse`) enter with `tn_side_enter_f`, call `tn_side_round` at the start of
each round, call `tn_drop_in` with the shape of the old value (`own::shape`) before a store of `Keep::drops`, and
keep texts with `tn_keep_new`, map values with `tn_map_put_drop`. Threads that share data will need counts or a shared arena only at these points.
