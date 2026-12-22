# random

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Random numbers, choice and shuffle: `use random`. Not for passwords or keys: use `crypto.token` for those.

| Call | Result |
|---|---|
| `random.int(a, b)` | int from a to b, both included; every value equally likely |
| `random.f64()` | f64 from 0.0 up to, not including, 1.0 |
| `random.bits()` | 64 random bits as u64 |
| `random.pick(items)` | one item of a non-empty array of any type; `items` is a name, not a call |
| `random.shuffle(items)` | puts an array of any type in random order, in place |
| `random.seed(n)` | starts the sequence again from the long n |

- Without `random.seed` the program starts from a seed the system gives, so every run differs.
- After `random.seed(n)` the values are the same in every build mode and on every platform of one Fledge
  version. Another minor version may give other values; a patch release does not change them.
  Use it in tests: `random.seed(1)`.
- The generator is xoshiro256 (seeded through splitmix64). `bits`, `int`, `pick` and `shuffle` use its `**` form,
  `f64` the upper 53 bits of its `+` form, as its authors advise. `random.int` has no bias.
- `random.int(a, b)` with a > b stops the program (FDG1008); so does `random.pick` of an empty array (FDG1001).
- Each thread draws from a sequence of its own, so threads never wait for each other or race. While the program has
  one thread, that is one sequence for the program; once it starts others (`spawn`, `parallel`, `http.serve`, ...),
  main goes on with it, and every other thread gets a sequence of its own at its first draw.
- `random.seed(n)` seeds the sequence of the thread that calls it. Threads that draw later for the first time start
  from n too, but in the order in which they draw, so their numbers repeat only if that order does.

## Generators as values

`random.pcg(seed, stream)` makes a generator `g` of its own, for a game, a map or a test that must repeat.
The same seed with another stream gives independent numbers.

| Call | Result |
|---|---|
| `random.draw(g)`, `random.draw64(g)` | 32 random bits as a long, 64 as a u64 |
| `random.below(g, n)` | long from 0 to n-1 |
| `random.shuffle_with(g, items)` | like `shuffle` |
| `random.weighted(g, weights)` | an index of a `[long]`, as likely as its weight |
| `random.alias(weights)`, `random.pick_alias(g, a)` | the same, faster for many draws |
| `random.sample(g, n, k)` | k different ints from 0 to n-1, not in random order |
| `random.advance(g, n)` | skips n calls of `draw` at once |
| `random.derive_seed(root, domain, key)` | a u64 seed for one part of a world |
| `random.normal(g)` | f64 with mean 0.0 and standard deviation 1.0 |
| `random.exponential(g, rate)`, `random.poisson(g, mean)` | f64 with mean 1/rate; an int, `mean` at most 64.0 |

- `pcg` is PCG32 (XSH RR 64/32). It and `derive_seed` are fixed: every version and system gives the same numbers.
- `normal`, `exponential` and `poisson` use `math.log` and `math.cos`, so their last bits may differ between systems.
- Arguments out of range stop the program (FDG1008).

## Example

```
use random

test "same seed, same values" {
	random.seed(7)
	let a = random.int(1, 6)
	random.seed(7)
	assert random.int(1, 6)==a
}

fn main() {
	let names = ["ann", "bob", "eve"]
	random.shuffle(names)
	print(random.pick(names))
	if random.f64()<0.1 {
		print("rare")
	}
}
```
