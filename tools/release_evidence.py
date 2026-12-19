#!/usr/bin/env python3
"""Release evidence: every acceptance line of the roadmap names what proves it, and the proof is of this commit.

  release_evidence.py list [EVIDENCE.json]        the checklist: each item, what it needs, what is there
  release_evidence.py run NAME DIR -- CMD...      run CMD on a clean tree; writes DIR/NAME.log and DIR/NAME.json
  release_evidence.py check EVIDENCE.json         pass only if every item has proof of HEAD

It only reads, apart from the two files of `run`. It does not tag, publish, sign or submit, and it cannot give the
owner's approval: `check` ends with a reminder that this is still needed.

The checklist is release-1.0-rev2/ACCEPTANCE.json, its stages are those of ROADMAP-1.0.md, word for word. An item is
{"id": "09.5", "what": "...", "needs": ["run"]}; `needs` lists the kinds of proof, all of them required. An item moved
out of 1.0 has "deferred": {"to": "1.1", "file": "HANDOFF.md", "text": "words of the owner's decision in that file"}.

EVIDENCE.json is made for one commit and is not kept in git (a file cannot name the commit it is in):
{"commit": SHA, "items": {"09.5": [PROOF, ...]}}. Kinds of PROOF, paths relative to EVIDENCE.json:
  {"kind": "run", "record": "full.json"}          a command that passed, as `run` recorded it
  {"kind": "bench", "record": "tables.json"}      the same, for a measurement; the log has the numbers
  {"kind": "ci", "run": 123, "jobs": ["linux-x86-64"]}   a GitHub Actions run; asked from GitHub with `gh`
  {"kind": "fuzz", "record": "fuzz.json"}         {"commit", "log", "log_sha256", "seconds", "findings", "unresolved"};
                                                  seconds of several records add up; "needs_seconds" of the item
  {"kind": "file", "path": "spec/packages.md", "has": "## Threat model"}   a file of the commit with this text
"""
import datetime
import hashlib
import json
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLAN = "release-1.0-rev2/ACCEPTANCE.json"
ROADMAP = "release-1.0-rev2/ROADMAP-1.0.md"
KINDS = ("run", "bench", "ci", "fuzz", "file")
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
            if "deferred" in i:
                d = i["deferred"]
                try:
                    ok = isinstance(d, dict) and d.get("to") and len(d.get("text", "")) >= 20 and d["text"] in read(d["file"])
                except (Bad, KeyError, TypeError):
                    ok = False
                if not ok:
                    errs.append(f"{k}: deferred, but the decision is not in the file it names")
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


def gh_run(n):
    p = subprocess.run(["gh", "run", "view", str(n), "--json", "headSha,status,conclusion,jobs,url"], capture_output=True, cwd=ROOT)
    if p.returncode:
        raise Bad(f"CI run {n}: {p.stderr.decode(errors='replace').strip()}")
    return load(p.stdout.decode(), f"CI run {n}")


def proof(p, commit, base, read, ci):
    """Checks one proof; returns (kind, seconds of fuzzing)."""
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
        jobs = {j.get("name"): j.get("conclusion") for j in r.get("jobs") or []}
        for j in p["jobs"]:
            if jobs.get(j) != "success":
                raise Bad(f"CI run {p['run']}: job {j} is {jobs.get(j) or 'missing or still running'}")
    else:
        r = record(base, p.get("record"), commit)
        if kind == "fuzz":
            if type(r.get("seconds")) is not int or r["seconds"] <= 0 or type(r.get("findings")) is not int:
                raise Bad(f"{p['record']}: a campaign has seconds and findings")
            if type(r.get("unresolved")) is not int or r["unresolved"] != 0:
                raise Bad(f"{p['record']}: {r.get('unresolved')} findings are not resolved")
            return kind, r["seconds"], r["log_sha256"]
        if type(r.get("exit")) is not int or r["exit"] != 0:
            raise Bad(f"{p['record']}: the command failed (exit {r.get('exit')})")
        if not r.get("command"):
            raise Bad(f"{p['record']}: no command")
    return kind, 0, None


def validate(plan, road, ev, commit, base, read, ci=gh_run):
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
            if "deferred" in i:
                continue
            kinds, secs, logs = set(), 0, set()
            for p in given.get(i["id"]) or []:
                try:
                    k, n, log = proof(p, commit, base, read, ci)
                    if log and log in logs:
                        raise Bad("the same fuzz log counts once")
                    kinds.add(k)
                    logs.add(log)
                    secs += n
                except (Bad, OSError, UnicodeDecodeError) as e:
                    errs.append(str(e))
            errs += [f"no {k} proof" for k in i["needs"] if k not in kinds]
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
            state = f"moved to {d['to']}" if d else "proven" if not errs else "open"
            print(f"  [{'x' if state == 'proven' else '-' if d else ' '}] {i['id']} {i['what']} ({' + '.join(i['needs'])}): {state}")
            if state == "open" and res:
                for e in errs:
                    print(f"        {e}")


def run(name, folder, cmd):
    if not re.match(r"[\w.-]+\Z", name) or not cmd:
        raise Bad("usage: run NAME DIR -- CMD...")
    commit = head()
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    log = folder / f"{name}.log"
    t = datetime.datetime.now(datetime.timezone.utc)
    with open(log, "wb") as f:
        code = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, cwd=ROOT).returncode
    secs = (datetime.datetime.now(datetime.timezone.utc) - t).total_seconds()
    if head() != commit:
        raise Bad("HEAD moved while the command ran; nothing recorded")
    r = {"commit": commit, "command": cmd, "exit": code, "started": t.isoformat(timespec="seconds"), "seconds": int(secs),
         "system": f"{platform.system()} {platform.release()} {platform.machine()}", "log": log.name,
         "log_sha256": hashlib.sha256(log.read_bytes()).hexdigest()}
    (folder / f"{name}.json").write_text(json.dumps(r, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(r))
    return int(code != 0)


def main(a):
    if a[:1] == ["run"] and "--" in a and a.index("--") == 3:
        return run(a[1], a[2], a[4:])
    if a[:1] not in (["list"], ["check"]) or len(a) > 2 or (a[0] == "check" and len(a) != 2):
        print(__doc__)
        return 2
    check = a[0] == "check"
    commit = head() if check else git("rev-parse", "HEAD").strip()
    plan, road = load(at_head(PLAN), PLAN), roadmap(at_head(ROADMAP))
    res, general = {}, plan_errors(plan, road, at_head)
    if len(a) == 2 and not general:
        f = Path(a[1])
        res, general = validate(plan, road, load(f.read_text(encoding="utf-8"), a[1]), commit, f.resolve().parent, at_head)
    if not check and isinstance(plan.get("stages"), dict):
        show(plan, res)
    errs = general + [f"{k}: {e}" for k, v in res.items() for e in v]
    if check:
        moved = [i["id"] for s in plan.get("stages", {}).values() for i in s.get("items", []) if "deferred" in i]
        print(json.dumps({"ok": not errs, "commit": commit, "proven": sum(not v for v in res.values()) - len(moved) if res else 0,
                          "moved": moved, "errors": errs, "next": "a tag and publishing still need the owner's written approval"}, indent=1))
    elif general:
        print("\n".join(general))
    return int(bool(errs)) if check else int(bool(general))


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (Bad, OSError) as e:
        print(json.dumps({"ok": False, "errors": [str(e)]}, indent=1))
        sys.exit(1)
