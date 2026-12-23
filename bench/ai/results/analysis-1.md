# Where the output tokens go (trials 1 and 2)

From the transcripts of the 63 runs of 23 December, no new runs. Only first answers are counted here; the one
repair (Fledge, 1,480 tokens) is left out.

## How the output is split

A run's output has four parts:

- **the `Read` call** for the task file, about 90 tokens, the same in every language;
- **thinking**. Its text is not kept in the transcript (only a signature). Its size is estimated from the length of
  that signature: on the 31 runs where everything else is known, tokens = 0.283 x signature length - 116 fits
  with r = 0.92;
- **the code**, as the model first writes it;
- **a second copy of the code**, in 40 of the 63 runs: the subagent ends with the code as text, Claude Code then
  asks it for the hand-back, and it writes the program again. That copy belongs to the method, not to the language,
  and it falls on languages unevenly (Python 4,005, C++ 7,370). It is left out below. It also gives an exact count
  of the code's tokens in those runs, which checks the estimate of the thinking.

All answers were code only: no text before or after the code block in any run.

Code (tokens of the answer as written the first time):

| | Fledge | Rust | Go | Python | TypeScript | C++ | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|
| wordfreq | 363 | 468 | 547 | 297 | 475 | 651 | 842 |
| calc | 1,080 | 1,695 | 1,143 | 1,027 | 936 | 1,222 | 1,336 |
| dates | 290 | 381 | 374 | 198 | 299 | 356 | 686 |
| wrap | 831 | 1,064 | 713 | 568 | 907 | 2,310 | 1,103 |
| toposort | 815 | 763 | 827 | 382 | 950 | 858 | 1,931 |
| ledger | 1,410 | 1,306 | 1,347 | 962 | 1,179 | 1,776 | 2,173 |
| roman | 886 | 1,010 | 825 | 416 | 575 | 886 | 1,303 |
| runlength | 395 | 518 | 646 | 257 | 349 | 531 | 768 |
| stats | 694 | 723 | 1,087 | 514 | 738 | 1,262 | 1,208 |
| **all 9** | **6,764** | **7,928** | **7,509** | **4,621** | **6,408** | **9,852** | **11,350** |

Thinking (estimated from the size of the thinking block, see above):

| | Fledge | Rust | Go | Python | TypeScript | C++ | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|
| wordfreq | 454 | 155 | 159 | 0 | 176 | 162 | 729 |
| calc | 908 | 570 | 444 | 659 | 350 | 491 | 1,153 |
| dates | 242 | 171 | 273 | 179 | 284 | 197 | 205 |
| wrap | 1,189 | 505 | 497 | 464 | 583 | 408 | 1,185 |
| toposort | 1,626 | 223 | 269 | 185 | 210 | 225 | 1,622 |
| ledger | 1,277 | 510 | 627 | 523 | 530 | 566 | 1,514 |
| roman | 1,006 | 400 | 374 | 275 | 320 | 386 | 658 |
| runlength | 377 | 415 | 541 | 368 | 1,196 | 406 | 464 |
| stats | 1,468 | 593 | 572 | 462 | 570 | 559 | 1,010 |
| **all 9** | **8,547** | **3,542** | **3,756** | **3,115** | **4,219** | **3,400** | **8,540** |

**Fledge's code is not long.** Over the nine tasks it is the third shortest after Python and TypeScript: 46% more
than Python, 10% less than Go, 15% less than Rust, a third less than C++. **Its output is high because of
thinking**: 8,547 tokens, as much as Zig and 2.0–2.7 times the other five. The difference shows up where a task
needs something that the language description does not give at hand (toposort, stats, ledger, roman, wrap:
2.4–7 times the thinking of Rust or Go); on tasks that need only loops and maps (dates, runlength) Fledge thinks as
little as the others. Zig, the other language the model knows less, follows the same pattern. What the thinking is
about cannot be read; the code shows where it hesitated.

## Where Fledge's code is longer than Python's and Go's

From the nine Fledge answers (helpers they wrote, and constructs used instead of shorter ones):

| What | Where | Python / Go have |
|---|---|---|
| a digit test, written as a function each time | 3 of 9 answers | `str.isdigit`, `unicode.IsDigit` |
| splitting on whitespace by hand (a loop over bytes, or `replace` tabs then `split(" ")` and drop empty parts) | 3 | `s.split()`, `strings.Fields` |
| repeating a string: a loop of `s = s + " "`, or `join(array(n+1, ""), c)` | 2 | `" " * n`, `strings.Repeat` |
| zero padding and money formatting by hand (`two_digits`, `fmt_money`) | 2 | `f"{x:02d}"`, `fmt.Sprintf("%02d")` |
| sets as `{str: bool}` with a string key such as `$"{a} {b}"`, and an O(n²) scan instead of a heap | toposort | `set`, `heapq`; Go writes the same loops, which is why Go is as long |
| a type on every empty literal (`let out: [str] = []`), up to 7 in one program | 6 of 9 | none / `var out []string` |
| a nested array pushed through a temporary (`let row = adj[i]` then `push(row, x)`) | toposort | `adj[i].append(x)` |
| `m[k] = m[k] + x` and `a[i] = a[i] + 1` instead of `+=`, `long(...)` around digit arithmetic | 2, 3 | `+=` |
| a number check written by hand where `is_long` would do | stats | `int()` with `try` |

Everything in the table exists in other parts of the language except the string helpers: sets and heaps are in
`collections`, `+=` works on `m[k]` and `a[i][j]`, `push(adj[i], x)` works because arrays are shared. But the
description the model gets is SPEC.md, and SPEC.md names `collections` with only `fledge spec collections`, which a
model without tools cannot run; it says `m[k] += 1` only in a sentence about errors; and it never says what
`is_long` accepts beyond outer whitespace (it also takes `+5`).

## What the description can fix before 1.0 (SPEC.md only, no change to the language)

1. Put the collections table in SPEC.md (6 lines: `set`, `heap`, `deque`, `counter`, `sorted_map`, `lru`, with
   `use collections` and one example), instead of only the command. It saves the O(n²) scans and the
   `{str: bool}` sets, and likely most of the hesitation on toposort.
2. One short "Not built in, write it so" list, with the shortest form of each: split on whitespace
   (`filter(split(replace(s, "\t", " "), " "), w => len(w) > 0)`), repeat (`join(array(n + 1, ""), s)`), zero
   padding (`(x < 10 ? "0" : "") + str(x)`), digit test (`c >= '0' && c <= '9'`). The model then stops looking
   for a function that does not exist.
3. State plainly that `m[k] += x`, `a[i][j] += x` and `push(a[i], x)` work (nested arrays are shared).
4. Say exactly what `is_int` / `is_long` / `int(s)` accept: sign `+` or `-`, outer whitespace, no `_`, no
   exponent.

SPEC.md is about 18 KB, the same size as the other hints; these four add about 1 KB, which keeps the hints equal
in size within 10%.

## What fits 1.1 (new functions, in the standard library or as built-ins)

- `repeat(s, n)`, `pad_left(s, n, c)` / `pad_right`, and `fields(s)` (split on any whitespace, no empty parts).
- `is_digit(c)`, `is_alpha(c)`, `is_space(c)` on a byte.
- Format specs in `$"..."`, at least width, zero padding and fixed decimals (`{x:02}`, `{f:.2}`); now SPEC.md says
  there are none. This is a language change, so after 1.0.
- An empty literal whose type follows from its first use or from the declared return type, so that
  `let out = []` works: that would remove most of the type annotations above. Also a language change.

## For the benchmark itself

- Count the second copy of the code separately, or end the subagent's answer at the code (the runner can read it
  from the first text block), so that output tokens compare languages and not the harness.
- The first count of tokens was 1.5 times too large (each block of an answer repeated its call's usage); fixed in
  `models/subagent_answer.py` and in `results/trial-1/`.

## Tasks where languages should part (proposed, not run)

All 63 runs passed in the end; the tasks so far are within reach of every language. These four aim at what the
standard libraries do differently:

1. **Exact arithmetic past 64 bits** (for example, sums and products of very large integers given as text, or
   exact fractions). Python and TypeScript (`BigInt`) have it, Go has `math/big`, Rust and Zig need it written by
   hand, C++ too; Fledge stops at i128. The likely failures are overflows that the visible tests do not show.
2. **Text that is not ASCII** (counting or wrapping by characters of UTF-8 text with combining marks, or
   case-insensitive matching of non-Latin letters). Fledge, C++ and Zig index bytes, Fledge's `unicode` module is
   not in the description; Python, Rust and Go have code points at hand. Separates by how strings are thought of.
3. **A time limit that matters** (a million lines to sort, join and count in under a second or two). Python and
   TypeScript are at risk; compiled languages are not, unless the program is quadratic, which is where a missing
   set or heap shows (see toposort).
4. **A longer program with many rules** (a small interpreter for a language with variables, functions and errors
   with line numbers, 300–500 lines). Mistakes grow with length and with how unfamiliar the language is: here
   Fledge and Zig should lose first answers, and repairs start to count.

The first and third give the clearest split; the second tests the Fledge description most directly.
