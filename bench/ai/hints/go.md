# Go 1.27 reference for small programs

Built with `go build main.go`: one file, `package main`, only the standard library, no modules to download.
Unused imports and unused local variables are compile errors. Integer overflow wraps; index out of range panics.

## A program

```go
package main

import (
	"bufio"
	"fmt"
	"io"
	"os"
	"strings"
)

func main() {
	args := os.Args[1:]                 // without the program name
	data, _ := io.ReadAll(os.Stdin)     // all of standard input, []byte
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()                   // without it nothing buffered is written
	for _, line := range strings.Split(string(data), "\n") {
		line = strings.TrimRight(line, "\r")
		if strings.TrimSpace(line) == "" {
			continue
		}
		fmt.Fprintln(out, strings.ToUpper(line), len(args))
	}
}
```

- Line by line: `sc := bufio.NewScanner(os.Stdin)`, `for sc.Scan() { line := sc.Text() }`. Lines longer than
  64 KB stop the scanner: `sc.Buffer(make([]byte, 1024*1024), 1<<30)` first.
- Words: `sc.Split(bufio.ScanWords)`.
- `os.Exit(1)` ends at once and skips deferred calls: flush first.
- Errors to stderr: `fmt.Fprintln(os.Stderr, "bad")`.
- `fmt.Println` of many lines is slow without a `bufio.Writer`.

## Numbers

| Type | Notes |
|---|---|
| `int` | 64 bits on this machine; `int64`, `int32`, `uint64`, `uint8` (= `byte`), `rune` (= `int32`) |
| `float64` | `int(x)` rounds towards zero |

| Call | Result |
|---|---|
| `strconv.Atoi("42")` | `(42, nil)`; `" 42"` fails, `"+42"` is accepted |
| `strconv.ParseInt(s, 10, 64)` | `(int64, error)`; base 0 reads `0x` prefixes |
| `strconv.ParseFloat(s, 64)` | |
| `strconv.Itoa(n)`, `strconv.FormatInt(n, 2)` | number to text |
| `a / b`, `a % b` | integer division rounds towards zero; `%` has the sign of the left side; `/ 0` panics |
| `math.MaxInt64`, `math.MinInt64`, `math.Inf(1)` | limits |
| `math.Sqrt`, `math.Floor`, `math.Round`, `math.Abs`, `math.Pow`, `math.Max` | float64 only; Round rounds halves away from zero |
| `min(a, b, c)`, `max(a, b)` | built-ins for any ordered type (Go 1.21+) |
| `fmt.Sprintf("%.2f", x)`, `"%05d"`, `"%-8s"`, `"%8s"`, `"%x"`, `"%q"`, `"%v"` | formatting |
| `math/big`: `new(big.Int).Mul(a, b)` | numbers of any size |

There is no `abs` for ints: write `if x < 0 { x = -x }`. Mixed types need conversions: `int64(n) * m`.
Untyped constants are exact: `const big = 1 << 62`.

## Strings

`string` is immutable bytes, normally UTF-8. `len(s)` counts bytes; `s[i]` is a `byte`; `s[a:b]` slices bytes.
`for i, r := range s` gives byte positions and runes (decoded characters).

| Call | Result |
|---|---|
| `strings.Fields(s)` | split on runs of whitespace, no empty parts |
| `strings.FieldsFunc(s, func(r rune) bool { ... })` | split where the function is true |
| `strings.Split(s, ",")` | `Split("", ",")` is `[""]` |
| `strings.SplitN(s, "=", 2)`, `strings.Cut(s, ":")` | Cut gives `(before, after, found)` |
| `strings.Join(parts, ",")` | `[]string` only |
| `strings.TrimSpace`, `Trim(s, " \t")`, `TrimLeft`, `TrimRight`, `TrimPrefix`, `TrimSuffix` | |
| `strings.ToLower`, `ToUpper`, `Title` is deprecated | |
| `strings.HasPrefix`, `HasSuffix`, `Contains`, `ContainsRune`, `ContainsAny` | |
| `strings.Index`, `LastIndex`, `IndexByte`, `IndexRune` | -1 if absent |
| `strings.Replace(s, a, b, -1)`, `ReplaceAll(s, a, b)`, `Count`, `Repeat(s, n)` | |
| `strings.EqualFold(a, b)` | case-insensitive comparison |
| `unicode.IsLetter(r)`, `IsDigit`, `IsSpace`, `IsUpper`, `ToLower(r)` | runes, also non-ASCII |
| `strings.Builder`: `var b strings.Builder; b.WriteString("x"); b.WriteByte('y'); b.String()` | building |
| `fmt.Sprint(x)`, `fmt.Sprintf("%d-%s", n, s)` | to text |
| `[]byte(s)`, `string(bs)`, `string(rune(65))` | conversions; `string(65)` is a vet error |
| `regexp.MustCompile(`[a-z]+`).FindAllString(s, -1)` | regular expressions (RE2) |

Comparing strings with `<` compares bytes.

## Slices and maps

| Expression | Meaning |
|---|---|
| `var xs []int`, `xs := []int{1, 2}`, `make([]int, n)`, `make([]int, 0, n)` | nil slice works with append and len |
| `xs = append(xs, x)`, `append(xs, ys...)` | always assign the result |
| `len(xs)`, `cap(xs)`, `xs[len(xs)-1]`, `xs[:len(xs)-1]` | last item, pop |
| `xs[a:b]` | shares memory with xs: `append` to it may overwrite xs; copy with `slices.Clone(xs)` |
| `copy(dst, src)` | copies min(len) items |
| `m := map[string]int{}`, `make(map[string]int)` | a nil map panics on write |
| `m[k]++`, `v, ok := m[k]`, `delete(m, k)`, `len(m)` | missing keys read as the zero value |
| `for k, v := range m` | random order: sort the keys before printing |
| `map[string][]string` | `m[k] = append(m[k], v)` |
| `struct{}` | `map[string]struct{}` as a set; `m[k] = struct{}{}` |
| grid | `g := make([][]byte, h); for i := range g { g[i] = make([]byte, w) }` |

Package `slices` (Go 1.21+): `slices.Sort(xs)`, `slices.SortFunc(xs, func(a, b T) int {...})`,
`slices.SortStableFunc`, `slices.Contains`, `slices.Index`, `slices.Reverse`, `slices.Max`, `slices.Min`,
`slices.BinarySearch`, `slices.Equal`, `slices.Insert(xs, i, v)`, `slices.Delete(xs, i, j)`.
Package `maps`: `maps.Keys(m)` returns an iterator: `slices.Sorted(maps.Keys(m))` gives sorted keys.

## Sorting

```go
sort.Slice(es, func(i, j int) bool {
	if es[i].n != es[j].n {
		return es[i].n > es[j].n // count descending
	}
	return es[i].word < es[j].word // then word ascending
})
slices.SortFunc(es, func(a, b entry) int {
	if c := cmp.Compare(b.n, a.n); c != 0 {
		return c
	}
	return strings.Compare(a.word, b.word)
})
```

- `sort.Slice` is not stable; `sort.SliceStable` is. `sort.Strings(xs)`, `sort.Ints(xs)`.
- `cmp.Compare(a, b)` returns -1, 0, 1; `cmp.Or(c1, c2)` gives the first non-zero.
- `container/heap` needs a type with Len, Less, Swap, Push, Pop; for small inputs a sorted slice is simpler.

## Structs, methods, errors

```go
type point struct {
	x, y float64
}

type polygon struct {
	name   string
	points []point
}

func newPolygon(name string) *polygon { return &polygon{name: name} }

func (p *polygon) add(x, y float64) { p.points = append(p.points, point{x, y}) }

func (p *polygon) area() (float64, error) {
	if len(p.points) < 3 {
		return 0, fmt.Errorf("polygon %s has %d points", p.name, len(p.points))
	}
	s := 0.0
	for i, a := range p.points {
		b := p.points[(i+1)%len(p.points)]
		s += a.x*b.y - b.x*a.y
	}
	return math.Abs(s) / 2, nil
}
```

- Methods with a pointer receiver `(p *polygon)` can change the value.
- Values in a map are not addressable: `m[k].field = 1` does not compile; store pointers or reassign the struct.
- `range` over a slice of structs copies each item: change `xs[i].field`, not the loop variable.
- Errors are values: `if err != nil { return err }`; `errors.Is`, `fmt.Errorf("...: %w", err)`.
- `panic` and `recover` exist but are not for normal errors.
- Interfaces: `type shape interface { area() float64 }`; any type with the methods satisfies it.
- `switch x { case 1, 2: ...; default: ... }`: no fallthrough unless written; `switch { case a < b: }`.
- Type switch: `switch v := x.(type) { case int: ... }`.
- Generics: `func maxOf[T cmp.Ordered](xs []T) T`.
- Closures: `f := func(x int) int { return x * k }`; recursive closures need `var f func(int) int` first.

## Mistakes that cost time

- `declared and not used` and `imported and not used` are errors: remove them or use `_`.
- `strings.Split(s, " ")` keeps empty parts between double spaces; `strings.Fields` does not.
- Text from stdin often ends with `"\n"`: `strings.Split` then gives a last empty string.
- Windows line ends: trim `"\r"`.
- `for i, x := range xs` gives copies; `for i := range n` counts 0 to n-1 (Go 1.22+).
- Each loop iteration has its own loop variable (Go 1.22+), so closures capture the right one.
- Map iteration order is random on purpose.
- Integer division of negatives rounds towards zero: `-7 / 2` is `-3`.
- `int32` overflows at about 2.1 billion: use `int` (64 bits).
- `fmt.Printf("%.2f", 2.675)` prints `2.67` (binary floats).
- `defer` runs at function end, not block end.
- Byte vs rune: `s[i]` is a byte; `'a'` is a rune constant that converts to byte when compared with one.
- Strings are immutable: build with `strings.Builder` or `[]byte`.

## Standard library often used here

| Package | For |
|---|---|
| `bufio`, `io`, `os` | input and output, arguments, exit |
| `fmt` | printing and formatting |
| `strconv` | numbers to text and back |
| `strings`, `unicode`, `bytes` | text |
| `sort`, `slices`, `maps`, `cmp` | sorting and searching |
| `container/heap`, `container/list` | heaps, linked lists |
| `math`, `math/big` | math, big numbers |
| `regexp` | regular expressions |
| `errors` | errors |
| `time` | `time.Date(y, time.Month(m), d, 0, 0, 0, 0, time.UTC)`, `t.Sub(u).Hours()` |
| `encoding/csv` | `csv.NewReader(strings.NewReader(s)).ReadAll()` handles quotes; set `FieldsPerRecord = -1` for ragged rows |
| `encoding/json` | `json.Unmarshal`, `json.Marshal` |
| `unicode/utf8` | `utf8.RuneCountInString(s)` |

## Output

- `fmt.Println(a, b)` puts spaces between operands always; `fmt.Print(a, b)` only between non-strings.
- `fmt.Fprintf(out, "%d %s\n", n, s)`; `%v` for any value; `%t` for bool (`true`/`false`).
- Slices print with brackets: `[1 2 3]`; join them yourself for task output.
- `fmt.Println(1e16)` prints `1e+16`; `strconv.FormatFloat(x, 'f', -1, 64)` prints without exponent.
- Remember `defer out.Flush()` right after creating the writer.

## More about the language

- `:=` declares and assigns in a function; `var x int` declares with the zero value; `=` assigns.
- Zero values: 0, `""`, `false`, `nil` for slices, maps, pointers, interfaces, functions.
- `if v, ok := m[k]; ok { }`: a statement before the condition.
- `for cond { }` is a while loop; `for { }` loops forever; `break`, `continue`, labels for outer loops.
- Multiple results: `func divmod(a, b int) (int, int) { return a / b, a % b }`.
- Constants: `const ( a = iota; b; c )` for enumerations.
- Arrays `[4]int` have a fixed size and are copied; slices `[]int` share.
- Struct literals: `p := point{x: 1, y: 2}`; `&point{}` gives a pointer; fields are accessed the same way through pointers.
- Exported names start with a capital letter; in one file of package main it does not matter.
- `goto` exists; do not use it.
- Character literals: `'a'` is a rune; `byte('a')`; `s[i] - '0'` gives the digit value as a byte.

## Checks before answering

- Does it compile: every import used, every variable used, every result of a multi-value call taken,
  the types of both sides of every operator the same?
- Is the bufio.Writer flushed on every way out of main, also before `os.Exit`?
- Do the examples come out exactly, including spaces, blank lines and the final line break?
- What happens with empty input, one item, and the largest input the task allows?
- Are map keys sorted before printing? Are ties sorted as the task says?

## Compiler messages and what they mean

| Message | Fix |
|---|---|
| `declared and not used: x` | use x or delete it; `_ = x` while drafting |
| `"strings" imported and not used` | delete the import |
| `cannot use x (variable of type int) as int64 value in argument` | convert: `int64(x)` |
| `invalid operation: a + b (mismatched types int and int64)` | convert one side |
| `assignment mismatch: 1 variable but strconv.Atoi returns 2 values` | `n, err := strconv.Atoi(s)` or `n, _ :=` |
| `missing return` | every path of a function with results must return |
| `undefined: x` | a typo, a missing import, or a name declared in another scope |
| `x.f undefined (type T has no field or method f)` | check the name; methods on pointer receivers need an addressable value |
| `cannot assign to struct field m[k].f in map` | store pointers in the map or copy, change, store back |
| `non-boolean condition in if statement` | Go has no truthiness: `if n != 0` |
| `invalid argument: index 5 out of bounds` | constant index past a constant-length array |
| `first argument to append must be a slice` | append to a slice, not an array or map |
| `cannot use nil as string value` | strings are never nil: use `""` |
| `x declared and not used` inside `if v, ok := ...` | use v or write `_, ok :=` |
| `panic: runtime error: index out of range [3] with length 3` | at run time: check lengths first |
| `panic: assignment to entry in nil map` | `make` the map first |
| `fatal error: all goroutines are asleep - deadlock!` | a channel nobody reads or writes |

## Generics and interfaces in short

```go
func keysSorted[K cmp.Ordered, V any](m map[K]V) []K {
	ks := make([]K, 0, len(m))
	for k := range m {
		ks = append(ks, k)
	}
	slices.Sort(ks)
	return ks
}

type stack[T any] struct{ items []T }

func (s *stack[T]) push(x T) { s.items = append(s.items, x) }

func (s *stack[T]) pop() (T, bool) {
	var zero T
	if len(s.items) == 0 {
		return zero, false
	}
	x := s.items[len(s.items)-1]
	s.items = s.items[:len(s.items)-1]
	return x, true
}
```

- `any` is `interface{}`; `comparable` allows `==`; `cmp.Ordered` allows `<`.
- `fmt.Stringer` (`String() string`) changes how `%v` and `Println` print a type.
- `error` is an interface with `Error() string`.

## Memory and copying

- Slices, maps, channels and pointers are references; arrays and structs are copied on assignment.
- A function that appends to a slice parameter must return it: the caller's slice header does not change.
- `s2 := s[:]` shares; `s2 := append([]int(nil), s...)` copies.
- Strings convert to `[]byte` with a copy each time: convert once outside loops.
- The garbage collector frees everything; there is no need to free memory.

## Bit operations and integers

- `&`, `|`, `^` (xor, and unary not), `&^` (and not), `<<`, `>>`; shifts by a negative amount panic.
- `math/bits`: `bits.OnesCount64`, `bits.Len64`, `bits.TrailingZeros64`.
- Overflow wraps silently for all integer types: check by hand when the task says a value may be too large,
  for example `if a > math.MaxInt64 - b`.
- Constants overflow at compile time: `const x int32 = 1 << 31` is an error.

## Recursion

- Goroutine stacks grow as needed (up to 1 GB), so deep recursion works, but it is slower than a loop.
- Mutual recursion needs no forward declarations: functions can be declared in any order.
