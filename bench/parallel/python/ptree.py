# ptree: 10 binary trees of depth n; the top levels are split into subtrees that a Pool of THREADS processes build and
# count (trees cannot be shared between processes), the main process joins the counts.
import os, sys
from multiprocessing import Pool


def build(d):
    return (build(d - 1), build(d - 1)) if d > 0 else None


def count(t):
    return 1 + count(t[0]) + count(t[1]) if t else 1


def subtree(d):
    return count(build(d))


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 16
    threads = int(os.environ.get("THREADS", 28))
    # fork the top `cut` levels: 2^cut subtrees, at least 4 per process
    cut = 0
    while cut < n and 2 ** cut < 4 * threads:
        cut += 1
    total = 0
    with Pool(threads) as pool:
        for _ in range(10):
            total += (2 ** cut - 1) + sum(pool.map(subtree, [n - cut] * 2 ** cut))
    print(total)
