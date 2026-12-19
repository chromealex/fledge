# See gz.fdg.
import gzip, sys

mode, path, n = sys.argv[1:4]
data = open(path, "rb").read()
if mode == "save":
    open(n, "wb").write(gzip.compress(data, 6))
else:
    for _ in range(int(n)):
        out = gzip.compress(data, 6) if mode == "pack" else gzip.decompress(data)
    print(len(out))
