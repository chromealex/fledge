#!/usr/bin/env python3
"""Release evidence: every acceptance line of the roadmap names what proves it, and the proof is of this commit.

  release_evidence.py list [EVIDENCE.json]        the checklist: each item, what it needs, what is there
  release_evidence.py run NAME DIR -- CMD...      run CMD on a clean tree; writes DIR/NAME.log and DIR/NAME.json
  release_evidence.py suite DIR [NAME...]         `run` for tests/run.sh without its scripts (record ok-files) and for each
                                                  tests/NAME.sh, with target/release/fledge of this commit; those that
                                                  passed are kept when it is called again
  release_evidence.py check EVIDENCE.json         pass only if every item has proof of HEAD, and a run of ci.yml for
                                                  exactly this commit is green in every job. Start it by hand while
                                                  main rests on the commit: `gh workflow run ci.yml --ref main`
  release_evidence.py check EVIDENCE.json --tag v1.0.0   after the tag, before anyone publishes: also the items with
                                                  "after": "tag", from the CI run of the tag; the tag is HEAD and has
                                                  the version of Cargo.toml

It only reads, apart from the two files of `run`. It does not tag, publish, sign or submit, and it cannot give the
owner's approval: `check` ends with a reminder that this is still needed.

The checklist is release-1.0-rev2/ACCEPTANCE.json, its stages are those of ROADMAP-1.0.md, word for word. An item is
{"id": "09.5", "what": "...", "needs": ["run"]}; `needs` lists the kinds of proof, all of them required. An item moved
out of 1.0 has "deferred": {"to": "1.1", "file": "HANDOFF.md", "text": "words of the owner's decision in that file"}; one
that asks for less than the roadmap because the owner decided so has "decision": {"file", "text"}, or a list of them.

EVIDENCE.json is made for one commit and is not kept in git (a file cannot name the commit it is in):
{"commit": SHA, "items": {"09.5": [PROOF, ...]}}. Kinds of PROOF, paths relative to EVIDENCE.json:
  {"kind": "run", "record": "full.json"}          a command that passed, as `run` recorded it
  {"kind": "bench", "record": "tables.json"}      the same, for a measurement; the log has the numbers
  {"kind": "suite", "records": "mac"}             the folder of `suite`: every script of tests/ of the commit has passed and
                                                  was not only skipped, all on one system. "elsewhere" of the checklist
                                                  names the scripts for another system: {"win_align": "Windows"}.
                                                  One that failed first on the commit needs its reason here:
                                                  "reruns": {"net": "port 80 was taken by another program"}
  {"kind": "run", "record": "install-windows-arm64.json", "from": {"run": 123, "artifact": "evidence-install-windows-arm64"}}
                                                  the same, recorded by a job of a CI run of this commit and uploaded
                                                  there (ci.yml): downloaded from GitHub into .ci/ next to EVIDENCE.json
  {"kind": "ci", "run": 123, "jobs": ["linux-x86-64"]}   a GitHub Actions run; asked from GitHub with `gh`. An item with
                                                  "jobs": "release" needs one run with all jobs that "job_lists" of
                                                  the checklist has under that name
  {"kind": "fuzz", "record": "fuzz.json"}         {"commit", "log", "log_sha256", "seconds", "findings", "unresolved"};
                                                  seconds of several records add up; "needs_seconds" of the item
  {"kind": "file", "path": "spec/packages.md", "has": "## Threat model"}   a file of the commit with this text
"""
import datetime
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

import ci_jobs

ROOT = Path(__file__).resolve().parent.parent
PLAN = "release-1.0-rev2/ACCEPTANCE.json"
ROADMAP = "release-1.0-rev2/ROADMAP-1.0.md"
KINDS = ("run", "suite", "bench", "ci", "fuzz", "file")
SHA = re.compile(r"[0-9a-f]{40}\Z")


class Bad(Exception):
    pass


def git(*a):
    p = subprocess.run(["git", "-C", str(ROOT), *a], capture_output=True)
    if p.returncode:
        raise Bad(f"git {a[0]}: {p.stderr.decode(errors='replace').strip()}")
    return p.stdout.decode(errors="replace")


def head():
    h = git("rev-parse", "HEAD").strip()
    if not SHA.match(h):
        raise Bad("HEAD is no commit")
    dirty = git("status", "--porcelain").strip()
    if dirty:
        raise Bad("the working tree has changes that are not in the commit:\n" + dirty[:500])
    return h


def at_head(path):
    """A file of the commit; the plan and the decisions are read from there, not from the disk."""
    return git("show", f"HEAD:{path}")


def no_twice(pairs):
    d = {}
    for k, v in pairs:
        if k in d:
            raise Bad(f"key {k!r} is there twice")
        d[k] = v
    return d


def load(text, what):
    try:
        d = json.loads(text, object_pairs_hook=no_twice)
    except ValueError as e:
        raise Bad(f"{what}: {e}")
    if not isinstance(d, dict):
        raise Bad(f"{what}: not an object")
    return d


def roadmap(text):
    """Stage number -> its acceptance line."""
    out, at = {}, None
    for line in text.splitlines():
        if m := re.match(r"## (\d\d)\. ", line):
            at = m[1]
        elif line.startswith("## "):
            at = None
        elif at and (m := re.match(r"- \[[ x]\] Acceptance: (.*)", line)):
            out[at] = m[1].strip()
    return out


def plan_errors(plan, road, read):
    """What is wrong with the checklist itself. `read(path)` gives a file of the commit."""
    errs, ids = [], set()
    stages = plan.get("stages")
    if not isinstance(stages, dict) or set(road) != {f"{i:02}" for i in range(1, 25)}:
        return ["the roadmap or the checklist does not have the stages 01 to 24"]
    other = plan.get("elsewhere", {})
    if not isinstance(other, dict) or not all(k and v in ("Darwin", "Linux", "Windows") for k, v in other.items()):
        errs.append("elsewhere: a script name and Darwin, Linux or Windows")
    for n in sorted(set(road) | set(stages)):
        s = stages.get(n)
        if not isinstance(s, dict) or n not in road:
            errs.append(f"stage {n}: not in both the roadmap and the checklist")
            continue
        if s.get("acceptance") != road[n]:
            errs.append(f"stage {n}: the acceptance line of the roadmap changed; go through its items again")
        items = s.get("items")
        if not isinstance(items, list) or not items:
            errs.append(f"stage {n}: no items")
            continue
        for i in items:
            k = i.get("id", "")
            if not re.match(n + r"\.\d+\Z", k) or k in ids:
                errs.append(f"stage {n}: bad or repeated id {k!r}")
            ids.add(k)
            needs = i.get("needs")
            if not i.get("what") or not isinstance(needs, list) or not needs or any(x not in KINDS for x in needs):
                errs.append(f"{k}: needs a text and kinds of proof out of {', '.join(KINDS)}")
            if "fuzz" in (needs or []) and not (type(i.get("needs_seconds")) is int and i["needs_seconds"] > 0):
                errs.append(f"{k}: a fuzz item says needs_seconds")
            if "jobs" in i and ("ci" not in (needs or []) or not plan.get("job_lists", {}).get(i["jobs"])):
                errs.append(f"{k}: jobs names a list in job_lists, for a ci proof")
            if i.get("after", "tag") != "tag" or ("after" in i and needs != ["ci"]):
                errs.append(f"{k}: after says tag, and needs ci only")
            for key in ("deferred", "decision"):
                if key not in i:
                    continue
                many = key == "decision" and isinstance(i[key], list)
                for d in (i[key] or [None]) if many else [i[key]]:
                    try:
                        ok = isinstance(d, dict) and (d.get("to") or key == "decision") and len(d.get("text", "")) >= 20 and d["text"] in read(d["file"])
                    except (Bad, KeyError, TypeError):
                        ok = False
                    if not ok:
                        errs.append(f"{k}: {key}, but the decision is not in the file it names")
    return errs


def record(base, name, commit):
    """A record of `run` or of a fuzz campaign, with its log unchanged."""
    f = base / str(name)
    r = load(f.read_text(encoding="utf-8"), str(name))
    if r.get("commit") != commit:
        raise Bad(f"{name}: is of commit {str(r.get('commit'))[:12]}, not of {commit[:12]}")
    log = (f.parent / str(r.get("log"))).read_bytes()
    if not log.strip():
        raise Bad(f"{name}: the log is empty")
    if hashlib.sha256(log).hexdigest() != r.get("log_sha256"):
        raise Bad(f"{name}: the log is not the one that was recorded")
    return r


def only_skipped(log):
    """A log that says nothing but that the test was left out."""
    lines = [x for x in log.decode(errors="replace").splitlines() if x.strip() and not x.startswith("exit code ")]
    return bool(lines) and all(x.startswith("SKIP ") for x in lines)


def scripts():
    """The names of the test scripts of the commit, with ok-files for the part of tests/run.sh that is no script."""
    names = [m[1] for x in git("ls-tree", "--name-only", "HEAD", "tests/").splitlines() if (m := re.match(r"tests/([\w.-]+)\.sh\Z", x))]
    return ["ok-files"] + [n for n in names if n != "run"]


def script_cmd(name):
    return ["env", "PART=ok", "bash", "tests/run.sh"] if name == "ok-files" else ["bash", f"tests/{name}.sh"]


def suite_errors(folder, commit, names, elsewhere, reasons=None):
    """What is missing in the records of `suite` in folder."""
    errs, systems, reruns = [], {}, []
    if missing := [n for n in names if not (folder / f"{n}.json").is_file()]:
        errs.append("not recorded: " + ", ".join(missing))
    for n in names:
        if n in missing:
            continue
        try:
            r = passed(folder, f"{n}.json", commit, skips=True)
            if r["command"] != script_cmd(n):
                raise Bad(f"{n}.json: is of another command")
            if not str(r.get("fledge", "")).endswith(f"({commit[:10]})"):
                raise Bad(f"{n}.json: the compiler was {r.get('fledge') or 'not named'}, not of {commit[:10]}")
            system = str(r.get("system"))
            systems.setdefault(system, n)
            if only_skipped((folder / r["log"]).read_bytes()) and (n not in elsewhere or system.startswith(elsewhere[n])):
                raise Bad(f"{n}: was only skipped on {system}")
            if r.get("failed_before") and len(str((reasons or {}).get(n, "")).strip()) < 20:
                reruns.append(n)
        except (Bad, OSError, UnicodeDecodeError) as e:
            errs.append(str(e))
    if len(systems) > 1:
        errs.append("the records are of several systems: " + ", ".join(f"{s} ({n})" for s, n in systems.items()))
    if reruns:
        errs.append("failed before they passed on the same commit, the reason is needed first: " + ", ".join(reruns))
    return errs


def passed(base, name, commit, skips=False):
    """The record of a command that passed and did something."""
    r = record(base, name, commit)
    if type(r.get("exit")) is not int or r["exit"] != 0:
        raise Bad(f"{name}: the command failed (exit {r.get('exit')})")
    if not r.get("command"):
        raise Bad(f"{name}: no command")
    if not skips and only_skipped((base / name).parent.joinpath(r["log"]).read_bytes()):
        raise Bad(f"{name}: the test was only skipped")
    said = [x for x in (base / name).parent.joinpath(r["log"]).read_text(encoding="utf-8", errors="replace").splitlines() if x.strip()]
    if not skips and said[0].startswith("exit code ") and not str(r["command"][-1]).startswith("tests/"):
        raise Bad(f"{name}: the command printed nothing")
    return r


def gh_run(n):
    p = subprocess.run(["gh", "run", "view", str(n), "--json", "headSha,headBranch,event,status,conclusion,jobs,url"], capture_output=True, cwd=ROOT)
    if p.returncode:
        raise Bad(f"CI run {n}: {p.stderr.decode(errors='replace').strip()}")
    return load(p.stdout.decode(), f"CI run {n}")


def gh_artifact(run, name, dest):
    """Downloads artifact `name` of CI run `run` into the folder `dest` (made here)."""
    p = subprocess.run(["gh", "run", "download", str(run), "--name", name, "--dir", str(dest)], capture_output=True, cwd=ROOT)
    if p.returncode:
        raise Bad(f"CI run {run}: artifact {name}: {p.stderr.decode(errors='replace').strip()}")


DOWNLOAD = gh_artifact  # the tests put their own here


def gh_runs(commit):
    p = subprocess.run(["gh", "run", "list", "--workflow", "ci.yml", "--commit", commit, "--limit", "100", "--json", "databaseId"], capture_output=True, cwd=ROOT)
    if p.returncode:
        raise Bad(f"CI runs of {commit[:12]}: {p.stderr.decode(errors='replace').strip()}")
    return [r["databaseId"] for r in json.loads(p.stdout)]


def all_green(commit, runs, ci=gh_run):
    """The number of a CI run of `commit` in which every job is green. A run of a branch leaves jobs out without a trace
    and one of main skips some, so only a run started by hand counts: it has them all."""
    required = ci_jobs.plan("workflow_dispatch", "refs/heads/main", "", "all")
    why = []
    for n in runs:
        r = ci(n)
        bad = sorted({f"{j.get('name')} {j.get('conclusion') or 'still running'}" for j in r.get("jobs") or [] if j.get("conclusion") != "success"})
        if r.get("headSha") != commit:
            why.append(f"{n} is of {str(r.get('headSha'))[:12]}")
        elif r.get("event") != "workflow_dispatch":
            why.append(f"{n} was not started by hand, so it has not every job")
        elif r.get("headBranch") != "main":
            why.append(f"{n} was not run on main")
        elif bad or not r.get("jobs") or r.get("status") != "completed" or r.get("conclusion") != "success":
            why.append(f"{n}: " + (", ".join(bad) or f"{r.get('status')} {r.get('conclusion')}"))
        else:
            missing = ci_jobs.complete(required, {j["name"]: j["conclusion"] for j in r["jobs"]})
            if not missing:
                return n
            why.append(f"{n}: " + ", ".join(missing))
    raise Bad(f"no completely green CI run of {commit[:12]}: " + ("; ".join(why) or "there is no run"))


def proof(p, commit, base, read, ci, names=None, elsewhere=None):
    """Checks one proof; returns (kind, seconds of fuzzing, hash of its log)."""
    if not isinstance(p, dict) or p.get("kind") not in KINDS:
        raise Bad("a proof has a kind out of " + ", ".join(KINDS))
    kind = p["kind"]
    if kind == "file":
        text = p.get("has")
        if not isinstance(text, str) or not text.strip():
            raise Bad(f"{p.get('path')}: `has` says which text proves it")
        if text not in read(str(p.get("path"))):
            raise Bad(f"{p.get('path')}: does not have {text!r}")
    elif kind == "ci":
        if type(p.get("run")) is not int or not p.get("jobs") or not isinstance(p["jobs"], list):
            raise Bad("a ci proof has a run number and the jobs that count")
        r = ci(p["run"])
        if r.get("headSha") != commit:
            raise Bad(f"CI run {p['run']}: is of commit {str(r.get('headSha'))[:12]}, not of {commit[:12]}")
        for j in p["jobs"]:  # several jobs may have one name: each of them counts
            ends = [x.get("conclusion") or "still running" for x in r.get("jobs") or [] if x.get("name") == j]
            if not ends or set(ends) != {"success"}:
                raise Bad(f"CI run {p['run']}: job {j} is {', '.join(ends) or 'missing'}")
    elif kind == "suite":
        if not isinstance(p.get("records"), str) or not (base / p["records"]).is_dir():
            raise Bad("a suite proof names the folder of its records")
        if errs := suite_errors(base / p["records"], commit, scripts() if names is None else names, elsewhere or {}, p.get("reruns")):
            raise Bad("; ".join(errs))
    else:
        if kind == "fuzz":
            r = record(base, p.get("record"), commit)
            if type(r.get("seconds")) is not int or r["seconds"] <= 0 or type(r.get("findings")) is not int:
                raise Bad(f"{p['record']}: a campaign has seconds and findings")
            if type(r.get("unresolved")) is not int or r["unresolved"] != 0:
                raise Bad(f"{p['record']}: {r.get('unresolved')} findings are not resolved")
            return kind, r["seconds"], r["log_sha256"]
        passed(from_ci(p, commit, base, ci) if "from" in p else base, str(p.get("record")), commit)
    return kind, 0, None


def from_ci(p, commit, base, ci):
    """The folder of a record that a job of a CI run of `commit` made with `run` and uploaded as an artifact
    (ci.yml, `evidence-install-...`): downloaded from that run into .ci/ next to EVIDENCE.json, once."""
    f = p["from"]
    if not isinstance(f, dict) or type(f.get("run")) is not int or not isinstance(f.get("artifact"), str) or not f["artifact"]:
        raise Bad("`from` of a record names the CI run and its artifact")
    if "/" in f["artifact"] or "\\" in f["artifact"] or f["artifact"].startswith("."):
        raise Bad(f"artifact {f['artifact']}: not a name")
    r = ci(f["run"])
    if r.get("headSha") != commit:
        raise Bad(f"CI run {f['run']}: is of commit {str(r.get('headSha'))[:12]}, not of {commit[:12]}")
    dest = base / ".ci" / f"{f['run']}-{f['artifact']}"
    if not dest.is_dir():
        DOWNLOAD(f["run"], f["artifact"], dest)
    return dest


def validate(plan, road, ev, commit, base, read, ci=gh_run, names=None, tag=None):
    """(id -> errors, general errors). An item without errors is proven or deferred."""
    general = plan_errors(plan, road, read)
    if general:
        return {}, general
    if ev.get("commit") != commit:
        general.append(f"the evidence is of commit {str(ev.get('commit'))[:12]}, not of {commit[:12]}")
    given = ev.get("items")
    if not isinstance(given, dict):
        return {}, general + ["the evidence has no items"]
    out = {}
    for s in plan["stages"].values():
        for i in s["items"]:
            errs = out[i["id"]] = []
            if "deferred" in i or ("after" in i and not tag):
                continue
            kinds, secs, logs, left = set(), 0, set(), None
            jobs = plan["job_lists"][i["jobs"]] if "jobs" in i else []
            for p in given.get(i["id"]) or []:
                try:
                    if "after" in i and isinstance(p, dict) and type(p.get("run")) is int:
                        r = ci(p["run"])
                        if r.get("event") != "push" or r.get("headBranch") != tag:
                            raise Bad(f"CI run {p['run']}: is of {r.get('event')} {r.get('headBranch')}, not of the tag {tag}")
                    k, n, log = proof(p, commit, base, read, ci, names, plan.get("elsewhere"))
                    if log and log in logs:
                        raise Bad("the same fuzz log counts once")
                    kinds.add(k)
                    if k == "ci" and (left is None or left):
                        left = [j for j in jobs if j not in p["jobs"]]
                    logs.add(log)
                    secs += n
                except (Bad, OSError, UnicodeDecodeError) as e:
                    errs.append(str(e))
            errs += [f"no {k} proof" for k in i["needs"] if k not in kinds]
            if left:
                errs.append("no run is named with all its jobs, there is no " + ", ".join(left))
            if "fuzz" in kinds and secs < i.get("needs_seconds", 0):
                errs.append(f"{secs / 3600:.1f} of {i['needs_seconds'] / 3600:.0f} hours of fuzzing")
    general += [f"{k}: there is no such item" for k in given if k not in out]
    return out, general


def show(plan, res):
    for n, s in sorted(plan["stages"].items()):
        print(f"{n}. {s['acceptance']}")
        for i in s["items"]:
            d = i.get("deferred")
            errs = res.get(i["id"], ["no evidence given"])
            if "after" in i and not errs:
                errs = ["is proven after the tag, with check --tag"]
            state = f"moved to {d['to']}" if d else "proven" if not errs else "open"
            print(f"  [{'x' if state == 'proven' else '-' if d else ' '}] {i['id']} {i['what']} ({' + '.join(i['needs'])}): {state}")
            if state == "open" and res:
                for e in errs:
                    print(f"        {e}")


def suite(folder, only):
    commit, folder = head(), Path(folder)
    names = scripts()
    if unknown := [n for n in only if n not in names]:
        raise Bad("no such script: " + ", ".join(unknown))
    exe = ROOT / "target" / "release" / ("fledge.exe" if os.name == "nt" else "fledge")
    version = subprocess.run([str(exe), "--version"], capture_output=True).stdout.decode(errors="replace").strip()
    if not version.endswith(f"({commit[:10]})"):
        raise Bad(f"{exe} is {version!r}, not of {commit[:10]}: cargo build --release")
    failed = []
    for n in only or names:
        before = 0
        try:
            r = record(folder, f"{n}.json", commit)
            if r.get("exit") == 0 and r.get("fledge") == version:
                continue
            before = int(r.get("failed_before", 0)) + 1
        except (Bad, OSError, ValueError):
            pass
        if run(n, folder, script_cmd(n), {"fledge": version, "failed_before": before}):
            failed.append(n)
    errs = suite_errors(folder, commit, names, load(at_head(PLAN), PLAN).get("elsewhere") or {})
    print(json.dumps({"ok": not errs, "failed": failed, "errors": errs}, indent=1))
    return int(bool(errs))


def run(name, folder, cmd, more=None):
    if not re.match(r"[\w.-]+\Z", name) or not cmd:
        raise Bad("usage: run NAME DIR -- CMD...")
    commit = head()
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    log = folder / f"{name}.log"
    t = datetime.datetime.now(datetime.timezone.utc)
    with open(log, "wb") as f:
        code = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, cwd=ROOT).returncode
        f.write(f"exit code {code}\n".encode())
    secs = (datetime.datetime.now(datetime.timezone.utc) - t).total_seconds()
    if head() != commit:
        raise Bad("HEAD moved while the command ran; nothing recorded")
    r = {"commit": commit, "command": cmd, "exit": code, "started": t.isoformat(timespec="seconds"), "seconds": int(secs),
         "system": f"{platform.system()} {platform.release()} {platform.machine()}", "log": log.name,
         "log_sha256": hashlib.sha256(log.read_bytes()).hexdigest(), **(more or {})}
    (folder / f"{name}.json").write_text(json.dumps(r, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(r))
    return int(code != 0)


def main(a):
    if a[:1] == ["run"] and "--" in a and a.index("--") == 3:
        return run(a[1], a[2], a[4:])
    if a[:1] == ["suite"] and len(a) > 1:
        return suite(a[1], a[2:])
    tag = None
    if a[:1] == ["check"] and len(a) == 4 and a[2] == "--tag":
        tag, a = a[3], a[:2]
    if a[:1] not in (["list"], ["check"]) or len(a) > 2 or (a[0] == "check" and len(a) != 2):
        print(__doc__)
        return 2
    check = a[0] == "check"
    commit = head() if check else git("rev-parse", "HEAD").strip()
    if tag:
        version = re.search(r'^version = "([^"]+)"', at_head("Cargo.toml"), re.M)
        if not version or tag != "v" + version[1]:
            raise Bad(f"the tag is {tag}, the version of Cargo.toml {version and version[1]}")
        if git("rev-parse", f"refs/tags/{tag}^{{commit}}").strip() != commit:
            raise Bad(f"the tag {tag} is not on {commit[:12]}")
    plan, road = load(at_head(PLAN), PLAN), roadmap(at_head(ROADMAP))
    res, general = {}, plan_errors(plan, road, at_head)
    ci_run, ci_bad = None, []
    if check:
        try:
            ci_run = all_green(commit, gh_runs(commit))
        except Bad as e:
            ci_bad = [str(e)]
    if len(a) == 2 and not general:
        f = Path(a[1])
        res, general = validate(plan, road, load(f.read_text(encoding="utf-8"), a[1]), commit, f.resolve().parent, at_head, tag=tag)
    if not check and isinstance(plan.get("stages"), dict):
        show(plan, res)
    errs = general + ci_bad + [f"{k}: {e}" for k, v in res.items() for e in v]
    if check:
        # 24.2 (the owner, 22 Dec): rows still lost no longer stop the tag; they go to 1.1 and the report names them
        ranks = subprocess.run([sys.executable, "bench/losses.py", "--require-first", "--allow-ties"], cwd=ROOT, capture_output=True, text=True)
        benchmarks = "every comparison wins or ties" if not ranks.returncode else (ranks.stdout or ranks.stderr).strip()[:600]
        later = [i["id"] for s in plan.get("stages", {}).values() for i in s.get("items", []) if "after" in i and not tag]
        moved = [i["id"] for s in plan.get("stages", {}).values() for i in s.get("items", []) if "deferred" in i]
        print(json.dumps({"ok": not errs, "commit": commit, "proven": sum(not v for v in res.values()) - len(moved) - len(later) if res else 0,
                          "ci_run": ci_run, "moved": moved, "after_tag": later, "benchmarks": benchmarks, "errors": errs,
                          "next": "publishing still needs the owner's written approval" if tag else "a tag still needs the owner's written approval; then check --tag, before anyone publishes"}, indent=1))
    elif general:
        print("\n".join(general))
    return int(bool(errs)) if check else int(bool(general))


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (Bad, OSError) as e:
        print(json.dumps({"ok": False, "errors": [str(e)]}, indent=1))
        sys.exit(1)
