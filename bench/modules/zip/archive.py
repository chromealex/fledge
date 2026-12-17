# Packs the first 8 MB of a log as 2,000 files of 4 KB into a zip archive, then reads all files back.
import sys, zipfile

d = sys.argv[1]
text = open(d + "/log.txt", "rb").read()
path = d + "/python.zip"
with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
    for i in range(2000):
        z.writestr(f"logs/part{i}.txt", text[i * 4096:(i + 1) * 4096])
total = 0
with zipfile.ZipFile(path) as z:
    for name in z.namelist():
        total += len(z.read(name))
print(2000)
print(total)
