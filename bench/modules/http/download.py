"""Downloads a URL N times with urllib and prints the bytes. Usage: download.py URL N"""
import sys, urllib.request
total = 0
for _ in range(int(sys.argv[2])):
    with urllib.request.urlopen(sys.argv[1]) as r:
        total += len(r.read())
print(total)
