#!/usr/bin/env python3
"""Finds the functions with assembly, vector intrinsics or vector types in the C that Fledge ships and checks that
tests/asm/refs.txt names a plain version of each, or says why it needs none. Usage: scan.py ROOT [--list]"""
import glob, os, re, sys

root = sys.argv[1]
here = os.path.dirname(os.path.abspath(__file__))
# assembly; x86 intrinsics and types; NEON intrinsics and types; ARM CRC; compiler vector types and builtins
VEC = re.compile(r"\b__asm__\b|\b__asm\b|\basm\b\s*(?:volatile|goto|\()|\b_mm(?:256|512)?_\w+|\b__m(?:64|128|256|512)\w*\b|\b_(?:xgetbv|pext|pdep|mulx|lzcnt|tzcnt|bextr)\w*\s*\("
                 r"|\bv[a-z][a-z0-9]*q?(?:_[a-z0-9]+)*_(?:[uspfm](?:8|16|32|64|128)|bf16)(?:_x[234])?\b"
                 r"|\b(?:u?int|float|poly|bfloat)(?:8|16|32|64|128)x\d+(?:x\d)?_t\b|\bsv[a-z]+_\w+\s*\(|\b__(?:crc32|arm_|yield|wfe|sev)\w*\s*\("
                 r"|\bvector_size\b|\bext_vector_type\b|\b__builtin_(?:ia32|neon|aarch64|arm|shufflevector|convertvector|shuffle)\w*")
WORD = re.compile(r"[A-Za-z_]\w*")


def blank(text):
    """the text with comments and strings as spaces, so that lines keep their numbers"""
    return re.sub(r"//[^\n]*|/\*.*?\*/|\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])+'", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text, flags=re.S)


def functions(path):
    """name -> first line with vector code. A name is that of the function or macro around it; `file` outside of any."""
    text = blank(open(path, encoding="utf-8", errors="replace").read())
    found, types = {}, set(re.findall(r"typedef[^;]*?\b(\w+)\s+__attribute__\(\((?:ext_)?vector_(?:size|type)", text))
    own = re.compile(r"\b(?:%s)\b" % "|".join(types)) if types else None
    name, depth, macro, head = "file", 0, None, ""
    early = 0  # line of a hit in a head whose name is not known yet: `static uint8x8_t f(uint8x8_t a)` before its {
    for i, line in enumerate(text.split("\n"), 1):
        if macro is None and re.match(r"\s*#", line):
            m = re.match(r"\s*#\s*define\s+(\w+)", line)
            macro = (name if depth else m.group(1)) if m else ""
        where = macro if macro is not None else None
        if where is None and depth == 0:
            head += " " + line
            m = re.search(r"(\w+)\s*\((?:[^()]|\([^()]*\))*\)\s*\{", re.sub(r"__attribute__\s*\(\((?:[^()]|\([^()]*\))*\)\)", " ", head))
            if m:
                name = m.group(1)
                if early:
                    found.setdefault(name, early)
                early = 0
            elif not line.strip() or line.rstrip().endswith((";", "}")):
                name = "file"
        hit = VEC.search(line) or (own and own.search(line))
        if hit and "typedef" not in line:
            at = where if where is not None else name
            if where is None and name == "file" and depth == 0 and not line.rstrip().endswith((";", "}")):
                early = early or i
            elif where != "" or not re.match(r"\s*#\s*(?:if|elif|include|undef|endif|else|pragma)", line):
                found.setdefault(at, i)
        if macro is not None:
            if not line.rstrip().endswith("\\"):
                macro = None
            continue
        if where is None:
            depth = max(0, depth + line.count("{") - line.count("}"))
            if depth == 0 and ("}" in line or ";" in line):
                if early:
                    found.setdefault("file", early)
                head, name, early = "", "file", 0
    return found


files = [f for p in ("src/*.c", "src/*.h", "std/*.c", "std/**/*.c", "std/**/*.h") for f in glob.glob(os.path.join(root, p), recursive=True)]
files = sorted({os.path.relpath(f, root).replace(os.sep, "/") for f in files})
for f in list(files):  # vendored files that they include
    for inc in re.findall(r'#\s*include\s+"([^"]+)"', open(os.path.join(root, f), encoding="utf-8").read()):
        v = "vendor/" + inc
        if os.path.exists(os.path.join(root, v)) and v not in files:
            files.append(v)
refs, bad = {}, 0
for line in open(os.path.join(here, "refs.txt")):
    if line.strip() and not line.startswith("#"):
        f, fn, rest = line.split(None, 2)
        refs[f, fn] = rest.strip()
plain = set(re.findall(r"^fn (\w+)", open(os.path.join(here, "ref.fdg")).read(), re.M))
test = open(os.path.join(here, "diff.fdg")).read()
shown = 0
for f in files:
    for fn, line in functions(os.path.join(root, f)).items():
        ref = refs.get((f, fn), refs.get((f, "*")))
        shown += 1
        if "--list" in sys.argv:
            print(f"{f}:{line} {fn}: {ref}")
        if ref is None:
            print(f"FAIL {f}:{line}: {fn} has assembly or vector code and no plain version. Add one to tests/asm/ref.fdg, "
                  f"a test of both to tests/asm/diff.fdg, and a line to tests/asm/refs.txt (see tests/asm/README.md)")
            bad = 1
for (f, fn), ref in refs.items():
    if not ref.startswith("exempt: "):
        if ref not in plain:
            print(f"FAIL refs.txt: {fn}: ref.fdg has no function {ref}")
            bad = 1
        elif f"ref.{ref}(" not in test:
            print(f"FAIL refs.txt: {fn}: diff.fdg never calls ref.{ref}")
            bad = 1
if shown < 10:
    print(f"FAIL scan.py found only {shown} functions: its patterns no longer match")
    bad = 1
sys.exit(bad)
