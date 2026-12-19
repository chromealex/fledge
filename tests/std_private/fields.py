#!/usr/bin/env python3
"""Every field of a public struct in std/ is on the module's page (a promise of 1.0), or named in
tests/std_private/fields.txt as one that may change. A `_` at the start of a name counts for nothing."""
import re, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent.parent
own, bad = {}, []
for n, line in enumerate((root / "tests/std_private/fields.txt").read_text(encoding="utf-8").splitlines(), 1):
    if line.strip() and not line.startswith("#"):
        name, _, fields = line.partition(": ")
        own[name] = set(fields.split())
seen = {}
for f in sorted((root / "std").glob("*.fdg")):
    m = f.stem
    page = (root / f"spec/modules/{m}.md").read_text(encoding="utf-8")
    code = "\n".join(re.findall(r"```.*?```|`[^`\n]+`", page, re.S))
    for name, body in re.findall(r"^(?:value )?struct (\w+)(?:\[[^\]\n]*\])? \{(.*?)^\}", f.read_text(encoding="utf-8"), re.M | re.S):
        if name.startswith("_"):
            continue
        s = f"{m}.{name}"
        fields = re.findall(r"^\t(\w+): ", body, re.M)
        seen[s] = {x.lstrip("_") for x in fields}
        for x in fields:
            if x.lstrip("_") in own.get(s, set()):
                continue
            # a name of one or two letters is in many examples: it counts only as `.x`, `x:`, `x` alone or in a list in {}
            found = rf"\.{x}\b|\b{x}:|`{x}`|\{{[^{{}}()]*\b{x}\b[^{{}}()]*\}}" if len(x) < 3 else rf"\b{x}\b"
            if x.startswith("_") or not re.search(found, code):
                bad.append(f"{s}.{x} is not on spec/modules/{m}.md: document it, or name it in tests/std_private/fields.txt")
for s, fields in own.items():
    for x in sorted(fields - seen.get(s, set())):
        bad.append(f"tests/std_private/fields.txt: {s} has no field {x}")
for b in bad:
    print("FAIL", b)
sys.exit(bool(bad))
