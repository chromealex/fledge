# Streams: `for r in q`

`for` also loops over a value that gives its items one by one: a struct whose own module has
`fn next(q: Q) -> T?`. In the standard library: `sqlite.query`, `postgres.query`, `csv.open`, `csv.reader`, `fs.lines`, `regex.scan`, `unicode.scan`.

```
use fs

fn main() {
	write_file("words.txt", "one\ntwo\n")
	for line in fs.lines("words.txt")? { print(line) }
}
```

**An error in the middle is the error of the loop**: after the last item the loop calls `ended(q)` of the module,
when it has one, which fails if the stream ended by an error (`fs.lines`, `fs.files`, `csv`, `sqlite.query`). In a function that
returns a `T!` the loop returns that error, as `?` would; elsewhere the program stops with FDG1018. To go on after
an error, read by hand: `fs.next(l)` and `csv.next(r)` give none at an error too, and `csv.err(r)`, `fs.err(l)`,
`sqlite.err(q)` and `postgres.err(q)` say why, or "" when nothing went wrong, at any time.

`map`, `filter`, `sum`, `count`, `any` and `all` with a function also take a stream, in one pass and without an
array of its items: `sum(regex.scan(p, s), m => long(m.groups[1]))`. They are that loop: the stream stops when
`any` or `all` has its answer, and a read error is the error of the call.

A second stream type of a module, `Q`, has `q_next`, `q_stop` and `q_ended` instead (`fs.Files`: `fs.files_next`).

A module of your own needs no more than `next`; `stop` and `ended(q) -> !` are optional:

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
- A function call always counts as made by the loop, also when the function returns a stream that exists already:

```
use fs

struct Job { input: fs.Lines }

fn input(j: Job) -> fs.Lines { return j.input }

fn main() {
	write_file("in.txt", "head\nrow 1\nrow 2\n")
	let j = Job { input: fs.lines("in.txt")? }
	for line in j.input { break }        // a field: stays open, "head" is read
	for line in input(j) { break }       // a call: the loop stops it after "row 1"
	print(fs.next(j.input)??"closed")    // closed
}
```

Loop over the field or a variable (`let q = input(j)`) to keep it open.
- The program's end by a runtime error calls no `stop`.
- A `next` that returns a `T!` is FDG0006.
- Loops over the same `q` inside each other share it: each `next` takes one item.
- Arrays, ranges, strings, channels and the types of `collections` loop as before. `parallel for` takes no stream.

## Memory

The loop frees each item before it takes the next one, so a file of any size needs a few MB. Two rules keep it so.

**In your `next`:** store only numbers and bools, and call nothing that puts a text, array, map or struct into data
that is older than the round: no `q.err = "..."`, no `push(q.seen, x)`, also not in a function that `next` calls.
Pushing into an array that came as a parameter or out of a `T?` counts too. One such line makes the loop keep
everything until it ends, even when it never runs. For an error, store a number and make its text in `err`:

```
struct Count { at: int, end: int, bad: int }

fn next(c: Count) -> int? {
	if c.at<0 { c.bad = c.at }       // a number, not a text
	if c.at<0||c.at>=c.end { return none }
	c.at += 1
	return c.at
}

fn err(c: Count) -> str {
	if c.bad==0 { return "" }
	return "count: starts at "+str(c.bad)
}

fn main() {
	let c = Count { at: 0, end: 3, bad: 0 }
	for x in c { print(x) }
	if err(c)!="" { fail(err(c)) }
}
```

**In the body:** keep texts, or a new array of them: `push(names, f[1])`, `push(rows, [f[0], f[1]])`. `push(rows, f)`
and `push(rows, copy(f))` keep every item. With `--interpret`, a loop that keeps anything keeps every item.

**To see it**, run the program on a small input and on one ten times as large, and compare the peak memory:
`/usr/bin/time -l ./program` on macOS, `/usr/bin/time -v ./program` on Linux. It stays the same when the loop is flat.
