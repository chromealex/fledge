import re, sys

text = open(sys.argv[1]).read()
print(len(re.findall(r"(?i)timeout|refused", text)))
