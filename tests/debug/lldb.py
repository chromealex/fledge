"""lldb on a `fledge build -g` binary (tests/debug.sh): breakpoints in two files, stepping, and the variables
of each kind as editors/lldb/fledge.py shows them. Usage: python3 lldb.py FLEDGE DIR [--release]"""
import os
import re
import subprocess
import sys

fledge, out = sys.argv[1], sys.argv[2]
release = "--release" in sys.argv
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.dirname(os.path.dirname(here))
bad = 0


def fail(m):
    global bad
    print("FAIL lldb%s: %s" % (" --release" if release else "", m))
    bad = 1


def line_of(file, mark):
    for i, l in enumerate(open(os.path.join(here, file)), 1):
        if mark in l:
            return i
    raise SystemExit("no %s in %s" % (mark, file))


exe = os.path.join(out, "prog")
b = subprocess.run([fledge, "build", "-g"] + (["--release"] if release else []) + [os.path.join(here, "prog.fdg"), "-o", exe], capture_output=True, text=True)
if b.returncode != 0:
    fail("build: " + b.stdout + b.stderr)
    sys.exit(1)
main_line = line_of("prog.fdg", "BREAK-MAIN")
area_line = line_of("shapes.fdg", "BREAK-AREA")
cmds = [
    "command script import " + os.path.join(repo, "editors/lldb/fledge.py"),
    "breakpoint set -f prog.fdg -l %d" % main_line,
    "breakpoint set -f shapes.fdg -l %d" % area_line,
    "process launch -o /dev/null",
    "frame variable -P 1",
    "next",
    "frame variable total",
    "continue",
    "frame variable",
    "bt",
    "up",
    "frame variable s",
    "kill",
]
if release:
    # -O3 may keep the line after the breakpoint only in a copy of the code that this run does not take (clang 17 on
    # x86-64 does): the print below it is a call that every run makes
    cmds.insert(2, "breakpoint set -f prog.fdg -l %d" % (main_line + 2))
args = ["lldb", "-b", "-x"]
for c in cmds:
    args += ["-o", c]
r = subprocess.run(args + ["--", exe], capture_output=True, text=True, timeout=120)
text = r.stdout + r.stderr
# the output of each command, by its text
parts = re.split(r"^\(lldb\) ", text, flags=re.M)
got = {}
for p in parts[1:]:
    cmd, _, rest = p.partition("\n")
    got.setdefault(cmd.strip(), []).append(rest)


def output(cmd, k=0):
    v = got.get(cmd, [])
    return v[k] if k < len(v) else ""


def expect(cmd, pattern, k=0, why=""):
    o = output(cmd, k)
    if not re.search(pattern, o, flags=re.M):
        fail("`%s` should show %s%s; it shows:\n%s" % (cmd, pattern, why, o[:1500] or text[-3000:]))


# optimised code may compute the line of the breakpoint and the next one at compile time (clang of Xcode 26.6 does
# both): lldb then stops at the first line after it that has code, the print
at = r"prog\.fdg:(%d|%d|%d)" % (main_line, main_line + 1, main_line + 2) if release else r"prog\.fdg:%d" % main_line
expect("process launch -o /dev/null", at, why=" (stopped at the breakpoint)")
if release:
    # -O3: lines and calls may be merged; the stop and the frame of main are what is sure
    expect("process launch -o /dev/null", r"f_main.* at " + at)
    expect("frame variable -P 1", r"\(int32_t\) count = 42$")
    # the list may live only in a register the clang of the runner reuses before the stop: then lldb has no location
    # for it, and the release test only asks that the name and type are there
    expect("frame variable -P 1", r"\(A_i \*\) nums = (len=3|<variable not available>)")
    sys.exit(bad)
if not release:
    v = "frame variable -P 1"
    expect(v, r"\(int32_t\) count = 42$")
    expect(v, r"\(int64_t\) total = 7$")
    expect(v, r"\(double\) ratio = 2\.5$")
    expect(v, r"\(tn_bool\) flag = true$")
    expect(v, r'\(tn_str \*\) greeting = "hello"$')
    expect(v, r"\(A_i \*\) nums = len=3 \{\s*\[0\] = 1\s*\[1\] = 2\s*\[2\] = 3\s*\}")
    expect(v, r'\(A_z \*\) words = len=2 \{\s*\[0\] = "a"\s*\[1\] = "bc"\s*\}')
    expect(v, r'\(M_zi \*\) ages = len=2 \{\s*\["ann"\] = 31\s*\["bob"\] = 42\s*\}')
    expect(v, r"^\s+x = 3$")
    expect(v, r"^\s+y = 4\.5$")
    expect(v, r'^\s+name = "pt"$')
    expect(v, r"pts = len=2 \{\s*\[0\] = 0x[0-9a-f]+")
    expect(v, r"found = some\(1\)$")
    expect(v, r"missing = none$")
    expect(v, r"c = Green$")
    expect(v, r"s = Rect\(2, 3\)")
    # temporaries of the generated C are hidden
    if re.search(r"\) ([tbv]|own|sv)[0-9]+ = ", output(v)):
        fail("temporaries show in `frame variable`:\n" + output(v))
    expect("next", r"prog\.fdg:%d" % (main_line + 1), why=" (one line further)")
    expect("frame variable total", r"total = 49$")
expect("continue", r"shapes\.fdg:%d" % area_line, why=" (the breakpoint in the other file)")
if not release:
    expect("frame variable", r"\(int32_t\) w = 2$")
    expect("frame variable", r"\(int32_t\) h = 3$")
expect("bt", r"area.* at shapes\.fdg:%d" % area_line)
expect("bt", r"main.* at prog\.fdg:%d" % (main_line + 1))
if not release:
    expect("frame variable s", r"s = Rect\(2, 3\)")
sys.exit(bad)
