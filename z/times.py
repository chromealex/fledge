"""Best and middle user time of two builds, in turns. times.py NAME OLD NEW ARGS"""
import os, statistics, subprocess, sys, time
name, old, new, args = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
def once(p):
    a = os.times().children_user; t = time.time()
    r = subprocess.run(["./" + p] + args, capture_output=True, timeout=120)
    return os.times().children_user - a, r.returncode, r.stdout
t = {old: [], new: []}; first = once(old); n = max(5, min(25, int(12 / max(first[0], .02))))
try:
    for i in range(n):
        for p in ((old, new) if i % 2 else (new, old)): t[p].append(once(p)[0])
    a, b = t[old], t[new]
    print(f"TIME {name}: exit {first[1]}, best {min(a):.3f} {min(b):.3f} ({(min(b)/max(min(a),1e-9)-1)*100:+.1f} %), middle {statistics.median(a):.3f} {statistics.median(b):.3f} ({(statistics.median(b)/max(statistics.median(a),1e-9)-1)*100:+.1f} %), {n} runs")
except Exception as e: print("TIME", name, "failed", str(e)[:100])
