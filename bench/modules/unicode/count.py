# Code points, display width and letters of 16 MB of text in nine scripts.
import sys, unicodedata

text = open(sys.argv[1] + "/text.txt", encoding="utf-8").read()
print(len(text))
print(sum(2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in text))
print(sum(c.isalpha() for c in text))
