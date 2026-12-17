#!/usr/bin/env python3
"""Compare Fledge with Rust, C, C++ and hand-written assembly.

Every program computes the same answer; the script stops if any output differs.
Usage: bench/run.py [runs]      (needs rustc, clang, clang++, nasm)
"""
import json, os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.join(HERE, "..", "target", "release", "fledge")
RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 7
TMP = tempfile.mkdtemp()
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz"]

def cmds(src, out):
    """language -> list of commands that build src.<ext> into out"""
    return {
        "asm": [["nasm", "-f", "elf64", src + ".asm", "-o", out + ".o"], ["cc", out + ".o", "-o", out]],
        "c": [["clang", "-O3", src + ".c", "-o", out, "-lm"]],
        "c++": [["clang++", "-O3", src + ".cpp", "-o", out]],
        "rust": [["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", src + ".rs", "-o", out]],
        "fledge --release": [[FLEDGE, "build", "--release", src + ".fledge", "-o", out]],
        "fledge": [[FLEDGE, "build", src + ".fledge", "-o", out]],
    }

def sh(c):
    t = time.perf_counter()
    r = subprocess.run(c, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return time.perf_counter() - t, r.stdout.strip()

def table(title, rows, cols, unit):
    print(f"\n### {title}\n\n| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        print(f"| {name} | " + " | ".join(f"{vals[c] * unit:.3g}" if c in vals else "–" for c in cols) + " |")

runtime = []
for b in BENCH:
    exe, outs, times = {}, {}, {}
    for lang, cs in cmds(os.path.join(HERE, b, b), "").items():
        exe[lang] = os.path.join(TMP, b + lang.replace(" ", ""))
        for c in cmds(os.path.join(HERE, b, b), exe[lang])[lang]:
            sh(c)
    for _ in range(RUNS):            # interleaved, so slow moments hit everyone
        for lang, x in exe.items():
            t, o = sh([x])
            times.setdefault(lang, []).append(t)
            outs[lang] = o
    if len(set(outs.values())) != 1:
        sys.exit(f"{b}: outputs differ: {outs}")
    runtime.append((b, {k: statistics.median(v) for k, v in times.items()}))
table(f"Run time, seconds (median of {RUNS})", runtime, list(runtime[0][1]), 1)

# compile time on a generated program: N small functions with loops and branches
def big(n):
    def gen(sig, arg, let, var, semi, loop, main):
        o = []
        for i in range(n):
            call = f"f{i-1}(x - 1)" if i else "x"
            o.append(sig.format(i) + f""" {{
    {let} a = x * {i % 13 + 2} + {i}{semi}
    {var} s = 0{semi}
    {loop} {{
        if (k + a) % 3 == 0 {{
            s += k * {i % 7 + 1}{semi}
        }} else {{
            s -= a{semi}
        }}
    }}
    if s > x {{
        return s - {call}{semi}
    }}
    return s + a{semi}
}}""")
        return "\n\n".join(o) + "\n\n" + main
    last = n - 1
    c = gen("static int32_t f{}(int32_t x)", "", "int32_t", "int32_t", ";", "for (int32_t k = 0; k < 10; k++)", "")
    c = c.replace("if (k + a) % 3 == 0 {", "if ((k + a) % 3 == 0) {").replace("if s > x {", "if (s > x) {")
    return {
        "fledge": gen("fn f{}(x: int) -> int", "", "let", "var", "", "for k in 0..10", f"fn main() {{\n    print(f{last}(5))\n}}\n"),
        "rs": gen("fn f{}(x: i32) -> i32", "", "let", "let mut", ";", "for k in 0..10i32", f"fn main() {{\n    println!(\"{{}}\", f{last}(5));\n}}\n"),
        "c": "#include <stdint.h>\n#include <stdio.h>\n" + c + f"int main(void) {{ printf(\"%lld\\n\", (long long)f{last}(5)); }}\n",
        "cpp": "#include <cstdint>\n#include <iostream>\n" + c + f"int main() {{ std::cout << f{last}(5) << \"\\n\"; }}\n",
    }

N = 2000
src, out = os.path.join(TMP, "big"), os.path.join(TMP, "bigout")
texts = big(N)
for ext, t in texts.items():
    open(f"{src}.{ext}", "w").write(t)
lines = texts["fledge"].count("\n")
R = ["rustc", "--edition=2021"]
modes = {
    "check only": {"fledge": [FLEDGE, "check", src + ".fledge"], "rust": R + ["--emit=metadata", src + ".rs", "-o", out + ".rmeta"],
                   "c": ["clang", "-fsyntax-only", src + ".c"], "c++": ["clang++", "-fsyntax-only", src + ".cpp"]},
    "debug build": {"fledge": [FLEDGE, "build", src + ".fledge", "-o", out + "t"], "rust": R + [src + ".rs", "-o", out + "r"],
                    "c": ["clang", "-O0", src + ".c", "-o", out + "c"], "c++": ["clang++", "-O0", src + ".cpp", "-o", out + "p"]},
    "optimised build": {"fledge": [FLEDGE, "build", "--release", src + ".fledge", "-o", out + "t"], "rust": R + ["-Copt-level=3", src + ".rs", "-o", out + "r"],
                        "c": ["clang", "-O3", src + ".c", "-o", out + "c"], "c++": ["clang++", "-O3", src + ".cpp", "-o", out + "p"]},
    "compile in memory and run": {"fledge": [FLEDGE, "run", src + ".fledge"]},
}
rows = []
for m, ls in modes.items():
    rows.append((m, {l: statistics.median(sh(c)[0] for _ in range(RUNS)) for l, c in ls.items()}))
    if "build" in m:
        o = {sh([out + x])[1] for x in "trcp"}
        if len(o) != 1:
            sys.exit(f"big program: outputs differ: {o}")
table(f"Compile time, milliseconds ({N} functions, {lines} lines of Fledge, median of {RUNS})", rows, ["fledge", "rust", "c", "c++"], 1000)
