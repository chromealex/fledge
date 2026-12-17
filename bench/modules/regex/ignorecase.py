import re, sys

text = open(sys.argv[1] + "/log.txt").read()
print(len(re.findall(r"(?i)timeout|refused", text)))
