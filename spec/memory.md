# Memory

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Fledge has no garbage collector and no pauses. The compiler decides when memory is freed; the program never
waits for a collector, and freeing costs the same at every point of the run.

A map that is full moves all its entries into a table of twice the size, within one `m[k] = v`: with a million entries that
takes milliseconds. Removed keys leave their room, so a program that needs even times can put as many keys in at the
start as it will need and remove them again.

## Regions

Each thread allocates from a bump allocator: a stack of chunks, where making a value only moves a pointer.
Memory is given back by regions, never one value at a time:

- **Loop rounds.** When nothing a round made can be reached after it, the next round starts where the last one
  started (one compare and one store per round).
  A function without captures can take numbers, booleans, plain enums or immutable text, run
  callbacks on private data and return a scalar. The function can also take no arguments.
  A struct parameter can hold numbers, booleans, plain enums and text. A callback can
  update the numeric fields. If any function writes a text field of that struct type, even
  through another name, this rule no longer applies. Pointers and nested structs are excluded.
  See tests/rounds/isolated_config.fdg and tests/rounds/isolated_label.fdg.
  The function can also take arrays of numbers, booleans or plain enums. A callback can
  update their items in place. If any function uses `push` or `insert` on an array with the
  same item type, the array can keep a new buffer and this rule does not apply.
  See tests/rounds/isolated_array.fdg and tests/ok/isolated_array_growth.fdg.
  It can free temporary data with the round or on return. Native builds preserve direct
  tail calls so that recursion can run without growing the stack. Both interpreters can free
  the data on return even for a direct tail call. A loop can append each score to an array
  without keeping the working data used to score each text. See tests/rounds/isolated_text.fdg
  and tests/rounds/isolated_tail.fdg.
  This rule needs fixed code without threads. Globals may hold numbers, booleans or plain
  enums. For example, a callback can update a global counter without keeping its work array.
  See tests/rounds/isolated_counter.fdg. Only numeric calls to the standard math module
  are allowed as foreign calls.
- **Functions** that return a number, bool or plain enum free everything they made when they return.
- **Keep loops.** A round that stores values into data that is older than the round (an outer array, map,
  struct or variable) still frees everything else. Such a round runs in a side arena, and every store puts its
  value into the arena of the data it goes into:
  - a str is copied there if it is younger (texts never change, so nobody can tell the copy apart);
  - a struct, array or enum literal is made there directly, and its parts are kept the same way;
  - a value read from older data is old enough already, also under a name of the round: `let x = w.b`, the item of a
    `for x in`, or a name of a pattern as in `if let n = w.top { w.top = n.next }`. See tests/memory/named_store.fdg;
  - a push, an `insert`, a map store or a text that grows with `+=` takes its new memory from that arena;
  - a str variable set in such a loop keeps one buffer, which the next value overwrites as long as nothing has
    read the old one.
  - a `var` that nothing sets again counts as a `let`.
- **Large data.** Items of arrays and tables of maps of more than 4 KB come from `malloc` or `mmap`. They are
  listed in their region and freed with it. The region is always that of the array or map they belong to. Builds
  with `--emit-c` and `-fsanitize=address` stop with a message where that is not so; tests/memory.sh makes them.

- **Calls that store into their arguments.** A function whose only stores into data it did not make are of such
  values (texts, numbers, literals) is called from a keep loop like a store: the loop gives it the arena of the
  oldest data it passes (`tn_ks`), and the function puts what it stores into that data there. So
  `for line in lines { add(totals, parse(line)) }` frees each parsed line.
- **Made in this round.** A store, push or call keeps nothing when everything that its place or the arguments it stores
  into lead to was made in the same round: `let c = Ctx { .. }; fill(c)` frees `c` and all that `fill` put into it.
  The compiler follows each way one value gets into another, through functions and recursion too; a struct
  that holds one array from before the loop counts as old. Unknown, so old: module-level variables, captured
  values, results of function values (but those below), data of other threads.
- **Calls of function values.** A round that calls a function value frees what it made when no function that the
  program makes a value of that type keeps anything, and the type gives back a number, bool or nothing:
  `on(lines[i])` in a loop over the lines of a stream, as `llm.stream` calls `on_text`. Values that C or
  JavaScript give have unknown functions, so their types do not count. See tests/memory/stream_callback.fdg.
  A type that gives back an array, struct or other data counts too when each of those functions makes what it gives
  back: none of them can reach data of that type through its parameters, what it captures, module-level variables
  or C code. Its result is then new data, like what such a function gives: `all.cur = f(i)` with
  `f = i => [i, i*2]` frees the array it replaced, also in a function that the loop calls. One function of the type
  that gives back what it got or captured (`a => a`) makes the whole type unknown. See tests/memory/fn_value.fdg.
  A type that the program calls but never makes a value of keeps nothing either: `tell: fn(Note)?` of a library function
  that nobody gives a function. What a `test` does counts only in `fledge test`. See tests/memory/no_callback.fdg.
- **Long temporaries.** A text read by `read_file` (or trimmed, replaced, upper- or lower-cased from one) that only
  one `split`, `trim`, `replace`, `upper` or `lower` sees is freed right after that call. Files of 2 MB and more are
  read into pages of their own, which go back to the system when they are freed. `split` gives them back while it
  makes the pieces (8 MB at a time), so the text and all its pieces are never in memory together.
- **Keys of `sort_by`.** The array of keys that `sort_by(a, f)` makes goes back right after the sort, not with its
  region, so a second `sort_by` of the same data does not hold the keys of the first. See
  tests/ok/split_long_text.fdg.
- **Split loops.** `for x in split(s, sep)` makes each piece in its round, without the array of all pieces; a
  piece that the round stores into older data is kept like any value made in the round. Each round frees its piece even when
  the body itself makes nothing, and a round that stores the piece (`counts[w] = ..`) frees the others.
- **Texts joined once.** `let out: [str] = []`, then only `push(out, x)` statements, then one `join(out, "sep")` with a
  literal separator in a later statement of the same block: the compiler builds the text itself instead of the array,
  so the texts and the array are never held next to the joined text. Any other use of `out` (`len`, a read, a second
  join, a closure, a push in `parallel` code) keeps the array.
- **Texts of one variable.** `var t = ""` (or another short literal), then only `t += x` and `len(t)`, then one
  `trim(t)`, `upper(t)`, `lower(t)` or `replace(t, ..)` as its last use in a later statement of the same block: that
  call changes the text in its own buffer when it is long, as it does for what `read_file` gives.
- **Regions of calls.** `let a = f(x)` or `let a = f(x)?` in a block, where `f` calls `read_file` itself and gives
  back data (not a number or a text): the call runs in a region of its own, and when it returns, what it gave back
  moves out of the region and the rest is freed (src/regions.rs). It moves only when the function makes all of it:
  no parameter, older data or C code can reach it (src/links.rs, `Sum::new_result`); else the call stays as it was.
  A function of `parallel for` counts as making what it stores into the values that it captured, and the caller
  sees which of them it stores into. See tests/memory/call_region.fdg and bench/flagship (785 → 524 MB).
- **Returns from keep loops.** A `return` inside keep loops ends their arenas when the value is a number, a
  plain value, a text (copied below them first), data from outside them, `{}`, or an array, struct or enum value
  written in the `return` itself with numbers and texts in it (made below them). The last is also what `?` and
  `fail` give back. A loop with a `return` of other data made in a round is no keep loop. A store of what `f(x)?` gives
  (`p = scan(t)?`) keeps the value like `p = scan(t)` does. See tests/memory/keep_try.fdg.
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
  - what a round read stays valid until the round ends, also a value it replaced: that is freed at the start of the
    next round, with the parts it has then; values of the round are gone then, and functions it
    called keep nothing of it: they store only new values into older data, or values that were there before (below).
- **Replaced in a called function.** A function that stores into its parameters' data
  (`fn put(all: All, i: int) { all.cur = parse(i) }`) stores there what a call made, `push(all.q, parse(i))` too:
  it moves to the arena of the loop that called it. What such a store of a field or an array item replaces, and what
  `pop` and `remove` take out of an array there, are freed like in the loop itself, when the loop lets the function.
  Types of values that the loop also stores into other older data stay: `push(hist, all.cur)` before the call keeps every
  `Node`, and the function still frees what it replaces of other types. The loop tells it which types stay (`tn_ksd`). Only what
  a loop of the function made itself is freed there also when its type is one of them.
  See tests/memory/kept_elsewhere.fdg. Not under `--hot`. Called from elsewhere, the function stores as before.
  A function that changes a text with an operator outside its loops (`all.log += line`, `all.names[k] += "x"` in a map)
  frees nothing this way.
  The function may have loops, and may call others that store into the same data (`step` goes through the units, and calls
  `think` for each). It passes the leave on, but not where the calls go round in a circle. What its own loop made in this
  call is freed at the next round of that loop, what was there before at the next round of the caller's loop, which may
  still hold it. See tests/memory/step_loops.fdg and tests/ok/step_frees.fdg.
  A function may also store a value that was there before the call: `u.target = t`, `push(u.near, g.units[i])`,
  `push(g.pool, pop(g.units))`, where it reads the value from a parameter or from data that a parameter leads to. The loop
  checks what it gives to such a parameter: only data from before the round (`aim(u, g.units[k])`, not `aim(u, make(i))`, for
  which the loop frees nothing). This is for the calls that stay: where the body can stand in place of the call, it does (see
  below). As for a store in the loop, the value then has two places, so nothing frees values of its
  type there, except one that `pop` or `remove` takes out of an array for the store: it moves, also through a variable
  (`let u = pop(g.units)`, then `push(g.pool, u)` in the same block or in a branch of an `if`, see
  below; tests/memory/taken_in_functions.fdg). See tests/ok/lent_values.fdg and
  tests/memory/lent_values.fdg.
  `let b = [..]`, stored once after that in the same block (`all.cur = b`), and otherwise only read, changed or filled
  with new values, is made in the loop's arena at once, so it counts like a value that a call made. Nothing in it may come
  from elsewhere: `let b = Box { item: all.cur }` has a value that was there before, so a loop that calls this function
  frees nothing. See tests/memory/callee.fdg and tests/ok/keep_callee_let.fdg.
  In compiled code a call of a function whose entire body stores one parameter into another one becomes that store:
  `w.item = v`, `w.items[i] = v`, `m[k] = v`, also deeper, as `w.map.tiles[y*w.wide+x] = v`. So it follows the same
  rules for sharing and freeing as the store written there. An index is made of parameters, their fields, literals,
  `+`, `-` and `*`, a key only of a parameter. The arguments still run once, in order and before the place is found:
  one that is a call stands in a `let` before the store. Additional statements
  (including invariant checks), hot reload, tracing, profiling and coverage keep the call intact.
  See tests/memory/item_setter.fdg.
- **Functions that move or store what exists already.** Only the caller knows how old `u` is in
  `fn bury(w: World, u: Unit) { push(w.dead, u) }`, or what `remove(w.alive, 0)` gives. So a loop that calls such a function
  is compiled with its body in place of the call, also when it calls more of them, and then follows the rules above. A
  runtime error names the same line. This is done when
  - the call is a statement of its own, or the whole value of a `let` or of an assignment to a variable;
  - a function that gives nothing has its `return`s in branches of `if` and `match`, not in a loop; one that gives a value
    has one `return`, at its end;
  - it has at most 40 statements, or 400 when the program calls it in one place, and does not call itself;
  - it has no parallel code, no `requires` clause that is checked, no Objective-C object and no `delete`, and no loop that
    frees its rounds by itself.

  A function that does not fit stays a call, and the loop looks at what it gives to it, as said above under "Replaced in a
  called function"; when that does not hold, it frees nothing. Hot reload,
  `build -g`, `--interpret`, tracing, profiling and coverage keep the calls. See tests/memory/moved_items.fdg.
- A `T` stored into a place of type `T?` gets a small box of 16 bytes. In `if let n = p.free { p.used = n }` the box of
  `p.free` is stored again, when the function also moves whole `T?` values, as `p.free = n.next` does.
  A counted loop can also accumulate a number returned by a helper that first reads an element
  from an array field and replaces a text field on that element. The index must be the counter
  or its remainder by a positive constant. The compiler can lift this store into the loop.
  Both interpreters use the same arena for the store if the remaining call keeps nothing.
  The new text can read the previous value. A helper that saves the text elsewhere still keeps it.
  See tests/rounds/frame_replace.fdg. Hot reload and embedding keep the original call.
  What `pop` and `remove` take out of older data is freed like a replaced value, with the key of a map entry; or it
  moves, when it is stored into one other place. That may be in a branch: after `let x = pop(a)`, `if keep { push(b, x) }`
  moves the item or gives it up, and so does `if k<len(a) { a[k] = x }`, which puts the last item in the place of another
  one (tests/memory/swap_out.fdg). The store may stand after `else`, in an `else if` or deeper in branches of `if`, but
  not in a loop, a `match` or an `if let` there. x has this one store; otherwise it is only read for numbers and texts, or
  its fields are set (`x.at = k`): no call gets x itself. The other branches and what follows the `if` must not use x. An
  item that is neither stored nor given up, as a `continue` comes first, stays until an outer region or the program ends.
  See tests/memory/branch_stores.fdg.
  `a[k] = a[len(a)-1]` with `pop(a)` right after it is the same, also with `let n = len(a)-1` before it (only a `let` without
  calls may stand between them) or `if k<n` or `if k!=n` around the store. k is a number, a variable or a field there.
  Texts of more than 4 KB are not freed this way.
- **New values made by calls.** A literal is made directly in the arena of the place that it is stored into. The value of
  a call is moved there when the round ends with it: `w.row = map(a, f)`, `w.grid[i] = array(n, 0)`,
  `w.names = split(s, ",")`, `w.box = make_box(r)`, also for a value that is several of these. Small data is copied, the
  data of a large array only changes its owner. The same holds for a variable stored once in the same block:
  the loop body, or a branch of an `if` or `match` in it (tests/memory/store_in_branch.fdg).
  With `let b = array(n, 0)`, then `b[0] = 1` and `w.row = b`, b is made there and stays the same data as
  `w.row`, so later changes through either show in both. This needs a value that has no other name:
  - `array` with plain items or texts; `copy`, slices, `filter`, `unique`, `keys`, `range` and `split` with such items
    (items that are arrays or structs belong to the other array too); `map` with a function that makes each item;
  - `map` and `filter` of a stream (spec/streams.md): they count as the loop that pushes each value into a new array. See
    tests/memory/stream_values.fdg;
  - a variable that nothing uses after the store, also when the store stands in an `if`: `let near = find(u)`, then
    `if len(near)>0 { u.near = near }`. Only new values may have gone into it. Each branch may have a store of its own. It
    may be a part of a literal, and the statement may also read a number or text of it: `Room { size: len(tiles), tiles:
    tiles }`. With `let r = Room { tiles: tiles }`, then a store of r, both move;
  - a function of the program whose every `return` gives a new value or a variable of that kind;
  - else a function of the program that cannot give back something older: no parameter, no module-level variable that it or
    a function it calls uses, and no C function can give it data of a type in the result, and no two parts of the result
    have the same type, unless they are texts or plain values.

For a shallow `copy(grid)` of an older array of scalar arrays, the outer array alone can move.
Its rows are shared. Replacing the outer array reclaims its own storage, while replacements of
individual rows of this type keep the rows alive.
With `g.shots = filter(g.shots, f)` and a part of an array in its own place (`g.log = g.log[1..]`), also in a called
function, only the new array is kept and the old one is freed. The items that are left out are freed too when no array of
this type has a second place or name in the program: it is never stored elsewhere or captured, and no function that may
filter one, itself or in a call, has it in a parameter, a variable (`let shots = g.shots`), a `for x in` around that,
or the place of a store whose value does it (`g.shots[0] = make(g)`).
Otherwise the items stay, as those of a type with two places.
An item may move inside its own array too. `g.shots[i] = pop(g.shots)` frees the item that it replaces. `g.shots[n] = s` after
`let s = g.shots[i]` gives an item two places for a moment, so no item of this type is freed: neither one that `pop` takes
out, nor one that a store replaces. Values of other types in the items are. So take dead items out with `filter`, `remove` or
that `pop`, not by moving the others down by hand.

A function value is made in the older arena as other literals are: `u.on_hit = d => d+k`. What it captures may be numbers,
texts and older data. One that is replaced stays, 8 bytes and what it captures, as its size is not known there.

A literal may hold values from older data next to values that a call makes: `u.state = Chase(w.units[i], path(m))`. The
new parts move and the older one stays where it is, as long as no new part, nor the literal itself, is or holds a value of
the older part's type. Else the loop frees nothing per round. The older part then has two places, so its type is never
freed by this loop (see "Replaced values"). `c ? a : b` between two older values is an older value too. Between literals
the same rule holds for the parts of both: `c ? Idle(3) : Chase(w.units[i], path(m))`. One between an older value and a new
one of its type is not known to be either, and the loop that stores it frees nothing. See tests/memory/mixed_store.fdg.

A loop that stores anything else into older data (a young array held in a variable, a call to a function that
keeps what it gets in other ways, a `parallel for` whose slots or items get texts, arrays or structs) frees nothing per round,
as before. What it made stays until an enclosing region ends or the program ends.

**Parts of a round.** In such a loop the statements that keep nothing still free what they make: `n += len(report(w))`, or a
few in a row with variables that no later statement uses. Each such part is a region of its own (src/regions.rs,
`free_parts`). So only what the other statements make stays. The same goes for a function that such a loop calls and that
cannot free its own garbage. A part has no `return`, no `break` or `continue` of the loop, no value with a handle, a
pointer or an `objc.id` in it, no parallel code, and no direct call of a C function. Not under `--interpret` and `--hot`. See
tests/memory/free_parts.fdg.

This matters for callbacks from C, and for functions that a loop calls each frame when the loop cannot let them free
(see "Replaced in a called function"). `g.items = []` in such a function leaves the old array behind at every call:
4 KB for 500 ints, about 0.8 GB an hour at 60 frames a second.
A function or callback that stores into older data also keeps what it makes for itself.

These ways keep memory flat (tests/memory/frame_calls.fdg):
- empty an array of numbers with `pop` and fill it again: it keeps its room (texts in it still add up);
- let an array of the program grow in place;
- replace values in the loop itself or in functions that it calls, with new values (tests/memory/step_loops.fdg);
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
- a function that frees what it made and takes objects has an autorelease pool, drained at its end after its
  objects. Such a loop has one pool, drained every 64 rounds and at the end of the region around the loop: an object
  that a method autoreleased lives up to 64 rounds longer than the round's own reference (a pool for each round
  cost more than the call itself). Bindings take +0 results with `fdg_objc_msg_claim`, which keeps them out of the
  pool. A loop or function that frees nothing has none, and objects stay as long as other data does;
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

## Linked structures

A list, a stack, a queue or a tree of structs with `next: Node?` fields often lives as long as the program, while its nodes
come and go. In built programs and `fledge run` the compiler frees such a node as soon as nothing leads to it any more,
with all that only it leads to, when it can prove for the whole program that every struct of that type has **one owner**
at a time: a field, an array item or a map value. A variable may name a node besides; the node then stays until the
variable is read for the last time.

```
struct Node {
	value: int
	next: Node?
}

struct Stack {
	top: Node?
}

fn put(s: Stack, value: int) {
	s.top = Node { value: value, next: s.top }     // the old top moves from `s.top` to `next`
}

fn take(s: Stack) -> int {
	if let n = s.top {
		s.top = n.next                             // n has no owner now: it is freed when the function ends
		return n.value
	}
	return 0
}

fn main() {
	let s = Stack { top: none }
	for i in 0..1000000 {
		put(s, i)
		assert take(s)==i
	}
}
```

The memory of this program does not depend on the number of rounds. Nothing changes in what a program does; a type for
which the proof fails is freed with its regions, as all others. That is so when

- a node can have two owners: a list with `prev` links, a graph, a node that is in a list and in a map;
- a node goes to code that is not known when the program is compiled (a function value, C), to a thread, a task or a
  global;
- the program deletes structs of this type itself ([delete](delete.md)).

A node that is in an array or map when the whole array or map is replaced stays until its region ends. `fledge run
--interpret` and `--hot` free nodes only with their regions. Structs that the compiler frees this way have 16 bytes more.

## Limits

- When a direct call passes a capture-free function literal, the compiler can specialize the callee and
  check the effects of that function. For example, grouping by `x => len(x)` need not keep a round alive.
  A fresh struct can carry the function in a field. Its immutable local must appear only at that
  call site. The callee may invoke the field and access other fields. Passing the struct on or
  replacing the function keeps the indirect call. See tests/rounds/frame_value.fdg.
  A function that saves its arguments still retains them. Reload, tracing, profiling and coverage keep
  the original indirect call.
- These loops still free nothing per round: one that calls an unknown function value (one that C gives, or of a type
  that one function gives back data it got); one that calls a function which stores a struct or array from a variable
  that it declares inside an `if` or a loop, or stores more than once, into data older than the loop, or a value made by
  a call inside a loop of that function; one that gives a value of the round to a function which stores it as it is into
  data older than the loop (`add(g, Unit { .. })`), when the body of that function cannot stand in place of the call (see
  "Functions that move or store what exists already").
  A function with keep loops of its own frees nothing that it replaces outside of them.
- The box of a `T` stored into a place of type `T?` stays until the program ends or its arena goes, when the loop also
  stores a whole `T?` that exists already. After `let top = p.free`, store `top` and not the `n` of `if let n = top`.
- What `remove` takes out of a map stays in memory when a function that stores nothing does it (`fn kill(w: World, id: int) {
  remove(w.all, id) }`), and when the values are structs of numbers only and the loop makes nothing else. In the first case
  write the `remove` in the loop itself.
- A node that functions move from list to list as `Node?` (`fn take(l: List) -> Node?`) leaves its box of 16 bytes each time. An
  object that is in two places for a moment, such as in a list and in an event, is not freed when the loop replaces it.
- A value stored into a long-lived container stays as long as the container when the store is not in a keep loop
  (see "Replaced values"), or when the loop also stores a value of its type read from older data.
- Values that a loop inside another such loop replaces in data older than both (levels outside, frames inside) are freed
  in the rounds of the inner loop, unless the round of the outer loop has something around the inner one that may hold
  such a value: a variable or the array of a `for x in` whose type is or contains a type that is freed, or a function
  value. When the inner loop also sets a `str` variable from outside both, a variable that holds a text counts too. Then
  they are freed at the next round of the outer loop, and until then memory grows with the rounds of the inner one. A loop in a function of its own frees them in each of its rounds.
- A function that gets data of the type that it returns (`fn smooth(a: [int]) -> [int]`) may return what it got. A loop that
  stores its value into older data then frees nothing per round. Copy the value into an array of the round and store
  that (`let b = array(0, 0)`, `for x in smooth(a) { push(b, x) }`), or let the function change an array in place.
- A counted loop whose only work is `d.text += piece` grows the text in a local buffer. Nested counted loops
  work too. The receiver must be a variable. Bounds and pieces can use literals, variables, `str` and `len`.
  Field reads (even through another name), arithmetic, `chr` and parsing prevent this. Programs with globals,
  callbacks, concurrency, exports or active struct invariants keep each store in the loop.
  Other field appends and appends to individual array or map items can copy every prefix and use quadratic
  space. For those, build the text in a local variable or collect an array and `join` it at the end.
- Texts of more than 4 KB that a loop replaces in older data (a field, an array item, a map entry) are freed only with that
  data: 3000 rounds of `d.t = base+str(i)` with 10 KB texts take 31 MB, with 4 KB texts nothing. A text in a variable of the
  round or of the function has no such limit: `let t = read_file(p)` and `t = base+str(i)` stay flat at any size. So work on a
  large text in a variable, and store only what you need from it (numbers, short pieces), or let the data end with the
  function that made it. `run --interpret` frees replaced texts of any size in fields, but not in items and entries.
- In both interpreter modes, a counted loop containing only a plain assignment to a local can reclaim
  the previous round before the next one begins. The right side must be independent of that local and
  must not keep memory elsewhere or take Objective-C objects. The final round stays live, so the last
  result remains available after the loop. Empty loops keep the original value.
  This also works for a single field of a local initialized with a fresh struct literal immediately
  before the loop. Neither bound nor the right side may refer to that local. In a run without hot reload,
  the loop can also call a function whose entire body sets one field of its first argument to its second
  argument. Embedded programs keep the conservative behaviour because the host may replace the function.
  Earlier aliases rule out this field optimization.
- For a private array the interpreters can also reclaim earlier rounds of
  `for i in 0..n { a[i%k] = value }` with a positive integer constant `k`. The start must be known to
  be nonnegative and the counter an `int`. An array literal, `array` or `map` must create the local
  immediately before the loop. The bounds and value must have no access to that array. The same
  restrictions on the value apply as for global writes below. Each index check and write still runs.
  The last `k` rounds stay live, including when the loop ends partway through a pass over the array.
  In a shorter loop every round stays live. Earlier values in untouched slots remain available.
  The same rule covers a field of an element or a cell at a fixed column, such as
  `a[i%k].v = value` or `a[i%k][1] = value`. The struct or row must itself be a fresh
  construction. An outside reference to a shared element can still observe earlier writes.
- With the same restrictions, both interpreters can reclaim middle rounds of two more loops.
  A private map can receive `m[i%k] = value` after a map literal and at most one independent
  assignment at a literal key. Keys are `int`, or texts `str(i%k)` and `"literal" + str(i%k)`; the
  store may also be a call of a function whose whole body is `m[key] = value` on its parameters.
  The first `k` rounds stay live to build the map.
  A private queue starting with an empty array literal can use `push(q, value)` followed by
  `if len(q)>k { remove(q, 0) }`. The first `k+1` rounds stay live because a push can grow
  the buffer before the removal. The limit must be a positive integer literal below 2147483647.
  Both loops retain the last `k` rounds and preserve insertion order. Reading the queue or map
  in the value or either bound prevents this reuse.
- A function that stores into a map it gets frees the value it replaces when a loop calls it: texts in any such
  function, other values when its whole body is `m[k] = v` (the store then stands in the loop, like a setter of a
  field). A known limit of 1.0: a function that does more, such as a cache in a struct field that `remove`s old
  keys before it stores, keeps every array, map or struct it ever stored there until the loop ends, in every mode;
  texts are freed in built programs and `fledge run`, not under `--interpret`. Planned for 1.1
  (tests/growth_known.txt, "map of a field by a function").
- A known limit of 1.0: a long-running loop that replaces a whole array of linked structures in older data and moves their
  nodes between its items grows. Example: each round sets `t.piles = array(3, none)`, makes new nodes with `next: T?` links, and
  helper functions move them between the piles (bench/public/awfy/fdg/towers.fdg keeps about 0.5 KB a round). The old
  nodes are in the array that `t.piles = ...` replaces, and that store does not look into it (see "Linked structures"), so
  they stay until the loop ends. Notice it by peak memory rising with the number of rounds (`/usr/bin/time
  -l`, or tests/growth.py on a small copy). Ways around: make the structure a local of the round (`let t = Towers { .. }`
  inside the loop body) and give back only numbers or texts, or run each batch of rounds in a function that returns
  nothing from the structure. Planned for 1.1, with the map cache above, as one task: freeing a replaced structure
  that only its own parts reach.
- In fixed interpreter code a counted loop can also overwrite a [global](globals.md#memory) directly.
  Its only statement must assign an independent value. The check follows calls and captures because
  even a pure helper can read the previous global. The only exception to the purity requirement is
  a generated JSON reader as described in [Globals](globals.md#memory). A possible early exit
  before the write, an indirect call or a user extern rules out this reuse.
- A counted loop can also replace a `[[int]]` field of a struct parameter and then work with the
  new cells. For example, each round can assign `s.rows = [[i], [i]]`, increment `s.rows[0][0]` and
  add that cell to a local total. The interpreter checks the whole body. The initializer must build
  a fresh grid from scalar inputs without reading the old grid, even through another parameter.
  Only assignments to cells or scalar locals and assertions using those cells or scalars may follow.
  Calls that could save a row and writes to other containers rule out this reuse.
- Both interpreters can also reclaim discarded pushes on a private stack. The counted loop must
  immediately follow an empty array literal bound to a local `q`. Its body must be
  `push(q, value)` followed by `if len(q)>limit { pop(q) }` with an integer literal or local limit.
  The bounds and value must be independent of `q`, and the value must neither keep data elsewhere
  nor take Objective-C objects. A round stays live if the stack kept the item or grew its buffer.

## For the compiler

`src/links.rs` knows which values may be connected: classes of variables and values in each function, and a summary
of each function for its callers (`Sum`). With `FLEDGE_TEST_NO_LINKS=1` in the environment of the compiler it
answers "old" to everything; only for tests that compare both.
`src/linear.rs` finds the places where a node of a linked structure loses its last owner. `FLEDGE_LINEAR=2` in the
environment of the compiler prints what it proves and why not; `FLEDGE_TEST_NO_LINEAR=1` turns it off, only for tests that
compare both.
`src/own.rs` finds the keep loops and the target arena of each store. The backends ask `Keep` at four places:
the loop (`tn_side_enter`, a release per round, `tn_side_exit`), each store into older data (`tn_keep_str`,
`tn_set_in`, `tn_append_in`, `tn_map_put_in`, `*_in` allocations of literals), each push (`tn_grow_in`), and each
call of a function of `Facts::pkeep` (`tn_ks = side` before it; the function takes it first, and
`own::Target::Outer` stands for it).
Loops that free replaced values (`Keep::reuse`) enter with `tn_side_enter_f`, call `tn_side_round` at the start of
each round, call `tn_drop_in` with the shape of the old value (`own::shape`) before a store of `Keep::drops`, and
keep texts with `tn_keep_new`, map values with `tn_map_put_drop`. `Keep::made` lists the stored values that
`tn_keep_made` moves, `Keep::outs` each `pop` and `remove` that calls `tn_drop_in` or `tn_map_del_drop`. Threads that share data will need counts or a shared arena only at these points.

What a round frees is safe because nothing older can point at it. That rests on these rules; each has a program that
reads freed memory without it (`tests/ok/keep_rules.fdg` has a test with the number of each of 1 to 9):

1. `param_keepers` takes a function only if everything it stores into data of its parameters is made by the store
   itself (a text that is copied, a literal, a call that takes the arena). A value that exists already cannot move to
   another arena, so a loop around a call that stores one frees nothing the call made.
2. A function that keeps in any other way takes no arena, and neither does any function on the way to it.
3. `target`: a store goes into the arena of the oldest data that it may reach, over all arguments that a call stores
   into. Memory that lives too long is waste; memory that lives too short would be a fault.
4. `round`: a value counts as made in this round only if everything in its class is. A new struct that holds an old
   array is old.
5. A loop in such a function frees its own rounds, and what it stores for the caller goes into the arena the caller
   gave (`Target::Outer`), never into the one of the loop.
6. A function takes `tn_ks` before anything else and passes it on by setting it again right before each call, after
   the arguments: no call in between can take it.
7. `calls` sees every call of a statement, also in conditions, arguments and arms. One that is missed would store
   into the arena of the round.
8. A loop frees a replaced value only when no called function may have shared it.
9. A function that stores into data no argument leads to, or calls a function value that may, is `wild`: a loop
   around it frees only what the calls cannot have kept.
10. At run time, data that grows does so in the arena it is in (`tn_home`), because the target of 3 can be older than
    the array or map itself (`tests/ok/keep_map_choice.fdg`); the key and the value still go to the target: an older
    arena is safe for them.
11. After a runtime error that is caught, `tn_sides` and `tn_ks` are as they were before (`tn_sides_back`): side
    arenas are in stack frames that are gone.
12. Hot reload (`src/hot.rs`) refuses a change of a summary or of `pkeep` of a function that running code may call
    (`tests/hot.sh`, "edit").
13. A store is made safe only where `src/own.rs` sees it: in the code of the loop, or in a function that the loop calls
    and gives the arena. What parts of `parallel` store into slots, and what a function does that is handed over by
    name, counts as kept (`tests/ok/keep_by_name.fdg`, `tests/ok/parallel_slots_loop.fdg`).
14. A loop and its target are on the same thread. `tn_ks` never goes to a part, a task or a function value.
15. `return` out of keep loops copies what it gives back below them, or their arenas become part of the current one
    (`exits`, `below`, `tn_side_drop`).
16. What is freed before its round ends (`tn_drop_text`, the `_own` functions) was made by the expression itself, and
    nothing else names it (`fresh_text`).
17. A null target means the current arena.

What is not known counts as kept, so that a case that was forgotten costs memory and no data. `src/fast.rs` names
every expression, built-in and operation of threads that keeps nothing. It leaves a store to `src/own.rs` only by
writing it down (`Look::trust`), and a loop in which `own::plan` has no place for one of these frees nothing.
