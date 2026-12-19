#!/usr/bin/env python3
"""Write the Fledge code blocks of the spec pages to files, one per block, and list them.

Usage: spec_snippets.py OUTDIR PAGE.md...
Prints one line per block: `FILE<TAB>EXPECT<TAB>PAGE:LINE`. EXPECT is `ok` (must pass `fledge check`) or,
in spec/codes.md, the code the block must give. Skipped: fences with a language (```text, ```c),
blocks with `...` (a placeholder), and blocks of shell commands (lines starting with `fledge `).
Lines outside top-level items (fn, struct, value struct, enum, const, test, use, link, extern, allow, interface, impl, @) are put into `fn main`.
"""
import os
import re
import sys

ITEM = re.compile(r"^(fn |struct |value struct |enum |const |test |use |link |extern |allow |interface |impl |@)", re.M)


def blocks(text):
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        m = re.match(r"^```(\w*)\s*$", lines[i])
        if not m:
            i += 1
            continue
        start, lang, body = i + 1, m.group(1), []
        i += 1
        while i < len(lines) and not lines[i].startswith("```"):
            body.append(lines[i])
            i += 1
        i += 1
        yield start, lang, "\n".join(body) + "\n"


def wrap(body):
    """Top-level items stay; the statements between them go into `fn main`, in their order."""
    items, stmts, cur = [], [], None
    for line in body.rstrip("\n").split("\n"):
        if line and not line[0].isspace() and not line.startswith("}") and not line.startswith("//"):
            cur = items if ITEM.match(line) else stmts
        (cur if cur is not None else stmts).append(line)
    if not any(l.strip() and not l.strip().startswith("//") for l in stmts):
        return body
    return "\n".join(items) + "\nfn main() {\n" + "".join("\t" + l + "\n" for l in stmts) + "}\n"


def main():
    out, pages = sys.argv[1], sys.argv[2:]
    os.makedirs(out, exist_ok=True)
    n = 0
    for page in pages:
        text = open(page, encoding="utf-8").read()
        code = None
        for start, lang, body in blocks(text):
            if os.path.basename(page) == "codes.md":
                # the heading above the block names the code it must give
                heads = re.findall(r"^## (FDG\d{4})", "\n".join(text.split("\n")[:start]), re.M)
                code = heads[-1] if heads else None
            if lang not in ("", "fdg") or "..." in body or re.match(r"\s*(fledge |\$ )", body):
                continue
            body = wrap(body)
            n += 1
            f = os.path.join(out, f"s{n}.fdg")
            with open(f, "w", encoding="utf-8") as w:
                w.write(body)
            print(f"{f}\t{code or 'ok'}\t{page}:{start}")


main()
