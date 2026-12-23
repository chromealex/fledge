#!/bin/bash
# The standard module collections: habits of other languages get fixes, and built-ins reach its structs.
# Usage: tests/collections.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
prog() {
    printf 'use collections\n\nfn main() {\n    let xs = [3, 1, 2]\n    %b\n    print(len(v))\n}\n' "$1"
}
# fixed BEFORE AFTER: `fledge fix` turns one statement into the other, and the program then runs
fixed() {
    prog "$1" > a.fdg; prog "$2" > b.fdg
    "$fledge" fix a.fdg > out || { echo "FAIL not fixed: $1"; cat out; bad=1; return; }
    cmp -s a.fdg b.fdg || { echo "FAIL $1"; diff a.fdg b.fdg; bad=1; }
    "$fledge" run a.fdg > out || { echo "FAIL run: $2"; cat out; bad=1; }
}
fixed 'let v = set(xs)' 'let v = collections.set_of(xs)'
fixed 'let v = collections.deque(xs)' 'let v = collections.deque_of(xs)'
fixed 'let v = deque(xs)' 'let v = collections.deque_of(xs)'
fixed 'let v = Counter(xs)' 'let v = collections.counter_of(xs)'
fixed 'let v = collections.Counter(xs)' 'let v = collections.counter_of(xs)'
fixed 'let v = new Set(xs)' 'let v = collections.set_of(xs)'
fixed 'let v = heapq.heapify(xs)' 'let v = collections.heap_of(xs)'
fixed 'let v: HashSet<int> = collections.set()' 'let v: collections.Set[int] = collections.set()'
fixed 'let v: VecDeque<str> = collections.deque()' 'let v: collections.Deque[str] = collections.deque()'
fixed 'let v: BinaryHeap<int> = collections.heap()' 'let v: collections.Heap[int] = collections.heap()'
fixed 'let v: BTreeMap<str, int> = collections.sorted_map()' 'let v: collections.SortedMap[str, int] = collections.sorted_map()'
fixed 'let v: Set[int] = HashSet::new()' 'let v: collections.Set[int] = collections.set()'
fixed 'let v: deque[int] = VecDeque::with_capacity(8)' 'let v: collections.Deque[int] = collections.deque()'
fixed 'let v = collections.heap_of(xs)\n    heapq.heappush(v, 5)' 'let v = collections.heap_of(xs)\n    push(v, 5)'
fixed 'let v = collections.set_of(xs)\n    v.add(4)' 'let v = collections.set_of(xs)\n    add(v, 4)'
fixed 'let v = collections.deque_of(xs)\n    v.appendleft(4)' 'let v = collections.deque_of(xs)\n    appendleft(v, 4)'

# without `use collections`, the fix names it in the message
printf 'fn main() {\n    let s = HashSet::new()\n}\n' > c.fdg
"$fledge" check c.fdg > out
grep -q '"FDG0003"' out && grep -qF 'add `use collections`' out || { echo "FAIL no use"; cat out; bad=1; }

# built-ins on the structs, also in a file that calls the module by another name
printf 'use collections as co\n\nfn main() {\n    let s = co.set_of(["a", "b"])\n    let d = co.deque[int]()\n    push(d, 1)\n    push_front(d, 0)\n    var n = 0\n    for x in s {\n        n += len(x)\n    }\n    print(n)\n    print(len(co.set_union(s, s)) + len(d))\n    print(pop_front(d) ?? -1)\n}\n' > d.fdg
for mode in "" --interpret; do
    "$fledge" run $mode d.fdg > out 2>&1
    [ "$(tr '\n' ' ' < out)" = "2 4 0 " ] || { echo "FAIL dispatch $mode"; cat out; bad=1; }
done

# the same on a field of a call's result and on `a ?? b`, not only on a variable
cat > e.fdg <<'FLEDGE'
use collections

struct Box {
	s: collections.Set[int]
}

fn box() -> Box = Box { s: collections.set_of([1, 2]) }

fn maybe() -> collections.Set[int]? = collections.set_of([1, 2])

fn main() {
	let v = box().s
	print(len(v))
	print(len(box().s))
	print(len(maybe() ?? v))
}
FLEDGE
for mode in "" --interpret; do
    "$fledge" run $mode e.fdg > out 2>&1
    [ "$(tr '\n' ' ' < out)" = "2 2 2 " ] || { echo "FAIL dispatch on a call or ?? $mode"; cat out; bad=1; }
done
[ $bad = 0 ] && echo "collections ok"
exit $bad
