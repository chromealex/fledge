# Call overhead of C functions through ctypes: `calls.py LIB add N` or `calls.py LIB text N`
import ctypes, sys

lib = ctypes.CDLL(sys.argv[1])
lib.add.argtypes, lib.add.restype = [ctypes.c_int64, ctypes.c_int64], ctypes.c_int64
lib.text_len.argtypes, lib.text_len.restype = [ctypes.c_char_p], ctypes.c_int64
n, s = int(sys.argv[3]), 0
if sys.argv[2] == "add":
    for i in range(n):
        s = lib.add(s, i)
else:
    t = "hello, fledge"
    for i in range(n):
        s += lib.text_len(t.encode())
print(s)
