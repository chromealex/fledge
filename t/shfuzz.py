#!/usr/bin/env python3
"""Random int, u32 and long expressions with large numbers in a compute shader: the CPU (run, --interpret) and Metal must agree.
usage: shfuzz.py COUNT SEED RUNNER GPUPY fledge...   Each program has many small statements, so one refusal costs one statement:
statements are checked one by one first."""
import random, subprocess, sys, os, tempfile, re
from concurrent.futures import ThreadPoolExecutor
count, seed, runner, gpupy, names = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5:]
XS = [7, -7, 0, -1, -1000, 268435455, -2147483648, 65536]
LS = [5, -5, 9223372036854775807, -9223372036854775808, 9000000000, -4294967296, 1311768467463790320, -1]
US = [0, 1, 4294967295, 2147483648, 77, 4294967294, 3000000019, 9]
CON = {"NONE": 4294967295, "PRIME": 3000000019, "SMALL": 12, "LIMIT": 9000000000, "MASK": "8*8", "TWICE": "PRIME*2", "LESS": "NONE-5", "GB": "1024*1024*1024", "NEG": "-7*3", "HALF": "LIMIT/9"}
def num(r): return r.choice(["1", "3", "5", "7", "31", "255", "65535", "NONE", "PRIME", "SMALL", "2654435761", "2246822507", "4294967295", "2147483648", "3000000000", "-1", "-5", "MASK", "MASK", "LESS", "GB", "NEG", "HALF"] + (["LIMIT", "9000000000", "TWICE"] if r.random() < .15 else []))
def ex(r, d, loc):
    if d == 0 or r.random() < .15:
        return r.choice(["k", "u", "k", "u", "j", num(r), num(r)] + loc + (["w", "w"] if getattr(r, "long", False) else []))
    k = r.random(); a = ex(r, d-1, loc); b = ex(r, d-1, loc)
    if k < .55: return f"({a}{r.choice(['+', '-', '*', '*', '^', '&', '|'])}{b})"
    if k < .75: return f"({a}{r.choice(['>>', '<<', '>>'])}{r.choice(['3', '15', '13', '1', 'SMALL', '(j&15)'])})"
    if k < .83: return f"{r.choice(['min', 'max'])}({a}, {b})"
    if k < .845: return f"abs({a})"
    if k < .86: return f"clamp({a}, {num(r)}, {num(r)})"
    if k < .87: return f"select({a}, {b}, k<u32(3))" if r.random() < .3 else f"select({a}, {b}, i>3)"
    if k < .88: return f"(i>2 ? {a} : {b})"
    if k < .895: return f"(-{a})"
    if k < .9: return f"u32({a})"
    if k < .92: return f"(~{a})"
    if k < .96: return f"({a}{r.choice(['/', '%'])}{r.choice(['7', 'PRIME', '255'])})"
    return f"u32({a}{r.choice(['<', '>=', '==', '!='])}{b})"
def stmt(r, n):
    if r.random() < .08: return f"\tfs[i*8+{n}] = float({ex(r, r.randint(1, 2), [])})\n"
    r.long = r.random() < .4
    t = "sums" if r.long else r.choice(["out", "out", "out", "sums", "ins"]); at = f"{t}[i*8+{n}]"
    if r.random() < .35:  # a hash with a variable
        a = ex(r, 1, []); l = [f"var h = {a}"]
        for _ in range(r.randint(1, 3)): l.append(r.choice([f"h ^= h>>{r.choice([13, 15, 16])}", f"h *= {num(r)}", f"h += {ex(r, 1, [])}", f"h = {ex(r, 2, ['h', 'h'])}"]))
        return "\tif i>=0 {\n" + "".join(f"\t\t{x}\n" for x in l) + f"\t\t{at} = h\n\t}}\n"
    if r.random() < .25: return "\tif i>=0 {\n" + f"\t\tlet z = {ex(r, 1, [])}\n\t\t{at} = {ex(r, r.randint(1, 2), ['z', 'z', 'z'])}\n\t}}\n"
    return f"\t{at} = {ex(r, r.randint(1, 3), [])}\n"
def prog(body):
    c = "".join(f"const {k} = {v}\n" for k, v in CON.items())
    return c + "@compute(1)\nfn go(@builtin(global_invocation_id) id: uvec3, xs: [int], us: [u32], out: [u32], sums: [long], ins: [int], fs: [float], ls: [long]) {\n\tlet i = int(id.x)\n\tlet k = xs[i]\n\tlet u = us[i]\n\tlet w = ls[i]\n\tlet j = i*3\n" + body + "}\nfn main() {\n\tlet xs = [" + ", ".join(map(str, XS)) + "]\n\tlet us: [u32] = [" + ", ".join(map(str, US)) + "]\n\tlet ls: [long] = [" + ", ".join("long("+str(x)+")" if x != -2**63 else "long(-9223372036854775807)-1" for x in LS) + "]\n\tlet out: [u32] = array(64, 0)\n\tlet sums: [long] = array(64, 0)\n\tlet ins: [int] = array(64, 0)\n\tlet fs: [float] = array(64, 0.0)\n\tfor i in 0..8 { go(uvec3(u32(i), 0, 0), xs, us, out, sums, ins, fs, ls) }\n\tfor x in out { print(x) }\n\tfor x in sums { print(x) }\n\tfor x in ins { print(x) }\n\tfor x in fs { print(x) }\n}\n"
GPU = "compute go 8 1 1\nbuf xs i32 " + " ".join(map(str, XS)) + "\nbuf us u32 " + " ".join(map(str, US)) + "\nbuf out u32 zeros 64\nbuf sums i64 zeros 64\nbuf ins i32 zeros 64\nbuf fs f32 zeros 64\nbuf ls i64 " + " ".join(map(str, LS)) + "\ncompare out tol=0\ncompare sums tol=0\ncompare ins tol=0\ncompare fs tol=0.000001\n"
root = tempfile.mkdtemp()
def go(c, t=60):
    try: p = subprocess.run(c, capture_output=True, text=True, timeout=t); return p.returncode, p.stdout + p.stderr
    except subprocess.TimeoutExpired: return 99, "slow"
def one(a):
    n, name = a; r = random.Random(n); d = tempfile.mkdtemp(dir=root); f = d + "/p.fdg"; res = []
    for q in range(8):
        s = stmt(r, q); open(f, "w").write(prog(s)); open(d + "/p.gpu", "w").write(GPU)
        rc, o = go([name, "check", f])
        if rc: res.append(("refused" if '"code"' in o and "internal" not in o and "panick" not in o else "BROKEN", n, s, o)); continue
        a, b = go([name, "run", f]), go([name, "run", "--interpret", f])
        if a != b: res.append(("MODES", n, s, a[1][:200] + b[1][:200])); continue
        if a[0]: res.append(("STOPS", n, s, a[1])); continue
        w = tempfile.mkdtemp(dir=d); rc, o = go([sys.executable, gpupy, name, runner, f, w])
        res.append(("ok" if rc == 0 and o.count("agree on") == 4 else "NOTRUN" if rc == 0 else "DIFFER" if "differ" in o else "GPUFAIL", n, s, o))
    return res
for name in names:
    c = {}; ex_ = {}
    with ThreadPoolExecutor(8) as e:
        for rs in e.map(one, [(seed+i, name) for i in range(count)]):
            for k, n, s, o in rs:
                c[k] = c.get(k, 0)+1
                if k not in ("ok",): ex_.setdefault(k, []).append((len(s), n, s, o))
    print("####", name.split("/")[-2 if "/new/" in name else -3], c)
    for k, l in ex_.items():
        for _, n, s, o in sorted(l)[:2 if k == "refused" else 5]: print(k, n, s.strip().replace("\n", ";").replace("\t", ""), "|", re.sub(r"\s+", " ", o)[-230:])
