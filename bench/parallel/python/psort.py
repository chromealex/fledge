# psort: a Pool of THREADS processes makes and sorts one block each of a[i] = fmix32(i) >> 1, heapq.merge joins them.
import heapq, os, sys
from array import array
from multiprocessing import Pool

M = 0xFFFFFFFF


def fmix32(x):
    x ^= x >> 16
    x = (x * 0x85EBCA6B) & M
    x ^= x >> 13
    x = (x * 0xC2B2AE35) & M
    return x ^ (x >> 16)


def block(lo_hi):
    return array("I", sorted(fmix32(i) >> 1 for i in range(*lo_hi)))


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 5_000_000
    threads = int(os.environ.get("THREADS", 28))
    bounds = [(n * k // threads, n * (k + 1) // threads) for k in range(threads)]
    with Pool(threads) as pool:
        a = array("I", heapq.merge(*pool.map(block, bounds)))
    print(sum(a), a[0], a[n // 4], a[n // 2], a[3 * n // 4], a[n - 1])
