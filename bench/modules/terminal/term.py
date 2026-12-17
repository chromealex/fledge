# terminal workloads with ANSI codes in f-strings; see term.fdg.
import re, sys

CODE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
work, n = sys.argv[1], int(sys.argv[2])
total = 0
for i in range(n):
    if work == "style":
        s = f"\x1b[32m\x1b[1mitem {i}\x1b[0m\x1b[0m \x1b[44m{i}\x1b[0m"
        total += len(CODE.sub("", s))
    else:
        part = min(i / n, 1.0) if n > 0 else 0.0
        full = int(part * 40)
        total += len(f"[{'=' * full}{' ' * (40 - full)}] {int(part * 100):>3}%")
print(total)
