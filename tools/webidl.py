#!/usr/bin/env python3
"""Fledge bindings of browser APIs from their WebIDL (spec/interop.md): std/NAME.fdg (`extern fn`s) and std/NAME.js
(the JavaScript functions they import), for `fledge build --target wasm32-browser`.

    python3 tools/webidl.py            # writes std/webgl.{fdg,js} and std/webgpu.{fdg,js}
    python3 tools/webidl.py --check    # fails if they differ from what it would write (tests/js.sh)

Sources: vendor/webidl/*.idl, the IDL of the specifications (vendor/README.md), whose notices go into the generated files. Mapping:
- numbers: 8- to 32-bit integers -> int (unsigned ones as `>>> 0` in JavaScript), 64-bit -> long, floats -> f64;
  boolean -> bool; DOMString, USVString and enums -> str;
- Float32List / Int32List / Uint32List and sequences of numbers -> [f32] / [int];
- BufferSource, ArrayBufferView and the like -> [u8], plus variants NAME_f32, NAME_u16, NAME_i32 taking
  [f32], [u16], [int]: JavaScript gets a typed array over the items, no copy; for WebGPU also NAME_object, which takes
  a handle of any of them;
- objects, dictionaries, unions of objects, any, Promise -> ptr (a handle, see `use js`);
- overloads and optional arguments: one function per argument list; the first keeps the name, the others get
  the names of the arguments they add (buffer_data_size, tex_image_2d_offset...).
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
KEYWORDS = {"fn", "struct", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break", "continue",
            "assert", "true", "false", "match", "enum", "const", "use", "link", "extern", "type", "self", "spawn", "parallel"}


# ---- parsing ----------------------------------------------------------------------------------------------------
def tokens(text):
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", " ", text)
    return re.findall(r'"[^"]*"|-?0[xX][0-9a-fA-F]+|-?\d+\.?\d*(?:[eE][-+]?\d+)?|[A-Za-z_][A-Za-z0-9_]*|\.\.\.|\S', text)


class P:
    def __init__(self, toks):
        self.t, self.i = toks, 0

    def peek(self, k=0):
        return self.t[self.i + k] if self.i + k < len(self.t) else None

    def next(self):
        self.i += 1
        return self.t[self.i - 1]

    def eat(self, x):
        if self.peek() == x:
            self.i += 1
            return True
        return False

    def expect(self, x):
        if self.next() != x:
            raise SyntaxError(f"expected {x} near {' '.join(self.t[self.i - 5:self.i + 5])}")

    def ext_attrs(self):
        while self.peek() == "[":
            depth = 0
            while True:
                x = self.next()
                depth += x == "["
                depth -= x == "]"
                if depth == 0:
                    break

    def type(self):
        """A type as a tuple: ("union", [types]) | ("seq", t) | ("promise", t) | ("record", t) | ("name", n); with
        a "?" for nullable kept apart (nullable types need no other value in Fledge: 0, "" or nothing)."""
        self.ext_attrs()
        if self.eat("("):
            ts = [self.type()]
            while self.eat("or"):
                ts.append(self.type())
            self.expect(")")
            t = ("union", ts)
        else:
            words = [self.next()]
            if words[0] in ("unsigned", "unrestricted"):
                words.append(self.next())
            if words[-1] == "long" and self.peek() == "long":
                words.append(self.next())
            name = " ".join(words)
            if self.eat("<"):
                args = [self.type()]
                while self.eat(","):
                    args.append(self.type())
                self.expect(">")
                kind = {"sequence": "seq", "FrozenArray": "seq", "ObservableArray": "seq", "Promise": "promise", "record": "record"}[name]
                t = (kind, args[-1])
            else:
                t = ("name", name)
        self.eat("?")
        return t

    def skip_to(self, end=";"):
        depth = 0
        while True:
            x = self.next()
            if x in "({[<":
                depth += 1
            elif x in ")}]>":
                depth -= 1
            elif x == end and depth == 0:
                return

    def args(self):
        self.expect("(")
        out = []
        while not self.eat(")"):
            self.ext_attrs()
            opt = self.eat("optional")
            t = self.type()
            variadic = self.eat("...")
            name = self.next()
            if self.eat("="):
                self.default()
            out.append({"name": name, "type": t, "optional": opt or variadic, "variadic": variadic})
            self.eat(",")
        return out

    def default(self):
        if self.peek() in ("{", "["):
            self.next()
            self.expect({"{": "}", "[": "]"}[self.t[self.i - 1]])
        else:
            self.next()

    def members(self):
        out = []
        self.expect("{")
        while not self.eat("}"):
            self.ext_attrs()
            if self.peek() == "const":
                self.next()
                self.type()
                name = self.next()
                self.expect("=")
                out.append({"kind": "const", "name": name, "value": self.next()})
                self.expect(";")
                continue
            static = self.eat("static")
            if self.peek() in ("readonly", "attribute", "inherit") and (self.peek() != "readonly" or self.peek(1) == "attribute"):
                self.eat("inherit")
                ro = self.eat("readonly")
                self.expect("attribute")
                t = self.type()
                name = self.next()
                self.expect(";")
                out.append({"kind": "attr", "name": name, "type": t, "readonly": ro, "static": static})
                continue
            if self.peek() in ("constructor", "getter", "setter", "deleter", "stringifier", "iterable", "async", "setlike", "maplike", "readonly"):
                self.skip_to(";")
                continue
            required = self.eat("required")  # a member of a dictionary
            t = self.type()
            name = self.next()
            if self.peek() == "(":
                out.append({"kind": "op", "name": name, "ret": t, "args": self.args(), "static": static})
                self.expect(";")
            else:
                if self.eat("="):
                    self.default()
                self.expect(";")
                out.append({"kind": "field", "name": name, "type": t, "required": required})
        self.expect(";")
        return out


def parse(texts):
    defs = {"interface": {}, "mixin": {}, "namespace": {}, "dictionary": {}, "enum": set(), "typedef": {}, "callback": set(), "includes": []}
    for text in texts:
        p = P(tokens(text))
        while p.peek() is not None:
            p.ext_attrs()
            x = p.next()
            if x == "typedef":
                t = p.type()
                defs["typedef"][p.next()] = t
                p.expect(";")
            elif x == "enum":
                defs["enum"].add(p.next())
                p.skip_to(";")
            elif x == "callback":
                if p.eat("interface"):
                    defs["callback"].add(p.next())
                else:
                    defs["callback"].add(p.next())
                p.skip_to(";")
            elif x in ("interface", "partial", "dictionary", "namespace"):
                if x == "partial":
                    x = p.next()
                kind = x
                if x == "interface" and p.eat("mixin"):
                    kind = "mixin"
                name = p.next()
                base = p.next() if p.eat(":") else None
                ms = p.members()
                d = defs[kind].setdefault(name, {"base": base, "members": []})
                d["members"] += ms
                d["base"] = d["base"] or base
            elif p.peek() == "includes":
                p.next()
                defs["includes"].append((x, p.next()))
                p.expect(";")
            else:
                raise SyntaxError(f"unknown definition {x}")
    return defs


# ---- types --------------------------------------------------------------------------------------------------------
INTS = {"byte", "octet", "short", "unsigned short", "long", "unsigned long"}
LONGS = {"long long", "unsigned long long"}
FLOATS = {"float", "unrestricted float", "double", "unrestricted double"}
BUFFERS = {"BufferSource", "AllowSharedBufferSource", "ArrayBufferView", "ArrayBuffer", "Int8Array", "Uint8Array", "Uint8ClampedArray", "DataView"}
ARRAYS = {"Float32Array": "[f32]", "Float64Array": "[f64]", "Int32Array": "[int]", "Uint32Array": "[u32]", "Int16Array": "[i16]", "Uint16Array": "[u16]"}


class Types:
    def __init__(self, defs):
        self.d = defs

    def resolve(self, t):
        while t[0] == "name" and t[1] in self.d["typedef"]:
            t = self.d["typedef"][t[1]]
        return t

    def fledge(self, t):
        """(Fledge type, JavaScript conversion of a parameter value `x` or None)."""
        t = self.resolve(t)
        k, v = t
        if k == "name":
            if v in INTS:
                return "int", ("(x >>> 0)" if v.startswith("unsigned") else None)
            if v in LONGS:
                return "long", None
            if v in FLOATS:
                return "f64", None
            if v == "boolean":
                return "bool", None
            if v in ("DOMString", "USVString", "ByteString") or v in self.d["enum"]:
                return "str", None
            if v in ("undefined", "void"):
                return "", None
            if v in BUFFERS:
                return "[u8]", None
            if v in ARRAYS:
                return ARRAYS[v], None
            return "ptr", None
        if k == "seq":
            e, _ = self.fledge(t[1])
            if e in ("int", "f64", "long"):
                return "[" + {"int": "int", "f64": "f64", "long": "long"}[e] + "]", None
            return ("[ptr]" if e == "ptr" else "ptr"), None
        if k == "union":
            fs = [self.fledge(x)[0] for x in v]
            # Float32List: a typed array or a sequence of the same numbers
            arrays = [f for f in fs if f.startswith("[")]
            if arrays and all(f.startswith("[") for f in fs):
                first = arrays[0]
                return first, None
            if all(f in ("int", "f64", "long") for f in fs):
                return "f64", None
            if all(f == "str" for f in fs):
                return "str", None
            return "ptr", None
        return "ptr", None


# ---- naming ------------------------------------------------------------------------------------------------------
def snake(n):
    n = re.sub(r"(\d)D\b", r"\1d", n)
    n = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", n)
    n = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", n)
    n = n.lower()
    n = re.sub(r"(?<=[a-z])(\d+)d\b", r"_\1d", n)  # texImage2D -> tex_image_2d
    return n


def ident(n):
    n = snake(n)
    return n + "_" if n in KEYWORDS else n


# ---- generation --------------------------------------------------------------------------------------------------
class Gen:
    def __init__(self, defs, module, prefix):
        self.d, self.ty, self.m, self.prefix = defs, Types(defs), module, prefix
        self.fdg, self.js, self.names = [], [], set()

    def members_of(self, iface):
        """Members of an interface with its mixins, in order; and its base classes after it."""
        out = []
        seen = set()
        while iface and iface not in seen:
            seen.add(iface)
            d = self.d["interface"].get(iface) or self.d["mixin"].get(iface)
            if not d:
                break
            out += d["members"]
            for a, b in self.d["includes"]:
                if a == iface and b in self.d["mixin"]:
                    out += self.d["mixin"][b]["members"]
            iface = d["base"]
        return out

    def unique(self, name):
        n, k = name, 2
        while n in self.names:
            n = f"{name}_{k}"
            k += 1
        self.names.add(n)
        return n

    def op(self, fname, obj, jsname, args, ret, static=False):
        """One function per argument list; `obj` is the name of the object parameter (None for static ones)."""
        lists = []
        for a in [args]:
            req = [x for x in a if not x["optional"]]
            if any(x["variadic"] for x in a):
                a = [x for x in a if not x["variadic"]]
            lists.append(req)
            if len(req) < len(a):
                lists.append(a)
        return lists

    def emit(self, name, obj, call, args, ret, doc=""):
        rt, _ = self.ty.fledge(ret)
        if rt.startswith("["):
            rt = "ptr"  # typed arrays come back as handles: js.read_f32s copies them
        params, jsps, jsargs = [], [], []
        if obj:
            params.append(f"{obj}: ptr")
            jsps.append("o")
        variants = [("", None)]
        for a in args:
            t, conv = self.ty.fledge(a["type"])
            n = ident(a["name"])
            if t == "[u8]" and self.ty.resolve(a["type"])[1] in ("BufferSource", "AllowSharedBufferSource", "ArrayBufferView", "ArrayBuffer"):
                variants = [("", None), ("_f32", "[f32]"), ("_u16", "[u16]"), ("_i32", "[int]")]
                if self.prefix == "gpu":
                    variants.append(("_object", "ptr"))
            params.append((n, t))
            jsps.append(n)
            jsargs.append(conv.replace("x", n) if conv else n)
        base = None
        for suffix, buf in variants:
            fname = self.unique(name + suffix)
            sym = f"fdg_{self.prefix}_{fname}"
            ps = [p if isinstance(p, str) else f"{p[0]}: {buf if buf and p[1] == '[u8]' else p[1]}" for p in params]
            r = f" -> {rt}" if rt else ""
            if doc:
                self.fdg.append(f"// {doc}")
            self.fdg.append(f"extern fn {fname}({', '.join(ps)}){r} = \"{sym}\"")
            if base:
                self.js.append(f"export const {sym} = {base};")
            else:
                base = sym
                self.js.append(f"export const {sym} = ({', '.join(jsps)}) => {call}({', '.join(jsargs)});")

    def interface(self, iface, prefix, obj):
        ms = self.members_of(iface)
        ops = {}
        for m in ms:
            if m["kind"] == "op" and not m["static"]:
                ops.setdefault(m["name"], []).append(m)
        done = set()
        for m in ms:
            if m["kind"] == "attr" and not m["static"]:
                n = prefix + ident(m["name"])
                if n in done:
                    continue
                done.add(n)
                t, _ = self.ty.fledge(m["type"])
                t = "ptr" if t.startswith("[") else t
                sym = self.unique(n)
                self.fdg.append(f"extern fn {sym}({obj}: ptr) -> {t} = \"fdg_{self.prefix}_{sym}\"")
                self.js.append(f"export const fdg_{self.prefix}_{sym} = o => o.{m['name']};")
                if not m["readonly"]:
                    s = self.unique(prefix + "set_" + ident(m["name"]))
                    self.fdg.append(f"extern fn {s}({obj}: ptr, v: {t}) = \"fdg_{self.prefix}_{s}\"")
                    self.js.append(f"export const fdg_{self.prefix}_{s} = (o, v) => {{ o.{m['name']} = v; }};")
        for name, overloads in ops.items():
            # argument lists: each overload without and with its optional arguments; repeated lists once
            lists = []
            for k, o in enumerate(overloads):
                for a in self.op(name, obj, name, o["args"], o["ret"]):
                    key = tuple(self.ty.fledge(x["type"])[0] for x in a)
                    if key not in [x[0] for x in lists]:
                        lists.append((key, a, o["ret"], k))
            # the first function takes the data (a buffer) where an overload does, with the fewest arguments
            data = [x for x in lists if "[u8]" in x[0]]
            if data:
                first = min(data, key=lambda x: len(x[0]))
                lists.remove(first)
                lists.insert(0, first)
            base, named = None, {}
            for key, a, ret, k in lists:
                n = prefix + ident(name)
                if base is not None:
                    extra = [x["name"] for x in a if x["name"] not in [y["name"] for y in base]]
                    if k in named:
                        n = named[k] + "_all"  # an overload with all its optional arguments
                    elif extra:
                        n += "_" + "_".join(ident(x).rstrip("_") for x in extra[:1])
                    else:
                        diff = next((x for x, y in zip(a, base) if self.ty.fledge(x["type"])[0] != self.ty.fledge(y["type"])[0]), None)
                        if diff is not None:
                            n += "_" + ident(diff["name"]).rstrip("_")
                else:
                    base = a
                named.setdefault(k, n)
                self.emit(n, obj, f"o.{name}", a, ret)

    def dictionary(self, name, fname):
        """A function that makes the dictionary from its required members; the others are set with js.set."""
        ms, d = [], name
        while d in self.d["dictionary"]:
            ms = [m for m in self.d["dictionary"][d]["members"] if m["kind"] == "field" and m["required"]] + ms
            d = self.d["dictionary"][d]["base"]
        ps, js = [], []
        for m in ms:
            t, conv = self.ty.fledge(m["type"])
            t = "[ptr]" if t == "[ptr]" else ("ptr" if t.startswith("[") and t != "[int]" else t)
            ps.append(f"{ident(m['name'])}: {t}")
            v = ident(m["name"])
            js.append(f"{m['name']}: {conv.replace('x', v) if conv else v}")
        n = self.unique(fname)
        args = ", ".join(ident(m["name"]) for m in ms)
        self.fdg.append(f"extern fn {n}({', '.join(ps)}) -> ptr = \"fdg_{self.prefix}_{n}\"")
        self.js.append(f"export const fdg_{self.prefix}_{n} = ({args}) => ({{ {', '.join(js)} }});")

    def consts(self, members, prefix=""):
        for m in members:
            if m["kind"] == "const":
                n = prefix + m["name"]
                if n in self.names:
                    continue
                self.names.add(n)
                v = m["value"]
                v = str(int(v, 16)) if v.lower().startswith("0x") else v
                self.fdg.append(f"const {n} = {v}")


def header(module, what):
    return [f"// Standard module `{module}`: {what}, generated by tools/webidl.py from vendor/webidl. Page: fledge spec {module}",
            "// EXPERIMENTAL; for `fledge build --target wasm32-browser`. Do not edit: change tools/webidl.py and run it.", ""]


def khronos():
    """The notice of the WebGL IDL, which its licence wants in every copy."""
    s = open(os.path.join(ROOT, "vendor/webidl/webgl1.idl"), encoding="utf-8").read()
    i = s.index("// Copyright (c)")
    return ["// Made from the WebGL specifications, https://registry.khronos.org/webgl/specs/latest/:", "//"] + s[i:s.index("\n\n", i)].split("\n") + [""]


# the notice that the W3C Software and Document License wants in derived files
W3C = ["// This software includes material copied from or derived from WebGPU, https://gpuweb.github.io/gpuweb/.",
       "// Copyright © 2026 World Wide Web Consortium. https://www.w3.org/copyright/software-license-2023/",
       "// The full notice: vendor/webidl/LICENSE.w3c in the Fledge repository.", ""]


def webgl(defs):
    g = Gen(defs, "webgl", "gl")
    g.fdg += header("webgl", "WebGL 2 for the browser") + khronos()
    g.fdg += ["use js", "", f'link "webgl.js"', ""]
    g.js += ["// JavaScript side of std/webgl.fdg, generated by tools/webidl.py. Do not edit.", ""] + khronos()
    g.fdg.append("// the WebGL 2 context of a canvas element: webgl.context(js.call1(doc, \"getElementById\", js.from_str(\"c\")))")
    g.fdg.append('extern fn context(canvas: ptr) -> ptr = "fdg_gl_context"')
    g.fdg.append('extern fn context_with(canvas: ptr, attributes: ptr) -> ptr = "fdg_gl_context_with"')
    g.js.append('export const fdg_gl_context = c => c.getContext("webgl2");')
    g.js.append('export const fdg_gl_context_with = (c, a) => c.getContext("webgl2", a);')
    g.names |= {"context", "context_with"}
    g.fdg.append("")
    ms = g.members_of("WebGL2RenderingContext")
    g.consts(ms)
    g.fdg.append("")
    g.interface("WebGL2RenderingContext", "", "gl")
    # the small objects with attributes: WebGLActiveInfo, WebGLShaderPrecisionFormat
    for iface, pre in [("WebGLActiveInfo", "active_info_"), ("WebGLShaderPrecisionFormat", "precision_format_")]:
        g.interface(iface, pre, "o")
    return g


def webgpu(defs):
    g = Gen(defs, "webgpu", "gpu")
    g.fdg += header("webgpu", "WebGPU for the browser") + W3C
    g.fdg += ["use js", "", f'link "webgpu.js"', ""]
    g.js += ["// JavaScript side of std/webgpu.fdg, generated by tools/webidl.py. Do not edit.", ""] + W3C
    extra = [
        ("// navigator.gpu, or 0 where the browser has no WebGPU", "gpu() -> ptr", "() => globalThis.navigator?.gpu"),
        ("// the WebGPU context of a canvas element", "context(canvas: ptr) -> ptr", 'c => c.getContext("webgpu")'),
        ("// navigator.gpu.getPreferredCanvasFormat()", "preferred_format() -> str", "() => navigator.gpu.getPreferredCanvasFormat()"),
    ]
    for doc, sig, js in extra:
        n = sig.split("(")[0]
        g.names.add(n)
        g.fdg += [doc, f'extern fn {sig} = "fdg_gpu_{n}"']
        g.js.append(f"export const fdg_gpu_{n} = {js};")
    g.fdg.append("")
    for ns, d in sorted(defs["namespace"].items()):
        g.consts(d["members"], snake(ns[3:] if ns.startswith("GPU") else ns).upper() + "_")
    g.fdg.append("")
    g.fdg.append("// descriptors and other dictionaries, from their required members: webgpu.buffer_descriptor(size, usage);")
    g.fdg.append("// set the others with js.set, js.set_num, js.set_str")
    for d in sorted(defs["dictionary"]):
        if d.startswith("GPU"):
            g.dictionary(d, snake(d[3:]))
    g.fdg.append("")
    names = sorted(n for n in defs["interface"] if n.startswith("GPU") and n not in ("GPUError", "GPUPipelineError"))
    for iface in names:
        pre = "gpu_" if iface == "GPU" else snake(iface[3:]) + "_"
        g.interface(iface, pre, snake(iface[3:]) if iface != "GPU" else "gpu")
    return g


def main():
    check = "--check" in sys.argv
    read = lambda n: open(os.path.join(ROOT, "vendor/webidl", n), encoding="utf-8").read()
    out = {}
    g = webgl(parse([read("webgl1.idl"), read("webgl2.idl")]))
    out["std/webgl.fdg"], out["std/webgl.js"] = "\n".join(g.fdg) + "\n", "\n".join(g.js) + "\n"
    g = webgpu(parse([read("webgpu.idl")]))
    out["std/webgpu.fdg"], out["std/webgpu.js"] = "\n".join(g.fdg) + "\n", "\n".join(g.js) + "\n"
    bad = 0
    for path, text in out.items():
        full = os.path.join(ROOT, path)
        if check:
            if not os.path.exists(full) or open(full, encoding="utf-8").read() != text:
                print(f"{path} is not what tools/webidl.py makes: run python3 tools/webidl.py")
                bad = 1
        else:
            open(full, "w", encoding="utf-8").write(text)
            print(f"{path}: {text.count(chr(10))} lines")
    sys.exit(bad)


if __name__ == "__main__":
    main()
