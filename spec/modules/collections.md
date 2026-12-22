# collections

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Set, Deque, Heap, SortedMap, Counter, LRU: `use collections`. Make one with the module's function, then
call built-ins and short names on it: `f(x, ...)` with x a `Set` is `collections.set_f(x, ...)`, so `len(s)`,
`add(s, 3)`, `for x in s` work.

| Make | Functions |
|---|---|
| `set[T]()`, `set_of(a)` | `add remove has len items copy`, `is_subset(a, b)`; `collections.set_union(a, b)`, `set_intersect`, `set_diff` |
| `deque[T]()`, `deque_of(a)` | `push_back push_front`, `pop_back pop_front -> T?`, `front back -> T?`, `get(d, i) len clear` |
| `heap[T]()`, `max_heap[T]()`, `heap_of(a)`, `max_heap_of(a)` | `push`, `pop peek -> T?` (smallest, or largest), `len`, `sorted` |
| `sorted_map[K, V]()` | `set`, `get -> V?`, `has remove len`, `first last -> K?`, `floor ceil -> K?`, `range(m, lo, hi) -> [K]`, `keys values` |
| `counter[T]()`, `counter_of(a)` | `add`, `add_n(c, x, n)`, `get -> int`, `len total`, `most_common(c, n) -> [T]`, `update(c, a)`, `has remove keys` |
| `lru[K, V](capacity)` | `put`, `get -> V?` (makes it recent), `peek has len keys` |

Sets, counters and LRU keys are `key` types (int, long, u64, str); heap items and sorted-map keys are `ord`.
`for` gives sorted maps in key order, deques front to back, LRUs most recent first, sets and counters in no
particular order (hash tables in groups of 8 slots, at most 7/8 full). Python names also work: `append appendleft popleft`, `top` for `peek`, `put` for `set`.

Arrays: `collections.binary_search(a, x)` (index or -1), `lower_bound`, `upper_bound`, `zip(a, b)` (items
`Pair` with fields `a`, `b`), `group_by(a, f) -> {K: [T]}`, `chunks(a, n)`, `windows(a, n)`.

```
use collections

fn main() {
	let todo = collections.deque_of([1])
	let seen = collections.set[int]()
	while len(todo)>0 {
		let x = pop_front(todo)??0
		if x<50&&!has(seen, x) {
			add(seen, x)
			push_back(todo, x*2)
		}
	}
	let h = collections.max_heap_of(items(seen))
	print(pop(h)??0)    // 32
}
```
