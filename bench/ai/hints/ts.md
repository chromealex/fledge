# TypeScript reference for small programs (Deno 2.9)

Checked with `deno check main.ts` (strict mode: `noImplicitAny`, `strictNullChecks`), then run with
`deno run --allow-read --allow-env main.ts ARGS < input`. No npm packages and no network. Deno has the Web APIs
and its own `Deno` namespace; Node's built-in modules work through `node:` imports (`import fs from "node:fs"`).
Top-level `await` is allowed. Type errors stop the program before it runs.

## A program

```ts
const args: string[] = Deno.args;                       // without the program name
const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const out: string[] = [];
for (const raw of text.split("\n")) {
  const line = raw.replace(/\r$/, "");
  if (line.trim() === "") continue;
  out.push(line.toUpperCase());
}
if (out.length > 0) console.log(out.join("\n"));        // one write; console.log adds "\n"
```

- Node style also works: `import { readFileSync } from "node:fs"; const text = readFileSync(0, "utf8");`
  (needs `--allow-read`, which is given) and `process.argv.slice(2)` after `import process from "node:process"`.
- Many `console.log` calls are slow; join the lines and print once.
- Exit code: `Deno.exit(1)`. Errors to stderr: `console.error("bad")`.
- Bytes: `await new Response(Deno.stdin.readable).bytes()` gives a `Uint8Array`.

## Numbers

`number` is a 64-bit float: integers are exact only up to 2^53 (9007199254740991). For larger integers use
`bigint`: `123n`, `BigInt("123")`, `a * b`, `a / b` (rounds towards zero), `a % b`; bigint and number do not mix
(`Number(b)`, `BigInt(n)`). `bigint` has no `Math` functions.

| Expression | Meaning |
|---|---|
| `parseInt("42", 10)`, `parseInt("42abc")` | 42, 42: stops at the first non-digit; `NaN` if none |
| `Number("42")`, `Number(" 42 ")`, `Number("")` | 42, 42, 0: whole string, outer whitespace allowed; `Number("4x")` is NaN |
| `/^-?\d+$/.test(s)` | check before converting when the format is strict |
| `Math.trunc(7 / 2)`, `Math.trunc(-7 / 2)` | 3, -3: integer division towards zero |
| `Math.floor(-7 / 2)` | -4 |
| `-7 % 2` | -1: the sign of the left side |
| `Math.abs`, `Math.min(...xs)`, `Math.max(...xs)`, `Math.sqrt`, `Math.pow`, `a ** b` | spreading a huge array into min/max can overflow the stack |
| `Math.round(2.5)`, `Math.round(-2.5)` | 3, -2: halves go up |
| `x.toFixed(2)` | text with 2 decimals (binary rounding: `(2.675).toFixed(2)` is `"2.67"`) |
| `Number.isInteger(x)`, `Number.isNaN(x)`, `Number.MAX_SAFE_INTEGER` | |
| `String(n)`, `n.toString(2)`, `String(n).padStart(5, "0")` | to text |

`x | 0` and other bit operators work on 32-bit integers: avoid them for big values.

## Strings

Strings are UTF-16: `s.length` counts code units, `s[i]` is one unit. For ASCII text both are characters.

| Call | Result |
|---|---|
| `s.split(/\s+/)` | splits on whitespace runs; leading whitespace gives a first empty item: use `s.trim().split(/\s+/)` |
| `s.split(",")`, `"".split(",")` | `[""]` for the empty string |
| `s.split(":", 2)` | at most 2 items, the rest is dropped (unlike other languages) |
| `parts.join(",")` | |
| `s.trim()`, `s.trimStart()`, `s.trimEnd()` | |
| `s.toLowerCase()`, `s.toUpperCase()` | |
| `s.startsWith(p)`, `s.endsWith(p)`, `s.includes(p)` | |
| `s.indexOf(p)`, `s.lastIndexOf(p)` | -1 if absent |
| `s.slice(a, b)`, `s.slice(-1)`, `s.substring(a, b)` | |
| `s.replace("a", "b")` | only the first; `s.replaceAll("a", "b")` or `s.replace(/a/g, "b")` |
| `s.padStart(n, " ")`, `s.padEnd(n)`, `s.repeat(n)` | |
| `s.charCodeAt(i)`, `String.fromCharCode(97)`, `s.codePointAt(i)` | |
| `[...s]` | array of characters (code points) |
| `s.match(/(\w+)=(\d+)/)` | `RegExpMatchArray | null`; groups at `[1]`, `[2]` |
| `s.matchAll(/[a-z]+/g)` | iterator of matches; needs the `g` flag |
| `` `${a} and ${b}` `` | template strings |
| `a < b`, `a.localeCompare(b)` | `<` compares code units (ASCII order); localeCompare is locale-dependent: avoid it for exact orders |

## Arrays, maps, sets

| Expression | Meaning |
|---|---|
| `const xs: number[] = []`, `xs.push(x)`, `xs.pop()`, `xs.shift()`, `xs.unshift(x)` | shift is O(n) |
| `xs.length`, `xs.at(-1)`, `xs[xs.length - 1]` | `at` returns `T | undefined` |
| `xs.slice(a, b)`, `xs.splice(i, n)`, `xs.concat(ys)`, `[...xs, ...ys]` | splice removes in place |
| `xs.includes(x)`, `xs.indexOf(x)`, `xs.find(f)`, `xs.findIndex(f)` | |
| `xs.map(f)`, `xs.filter(f)`, `xs.reduce((a, x) => a + x, 0)`, `xs.some(f)`, `xs.every(f)` | |
| `xs.forEach(f)`, `for (const x of xs)`, `for (const [i, x] of xs.entries())` | `for...in` gives keys as strings: avoid |
| `Array.from({ length: n }, () => 0)`, `new Array(n).fill(0)` | a grid: `Array.from({ length: h }, () => new Array(w).fill(0))` |
| `xs.reverse()` | in place; `xs.toReversed()` makes a copy |
| `new Map<string, number>()`, `m.set(k, v)`, `m.get(k)`, `m.has(k)`, `m.delete(k)`, `m.size` | get returns `V | undefined` |
| `m.set(k, (m.get(k) ?? 0) + 1)` | counting |
| `[...m.entries()]`, `[...m.keys()]`, `for (const [k, v] of m)` | Map keeps insertion order |
| `new Set<string>()`, `s.add(x)`, `s.has(x)`, `s.delete(x)`, `[...s]` | |
| `Record<string, number>`, `{}` objects | keys are strings; Map is safer for arbitrary keys (`"__proto__"`, `"constructor"`) |

Objects and arrays are shared by reference; copy with `[...xs]`, `{ ...o }`, `structuredClone(x)`.

## Sorting

- `xs.sort()` without a function sorts as strings: `[10, 9].sort()` is `[10, 9]`. Always pass a comparator for numbers.
- `xs.sort((a, b) => a - b)` ascending numbers; `(a, b) => b.n - a.n || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)`.
- Sorting is stable. `xs.sort` changes xs and returns it; `xs.toSorted(f)` makes a sorted copy.
- A comparator must return a number (negative, 0, positive), not a boolean.

## Types

```ts
interface Point {
  x: number;
  y: number;
}

type Shape =
  | { kind: "circle"; center: Point; r: number }
  | { kind: "rect"; a: Point; b: Point };

function area(s: Shape): number {
  switch (s.kind) {
    case "circle":
      return Math.PI * s.r * s.r;
    case "rect":
      return Math.abs((s.b.x - s.a.x) * (s.b.y - s.a.y));
  }
}

class Stack<T> {
  private items: T[] = [];
  push(x: T): void {
    this.items.push(x);
  }
  pop(): T | undefined {
    return this.items.pop();
  }
  get size(): number {
    return this.items.length;
  }
}
```

- Strict null checks: `m.get(k)` is `number | undefined`; use `?? 0`, or `!` when sure (`m.get(k)!`).
- Indexing an array is typed `T` (not `T | undefined`) unless `noUncheckedIndexedAccess` is on; it is off here.
- `catch (e)` gives `unknown`: `if (e instanceof Error) console.error(e.message)`.
- Parameters need types; local variables are inferred. An empty array needs one: `const xs: string[] = []`.
- `as const`, union types, `readonly`, generics `function first<T>(xs: T[]): T | undefined`.
- `enum` exists; union types of string literals are simpler.
- `throw new Error("msg")`; custom: `class BadInput extends Error {}`.
- Tuples: `const p: [number, string] = [1, "a"]`; `const [a, b] = p`.

## Mistakes that cost time

- `"10" < "9"` is true (string comparison); convert to numbers first.
- `parseInt` accepts junk after the number; `Number("")` is 0: validate with a regular expression.
- Integers above 2^53 lose precision silently: use `bigint` for 64-bit arithmetic.
- `split(",", 2)` drops the rest instead of keeping it in the last part.
- Input usually ends with `"\n"`: the last item of `split("\n")` is `""`.
- `console.log("")` prints an empty line; `console.log()` too; printing an empty joined array prints one empty line.
- `==` converts types; always use `===`.
- Floating point: `0.1 + 0.2` is `0.30000000000000004`; `String(1e21)` is `"1e+21"`.
- `arr.sort()` on numbers, see above.
- Deep recursion beyond about 10,000 calls overflows the stack: use a loop.
- `for (const i in arr)` gives string indices.

## Deno and Web APIs often used here

| API | For |
|---|---|
| `Deno.args`, `Deno.exit(code)` | arguments, exit |
| `Deno.stdin.readable`, `new Response(stream).text()` | `await new Response(Deno.stdin.readable).text()` also reads all input as text |
| `TextDecoder`, `TextEncoder` | bytes and text |
| `Deno.stdout.writeSync(new TextEncoder().encode(s))` | write without a line break (may write only part: loop over the result) |
| `console.log`, `console.error` | output |
| `structuredClone` | deep copies |
| `node:fs` `readFileSync(0, "utf8")` | Node-style reading of stdin |
| `node:process` | `process.argv`, `process.exit`, `process.stdout.write(s)` |
| `RegExp` | regular expressions; `new RegExp(pattern, "g")` |

There is no standard library module for CSV, heaps or big decimals; write them.

## Output

- `console.log(a, b)` separates with one space; numbers print in their shortest form (`1e21` and above as exponent).
- `console.log(x)` of an object or array prints a debug form: format task output yourself.
- `process.stdout.write(s)` (node:process) writes without a line break.
- `true`/`false` print as such.

## More about the language

- `const` for names that are not reassigned, `let` for those that are; never `var`.
- `for (let i = 0; i < n; i++)`, `while`, `do { } while ()`, labelled `outer: for (...) { break outer; }`.
- Arrow functions: `const f = (x: number): number => x * 2;`; functions are values.
- Optional chaining `a?.b?.c`, nullish coalescing `a ?? b` (only null/undefined), `||` (also 0 and "").
- Destructuring: `const { x, y } = p;`, `const [first, ...rest] = xs;`, swap `[a, b] = [b, a]`.
- Spread: `Math.max(...xs)`, `{ ...o, x: 1 }`.
- `switch` falls through without `break`.
- Integer literals: `1_000_000`, `0xff`; bigint `10n ** 18n`.
- `typeof x === "number"`, `Array.isArray(x)`.
- Generators: `function* gen() { yield 1; }`; iterate with `for...of`.
- Getters, `static`, `private`, `readonly` in classes; `implements` an interface.

## Checks before answering

- Does `deno check` pass in strict mode: every parameter typed, every possibly undefined value handled,
  no implicit any, no unused-but-wrong types?
- Do the examples come out exactly, including spaces, blank lines and the final line break?
- What happens with empty input, one item, and the largest input the task allows?
- Can any integer pass 2^53? Then use bigint.
- Are numbers sorted with a comparator? Are ties sorted as the task says?

## Compiler messages and what they mean

| Message | Fix |
|---|---|
| `TS7006: Parameter 'x' implicitly has an 'any' type` | give the type: `(x: number) => ...` |
| `TS2532: Object is possibly 'undefined'` / `TS18048: 'x' is possibly 'undefined'` | `x ?? default`, a check, or `x!` |
| `TS2345: Argument of type 'string \| undefined' is not assignable to parameter of type 'string'` | narrow it first |
| `TS2322: Type 'number' is not assignable to type 'string'` | convert with `String(n)` or fix the declared type |
| `TS2304: Cannot find name 'x'` | a typo or a missing declaration/import; `process` needs `import process from "node:process"` |
| `TS2339: Property 'x' does not exist on type 'T'` | the property is not in the type: check the name or the type |
| `TS2367: This comparison appears to be unintentional because the types have no overlap` | comparing a number with a string, or a narrowed union |
| `TS2554: Expected 1 arguments, but got 2` | check the signature |
| `TS2365: Operator '+' cannot be applied to types 'bigint' and 'number'` | convert one side |
| `TS7053: Element implicitly has an 'any' type because expression of type 'string' can't be used to index` | use `Record<string, T>` or a `Map` |
| `TS2802: Type 'Map<...>' can only be iterated through when using '--downlevelIteration'` | does not happen here: Deno targets modern JavaScript |
| `TS1308: 'await' expressions are only allowed within async functions` | top level is fine; inside a function mark it `async` |
| `error: Uncaught (in promise) ...` | at run time: an exception was not caught |
| `RangeError: Maximum call stack size exceeded` | too deep recursion: use a loop |

## Iteration helpers

- `Object.entries(o)`, `Object.keys(o)`, `Object.values(o)` for plain objects.
- `Array.from(m.keys()).sort()` for sorted Map keys.
- `xs.flatMap(f)`, `xs.flat()`, `xs.fill(v)`, `xs.join("")`.
- `Array.from({ length: n }, (_, i) => i)` is `[0, 1, ..., n-1]`.
- `for (const [k, v] of Object.entries(o))`.
- `xs.entries()`, `xs.keys()` give iterators; spread them into arrays to sort or index.
- `new Map([...m].sort((a, b) => ...))` gives a Map in sorted insertion order.
- `Object.groupBy(xs, f)` and `Map.groupBy(xs, f)` group items by a key (ES2024).
- `xs.findLast(f)`, `xs.findLastIndex(f)`, `xs.with(i, v)`, `xs.toSpliced(i, n)`: newer copies-instead-of-changes methods.

## Text processing

- `s.split("")` gives UTF-16 units; `[...s]` gives code points.
- `/^\s*$/.test(line)` tests for a blank line.
- A regular expression with `g` keeps `lastIndex` between calls to `test` and `exec`: make a new one or use
  `matchAll`.
- `s.replace(/\s+/g, " ")` collapses whitespace.
- Character classes: `/[A-Za-z]/`, `/\d/` (ASCII digits only), `/\p{L}/u` for any letter.
- `s.normalize("NFC")` for Unicode normalization.
- `JSON.stringify(x)` and `JSON.parse(s)`; `JSON.stringify` of a Map gives `{}`.

## Bit operations and integers

- `&`, `|`, `^`, `~`, `<<`, `>>`, `>>>` work on 32-bit signed integers (`>>>` unsigned).
- bigint supports `&`, `|`, `^`, `<<`, `>>` without a size limit; `BigInt.asIntN(64, x)` wraps to 64 bits.
- `Number.parseInt`, `Number.parseFloat` are the same as the globals.
- `Number.MAX_SAFE_INTEGER` is 2^53 - 1; past it `n + 1 === n` can be true.

## Recursion and memory

- Recursion depth is limited to about 10,000 frames: write deep searches with an explicit stack.
- Memory is garbage collected; arrays of numbers are compact; `new Int32Array(n)`, `Float64Array`,
  `Uint8Array` are typed arrays of fixed length filled with zeros.
