#!/usr/bin/env python3
"""In the x86-64 folder of the VM: compiles and runs with `rattle build --unproved` everything that bench.py packed
into /exchange/programs, and writes results.json beside it. No times: Rosetta would make them meaningless.

--unproved skips only the proofs. The front end (syntax, names, types, traits, the borrow checker) is the same as in a
proved build, so an error in the source comes out here too. What only a proof would show does not.
"""
import hashlib, json, os, re, shutil, signal, subprocess, sys

REPO = "/work/rattle/rattle"
RATTLE = REPO + "/build/rattle"
IN = "/exchange/programs"
LIB = "/work/library"
CRATES = ["core", "os", "access", "heap", "global", "alloc", "std"]  # each after its dependencies (steps.sh, link)
COMMON = ["--library-crates", ",".join(CRATES)]


def run(cmd, cwd=None, timeout=1800):
    try:
        r = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout)
        return r.returncode, r.stdout.decode(errors="replace"), r.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired:
        return 124, "", "timeout"


def below(crate):
    """the direct dependencies of a library crate, as bootstrap/steps.sh reads them"""
    text = open(f"{REPO}/library/{crate}/BUILD.bazel").read()
    found = [m.split("/")[-1] for m in re.findall(r'^ *(?:deps = \[)?"//(library/[^"]*)"', text, re.M)]
    return ([] if crate == "core" else ["core"]) + [c for c in found if c != "core"]


def all_below(crate):
    seen = []
    for c in below(crate):
        seen += [x for x in all_below(c) + [c] if x not in seen]
    return seen


def build_library():
    """The steps of bazel/rules.bzl for a library crate, as a dev build: .rti .rtc .rtb .rtg .rts side by side."""
    key = hashlib.sha256(open(RATTLE, "rb").read()).hexdigest()
    if os.path.exists(LIB + "/made") and open(LIB + "/made").read() == key:
        return key
    shutil.rmtree(LIB, ignore_errors=True)
    os.makedirs(LIB)
    for c in CRATES:
        root = f"{REPO}/library/{c}/src/lib.rt"
        out, name = f"{LIB}/{c}", ["--crate-name", c, *COMMON, "--threads", str(os.cpu_count())]
        deps = [w for d in below(c) for w in ("--interface", f"{LIB}/{d}.rti", "--codegen-interface", f"{LIB}/{d}.rtc")]
        for cmd in (["interface", *name, "--output", out + ".rti", "--codegen-output", out + ".rtc", *deps, root],
                    ["bodies", *name, "--output", out + ".rtb", "--export-output", out + ".rtg", *deps, root],
                    ["object", *name, "--output", out + ".rts", out + ".rtb", *[f"{LIB}/{d}.rtg" for d in all_below(c)]]):
            code, _, err = run([RATTLE, *cmd], timeout=7200)
            print(c, cmd[0], "ok" if code == 0 else err, flush=True)
            if code:
                sys.exit(1)
    open(LIB + "/made", "w").write(key)
    return key


def build(folder, file):
    """compiles FILE in FOLDER, named without a path as an agent would; returns (status, messages)"""
    crate = os.path.splitext(file)[0]
    exe = os.path.join(folder, crate + ".out")
    if os.path.exists(exe):
        os.remove(exe)
    code, out, err = run([RATTLE, "build", "--unproved", "--crate-name", crate, "--output", exe, *COMMON,
                          *[f"{c}={LIB}/{c}.rti" for c in CRATES], f"{crate}={file},core,std"], cwd=folder)
    return code, out + err, exe


def status(code):
    return "ok" if code == 0 else signal.Signals(-code).name if code < 0 else f"exit {code}"


def one(folder, file, source):
    os.makedirs(folder, exist_ok=True)
    open(os.path.join(folder, file), "w").write(source)
    code, text, exe = build(folder, file)
    row = {"compiled": code == 0 and os.path.exists(exe), "messages": text, "build_status": status(code)}
    if row["compiled"]:
        code, out, err = run([exe])
        row.update(run_status=status(code), stdout=out, stderr=err[:2000])
    return row


def main():
    key = build_library()
    jobs = json.load(open(IN + "/pack.json"))
    res = {"rattle_commit": jobs["rattle_commit"], "compiler_sha256": key, "programs": {}, "mistakes": {}}
    tmp = "/work/out"
    shutil.rmtree(tmp, ignore_errors=True)
    for p in jobs["programs"]:
        row = one(f"{tmp}/p/{p['name']}", p["file"], p["source"])
        row["source_sha256"] = hashlib.sha256(p["source"].encode()).hexdigest()
        row["accepted"] = row["compiled"] and row["run_status"] == "ok" and row["stdout"] == p["expected"]
        res["programs"][p["name"]] = row
        print(p["name"], "accepted" if row["accepted"] else row, flush=True)
    for m in jobs["mistakes"]:
        res["mistakes"][m["id"]] = row = one(f"{tmp}/m/{m['id']}", "logstat.rs", m["source"])
        print(m["id"], row["build_status"], row.get("run_status"), flush=True)
    json.dump(res, open(IN + "/results.json", "w"), indent=1)


main()
