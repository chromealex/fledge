#!/usr/bin/env python3
"""Fledge bindings of Apple frameworks (Objective-C), from the SDK headers.

    python3 tools/objc_bindgen.py -f Metal -p MTL [-f MetalKit -p MTK] [--only MTLDevice,MTLBuffer] -o mtl.fdg

clang dumps the declarations whose names contain a prefix (-Xclang -ast-dump=json -ast-dump-filter=PREFIX); a small
Objective-C probe, compiled and run once, gives the layout of every struct (@encode, sizeof) and the value of every
enum constant. The output is one Fledge file that uses the standard module `objc`:

- each method of the chosen classes and protocols becomes `fn selector_parts(o: ptr, ...)` over an `extern fn` of
  objc_msgSend with that signature; class methods are `fn Class_selector(...)`; on a clash of names with other
  types the class name goes in front;
- property getters and setters are methods (`label(o)`, `setLabel(o, s)`);
- enum constants become `const`; C structs become Fledge structs, and messages that take them by value get their
  fields as the ABI of arm64 wants them (up to four floats in float registers, up to 16 bytes in integer
  registers, larger ones as a pointer to a copy);
- a protocol method gets `fn Protocol_method(class, f)`, which adds f as that method to a class of your own
  (objc.subclass), with the right type encoding.

Integers are `long` on the Fledge side (NSUInteger too), BOOL is `bool`, CGFloat `f64`, objects, classes,
selectors, blocks and pointers `ptr`, `const char *` `str`. Methods with types that cannot be expressed (variadic,
unions, structs of mixed int and float fields) are left out and listed at the end of the file.
Only arm64 (Apple silicon, iOS) is supported: the struct lowering follows its calling convention.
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
        if "^" in d or "(*)" in d:
            return ("ptr",)
        if q.endswith("*") or d.endswith("*"):
            return ("str",) if d in ("const char*",) else ("ptr",)
        for t in (q, d):
            if t.startswith("id<") or t in ("id", "Class", "SEL", "instancetype") or t.startswith("Class<"):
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
    """Struct layouts and enum values, from the compiler itself."""

    def __init__(self, frameworks, structs, consts, sdk_flags):
        lines = ["#import <Foundation/Foundation.h>"] + [f"#import <{fw}/{fw}.h>" for fw in frameworks]
        lines += ["#include <stdio.h>", "int main(void) {"]
        for s in structs:
            lines.append(f'  printf("S %s %zu %s\\n", "{s}", sizeof({s}), @encode({s}));')
        for c in consts:
            lines.append(f'  printf("C %s %lld\\n", "{c}", (long long){c});')
        lines += ["  return 0;", "}"]
        d = tempfile.mkdtemp()
        src, exe = os.path.join(d, "probe.m"), os.path.join(d, "probe")
        open(src, "w").write("\n".join(lines))
        fws = sum((["-framework", fw] for fw in frameworks), [])
        for _ in range(5):
            r = subprocess.run(["clang", "-w", "-ferror-limit=0", *sdk_flags, src, "-o", exe, "-framework", "Foundation",
                                *fws], capture_output=True, text=True)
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
        out = subprocess.run([exe], capture_output=True, text=True).stdout
        self.structs, self.consts = {}, {}
        for l in out.splitlines():
            p = l.split(" ")
            if p[0] == "S":
                self.structs[p[1]] = (int(p[2]), p[3])
            elif p[0] == "C":
                self.consts[p[1]] = int(p[2])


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

    def lower(self, s):
        """How arm64 passes struct s: ('hfa', [leaf types]) | ('words', [(word, shift, mask)] per leaf, n) |
        ('mem', leaf type) | None."""
        if s not in self.layout or self.fields(s) is None:
            return None
        size, enc, leaves = self.layout[s]
        floats = [l in ("f64", "f32") for l in leaves]
        if all(floats) and len(set(leaves)) == 1 and len(leaves) <= 4:
            return ("hfa", leaves)
        if size > 16:
            return ("mem", leaves[0]) if len(set(leaves)) == 1 else None
        if any(floats):
            return None  # floats mixed with integers
        off, place = 0, []
        for l in leaves:
            n = SIZES[l]
            off = (off + n - 1) // n * n
            place.append((off // 8, off % 8 * 8, (1 << n * 8) - 1))
            off += n
        return ("words", place, (size + 7) // 8)

    def pack(self, leaves, place, nwords):
        """Fledge expressions of the integer registers that hold a small struct."""
        words = []
        for w in range(nwords):
            parts = []
            for (e, t), (k, shift, mask) in zip(leaves, place):
                if k != w:
                    continue
                v = e if mask == (1 << 64) - 1 else f"(long({e}) & {mask})"
                if t == "bool" and mask != (1 << 64) - 1:
                    v = f"(if {e} {{ 1 }} else {{ 0 }})"
                parts.append(v if shift == 0 else f"({v} << {shift})")
            words.append(" | ".join(parts) if len(parts) > 1 else (f"long({parts[0]})" if not parts[0].startswith("(") else parts[0]))
        return words

    def unpack(self, s, words, place):
        """A literal of struct s from the expressions of its integer registers."""
        vals = []
        for (k, shift, mask), (_, t) in zip(place, self.paths(s, "")):
            v = words[k] if shift == 0 else f"({words[k]} >> {shift})"
            if mask != (1 << 64) - 1:
                v = f"({v} & {mask})"
            vals.append(f"int({v})" if t == "int" else v)
        return self.literal(s, iter(vals))

    def ext(self, params, ret):
        key = (tuple(params), ret)
        if key not in self.externs:
            n = f"_m{len(self.externs)}"
            ps = ", ".join(f"a{i}: {t}" for i, t in enumerate(params))
            r = "" if ret == "void" else f" -> {ret}"
            self.externs[key] = (n, f'extern fn {n}({ps}){r} = "objc_msgSend"')
        return self.externs[key][0]

    def method(self, owner, proto, x, ps, kinds, r):
        sel = x["name"]
        inst = x.get("instance", False)
        c_params = ["ptr", "ptr"]  # receiver, selector
        f_params = []  # Fledge parameters of the wrapper
        args = ["o" if inst else f'objc.cls("{owner}")', f'objc.sel("{sel}")']
        pre = []
        if inst:
            f_params.append("o: ptr")
        floats = 0
        for p, k in zip(ps, kinds):
            n = pname(p["name"])
            if k[0] == "scalar":
                ct = k[1]
                face = FACE[ct]
                c_params.append(ct if ct in ("bool", "f32", "f64", "int", "long", "u64") else
                                {"i8": "i8", "u8": "u8", "i16": "i16", "u16": "u16", "u32": "u32"}[ct])
                if ct == "u64":
                    c_params[-1] = "long"  # the same register
                f_params.append(f"{n}: {face}")
                args.append(n)
                floats += ct in ("f32", "f64")
            elif k[0] in ("ptr", "str"):
                c_params.append(k[0])
                f_params.append(f"{n}: {k[0]}")
                args.append(n)
            else:
                lw = self.lower(k[1])
                if lw is None:
                    self.g.skipped.append(f"{owner} {sel}: struct {k[1]}")
                    return
                f_params.append(f"{n}: {k[1]}")
                leaves = self.paths(k[1], n)
                if lw[0] == "hfa":
                    floats += len(lw[1])
                    for (e, t), ct in zip(leaves, lw[1]):
                        c_params.append(ct)
                        args.append(e)
                elif lw[0] == "words":
                    for e in self.pack(leaves, lw[1], lw[2]):
                        c_params.append("long")
                        args.append(e)
                else:
                    item = {"f64": "f64", "f32": "f32", "u64": "u64", "long": "long", "int": "int", "u32": "u32",
                            "ptr": "u64"}[lw[1]]
                    c_params.append(f"[{item}]")
                    conv = (lambda e: f"u64({e})") if item == "u64" else (lambda e: e)
                    pre.append(f"\tlet _{n}: [{item}] = [{', '.join(conv(e) for e, _ in leaves)}]")
                    args.append(f"_{n}")
        wide = all(c in ("ptr", "long", "f64", "str") or c.startswith("[") for c in c_params)
        if floats > 8 or (len(c_params) - floats > 8 and not wide):
            self.g.skipped.append(f"{owner} {sel}: arguments on the stack")
            return
        ret_face, body_ret = None, None
        if r[0] == "scalar":
            ct = r[1]
            c_ret = "void" if ct == "void" else ("long" if ct == "u64" else ct)
            ret_face = None if ct == "void" else FACE[ct]
        elif r[0] in ("ptr", "str"):
            c_ret = r[0]
            ret_face = r[0]
        else:
            s = r[1]
            if s not in self.layout or self.fields(s) is None:
                self.g.skipped.append(f"{owner} {sel}: returns struct {s}")
                return
            size, enc, leaves = self.layout[s]
            lw = self.lower(s)
            shape = None
            if all(l == "f64" for l in leaves) and len(leaves) in (2, 4):
                shape = ("f64", len(leaves))
            elif lw and lw[0] == "words":
                shape = ("u64", lw[2], lw[1])
            elif all(SIZES[l] == 8 and l != "f64" for l in leaves) and len(leaves) in (3, 4, 6):
                shape = ("u64", len(leaves))
            ints = all(c in ("ptr", "long", "int", "u64", "bool") for c in c_params[2:])
            if shape is None or len(c_params) > 4 or not ints:
                self.g.skipped.append(f"{owner} {sel}: returns struct {s}")
                return
            c_ret = None
            ret_face = s
        name = fname(sel) if inst else f"{owner}_{fname(sel)}"
        family = re.match(r"(alloc|new|copy|mutableCopy|init)([A-Z_:]|$)", sel)
        note = f"// {'-' if inst else '+'}[{owner} {sel}]" + (" +1: release it" if family and sel != "init" else "")
        lines = [note]
        if c_ret is not None:
            e = self.ext(c_params, c_ret)
            call = f"{e}({', '.join(args)})"
            fp = ", ".join(f_params)
            rt = f" -> {ret_face}" if ret_face else ""
            lines.append(f"fn {name}({fp}){rt} {{")
            lines += pre
            if ret_face is None:
                lines.append(f"\t{call}")
            elif c_ret == "long" and ret_face == "long" and r[0] == "scalar" and r[1] == "u64":
                lines.append(f"\treturn {call}")
            elif ret_face != (c_ret if c_ret not in ("u32",) else "long") and ret_face == "long":
                lines.append(f"\treturn long({call})")
            elif ret_face == "int" and c_ret != "int":
                lines.append(f"\treturn int({call})")
            else:
                lines.append(f"\treturn {call}")
            lines.append("}")
            key = (tuple(c_params), c_ret)
        else:
            kind, n = shape[0], shape[1]
            fp = ", ".join(f_params)
            lines.append(f"fn {name}({fp}) -> {s} {{")
            lines += pre
            if len(shape) == 3 and n == 1:
                # in x0, as an integer result
                e = self.ext(c_params, "long")
                lines.append(f"\tlet w = {e}({', '.join(args)})")
                lines.append(f"\treturn {self.unpack(s, ['w'], shape[2])}")
            else:
                conv = [f"u64(objc.key({a_}))" if cp == "ptr" else f"u64({a_})" for a_, cp in zip(args[2:], c_params[2:])]
                conv += ["0"] * (2 - len(conv))
                lines.append(f"\tlet v: [{kind}] = array({n}, {'0.0' if kind == 'f64' else 'u64(0)'})")
                lines.append(f"\tobjc.struct_{kind}x{n}(v, {args[0]}, {args[1]}, {conv[0]}, {conv[1]})")
                if len(shape) == 3:
                    lines.append(f"\treturn {self.unpack(s, [f'long(v[{i}])' for i in range(n)], shape[2])}")
                else:
                    vals = [f"v[{i}]" if kind == "f64" else f"long(v[{i}])" for i in range(n)]
                    lines.append(f"\treturn {self.literal(s, iter(vals))}")
            lines.append("}")
            key = (tuple(c_params), s)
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
        """A C function of the framework, with scalars, pointers and strings only: an `extern fn` of the same name."""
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
        ty = lambda k: k[1] if k[0] == "scalar" else k[0]
        args = ", ".join(f"{pname(p['name'] or f'a{i}')}: {ty(k)}" for i, (p, k) in enumerate(zip(ps, kinds)))
        ret = "" if r == ("scalar", "void") else f" -> {ty(r)}"
        self.funcs[n] = (("function", n), f"// {o['type']['qualType']}\nextern fn {n}({args}){ret}")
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
        """fn Proto_method(c: ptr, f: fn(self, args) -> R): adds a method to a class of your own."""
        types, enc = [], ""
        fl = []
        for k in [r] + [("ptr",), ("ptr",)] + kinds:
            pass
        def leafs(k):
            if k[0] == "scalar":
                return [FACE[k[1]]] if k[1] != "void" else []
            if k[0] in ("ptr", "str"):
                return ["ptr"]
            lw = self.lower(k[1])
            if lw is None:
                return None
            if lw[0] == "hfa":
                return list(lw[1])
            if lw[0] == "words":
                return ["long"] * lw[2]
            return ["ptr"]
        def code(k):
            if k[0] == "scalar":
                return SCALARS_ENC.get(k[1], "q")
            if k[0] == "str":
                return "*"
            if k[0] == "ptr":
                return "@"
            return self.layout[k[1]][1]
        ft = ["ptr"]
        for k in kinds:
            l = leafs(k)
            if l is None:
                return
            ft += l
        if r[0] == "struct":
            return
        rt = leafs(r)
        if rt is None:
            return
        enc = code(r) + "@:" + "".join(code(k) for k in kinds)
        sig = f"fn({', '.join(ft)})" + (f" -> {rt[0]}" if rt else "")
        if sig not in self.blocks:
            self.blocks[sig] = f"_b{len(self.blocks)}"
        b = self.blocks[sig]
        name = f"{owner}_{fname(sel)}"
        self.funcs[name] = (("delegate", name), f'// adds -[{owner} {sel}] to class c of objc.subclass; f gets self first\n'
                                                f'fn {name}(c: ptr, f: {sig}) -> bool {{\n\treturn objc.method(c, "{sel}", "{enc}", {b}(f))\n}}')
        self.count += 1

    def render(self, values, names, a):
        o = [f"// Generated by tools/objc_bindgen.py from {', '.join(a.framework)} ({a.sdk} SDK, arm64); do not edit.",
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
