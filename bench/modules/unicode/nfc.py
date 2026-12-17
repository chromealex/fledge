# NFC of 16 MB of decomposed text; prints the length in bytes.
import sys, unicodedata

text = open(sys.argv[1] + "/nfd.txt", encoding="utf-8").read()
print(len(unicodedata.normalize("NFC", text).encode()))
