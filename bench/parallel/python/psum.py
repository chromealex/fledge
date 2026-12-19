# psum: sum of the Collatz steps of 1..n; multiprocessing.Pool of THREADS processes over chunks of 4096 (imap_unordered).
import os, sys
from multiprocessing import Pool


def steps(lo_hi):
    total = 0
    for x in range(*lo_hi):
        s = 0
        while x != 1:
            x = x // 2 if x % 2 == 0 else 3 * x + 1
            s += 1
        total += s
    return total


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 300_000
    threads = int(os.environ.get("THREADS", 28))
    chunks = [(lo, min(lo + 4096, n + 1)) for lo in range(1, n + 1, 4096)]
    with Pool(threads) as pool:
        print(sum(pool.imap_unordered(steps, chunks)))
