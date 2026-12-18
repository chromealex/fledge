#!/usr/bin/env python3
"""Rewrites Fledge code into the proposed compact syntax (branch claude/tokens-syntax):
zero fields left out of struct literals, field-init shorthand, grouped field and parameter types, x++ / x--.

  compact.py IN.fdg OUT.fdg      (indentation of 4 spaces or tabs is kept as it is)
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import proposals as P  # noqa: E402

STEPS = [P.p_zero_fields, P.p_field_init, P.p_grouped_types, P.p_incr]


def to_compact(src):
    spaces = bool(re.search(r"(?m)^    \S", src))
    if spaces:
        src = re.sub(r"(?m)^((?:    )+)", lambda m: "\t" * (len(m.group(1)) // 4), src)
    for f in STEPS:
        src = f(src)
    if spaces:
        src = re.sub(r"(?m)^(\t+)", lambda m: "    " * len(m.group(1)), src)
    return src


if __name__ == "__main__":
    open(sys.argv[2], "w").write(to_compact(open(sys.argv[1]).read()))
