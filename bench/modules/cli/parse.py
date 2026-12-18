# Parses 100,000 command lines against 8 options (argparse); prints a checksum of what it found.
import argparse

p = argparse.ArgumentParser(prog="tool", description="a tool with options")
p.add_argument("-v", "--verbose", action="store_true", help="say more")
p.add_argument("-f", "--force", action="store_true", help="overwrite files")
p.add_argument("-n", "--dry-run", action="store_true", help="change nothing")
p.add_argument("-o", "--output", default="out.txt", help="where to write")
p.add_argument("-j", "--jobs", type=int, default=4, help="jobs at once")
p.add_argument("-l", "--level", default="info", help="log level")
p.add_argument("input", help="file to read")
p.add_argument("more", nargs="*", help="more files")
total = 0
for i in range(100000):
    words = ["-v", "--output", f"o{i % 10}.txt", "-j", str(i % 8), "in.txt"]
    if i % 2 == 0:
        words += ["--force", "--level=debug", "extra.txt"]
    a = p.parse_intermixed_args(words)
    total += len(a.output) + a.jobs + len(a.level) + len(a.more) + 1 + a.force + a.verbose
print(total)
