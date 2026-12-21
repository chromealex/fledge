# Rosetta Code: tokens

Twelve classic [Rosetta Code](https://rosettacode.org) tasks, written once in Fledge (`fdg/`), against every
solution Rosetta Code shows for the same task in Python, Rust, Go, C, JavaScript and Lua. Agents pay for code in
tokens, both when writing and reading it, so this counts tokens (o200k_base, the tokenizer of bench/tokens.cjs),
without blank lines and whole-line comments, in every language.

## Source

- Task pages of 2026-12-18 at the revisions in `revisions.json`, fetched with `fetch.sh` into `upstream/` (not in git). Rosetta Code content is under the GNU Free Documentation License 1.3; none of it is
  copied here, only the token counts.
- Each language column is the **median** over all solutions on the page for that language (pages often hold a
  short, a golfed and a long one; `results.json` also has the minimum and the number of solutions). Solutions
  differ in what they print, so a single task says little; the totals are the useful part.
- The Fledge programs are plain, idiomatic and print what the task asks; they are tests too (`tests/public.sh`).

## Results

Tokens per task (lower is better; Fledge is one solution, the others the median of theirs):

<!-- chart: public-rosetta-tokens unit=" tokens" title="Rosetta Code: tokens per task" caption="o200k_base; other languages: median of the solutions on each page; 2026-12-18" -->
![Rosetta Code: tokens per task](../../charts/public-rosetta-tokens.svg)

| task | Fledge | Python | Rust | Go | C | JavaScript | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100 doors | 🟢 **19** | 43 | 100 | 97 | 🔴 112 | 93 | – |
| Ackermann function | 79 | 🟢 **69** | 86 | 118 | 🔴 394 | 126 | 254.5 |
| Binary search | 117 | 96 | 114 | 98 | 🔴 409 | 105 | 🟢 **89** |
| Caesar cipher | 125 | 114 | 293 | 🔴 438.5 | 273 | 🟢 **110** | 203.5 |
| FizzBuzz | 🟢 **44** | 58 | 🔴 118.5 | 85 | 78 | 78.5 | 78 |
| Greatest common divisor | 36 | 🟢 **21** | 42 | 82 | 63 | 🔴 91 | 57 |
| Levenshtein distance | 🟢 **150** | 231 | 320 | 227 | 294 | 🔴 423 | 155 |
| N-queens problem | 140 | 🟢 **132** | 271 | 🔴 669 | 482.5 | – | 267 |
| Roman numerals Encode | 154 | 345 | 369 | 🔴 580 | 403 | 168 | 🟢 **146** |
| Sieve of Eratosthenes | 🟢 **106** | 180.5 | 🔴 348 | 337.5 | 219 | 258.5 | 193 |
| Sorting algorithms Quicksort | 131 | 🟢 **85** | 304.5 | 🔴 432 | 242 | 🟢 **87** | 177.5 |
| Towers of Hanoi | 🟢 **73** | 205 | 94 | 137 | 🔴 260.5 | 92 | 96 |

Totals over the tasks each language has: Fledge 1,174 vs Rust 2,460, Go 3,301, C 3,230 (Fledge has fewer tokens in
11, 11 and 12 of 12 tasks); Python 1,580 (Fledge fewer in 6 of 12); JavaScript 1,632 and Lua 1,717 over 11 tasks
(Fledge 1,034 and 1,155; fewer in 8 and 9 of 11). Against the best language of each row Fledge wins 5, loses 7:
Python's built-ins (`gcd`) and list concatenation, and JavaScript one-liners are shorter than Fledge's explicit
loops and typed signatures. The programs use the short forms of spec/short.md (statements without `fn main`,
`fn f(x: int) -> int = value`, `c ? a : b`); 100 doors prints the squares, as many solutions on the page do.
