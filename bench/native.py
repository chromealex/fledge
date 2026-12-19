"""On an ARM64 Mac, stops a benchmark that would run a language as x86-64 code (Rosetta), about half as fast: with
an old /usr/local in front of /opt/homebrew in PATH, `ruby` is such a program."""
import os, platform, shutil, subprocess, sys

SEEN = set()


def check(cmd):
    """cmd: the command of a program to measure, as a list"""
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        return
    path = os.path.realpath(shutil.which(cmd[0]) or cmd[0])
    if path in SEEN:
        return
    SEEN.add(path)
    r = subprocess.run(["lipo", "-archs", path], capture_output=True, text=True)
    if r.returncode == 0 and "arm64" not in r.stdout:
        sys.exit(f"{path} is an x86-64 program, so its times would be those of Rosetta; put the ARM64 one first in PATH")
