# pipe: producer process -> THREADS worker processes -> collector (main process) over two multiprocessing.Queue(maxsize=1024).
import os, sys
from multiprocessing import Process, Queue

M = 0xFFFFFFFF


def mix(x):
    h = x
    for _ in range(100):
        h = (h * 1664525 + 1013904223) & M
    return h


def produce(n, threads, values):
    for i in range(n):
        values.put(i)
    for _ in range(threads):
        values.put(None)


def work(values, results):
    while (x := values.get()) is not None:
        results.put(mix(x))


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 200_000
    threads = int(os.environ.get("THREADS", 28))
    values, results = Queue(maxsize=1024), Queue(maxsize=1024)
    procs = [Process(target=produce, args=(n, threads, values))]
    procs += [Process(target=work, args=(values, results)) for _ in range(threads)]
    for p in procs:
        p.start()
    print(sum(results.get() for _ in range(n)))
    for p in procs:
        p.join()
