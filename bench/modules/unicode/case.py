# Upper and lower case of 16 MB of text in nine scripts; prints the lengths in bytes.
import sys

text = open(sys.argv[1] + "/text.txt", encoding="utf-8").read()
up = text.upper()
lo = text.lower()
print(len(up.encode()))
print(len(lo.encode()))
