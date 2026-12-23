# Zig 0.17.1 reference for small programs

Built with `zig build-exe -O ReleaseSafe main.zig`. One file, only the standard library. ReleaseSafe keeps safety
checks: integer overflow, an index out of range, `unreachable` and `.?` on null stop the program with a panic.
Zig changes between versions; this is the API of 0.17. Since 0.15 input and output go through `std.Io`, and
`std.ArrayList` has no allocator inside (it is passed to every call that may allocate).

## A program

```zig
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = init.arena.allocator();               // freed when the program ends: no need to free
    const args = try init.minimal.args.toSlice(gpa);  // args[0] is the program, args[1] the first argument
    var in_buf: [4096]u8 = undefined;
    var reader: std.Io.File.Reader = .init(.stdin(), init.io, &in_buf);
    const text = try reader.interface.allocRemaining(gpa, .unlimited); // all of standard input, []u8
    var out_buf: [4096]u8 = undefined;
    var writer: std.Io.File.Writer = .init(.stdout(), init.io, &out_buf);
    const out = &writer.interface;                    // *std.Io.Writer
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |raw| {
        const line = std.mem.trimEnd(u8, raw, "\r");
        if (std.mem.trim(u8, line, " \t").len == 0) continue;
        try out.print("{s} ({d} args)\n", .{ line, args.len - 1 });
    }
    try out.flush();                                  // without it buffered output is lost
}
```

- `main` may take `std.process.Init` (allocators, `io`, arguments, environment) or nothing.
- `init.gpa` is a general allocator (leak-checked in debug builds); `init.arena` frees everything at exit.
- `std.debug.print("{d}\n", .{x})` writes to stderr, unbuffered: for debugging only.
- Exit code: `std.process.exit(1)` (flush first); returning an error from `main` prints it and exits with 1.
- Line by line without reading all: `while (try reader.interface.takeDelimiter('\n')) |line| { ... }`.

## Formatting

`out.print(fmt, .{args})`: `{d}` integers and floats, `{s}` strings (`[]const u8`), `{c}` a byte as character,
`{any}` anything (debug form), `{x}` hex, `{d:.2}` 2 decimals, `{d:5}` width 5 right-aligned, `{s:<8}` left-aligned,
`{d:0>5}` zero-padded (a signed integer with a width also prints its sign, `+7`: cast it to an unsigned type first), `{}` only for types with a `format` method, bool with `{}`, optionals with `{?d}`.
Braces are escaped as `{{` `}}`. The args are always an anonymous struct: `.{x}`, `.{ a, b }`, `.{}`.
`std.fmt.allocPrint(gpa, "{d}-{s}", .{ n, s })` returns a new `[]u8`; `std.fmt.bufPrint(&buf, ...)` into a buffer.

## Numbers

| Type | Notes |
|---|---|
| `i32`, `i64`, `i128`, `u8`, `u32`, `u64`, `usize` | `usize` for lengths and indices |
| `f64` | |
| `comptime_int` | integer literals; they become a type where used |

| Expression | Meaning |
|---|---|
| `try std.fmt.parseInt(i64, s, 10)` | error on any junk: spaces, empty string; `+` and `-` are accepted; base 0 reads `0x` prefixes |
| `try std.fmt.parseFloat(f64, s)` | |
| `@divTrunc(a, b)`, `@rem(a, b)` | towards zero, the sign of the left side; `/` and `%` on signed integers are compile errors unless both are known positive |
| `@divFloor(a, b)`, `@mod(a, b)` | rounding down, non-negative remainder for positive b |
| `a +% b`, `a -% b`, `a *% b` | wrapping; `+|` saturating; plain `+` panics on overflow in ReleaseSafe |
| `std.math.add(i64, a, b)`, `std.math.mul(i64, a, b)` | `error.Overflow` instead of a panic |
| `@abs(x)` | absolute value; of a signed int it returns the unsigned type |
| `@min(a, b)`, `@max(a, b)` | |
| `@intCast(x)` | to the type that the result location needs: `const i: usize = @intCast(n);` (panics if it does not fit) |
| `@as(i64, x)` | widening without loss |
| `@floatFromInt(n)`, `@intFromFloat(x)`, `@intFromBool(b)` | conversions; the result type comes from the context |
| `@sqrt(x)`, `@floor(x)`, `@round(x)` | floats; `@round` rounds halves away from zero |
| `std.math.maxInt(i64)`, `std.math.minInt(i64)`, `std.math.inf(f64)` | limits |

Mixed types do not add: `a + @as(i64, b)`. Comparisons between signed and unsigned work.

## Strings

A string is `[]const u8` (bytes); literals are `*const [N:0]u8` and convert to it. There is no string type,
no `+` for joining and no garbage collector: new strings need an allocator.

| Call | Result |
|---|---|
| `std.mem.eql(u8, a, b)` | equality; `==` does not compare slices |
| `std.mem.order(u8, a, b)`, `std.mem.lessThan(u8, a, b)` | byte order |
| `std.mem.splitScalar(u8, s, ',')`, `splitSequence(u8, s, ", ")`, `splitAny(u8, s, " \t")` | iterator; keeps empty parts |
| `std.mem.tokenizeScalar(u8, s, ' ')`, `tokenizeAny(u8, s, " \t\r\n")` | iterator; skips empty parts |
| `it.next()` | `?[]const u8`; `it.rest()` is what is left |
| `std.mem.trim(u8, s, " \t")`, `trimStart`, `trimEnd` | return slices of s |
| `std.mem.startsWith(u8, s, p)`, `endsWith` | |
| `std.mem.indexOf(u8, s, p)`, `indexOfScalar(u8, s, c)`, `lastIndexOf`, `indexOfAny` | `?usize`; also named `find`, `findScalar` |
| `std.mem.count(u8, s, p)` | |
| `try std.mem.join(gpa, ", ", parts)`, `try std.mem.concat(gpa, u8, &.{ a, b })` | new strings |
| `try std.mem.replaceOwned(u8, gpa, s, "a", "b")` | new string |
| `try std.ascii.allocLowerString(gpa, s)`, `std.ascii.lowerString(buf, s)` | |
| `std.ascii.isDigit(c)`, `isAlphabetic`, `isAlphanumeric`, `isWhitespace`, `isUpper`, `toLower(c)` | bytes |
| `std.ascii.eqlIgnoreCase(a, b)` | |
| `std.mem.reverse(u8, buf)` | in place, on `[]u8` |
| `s[a..b]`, `s[a..]`, `s.len`, `s[i]` | slices share the bytes |
| `try gpa.dupe(u8, s)` | a copy that outlives the buffer s points into |

Build strings with `var b: std.ArrayList(u8) = .empty;` then `try b.appendSlice(gpa, "ab")`,
`try b.append(gpa, 'c')`, `try b.print(gpa, "{d}", .{n})`; the result is `b.items`.

## Collections

```zig
var list: std.ArrayList(i64) = .empty;          // no allocator inside: pass it to every call that may grow
try list.append(gpa, 5);
try list.appendSlice(gpa, &.{ 1, 2 });
try list.insert(gpa, 0, 9);
const last = list.pop();                        // ?i64
_ = list.orderedRemove(0);                      // keeps the order; swapRemove does not
for (list.items, 0..) |x, i| { _ = x; _ = i; }  // items is the slice []i64

var counts: std.StringHashMap(u32) = .init(gpa); // managed: holds the allocator
const e = try counts.getOrPut("word");
if (!e.found_existing) e.value_ptr.* = 0;
e.value_ptr.* += 1;
if (counts.get("word")) |n| { _ = n; }          // get gives ?V; getPtr gives ?*V; contains, remove, count()
var it = counts.iterator();
while (it.next()) |kv| { _ = kv.key_ptr.*; _ = kv.value_ptr.*; }

var ids: std.AutoHashMap(u64, usize) = .init(gpa); // integer or struct keys
try ids.put(7, 1);

var q: std.Deque(usize) = .empty;               // queue: pushBack(gpa, x), popFront() gives ?T
try q.pushBack(gpa, 1);
```

- Hash map iteration order is unspecified: copy into an ArrayList and sort before printing.
- The map does not copy keys: a key that points into a buffer you reuse must be `gpa.dupe`d first.
- `std.StringArrayHashMapUnmanaged(V)` keeps insertion order (`.empty`, `put(gpa, k, v)`); `std.AutoArrayHashMapUnmanaged` too.
- A 2-D grid: `const g = try gpa.alloc([]u8, h); for (g) |*row| row.* = try gpa.alloc(u8, w);`, or one slice of `w * h`.
- `try gpa.alloc(T, n)` gives undefined contents: `@memset(slice, 0)` to clear.
- `std.PriorityQueue(T, void, cmp)` with `.empty`, `push(gpa, x)`, `pop()` (`?T`), `cmp(ctx, a, b) std.math.Order`.

## Sorting

```zig
const Entry = struct { name: []const u8, n: usize };

fn before(_: void, a: Entry, b: Entry) bool {
    if (a.n != b.n) return a.n > b.n;                 // count descending
    return std.mem.lessThan(u8, a.name, b.name);      // then name ascending
}

std.mem.sort(Entry, entries.items, {}, before);       // stable (block sort)
std.mem.sort(i64, nums, {}, std.sort.asc(i64));       // numbers ascending; std.sort.desc for descending
```

`std.sort.pdq` is not stable. The context argument (`{}` here) is passed to the function first.

## Errors and optionals

- `!T` is an error union: `fn parse(s: []const u8) !i64`. `try f()` returns the error to the caller;
  `f() catch |err| { ... }`, `f() catch 0` gives a default; `if (f()) |v| { } else |err| { }`.
- Error sets: `const ParseError = error{ Empty, BadDigit };` then `return error.Empty;`.
- `?T` is optional: `if (opt) |v| { }`, `opt orelse default`, `opt.?` (panics on null), `while (it.next()) |x|`.
- Every error must be handled or returned; `main` can return `!void`.
- Unused local constants and unused function parameters are compile errors: `_ = x;` or name them `_`.
- `var` that is never changed is a compile error ("local variable is never mutated"): use `const`.

## Structs, enums, unions

```zig
const Point = struct {
    x: f64 = 0,
    y: f64 = 0,

    fn dist(p: Point, q: Point) f64 {
        return @sqrt((p.x - q.x) * (p.x - q.x) + (p.y - q.y) * (p.y - q.y));
    }
};

const Shape = union(enum) {
    circle: struct { c: Point, r: f64 },
    rect: struct { a: Point, b: Point },

    fn area(s: Shape) f64 {
        return switch (s) {
            .circle => |c| std.math.pi * c.r * c.r,
            .rect => |r| @abs((r.b.x - r.a.x) * (r.b.y - r.a.y)),
        };
    }
};

const p: Point = .{ .x = 1, .y = 2 };
const d = p.dist(.{});                              // method call syntax for functions in the struct
```

- `switch` must be exhaustive; `else =>` for the rest; ranges `'0'...'9' =>`; several values `1, 2 =>`.
- Recursive data needs pointers: `left: ?*Node`; create with `const n = try gpa.create(Node); n.* = .{...};`.
- Methods that change the struct take `self: *Self` (pointer).
- `enum { add, remove }` with `@tagName(e)` for its name; `std.meta.stringToEnum(Cmd, s)` gives `?Cmd`.

## Control flow

- `for (items) |x| {}`, `for (items, 0..) |x, i| {}`, `for (0..n) |i| {}` (`i` is usize), `for (a, b) |x, y|` (same lengths).
- `while (i < n) : (i += 1) {}`; `while (cond) {} else {}`; labelled `outer: while ... { break :outer; }`.
- Blocks give values with labels: `const v = blk: { if (c) break :blk 1; break :blk 2; };`
- `if` is an expression: `const m = if (a > b) a else b;`
- `defer` and `errdefer` run at the end of the block.
- No operator overloading, no hidden allocation, no exceptions, no closures (pass a context struct instead).
- Nested functions are not allowed; a struct with a function inside works as a namespace: `const H = struct { fn f() void {} };`.

## Mistakes that cost time

- Old APIs no longer exist: `std.io.getStdIn()`, `std.io.getStdOut().writer()`, `std.process.argsAlloc`,
  `std.ArrayList(T).init(gpa)`, `list.append(x)` without the allocator, `std.os.argv` iteration, `std.fs.File.stdin()`.
  Use the forms above.
- Forgetting `try out.flush()` at the end loses all output.
- `/` on signed integers that may be negative does not compile: use `@divTrunc` or `@divFloor`.
- `@intCast` needs a known result type: `const n: usize = @intCast(x);`, not `@intCast(x)` alone in an expression.
- Comparing strings with `==` compares pointers and is a compile error for slices: use `std.mem.eql`.
- `splitScalar` keeps empty parts: a trailing `"\n"` gives a last empty line.
- Integer overflow panics: use `i64` for sums, and `std.math.add` when overflow must be detected.
- Slices into a buffer that is later overwritten or freed: `dupe` them.
- `for (0..n)` needs `n` to be `usize`: `@intCast` it from a signed type.
- `const` pointer errors: to change items of a slice you iterate, use `for (list.items) |*x| x.* += 1;`.
- Shadowing an outer name is a compile error.
- Printing a `[]const u8` with `{}` is a compile error: use `{s}`.

## Standard library often used here

| Name | For |
|---|---|
| `std.Io.File.Reader`, `std.Io.File.Writer`, `std.Io.Writer` | input and output |
| `std.process.Init`, `std.process.exit` | arguments, allocators, exit |
| `std.mem` | slices: split, tokenize, trim, eql, indexOf, sort, join |
| `std.ascii` | bytes: classes and case |
| `std.fmt` | parseInt, parseFloat, allocPrint, bufPrint |
| `std.ArrayList`, `std.StringHashMap`, `std.AutoHashMap`, `std.StringArrayHashMapUnmanaged`, `std.Deque`, `std.PriorityQueue` | collections |
| `std.math` | maxInt, minInt, add, mul, Order, pi, sqrt |
| `std.sort` | asc, desc, pdq |
| `std.unicode` | utf8 decoding |
| `std.json` | `std.json.parseFromSlice(T, gpa, s, .{})` |

## Checks before answering

- Does it compile: every `try` on calls that can fail, every local used, `const` where nothing changes,
  result types known for `@intCast` and `@floatFromInt`, `{s}` for strings?
- Is the output flushed?
- Do the examples come out exactly, including spaces, blank lines and the final line break?
- What happens with empty input, one item, and the largest input the task allows?
- Can any integer overflow for the allowed input? Is every index inside the slice?
- Are hash map contents sorted before printing? Are ties sorted as the task says?

## Compiler messages and what they mean

| Message | Fix |
|---|---|
| `unused local constant` / `unused function parameter` | use it, or `_ = x;` |
| `local variable is never mutated` | `const` instead of `var` |
| `expected type 'usize', found 'i64'` | `@intCast(x)` with a known result type |
| `@intCast must have a known result type` | assign to a typed const first or wrap: `@as(usize, @intCast(x))` |
| `division with 'i64' and 'i64': signed integers must use @divTrunc, @divFloor, @divCeil, or @divExact` | as it says |
| `error is ignored` / `error union is discarded` | `try`, `catch`, or `_ = f() catch {};` |
| `expected type '[]const u8', found '*const [3:0]u8'` | usually fine; in generic code write `@as([]const u8, "abc")` |
| `root source file struct 'std' has no member named 'io'` / `struct 'Io' has no member named ...` | an old or misspelled API: see the program at the top |
| `no field or member function named 'append' in 'array_list.Aligned(...)'` with the wrong arguments | `append(gpa, x)`: the allocator comes first |
| `cannot assign to constant` | the variable, the parameter, or the loop capture is const: copy it into a `var`, or capture `|*x|` |
| `operator == not allowed for type '[]const u8'` | `std.mem.eql(u8, a, b)` |
| `type 'comptime_int' cannot be ... runtime` / `value with comptime-only type depends on runtime control flow` | give the variable a type: `var n: i64 = 0;` |
| `local constant shadows declaration` | rename the inner name |
| `expected error union type, found ...` | `try` on a function that cannot fail: remove `try` |
| `panic: integer overflow`, `panic: index out of bounds`, `attempt to use null value` | at run time: the safety checks of ReleaseSafe |

## Allocation in short

- Every function that allocates takes an `std.mem.Allocator` (or the collection keeps one, as `StringHashMap`).
- With an arena (`init.arena.allocator()`) nothing needs to be freed; with `init.gpa` call `defer list.deinit(gpa);`
  and `defer gpa.free(slice);`.
- `try gpa.alloc(T, n)`, `gpa.free(s)`, `try gpa.create(T)`, `gpa.destroy(p)`, `try gpa.dupe(u8, s)`, `try gpa.realloc(s, n)`.
- Strings in a map that come from a buffer: `try map.put(try gpa.dupe(u8, key), value)`.
- Fixed buffers for small temporary text: `var buf: [64]u8 = undefined; const s = try std.fmt.bufPrint(&buf, "{d}", .{n});`.

## Bit operations and integers

- `&`, `|`, `^`, `~`, `<<`, `>>`; the right side of a shift must fit in `std.math.Log2Int(T)` (for `u64`, a `u6`):
  `x << @intCast(n)`.
- `@popCount(x)`, `@clz(x)`, `@ctz(x)`, `@byteSwap(x)`, `@bitReverse(x)`.
- `std.math.order(a, b)` gives `.lt`, `.eq`, `.gt`.
- Arbitrary widths exist: `u3`, `i7`, `u128`.

## Recursion

- Recursion works; the main thread's stack is 8 MB on macOS (the binary may set more). Deep searches are
  safer with an `ArrayList` as an explicit stack.
- Recursive functions with inferred error sets (`!T`) need an explicit error set or `anyerror!T`.
