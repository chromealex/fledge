import re, sys

text = open(sys.argv[1] + "/log.txt").read()
count = total = 0
for m in re.finditer(r"status=5\d\d took=(\d+)ms", text):
    count += 1
    total += int(m.group(1))
print(count, total)
