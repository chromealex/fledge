#!/usr/bin/env python3
"""Bindings for embedded Fledge from a C header (EXPERIMENTAL, spec/embedding.md).

    python3 tools/fledge_bind.py api.h [-o api_bind.c] [--name api] [-- CLANG FLAGS]

Reads the structs and functions that api.h itself declares (not those of the headers it includes) with
`clang -Xclang -ast-dump=json` and writes a C file with

    int fledge_bind_api(fledge_context *c);

which gives them to the programs compiled in c: each struct of numbers and bools as a host type (fledge_type, its
size checked against sizeof), each function as a C function that Fledge calls directly (fledge_extern) or, when C
cannot take or give its types that way (a struct pointer as result), through a small function of fledge_values.
It gives the number of declarations that failed (0 when all are there). What the tool leaves out is listed as a
comment at the top of the file, with the reason. The Fledge headers of everything it binds are listed there too,
for the authors of scripts.
"""
import json
import os
import subprocess
import sys

NUM = {
    "float": "f32", "double": "f64", "_Bool": "bool", "bool": "bool",
    "int": "int", "int32_t": "int", "signed int": "int", "unsigned int": "u32", "unsigned": "u32", "uint32_t": "u32",
    "long long": "long", "int64_t": "long", "long": "long", "unsigned long long": "u64", "uint64_t": "u64",
    "unsigned long": "u64", "size_t": "u64", "short": "i16", "int16_t": "i16", "unsigned short": "u16",
    "uint16_t": "u16", "char": "i8", "signed char": "i8", "int8_t": "i8", "unsigned char": "u8", "uint8_t": "u8",
}
# what an extern fn takes as a parameter: sized ints narrower than int pass as int in C anyway
PARAM_OK = {"f32", "f64", "bool", "int", "u32", "long", "u64", "i16", "u16", "i8", "u8", "str", "ptr"}
RET_OK = {"f32", "f64", "bool", "int", "u32", "long", "u64", "i16", "u16", "i8", "u8", "str", "ptr"}


def clean(t):
    t = t.replace("const ", "").replace("volatile ", "").replace("struct ", "").strip()
    while "  " in t:
        t = t.replace("  ", " ")
    return t


def find_ids(node, key):
    out = []
    if isinstance(node, dict):
        if key in node and isinstance(node[key], dict) and "id" in node[key]:
            out.append(node[key]["id"])
        for v in node.values():
            out += find_ids(v, key)
    elif isinstance(node, list):
        for v in node:
            out += find_ids(v, key)
    return out


def own(node):
    """Declared in the header itself, not in one it includes."""
    loc = node.get("loc", {})
    return "includedFrom" not in loc and "includedFrom" not in loc.get("expansionLoc", {}) and "includedFrom" not in loc.get("spellingLoc", {})


def main():
    args = sys.argv[1:]
    extra = []
    if "--" in args:
        extra = args[args.index("--") + 1:]
        args = args[:args.index("--")]
    if not args:
        print(__doc__)
        return 2
    header = args[0]
    out = None
    name = os.path.splitext(os.path.basename(header))[0]
    i = 1
    while i < len(args):
        if args[i] == "-o":
            out = args[i + 1]
            i += 2
        elif args[i] == "--name":
            name = args[i + 1]
            i += 2
        else:
            print(f"unknown argument {args[i]}", file=sys.stderr)
            return 2
    out = out or f"{name}_bind.c"
    ast = json.loads(subprocess.run(["clang", "-Xclang", "-ast-dump=json", "-fsyntax-only", "-x", "c", header] + extra,
                                    check=True, capture_output=True, text=True).stdout)
    records, typedefs, funcs, skipped = {}, {}, [], []
    top = [n for n in ast.get("inner", []) if not n.get("isImplicit")]
    for n in top:
        if n["kind"] == "RecordDecl" and n.get("completeDefinition") and n.get("tagUsed") == "struct":
            records[n["id"]] = n
    for n in top:
        if not own(n):
            continue
        if n["kind"] == "TypedefDecl":
            ids = find_ids(n, "ownedTagDecl") + find_ids(n, "decl")
            rec = next((records[x] for x in ids if x in records), None)
            if rec is not None:
                typedefs[n["name"]] = rec
        elif n["kind"] == "RecordDecl" and n.get("name") and n["id"] in records:
            typedefs.setdefault(n["name"], n)
        elif n["kind"] == "FunctionDecl" and n.get("storageClass") != "static":
            funcs.append(n)

    types = []  # (name, fledge decl)
    for tname, rec in typedefs.items():
        fields = []
        why = None
        for f in rec.get("inner", []):
            if f["kind"] != "FieldDecl":
                continue
            t = clean(f["type"]["qualType"])
            if t in NUM:
                fields.append(f"{f['name']}: {NUM[t]}")
            elif t.endswith("*"):
                fields.append(f"{f['name']}: ptr")
            else:
                why = f"field {f['name']} has type {t}"
                break
        if why or not fields:
            skipped.append(f"struct {tname}: {why or 'no fields'}")
            continue
        types.append((tname, "struct " + tname + " { " + ", ".join(fields) + " }"))
    known = {t for t, _ in types}

    def fledge_type(t):
        c = clean(t)
        if c in NUM:
            return NUM[c]
        if c == "char *":
            return "str"
        if c.endswith("*") and clean(c[:-1]) in known:
            return clean(c[:-1])
        if c.endswith("*"):
            return "ptr"
        if c == "void":
            return "void"
        return None

    binds, glue, heads = [], [], []
    for f in funcs:
        fname = f["name"]
        ret_c = f["type"]["qualType"].split("(")[0].strip()
        if f.get("variadic"):
            skipped.append(f"{fname}: variadic")
            continue
        params = [p for p in f.get("inner", []) if p["kind"] == "ParmVarDecl"]
        ps, bad = [], None
        for k, p in enumerate(params):
            t = fledge_type(p["type"]["qualType"])
            if t is None or t == "void":
                bad = f"parameter {k + 1} has type {p['type']['qualType']}"
                break
            ps.append((p.get("name") or f"a{k}", t, p["type"]["qualType"]))
        r = fledge_type(ret_c)
        if bad or r is None:
            skipped.append(f"{fname}: {bad or 'returns ' + ret_c}")
            continue
        head = f"fn {fname}(" + ", ".join(f"{n}: {t}" for n, t, _ in ps) + ")" + ("" if r == "void" else f" -> {r}")
        heads.append(head)
        if r == "void" or r in RET_OK:
            binds.append(f'    bad += fledge_extern(c, "{head}", (const void *){fname});')
            continue
        # a host struct as result: through fledge_values
        conv = []
        for k, (n, t, ct) in enumerate(ps):
            if t in ("f32", "f64"):
                conv.append(f"({ct})a[{k}].f")
            elif t == "str":
                conv.append(f"a[{k}].s")
            elif t in known:
                conv.append(f"({ct})a[{k}].s")
            elif t == "ptr":
                conv.append(f"({ct})(intptr_t)a[{k}].i")
            else:
                conv.append(f"({ct})a[{k}].i")
        g = f"fb_{fname}"
        glue.append(f"static fledge_value {g}(void *u, const fledge_value *a, int32_t n) {{\n"
                    f"    (void)u; (void)n; (void)a;\n"
                    f"    void *r = (void *){fname}({', '.join(conv)});\n"
                    f"    return r ? fledge_struct(r) : fledge_error(\"{fname} gave NULL\");\n}}")
        binds.append(f'    bad += fledge_context_host(c, "{head}", {g}, 0);')

    lines = [f"/* Generated by tools/fledge_bind.py from {os.path.basename(header)}: Fledge bindings (spec/embedding.md). */"]
    lines.append("/* Fledge sees:")
    for _, d in types:
        lines.append(f" *   {d}")
    for h in heads:
        lines.append(f" *   {h}")
    if skipped:
        lines.append(" * Left out:")
        for s in skipped:
            lines.append(f" *   {s}")
    lines.append(" */")
    lines += ["#include <stdint.h>", '#include "fledge.h"', f'#include "{os.path.basename(header)}"', ""]
    lines += glue + ([""] if glue else [])
    lines.append(f"int fledge_bind_{name}(fledge_context *c) {{")
    lines.append("    int bad = 0;")
    for t, d in types:
        lines.append(f'    if (fledge_type(c, "{d}") != (int64_t)sizeof({t})) bad++;')
    lines += binds
    lines.append("    return bad;")
    lines.append("}")
    with open(out, "w") as fh:
        fh.write("\n".join(lines) + "\n")
    print(json.dumps({"ok": True, "file": out, "types": len(types), "functions": len(heads), "skipped": skipped}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
