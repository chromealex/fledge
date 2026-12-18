import unittest
from release_evidence import validate

HEAD = "a" * 40

def fixture():
    row = lambda: {"status": "pass", "commit": HEAD, "evidence": "test report"}
    return {"commit": HEAD,
            "stages": {f"{i:02}": row() for i in range(1, 25)},
            "desktop_platforms": {p: row() for p in ("linux-x64", "linux-arm64", "macos-arm64", "macos-x64", "windows-x64")},
            "fuzz": {"commit": HEAD, "clean_seconds": 86400, "unresolved_findings": 0, "evidence": "campaign log"}}

class ReleaseEvidenceTests(unittest.TestCase):
    def test_complete(self):
        self.assertEqual(validate(fixture(), HEAD), [])
    def test_stale(self):
        self.assertTrue(validate(fixture(), "b" * 40))
    def test_missing_stage(self):
        data = fixture()
        del data["stages"]["03"]
        self.assertTrue(validate(data, HEAD))
    def test_failed_platform(self):
        data = fixture()
        data["desktop_platforms"]["windows-x64"]["status"] = "fail"
        self.assertTrue(validate(data, HEAD))
    def test_short_fuzz(self):
        data = fixture()
        data["fuzz"]["clean_seconds"] = 86399
        self.assertTrue(validate(data, HEAD))
    def test_unresolved_fuzz(self):
        data = fixture()
        data["fuzz"]["unresolved_findings"] = 1
        self.assertTrue(validate(data, HEAD))
    def test_empty_evidence(self):
        data = fixture()
        data["stages"]["01"]["evidence"] = " "
        self.assertTrue(validate(data, HEAD))
    def test_invalid_root(self):
        self.assertTrue(validate([], HEAD))

if __name__ == "__main__":
    unittest.main()
