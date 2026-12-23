#!/usr/bin/env python3
"""Writes the test cases of tasks: bench/ai/gen.py [TASK ...]

Each task has cases.py with visible() and hidden(), lists of (input, args). The expected output is that of the
Python reference solution (ref/main.py); `run.py check` then shows that the six other references agree with it.
"""
import importlib.util, json, os, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import run  # noqa: E402


def write(task_dir, which, cases):
    d = os.path.join(task_dir, which)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    ref = os.path.join(task_dir, "ref", "main.py")
    for i, (inp, args) in enumerate(cases, 1):
        p = subprocess.run([run.PY, ref, *args], input=inp, capture_output=True, text=True, timeout=60)
        if p.returncode != 0:
            sys.exit(f"{task_dir} {which} {i}: the reference failed: {p.stderr}")
        base = os.path.join(d, f"{i:02}")
        open(base + ".in", "w").write(inp)
        open(base + ".out", "w").write(p.stdout)
        if args:
            json.dump(args, open(base + ".args", "w"))


def main():
    dirs = run.task_dirs()
    for name in sys.argv[1:] or list(dirs):
        spec = importlib.util.spec_from_file_location("cases", os.path.join(dirs[name], "cases.py"))
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        write(dirs[name], "visible", m.visible())
        write(dirs[name], "hidden", m.hidden())
        print(name, len(m.visible()), "visible,", len(m.hidden()), "hidden")


if __name__ == "__main__":
    main()
