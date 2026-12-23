#!/usr/bin/env python3
"""A long run must keep its memory level: builds tests/soak/service.fdg with --release, lets it work and samples its
memory. The last part of the run may need only a little more than an early part, taken after the warm-up.

Usage: python3 tests/soak.py [FLEDGE] [--seconds 3600] [--out FILE]
  --out  the samples as CSV: seconds, bytes
A leak of 100 bytes per round shows after about ten minutes; the run before a release takes 8 hours (28800)."""
import argparse, ctypes, os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOM = 4 << 20  # bytes and share of the early memory by which the end may be larger
SHARE = 0.05


def memory(pid):
    """bytes of a process: on macOS its footprint, which also counts what the system has packed"""
    if sys.platform == "darwin":
        r = (ctypes.c_uint64 * 64)()
        return r[9] if ctypes.CDLL(None).proc_pid_rusage(pid, 4, r) == 0 else 0  # after a uuid of 16 bytes: ri_phys_footprint
    with open(f"/proc/{pid}/smaps_rollup") as f:
        return next(int(x.split()[1]) * 1024 for x in f if x.startswith("Pss:"))


def verdict(samples, seconds):
    """samples of (second, bytes) -> (early, late, bytes per hour)"""
    part = lambda a, b: [m for t, m in samples if a * seconds <= t < b * seconds]
    early, late = statistics.median(part(0.2, 0.35)), statistics.median(part(0.85, 1.0))
    return early, late, (late - early) / (0.65 * seconds) * 3600


def main():
    a = argparse.ArgumentParser()
    a.add_argument("fledge", nargs="?", default=os.path.join(HERE, "..", "target", "release", "fledge"))
    a.add_argument("--seconds", type=int, default=3600)
    a.add_argument("--out")
    o = a.parse_args()
    if o.seconds < 20:
        a.error("--seconds must be 20 or more")
    env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL")}
    with tempfile.TemporaryDirectory() as d:
        exe = os.path.join(d, "service")
        subprocess.run([os.path.realpath(o.fledge), "build", "--release", os.path.join(HERE, "soak", "service.fdg"), "-o", exe], check=True)
        with open(os.path.join(d, "log"), "w+") as log:
            p = subprocess.Popen([exe, str(o.seconds)], stdout=log, stderr=subprocess.STDOUT, env=dict(env, TMPDIR=d))
            samples, start, step = [], time.monotonic(), max(0.2, o.seconds / 2000)
            try:
                while p.poll() is None:
                    t = time.monotonic() - start
                    if t > o.seconds + 120:
                        sys.exit("FAIL soak: the program did not end")
                    if m := memory(p.pid):
                        samples.append((t, m))
                    time.sleep(step)
            finally:
                if p.poll() is None:
                    p.kill()
                    p.wait()
            log.seek(0)
            text = log.read()
    if o.out:
        with open(o.out, "w") as f:
            f.writelines(f"{t:.1f},{m}\n" for t, m in samples)
    if p.returncode != 0 or "done" not in text:
        sys.exit(f"FAIL soak: exit {p.returncode}: {text[-1500:]}")
    early, late, rate = verdict(samples, o.seconds)
    print(f"soak: {text.split()[-1]} rounds in {o.seconds} s, {early / 1e6:.1f} MB early, {late / 1e6:.1f} MB at the end, {rate / 1e6:+.2f} MB per hour")
    if late > early + max(ROOM, SHARE * early):
        sys.exit("FAIL soak: the memory grows")


if __name__ == "__main__":
    main()
