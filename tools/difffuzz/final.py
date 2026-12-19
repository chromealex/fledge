#!/usr/bin/env python3
"""The fuzzing that decides about a release: 24 active hours on every core, on one frozen commit, with nothing new.

    final.py prepare --commit HASH [--out findings/final]     build the commit (about 10 minutes), check the machine
    final.py run [--out findings/final] [--hours 24]          start; ends by itself, on a quiet Mac after about 27 hours
    final.py status [--out findings/final]                    active hours and findings so far, also after the end

16 cores: 9 for programs (each 4th also under ASan, UBSan and in the VM of a compiler with ASan, each 4th with
threads also under ThreadSanitizer), 1 for aliases in parallel code (racefuzz.py), 1 each for decoders, front end,
`fledge lsp` and edits of running programs (hotfuzz.py), and 2 that reduce and replay findings, so that the others go on. Only time in which a fuzzer really ran
counts (clock.py), for each of the 14 until it has its hours. A process that dies is started again with what is left.
Every minute OUT/watch.jsonl gets the memory and the disk; below 6 GB (internal disk) or 10 GB (where OUT is) the run
stops. Benchmarks of the shared job slots stop the fuzzers (quiet.py; OUT/pauses.jsonl) and make the run longer; other
heavy work should not run meanwhile.
"""
import argparse
import glob
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import time

import quiet

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PROGRAMS, REDUCERS = 9, 2
KINDS = ["race", "dec", "front", "lsp", "hot"]
TOOL = {"race": "racefuzz.py", "dec": "decfuzz.py", "front": "parsefuzz.py", "lsp": "lspfuzz.py", "hot": "hotfuzz.py"}
WHAT = {"diff": "programs", "race": "aliases in parallel code", "dec": "decoder inputs", "front": "front-end inputs", "lsp": "lsp sessions", "hot": "edits of running programs"}


def out_of(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True, cwd=ROOT).stdout.strip()


def sha(path):
    with open(path, "rb") as fh:
        return hashlib.sha256(fh.read()).hexdigest()


def free_gb(path):
    return shutil.disk_usage(path).free / 1e9


def asan_build(src, target, to):
    """The compiler of src with ASan in its C code (runtime.c, vm.c, std). Only on macOS arm64 so far."""
    if sys.platform != "darwin":
        return
    rt = out_of("clang", "-print-file-name=libclang_rt.asan_osx_dynamic.dylib")
    # --target keeps the flags from proc macros
    env = dict(os.environ, CFLAGS_aarch64_apple_darwin="-fsanitize=address -fno-omit-frame-pointer",
               CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS=f"-Clink-arg={rt} -Clink-arg=-Wl,-rpath,{os.path.dirname(rt)}")
    subprocess.run(["cargo", "build", "--release", "--target", "aarch64-apple-darwin", "--bin", "fledge", "--target-dir", target], check=True, cwd=src, env=env)
    shutil.copy(os.path.join(target, "aarch64-apple-darwin/release/fledge"), to)


def prepare(a):
    if out_of("git", "status", "--porcelain", "--untracked-files=no"):
        sys.exit("final: this worktree has changes; use a clean one at the frozen commit")
    head = out_of("git", "rev-parse", "HEAD")
    if head != out_of("git", "rev-parse", a.commit + "^{commit}"):
        sys.exit(f"final: HEAD is {head[:8]}, not {a.commit}: git checkout --detach {a.commit}")
    os.makedirs(a.out, exist_ok=True)
    if os.path.exists(os.path.join(a.out, "started")):
        sys.exit(f"final: {a.out} holds a run already; give another --out")
    for d, gb in (("/", 20), (a.out, 40)):
        if free_gb(d) < gb:
            sys.exit(f"final: only {free_gb(d):.0f} GB free on the disk of {d}; have {gb}")
    subprocess.run(["cargo", "build", "--release"], check=True, cwd=ROOT)
    shutil.copy(os.path.join(ROOT, "target/release/fledge"), os.path.join(a.out, "fledge"))
    asan_build(ROOT, os.path.join(ROOT, "target", "asan"), os.path.join(a.out, "fledge-asan"))
    meta = {"commit": head, "fledge": sha(os.path.join(a.out, "fledge")), "clang": out_of("clang", "--version").split("\n")[0],
            "os": out_of("uname", "-a"), "cores": os.cpu_count()}
    with open(os.path.join(a.out, "meta.json"), "w") as fh:
        json.dump(meta, fh, indent=1)
    print(f"ready: {head[:8]} in {a.out}. Start: caffeinate -is python3 tools/difffuzz/final.py run --out {a.out}")


def active(d):
    """Active seconds per worker, and all counters added up, of the stats in d."""
    last, path = {}, os.path.join(d, "stats.jsonl")
    for line in open(path) if os.path.exists(path) else []:
        try:
            s = json.loads(line)
        except ValueError:
            continue
        last[(s.get("worker", 0), s["start"])] = s
    total = {}
    for s in last.values():
        for k, v in s.items():
            if isinstance(v, (int, float)) and k not in ("worker", "start", "now"):
                total[k] = total.get(k, 0) + v
    return total


def counted(d, worker=None):
    """Inputs and active seconds so far in the stats of d, of one worker or of all."""
    last, path = {}, os.path.join(d, "stats.jsonl")
    for line in open(path) if os.path.exists(path) else []:
        try:
            s = json.loads(line)
        except ValueError:
            continue
        if worker is None or s.get("worker") == worker:
            last[(s.get("worker", 0), s["start"])] = s.get("programs", s.get("inputs", 0)), s["seconds"]
    return sum(v[0] for v in last.values()), sum(v[1] for v in last.values())


def new_findings(a):
    out = []
    for kind in ["diff"] + KINDS:
        root = os.path.join(a.out, kind)
        if kind == "diff":
            for d in glob.glob(os.path.join(root, "*", "findings", "*", "")) + glob.glob(os.path.join(root, "findings", "*", "")):
                r = os.path.join(d, "replay.txt")
                first = open(r).readline().strip() if os.path.exists(r) else "not replayed yet"
                out.append((os.path.getctime(os.path.join(d, "signature")), kind, d, first))
        else:
            for f in glob.glob(os.path.join(root, "findings", "*.txt")):
                out.append((os.path.getmtime(f), kind, f, ""))
    return sorted(out)


def status(a):
    meta = json.load(open(os.path.join(a.out, "meta.json")))
    started = os.path.join(a.out, "started")
    goal = float(open(started).read()) if os.path.exists(started) else a.hours
    print(f"commit {meta['commit']}, {goal:g} active hours on each of {PROGRAMS + len(KINDS)} cores wanted")
    whole = os.path.exists(started)
    for kind in ["diff"] + KINDS:
        n = PROGRAMS if kind == "diff" else 1
        t = active(os.path.join(a.out, kind))
        h = t.get("seconds", 0) / 3600
        whole = whole and h >= n * goal * 0.999
        more = f" ({t.get('asan', 0)} ASan, {t.get('vmasan', 0)} VM with ASan, {t.get('tsan', 0)} TSan)" if kind == "diff" else ""
        print(f"{h:8.2f} of {n * goal:g} active core-hours  {t.get('programs', t.get('inputs', 0)):>12} {WHAT[kind]}{more}")
    f = new_findings(a)
    for t, kind, path, note in f:
        print(f"FINDING {time.strftime('%d %b %H:%M', time.localtime(t))} {kind} {path} {note}")
    errors = [p for p in glob.glob(os.path.join(a.out, "*.log")) if "Traceback" in open(p, errors="replace").read()]
    for p in errors:
        print(f"HARNESS ERROR in {p}")
    alarms = open(os.path.join(a.out, "alarms")).read().splitlines() if os.path.exists(os.path.join(a.out, "alarms")) else []
    for line in alarms:
        print(line)
    ok = whole and not f and not errors and not alarms
    print("PASSED: all hours, nothing found" if ok else f"not passed: {'all hours done' if whole else 'hours missing'}, {len(f)} findings to look at, {len(errors)} harness errors, {len(alarms)} alarms")
    return 0 if ok else 1


def run(a):
    meta = json.load(open(os.path.join(a.out, "meta.json")))
    fledge, asan = os.path.join(a.out, "fledge"), os.path.join(a.out, "fledge-asan")
    if sha(fledge) != meta["fledge"]:
        sys.exit("final: the compiler is not the one that was prepared")
    started = os.path.join(a.out, "started")
    if os.path.exists(started):
        a.hours = float(open(started).read())  # goes on after a stop
    with open(started, "w") as fh:
        fh.write(str(a.hours))
    ended = os.path.join(a.out, "diff", "ended")
    if os.path.exists(ended):
        os.remove(ended)
    env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "ANTHROPIC_API_KEY", "OPENAI_API_KEY")}
    env["FLEDGE_CACHE"] = os.path.join(a.out, "cache")
    asan_args = ["--asan-fledge", asan] if os.path.exists(asan) else []
    seed = int(time.time())

    def start(name, args):
        with open(os.path.join(a.out, name + ".log"), "a") as log:
            return subprocess.Popen([sys.executable] + args, cwd=ROOT, env=env, stdout=log, stderr=log, start_new_session=True)

    def alarm(text):
        line = f"ALARM {time.strftime('%d %b %H:%M')}: {text}"
        print(line, flush=True)
        with open(os.path.join(a.out, "alarms"), "a") as fh:
            fh.write(line + "\n")

    def left(kind, n=1):
        return a.hours - active(os.path.join(a.out, kind)).get("seconds", 0) / 3600 / n

    def command(name):
        nonlocal seed
        seed += 1
        common = ["--fledge", fledge, "--seed"]
        if name == "diff":
            return [os.path.join(HERE, "run.py"), "--jobs", str(PROGRAMS), "--no-reduce", "--active", "--hours", str(left("diff", PROGRAMS)),
                    "--out", os.path.join(a.out, "diff")] + asan_args + common + [str(seed * 100000)]
        if name.startswith("reduce"):
            return [os.path.join(HERE, "run.py"), "--reduce-in", os.path.join(a.out, "diff"), "--out", os.path.join(a.out, "diff")] + asan_args + common + ["0"]
        return [os.path.join(HERE, TOOL[name]), "--active", "--hours", str(left(name)), "--out", os.path.join(a.out, name)] + common + [str(seed)]

    for k in ["diff"] + KINDS:
        os.makedirs(os.path.join(a.out, k), exist_ok=True)
    names = ["diff"] + KINDS
    procs = {n: start(n, command(n)) for n in names if left(n, PROGRAMS if n == "diff" else 1) > 0.002}
    reducers = {f"reduce{i}": start(f"reduce{i}", command(f"reduce{i}")) for i in range(REDUCERS)}
    pauser = start("quiet", [os.path.join(HERE, "quiet.py"), "--root", str(os.getpid()), "--log", os.path.join(a.out, "pauses.jsonl")])
    stop = []
    for s in (signal.SIGINT, signal.SIGTERM):
        signal.signal(s, lambda *_: stop.append("asked to stop"))
    last, moved, warned, turn = 0.0, {}, set(), time.time()
    while procs and not stop:
        time.sleep(2)
        if pauser.poll() is not None:
            alarm(f"quiet ended (exit {pauser.returncode}), starting again")
            time.sleep(5)
            pauser = start("quiet", pauser.args[1:])
        step, turn = time.time() - turn, time.time()
        # stopped for a benchmark: not a worker without progress. After a long step too: this process waited for its own
        # `ps`, which was stopped as well, or the machine slept
        if quiet.held() or step > 15:
            moved = {k: (c, t + step) for k, (c, t) in moved.items()}
        for n, p in list(procs.items()):
            if p.poll() is None:
                continue
            del procs[n]
            if left(n, PROGRAMS if n == "diff" else 1) > 0.002:
                alarm(f"{n} ended early (exit {p.returncode}), starting again")
                time.sleep(30)  # not a busy loop when it cannot start
                procs[n] = start(n, command(n))
        for n, p in list(reducers.items()):
            if p.poll() is not None:
                alarm(f"{n} ended (exit {p.returncode}), starting again")
                time.sleep(5)
                reducers[n] = start(n, command(n))
        if time.time() - last >= min(60, a.stall / 4):
            last = time.time()
            rows = [l.split(None, 2) for l in out_of("ps", "-axo", "rss=,pid=,command=").split("\n")]
            big = max((r for r in rows if len(r) == 3), key=lambda r: int(r[0]))
            w = {"now": last, "disk": round(free_gb("/"), 1), "disk_out": round(free_gb(a.out), 1), "load": os.getloadavg()[0],
                 "biggest_gb": round(int(big[0]) / 1048576, 1), "biggest": big[2][:120], "swap": out_of("sysctl", "-n", "vm.swapusage")}
            with open(os.path.join(a.out, "watch.jsonl"), "a") as fh:
                fh.write(json.dumps(w) + "\n")
            # every worker must get on: 20 minutes (--stall) of wall-clock time without one more input is an alarm, and fails the run
            for n in procs:
                for k in range(PROGRAMS if n == "diff" else 1):
                    c, ran = counted(os.path.join(a.out, n), k if n == "diff" else None)
                    if ran >= a.hours * 3600 * 0.999:
                        continue  # it has its hours and waits for the others
                    if moved.get((n, k), (None,))[0] != c:
                        moved[n, k] = c, last
                        warned.discard((n, k))
                    elif last - moved[n, k][1] > a.stall and (n, k) not in warned:
                        warned.add((n, k))
                        alarm(f"{n} worker {k} without progress for {a.stall:g} s ({c} inputs)")
            if w["disk"] < 6 or w["disk_out"] < 10:
                stop.append(f"disk nearly full: {w['disk']} and {w['disk_out']} GB free")
    if stop:
        print(f"stopped: {stop[0]}; `final.py run` goes on where it was", flush=True)
    else:
        with open(ended, "w"):
            pass
        while not stop and any(p.poll() is None for p in reducers.values()):  # the last reductions
            time.sleep(1)
    pauser.terminate()  # lets go on what it stopped
    pauser.wait()
    for p in list(procs.values()) + list(reducers.values()):
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGTERM)  # groups that this run made
    return status(a)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["prepare", "run", "status"])
    ap.add_argument("--commit", default="HEAD")
    ap.add_argument("--out", default=os.path.join(ROOT, "findings", "final"))
    ap.add_argument("--hours", type=float, default=24.0)
    ap.add_argument("--stall", type=float, default=1200, help="seconds without one more input after which a worker raises an alarm")
    a = ap.parse_args()
    a.out = os.path.abspath(a.out)
    sys.exit({"prepare": prepare, "run": run, "status": status}[a.what](a))


if __name__ == "__main__":
    main()
