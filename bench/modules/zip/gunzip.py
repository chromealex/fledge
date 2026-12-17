# Reads a gzip file of a 32 MB log and counts the requests with status 404.
import gzip, sys

text = gzip.decompress(open(sys.argv[1] + "/log.txt.gz", "rb").read())
print(len(text))
print(text.count(b'" 404 '))
