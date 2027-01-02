# number_index

A table from numbers to numbers for loops that run many times a second, in [Fledge](https://github.com/chromealex/fledge)
alone. `empty` keeps the room, so that after the first rounds filling it again takes no new memory. One number may lead to
several.

```fdg
use number_index

fn main() {
	let x = number_index.number_index()
	for round in 0..3 {
		number_index.empty(x)
		for i in 0..10 { number_index.add(x, u64(i%5), i) }
		var e = number_index.newest(x, 2)
		while e>=0 { // 7, then 2
			print(x.values[e])
			e = x.older[e]
		}
	}
}
```

- `add(x, key, value)` adds an entry; those with the same number stay.
- `newest(x, key)` is the entry that came last with this number, or -1; `x.values` has its value and `x.older` the entry
  before it.

For other keys, or to remove single entries, use a map.

Run `fledge test number_index.fdg` to check the package. MIT license.
