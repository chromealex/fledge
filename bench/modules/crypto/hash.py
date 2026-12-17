# SHA-256 and BLAKE2b of 64 MB, four times; prints the hashes.
import hashlib, sys

data = open(sys.argv[1] + "/data.bin", "rb").read()
for _ in range(4):
    a = hashlib.sha256(data).hexdigest()
    b = hashlib.blake2b(data, digest_size=32).hexdigest()
print(a)
print(b)
