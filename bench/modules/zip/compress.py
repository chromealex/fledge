# gzip of a 32 MB log and back; prints the size and whether the text came back.
import gzip, sys

text = open(sys.argv[1] + "/log.txt", "rb").read()
back = gzip.decompress(gzip.compress(text, 6))
print(len(back))
print("true" if back == text else "false")
