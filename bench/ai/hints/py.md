# Python 3.12 reference for small programs

Run as `python3 main.py ARGS < input`. Only the standard library is installed. One file, no packages.

## A program

```python
import sys


def main() -> None:
    args = sys.argv[1:]                 # arguments without the program name, as str
    text = sys.stdin.read()             # all of standard input
    out = []
    for line in text.splitlines():      # also drops "\r" of "\r\n"
        if not line.strip():
            continue
        out.append(line.upper())
    sys.stdout.write("\n".join(out) + ("\n" if out else ""))


if __name__ == "__main__":
    main()
```

- `print(*values, sep=" ", end="\n")`; many small prints are slow: collect lines and write once.
- `input()` reads one line without its line break and raises `EOFError` at the end of input.
- `for line in sys.stdin:` gives lines with their `"\n"`; strip it with `line.rstrip("\n")`.
- Exit codes: `sys.exit(0)`; `sys.exit("message")` prints the message to stderr and exits with 1.
- Errors go to stderr: `print("bad", file=sys.stderr)`.

## Numbers

| Expression | Meaning |
|---|---|
| `int("42")`, `int(" 42\n")` | 42; outer whitespace is allowed; `int("4.2")` raises ValueError |
| `int("ff", 16)`, `int("0b101", 0)` | other bases; base 0 reads the prefix |
| `float("2.5")` | 2.5; also `"inf"`, `"nan"` |
| `7 // 2`, `-7 // 2` | 3, -4: floor division, rounds down |
| `7 % 3`, `-7 % 3` | 1, 2: the sign of the right side |
| `int(-7 / 2)` | -3: rounds towards zero, but through a float, so wrong past 2**53 |
| `divmod(a, b)` | `(a // b, a % b)` |
| `abs(x)`, `min(a, b)`, `max(xs)`, `sum(xs)` | as named; `min`/`max` of an empty list raise ValueError, `max(xs, default=0)` does not |
| `pow(a, b, m)` | modular power |
| `round(2.5)`, `round(3.5)` | 2, 4: halves go to the even neighbour |
| `f"{x:.2f}"`, `f"{n:05d}"`, `f"{s:<10}"`, `f"{s:>10}"`, `f"{n:,}"` | formatting |
| `math.isqrt(n)`, `math.gcd(a, b)`, `math.inf` | `import math` |

Integers have no size limit and never overflow. To act as a 64-bit machine integer, wrap by hand:
`((x + 2**63) % 2**64) - 2**63`. True division `/` always gives a float.
`decimal.Decimal("0.1")` and `fractions.Fraction(1, 3)` are exact.

## Strings

Strings are immutable sequences of Unicode code points; `len(s)` counts code points, not bytes.
`sys.stdin.read()` decodes UTF-8. For bytes use `sys.stdin.buffer.read()`, a `bytes`; `b[i]` is an int.

| Call | Result |
|---|---|
| `s.split()` | split on runs of whitespace, no empty items |
| `s.split(",")` | split on each comma; `"".split(",")` is `[""]` |
| `s.split(",", 1)`, `s.rsplit(",", 1)`, `s.partition("=")` | at most one split; partition gives `(before, sep, after)` |
| `",".join(parts)` | parts must be str: `",".join(map(str, nums))` |
| `s.strip()`, `s.lstrip()`, `s.rstrip("\n")` | without outer whitespace or the given characters |
| `s.lower()`, `s.upper()`, `s.title()` | case |
| `s.startswith(p)`, `s.endswith(p)`, `p in s` | bool |
| `s.find(p)`, `s.index(p)` | position or -1; index raises ValueError |
| `s.replace(a, b)`, `s.count(p)` | every occurrence |
| `s[i]`, `s[-1]`, `s[a:b]`, `s[::-1]` | a one-character str, slices, reversed |
| `s.isdigit()`, `s.isalpha()`, `s.isspace()`, `s.isascii()` | `"²".isdigit()` is True: check `c in "0123456789"` for ASCII digits |
| `ord("a")`, `chr(97)` | 97, `"a"` |
| `s.ljust(n)`, `s.rjust(n, "0")`, `s.center(n)`, `s.zfill(n)` | padding |
| `"%d items" % n` | old formatting |
| `str(x)`, `repr(x)` | text forms |

Build long strings with a list and `"".join(parts)`; `s += t` in a loop can be slow.
`re`: `re.findall(r"[A-Za-z]+", s)`, `re.fullmatch(r"\d+", s)`, `re.split(r"\s+", s)`, `re.sub(r"a+", "b", s)`;
`m = re.match(r"(\w+)=(\d+)", s)`, then `m.group(1)`; `None` when nothing matches.

## Lists, tuples, sets, dicts

| Expression | Meaning |
|---|---|
| `xs = []`, `xs.append(x)`, `xs.extend(ys)`, `xs.pop()`, `xs.pop(0)` | pop(0) is O(n): use `collections.deque` |
| `xs.insert(i, x)`, `del xs[i]`, `xs.remove(x)` | remove deletes the first equal item, ValueError if none |
| `len(xs)`, `xs[-1]`, `xs[a:b]`, `xs[::-1]` | |
| `x in xs` | linear search; use a set for many lookups |
| `xs.sort()`, `sorted(xs)` | stable, ascending; `reverse=True` |
| `sorted(xs, key=lambda p: (-p.count, p.name))` | several keys: a tuple; negate a number for descending |
| `xs.index(x)`, `xs.count(x)` | |
| `[f(x) for x in xs if c(x)]` | list comprehension |
| `list(zip(a, b))`, `enumerate(xs, 1)` | pairs, (index, item) |
| `[[0] * w for _ in range(h)]` | a grid; `[[0] * w] * h` shares one row h times |
| `t = (1, "a")`, `a, b = t` | tuples are immutable and hashable |
| `s = set()`, `s.add(x)`, `s.discard(x)`, `a | b`, `a & b`, `a - b` | sets |
| `d = {}`, `d[k] = v`, `d.get(k, 0)`, `k in d`, `del d[k]`, `d.pop(k, None)` | dicts keep the order of insertion |
| `d.items()`, `d.keys()`, `d.values()` | views; copy with `list(...)` before changing d in the loop |
| `d.setdefault(k, []).append(v)` | |
| `collections.Counter(words).most_common(n)` | ties keep the order of first appearance, not alphabetical |
| `collections.defaultdict(list)` | missing keys get `list()` |
| `collections.deque()`: `append`, `appendleft`, `popleft` | queue for BFS |
| `heapq.heappush(h, x)`, `heapq.heappop(h)` | min-heap on a list; push tuples `(priority, item)` |
| `bisect.bisect_left(xs, x)`, `bisect.insort(xs, x)` | sorted lists |
| `itertools.product`, `permutations`, `combinations`, `accumulate`, `groupby` | groupby needs sorted input |
| `functools.cmp_to_key(cmp)` | sort with a function of two items returning <0, 0, >0 |
| `functools.lru_cache(maxsize=None)` | memoize a function |

Objects are shared: `b = a` names the same list; copy with `a[:]`, `list(a)`, `dict(d)`, `copy.deepcopy(x)`.
Default arguments are created once: never `def f(xs=[])`.

## Functions, classes, errors

```python
from dataclasses import dataclass, field


@dataclass
class Polygon:
    name: str
    points: list[tuple[float, float]] = field(default_factory=list)


class TooSmall(Exception):
    pass


def area(p: Polygon) -> float:
    if len(p.points) < 3:
        raise TooSmall(p.name)
    s = 0.0
    for (x1, y1), (x2, y2) in zip(p.points, p.points[1:] + p.points[:1]):
        s += x1 * y2 - x2 * y1
    return abs(s) / 2


try:
    print(area(Polygon("p", [(0, 0), (1, 0)])))
except TooSmall as e:
    print("error:", e)
```

- `def f(a, b=1, *rest, key=None, **kw)`; `nonlocal x` to assign an outer function's variable, `global x` a module's.
- Recursion is limited to about 1000 levels: `sys.setrecursionlimit(10**6)` or use a loop with a list as stack.
- `match value:` with `case 0:`, `case "add" | "plus":`, `case [x, y]:`, `case _:` (Python 3.10 and later).
- Type hints are not checked when the program runs.
- `enum.Enum` for named constants: `class Kind(Enum): A = 1`.

## Mistakes that cost time

- `split()` and `split(" ")` differ: the second keeps empty strings between double spaces.
- The last line of input may lack `"\n"`; input may end with an empty line: skip lines with `if not line.strip()`.
- Comparing str compares code points: `"Z" < "a"`. Case-insensitive: `key=str.lower`.
- Float output: `print(0.1 + 0.2)` prints `0.30000000000000004`; format with `f"{x:.2f}"` when a fixed number of
  decimals is asked. Halves: `f"{2.675:.2f}"` is `2.67` because of binary floats; for exact rounding use integers
  or `Decimal(...).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)`.
- `int(x)` of a float rounds towards zero; `math.floor` rounds down.
- Mutating a list while looping over it skips items; loop over a copy.
- A `for` loop variable remains after the loop; a comprehension's does not.
- `is` compares identity, not value: use `==` (only `is None` is right).
- `print(*xs)` prints items separated by spaces; `print(xs)` prints the list with brackets.
- Deep recursion on input of 10^5 items fails: write it as a loop.
- `str.isnumeric()` and `str.isdigit()` accept non-ASCII digits.
- Reading with `input()` in a loop of 10^5 lines is slow: read everything with `sys.stdin.read()` once.

## Standard modules often used here

| Module | For |
|---|---|
| `sys` | argv, stdin, stdout, exit, setrecursionlimit |
| `re` | regular expressions |
| `math` | floor, ceil, sqrt, isqrt, gcd, lcm, inf, comb |
| `collections` | Counter, defaultdict, deque, OrderedDict, namedtuple |
| `heapq`, `bisect` | heaps and sorted lists |
| `itertools`, `functools` | combinatorics, reduce, cmp_to_key, lru_cache |
| `dataclasses` | small record classes |
| `datetime` | `date(2024, 2, 29)`, `date.fromisoformat("2024-02-29")`, `(b - a).days`, `toordinal()` |
| `decimal`, `fractions` | exact numbers |
| `string` | ascii_letters, digits, ascii_lowercase |
| `json` | `json.loads(s)`, `json.dumps(x, sort_keys=True)` |
| `csv` | `csv.reader(io.StringIO(text))` handles quotes, `""` and line breaks inside quotes |
| `io` | StringIO |
| `textwrap` | `textwrap.wrap(text, width)`: breaks long words unless `break_long_words=False` |
| `typing` | Optional, Iterable and others, for hints only |

## Output

- Join and write once: `sys.stdout.write("\n".join(lines) + "\n")`.
- `print()` with no arguments prints an empty line.
- `print(a, b)` puts one space between; `print(f"{a} {b}")` is the same and clearer.
- Booleans print as `True` and `False`; lower-case them if the task wants `true`.
- `print(1e16)` gives `1e+16`; integers never use exponents.
- Unicode text is written as UTF-8.

## More about the language

- Indentation is the block structure: 4 spaces; do not mix tabs.
- `if a < b < c:` chains comparisons. `x if cond else y` is the conditional expression.
- `while` and `for` have an `else:` that runs when the loop did not `break`.
- `assert cond, "message"` raises AssertionError; it is skipped with `python3 -O`.
- `lambda x: x * 2` is one expression; use `def` for more.
- Walrus: `while (line := f.readline()):`.
- Unpacking: `first, *rest = xs`; `a, b = b, a` swaps.
- `any(c.isdigit() for c in s)`, `all(...)`: stop at the first that decides.
- `range(n)`, `range(a, b)`, `range(a, b, step)`, `range(n - 1, -1, -1)` counts down.
- `try:` / `except ValueError:` / `else:` / `finally:`; `raise ValueError("bad")`.
- f-strings can hold expressions: `f"{a + b} {xs[0]!r} {d['k']}"`; in Python 3.12 they may reuse the same quote.
- Integer literals may have underscores: `1_000_000`.
- `None` is the absent value; `Optional[int]` in hints.
- Modules run top to bottom when imported; keep work in `main()`.

## Checks before answering

- Do the examples come out exactly, including spaces, blank lines and the final line break?
- What happens with empty input, one item, and the largest input the task allows?
- Are ties sorted as the task says?
- Is division rounded as the task says (`//` rounds down, not towards zero)?
- Does every path print something when the task expects a line for each input line?
- Are numbers parsed as the task defines them, not as `int()` would accept (for example signs or spaces)?

## More notes

- `int(s)` accepts `"+5"`, `" 5 "` and `"1_000"`: check the characters first when the task is strict.
- `str.split("\n")` on text that ends with `"\n"` gives a last empty item.
- A `while True:` loop with `break` is clearer than a flag in many parsers.
- Tuples compare item by item, which makes sort keys and heap items easy.
- `sorted` is stable, so sorting by the second key first and then by the first key also works.
- Integers in sets and dict keys hash quickly; tuples of them too.
- Strings are compared by code point: for ASCII this is byte order.
- `print(-0.0)` prints `-0.0`; `print(int(-0.0))` prints `0`.
- `max(xs, key=len)` gives the first longest item.
- `zip(*rows)` turns rows into columns.
- `xs[i:i + k]` past the end gives a shorter list, never an error.
- `d.items()` in a sort key: `kv[0]` is the key and `kv[1]` the value.
- Long-running loops over 10^7 items take seconds: prefer built-ins and comprehensions.

## Iterators and generators

```python
def pairs(xs):
    for i in range(len(xs) - 1):
        yield xs[i], xs[i + 1]


total = sum(b - a for a, b in pairs([1, 4, 9]))   # a generator expression: no list is built
it = iter(lines)
header = next(it)                                  # StopIteration at the end; next(it, None) gives None
for row in it:                                     # the rest
    ...
```

- `map(f, xs)`, `filter(f, xs)`, `zip(a, b)`, `reversed(xs)`, `enumerate(xs)` are lazy: wrap them in `list(...)`
  to use them twice.
- `itertools.islice(it, n)` takes n items; `itertools.chain(a, b)` joins; `itertools.count(1)` counts forever.
- `sorted` and `list` take any iterable, also a generator, a set or a dict (its keys).

## Text and bytes

| Expression | Meaning |
|---|---|
| `b = s.encode()`, `s = b.decode()` | UTF-8 both ways; `decode(errors="replace")` never fails |
| `sys.stdin.buffer.read()`, `sys.stdout.buffer.write(b)` | raw bytes |
| `bytes([65, 66])`, `bytearray(b"ab")` | bytearray can change |
| `b[i]` | an int 0 to 255; `b[i:i+1]` is bytes |
| `s.casefold()` | for case-insensitive comparison of any language |
| `unicodedata.normalize("NFC", s)` | combine accents |
| `s.translate(str.maketrans("ab", "xy"))` | replace characters one by one |
| `s.expandtabs(4)` | tabs to spaces |
| `s.splitlines(keepends=True)` | keep the line breaks |

## Sorting in depth

- `xs.sort(key=f)` calls f once per item; with a tuple key, items compare by the first part, then the second.
- Descending text inside an ascending sort: sort twice (stable) or use `functools.cmp_to_key`.
- `sorted(xs, key=str.lower)`; `sorted(points, key=lambda p: (p[1], p[0]))`.
- `min(xs, key=f)` and `max(xs, key=f)` return the first best item.
- A heap pops the smallest item: push `(-count, name)` to pop the largest count with the smallest name.

## Speed

- A loop of 10^6 simple steps takes about 0.1 s; 10^8 takes minutes.
- `"".join(parts)` is linear; `s += t` in a loop may be quadratic.
- `x in set_` and `d[k]` are O(1); `x in list_` is O(n).
- `list.pop()` is O(1); `list.pop(0)` and `list.insert(0, x)` are O(n).
- Local variables are faster than globals: keep hot loops in a function.
- `sys.stdin.read().split()` is the fastest way to read many numbers.
- Recursion is slow and limited; an explicit stack is safer.

## Classes

```python
class Stack:
    def __init__(self) -> None:
        self.items: list[int] = []

    def push(self, x: int) -> None:
        self.items.append(x)

    def __len__(self) -> int:
        return len(self.items)

    def __repr__(self) -> str:
        return f"Stack({self.items})"
```

- `@dataclass(frozen=True)` makes instances hashable; `@dataclass(order=True)` makes them comparable.
- `__eq__`, `__lt__`, `__hash__` define comparison and hashing; `functools.total_ordering` fills in the rest.
- `@staticmethod`, `@classmethod`, `@property` as usual.
- `isinstance(x, int)`; `bool` is a subclass of `int`.
- `typing.NamedTuple`: `class P(NamedTuple): x: int; y: int`.

## Command-line arguments

- `sys.argv[0]` is the script; the program's own arguments start at `sys.argv[1]`.
- They are str: convert with `int(sys.argv[1])`.
- A missing argument raises IndexError: `n = int(sys.argv[1]) if len(sys.argv) > 1 else 10`.
- `argparse` exists but is not needed for one or two positional arguments.
