# Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
import struct

n = 4_000_000
parts = []
for i in range(n):
    parts.append(struct.pack("<I", i * 2654435761 % 2**32))
    parts.append(struct.pack(">d", i * 0.5))
data = b"".join(parts)
ints = 0
floats = 0.0
for k in range(n):
    at = k * 12
    ints += struct.unpack_from("<I", data, at)[0]
    floats += struct.unpack_from(">d", data, at + 4)[0]
print(len(data))
print(ints)
print(int(floats))
