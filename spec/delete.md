# delete

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`delete x` frees one struct, array or map at once. Programs rarely need it: the compiler frees memory by itself (spec/memory.md).
That includes the nodes of lists and trees where each has one owner (spec/memory.md, "Linked structures"). Use it where a
long-running program keeps changing linked structs that have several (graphs, lists with `prev`, a cache that throws out old
entries), when its memory grows and a profile shows that these structs are the reason.

```
struct Entry {
	key: int
	value: int
	next: Entry?
}

fn push_front(head: Entry?, key: int) -> Entry {
	return Entry { key: key, value: key*2, next: head }
}

fn drop_first(head: Entry) -> Entry? {
	let rest = head.next      // read what you still need first
	delete head
	return rest
}
```

- `delete` is a statement. The word is only special in front of a name on the same line, so a function or variable may
  still be called `delete`.
- `x` is a struct, an array, a map, or a `T?` that holds a struct: `none` is left alone.
- **Only this one object is freed.** The structs, arrays and maps in it stay, since something else may use them.
  Delete them one by one, the inner ones first, as you would in C.
- Texts in it need no care. A text that something else still uses stays as it is. Its own memory is given back
  with its region (spec/memory.md), not by `delete`.

## After delete

Every use of a deleted struct stops the program with FDG1035: reading a field, setting one, and deleting it again.
This holds in every mode, also in `--release`, until a new struct takes its place (see below). Copying the reference
around is not a use.

```
struct P {
	x: int
}

fn main() {
	let a = P { x: 1 }
	let b = a
	delete a
	print(b.x)                // FDG1035: this object was deleted
}
```

The compiler reports the plain case itself: a variable that is used after `delete` in the same block (FDG0036). Give it
a new value first.

**What this check cannot see.** The memory of a deleted struct is used again for a new struct **of the same type**. An
old reference then leads to the new one, and nothing stops:

```
struct P {
	x: int
}

fn main() {
	let a = P { x: 1 }
	let old = a
	delete a
	let c = P { x: 7 }
	print(old.x)              // a release build may print 7 here
	delete c
}
```

So the program can see wrong values of the right type, but never the memory of another type, a wild pointer or a
crash. `run`, `test`, `build` and `build -g` wait until 1000 structs of the type were deleted before they use the
oldest place again, so tests find most of these mistakes; a release build takes the newest place at once, which is the
fastest. Set the fields and variables that lead to a deleted struct to something else.

## Arrays and maps

`delete xs` gives the memory of the items back and leaves the array empty; `delete m` does the same for a map. The
structs in it are not freed. An old reference finds nothing there: `len` is 0, a loop over it has no rounds, an index
stops with FDG1001 and a missing key with its usual error. Adding to it, or deleting it again, stops with FDG1035.

```
struct Node {
	name: str
	kids: [Node]
}

fn drop(n: Node) {
	for k in n.kids {
		drop(k)
	}
	delete n.kids
	delete n
}

fn main() {
	let root = Node { name: "root", kids: [] }
	push(root.kids, Node { name: "leaf", kids: [] })
	drop(root)
}
```

A field that you delete still holds the empty array. Give it a new one (`n.kids = []`) before you add to it. As with
structs, a new array or map of the same type may take the place of a deleted one, and an old reference then leads to it.

## Items of a list, and loops

A deleted struct stays in the arrays and maps that hold it, as a reference that must not be used. Take it out first
(`remove`), or put something else there. Deleting items while a loop goes over them is fine, as long as no later round
uses a deleted one:

```
struct P {
	x: int
}

fn main() {
	var ps = [P { x: 1 }, P { x: 2 }]
	for p in ps {
		delete p
	}
	ps = []
	print(len(ps))
}
```

## Threads

A thread, a task and a part of `parallel` can delete what they made themselves. Data that goes to another thread is a
copy (spec/concurrency.md), which its new owner may delete. A struct from outside of a `parallel` part cannot be deleted
in it: the compiler refuses that where it sees it, and FDG1035 stops the rest.

## What it costs

A program without `delete` is the same as before: the same machine code, the same size. In a program with `delete`
only the struct types that it deletes change:

- each struct has 16 bytes more, and each use of a field first looks whether it was deleted;
- `T?` of such a type needs no memory of its own any more;
- texts in the struct stay until their region ends;
- an array or map of a type that the program deletes is checked when something is added to it;
- a store that replaces such a struct in older data does not free it by itself (spec/memory.md, "Replaced values"),
  because an old reference may be left. Loop rounds and functions still free the ones that nothing can reach.

`delete` cannot free texts, enums and value structs (FDG0035), nor `@c` structs, whose layout C knows.
