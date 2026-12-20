"""Verify native Windows images even on machines that can emulate another architecture."""
import struct
import sys


def check(machine, path):
    with open(path, "rb") as f:
        if f.read(2) != b"MZ":
            raise ValueError(f"{path}: missing DOS header")
        f.seek(0x3c)
        f.seek(struct.unpack("<I", f.read(4))[0])
        if f.read(4) != b"PE\0\0":
            raise ValueError(f"{path}: missing PE header")
        actual, = struct.unpack("<H", f.read(2))
    if actual != {"ARM64": 0xaa64, "X64": 0x8664}[machine]:
        raise ValueError(f"{path}: expected {machine}, got PE machine {actual:#x}")
    print(f"{path}: {machine} ({actual:#x})")


if __name__ == "__main__":
    for path in sys.argv[2:]:
        check(sys.argv[1], path)
