# Declares 8 options and makes the --help text, 20,000 times (argparse); prints how many texts name --verbose.
import argparse

n = 0
for _ in range(20000):
    p = argparse.ArgumentParser(prog="tool", description="a tool with options")
    p.add_argument("-v", "--verbose", action="store_true", help="say more")
    p.add_argument("-f", "--force", action="store_true", help="overwrite files")
    p.add_argument("-n", "--dry-run", action="store_true", help="change nothing")
    p.add_argument("-o", "--output", default="out.txt", help="where to write")
    p.add_argument("-j", "--jobs", type=int, default=4, help="jobs at once")
    p.add_argument("-l", "--level", default="info", help="log level")
    p.add_argument("input", help="file to read")
    p.add_argument("more", nargs="*", help="more files")
    n += "--verbose" in p.format_help()
print(n)
