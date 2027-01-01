"""hot.py FLEDGE GB RUNS: a small program that holds GB of memory and is edited while it runs."""
import subprocess, sys, tempfile, os, time
fledge, gb, runs = sys.argv[1], float(sys.argv[2]), int(sys.argv[3])
def src(k):
    fs = "".join(f'fn f{i}(n: int) -> str {{\n\tif n>{k} {{\n\t\treturn "large {i} {k}"\n\t}}\n\treturn "small {i} "+str(n)\n}}\n' for i in range(20))
    return "use time\n" + fs + "fn step(n: int) -> int {\n\tvar s = 0\n" + "".join(f"\ts += len(f{i}(n))\n" for i in range(20)) + "\treturn s\n}\n" + f"""fn main() {{
	let keep: [[int]] = []
	for i in 0..{int(gb*64)} {{
		push(keep, array(4000000, i))
	}}
	let cold = freeze([1, 2, 3])
	var s = 0
	while true {{
		s += step(cold[0])
		time.sleep(5)
		if len(keep)<0 {{
			print(s)
		}}
	}}
}}
"""
for run in range(runs):
    d = tempfile.mkdtemp(); f = d + "/p.fdg"; open(f, "w").write(src(0))
    log = open(d + "/log", "w+")
    p = subprocess.Popen([fledge, "run", "--hot", f], stdout=log, stderr=log)
    time.sleep(6 + gb * 2); n = 0
    for k in range(1, 61):
        t = d + "/t"; open(t, "w").write(src(k)); os.replace(t, f); time.sleep(.5)
        if p.poll() is not None: break
        n += 1
    rc = p.poll(); p.kill(); p.wait(); log.seek(0); text = log.read()
    print(f"hot {gb} GB run {run}: {n} edits, ended {rc}, reloads {text.count(chr(34)+'ms'+chr(34))}", "PANIC" if "panick" in text else "", text[text.find("panick")-60:][:300] if "panick" in text else text[-160:].replace("\n", " "), flush=True)
