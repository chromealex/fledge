import re, sys

text = open(sys.argv[1]).read()
print(len(re.findall(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b", text)))
