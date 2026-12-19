"""Tests of tools/release_evidence.py (tests/release_evidence.sh)."""
import copy
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import release_evidence as re_
from release_evidence import Bad, load, plan_errors, roadmap, validate

A, B = "a" * 40, "b" * 40
FILES = {"doc.md": "## Threat model\n", "HANDOFF.md": "The owner moved the demo to 1.x on 19 December."}


def read(p):
    if p not in FILES:
        raise Bad(f"no {p}")
    return FILES[p]


def ci(n):
    return {"headSha": B if n == 2 else A, "jobs": [{"name": "linux", "conclusion": "success"}, {"name": "win", "conclusion": "failure"}, {"name": "mac", "conclusion": ""}]}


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
        (self.dir / f"{name}.log").write_text(text)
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

    def test_ci(self):
        for p, want in (({"run": 2, "jobs": ["linux"]}, "is of commit bbbb"), ({"run": 1, "jobs": ["win"]}, "failure"), ({"run": 1, "jobs": ["mac"]}, "still running"), ({"run": 1, "jobs": ["nosuch"]}, "missing"), ({"run": 1, "jobs": []}, "the jobs that count"), ({"run": "1", "jobs": ["linux"]}, "run number")):
            self.ev["items"]["02.1"] = [{"kind": "ci", **p}]
            self.refused(want)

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

    def test_repeated_keys(self):
        with self.assertRaises(Bad):
            load('{"commit": "a", "commit": "b"}', "x")

    def test_real_plan(self):
        root = re_.ROOT
        plan = load((root / re_.PLAN).read_text(encoding="utf-8"), "plan")
        road = roadmap((root / re_.ROADMAP).read_text(encoding="utf-8"))
        self.assertEqual(plan_errors(plan, road, lambda p: (root / p).read_text(encoding="utf-8")), [])


if __name__ == "__main__":
    unittest.main()
