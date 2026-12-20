#!/usr/bin/env python3
"""Online release check. Install the five initial packages and build again with only vendored sources."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HASHES = {
    "slug": "7d4e7f2a85696963114dcb17e99b38a445357f70afce55f61a3ebfe41fa34c95",
    "fledge_html": "c7456348f988644eb031fa64ab85d90051d2ae381c293f098ef9a3a466adb344",
    "fledge_url": "661d13e6311fce399153a2c868133664081e9496aacf3fbfe69af6a182ea16f8",
    "fledge_fixed": "394f4b73286f4ca9955a80c6fc1fb3af678402299aea8734feff713d55bd5fb8",
    "fledge_vector": "b372dfe5dea9bf4bd0a7a00af90d40df8a0efebb07b32d30d3c6f6c812806d2e",
}
SOURCE = """use slug
use fledge_html as html
use fledge_url as url
use fledge_vector as vector
use fledge_fixed as fixed

fn main() {
    print(url.encode(slug.make("Fledge 1.0!")))
    print(html.escape("a&b"))
    print(fixed.ratio16(3, 2).raw)
    print(int(vector.quat_identity().w))
}
"""
EXPECTED = ["fledge-1-0", "a&amp;b", "98304", "1"]


def check(fledge, work):
    env = dict(os.environ, FLEDGE_HOME=str(work / "cache"), GIT_TERMINAL_PROMPT="0")
    for key in ("FLEDGE_INDEX", "FLEDGE_TOKEN", "FLEDGE_OFFLINE"):
        env.pop(key, None)

    def invoke(*args):
        p = subprocess.run([fledge, *args], env=env, cwd=work, capture_output=True, text=True, timeout=180)
        if p.returncode:
            raise RuntimeError(f"{args}: {p.stdout} {p.stderr}")
        return p.stdout

    print(invoke("--version").strip())
    available = {x["name"] for x in json.loads(invoke("search", ""))["packages"]}
    if not available.issuperset(HASHES):
        raise ValueError(f"missing from public search: {sorted(HASHES.keys() - available)}")
    for name, digest in HASHES.items():
        added = json.loads(invoke("add", name + "@0.1.0"))
        if added["added"] != name or added["version"] != "0.1.0" or added["hash"] != "sha256-" + digest:
            raise ValueError(added)
        print(name, added["hash"], flush=True)
    lock = (work / "fledge.lock").read_bytes()
    (work / "main.fdg").write_text(SOURCE, encoding="utf-8")
    invoke("fmt", "main.fdg")
    invoke("fetch", "--locked")
    invoke("vendor")
    env.update(FLEDGE_HOME=str(work / "empty"), FLEDGE_OFFLINE="1", GIT_ALLOW_PROTOCOL="")
    invoke("fetch", "--locked", "--offline")
    for name, flags in [("fast", []), ("release", ["--release"])]:
        path = work / (name + (".exe" if os.name == "nt" else ""))
        invoke("build", *flags, "main.fdg", "-o", str(path))
        result = subprocess.check_output([path], cwd=work, env=env, text=True, timeout=30)
        if result.splitlines() != EXPECTED:
            raise ValueError(result)
    if (work / "fledge.lock").read_bytes() != lock:
        raise ValueError("the lock changed")
    print("Public index, locked fetch and both offline builds passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/fledge").resolve(), Path(directory))
