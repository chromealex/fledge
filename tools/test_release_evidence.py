"""Tests of tools/release_evidence.py (tests/release_evidence.sh)."""
import copy
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import ci_jobs
import release_evidence as re_
from release_evidence import Bad, load, plan_errors, roadmap, validate

A, B = "a" * 40, "b" * 40
FILES = {"doc.md": "## Threat model\n", "HANDOFF.md": "The owner moved the demo to 1.x on 19 December."}


def read(p):
    if p not in FILES:
        raise Bad(f"no {p}")
    return FILES[p]


def ci(n):
    return {"headSha": B if n == 2 else A, "event": "push" if n in (3, 4) else "workflow_dispatch", "headBranch": "v1.0.0" if n == 3 else "main", "jobs": [{"name": "linux", "conclusion": "success"}, {"name": "win", "conclusion": "failure"}, {"name": "mac", "conclusion": ""}, {"name": "two", "conclusion": "failure"}, {"name": "two", "conclusion": "success"}]}


class Evidence(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.road = {f"{i:02}": f"line {i}" for i in range(1, 25)}
        self.plan = {"stages": {n: {"acceptance": t, "items": [{"id": n + ".1", "what": "x", "needs": ["run"]}]} for n, t in self.road.items()}}
        self.item("02")["needs"] = ["ci"]
        self.item("03").update(needs=["fuzz"], needs_seconds=100)
        self.item("04")["needs"] = ["file"]
        self.rec("ok")
        self.rec("f1", seconds=60, findings=2, unresolved=0, text="one")
        self.rec("f2", seconds=40, findings=0, unresolved=0, text="two")
        self.ev = {"commit": A, "items": {n + ".1": [{"kind": "run", "record": "ok.json"}] for n in self.road}}
        self.ev["items"]["02.1"] = [{"kind": "ci", "run": 1, "jobs": ["linux"]}]
        self.ev["items"]["03.1"] = [{"kind": "fuzz", "record": "f1.json"}, {"kind": "fuzz", "record": "f2.json"}]
        self.ev["items"]["04.1"] = [{"kind": "file", "path": "doc.md", "has": "## Threat model"}]

    def tearDown(self):
        self.tmp.cleanup()

    def item(self, n):
        return self.plan["stages"][n]["items"][0]

    def rec(self, name, text="all tests passed", **more):
        (self.dir / f"{name}.log").write_bytes(text.encode())  # no \r on Windows
        r = {"commit": A, "command": ["x"], "exit": 0, "log": f"{name}.log", "log_sha256": hashlib.sha256(text.encode()).hexdigest(), **more}
        (self.dir / f"{name}.json").write_text(json.dumps(r))

    def errors(self, commit=A):
        res, general = validate(self.plan, self.road, self.ev, commit, self.dir, read, ci)
        return general + [f"{k}: {e}" for k, v in res.items() for e in v]

    def refused(self, want, commit=A):
        e = "\n".join(self.errors(commit))
        self.assertIn(want, e)

    def test_complete(self):
        self.assertEqual(self.errors(), [])

    def test_other_commit(self):
        self.refused("not of bbbb", B)
        self.ev["commit"] = B  # the file says the right commit, its records do not
        self.refused("ok.json: is of commit aaaa", B)
        self.refused("CI run 1: is of commit aaaa", B)
        self.refused("f1.json: is of commit aaaa", B)

    def test_ci_all_jobs(self):
        self.plan["job_lists"] = {"release": ["linux", "arm"]}
        self.item("02")["jobs"] = "release"
        self.refused("02.1: no run is named with all its jobs, there is no arm")
        self.plan["job_lists"]["release"] = ["linux", "win"]
        self.ev["items"]["02.1"][0]["jobs"] = ["linux", "win"]
        self.refused("job win is failure")
        self.plan["job_lists"]["release"] = ["linux"]
        self.ev["items"]["02.1"][0]["jobs"] = ["linux"]
        self.assertEqual(self.errors(), [])
        self.item("02")["jobs"] = "other"
        self.refused("jobs names a list")

    def test_ci(self):
        for p, want in (({"run": 2, "jobs": ["linux"]}, "is of commit bbbb"), ({"run": 1, "jobs": ["win"]}, "failure"), ({"run": 1, "jobs": ["mac"]}, "still running"), ({"run": 1, "jobs": ["nosuch"]}, "missing"), ({"run": 1, "jobs": ["two"]}, "two is failure, success"), ({"run": 1, "jobs": []}, "the jobs that count"), ({"run": "1", "jobs": ["linux"]}, "run number")):
            self.ev["items"]["02.1"] = [{"kind": "ci", **p}]
            self.refused(want)

    def test_ci_artifact(self):
        got = []
        def download(run, name, dest):  # what a job of run 1 uploaded: the record of `run` of commit A ("other": of B)
            got.append((run, name))
            dest.mkdir(parents=True)
            text = "install ok"
            (dest / "inst.log").write_text(text)
            (dest / "inst.json").write_text(json.dumps({"commit": B if name == "other" else A, "command": ["x"], "exit": 0, "log": "inst.log", "log_sha256": hashlib.sha256(text.encode()).hexdigest()}))
        old, re_.DOWNLOAD = re_.DOWNLOAD, download
        try:
            x = self.ev["items"]["05.1"] = [{"kind": "run", "record": "inst.json", "from": {"run": 1, "artifact": "evidence-linux"}}]
            self.assertEqual(self.errors(), [])
            self.assertEqual(self.errors(), [])
            self.assertEqual(got, [(1, "evidence-linux")])  # downloaded once
            x[0]["from"] = {"run": 1, "artifact": "other"}
            self.refused("inst.json: is of commit bbbb")
            x[0]["from"] = {"run": 2, "artifact": "evidence-linux"}
            self.refused("CI run 2: is of commit bbbb")
            x[0].update(record="nosuch.json", **{"from": {"run": 1, "artifact": "evidence-linux"}})
            self.refused("nosuch.json")
            x[0].update(record="inst.json", **{"from": {"run": 1, "artifact": "../up"}})
            self.refused("not a name")
            x[0]["from"] = "evidence-linux"
            self.refused("names the CI run and its artifact")
        finally:
            re_.DOWNLOAD = old

    def test_records(self):
        self.rec("ok", exit=1)
        self.refused("the command failed")
        self.rec("ok", exit=False)
        self.refused("the command failed")
        self.rec("ok", text=" ")
        self.refused("the log is empty")
        self.rec("ok")
        (self.dir / "ok.log").write_text("all tests passed, really")
        self.refused("not the one that was recorded")
        (self.dir / "ok.log").unlink()
        self.refused("ok.log")

    def test_only_skipped(self):
        self.rec("ok", text="SKIP objc: macOS only\nexit code 0\n")
        self.refused("ok.json: the test was only skipped")
        self.rec("ok", text="SKIP one step\nall passed\nexit code 0\n")
        self.assertEqual(self.errors(), [])
        self.rec("ok", text="exit code 0\n")
        self.refused("printed nothing")

    def suite(self, name, text="all passed\n", **more):
        (self.dir / "mac").mkdir(exist_ok=True)
        self.rec("mac/" + name, text, **{"command": re_.script_cmd(name), "system": "Darwin 24 arm64", "fledge": f"fledge 1.0.0 ({A[:10]})", "log": name + ".log", **more})

    def test_suite(self):
        names = ["ok-files", "a", "win"]
        self.item("05")["needs"] = ["suite"]
        self.ev["items"]["05.1"] = [{"kind": "suite", "records": "mac"}]
        self.plan["elsewhere"] = {"win": "Windows"}

        def errors():
            res, general = validate(self.plan, self.road, self.ev, A, self.dir, read, ci, names)
            return "\n".join(general + [e for v in res.values() for e in v])

        def good():
            for n in names:
                self.suite(n)
            self.suite("win", "SKIP win: for Windows\nexit code 0\n")
        self.assertIn("names the folder", errors())
        good()
        self.assertEqual(errors(), "")
        for change, want in ((dict(commit=B), "is of commit bbbb"), (dict(exit=1), "the command failed"), (dict(text="SKIP a: no tool\nexit code 0\n"), "a: was only skipped"), (dict(system="Linux 6 x86_64"), "several systems"),
                             (dict(command=["true"]), "another command"), (dict(fledge=f"fledge 1.0.0 ({B[:10]})"), "the compiler was"), (dict(failed_before=1), "failed before they passed")):
            self.suite("a", **change)
            self.assertIn(want, errors())
            good()
        self.suite("a", failed_before=1)
        for why, want in (("x", "failed before they passed"), ("port 80 was taken by another program", "")):
            self.ev["items"]["05.1"][0]["reruns"] = {"a": why}
            self.assertIn(want, errors())
        self.assertEqual(errors(), "")
        good()
        self.plan["elsewhere"] = {}
        self.assertIn("win: was only skipped", errors())
        self.plan["elsewhere"] = {"win": "Darwin"}
        self.assertIn("win: was only skipped", errors())
        self.plan["elsewhere"] = {"win": "Windows"}
        (self.dir / "mac/a.json").unlink()
        self.assertEqual(errors(), "not recorded: a\nno suite proof")

    def test_elsewhere_in_plan(self):
        for e in (["win"], {"win": ""}, {"win": "Plan9"}, {"": "Windows"}):
            self.plan["elsewhere"] = e
            self.refused("elsewhere")

    def test_fuzz(self):
        self.rec("f2", seconds=39, findings=0, unresolved=0, text="two")
        self.refused("hours of fuzzing")
        self.rec("f2", seconds=40, findings=1, unresolved=1, text="two")
        self.refused("not resolved")
        self.rec("f2", seconds=40, findings=0, text="two")
        self.refused("not resolved")
        self.ev["items"]["03.1"] = [{"kind": "fuzz", "record": "f1.json"}] * 2
        self.refused("counts once")

    def test_missing(self):
        del self.ev["items"]["07.1"]
        self.refused("07.1: no run proof")
        self.ev["items"]["07.1"] = [{"kind": "file", "path": "doc.md", "has": "Threat"}]
        self.refused("07.1: no run proof")
        self.ev["items"]["07.1"] = [{"kind": "word of honour"}]
        self.refused("a proof has a kind")
        self.ev["items"]["99.1"] = []
        self.refused("99.1: there is no such item")

    def test_file(self):
        for p, want in (({"path": "doc.md", "has": "nothing"}, "does not have"), ({"path": "no.md", "has": "x"}, "no no.md"), ({"path": "doc.md"}, "`has`"), ({"path": "doc.md", "has": " "}, "`has`")):
            self.ev["items"]["04.1"] = [{"kind": "file", **p}]
            self.refused(want)

    def test_plan(self):
        for change, want in ((lambda p: p["stages"].pop("24"), "stage 24"), (lambda p: p["stages"]["05"].update(acceptance="easier"), "the acceptance line"), (lambda p: p["stages"]["05"].update(items=[]), "no items"),
                             (lambda p: p["stages"]["05"]["items"].append(p["stages"]["05"]["items"][0]), "repeated id"), (lambda p: p["stages"]["05"]["items"][0].update(needs=[]), "kinds of proof"), (lambda p: p["stages"]["03"]["items"][0].pop("needs_seconds"), "needs_seconds")):
            p = copy.deepcopy(self.plan)
            change(p)
            self.assertIn(want, "\n".join(plan_errors(p, self.road, read)))

    def test_deferred(self):
        del self.ev["items"]["20.1"]
        i = self.item("20")
        i["deferred"] = {"to": "1.x", "file": "HANDOFF.md", "text": "The owner moved the demo to 1.x"}
        self.assertEqual(self.errors(), [])
        for d in ({"to": "1.x", "file": "HANDOFF.md", "text": "The owner moved everything to 1.x"}, {"to": "1.x", "file": "no.md", "text": "x" * 30}, {"to": "1.x"}, "1.x", {"to": "1.x", "file": "HANDOFF.md", "text": "The"}):
            i["deferred"] = d
            self.refused("the decision is not in the file")

    def test_decision(self):
        self.item("13")["decision"] = {"file": "HANDOFF.md", "text": "The owner moved the demo to 1.x"}
        self.assertEqual(self.errors(), [])
        self.item("13")["decision"]["text"] = "The owner left out five places"
        self.refused("13.1: decision, but the decision is not in the file")
        good, bad = {"file": "HANDOFF.md", "text": "The owner moved the demo to 1.x"}, self.item("13")["decision"]
        self.item("13")["decision"] = [good, good]
        self.assertEqual(self.errors(), [])
        for d in ([good, bad], [bad, good], []):
            self.item("13")["decision"] = d
            self.refused("13.1: decision, but the decision is not in the file")

    def test_after_the_tag(self):
        i = self.item("24")
        i.update(needs=["ci"], after="tag")
        del self.ev["items"]["24.1"]

        def errors(tag=None):
            res, general = validate(self.plan, self.road, self.ev, A, self.dir, read, ci, tag=tag)
            return "\n".join(general + [e for v in res.values() for e in v])
        self.assertEqual(errors(), "")
        self.assertEqual(errors("v1.0.0"), "no ci proof")
        for n, want in ((1, "is of workflow_dispatch main, not of the tag v1.0.0"), (4, "is of push main"), (3, "")):
            self.ev["items"]["24.1"] = [{"kind": "ci", "run": n, "jobs": ["linux"]}]
            self.assertIn(want, errors("v1.0.0"))
        self.assertEqual(errors("v1.0.0"), "")
        i["needs"] = ["run"]
        self.assertIn("after says tag", errors())

    def test_all_green(self):
        required = ci_jobs.plan("workflow_dispatch", "refs/heads/main", "", "all")
        jobs = [{"name": ci_jobs.shown(k, n), "conclusion": "success"} for k in required for n in required[k]]
        good = {"headSha": A, "headBranch": "main", "event": "workflow_dispatch", "status": "completed",
                "conclusion": "success", "jobs": jobs}

        def job(end):
            return {**good, "jobs": good["jobs"] + [{"name": "win", "conclusion": end}]}
        runs = {1: good, 2: {**good, "headSha": B}, 3: {**good, "event": "push"}, 4: job("failure"), 5: job("skipped"), 6: job(""),
                7: {**good, "jobs": []}, 8: {**good, "status": "in_progress", "conclusion": ""}, 9: {**good, "conclusion": "cancelled"}}
        self.assertEqual(re_.all_green(A, [2, 4, 1], runs.get), 1)
        for n, want in ((None, "there is no run"), (2, "2 is of bbb"), (3, "not started by hand"), (4, "win failure"), (5, "win skipped"),
                        (6, "win still running"), (7, "completed success"), (8, "in_progress"), (9, "completed cancelled")):
            with self.assertRaisesRegex(re_.Bad, want):
                re_.all_green(A, [n] if n else [], runs.get)

        # A filtered dispatch on another branch can have the same commit.
        for change, want in (({"headBranch": "other"}, "main"),
                             ({"jobs": [j for j in jobs if j["name"] != "oldest macOS arm64"]}, "oldest macOS arm64")):
            with self.assertRaisesRegex(re_.Bad, want):
                re_.all_green(A, [1], lambda n: {**good, **change})

    def test_repeated_keys(self):
        with self.assertRaises(Bad):
            load('{"commit": "a", "commit": "b"}', "x")

    def test_real_plan(self):
        root = re_.ROOT
        plan = load((root / re_.PLAN).read_text(encoding="utf-8"), "plan")
        road = roadmap((root / re_.ROADMAP).read_text(encoding="utf-8"))
        self.assertEqual(plan_errors(plan, road, lambda p: (root / p).read_text(encoding="utf-8")), [])

    def test_windows_arm64_workflow(self):
        yml = (re_.ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        arm = "aarch64-pc-windows-gnullvm"
        for options in ("parts: true", "ext: zip"):
            self.assertIn(f"target: {arm}, os: windows-11-arm, {options}", yml)
        parts = yml.split("\n  test:\n")[1].split("\n  install:\n")[0]
        self.assertIn(f"matrix.target == '{arm}' && 'windows-11-arm'", parts)
        self.assertIn(arm, parts.split("target: [")[1].split("]")[0].split(", "))
        self.assertIn("part: [language, std, graphics]", parts)
        self.assertIn(f"fledge-{arm}", (re_.ROOT / "install.ps1").read_text(encoding="utf-8"))

    def test_benchmarks_before_draft(self):
        # the owner, 22 Dec: lost rows no longer stop the tag; the draft carries the standings (24.2)
        yml = (re_.ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        draft = yml.split("\n  draft:\n")[1]
        standings = draft.index("python3 bench/losses.py > dist/LOSSES.md")
        self.assertLess(standings, draft.index("gh release create"))

    def test_expanded_scope(self):
        plan = load((re_.ROOT / re_.PLAN).read_text(encoding="utf-8"), "plan")
        items = {i["id"]: i for s in plan["stages"].values() for i in s["items"]}
        # Only the matched AI benchmark and the large engine demo may wait for 1.x, and signing (1.0 is a tag only,
        # the owner on 21 Dec).
        self.assertEqual({k for k, i in items.items() if "deferred" in i},
                         {"19.1", "19.2", "20.1", "20.2", "20.3", "23.2"})
        for key in ("04.4", "04.5", "05.4", "05.6", "05.7", "06.5", "06.6", "07.3", "07.5",
                    "09.13", "10.5", "13.4", "14.5", "15.4", "18.5"):
            with self.subTest(item=key):
                self.assertIn("run", items[key]["needs"])
                self.assertNotIn("after", items[key])
        for key in ("14.5", "15.4"):
            self.assertIn("bench", items[key]["needs"])
        for key in ("10.1", "23.1", "24.4"):
            self.assertEqual(items[key]["jobs"], "release")
        jobs = plan["job_lists"]["release"]
        arm = "aarch64-pc-windows-gnullvm"
        self.assertIn(f"build {arm}", jobs)
        self.assertIn(f"install {arm}", jobs)
        for part in ("language", "std", "graphics"):
            self.assertIn(f"test {arm} {part}", jobs)


if __name__ == "__main__":
    unittest.main()
