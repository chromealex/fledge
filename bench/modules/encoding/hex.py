# Hex of 32 MB and back; prints the length of the text and whether the bytes came back.
import sys

data = open(sys.argv[1] + "/data.bin", "rb").read()
text = data.hex()
back = bytes.fromhex(text)
print(len(text))
print("true" if back == data else "false")
