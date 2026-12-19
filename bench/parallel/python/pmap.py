# pmap: n slots out[i] = isqrt(i) in a shared RawArray, filled and summed in blocks by a Pool of THREADS processes.
import math, os, sys
from multiprocessing import Pool, RawArray


def init(shared):
    global out
    out = shared


def fill(lo_hi):
    lo, hi = lo_hi
    out[lo:hi] = [math.isqrt(i) for i in range(lo, hi)]
    return sum(out[lo:hi])


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 10_000_000
    threads = int(os.environ.get("THREADS", 28))
    out = RawArray("I", n)
    blocks = [(lo, min(lo + 65536, n)) for lo in range(0, n, 65536)]
    with Pool(threads, initializer=init, initargs=(out,)) as pool:
        print(sum(pool.imap_unordered(fill, blocks)))
