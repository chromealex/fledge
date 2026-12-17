import re, sys

text = open(sys.argv[1]).read()
print(len(re.sub(r"\w+@example\.com", "<email>", text)))
