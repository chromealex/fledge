import re, sys

text = open(sys.argv[1] + "/log.txt").read()
print(len(re.sub(r"\w+@example\.com", "<email>", text)))
