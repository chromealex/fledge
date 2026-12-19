"""Benchmark of the module regex: the workloads W.fdg, W.rs, W.c and W.py of this folder (see ../workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run

NOTES = ("A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate; Python re. "
         "ips: count IPv4 addresses with \\b; captures: sum a group over 5xx lines; replace: mask e-mails; "
         "ignorecase: count (?i)timeout|refused. ips and ignorecase count with regex.count in Fledge, as Rust's "
         "find_iter().count() (before 18 December 2026 len(regex.find_all(...)), which makes every match).")
run(os.path.dirname(os.path.abspath(__file__)), "regex", NOTES, asm=True)
