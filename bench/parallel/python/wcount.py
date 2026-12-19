# wcount: the file is cut at whitespace into THREADS parts; a Pool of THREADS processes counts one part each in a
# Counter, the main process merges them.
import os, sys
from collections import Counter
from multiprocessing import Pool


def count(job):
    path, lo, hi = job
    with open(path, "rb") as f:
        f.seek(lo)
        return Counter(f.read(hi - lo).split())


if __name__ == "__main__":
    path = sys.argv[1]
    threads = int(os.environ.get("THREADS", 28))
    data = open(path, "rb").read()
    cuts = [0]
    for k in range(1, threads):
        p = max(cuts[-1], len(data) * k // threads)
        while p < len(data) and not data[p:p + 1].isspace():
            p += 1
        cuts.append(p)
    cuts.append(len(data))
    counts = Counter()
    with Pool(threads) as pool:
        for c in pool.imap_unordered(count, [(path, lo, hi) for lo, hi in zip(cuts, cuts[1:])]):
            counts.update(c)
    top = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    print(f"words {counts.total()} distinct {len(counts)}")
    for w, c in top:
        print(w.decode(), c)
