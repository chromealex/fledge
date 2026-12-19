#!/usr/bin/env python3
"""Puts the tables of results.md into README.md here (after <!-- results -->).
Then run bench/marks.py and bench/charts.py on it."""
import os

HERE = os.path.dirname(os.path.abspath(__file__))

res = open(os.path.join(HERE, "results.md")).read()
readme = os.path.join(HERE, "README.md")
s = open(readme).read()
s = s[: s.index("<!-- results -->") + len("<!-- results -->")] + "\n\n" + res.rstrip() + "\n"
open(readme, "w").write(s)
