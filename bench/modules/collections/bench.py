"""Benchmark of the module collections: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: heap.py would hide heapq's helpers
from workloads import run

NOTES = ('One workload per structure, keys from the same seeded generator in every language (x = x * 48271 % 2147483647). '
         'set: 2M adds, 2M lookups, 500k removes of ints below 1M. deque: 10M push_back, 3.3M push_front, 5M pop_front, 2M pop_back. '
         'heap: 2M pushes, a pop after every second, then all popped. sorted_map: 500k sets, 500k gets, 100k removes, 10k ranges of 1000, '
         'then all keys in order. counter: 5M ints below 100k, the 5 most common. lru: capacity 50k, 3M gets of keys below 100k, put on a miss. '
         'Rust: std HashSet (SipHash), VecDeque, BinaryHeap, BTreeMap, HashMap, and an LRU in Vecs as in Fledge (std has none). '
         'C++: unordered_set, deque, priority_queue, map, unordered_map, list + unordered_map. Interpreters: their own structure '
         '(Python set, deque, heapq, Counter, OrderedDict; PHP arrays, SplDoublyLinkedList, SplMinHeap; JS Set, Map; Lua tables; '
         'Ruby Set, Array, Hash); none of them has a sorted map, and JS, Lua have no deque or heap. JS has no LRU: the Map idiom '
         '(delete, set, keys().next()) took 24 s in Node and was left out. '
         "Other compiled languages (bench/langs.py): C# HashSet, LinkedList (.NET has no deque), PriorityQueue, SortedSet of (key, value) by key (SortedDictionary has no range search; GetViewBetween), Dictionary, LinkedList + Dictionary LRU. Java HashSet, ArrayDeque, PriorityQueue, TreeMap, HashMap, LinkedHashMap in access order; Kotlin the same through its own HashSet, ArrayDeque, HashMap and java.util for the rest (boxed Integers). Go map, container/list (no array deque in the standard library), container/heap, github.com/google/btree (no sorted map in the standard library), map + slices.Sort, container/list + map LRU. Swift Set, Dictionary, Deque and Heap from Apple's swift-collections (none in the standard library), no sorted map (neither has one: left out), LRU in arrays as in Rust. Zig std.AutoHashMap, std.Deque, std.PriorityQueue, LRU in arrays with an array hash map (std.AutoHashMap keeps a tombstone per removed key and took 11 s); no sorted map (std.Treap has no lower-bound search: left out). Zig uses std.heap.smp_allocator. Times are whole processes, so JVM and .NET start-up and JIT warm-up count.")
run(os.path.dirname(os.path.abspath(__file__)), "collections", NOTES)
