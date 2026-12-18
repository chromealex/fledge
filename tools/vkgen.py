#!/usr/bin/env python3
"""Generates the standard module vk (std/vk.fdg, std/vk.c) from the Vulkan registry vk.xml.

    curl -sSLo vk.xml https://raw.githubusercontent.com/KhronosGroup/Vulkan-Headers/v1.3.296/registry/vk.xml
    python3 -I tools/vkgen.py vk.xml            # writes std/vk.fdg, std/vk.c
    python3 -I tools/vkgen.py vk.xml --check F  # also writes F: C that checks every offset against <vulkan/vulkan.h>

What is generated (spec/modules/vk.md):
- every command of Vulkan 1.0-1.3 and of the extensions in EXTENSIONS: `extern fn` to a C wrapper that calls
  through a table of function pointers, filled by vkGetInstanceProcAddr / vkGetDeviceProcAddr;
- every struct and union they need: its size and C layout; `new_S(m)` (zeroed, sType set), `S_field(p, v)` to set,
  `get_S_field(p)` to read, and the address of struct and array fields;
- every enum and flag value, and the API constants, as `const`.
Only 64-bit targets (pointers and handles are 8 bytes).
"""
import re
import sys
import xml.etree.ElementTree as ET

VERSIONS = ["VK_VERSION_1_0", "VK_VERSION_1_1", "VK_VERSION_1_2", "VK_VERSION_1_3"]
EXTENSIONS = [
    "VK_KHR_surface", "VK_KHR_swapchain", "VK_EXT_debug_utils",
    "VK_KHR_portability_enumeration", "VK_KHR_portability_subset",
    "VK_KHR_xlib_surface", "VK_KHR_wayland_surface", "VK_KHR_win32_surface", "VK_KHR_android_surface",
    "VK_EXT_metal_surface",
    "VK_KHR_deferred_host_operations", "VK_KHR_acceleration_structure", "VK_KHR_ray_query",
    "VK_KHR_push_descriptor", "VK_EXT_robustness2",
]
# platform types: (size, align, Fledge type of a value) ; None = only behind a pointer
EXTERNAL = {
    "void": None, "char": (1, 1, "int"), "float": (4, 4, "f32"), "double": (8, 8, "f64"),
    "int8_t": (1, 1, "int"), "uint8_t": (1, 1, "int"), "int16_t": (2, 2, "int"), "uint16_t": (2, 2, "int"),
    "int32_t": (4, 4, "int"), "uint32_t": (4, 4, "long"), "int64_t": (8, 8, "long"), "uint64_t": (8, 8, "long"),
    "size_t": (8, 8, "long"), "int": (4, 4, "int"),
    "Display": None, "Window": (8, 8, "long"), "VisualID": (8, 8, "long"),
    "wl_display": None, "wl_surface": None, "ANativeWindow": None, "CAMetalLayer": None,
    "HINSTANCE": (8, 8, "ptr"), "HWND": (8, 8, "ptr"), "HANDLE": (8, 8, "ptr"), "HMONITOR": (8, 8, "ptr"),
    "DWORD": (4, 4, "long"), "LPCWSTR": (8, 8, "ptr"), "SECURITY_ATTRIBUTES": None,
}
# C scalar types of the wrappers by Fledge type, for parameters and results
CT = {"int": "int32_t", "long": "int64_t", "f32": "float", "f64": "double", "bool": "_Bool", "ptr": "void *"}


def text(e):
    return "".join(e.itertext())


def before(e):
    """the text of a member, param or proto before its name: const, the type, *"""
    s = e.text or ""
    for c in e:
        if c.tag == "name":
            return s
        s += (c.text or "") + (c.tail or "")
    return s


def after(e):
    n = e.find("name")
    return "".join(n.tail or "") + "".join(text(c) + (c.tail or "") for c in list(e)[list(e).index(n) + 1:])


def api_ok(e):
    a = e.get("api")
    return a is None or "vulkan" in a.split(",")


class Reg:
    def __init__(self, path):
        self.root = ET.parse(path).getroot()
        self.types = {}
        for t in self.root.find("types"):
            if t.tag == "type" and api_ok(t):
                n = t.get("name") or (t.find("name").text if t.find("name") is not None else None)
                if n:
                    self.types[n] = t
        self.enums = {}  # enum block name -> element
        self.consts = {}  # API constant name -> element
        for es in self.root.findall("enums"):
            if es.get("name") == "API Constants":
                for e in es:
                    if e.tag == "enum":
                        self.consts[e.get("name")] = e
            else:
                self.enums[es.get("name")] = es
        self.cmds = {}
        for c in self.root.find("commands"):
            if not api_ok(c):
                continue
            if c.get("alias"):
                self.cmds[c.get("name")] = c
            else:
                self.cmds[c.find("proto/name").text] = c
        self.exts = {e.get("name"): e for e in self.root.find("extensions")}

    def resolve(self, name):
        """the type element behind aliases"""
        t = self.types[name]
        while t.get("alias"):
            t = self.types[t.get("alias")]
        return t


def depends_ok(expr, have):
    """`depends` of a require: names joined by + (and) and , (or), with ( )"""
    if not expr:
        return True
    toks = re.findall(r"[A-Za-z0-9_:]+|[+,()]", expr)
    pos = [0]

    def prim():
        t = toks[pos[0]]
        pos[0] += 1
        if t == "(":
            v = orx()
            pos[0] += 1
            return v
        return t in have

    def andx():
        v = prim()
        while pos[0] < len(toks) and toks[pos[0]] == "+":
            pos[0] += 1
            v = prim() and v
        return v

    def orx():
        v = andx()
        while pos[0] < len(toks) and toks[pos[0]] == ",":
            pos[0] += 1
            v = andx() or v
        return v

    return orx()


class Gen:
    def __init__(self, reg):
        self.r = reg
        self.want_types, self.want_cmds = [], []
        self.ext_enums = {}  # enum block -> [(name, value)]
        self.plain = []  # (name, value) of extension constants (spec versions, names)
        self.ext_of_cmd = {}
        have = set(VERSIONS) | set(EXTENSIONS)
        reqs = []
        for f in self.r.root.findall("feature"):
            if f.get("name") in VERSIONS and api_ok(f):
                reqs += [(r, None) for r in f.findall("require") if api_ok(r)]
        for n in EXTENSIONS:
            x = self.r.exts[n]
            reqs += [(r, x) for r in x.findall("require") if api_ok(r) and depends_ok(r.get("depends"), have)]
        seen_t, seen_c = set(), set()
        prot = {pl.get("name"): pl.get("protect") for pl in self.r.root.find("platforms")}
        self.protect = {}
        for r, x in reqs:
            if x is not None and x.get("platform"):
                for e in r.findall("type"):
                    self.protect[e.get("name")] = prot[x.get("platform")]
            for e in r:
                if e.tag == "type" and e.get("name") not in seen_t:
                    seen_t.add(e.get("name"))
                    self.want_types.append(e.get("name"))
                elif e.tag == "command" and e.get("name") not in seen_c:
                    seen_c.add(e.get("name"))
                    self.want_cmds.append(e.get("name"))
                elif e.tag == "enum" and api_ok(e):
                    self.add_enum(e, x)
        # types used by members and parameters, transitively
        for c in self.want_cmds:
            for p in self.cmd(c).findall("param"):
                if api_ok(p):
                    self.need(p.find("type").text, seen_t)
        i = 0
        while i < len(self.want_types):
            n = self.want_types[i]
            i += 1
            t = self.r.types.get(n)
            if t is None:
                continue
            if t.get("alias"):
                self.need(t.get("alias"), seen_t)
            for m in t.findall("member"):
                if api_ok(m):
                    self.need(m.find("type").text, seen_t)
            if t.get("category") == "bitmask":
                b = t.get("requires") or t.get("bitvalues")
                if b:
                    self.need(b, seen_t)
                if t.find("type") is not None:
                    self.need(t.find("type").text, seen_t)
        self.layouts = {}

    def need(self, n, seen):
        if n not in seen:
            seen.add(n)
            self.want_types.append(n)

    def cmd(self, n):
        c = self.r.cmds[n]
        while c.get("alias"):
            c = self.r.cmds[c.get("alias")]
        return c

    def add_enum(self, e, x):
        n = e.get("name")
        ext = e.get("extends")
        if e.get("alias"):
            v = ("alias", e.get("alias"))
        elif e.get("offset") is not None:
            num = int(e.get("extnumber") or x.get("number"))
            v = 1000000000 + (num - 1) * 1000 + int(e.get("offset"))
            if e.get("dir") == "-":
                v = -v
        elif e.get("bitpos") is not None:
            v = 1 << int(e.get("bitpos"))
        elif e.get("value") is not None:
            v = e.get("value")
        else:
            return  # a reference to a constant defined elsewhere
        if ext:
            self.ext_enums.setdefault(ext, []).append((n, v))
        else:
            self.plain.append((n, v))

    # ---- layout ----
    def scalar(self, tn):
        """(size, align, fledge type) of a value of the type, or None if it is a struct or union"""
        if tn in EXTERNAL:
            return EXTERNAL[tn]
        t = self.r.resolve(tn)
        cat = t.get("category")
        if cat == "handle" or cat == "funcpointer":
            return (8, 8, "ptr")
        if cat == "enum":
            es = self.r.enums.get(t.get("name"))
            if es is not None and es.get("type") == "bitmask":
                return (8, 8, "long") if es.get("bitwidth") == "64" else (4, 4, "long")
            return (4, 4, "int")
        if cat == "bitmask":
            base = t.find("type").text
            return (8, 8, "long") if base == "VkFlags64" else (4, 4, "long")
        if cat == "basetype":
            base = t.find("type")
            if base is None:
                return None  # opaque platform type
            if tn == "VkBool32":
                return (4, 4, "bool")
            return self.scalar(base.text)
        if cat in ("struct", "union"):
            return None
        raise SystemExit(f"unknown type {tn} ({cat})")

    def array_len(self, m):
        """the product of the [N] of a member, or None"""
        tail = "".join(m.find("name").tail or "") if m.find("name") is not None else ""
        en = m.find("enum")
        dims = re.findall(r"\[(\d*)\]", tail)
        if en is not None:
            v = self.const_value(en.text)
            return int(v) * (int(dims[1]) if len(dims) > 1 and dims[1] else 1)
        if dims:
            n = 1
            for d in dims:
                n *= int(d)
            return n
        return None

    def const_value(self, name):
        e = self.r.consts[name]
        if e.get("alias"):
            return self.const_value(e.get("alias"))
        return e.get("value")

    def members(self, tn):
        t = self.r.resolve(tn)
        return [m for m in t.findall("member") if api_ok(m)]

    def layout(self, tn):
        """(size, align, [(member, offset, kind, fledge type, count, bits)])"""
        tn = self.r.resolve(tn).get("name")
        if tn in self.layouts:
            return self.layouts[tn]
        t = self.r.types[tn]
        union = t.get("category") == "union"
        off, size, align, out = 0, 0, 1, []
        bit_unit = None  # (offset, used bits) of the current 32-bit unit of bitfields
        for m in self.members(tn):
            mt = m.find("type").text
            name = m.find("name").text
            full = text(m)
            ptr = "*" in before(m)
            n = self.array_len(m)
            bits = re.search(r":(\d+)\s*$", full)
            if bits:
                b = int(bits.group(1))
                if bit_unit is None or bit_unit[1] + b > 32:
                    off = (off + 3) // 4 * 4
                    bit_unit = [off, 0]
                    off += 4
                    align = max(align, 4)
                out.append((name, bit_unit[0], "bits", "long", None, (bit_unit[1], b)))
                bit_unit[1] += b
                size = max(size, off)
                continue
            bit_unit = None
            if ptr:
                s, a, kind, ft = 8, 8, "ptr", "ptr"
            else:
                sc = self.scalar(mt)
                if sc is None:
                    s, a, _ = self.layout(mt)
                    kind, ft = "struct", "ptr"
                else:
                    s, a, ft = sc
                    kind = "scalar"
            if n:
                kind = "array" if kind != "struct" else "struct"
                s *= n
            at = 0 if union else (off + a - 1) // a * a
            out.append((name, at, kind, ft, n, (s, mt)))
            off = at + s
            size = max(size, off)
            align = max(align, a)
        size = (size + align - 1) // align * align
        self.layouts[tn] = (size, align, out)
        return self.layouts[tn]

    # ---- output ----
    def fdg_value(self, v):
        if isinstance(v, int):
            return str(v)
        s = v.strip()
        if s.startswith('"'):
            return s
        s = s.replace("(", "").replace(")", "")
        if s == "~0ULL":
            return "-1"
        if s == "~0U":
            return "0xFFFFFFFF"
        if s == "~1U":
            return "0xFFFFFFFE"
        if s == "~2U":
            return "0xFFFFFFFD"
        m = re.fullmatch(r"(-?[0-9.]+)F", s)
        if m:
            return m.group(1) if "." in m.group(1) else m.group(1) + ".0"
        m = re.fullmatch(r"(-?(?:0x[0-9A-Fa-f]+|\d+))(U|ULL|LL)?", s)
        if m:
            return m.group(1)
        raise SystemExit(f"constant {v!r}")

    def emit(self):
        fd, c = [], []
        structs = [n for n in self.want_types if n in self.r.types and not self.r.types[n].get("alias")
                   and self.r.types[n].get("category") in ("struct", "union")]
        # constants
        consts = {}
        order = []

        def add(n, v):
            if n.startswith("VK_") and n not in consts:
                consts[n] = v
                order.append(n)
        for n, e in self.r.consts.items():
            if not e.get("alias"):
                add(n, e.get("value"))
        for n, e in self.r.consts.items():
            if e.get("alias"):
                add(n, ("alias", e.get("alias")))
        blocks = [n for n in self.want_types if n in self.r.enums]
        for n in self.want_types:
            t = self.r.types.get(n)
            if t is not None and t.get("category") == "bitmask" and (t.get("requires") or t.get("bitvalues")):
                b = t.get("requires") or t.get("bitvalues")
                if b in self.r.enums and b not in blocks:
                    blocks.append(b)
        for b in blocks + [b for b in self.ext_enums if b not in blocks]:
            es = self.r.enums.get(b)
            if es is not None:
                for e in es:
                    if e.tag != "enum" or not api_ok(e) or e.get("deprecated") == "aliased":
                        continue
                    if e.get("alias"):
                        add(e.get("name"), ("alias", e.get("alias")))
                    elif e.get("bitpos") is not None:
                        add(e.get("name"), 1 << int(e.get("bitpos")))
                    else:
                        add(e.get("name"), e.get("value"))
            for n, v in self.ext_enums.get(b, []):
                add(n, v)
        for n, v in self.plain:
            add(n, v)
        fd.append("// constants of the API, enums and flags; names without VK_")
        for n in order:
            v = consts[n]
            depth = 0
            while isinstance(v, tuple) and depth < 8:
                v = consts.get(v[1], None)
                depth += 1
            if v is None or isinstance(v, tuple):
                continue
            fd.append(f"const {n[3:]} = {self.fdg_value(v)}")
        fd.append("")
        # structs
        fd.append("// structs: size, new_S(m) zeroed with sType, S_field(p, v) sets, get_S_field(p) reads,")
        fd.append("// S_field(p) of a struct or array field is its address; array_S(m, n), at_S(p, i) for arrays")
        checks = []
        for sn in structs:
            size, align, ms = self.layout(sn)
            short = sn[2:]
            if checks and checks[-1] != "#endif" and any(l.startswith("#ifdef") for l in checks[-200:]) and \
                    max(i for i, l in enumerate(checks) if l.startswith("#ifdef")) > max([i for i, l in enumerate(checks) if l == "#endif"] or [-1]):
                checks.append("#endif")
            if sn in self.protect:
                checks.append(f"#ifdef {self.protect[sn]}")
            checks.append(f"_Static_assert(sizeof({sn}) == {size}, \"{sn}\");")
            stype = None
            for m in self.members(sn):
                if m.find("name").text == "sType" and m.get("values"):
                    stype = m.get("values").split(",")[0]
            fd.append(f"const SIZE_{short} = {size}")
            if stype:
                fd.append(f"fn new_{short}(m: ptr) -> ptr {{\n\tlet p = _alloc(m, {size})\n\t_put32(p, 0, {self.fdg_value(consts[stype])})\n\treturn p\n}}")
                fd.append(f"fn array_{short}(m: ptr, n: int) -> ptr {{\n\tlet p = _alloc(m, long(n) * {size})\n\tfor i in 0..n {{\n\t\t_put32(p, long(i) * {size}, {self.fdg_value(consts[stype])})\n\t}}\n\treturn p\n}}")
            else:
                fd.append(f"fn new_{short}(m: ptr) -> ptr {{\n\treturn _alloc(m, {size})\n}}")
                fd.append(f"fn array_{short}(m: ptr, n: int) -> ptr {{\n\treturn _alloc(m, long(n) * {size})\n}}")
            fd.append(f"fn at_{short}(p: ptr, i: int) -> ptr {{\n\treturn _off(p, long(i) * {size})\n}}")
            for (name, off, kind, ft, n, extra) in ms:
                if kind != "bits":
                    checks.append(f"_Static_assert(offsetof({sn}, {name}) == {off}, \"{sn}.{name}\");")
                if name == "sType" and stype:
                    continue
                f = f"{short}_{name}"
                if kind in ("struct", "array"):
                    fd.append(f"fn {f}(p: ptr) -> ptr {{\n\treturn _off(p, {off})\n}}")
                    continue
                if kind == "bits":
                    lo, b = extra
                    fd.append(f"fn {f}(p: ptr, v: long) {{\n\t_putbits(p, {off}, {lo}, {b}, v)\n}}")
                    fd.append(f"fn get_{f}(p: ptr) -> long {{\n\treturn _getbits(p, {off}, {lo}, {b})\n}}")
                    continue
                s = extra[0]
                put, get = {
                    ("ptr", 8): ("_putp", "_getp"), ("long", 8): ("_put64", "_get64"), ("long", 4): ("_put32", "_getu32"),
                    ("int", 4): ("_put32", "_get32"), ("int", 2): ("_put16", "_get16"), ("int", 1): ("_put8", "_get8"),
                    ("f32", 4): ("_putf", "_getf"), ("f64", 8): ("_putd", "_getd"), ("bool", 4): ("_putb", "_getb"),
                }[(ft, s)]
                fd.append(f"fn {f}(p: ptr, v: {ft}) {{\n\t{put}(p, {off}, v)\n}}")
                fd.append(f"fn get_{f}(p: ptr) -> {ft} {{\n\treturn {get}(p, {off})\n}}")
        fd.append("")
        if max([i for i, l in enumerate(checks) if l.startswith("#ifdef")] or [-1]) > max([i for i, l in enumerate(checks) if l == "#endif"] or [-1]):
            checks.append("#endif")
        # commands
        fd.append("// commands: the name without vk; handles and pointers are ptr")
        table = []
        for cn in self.want_cmds:
            cmd = self.cmd(cn)
            proto = cmd.find("proto")
            rt = proto.find("type").text
            rptr = "*" in before(proto)
            params = [p for p in cmd.findall("param") if api_ok(p)]
            sig = []
            for p in params:
                pn = p.find("name").text
                if "*" in before(p) or "[" in after(p):
                    sig.append((pn, "ptr"))
                    continue
                sc = self.scalar(p.find("type").text)
                if sc is None:
                    raise SystemExit(f"{cn}: struct by value {pn}")
                sig.append((pn, sc[2]))
            if rt == "void" and not rptr:
                ret = None
            else:
                ret = "ptr" if rptr else self.scalar(rt)[2]
            first = params[0].find("type").text if params else ""
            level = "device" if first in ("VkDevice", "VkQueue", "VkCommandBuffer") else \
                "instance" if first in ("VkInstance", "VkPhysicalDevice") else "global"
            if cn == "vkGetInstanceProcAddr":
                level = "global"
            i = len(table)
            table.append((cn, level))
            fname = cn[2:]
            fparams = ", ".join(f"{_fdg_name(pn)}: {t}" for pn, t in sig)
            fd.append(f"extern fn {fname}({fparams}){' -> ' + ret if ret else ''} = \"fdg_vk_{fname}\"")
            cparams = ", ".join(f"{CT[t]} a{j}" for j, (_, t) in enumerate(sig)) or "void"
            cargs = ", ".join(f"a{j}" for j in range(len(sig)))
            cret = CT[ret] if ret else "void"
            # the real C types: u32 for long of 4 bytes, VkBool32 as uint32_t
            real = []
            for j, p in enumerate(params):
                t = sig[j][1]
                if t == "long" and sig[j][1] != "ptr":
                    sc = self.scalar(p.find("type").text)
                    real.append("uint32_t" if sc and sc[0] == 4 else "int64_t")
                elif t == "bool":
                    real.append("uint32_t")
                else:
                    real.append(CT[t])
            rreal = cret
            if ret == "long" and self.scalar(rt)[0] == 4:
                rreal = "uint32_t"
            if ret == "bool":
                rreal = "uint32_t"
            fpt = f"{rreal} (VKAPI *)({', '.join(real) or 'void'})"
            call = f"(({fpt})fdg_vk_fp[{i}])({', '.join(f'({real[j]})a{j}' for j in range(len(sig)))})"
            if ret == "bool":
                c.append(f"{cret} fdg_vk_{fname}({cparams}) {{ return {call} != 0; }}")
            elif ret:
                c.append(f"{cret} fdg_vk_{fname}({cparams}) {{ return ({cret}){call}; }}")
            else:
                c.append(f"{cret} fdg_vk_{fname}({cparams}) {{ {call}; }}")
            _ = cargs
        head = [f"static void *fdg_vk_fp[{len(table)}];",
                "static const char *const fdg_vk_names[] = {" + ", ".join(f'"{n}"' for n, _ in table) + "};",
                "static const unsigned char fdg_vk_level[] = {" + ", ".join(
                    {"global": "0", "instance": "1", "device": "2"}[l] for _, l in table) + "};",
                f"#define FDG_VK_COUNT {len(table)}"]
        return fd, head + c, checks, structs


def _fdg_name(n):
    return {"type": "type_", "fn": "fn_", "match": "match_", "in": "in_"}.get(n, n)


def main():
    a = sys.argv[1:]
    reg = Reg(a[0])
    g = Gen(reg)
    fd, c, checks, structs = g.emit()
    root = __file__.rsplit("/tools/", 1)[0]
    fhead = open(root + "/tools/vk_head.fdg").read()
    chead = open(root + "/tools/vk_head.c").read()
    open(root + "/std/vk.fdg", "w").write(fhead + "\n// ---- generated by tools/vkgen.py from vk.xml; do not edit below ----\n\n" + "\n".join(fd) + "\n")
    open(root + "/std/vk.c", "w").write(chead.replace("// @TABLE\n", "\n".join(c[:4]) + "\n") + "\n// ---- generated by tools/vkgen.py from vk.xml; do not edit below ----\n" + "\n".join(c[4:]) + "\n")
    if "--check" in a:
        out = a[a.index("--check") + 1]
        open(out, "w").write("#define VK_ENABLE_BETA_EXTENSIONS\n#include <stddef.h>\n#include <vulkan/vulkan.h>\n" + "\n".join(checks) + "\nint main(void) { return 0; }\n")
    print(f"vk: {len(structs)} structs, {sum(1 for l in c if l.startswith(('int', 'void', 'int64', '_Bool', 'float')))} commands", file=sys.stderr)


if __name__ == "__main__":
    main()
