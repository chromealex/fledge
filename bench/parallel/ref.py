#!/usr/bin/env python3
"""Reference outputs of the bench/parallel workloads: plain serial Python, the definition of each workload.

  ref.py WORKLOAD ARG        prints what every program of WORKLOAD must print for ARG (a size, or a file for wcount)
  ref.py words COUNT FILE    writes the word file of COUNT words for wcount

Every hash is fmix32 (the last step of MurmurHash3) on 32-bit unsigned numbers, so that every language, also
JavaScript and PHP, computes it without 64-bit overflow tricks.
"""
import math, sys

M = 0xFFFFFFFF


def fmix32(x):
    x &= M
    x ^= x >> 16
    x = (x * 0x85EBCA6B) & M
    x ^= x >> 13
    x = (x * 0xC2B2AE35) & M
    x ^= x >> 16
    return x


def psum(n):
    """sum of the Collatz steps of 1..n"""
    total = 0
    for i in range(1, n + 1):
        x, s = i, 0
        while x != 1:
            x = x // 2 if x % 2 == 0 else 3 * x + 1
            s += 1
        total += s
    return str(total)


def pmap(n):
    """slots out[i] = floor(sqrt(i)) for i < n, then their sum"""
    return str(sum(math.isqrt(i) for i in range(n)))


def mix(x):
    """100 steps of a 32-bit LCG"""
    h = x & M
    for _ in range(100):
        h = (h * 1664525 + 1013904223) & M
    return h


def pipe(n):
    """producer of 0..n-1 -> THREADS workers (mix) -> collector that sums; channels hold 1024 values"""
    return str(sum(mix(i) for i in range(n)))


def ptree(d):
    """10 binary trees of depth d built and counted with fork-join"""
    return str(10 * (2 ** (d + 1) - 1))


def psort(n):
    """a[i] = fmix32(i) >> 1 for i < n (31-bit), sorted ascending; sum and five samples"""
    a = sorted(fmix32(i) >> 1 for i in range(n))
    return " ".join(map(str, [sum(a), a[0], a[n // 4], a[n // 2], a[3 * n // 4], a[n - 1]]))


def word(k):
    r = fmix32(k)
    idx = ((r & 0xFFFF) * (r >> 16)) >> 12
    s = ""
    while True:
        s += chr(97 + idx % 26)
        idx //= 26
        if idx == 0:
            return s


def words(count, path):
    """12 words a line, one space between, every line ends with a newline"""
    with open(path, "w") as f:
        line = []
        for k in range(count):
            line.append(word(k))
            if len(line) == 12:
                f.write(" ".join(line) + "\n")
                line = []
        if line:
            f.write(" ".join(line) + "\n")


def wcount(path):
    """words (split on ASCII whitespace), distinct words, the 10 most frequent (count down, then word up)"""
    counts = {}
    total = 0
    for w in open(path, "rb").read().split():
        counts[w] = counts.get(w, 0) + 1
        total += 1
    top = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    return "\n".join([f"words {total} distinct {len(counts)}"] + [f"{w.decode()} {c}" for w, c in top])


W = 100  # rounds of fmix32 per node of utree


def utree(d):
    """an irregular tree: node id at depth k has h = fmix32(id), does W rounds of work, and has h % 5 children
    (none at depth d) with ids h + c + 1 (32-bit). Root id 1. Prints the node count and the sum of the work."""
    nodes, total = 0, 0
    stack = [(1, 0)]
    while stack:
        i, depth = stack.pop()
        h = fmix32(i)
        w = h
        for k in range(W):
            w = fmix32(w + k)
        nodes += 1
        total += w
        if depth < d:
            for c in range(h % 5):
                stack.append(((h + c + 1) & M, depth + 1))
    return f"nodes {nodes} sum {total}"


if __name__ == "__main__":
    w = sys.argv[1]
    if w == "words":
        words(int(sys.argv[2]), sys.argv[3])
    elif w == "wcount":
        print(wcount(sys.argv[2]))
    else:
        print(globals()[w](int(sys.argv[2])))
