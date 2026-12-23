#!/usr/bin/env python3
"""Differential fuzzer: runs random programs of gen.py in every mode and compares what they print.

    run.py [--jobs 4] [--hours 1] [--seed N] [--out DIR] [--fledge PATH] [--asan-every 4] [--no-reduce]
    run.py --one FILE           run one program in every mode and show the results

Modes: jit (`fledge run`), vm (`run --interpret`), tree (FLEDGE_TREE=1 `run --interpret`), fast (`fledge build`),
release (`build --release`), noasm (the release binary with FLEDGE_NO_ASM=1), asan (the C of the release build
compiled with AddressSanitizer and UBSan; every --asan-every program). Each must give the same standard output,
exit code and runtime error code and line. A difference, a crash of the compiler or a sanitizer report is a
finding: it is saved under OUT/findings/ and reduced to a small program (reduce.py).
Statistics go to OUT/stats.jsonl, one line per worker and minute.
"""
import argparse
import hashlib
import json
import random
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clock  # noqa: E402
import gen  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
TIMEOUT = 20
MODES = ["jit", "vm", "tree", "fast", "release", "noasm", "meta"]


def clean_env():
    env = dict(os.environ)
    for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "FLEDGE_TREE", "FLEDGE_NO_ASM"):
        env.pop(k, None)
    env["FLEDGE_CACHE"] = "off"
    return env


ENV = clean_env()


MAX_OUT = 4 << 20
SANITIZED = ("asan", "vmasan", "tsan")  # slower: that one of them has no time left is no difference
# use_sigaltstack=0: when a thread ends ASan unmaps its signal stack, but it is the one of runtime.c, from malloc
ASAN_OPTIONS = "detect_leaks=0:use_sigaltstack=0:abort_on_error=0:detect_stack_use_after_return=0"


def sh(cmd, env=None, timeout=None, cwd=None):
    """(exit code, stdout, stderr); exit code 'timeout' when it took too long, 'big' when it printed more than
    MAX_OUT bytes (a program can grow a text without end; faster modes print more of it in the time)."""
    timeout = timeout or TIMEOUT
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        p = subprocess.Popen(cmd, env=env or ENV, stdout=out, stderr=err, cwd=cwd)
        used, t0 = 0.0, time.time()  # used: without the time when the campaign was stopped, see clock.py
        rc = None
        while True:
            try:
                rc = p.wait(timeout=0.05 if used < 1 else 0.5)
                break
            except subprocess.TimeoutExpired:
                used, t0 = used + min(time.time() - t0, 2.0), time.time()
                if os.fstat(out.fileno()).st_size > MAX_OUT or os.fstat(err.fileno()).st_size > MAX_OUT:
                    rc = "big"
                elif used > timeout:
                    rc = "timeout"
                else:
                    continue
                p.kill()
                p.wait()
                break
        if os.fstat(out.fileno()).st_size > MAX_OUT:
            rc = "big"
        out.seek(0)
        err.seek(0)
        return rc, out.read(MAX_OUT), err.read(MAX_OUT)


def outcome(rc, out, err):
    """What a run did, in a form that must be the same in every mode."""
    if rc in ("timeout", "big"):
        return ("timeout",)
    code = line = None
    crash = fault = None
    for l in err.decode("utf-8", "replace").splitlines():
        if '"runtime_error"' in l:
            try:
                j = json.loads(l)["runtime_error"]
                code = j.get("code")
                # "at": "12", or "12:3"; "file" names another file than the main one
                at, name = str(j.get("at", j.get("line") or "")), j.get("file")
                line = int(at.split(":")[0]) if at else None
                if line is not None and name and os.path.basename(name) != "p.fdg":
                    line = f"{os.path.basename(name)}:{line}"
            except Exception:
                code = "unparsed"
        elif "FAULT-OUTSIDE-STACK" in l:
            fault = re.sub(r"0x[0-9a-f]+", "N", l.strip()[l.index("FAULT"):])
        elif "panicked at" in l or "AddressSanitizer" in l or "WARNING: ThreadSanitizer" in l or "SUMMARY: ThreadSanitizer" in l or "runtime error:" in l or "UndefinedBehaviorSanitizer" in l:
            crash = l.strip()[:300]
        elif l.startswith("fledge: ") and isinstance(rc, int) and rc in (-6, 134):  # a check in the runtime that aborts
            crash = l.strip()[:300]
    if fault and code != "FDG1029":  # a write into a frozen value is meant to fault
        crash = crash or fault
    if b"SELFCHECK failed" in out:  # the generator knew what is right: also when all modes are wrong alike
        crash = crash or "SELFCHECK failed"
    if code == "FDG1033":  # a bad memory access, which all modes may have alike
        crash = crash or "FDG1033 bad memory access"
    if crash or (isinstance(rc, int) and rc < 0):
        return ("crash", rc, crash)
    return (rc, out, code, line)


def same(a, b):
    return a == b


def fault_env():
    """ENV with faults.c loaded (macOS): it tells bad memory accesses from stack overflows, both FDG1009 otherwise."""
    if sys.platform != "darwin":
        return ENV
    with open(os.path.join(HERE, "faults.c"), "rb") as fh:
        lib = os.path.join(tempfile.gettempdir(), f"fledge-faults-{hashlib.sha1(fh.read()).hexdigest()[:12]}.dylib")
    if not os.path.exists(lib):
        tmp = f"{lib}.{os.getpid()}"
        subprocess.run(["clang", "-O1", "-dynamiclib", os.path.join(HERE, "faults.c"), "-o", tmp], check=True)
        os.rename(tmp, lib)
    return dict(ENV, DYLD_INSERT_LIBRARIES=lib)


class Runner:
    def __init__(self, fledge, work, asan_fledge=None):
        self.f = fledge
        self.asan_f = asan_fledge  # a compiler whose C (runtime, vm.c) has ASan, see campaign.sh
        self.w = work
        self.env = dict(fault_env(), TMPDIR=work)  # programs that were stopped leave their files here

    def run(self, src, modes, asan=False, tsan=False):
        """Outcome of each mode, or None if the program does not compile (a generator bug)."""
        p = write_files(src, self.w)
        rc, out, err = sh([self.f, "check", p])
        if rc != 0:
            if rc == 1 and b'"ok":false' in out:
                return None, out.decode("utf-8", "replace")
            return {"check": ("crash", rc, (out + err).decode("utf-8", "replace")[-600:])}, None
        modes = [m for m in MODES if m in modes]  # release builds what noasm runs
        # timers and servers call from C, which the interpreters cannot be called from
        calls = re.search(r"\b(jobs\.(after|every)|(http|websocket)\.start)\(", src)
        if calls:
            modes = [m for m in modes if m not in ("vm", "tree")]
        res = {}
        bf, br = os.path.join(self.w, "bf"), os.path.join(self.w, "br")
        for b in (bf, br):  # of the program before: never run it in place of one that did not build
            if os.path.exists(b):
                os.remove(b)

        def no_build(rc, out, err):
            return ("timeout",) if rc == "timeout" else ("build failed", (out + err)[-600:])
        for m in modes:
            if m == "jit":
                res[m] = outcome(*sh([self.f, "run", p], env=self.env))
            elif m == "vm":
                res[m] = outcome(*sh([self.f, "run", "--interpret", p], env=self.env))
            elif m == "tree":
                res[m] = outcome(*sh([self.f, "run", "--interpret", p], env=dict(self.env, FLEDGE_TREE="1")))
            elif m == "fast":
                rc, out, err = sh([self.f, "build", p, "-o", bf], timeout=60)
                res[m] = outcome(*sh([bf], env=self.env)) if rc == 0 else no_build(rc, out, err)
            elif m in ("release", "noasm"):
                if m == "release" or "release" not in modes:
                    rc, out, err = sh([self.f, "build", "--release", "--contracts=all", p, "-o", br], timeout=120)
                    built = rc == 0
                    if not built:
                        res[m] = no_build(rc, out, err)
                        continue
                if m == "release":
                    res[m] = outcome(*sh([br], env=self.env))
                elif not os.path.exists(br):
                    res[m] = res["release"]
                else:
                    res[m] = outcome(*sh([br], env=dict(self.env, FLEDGE_NO_ASM="1")))
        if "meta" in modes:
            # the same program with a file of GPU code that main touches: nothing may change (u32 items once
            # wrapped as on the GPU in every mode as soon as a program used vector types)
            d = os.path.join(self.w, "meta")
            os.makedirs(d, exist_ok=True)
            mp = write_files(meta(src), d)
            # and formatted: `fledge fmt` changes blanks only, so not what the program does
            with open(mp) as fh:
                plain = fh.read()
            rc, out, err = sh([self.f, "fmt", mp])
            with open(mp) as fh:
                moved = fh.read().count("\n") != plain.count("\n")
            if rc == 0 and moved:  # the lines of errors would be others
                write_files(meta(src), d)
            elif rc != 0:
                res["fmt"] = ("crash", rc, (out + err).decode("utf-8", "replace")[-300:])
            o = outcome(*sh([self.f, "run", mp], env=self.env))
            if len(o) == 4 and isinstance(o[3], int) and o[3] > 0:
                # meta() added a line at the top of the main file and one at the start of main
                mline = src.split("//// FILE ")[0].split("\n").index("fn main() {") + 1
                o = o[:3] + (o[3] - 1 if o[3] - 1 <= mline else o[3] - 2,)
            res["meta"] = o
        if asan:
            a = self.asan(p)
            if a is not None:
                res["asan"] = a
            if self.asan_f and not calls:
                o = outcome(*sh([self.asan_f, "run", "--interpret", p], env=dict(self.env, ASAN_OPTIONS=ASAN_OPTIONS), timeout=120))
                if o[0] != "timeout":
                    res["vmasan"] = o
        if tsan:
            o = self.asan(p, "thread")
            if o is not None:
                # at `_exit` ThreadSanitizer writes out the buffer of stdout, which the handler of a stack overflow has
                # already written by hand: the end of the output comes twice
                ref = res.get("jit")
                if ref and len(o) == len(ref) == 4 and o[2] == ref[2] == "FDG1009" and o[1].startswith(ref[1]) and ref[1].endswith(o[1][len(ref[1]):]):
                    o = (o[0], ref[1], *o[2:])
                res["tsan"] = o
        if re.search(r"\bparallel\b", src):
            # whether a line of `parallel { }` after the one that fails still ran (and printed) is a matter of
            # scheduling: with the same error at the same place, one output may be the start of the other
            ref = res.get("jit")
            for m, o in res.items():
                if ref and len(o) == len(ref) == 4 and o[2] and (o[0], o[2], o[3]) == (ref[0], ref[2], ref[3]) and (o[1].startswith(ref[1]) or ref[1].startswith(o[1])):
                    res[m] = ref
        return res, None

    def asan(self, p, sanitizer="address,undefined"):
        c, b = os.path.join(self.w, "a.c"), os.path.join(self.w, "ba")
        rc, out, err = sh([self.f, "build", "--release", "--contracts=all", "--emit-c", c, p, "-o", os.path.join(self.w, "bx")], timeout=120)
        if rc != 0:
            return None
        src = open(p).read()
        libs = []
        if "use crypto" in src:
            libs += ["-L/opt/homebrew/lib", "-lsodium"]
        rc, out, err = sh(["clang", "-O1", "-g", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w",
                           f"-fsanitize={sanitizer}", "-fno-sanitize-recover=all", "-fno-omit-frame-pointer",
                           c, "-o", b, "-lm", "-pthread"] + libs, timeout=300)
        if rc != 0:
            return None
        env = dict(self.env, ASAN_OPTIONS=ASAN_OPTIONS,
                   UBSAN_OPTIONS="print_stacktrace=1:halt_on_error=1", TSAN_OPTIONS="halt_on_error=1:abort_on_error=0")
        return outcome(*sh([b], env=env, timeout=120))


SHADE = """struct Pv {
	a: float
	n: int
}
@compute(64)
fn zz_kern(@builtin(global_invocation_id) id: uvec3, p: Pv, out: [float]) {
	let i = int(id.x)
	if i < p.n {
		out[i] = length(vec3(p.a, float(i), 1.0)) + dot(vec2(1.0), vec2(p.a))
	}
}
fn touch() -> int {
	let out: [float] = array(2, 0.0)
	zz_kern(uvec3(1, 0, 0), Pv { a: 2.0, n: 2 }, out)
	let m = mat2(1.0) * vec2(out[1], 1.0)
	return int(m.x)
}
"""


def write_files(src, d):
    """Writes the files of a program (others after lines `//// FILE name.fdg`); gives the path of the main one."""
    parts = src.split("//// FILE ")
    p = os.path.join(d, "p.fdg")
    with open(p, "w") as fh:
        fh.write(parts[0])
    for part in parts[1:]:
        name, _, text = part.partition("\n")
        with open(os.path.join(d, name.strip()), "w") as fh:
            fh.write(text)
    return p


def meta(src):
    main, sep, rest = src.partition("//// FILE ")
    main = "use zz_shade\n" + main.replace("fn main() {\n", "fn main() {\n\tlet zz_touched = zz_shade.touch()\n", 1)
    return main + sep + rest + "//// FILE zz_shade.fdg\n" + SHADE


def depth(a, b):
    """Whether two modes differ only in where the stack ended. How deep a recursion may go is not the same in every
    mode, and a release build may make a loop of endless recursion (SPEC.md, errors): when one mode stopped with
    FDG1009, what it printed must be the start of what the other printed."""
    if a[0] == "timeout" or b[0] == "timeout":
        # the loop did not end in time
        return "FDG1009" in (a + b)
    if len(a) != 4 or len(b) != 4 or (a[2] == "FDG1009") == (b[2] == "FDG1009"):
        return False
    over, other = (a, b) if a[2] == "FDG1009" else (b, a)
    return other[1].startswith(over[1])


def differs(res):
    """The modes whose outcome differs from the JIT's, or that crashed."""
    if "check" in res:
        return ["check"]
    ref = res.get("jit")
    bad = []
    for m, o in res.items():
        if o[0] in ("crash", "build failed") or (o[0] == "timeout" and m not in SANITIZED and not (m in ("release", "noasm") and ref and depth(o, ref))):
            bad.append(m)
        elif m != "jit" and not same(o, ref):
            if m in SANITIZED and o[0] == "timeout" or depth(o, ref):
                continue
            bad.append(m)
    if ref and ref[0] in ("crash", "build failed", "timeout"):
        # everything timing out alike (an endless loop in the program) is no finding
        if ref[0] == "timeout" and all(o[0] == "timeout" for o in res.values()):
            return []
        # the same, where the system killed the ASan build (SIGKILL, no report) for its memory
        if ref[0] == "timeout" and all(o[0] == "timeout" or (m in SANITIZED and (o[:3] == ("crash", -9, None) or len(o) == 4)) for m, o in res.items()):
            return []
    return sorted(set(bad))


def only_slow(res, bad):
    """Is the one difference that an interpreter took too long? Nothing is wrong then that a smaller program would show."""
    return all(m in ("vm", "tree") and res.get(m, ("",))[0] == "timeout" for m in bad)


def varies(src, r, modes, times=5):
    """The first mode whose own result is not the same each time, or None."""
    runs = [r.run(src, modes)[0] or {} for _ in range(times)]
    return next((m for m in modes if any(m in a and m in runs[0] and not same(a[m], runs[0][m]) for a in runs)), None)


def signature(res, bad):
    """Short name of a finding, to group duplicates."""
    parts = []
    for m in bad:
        o = res[m]
        if o[0] == "crash":
            msg = re.sub(r"0x[0-9a-f]+|\d+", "N", str(o[2]))[:80]
            parts.append(f"{m}-crash-{msg}")
        elif o[0] in ("timeout", "build failed"):
            parts.append(f"{m}-{o[0]}")
        else:
            ref = res.get("jit")
            kind = "out"
            if ref and ref[0] != o[0]:
                kind = f"rc{ref[0]}vs{o[0]}"
            elif ref and len(o) > 2 and ref[2] != o[2]:
                kind = f"err{ref[2]}vs{o[2]}"
            parts.append(f"{m}-{kind}")
    return "_".join(parts)


def show(res):
    lines = []
    for m, o in res.items():
        if o[0] in ("crash", "timeout", "build failed"):
            lines.append(f"== {m}: {o!r}"[:2000])
        else:
            out = o[1].decode("utf-8", "replace")
            lines.append(f"== {m}: exit {o[0]} error {o[2]} line {o[3]}, {len(out)} bytes\n{out[-3000:]}")
    return "\n".join(lines)


def as_print(m):
    """The line `assert x // note` as `print(x) // note`; one whose text or brackets go on in the next line stays."""
    code, note = m[2], ""
    for c in re.finditer(r"\s*//", m[2]):
        if len(re.findall(r'(?<!\\)"', m[2][:c.start()])) % 2 == 0:
            code, note = m[2][:c.start()], " " + m[2][c.start():].strip()
            break
    bare = re.sub(r'"(\\.|[^"\\])*"', "", code)
    if len(re.findall(r'(?<!\\)"', code)) % 2 or any(bare.count(a) != bare.count(b) for a, b in ("()", "[]", "{}")):
        return m[0]
    return f"{m[1]}print({code}){note}"


def load_seeds(pattern):
    """Programs of the repository to mutate: tests become functions called from main, as tests/run.sh does."""
    import glob
    out = []
    files = [f for p in pattern.split(",") if p for f in glob.glob(os.path.join(ROOT, p), recursive=True)]
    for f in sorted(files):
        src = open(f, encoding="utf-8").read()
        d = os.path.dirname(f)
        # programs that use files next to them, read input or files, or touch the network or the clock are left out
        if re.search(r"^use (?!json|csv|regex|url|html|encoding|unicode|math|collections|vector|random\b)", src, re.M) \
                or re.search(r"read_input|read_file|write_file|args\(\)|time\.|random\.(?!seed)|process\.|fs\.", src):
            continue
        if "random." in src and "random.seed" not in src:
            continue
        if not re.search(r"^fn main\(", src, re.M) and re.search(r"^[a-z]\w*\(", src, re.M):
            continue  # a script: its statements are main (spec/short.md)
        n = [0]

        def t(m):
            n[0] += 1
            return f"fn t{n[0]}() -> ! {{"
        src = re.sub(r'^test ".*" \{', t, src, flags=re.M)
        # asserts become prints, so that a changed number does not end the program at the first one
        src = re.sub(r"^([ \t]*)assert (.*)$", as_print, src, flags=re.M)
        if "fn main() {" not in src:
            src += "\nfn main() {\n}\n"
        src = src.replace("fn main() {\n", "fn main() {\n" + "".join(f"\tt{i}()?\n" for i in range(1, n[0] + 1)), 1)
        out.append(src)
    return out


def mutate_seed(r, seeds):
    """A program of the repository with a few integer literals changed (not in strings or comments). All changes together
    make it at most 32 times as large (an index may become anything), and no depth of a recursion grows by more than one:
    each call keeps what it makes until the loop around it goes on, so 255 for a depth of 3 took 64 GB."""
    import reduce
    src = r.choice(seeds)
    recursive = any(re.search(rf"\b{m[1]}\(", m[2]) for m in re.finditer(r"^fn (\w+)[^\n]*\{(.*?)^\}", src, re.M | re.S))
    room = 32.0
    spans = [m.span() for m in re.finditer(r"(?<![\w.\"])\d+(?![\w.])", src)]
    lines_with_str = set()
    for _ in range(r.randint(1, 4)):
        if not spans:
            break
        a, b = r.choice(spans)
        line = src[src.rfind("\n", 0, a) + 1:src.find("\n", a)]
        if '"' in line or "//" in line:
            continue
        v = int(src[a:b]) if src[a:b].isdigit() else 0
        new = str(r.choice([0, 1, 2, v + 1, max(v - 1, 0), v * 2, v // 2, 7, 31, 255, 256, 65536]))
        index = src[a - 1] == "[" and src[b:b + 1] == "]"
        growth = int(new) / max(v, 1)
        if not index and (growth > room or recursive and int(new) > v + 1):
            continue
        at = src.count("\n", 0, a)
        if reduce.endless(src.split("\n"), at, at + 1, False):
            continue
        if not index:
            room /= max(growth, 1)
        src = src[:a] + new + src[b:]
        spans = [m.span() for m in re.finditer(r"(?<![\w.\"])\d+(?![\w.])", src)]
    return src


THREADS = re.compile(r"\b(parallel|spawn)\b")


def worker(k, args, seeds_start):
    os.nice(10)
    work = tempfile.mkdtemp(prefix=f"dfz{k}-")
    r = Runner(args.fledge, work, args.asan_fledge)
    stats = {"worker": k, "programs": 0, "rejected": 0, "findings": 0, "asan": 0, "reducing": 0.0, "start": time.time()}
    clock.start()
    last = time.time()
    seed = seeds_start
    seeds = load_seeds(args.seed_files) if args.seed_files else []
    random.seed(k)
    try:
        while clock.goes_on(args.hours, not args.active, stats["start"], stats["reducing"]):
            seed += args.jobs
            mutated = bool(seeds) and seed % 4 == 1
            if mutated:
                src = mutate_seed(random.Random(seed), seeds)
            else:
                src = gen.Gen(seed, not args.no_modules).make()
            asan = args.asan_every > 0 and (seed // args.jobs) % args.asan_every == 0
            # another part of the programs than the one for ASan; only those with threads
            tsan = args.tsan_every > 0 and (seed // args.jobs) % args.tsan_every == 1 and THREADS.search(src)
            res, rej = r.run(src, MODES, asan, tsan)
            if res is None:
                stats["rejected"] += 1
                d = os.path.join(args.out, "rejected")
                os.makedirs(d, exist_ok=True)
                if len(os.listdir(d)) < 200:
                    with open(os.path.join(d, f"{seed}.fdg"), "w") as fh:
                        fh.write(src + "\n/*\n" + rej + "\n*/\n")
                continue
            stats["programs"] += 1
            stats["asan"] += "asan" in res
            stats["tsan"] = stats.get("tsan", 0) + ("tsan" in res)
            stats["vmasan"] = stats.get("vmasan", 0) + ("vmasan" in res)
            bad = differs(res)
            if any(depth(o, res["jit"]) for o in res.values() if "jit" in res):
                stats["depth"] = stats.get("depth", 0) + 1
            if bad and any(o == ("timeout",) for o in res.values()):
                # slow modes (the interpreters on a long loop, a build under load) get six times as long once more
                global TIMEOUT
                saved, TIMEOUT = TIMEOUT, TIMEOUT * 6
                try:
                    again, _ = r.run(src, sorted(set(["jit"] + [m for m in bad if m in MODES])), False)
                finally:
                    TIMEOUT = saved
                if again and not differs(again):
                    stats["slow"] = stats.get("slow", 0) + 1
                    bad = []
                elif again:
                    res, bad = dict(res, **again), differs(again)
            # A changed number in a seed file with tasks or rings can make the result depend on which thread is first. Not so
            # in the generator's programs, which have one result: there a mode that disagrees with itself is a finding.
            if bad and mutated and not any(res[m][0] in ("crash", "build failed") for m in bad) and (m := varies(src, r, sorted({"jit"} | {m for m in bad if m in MODES}))):
                stats["varies"] = stats.get("varies", 0) + 1
                d = os.path.join(args.out, "varies")
                os.makedirs(d, exist_ok=True)
                with open(os.path.join(d, f"{seed}.fdg"), "w") as fh:
                    fh.write(src)
                with open(os.path.join(d, f"{seed}.txt"), "w") as fh:
                    fh.write(f"{m} does not always give the same result\n" + show(res))
                bad = []
            if bad:
                stats["findings"] += 1
                t0 = clock.active()
                save(args, seed, src, res, bad, r)
                stats["reducing"] += clock.active() - t0
            if time.time() - last > 60:
                log_stats(args, stats)
                last = time.time()
    finally:
        log_stats(args, stats)
        shutil.rmtree(work, ignore_errors=True)


def log_stats(args, stats):
    s = dict(stats, now=time.time(), seconds=clock.active() - stats["reducing"])
    with open(os.path.join(args.out, "stats.jsonl"), "a") as fh:
        fh.write(json.dumps(s) + "\n")


def save(args, seed, src, res, bad, r):
    sig = signature(res, bad)
    h = hashlib.sha1(sig.encode()).hexdigest()[:10]
    d = os.path.join(args.out, "findings", h)
    first = not os.path.exists(d)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "signature"), "w") as fh:
        fh.write(sig + "\n")
    with open(os.path.join(d, f"{seed}.fdg"), "w") as fh:
        fh.write(src)
    with open(os.path.join(d, f"{seed}.txt"), "w") as fh:
        fh.write(show(res))
    if first and not args.no_reduce and not only_slow(res, bad):
        import reduce
        small = reduce.reduce(src, r, bad, seconds=900)
        with open(os.path.join(d, "small.fdg"), "w") as fh:
            fh.write(small)
        res2, _ = r.run(small, sorted(set(["jit"] + [m for m in bad if m in MODES])), "asan" in bad or "vmasan" in bad, "tsan" in bad)
        if res2:
            with open(os.path.join(d, "small.txt"), "w") as fh:
                fh.write(show(res2))


def reduce_loop(args):
    """Reduces findings beside the workers, so that their time goes on. Several may run: a file `taken` marks a finding."""
    os.nice(10)
    clock.start()
    work = tempfile.mkdtemp(prefix="dfzr-")
    r = Runner(args.fledge, work, args.asan_fledge)
    root = os.path.join(args.reduce_in, "findings")
    while True:
        ended = os.path.exists(os.path.join(args.reduce_in, "ended"))
        todo = None
        for h in sorted(os.listdir(root)) if os.path.isdir(root) else []:
            d = os.path.join(root, h)
            files = [f for f in sorted(os.listdir(d)) if f.endswith(".fdg") and f != "small.fdg" and os.path.exists(os.path.join(d, f[:-4] + ".txt"))]
            if not files:
                continue  # being written
            try:
                os.close(os.open(os.path.join(d, "taken"), os.O_CREAT | os.O_EXCL))
            except FileExistsError:
                continue
            todo = d, files[0]
            break
        if todo is None:
            if ended:
                break
            time.sleep(5)
            continue
        d, f = todo
        with open(os.path.join(d, f), encoding="utf-8") as fh:
            src = fh.read()
        res, _ = r.run(src, MODES, True, bool(THREADS.search(src)))
        bad = differs(res) if res else []
        with open(os.path.join(d, "replay.txt"), "w") as fh:
            fh.write(f"differs: {bad}\n" + (show(res) if res else "rejected"))
        if bad and not only_slow(res, bad):
            import reduce
            with open(os.path.join(d, "small.fdg"), "w") as fh:
                fh.write(reduce.reduce(src, r, bad, seconds=900))
    shutil.rmtree(work, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--seed", type=int, default=int(time.time()) * 1000)
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "difffuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    ap.add_argument("--asan-every", type=int, default=4)
    ap.add_argument("--tsan-every", type=int, default=4, help="every Nth program, if it has threads, also under ThreadSanitizer")
    ap.add_argument("--no-reduce", action="store_true")
    ap.add_argument("--reduce-in", metavar="OUT", help="reduce and replay the findings of a run with --no-reduce that goes on in OUT, until OUT/ended exists")
    ap.add_argument("--no-modules", action="store_true")
    ap.add_argument("--seed-files", default="tests/ok/*.fdg",
                    help="globs, comma-separated, from the repository root: programs that every 4th run mutates; empty for none")
    ap.add_argument("--asan-fledge", help="a fledge whose C was built with ASan: runs the programs of --asan-every in the VM too")
    ap.add_argument("--one")
    args = ap.parse_args()
    args.fledge = os.path.abspath(args.fledge)
    args.asan_fledge = args.asan_fledge and os.path.abspath(args.asan_fledge)
    os.makedirs(args.out, exist_ok=True)
    if args.reduce_in:
        return reduce_loop(args)
    if args.one:
        work = tempfile.mkdtemp(prefix="dfz-one-")
        res, rej = Runner(args.fledge, work, args.asan_fledge).run(open(args.one).read(), MODES, True)
        print(rej if res is None else show(res))
        print("differs:", differs(res) if res else "rejected")
        shutil.rmtree(work, ignore_errors=True)
        return
    pids = []
    for k in range(args.jobs):
        pid = os.fork()
        if pid == 0:
            try:
                worker(k, args, args.seed + k)
            except BaseException:
                traceback.print_exc()
                os._exit(1)
            os._exit(0)
        pids.append(pid)
    died, number = False, {p: k for k, p in enumerate(pids)}
    while pids:
        p, how = os.wait()
        if p in pids:
            if how != 0:
                print(f"DEAD {time.strftime('%d %b %H:%M')}: worker {number[p]} (process {p}) ended with {os.waitstatus_to_exitcode(how)}; the others go on", file=sys.stderr, flush=True)
                died = True
            pids.remove(p)
    sys.exit(died)


if __name__ == "__main__":
    main()
