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
         '(delete, set, keys().next()) took 24 s in Node and was left out.')
run(os.path.dirname(os.path.abspath(__file__)), "collections", NOTES)
