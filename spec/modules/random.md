# random

Random numbers, choice and shuffle: `use random`. Not for passwords or keys: use `crypto.token` for those.

| Call | Result |
|---|---|
| `random.int(a, b)` | int from a to b, both included; every value equally likely |
| `random.float()` | float from 0.0 up to, not including, 1.0 |
| `random.bits()` | 64 random bits as u64 |
| `random.pick(items)` | one item of a non-empty array of any type; `items` is a name, not a call |
| `random.shuffle(items)` | puts an array of any type in random order, in place |
| `random.seed(n)` | starts the sequence again from the long n |

- Without `random.seed` the program starts from a seed the system gives, so every run differs.
- After `random.seed(n)` every call gives the same values on every machine and in every build mode.
  Use it in tests: `random.seed(1)`.
- The generator is xoshiro256\*\* (seeded through splitmix64); `random.int` has no bias.
- `random.int(a, b)` with a > b stops the program (FDG1008); so does `random.pick` of an empty array (FDG1001).
- One sequence serves the whole program.

```
use random

test "same seed, same values" {
    random.seed(7)
    let a = random.int(1, 6)
    random.seed(7)
    assert random.int(1, 6) == a
}

fn main() {
    let names = ["ann", "bob", "eve"]
    random.shuffle(names)
    print(random.pick(names))
    if random.float() < 0.1 {
        print("rare")
    }
}
```
