#!/usr/bin/env python3
"""Fail-closed release evidence validator. Does not publish or tag."""
import argparse
import json
import re
import subprocess
from pathlib import Path

PLATFORMS = {"linux-x64", "linux-arm64", "macos-arm64", "macos-x64", "windows-x64"}

def validate(data, head):
    errors = []
    if not isinstance(data, dict):
        return ["evidence must be an object"]
    if data.get("commit") != head:
        errors.append("evidence commit differs from release HEAD")
    def check_rows(key, expected):
        rows = data.get(key)
        if not isinstance(rows, dict):
            errors.append(f"{key}: missing evidence map")
            return
        for name in sorted(expected):
            row = rows.get(name)
            if (not isinstance(row, dict) or row.get("status") != "pass"
                    or row.get("commit") != head
                    or not isinstance(row.get("evidence"), str)
                    or not row["evidence"].strip()):
                errors.append(f"{key}/{name}: missing passing evidence for HEAD")
    check_rows("stages", {f"{i:02}" for i in range(1, 25)})
    check_rows("desktop_platforms", PLATFORMS)
    fuzz = data.get("fuzz")
    if (not isinstance(fuzz, dict) or fuzz.get("commit") != head
            or type(fuzz.get("clean_seconds")) is not int
            or fuzz["clean_seconds"] < 86400
            or fuzz.get("unresolved_findings") != 0
            or not isinstance(fuzz.get("evidence"), str)
            or not fuzz["evidence"].strip()):
        errors.append("fuzz: require 24h clean evidence and zero unresolved findings")
    return errors

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", type=Path)
    args = parser.parse_args()
    try:
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        if not re.fullmatch(r"[0-9a-f]{40,64}", head):
            raise ValueError("invalid HEAD")
        if subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], text=True).strip():
            raise ValueError("tracked working tree is dirty")
        errors = validate(json.loads(args.evidence.read_text(encoding="utf-8")), head)
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        errors = [str(exc)]
    print(json.dumps({"status": "fail" if errors else "pass", "errors": errors}, indent=2))
    return int(bool(errors))

if __name__ == "__main__":
    raise SystemExit(main())
