#!/usr/bin/env python3
"""Which jobs of .github/workflows/ci.yml run. GitHub has few macOS machines, so a branch takes them only when asked.

  a push to main             every job but those of Intel Macs, which wait an hour or more for a machine; the oldest
                             macOS only as below
  the schedule on main       only the jobs of Intel Macs, every 4 hours (ci.yml)
  a run started on main      every job, whatever was asked for
  a push to a branch         Linux, Windows, wasm and Android; with [macos] in the message of its last commit all jobs
  a run that someone starts  gh workflow run ci.yml --ref BRANCH [-f systems=all|linux|windows|macos]

Reads EVENT, REF, MESSAGE and SYSTEMS; writes `name=value` lines for GITHUB_OUTPUT, and to stderr what is left out.
--complete, the last job on main: asks GitHub which jobs the run had, and fails when one of the list was skipped or
is missing. --test (tests/repo.sh): the rules above, and ci.yml has the same jobs as this list."""
import json, os, re, subprocess, sys

# the jobs of ci.yml with a matrix: their names there
MATRIX = {
    "test": ["linux-x86-64", "linux-arm64", "windows-x64", "windows-x64-std", "windows-x64-graphics",
             "windows-arm64", "windows-arm64-std", "windows-arm64-graphics"],
    "test-macos": ["macos-arm64", "macos-x86-64", "macos-x86-64-std"],
    "install": ["linux-x86-64", "linux-arm64", "windows-x64", "windows-arm64"],
    "install-macos": ["macos-arm64", "macos-x86-64"],
    "mobile": ["ios-simulator", "android-emulator", "wasm"],
    "oldest-macos": ["arm64", "x86-64"],
    "oldest-linux": ["x86-64", "arm64"],
}
# the others, with the name that GitHub shows
SINGLE = {"tsan": "thread sanitizer", "objc-macos-x86-64": "objc macos-x86-64"}
MAC_JOBS = ["test-macos", "install-macos", "oldest-macos", "objc-macos-x86-64"]


def system(job, name):
    return "macos" if job in MAC_JOBS or name.startswith("ios") else "windows" if name.startswith("windows") else "linux"


def shown(job, name):
    return {"install": "install ", "install-macos": "install ", "oldest-macos": "oldest macOS ", "oldest-linux": "oldest Linux "}.get(job, "") + name


def intel(job, name):
    return system(job, name) == "macos" and "x86-64" in name


def plan(event, ref, message, systems):
    """The shown names of the jobs that run, by job of ci.yml"""
    started = event == "workflow_dispatch"
    if ref == "refs/heads/main" and event in ("push", "schedule"):
        every = {**MATRIX, **{j: [n] for j, n in SINGLE.items()}}
        out = {j: [n for n in names if intel(j, n) == (event == "schedule")] for j, names in every.items()}
        out["oldest-macos"] = []  # before a release, and after a change of how `fledge` is linked: a run started by hand
        return out
    if ref == "refs/heads/main":
        on = {"linux", "windows", "macos"}
    elif started and systems not in ("", "all"):
        on = {systems}
    else:
        on = {"linux", "windows"} | ({"macos"} if started or "[macos]" in message else set())
    out = {j: [n for n in names if system(j, n) in on] for j, names in {**MATRIX, **{j: [n] for j, n in SINGLE.items()}}.items()}
    if not (started or "[macos]" in message):
        out["oldest-macos"] = []  # also on main: before a release, and after a change of how `fledge` is linked
    return out


def left_out(p):
    every = {**MATRIX, **{j: [n] for j, n in SINGLE.items()}}
    return [shown(j, n) for j in every for n in every[j] if n not in p[j]]


def complete(p, had):
    """What is wrong with the jobs that a run had ({name: conclusion})"""
    want = [shown(j, n) for j in p for n in p[j]]
    return [f"{n}: {had.get(n) or 'missing'}" for n in want if had.get(n) in (None, "", "skipped")]


def test():
    main, branch = "refs/heads/main", "refs/heads/claude/x"
    oldest = ["oldest macOS arm64", "oldest macOS x86-64"]
    for s in "", "all", "linux", "windows", "macos":
        assert left_out(plan("workflow_dispatch", main, "", s)) == [], "main is always whole"
    intel_jobs = ["macos-x86-64", "macos-x86-64-std", "install macos-x86-64", "objc macos-x86-64"]
    assert sorted(left_out(plan("push", main, "text", ""))) == sorted(intel_jobs + oldest)
    s = plan("schedule", main, "", "")
    assert sorted(shown(j, n) for j in s for n in s[j]) == sorted(intel_jobs)
    assert left_out(plan("push", branch, "x [macos]", "")) == []
    assert left_out(plan("workflow_dispatch", branch, "", "all")) == []
    for p in plan("push", branch, "text", ""), plan("pull_request", "refs/pull/1/merge", "", ""):
        assert sorted(left_out(p)) == sorted(MATRIX["test-macos"] + ["install macos-arm64", "install macos-x86-64", "ios-simulator", "objc macos-x86-64"] + oldest)
    for s in "linux", "windows", "macos":
        p = plan("workflow_dispatch", branch, "", s)
        assert {system(j, n) for j in p for n in p[j]} == {s}, p
    p = plan("push", main, "", "")
    had = {shown(j, n): "success" for j in p for n in p[j]}
    assert complete(p, had) == []
    assert complete(p, {**had, "macos-arm64": "failure"}) == [], "a red job is red itself"
    assert complete(p, {**had, "macos-arm64": "skipped"}) == ["macos-arm64: skipped"]
    del had["wasm"]
    assert complete(p, had) == ["wasm: missing"]

    yml = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../.github/workflows/ci.yml"), encoding="utf-8").read().split("\njobs:\n")[1]
    jobs = dict(re.findall(r"^  ([a-z0-9-]+):\n(.*?)(?=^  [a-z0-9-]+:\n|\Z)", yml, re.M | re.S))
    assert set(jobs) == set(p) | {"plan", "complete"}, f"ci.yml has {sorted(jobs)}, tools/ci_jobs.py {sorted(p)}"
    for suffix, part in [("", "language"), ("-std", "std"), ("-graphics", "graphics")]:
        name = "windows-arm64" + suffix
        assert name in p["test"] and f'"{name}":"windows-11-arm"' in jobs["test"]
        assert f'"{name}":"{part}"' in jobs["test"]
    assert "windows-arm64" in p["install"] and '"windows-arm64":"windows-11-arm"' in jobs["install"]
    for j in p:
        text = jobs[j]
        assert re.search(r"^    needs: (plan$|\[plan, )", text, re.M), f"job {j} of ci.yml does not wait for plan"
        assert f"needs.plan.outputs.{j} != '[]'" in text, f"job {j} of ci.yml does not ask the plan"
        assert f"      {j}: ${{{{ steps.plan.outputs.{j} }}}}\n" in jobs["plan"], f"job plan of ci.yml does not give {j} on"
        assert re.search(r"^    concurrency:\n      group: " + re.escape(j) + r"-", text, re.M), f"job {j} of ci.yml has no concurrency group of its own"
        if j in MATRIX:
            assert f"name: ${{{{ fromJSON(needs.plan.outputs.{j}) }}}}\n" in text, f"the matrix of job {j} of ci.yml is not the plan's"
        else:
            assert f"    name: {SINGLE[j]}\n" in text, f"job {j} of ci.yml has another name"
    needs = re.search(r"^    needs: \[(.*?)\]", jobs["complete"], re.M).group(1).split(", ")
    assert set(needs) == set(p) | {"plan"}, "job complete of ci.yml must wait for every job"
    print("ci jobs: ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        sys.exit(test())
    p = plan(*(os.environ.get(k, "") for k in ("EVENT", "REF", "MESSAGE", "SYSTEMS")))
    if sys.argv[1:] == ["--complete"]:
        r = subprocess.run(["gh", "run", "view", os.environ["GITHUB_RUN_ID"], "--repo", os.environ["GITHUB_REPOSITORY"], "--json", "jobs"], capture_output=True, text=True, check=True)
        had = {j["name"]: j["conclusion"] for j in json.loads(r.stdout)["jobs"]}
        # a newer push took the place of a job that had not started: the run is `cancelled`, and the newer one has them all
        bad = [] if "cancelled" in had.values() else complete(p, had)
        for b in bad:
            print("FAIL a job of main did not run:", b)
        for n, c in sorted(had.items()):
            print(f"{c or 'running':10} {n}")
        sys.exit(bool(bad))
    for j, names in p.items():
        print(f"{j}={json.dumps(names)}")
    print("left out:", ", ".join(left_out(p)) or "nothing", file=sys.stderr)
