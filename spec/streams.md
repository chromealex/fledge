# Streams: `for r in q`

`for` also loops over a value that gives its items one by one: a struct whose own module has
`fn next(q: Q) -> T?`. Only the current item is in memory. In the standard library: `sqlite.query`,
`postgres.query`, `csv.open`, `csv.reader`, `fs.lines`, `regex.scan`.

```
use fs

fn main() {
	write_file("words.txt", "one\ntwo\n")
	for line in fs.lines("words.txt")? {
		print(line)
	}
}
```

A module of your own needs no more than `next`; `stop` is optional:

```
struct Count { at: int, end: int }

fn next(c: Count) -> int? {
	if c.at>=c.end { return none }
	c.at += 1
	return c.at
}

fn stop(c: Count) { print("closed") }

fn count(n: int) -> Count { return Count { at: 0, end: n } }

fn main() {
	for x in count(3) { print(x) }  // 1 2 3 closed
}
```

- The expression after `in` is evaluated once. `next` is called before each round; the first none ends the loop.
- The loop variable is read-only (FDG0007), as in every `for`. There is no form with an index: count yourself.
- **Who closes it.** When the loop made the value (`for r in sqlite.query(...)?`, any expression but a name), it
  calls `stop(q)` once when it ends: after the last item, `break`, `return` or a `?` that leaves the function.
  A variable, field or array item (`for r in q`) is yours: the loop never calls `stop`, so after a `break` the next
  loop or `next(q)` goes on with the item that follows. Call `stop(q)` yourself if you leave it early.
- The program's end by a runtime error calls no `stop`.
- **Errors.** `next` returns a `T?`, so an error looks like the end; the streams of the standard library keep it in
  `q.err`. To see it, name the value: `let q = ...`, loop, then check `q.err`. A `next` that returns a `T!` is FDG0006.
- Loops over the same `q` inside each other share it: each `next` takes one item.
- Arrays, ranges, strings, channels and the types of `collections` loop as before. `parallel for` takes no stream.
