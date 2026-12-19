#!/usr/bin/env python3
"""Programs that run for hours must not need more and more memory: a server (http, websocket, SQLite), a game with levels
and frames, the same game with one level that never ends, and tasks with channels (the .fdg files beside this one), as
release builds, with `run` and with `run --interpret`.

    tests/leak/leak.py FLEDGE OUT [--minutes 240] [--warm 10] [--every 60] [--only server,game,endless,tasks]
                       [--modes release,run,interpret]
    tools/difffuzz/quiet.py -- python3 tests/leak/leak.py ...     on a Mac with benchmarks: stopped while one runs

All run side by side, each mostly asleep. Every `--every` seconds OUT/PROGRAM-MODE.csv gets a line: seconds, KB of memory,
rounds done. Memory is the physical footprint on macOS, RssAnon on Linux, the private bytes on Windows. Time in which
this process was stopped does not count.
It fails when a program ends, stands still, or keeps growing after the first `--warm` minutes. Growing is: of the six equal
parts of the time after that, the least memory of each is clearly above that of the part before in at least four of five steps
(by a third of an even share of the growth), and from the first part to the last it is more than 1 MB and 3 %. The least of a part leaves out single peaks; caches
that fill once are no steady growth."""
import argparse, ctypes, os, re, subprocess, sys, tempfile, time
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent.parent / "tools/difffuzz"))
import clock  # noqa: E402

PARTS = 6


def memory(pid):
    """KB of memory that the process has for itself; None when it is gone."""
    if sys.platform == "darwin":
        info = (ctypes.c_uint64 * 64)()  # struct rusage_info_v2: 16 bytes of uuid, then 8-byte numbers
        if ctypes.CDLL(None).proc_pid_rusage(pid, 2, ctypes.byref(info)):
            return None
        return info[9] // 1024  # ri_phys_footprint
    if sys.platform == "win32":
        r = subprocess.run(["powershell", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).PrivateMemorySize64"], capture_output=True, text=True)
        return int(r.stdout) // 1024 if r.stdout.strip() else None
    try:
        m = re.search(r"RssAnon:\s+(\d+)", Path(f"/proc/{pid}/status").read_text())
    except OSError:
        return None
    return int(m[1]) if m else None


def grows(kb):
    """Why this series of samples is a leak, or None."""
    n = len(kb) // PARTS
    if n < 1:
        return None
    low = [min(kb[i * n:(i + 1) * n]) for i in range(PARTS)]
    more = low[-1] - low[0]
    up = sum(b - a > 0.3 * more / (PARTS - 1) for a, b in zip(low, low[1:]))
    if up >= PARTS - 2 and more > 1024 and more > low[0] * 0.03:
        return f"memory keeps growing: {low} KB"
    return None


class Run:
    def __init__(self, fledge, out, name, mode):
        self.name, self.kb, self.why, self.rounds = f"{name}-{mode}", [], None, 0
        self.dir = tempfile.TemporaryDirectory(prefix="fledge-leak-")
        src = str(here / f"{name}.fdg")
        if mode == "release":
            exe = os.path.join(self.dir.name, name + (".exe" if os.name == "nt" else ""))
            subprocess.run([fledge, "build", "--release", "-o", exe, src], check=True, stdout=subprocess.DEVNULL)
            cmd = [exe]
        else:
            cmd = [fledge, "run", *(["--interpret"] if mode == "interpret" else []), src]
        env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL")}
        self.log = open(out / f"{self.name}.log", "w+b")
        self.csv = open(out / f"{self.name}.csv", "w", buffering=1)
        self.csv.write("seconds,kb,rounds\n")
        self.p = subprocess.Popen([*cmd, os.path.join(self.dir.name, "items.db")], stdout=self.log, stderr=subprocess.STDOUT, env=env)

    def sample(self, warm):
        if self.why:
            return
        kb = memory(self.p.pid)
        if self.p.poll() is not None or kb is None:
            self.log.seek(0)
            self.why = f"ended with {self.p.wait()}: {self.log.read()[-500:].decode(errors='replace')}"
            return
        with open(self.log.name, "rb") as f:
            f.seek(max(0, os.path.getsize(self.log.name) - 200))
            n = re.findall(rb"(\d+)\r?$", f.read(), re.M)
        self.rounds = int(n[-1]) if n else 0
        self.csv.write(f"{clock.active():.0f},{kb},{self.rounds}\n")
        if warm:
            self.kb.append(kb)
            self.seen = getattr(self, "seen", []) + [self.rounds]

    def end(self, hours=True):
        if not self.why and self.p.poll() is None:
            self.p.kill()
        self.p.wait()
        self.csv.close()
        self.log.close()
        self.dir.cleanup()
        if not self.why and not self.kb:
            self.why = "no samples after the warm-up"
        if not self.why and hours and self.seen[-1] <= self.seen[len(self.seen) // 2]:
            self.why = f"it stands still at round {self.rounds}"
        return self.why or (grows(self.kb) if hours else None)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("fledge")
    a.add_argument("out")
    a.add_argument("--minutes", type=float, default=240)
    a.add_argument("--warm", type=float, default=10)
    a.add_argument("--every", type=float, default=60)
    a.add_argument("--only", default="server,game,endless,tasks")
    a.add_argument("--modes", default="release,run,interpret")
    a.add_argument("--start", action="store_true", help="only see that each program works for some seconds")
    o = a.parse_args()
    if o.start:
        o.minutes, o.warm, o.every = 0.2, 0.0, 1.0
    elif (o.minutes - o.warm) * 60 < 2 * PARTS * o.every:
        a.error(f"after the warm-up there must be time for {2 * PARTS} samples")
    out = Path(o.out)
    out.mkdir(parents=True, exist_ok=True)
    fledge = os.path.abspath(o.fledge)
    runs = []
    try:
        for name in o.only.split(","):
            for mode in o.modes.split(","):
                if name == "server" and mode == "interpret":
                    continue  # the interpreter cannot give a handler to the server
                runs.append(Run(fledge, out, name, mode))
        clock.start()
        at = o.every
        while clock.active() < o.minutes * 60 and not all(r.why for r in runs):
            time.sleep(0.2)
            if clock.active() >= at:
                at += o.every
                for r in runs:
                    r.sample(clock.active() >= o.warm * 60)
    finally:
        bad = 0
        for r in runs:
            why = r.end(not o.start)
            bad += why is not None
            print(f"{'FAIL' if why else 'ok  '} {r.name}: {r.rounds} rounds, {min(r.kb, default=0)} to {max(r.kb, default=0)} KB after the warm-up{': ' + why if why else ''}", flush=True)
    sys.exit(bad != 0)


if __name__ == "__main__":
    main()
