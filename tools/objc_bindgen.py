#!/usr/bin/env python3
"""Fledge bindings of Apple frameworks (Objective-C), from the SDK headers.

    python3 tools/objc_bindgen.py -f Metal -p MTL [-f MetalKit -p MTK] [--only MTLDevice,MTLBuffer] -o mtl.fdg

clang dumps the declarations whose names contain a prefix (-Xclang -ast-dump=json -ast-dump-filter=PREFIX); a small
Objective-C probe, compiled for arm64 and for x86-64 but not run, gives the layout of every struct (@encode, sizeof) and the value of every
enum constant. The output is one Fledge file that uses the standard module `objc`:

- each method of the chosen classes and protocols becomes `fn selector_parts(o: objc.id, ...)` over an `extern fn` of
  objc_msgSend with that signature; class methods are `fn Class_selector(...)`; on a clash of names with other
  types the class name goes in front;
- property getters and setters are methods (`label(o)`, `setLabel(o, s)`);
- a result that is an object is an `objc.id` that the region of the caller releases, by the rules of ARC: the family of
  the method (alloc, new, copy, mutableCopy, init) or the attribute that overrides it;
- enum constants become `const`; C structs become Fledge structs, and messages that take or return them by value get
  their fields as the ABI wants them: arm64 of Apple, or x86-64 System V behind `if target.arch == "x86_64"` where
  the two differ;
- a protocol method gets `fn Protocol_method(class, f)`, which adds f as that method to a class of your own
  (objc.subclass), with the right type encoding.

Integers are `long` on the Fledge side (NSUInteger too), BOOL is `bool`, CGFloat `f64`, objects, classes
and blocks `objc.id`, selectors and pointers `ptr`, `const char *` `str`. Methods with types that cannot be expressed (variadic,
unions, structs of mixed int and float fields) are left out and listed at the end of the file.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile

# words of the lexer (src/lexer.rs KEYWORDS); names of built-ins are fine for module functions and parameters
KEYWORDS = {"fn", "struct", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break", "continue",
            "assert", "true", "false", "match", "main"}

SCALARS = {
    "void": ("void", "v"), "bool": ("bool", "B"), "_Bool": ("bool", "B"), "BOOL": ("bool", "B"),
    "signed char": ("i8", "c"), "char": ("i8", "c"), "unsigned char": ("u8", "C"),
    "short": ("i16", "s"), "unsigned short": ("u16", "S"),
    "int": ("int", "i"), "unsigned int": ("u32", "I"),
    "long": ("long", "q"), "long long": ("long", "q"), "unsigned long": ("u64", "Q"),
    "unsigned long long": ("u64", "Q"), "float": ("f32", "f"), "double": ("f64", "d"),
}
# how a C scalar shows on the Fledge side of a wrapper, and in an `extern fn`
FACE = {"i8": "int", "u8": "int", "i16": "int", "u16": "int", "int": "int", "u32": "long", "long": "long",
        "u64": "long", "f32": "f32", "f64": "f64", "bool": "bool", "ptr": "ptr", "str": "str"}
ENC_LEAF = {"c": "i8", "C": "u8", "s": "i16", "S": "u16", "i": "int", "I": "u32", "l": "int", "L": "u32",
            "q": "long", "Q": "u64", "f": "f32", "d": "f64", "B": "bool", "^": "ptr", "*": "ptr", "@": "ptr",
            "#": "ptr", ":": "ptr"}
SIZES = {"i8": 1, "u8": 1, "bool": 1, "i16": 2, "u16": 2, "int": 4, "u32": 4, "f32": 4, "long": 8, "u64": 8,
         "f64": 8, "ptr": 8}


def dump(frameworks, prefix, sdk_flags):
    """Declarations whose name contains prefix, as a list of JSON objects."""
    with tempfile.NamedTemporaryFile("w", suffix=".m", delete=False) as f:
        for fw in frameworks:
            f.write(f"#import <{fw}/{fw}.h>\n")
        name = f.name
    try:
        out = subprocess.run(["clang", "-x", "objective-c", "-fsyntax-only", *sdk_flags, "-Xclang", "-ast-dump=json",
                              "-Xclang", f"-ast-dump-filter={prefix}", name], capture_output=True, text=True)
    finally:
        os.unlink(name)
    if out.returncode != 0 and not out.stdout:
        sys.exit(f"clang failed: {out.stderr[:2000]}")
    s, d, i, objs = out.stdout, json.JSONDecoder(), 0, []
    while True:
        while i < len(s) and s[i].isspace():
            i += 1
        if i >= len(s):
            break
        o, i = d.raw_decode(s, i)
        objs.append(o)
    return objs


def clean(t):
    t = re.sub(r"\b(_Nonnull|_Nullable|_Null_unspecified|__kindof|__strong|__weak|__unsafe_unretained|"
               r"__autoreleasing|_Nullable_result|__unused|nonnull|nullable)\b", "", t)
    return " ".join(t.split()).replace(" *", "*").replace("* ", "*").strip()


class Gen:
    def __init__(self, a):
        self.a = a
        self.ifaces, self.protos, self.enums, self.records, self.typedefs = {}, {}, {}, {}, {}
        self.consts = {}  # enum name -> [constant names]
        self.functions = {}  # C functions
        self.const_order = []
        self.skipped = []

    def load(self, objs):
        for o in objs:
            k, n = o["kind"], o.get("name", "")
            if k in ("ObjCInterfaceDecl", "ObjCProtocolDecl") and o.get("inner"):
                # the definition, not a forward declaration
                m = self.ifaces if k == "ObjCInterfaceDecl" else self.protos
                if len(o["inner"]) > len(m.get(n, {}).get("inner", [])):
                    m[n] = o
            elif k == "EnumDecl":
                cs = [x["name"] for x in o.get("inner", []) if x["kind"] == "EnumConstantDecl"]
                if n and o.get("fixedUnderlyingType"):
                    self.enums[n] = o["fixedUnderlyingType"]
                if cs and n not in self.consts:
                    self.consts[n or f"_anon{len(self.consts)}"] = cs
            elif k == "RecordDecl" and o.get("completeDefinition"):
                self.records[o["id"]] = o
                if n:
                    self.records[n] = o
            elif k == "TypedefDecl":
                self.typedefs[n] = o
            elif k == "FunctionDecl" and not o.get("inline") and o.get("storageClass") != "static":
                self.functions.setdefault(n, o)

    # ---- types
    def struct_name(self, t):
        """The struct of a type name (MTLSize, struct CGSize), or None."""
        n = t.replace("struct ", "").strip()
        if n in self.records and self.records[n].get("tagUsed", "struct") == "struct":
            return n
        td = self.typedefs.get(n)
        if td:
            for x in td.get("inner", []):
                tag = x.get("ownedTagDecl") or x.get("decl")
                if tag and tag.get("kind") == "RecordDecl" and tag.get("id") in self.records:
                    return n
                for y in x.get("inner", []):
                    d = y.get("decl")
                    if d and d.get("kind") == "RecordDecl" and (d.get("id") in self.records or d.get("name") in self.records):
                        return n
            q = td["type"].get("qualType", "")
            if q.startswith("struct ") and q[7:] in self.records:
                return n
        return None

    def kind(self, ty):
        """('scalar', c) | ('ptr',) | ('str',) | ('struct', name) | None for a clang type."""
        q = clean(ty.get("qualType", ""))
        d = clean(ty.get("desugaredQualType", q))
        if "(*)" in d:
            return ("ptr",)
        if "^" in d:
            return ("obj",)  # a block
        for t in (q, d):
            if t.startswith("id<") or t in ("id", "Class", "instancetype") or t.startswith("Class<"):
                return ("obj",)
            if t == "SEL":
                return ("ptr",)
        if q.endswith("*") or d.endswith("*"):
            if d in ("const char*",):
                return ("str",)
            base = re.sub(r"<.*>", "", d[:-1]).replace("const ", "").strip()
            # a pointer to an instance of an Objective-C class: NSString*, MTLRenderPassDescriptor*
            if re.fullmatch(r"[A-Z]\w*", base) and not self.struct_name(base) and base not in self.typedefs:
                return ("obj",)
            return ("ptr",)
        if d.startswith("enum "):
            self.used_enums.add(d[5:])
            u = self.enums.get(d[5:])
            if u:
                return self.kind(u)
            return ("scalar", "int")
        if d in SCALARS:
            return ("scalar", SCALARS[d][0])
        if q in SCALARS:
            return ("scalar", SCALARS[q][0])
        for t in (q, d):
            s = self.struct_name(t)
            if s:
                self.used_structs.add(s)
                return ("struct", s)
        if d.startswith("union ") or "[" in d:
            return None
        return None


class Probe:
    """Struct layouts and enum values, from the compiler itself. It only compiles, and they are read from the assembly:
    a program for arm64 does not run on an Intel Mac, and one for Intel has other encodings (BOOL)."""

    def __init__(self, frameworks, structs, consts, sdk_flags):
        lines = ["#import <Foundation/Foundation.h>"] + [f"#import <{fw}/{fw}.h>" for fw in frameworks]
        for s in structs:
            lines.append(f"const long long probe_S_{s} = sizeof({s}); const char probe_E_{s}[] = @encode({s});")
        for c in consts:
            lines.append(f"const long long probe_C_{c} = (long long){c};")
        d = tempfile.mkdtemp()
        src, asm = os.path.join(d, "probe.m"), os.path.join(d, "probe.s")
        open(src, "w").write("\n".join(lines))
        for _ in range(5):
            r = subprocess.run(["clang", "-w", "-ferror-limit=0", *sdk_flags, "-S", src, "-o", asm], capture_output=True, text=True)
            if r.returncode == 0:
                break
            # drop the constants clang rejects (unavailable on this platform), and try again
            bad = set(re.findall(r"probe\.m:(\d+):\d+: error", r.stderr))
            if not bad:
                sys.exit(f"probe failed: {r.stderr[:3000]}")
            lines = [l if str(i) not in bad else "" for i, l in enumerate(lines, 1)]
            open(src, "w").write("\n".join(lines))
        else:
            sys.exit(f"probe failed: {r.stderr[:3000]}")
        out = open(asm).read()
        val = {m[1]: int(m[2]) for m in re.finditer(r"^_probe_([SC]_\w+):.*\n\s*\.quad\s+(-?\d+)", out, re.M)}
        enc = {m[1]: m[2] for m in re.finditer(r'^_probe_E_(\w+):.*\n\s*\.asciz\s+"([^"]*)"', out, re.M)}
        self.structs = {s: (val["S_" + s], enc[s]) for s in structs if "S_" + s in val}
        self.consts = {c: val["C_" + c] for c in consts if "C_" + c in val}


def same_on_intel(arm, intel):
    """Stops when a struct or constant of the bindings is another one on x86-64. BOOL is a C bool on arm64 and a signed
    char there: both take one byte and hold 0 or 1, so that difference does not count."""
    bad = []
    for kind, p, q in [("struct", arm.structs, intel.structs), ("constant", arm.consts, intel.consts)]:
        for n in sorted(set(p) | set(q)):
            x, y = p.get(n), q.get(n)
            if kind == "struct" and x and y:  # the encoding is {Name=fields}
                x = (x[0], re.sub(r"=.*", lambda m: m[0].replace("B", "c"), x[1]))
            if x != y:
                bad.append(f"  {kind} {n}: arm64 {p.get(n, 'has none')}, x86-64 {q.get(n, 'has none')}")
    if bad:
        sys.exit("objc_bindgen: not the same on arm64 and x86-64, and one file can't serve both:\n" + "\n".join(bad))


def parse_enc(e, i=0):
    """Leaves of an @encode of a struct: [(type, None)] in order, nested structs flattened."""
    leaves = []
    assert e[i] == "{"
    i = e.index("=", i) + 1
    while e[i] != "}":
        if e[i] == "{":
            sub, i = parse_enc(e, i)
            leaves += sub
        elif e[i] == "^":
            leaves.append("ptr")
            i += 1
            # skip the pointee
            if e[i] == "{":
                depth = 0
                while True:
                    depth += {"{": 1, "}": -1}.get(e[i], 0)
                    i += 1
                    if depth == 0:
                        break
            else:
                i += 1
        elif e[i] == "[" or e[i] == "(" or e[i] == "b":
            raise ValueError("arrays, unions and bit fields")
        else:
            leaves.append(ENC_LEAF[e[i]])
            i += 1
    return leaves, i + 1


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("-f", "--framework", action="append", required=True)
    ap.add_argument("-p", "--prefix", action="append", required=True, help="names to take: MTL, MTK, NS, CA")
    ap.add_argument("--only", default="", help="classes and protocols, comma-separated; default all with a prefix")
    ap.add_argument("--implement", default="", help="protocols to implement in Fledge besides *Delegate, *DataSource")
    ap.add_argument("--enums", default="", help="enums whose constants to give besides those in the types of methods")
    ap.add_argument("--all-constants", action="store_true", help="the constants of every enum with a prefix")
    ap.add_argument("--functions", default="", help="C functions, such as MTLCreateSystemDefaultDevice")
    ap.add_argument("--sdk", default="macosx", help="macosx, iphoneos, iphonesimulator")
    ap.add_argument("-o", "--out", required=True)
    a = ap.parse_args()
    sdk = subprocess.run(["xcrun", "--sdk", a.sdk, "--show-sdk-path"], capture_output=True, text=True).stdout.strip()
    sdk_flags = ["-isysroot", sdk] if sdk else []
    if a.sdk == "iphoneos":
        sdk_flags += ["-target", "arm64-apple-ios15.0"]
    elif a.sdk == "iphonesimulator":
        sdk_flags += ["-target", "arm64-apple-ios15.0-simulator"]
    else:
        sdk_flags += ["-target", "arm64-apple-macos12.0"]

    g = Gen(a)
    g.used_structs, g.used_enums = set(), set()
    for p in a.prefix + ["CG", "NSRange", "NSInteger", "NSUInteger"]:
        g.load(dump(a.framework, p, sdk_flags))
    want = [x for x in a.only.split(",") if x]
    if not want:
        want = sorted(n for n in list(g.ifaces) + list(g.protos) if any(n.startswith(p) for p in a.prefix))
    # bases and protocols with one of the prefixes come along
    todo, take = list(want), []
    while todo:
        n = todo.pop(0)
        if n in take:
            continue
        o = g.ifaces.get(n) or g.protos.get(n)
        if not o:
            print(f"objc_bindgen: no class or protocol {n}", file=sys.stderr)
            continue
        take.append(n)
        rel = [p.get("name", "") for p in o.get("protocols", [])] + ([o["super"].get("name", "")] if o.get("super") else [])
        todo += [r for r in rel if any(r.startswith(p) for p in a.prefix)]

    # every method once per (class, selector)
    methods = []  # (owner, is_proto, decl)
    for n in take:
        o = g.ifaces.get(n) or g.protos.get(n)
        seen = set()
        for x in o["inner"]:
            if x["kind"] != "ObjCMethodDecl":
                continue
            key = (x["name"], x.get("instance", False))
            if key in seen:
                continue
            seen.add(key)
            methods.append((n, n in g.protos and n not in g.ifaces, x))

    # types of every method; structs found on the way
    typed = []
    for owner, proto, x in methods:
        if x.get("variadic"):
            g.skipped.append(f"{owner} {x['name']}: variadic")
            continue
        ps = [p for p in x.get("inner", []) if p["kind"] == "ParmVarDecl"]
        kinds = [g.kind(p["type"]) for p in ps]
        r = g.kind(x["returnType"])
        if r is None or any(k is None for k in kinds):
            bad = [p["type"].get("qualType") for p, k in zip(ps, kinds) if k is None] + ([x["returnType"].get("qualType")] if r is None else [])
            g.skipped.append(f"{owner} {x['name']}: type {bad[0]}")
            continue
        typed.append((owner, proto, x, ps, kinds, r))

    probe_consts = []
    for e, cs in g.consts.items():
        if e in g.used_enums or (a.all_constants and any(c.startswith(p) for p in a.prefix for c in cs[:1])):
            probe_consts += cs
    for e in a.enums.split(","):
        if e and e not in g.used_enums:
            probe_consts += g.consts.get(e, [])
    pr = Probe(a.framework, sorted(g.used_structs), probe_consts, sdk_flags)
    if a.sdk != "iphoneos":  # Macs and the simulator also run on Intel, and the bindings are one file for both
        intel = [f.replace("arm64-", "x86_64-") for f in sdk_flags]
        same_on_intel(pr, Probe(a.framework, sorted(g.used_structs), probe_consts, intel))
    layout = {}
    for s in sorted(g.used_structs):
        if s not in pr.structs:
            continue
        size, enc = pr.structs[s]
        try:
            leaves, _ = parse_enc(enc)
        except (ValueError, KeyError):
            continue
        layout[s] = (size, enc, leaves)

    out = Out(g, layout, a)
    for t in typed:
        out.method(*t)
    for n in a.functions.split(","):
        if n:
            out.function(n)
    text = out.render(pr.consts, probe_consts, a)
    open(a.out, "w").write(text)
    print(f"objc_bindgen: {a.out}: {out.count} functions, {len(out.structs)} structs, "
          f"{len([c for c in probe_consts if c in pr.consts])} constants, {len(g.skipped)} skipped", file=sys.stderr)


def fname(n):
    n = n.strip(":").replace(":", "_")
    if n in KEYWORDS:
        n += "_"
    return n


def field(n):
    n = n.lstrip("_") or "v"  # a name with _ in front is private to its file
    return n + "_" if n in KEYWORDS else n


def pname(n):
    return n + "_" if n in KEYWORDS or not n else n


class Out:
    def __init__(self, g, layout, a):
        self.g, self.layout, self.a = g, layout, a
        self.externs = {}  # signature -> name
        self.funcs = {}  # name -> (signature key, text)
        self.later = []  # (owner, name, sigkey, text) for clashes
        self.structs = {}
        self.count = 0
        self.blocks = {}

    def fields(self, s):
        """Fledge struct for C struct s: [(name, type)] where type is a scalar face or another struct."""
        rec = self.g.records.get(s)
        if rec is None:
            td = self.g.typedefs.get(s)
            if td:
                for x in td.get("inner", []):
                    tag = x.get("ownedTagDecl") or {}
                    if tag.get("id") in self.g.records:
                        rec = self.g.records[tag["id"]]
                    for y in x.get("inner", []):
                        d = y.get("decl") or {}
                        rec = rec or self.g.records.get(d.get("id")) or self.g.records.get(d.get("name"))
                q = td["type"].get("qualType", "")
                if rec is None and q.startswith("struct "):
                    rec = self.g.records.get(q[7:])
        fs = []
        for f in (rec or {}).get("inner", []):
            if f["kind"] != "FieldDecl":
                continue
            k = self.g.kind(f["type"])
            if k is None:
                return None
            if k[0] == "struct":
                if self.fields(k[1]) is None:
                    return None
                fs.append((field(f["name"]), k[1]))
            elif k[0] == "scalar":
                fs.append((field(f["name"]), FACE[k[1]]))
            else:
                fs.append((field(f["name"]), "ptr"))
        if not fs:
            return None
        self.structs[s] = fs
        return fs

    def paths(self, s, base):
        """Leaf expressions of a struct value: [(expr, face type)]."""
        v = []
        for n, t in self.fields(s):
            if t in self.layout or t in self.structs or (t not in FACE.values()):
                v += self.paths(t, f"{base}.{n}")
            else:
                v.append((f"{base}.{n}", t))
        return v

    # ---- the calling conventions of arm64 (Apple) and x86-64 (System V), for structs by value

    def leaves_at(self, s):
        """[(offset, leaf type)] of struct s by natural alignment, or None when that does not give its size."""
        if s not in self.layout or self.fields(s) is None:
            return None
        size, enc, leaves = self.layout[s]
        off, v, al = 0, [], 1
        for l in leaves:
            n = SIZES[l]
            off = (off + n - 1) // n * n
            v.append((off, l))
            off += n
            al = max(al, n)
        return v if (off + al - 1) // al * al == size else None

    def words(self, s):
        """The eightbytes of struct s: [(class 'int' or 'sse', [(leaf index, offset in the word, type)])]."""
        la = self.leaves_at(s)
        ws = [[] for _ in range((self.layout[s][0] + 7) // 8)]
        for i, (o, t) in enumerate(la):
            ws[o // 8].append((i, o % 8, t))
        return [("sse" if w and all(t in ("f32", "f64") for _, _, t in w) else "int", w) for w in ws]

    def int_word(self, w, exprs):
        """A long expression of an integer eightbyte from the leaf expressions, or None (a float in it)."""
        parts = []
        for i, o, t in w:
            if t in ("f32", "f64"):
                return None
            e = exprs[i]
            n = SIZES[t]
            if t == "bool":
                v = f"(match {e} {{ true => long(1), false => long(0) }})"
            elif t == "ptr":
                return None  # Fledge has no number of a ptr
            elif n == 8:
                v = f"long({e})"
            else:
                v = f"(long({e}) & {(1 << n * 8) - 1})"
            parts.append(v if o == 0 else f"({v} << {o * 8})")
        if not parts:
            return "long(0)"
        return " | ".join(parts) if len(parts) > 1 else parts[0]

    def word_arg(self, cls, w, exprs):
        """(C type, expression) of one eightbyte passed in a register or a stack slot, or None."""
        if cls == "int":
            e = self.int_word(w, exprs)
            return None if e is None else ("long", e)
        if len(w) == 1 and w[0][1] == 0:
            return (w[0][2], exprs[w[0][0]])
        return None  # two f32 in one register: not expressible

    def arm64_struct(self, s, exprs):
        """[(C type, expression)] of struct s as an argument on arm64, pre-statements, or None."""
        size, enc, leaves = self.layout[s]
        if all(l in ("f32", "f64") for l in leaves) and len(set(leaves)) == 1 and len(leaves) <= 4:
            return [(l, e) for l, e in zip(leaves, exprs)], []
        if size > 16:
            if len(set(leaves)) != 1:
                return None
            item = {"f64": "f64", "f32": "f32", "u64": "u64", "long": "long", "int": "int", "u32": "u32", "ptr": "u64"}.get(leaves[0])
            if item is None:
                return None
            return [(f"[{item}]", "ARRAY")], [item]
        v = []
        for cls, w in self.words(s):
            e = self.int_word(w, exprs)
            if e is None:
                return None
            v.append(("long", e))
        return v, []

    def lower_args(self, arch, items, ints):
        """C parameters and arguments of a message on `arch`. items: (kind, type, Fledge expression) per argument;
        ints: integer registers taken already (receiver, selector, a result address). Gives (params, args, pre,
        ints used, floats used, stack used) or a reason to leave the method out."""
        fps, reg, stack, pre = 0, [], [], []
        if arch == "arm64":
            wide = True
            for kind, t, e in items:
                if kind == "scalar":
                    ct = "long" if t == "u64" else t
                    fps += ct in ("f32", "f64")
                    ints += ct not in ("f32", "f64")
                    wide &= ct in ("long", "f64")
                    reg.append((ct, e))
                elif kind == "struct":
                    exprs = [x for x, _ in self.paths(t, e)]
                    lw = self.arm64_struct(t, exprs)
                    if lw is None:
                        return f"struct {t}"
                    vals, arr = lw
                    if arr:
                        conv = (lambda x: f"u64({x})") if arr[0] == "u64" else (lambda x: x)
                        tmp = f"_{e}"
                        pre.append(f"\tlet {tmp}: [{arr[0]}] = [{', '.join(conv(x) for x in exprs)}]")
                        vals = [(vals[0][0], tmp)]
                    for ct, x in vals:
                        fps += ct in ("f32", "f64")
                        ints += ct not in ("f32", "f64")
                        wide &= ct in ("long", "f64") or ct.startswith("[")
                    reg += vals
                else:
                    ints += 1
                    reg.append((t, e))
            if fps > 8 or (ints > 8 and not wide):
                return "arguments on the stack"
            return [c for c, _ in reg], [x for _, x in reg], pre, ints, fps, ints > 8
        # x86-64
        for kind, t, e in items:
            if kind == "scalar":
                ct = "long" if t == "u64" else t
                if ct in ("f32", "f64"):
                    (reg if fps < 8 else stack).append((ct, e))
                    fps += fps < 8
                else:
                    (reg if ints < 6 else stack).append((ct, e))
                    ints += ints < 6
            elif kind == "struct":
                exprs = [x for x, _ in self.paths(t, e)]
                if self.leaves_at(t) is None:
                    return f"struct {t}"
                ws = [self.word_arg(c, w, exprs) for c, w in self.words(t)]
                if any(w is None for w in ws):
                    return f"struct {t}"
                ni = sum(1 for c, _ in ws if c == "long")
                ns = len(ws) - ni
                if self.layout[t][0] <= 16 and ints + ni <= 6 and fps + ns <= 8:
                    reg += ws
                    ints += ni
                    fps += ns
                else:
                    stack += ws
            else:
                (reg if ints < 6 else stack).append((t, e))
                ints += ints < 6
        if stack:
            # every register of both kinds taken, so the rest goes on the stack in order, a slot each
            reg += [("long", "0")] * (6 - ints) + [("f64", "0.0")] * (8 - fps)
        v = reg + stack
        return [c for c, _ in v], [x for _, x in v], pre, ints, fps, bool(stack)

    def read_leaf(self, t, slot, off, word=None):
        """A field of a struct result: leaf type t at byte off of word `slot` of the array v (or the long `word`)."""
        if t == "f64":
            return f"objc.f64_at(v, {slot})"
        if t == "f32":
            return f"objc.f32_at(v, {slot}, {off // 4})"
        w = word or f"long(v[{slot}])"
        n = SIZES[t]
        x = w if off == 0 else f"({w} >> {off * 8})"
        if n < 8:
            x = f"({x} & {(1 << n * 8) - 1})"
        if t in ("i8", "i16", "int"):
            b = 1 << (n * 8 - 1)
            x = f"(({x} ^ {b}) - {b})"
        if t == "bool":
            return f"{x} != 0"
        return f"int({x})" if FACE[t] == "int" else x

    def ret_plan(self, arch, s):
        """How struct s comes back on arch: (mode, [slot of each word]) with mode long, regs, mem or stret; or None."""
        la = self.leaves_at(s)
        if la is None or any(t == "ptr" for _, t in la):
            return None
        size, enc, leaves = self.layout[s]
        ws = self.words(s)
        if arch == "arm64":
            if all(l in ("f32", "f64") for l in leaves) and len(set(leaves)) == 1 and len(leaves) <= 4:
                return ("hfa", None)
            if size <= 8 and all(c == "int" for c, _ in ws):
                return ("long", [0])
            if size <= 16:
                return ("regs", [0, 1])
            return ("mem", list(range(len(ws))))
        if size <= 8 and all(c == "int" for c, _ in ws):
            return ("long", [0])
        if size <= 16:
            slots, i, f = [], 0, 2
            for c, w in ws:
                if c == "int":
                    slots.append(i)
                    i += 1
                else:
                    slots.append(f)
                    f += 1
            return ("regs", slots)
        return ("stret", list(range(len(ws))))

    def body(self, arch, recv, sel_expr, items, ret):
        """The lines of a wrapper on arch: ret is ('void',) | ('value', C type, wrap) | ('struct', s); or a reason."""
        if ret[0] != "struct":
            lw = self.lower_args(arch, items, 2)
            if isinstance(lw, str):
                return lw
            cps, args, pre, *_, stack = lw
            c_ret = "void" if ret[0] == "void" else ret[1]
            sym = "objc_msgSend"
            if ret[0] == "value" and ret[2] == "objc.take({})" and not stack:
                # a +0 object: claimed from the autorelease pool on return, so it is never put there (std/objc.c)
                sym, ret = "fdg_objc_msg_claim", ("value", ret[1], "objc.own({})")
            call = f"{self.ext(['objc.id', 'ptr'] + cps, c_ret, sym)}({', '.join([recv, sel_expr] + args)})"
            if ret[0] == "void":
                return pre + [f"\t{call}"]
            return pre + [f"\treturn {ret[2].format(call)}"]
        s = ret[1]
        plan = self.ret_plan(arch, s)
        if plan is None:
            return f"returns struct {s}"
        mode, slots = plan
        lines = []
        if mode == "long":
            lw = self.lower_args(arch, items, 2)
            if isinstance(lw, str):
                return lw
            cps, args, pre, *_ = lw
            call = f"{self.ext(['objc.id', 'ptr'] + cps, 'long')}({', '.join([recv, sel_expr] + args)})"
            lines = pre + [f"\tlet w = {call}"]
            vals = [self.read_leaf(t, 0, o, "w") for o, t in self.leaves_at(s)]
            return lines + [f"\treturn {self.literal(s, iter(vals))}"]
        if mode == "stret":
            lw = self.lower_args(arch, items, 3)
            if isinstance(lw, str):
                return lw
            cps, args, pre, *_ = lw
            n = len(self.words(s))
            e = self.ext(["[u64]", "objc.id", "ptr"] + cps, "void", "fdg_objc_msg_stret")
            lines = pre + [f"\tlet v: [u64] = array({n}, u64(0))", f"\t{e}({', '.join(['v', recv, sel_expr] + args)})"]
        else:
            lw = self.lower_args(arch, items, 2)
            if isinstance(lw, str):
                return lw
            cps, args, pre, ints, fps, stack = lw
            last = 7 if arch == "arm64" else 5  # the register of the array: x7 or r9
            if stack or ints > last:
                return f"returns struct {s}"
            pad = last - ints
            cps = cps + ["long"] * pad + ["[u64]"]
            args = args + ["0"] * pad + ["v"]
            n = 6 if mode in ("regs", "hfa") else len(self.words(s))
            e = self.ext(["objc.id", "ptr"] + cps, "void", "fdg_objc_msg_mem" if mode == "mem" else "fdg_objc_msg_regs")
            lines = pre + [f"\tlet v: [u64] = array({n}, u64(0))", f"\t{e}({', '.join([recv, sel_expr] + args)})"]
        if mode == "hfa":
            vals = [self.read_leaf(t, 2 + k, 0) for k, (o, t) in enumerate(self.leaves_at(s))]
        else:
            vals = [self.read_leaf(t, slots[o // 8], o % 8) for o, t in self.leaves_at(s)]
        return lines + [f"\treturn {self.literal(s, iter(vals))}"]

    def ext(self, params, ret, sym="objc_msgSend"):
        key = (tuple(params), ret, sym)
        if key not in self.externs:
            n = f"_m{len(self.externs)}"
            ps = ", ".join(f"a{i}: {t}" for i, t in enumerate(params))
            r = "" if ret == "void" else f" -> {ret}"
            self.externs[key] = (n, f'extern fn {n}({ps}){r} = "{sym}"')
        return self.externs[key][0]

    def method(self, owner, proto, x, ps, kinds, r):
        sel = x["name"]
        inst = x.get("instance", False)
        f_params = ["o: objc.id"] if inst else []  # Fledge parameters of the wrapper
        items = []
        for p, k in zip(ps, kinds):
            n = pname(p["name"])
            if k[0] == "scalar":
                ct = k[1]
                f_params.append(f"{n}: {FACE[ct]}")
                items.append(("scalar", ct, n))
            elif k[0] == "struct":
                if self.fields(k[1]) is None or self.leaves_at(k[1]) is None:
                    self.g.skipped.append(f"{owner} {sel}: struct {k[1]}")
                    return
                f_params.append(f"{n}: {k[1]}")
                items.append(("struct", k[1], n))
            else:
                t = {"obj": "objc.id", "ptr": "ptr", "str": "str"}[k[0]]
                f_params.append(f"{n}: {t}")
                items.append((k[0], t, n))
        # ownership by the rules of ARC (spec/modules/objc.md): the method family, or the attribute that overrides it
        attrs = {a.get("kind") for a in x.get("inner", []) if isinstance(a, dict)}
        family = re.match(r"_*(alloc|new|copy|mutableCopy|init)([A-Z_:]|$)", sel)
        init = family is not None and family.group(1) == "init"
        plus = (family is not None or "NSReturnsRetainedAttr" in attrs) and "NSReturnsNotRetainedAttr" not in attrs
        recv = ("objc.borrow(objc.lend(o))" if init else "o") if inst else f'objc.cls("{owner}")'
        sel_expr = f'objc.sel("{sel}")'
        if r[0] == "scalar" and r[1] == "void":
            ret, face = ("void",), None
        elif r[0] == "scalar":
            ct = r[1]
            c_ret = "long" if ct == "u64" else ct
            face = FACE[ct]
            wrap = "{}" if face == c_ret or (face == "long" and c_ret == "long") else ("long({})" if face == "long" else "int({})")
            ret = ("value", c_ret, wrap)
        elif r[0] == "obj":
            ret, face = ("value", "ptr", "objc.own({})" if plus else "objc.take({})"), "objc.id"
        elif r[0] in ("ptr", "str"):
            ret, face = ("value", r[0], "{}"), r[0]
        else:
            if self.fields(r[1]) is None:
                self.g.skipped.append(f"{owner} {sel}: returns struct {r[1]}")
                return
            ret, face = ("struct", r[1]), r[1]
        bodies = {a: self.body(a, recv, sel_expr, items, ret) for a in ("arm64", "x86_64")}
        bad = [b for b in bodies.values() if isinstance(b, str)]
        if bad:
            self.g.skipped.append(f"{owner} {sel}: {bad[0]}")
            return
        name = fname(sel) if inst else f"{owner}_{fname(sel)}"
        note = f"// {'-' if inst else '+'}[{owner} {sel}]"
        rt = f" -> {face}" if face else ""
        lines = [note, f"fn {name}({', '.join(f_params)}){rt} {{"]
        if bodies["arm64"] == bodies["x86_64"]:
            lines += bodies["arm64"]
        else:
            lines.append('\tif target.arch == "x86_64" {')
            lines += ["\t" + l for l in bodies["x86_64"]]
            lines.append("\t} else {")
            lines += ["\t" + l for l in bodies["arm64"]]
            lines.append("\t}")
        lines.append("}")
        key = (tuple(f_params), face)
        text = "\n".join(lines)
        if proto and inst and (owner in self.a.implement.split(",") or owner.endswith(("Delegate", "DataSource"))):
            self.delegate(owner, sel, x, ps, kinds, r)
        if name in self.funcs:
            if self.funcs[name][0] == key:
                return  # the same method in another class or protocol
            self.later.append((owner, name, key, text))
            return
        self.funcs[name] = (key, text)
        self.count += 1

    def function(self, n):
        """A C function of the framework, with scalars, objects, pointers and strings: an `extern fn` of the same
        name, wrapped when it gives an object (owned by the rules of ARC: +1 when it says so or its name has
        Create or Copy)."""
        o = self.g.functions.get(n)
        if o is None:
            self.g.skipped.append(f"function {n}: not found")
            return
        ps = [p for p in o.get("inner", []) if p["kind"] == "ParmVarDecl"]
        r = self.g.kind({"qualType": o["type"].get("desugaredQualType", o["type"]["qualType"]).split("(")[0]})
        kinds = [self.g.kind(p["type"]) for p in ps]
        if r is None or any(k is None or k[0] == "struct" for k in kinds + [r]):
            self.g.skipped.append(f"function {n}: types")
            return
        ty = lambda k: k[1] if k[0] == "scalar" else {"obj": "objc.id"}.get(k[0], k[0])
        names = [pname(p['name'] or f'a{i}') for i, p in enumerate(ps)]
        args = ", ".join(f"{a}: {ty(k)}" for a, k in zip(names, kinds))
        doc = f"// {o['type']['qualType']}"
        if r[0] != "obj":
            ret = "" if r == ("scalar", "void") else f" -> {ty(r)}"
            self.funcs[n] = (("function", n), f"{doc}\nextern fn {n}({args}){ret}")
        else:
            attrs = {a.get("kind") for a in o.get("inner", []) if isinstance(a, dict)}
            plus = "NSReturnsRetainedAttr" in attrs or "CFReturnsRetainedAttr" in attrs or re.search(r"Create|Copy", n)
            wrap = "own" if plus else "take"
            self.funcs[n] = (("function", n), f'{doc}\nextern fn _{n}({args}) -> ptr = "{n}"\n'
                                              f"fn {n}({args}) -> objc.id {{\n\treturn objc.{wrap}(_{n}({', '.join(names)}))\n}}")
        self.count += 1

    def literal(self, s, it):
        parts = []
        for n, t in self.fields(s):
            if t in self.structs:
                parts.append(f"{n}: {self.literal(t, it)}")
            else:
                parts.append(f"{n}: {next(it)}")
        return f"{s} {{ {', '.join(parts)} }}"

    def delegate(self, owner, sel, x, ps, kinds, r):
        """fn Proto_method(c: objc.id, f: fn(self, args) -> R): adds a method to a class of your own. Only when
        both calling conventions give the function the same parameters, and the result is no object."""
        def leafs(k, arch):
            if k[0] == "scalar":
                return [FACE[k[1]]] if k[1] != "void" else []
            if k[0] == "obj":
                return ["objc.id"]
            if k[0] in ("ptr", "str"):
                return ["ptr"]
            if self.leaves_at(k[1]) is None:
                return None
            if arch == "arm64":
                lw = self.arm64_struct(k[1], ["x"] * len(self.layout[k[1]][2]))
                if lw is None or lw[1]:
                    return None
                return [{"long": "long"}.get(c, c) for c, _ in lw[0]]
            if self.layout[k[1]][0] > 16:
                return None
            ws = [self.word_arg(c, w, ["x"] * 8) for c, w in self.words(k[1])]
            return None if any(w is None for w in ws) else [c for c, _ in ws]

        def code(k):
            if k[0] == "scalar":
                return SCALARS_ENC.get(k[1], "q")
            if k[0] == "str":
                return "*"
            if k[0] == "obj":
                return "@"
            if k[0] == "ptr":
                return "^v"
            return self.layout[k[1]][1]

        if r[0] in ("struct", "obj"):
            return
        ft = None
        for arch in ("arm64", "x86_64"):
            f = ["objc.id"]
            for k in kinds:
                l = leafs(k, arch)
                if l is None:
                    return
                f += l
            if ft is not None and f != ft:
                return
            ft = f
        rt = leafs(r, "arm64")
        if rt is None:
            return
        enc = code(r) + "@:" + "".join(code(k) for k in kinds)
        sig = f"fn({', '.join(ft)})" + (f" -> {rt[0]}" if rt else "")
        if sig not in self.blocks:
            self.blocks[sig] = f"_b{len(self.blocks)}"
        b = self.blocks[sig]
        name = f"{owner}_{fname(sel)}"
        self.funcs[name] = (("delegate", name), f'// adds -[{owner} {sel}] to class c of objc.subclass; f gets self first\n'
                                                f'fn {name}(c: objc.id, f: {sig}) -> bool {{\n\treturn objc.method(c, "{sel}", "{enc}", objc.borrow({b}(f)))\n}}')
        self.count += 1

    def render(self, values, names, a):
        o = [f"// Generated by tools/objc_bindgen.py from {', '.join(a.framework)} ({a.sdk} SDK, arm64 and x86-64); do not edit.",
             "// Page: fledge spec objc", "use objc", ""]
        o += [f'link "{fw}.framework"' for fw in a.framework]
        o.append("")
        for s, fs in sorted(self.structs.items()):
            o.append(f"struct {s} {{")
            o += [f"\t{n}: {t}" for n, t in fs]
            o.append("}")
        o.append("")
        for c in names:
            if c in values:
                v = values[c]
                o.append(f"const {c} = {v}")
        o.append("")
        o += [t for _, t in self.externs.values()]
        o += [f'extern fn {b}(f: {sig}) -> ptr = "fdg_objc_block"' for sig, b in self.blocks.items()]
        o.append("")
        for n, (_, t) in self.funcs.items():
            o += [t, ""]
        for owner, n, key, t in self.later:
            nn = f"{owner}_{n}"
            if nn in self.funcs:
                continue
            self.funcs[nn] = (key, t)
            o += [t.replace(f"fn {n}(", f"fn {nn}(", 1), ""]
            self.count += 1
        if self.g.skipped:
            o.append("// Left out:")
            o += [f"//   {s}" for s in self.g.skipped]
        return "\n".join(o) + "\n"


SCALARS_ENC = {"bool": "B", "i8": "c", "u8": "C", "i16": "s", "u16": "S", "int": "i", "u32": "I", "long": "q",
               "u64": "Q", "f32": "f", "f64": "d", "void": "v"}

if __name__ == "__main__":
    main()
