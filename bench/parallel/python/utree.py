# utree: an irregular tree; the nodes at depth k < n - 8 are tasks of a Pool of THREADS processes, one level at a time
# (each returns its children), and every node at depth n - 8 is a task that walks its subtree by plain recursion.
import os, sys
from multiprocessing import Pool

M = 0xFFFFFFFF


def fmix32(x):
    x &= M
    x ^= x >> 16
    x = (x * 0x85EBCA6B) & M
    x ^= x >> 13
    x = (x * 0xC2B2AE35) & M
    return x ^ (x >> 16)


def work(h):
    w = h
    for r in range(100):
        w = fmix32(w + r)
    return w


def node(i):
    """one forked node: its work and its children"""
    h = fmix32(i)
    return work(h), [(h + c + 1) & M for c in range(h % 5)]


def subtree(args):
    """plain recursion below the cut: (nodes, sum)"""
    i, k, n = args
    h = fmix32(i)
    nodes, total = 1, work(h)
    if k < n:
        for c in range(h % 5):
            a, b = subtree(((h + c + 1) & M, k + 1, n))
            nodes += a
            total += b
    return nodes, total


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 15
    threads = int(os.environ.get("THREADS", 28))
    nodes, total, level, k = 0, 0, [1], 0
    with Pool(threads) as pool:
        while k < n - 8:
            kids = []
            for w, ks in pool.map(node, level):
                nodes += 1
                total += w
                kids += ks
            level, k = kids, k + 1
        for a, b in pool.imap_unordered(subtree, [(i, k, n) for i in level]):
            nodes += a
            total += b
    print(f"nodes {nodes} sum {total}")
