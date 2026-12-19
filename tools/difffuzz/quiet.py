#!/usr/bin/env python3
"""Stops the fuzzers while a benchmark has the machine, and lets them go on after it.

    quiet.py --root PID [--log FILE]     everything that process PID started, until PID ends (campaign.sh, final.py)
    quiet.py [--log FILE] -- CMD ARGS    runs CMD the same way; its exit code is the one of CMD

A benchmark of the shared job slots is the directory $JOB_ROOT/bench (/tmp/fledge-jobs/bench) with the number of its
process in `pid`; when that process is gone, the benchmark is over. Stopped are the processes below PID, and those
whose parent has ended if they are in a process group of these. New ones are looked for as long as the benchmark runs:
a process may start another one just before it is stopped. The fuzzers do not count the time (clock.py). FILE gets a
line per benchmark: when, how many processes, and how many seconds of CPU all of them used after they were stopped.
"""
import argparse
import json
import os
import signal
import subprocess
import sys
import time


def held(root=os.environ.get("JOB_ROOT", "/tmp/fledge-jobs")):
    """Whether a benchmark has the machine."""
    d = os.path.join(root, "bench")
    try:
        with open(os.path.join(d, "pid")) as fh:
            pid = int(fh.read())
    except (OSError, ValueError):
        return os.path.isdir(d)  # taken just now: the number is not there yet
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        pass
    return True


def seconds(t):
    """Of [[days-]hours:]minutes:seconds, as ps writes CPU time."""
    days, _, t = t.rpartition("-")
    n = 0.0
    for part in t.split(":"):
        n = n * 60 + float(part)
    return n + int(days or 0) * 86400


def below(root, known=()):
    """{pid: (state, seconds of CPU)} of what root started, without root and this process; and their groups."""
    rows = {}
    for line in subprocess.run(["ps", "-axo", "pid=,ppid=,pgid=,stat=,time="], capture_output=True, text=True).stdout.splitlines():
        pid, ppid, pgid, stat, cpu = line.split()
        rows[int(pid)] = int(ppid), int(pgid), stat[0], seconds(cpu)
    kids = {}
    for pid, r in rows.items():
        kids.setdefault(r[0], []).append(pid)
    found, todo = set(), [root]
    while todo:
        for k in kids.get(todo.pop(), []):
            if k != os.getpid():
                found.add(k)
                todo.append(k)
    groups = {rows[p][1] for p in found} | set(known)
    found |= {p for p, r in rows.items() if r[0] == 1 and r[1] in groups and p not in (root, os.getpid())}
    return {p: (rows[p][2], rows[p][3]) for p in found if rows[p][2] != "Z"}, groups


def send(pids, sig):
    for p in pids:
        try:
            os.kill(p, sig)
        except (ProcessLookupError, PermissionError):
            pass


def watch(root, log, alive):
    end = []
    for s in (signal.SIGINT, signal.SIGTERM):
        signal.signal(s, lambda *_: end.append(1))
    groups = set()
    while alive() and not end:
        if not held():
            time.sleep(0.5)
            continue
        began, first, used, late = time.time(), None, {}, 0
        try:
            while held() and alive() and not end:
                now, groups = below(root, groups)
                run = [p for p, (state, _) in now.items() if state != "T"]
                send(run, signal.SIGSTOP)
                if run:
                    late += first is not None
                    time.sleep(0.05)
                    continue
                first = first or (time.time(), {p: c for p, (_, c) in now.items()})
                used = {p: c - first[1].get(p, 0.0) for p, (_, c) in now.items()}
                time.sleep(1)
        finally:
            send(below(root, groups)[0], signal.SIGCONT)
        if log:
            with open(log, "a") as fh:
                fh.write(json.dumps({"began": began, "stopped_after": round(first[0] - began, 2) if first else None, "seconds": round(time.time() - began, 1),
                                     "processes": len(used), "started_late": late, "cpu_seconds": round(sum(used.values()), 2)}) + "\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", type=int)
    ap.add_argument("--log")
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    if a.root:
        def alive():
            try:
                os.kill(a.root, 0)
                return True
            except ProcessLookupError:
                return False
        return watch(a.root, a.log, alive)
    p = subprocess.Popen(a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd, start_new_session=True)
    watch(os.getpid(), a.log, lambda: p.poll() is None)
    if p.poll() is None:  # this process was asked to end
        os.killpg(p.pid, signal.SIGTERM)
    sys.exit(p.wait())


if __name__ == "__main__":
    main()
