"""gdb on a `fledge build -g` binary (tests/debug.sh, Linux and Windows): a breakpoint in a .fdg file, a step, locals
under their Fledge names, the call stack. Usage: python3 gdb.py FLEDGE DIR"""
import os
import re
import subprocess
import sys

fledge, out = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__))
main_line = next(i for i, l in enumerate(open(os.path.join(here, "prog.fdg")), 1) if "BREAK-MAIN" in l)
area_line = next(i for i, l in enumerate(open(os.path.join(here, "shapes.fdg")), 1) if "BREAK-AREA" in l)
win = os.name == "nt"
exe = os.path.join(out, "prog.exe" if win else "prog")
b = subprocess.run([fledge, "build", "-g", os.path.join(here, "prog.fdg"), "-o", exe], capture_output=True, text=True)
if b.returncode != 0:
    print("FAIL gdb: build: " + b.stdout + b.stderr)
    sys.exit(1)
cmds = ["break prog.fdg:%d" % main_line, "break shapes.fdg:%d" % area_line, "run" if win else "run > /dev/null", "info locals", "next", "print total", "print count", "print ratio", "continue", "print w", "print h", "bt", "kill"]
script = os.path.join(out, "cmds.gdb")  # a file: the gdb of MinGW is started by a program that splits arguments at spaces
with open(script, "w") as f:
    f.write("\n".join(cmds) + "\n")
r = subprocess.run(["gdb", "-batch", "-nx", "-x", script, exe], capture_output=True, text=True, timeout=120)
text = r.stdout + r.stderr
bad = 0
for pat in [r"prog\.fdg:%d" % main_line, r"\bcount = 42\b", r"\$\d+ = 49\b", r"\$\d+ = 42\b", r"\$\d+ = 2\.5\b", r"shapes\.fdg:%d" % area_line, r"\$\d+ = 2\b", r"\$\d+ = 3\b", r"area .* at .*shapes\.fdg:%d" % area_line, r"main .* at .*prog\.fdg:%d" % (main_line + 1)]:
    if not re.search(pat, text):
        print("FAIL gdb: no %s in:\n%s" % (pat, text[-3000:]))
        bad = 1
sys.exit(bad)
