"""Benchmark of the module regex: the workloads W.fdg, W.rs, W.c and W.py of this folder (see ../workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run

NOTES = ("A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate; Python re. "
         "ips: count IPv4 addresses with \\b; captures: sum a group over 5xx lines; replace: mask e-mails; "
         "ignorecase: count (?i)timeout|refused. "
         "Other compiled languages: C# System.Text.RegularExpressions with [GeneratedRegex] (source-generated, also under NativeAOT); Java java.util.regex; Kotlin kotlin.text.Regex (java.util.regex underneath); Go regexp (RE2); Swift Regex (the language's own, Swift 5.7+; ips with .wordBoundaryKind(.simple), the \\b of the other engines; NSRegularExpression not used). Zig has no regex in its standard library and is left out. Times are whole processes, so JVM and .NET start-up and JIT warm-up count. ")
run(os.path.dirname(os.path.abspath(__file__)), "regex", NOTES, asm=True)
