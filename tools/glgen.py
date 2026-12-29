#!/usr/bin/env python3
"""Generates the standard module gl (std/gl.fdg, std/gl.c) from the OpenGL registry gl.xml.

    curl -sSLo gl.xml https://raw.githubusercontent.com/KhronosGroup/OpenGL-Registry/main/xml/gl.xml
    python3 -I tools/glgen.py gl.xml   # writes std/gl.fdg, std/gl.c; tests/gl.sh draws with them

What is generated (spec/modules/gl.md):
- every command of OpenGL ES 2.0-3.2 but those of UNWRAPPED, and the desktop commands of DESKTOP: `extern fn` to a C
  wrapper that calls through a table of function pointers;
- for a command that takes data as `void *`: the variants `_u8`, `_f32` and `_int`, which take an array;
- every constant they use, and those of EXTENSIONS, as `const`.
"""
import os
import re
import shutil
import sys
import xml.etree.ElementTree as ET

VERSIONS = ["GL_ES_VERSION_2_0", "GL_ES_VERSION_3_0", "GL_ES_VERSION_3_1", "GL_ES_VERSION_3_2"]
WEB = VERSIONS[:2]
DESKTOP = ["glClearDepth", "glDepthRange", "glGetBufferSubData", "glPolygonMode", "glDrawBuffer", "glQueryCounter",
           "glGetQueryObjecti64v", "glGetQueryObjectui64v", "glMultiDrawArraysIndirect", "glMultiDrawElementsIndirect",
           "glBufferStorage", "glTexStorage1D", "glBindTextureUnit"]
DESKTOP_VERSIONS = ["GL_VERSION_3_0", "GL_VERSION_3_1", "GL_VERSION_3_2", "GL_VERSION_3_3"]
# constants of commands in DESKTOP and of formats
CONSTANTS = ["GL_TIMESTAMP", "GL_LINE", "GL_FILL", "GL_POINT", "GL_MAP_PERSISTENT_BIT", "GL_MAP_COHERENT_BIT",
             "GL_DYNAMIC_STORAGE_BIT", "GL_CLIENT_STORAGE_BIT", "GL_TEXTURE_CUBE_MAP_SEAMLESS"]
EXTENSIONS = [
    "GL_EXT_texture_filter_anisotropic", "GL_EXT_texture_compression_s3tc", "GL_EXT_texture_compression_s3tc_srgb",
    "GL_EXT_texture_compression_bptc", "GL_EXT_texture_compression_rgtc", "GL_KHR_texture_compression_astc_ldr",
    "GL_KHR_parallel_shader_compile", "GL_EXT_disjoint_timer_query", "GL_EXT_sRGB",
]
# strings of strings, pointers to pointers, callbacks: written by hand in tools/gl_head.* or left out
UNWRAPPED = {"glShaderSource", "glGetShaderInfoLog", "glGetProgramInfoLog"}
SCALAR = {
    "GLenum": ("int", "uint32_t"), "GLuint": ("int", "uint32_t"), "GLbitfield": ("int", "uint32_t"),
    "GLint": ("int", "int32_t"), "GLsizei": ("int", "int32_t"), "GLfloat": ("f32", "float"),
    "GLclampf": ("f32", "float"), "GLdouble": ("f64", "double"), "GLboolean": ("bool", "uint8_t"),
    "GLintptr": ("long", "intptr_t"), "GLsizeiptr": ("long", "intptr_t"), "GLint64": ("long", "int64_t"),
    "GLuint64": ("long", "uint64_t"), "GLsync": ("ptr", "void *"),
}
WRAPPER = {"int": "int32_t", "long": "int64_t", "f32": "float", "f64": "double", "bool": "_Bool", "ptr": "void *", "str": "const char *"}
ITEMS = {"int": "[int]", "long": "[long]", "f32": "[f32]", "f64": "[f64]", "bool": "[u8]"}
VARIANTS = {"u8": "[u8]", "f32": "[f32]", "int": "[int]"}
DATA = {"data", "pixels", "binary"}
KEYWORDS = set("fn struct test let var if else while for in return break continue assert true false match enum const use extern "
               "link parallel spawn lock int long f64 f32 bool str ptr len push pop map filter range min max abs print".split())
OWN = {"loaded", "load", "null", "offset", "integer", "number", "alloc"}  # names of tools/gl_head.fdg


def snake(n):
    n = re.sub(r"(\d)D\b", r"\1d", n)
    n = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", n)
    n = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", n)
    return re.sub(r"(?<=[a-z])(\d+)d\b", r"_\1d", n.lower())  # as in webgl: texImage2D is tex_image_2d


def ident(n):
    n = snake(n)
    return n + "_" if n in KEYWORDS or n in OWN else n


def kind(decl):
    """declaration of a parameter or result without its name -> (type in Fledge, C type of the driver), or None"""
    decl = " ".join(decl.replace("const", " ").split())
    base, stars = decl.rstrip("* "), decl.count("*")
    if stars == 0:
        return ("", "void") if base == "void" else SCALAR.get(base)
    if stars > 1:
        return None
    if base == "void":
        return "ptr", "void *"
    if base in ("GLchar", "GLubyte"):
        return "str", "const char *"
    if base not in SCALAR or base == "GLsync":
        return None
    return ITEMS[SCALAR[base][0]], "void *"


class Command:
    def __init__(self, e):
        proto = e.find("proto")
        self.name = proto.find("name").text
        self.result = kind("".join(proto.itertext()).rsplit(self.name, 1)[0])
        self.params = []
        for p in e.findall("param"):
            n = p.find("name").text
            decl = "".join(p.itertext()).rsplit(n, 1)[0]
            k = kind(decl)
            if k and k[0] == "str" and "const" not in decl:
                k = ("[u8]", "void *")  # text that the driver writes
            if k and k[0] == "ptr" and n in ("indices", "indirect", "pointer"):
                k = ("long", "void *")  # a place in the bound buffer
            self.params.append((n, k))
        self.ok = self.result is not None and all(k for _, k in self.params) and self.name not in UNWRAPPED


def main():
    root = ET.parse(sys.argv[1]).getroot()
    commands = {c.name: c for c in map(Command, root.find("commands"))}
    enums = {}
    for block in root.findall("enums"):
        for e in block.findall("enum"):
            if e.get("api") in (None, "gles2") or e.get("name") not in enums:
                enums[e.get("name")] = e.get("value")
    names, web, consts = set(), set(), dict.fromkeys(CONSTANTS)
    features = {f.get("name"): f for f in root.findall("feature")}
    for v in VERSIONS + DESKTOP_VERSIONS:
        for r in features[v].findall("require"):
            consts.update(dict.fromkeys(e.get("name") for e in r.findall("enum")))
            if v in VERSIONS:
                got = {c.get("name") for c in r.findall("command")}
                names |= got
                if v in WEB:
                    web |= got
    for x in root.find("extensions"):
        if x.get("name") in EXTENSIONS:
            for r in x.findall("require"):
                consts.update(dict.fromkeys(e.get("name") for e in r.findall("enum")))
    web.add("glGetBufferSubData")  # getBufferSubData of WebGL 2: Emscripten has it under this name
    names = sorted(names | set(DESKTOP))
    here = os.path.dirname(os.path.abspath(__file__))

    fd, c = [], []
    for n in consts:
        value = int(enums[n], 0)
        wide = ""
        if n == "GL_TIMEOUT_IGNORED":
            value, wide = -1, ": long"
        elif value > 0x7FFFFFFF:
            value -= 1 << 32
        fd.append(f"const {n[3:] if not n[3].isdigit() else n}{wide} = {value}")
    fd.append("")
    left = []
    for n in names:
        cmd = commands[n]
        if not cmd.ok:
            left.append(n)
            continue
        if n not in web:
            c.append("#ifndef __EMSCRIPTEN__")
        types = ", ".join(k[1] for _, k in cmd.params) or "void"
        result = cmd.result
        params = ", ".join(f"{WRAPPER.get(k[0], 'void *')} a{i}" for i, (_, k) in enumerate(cmd.params)) or "void"
        args = []
        for i, (_, k) in enumerate(cmd.params):
            args.append(f"(void *)(intptr_t)a{i}" if k == ("long", "void *") else f"({k[1]})a{i}" if WRAPPER.get(k[0]) != k[1] and k[1] != "void *" else f"a{i}")
        call = f"FDG_GL({n[2:]}, {result[1]}, ({types}))({', '.join(args)})"
        out = WRAPPER[result[0]] if result[0] else "void"
        body = f"{call};" if not result[0] else f"return {call} != 0;" if result[0] == "bool" else f"return ({out}){call};"
        if n in web:
            c.append(f"FDG_GL_WEB({result[1]}, {n}, ({types}))")
        c.append(f"{out}{'' if out.endswith('*') else ' '}fdg_{n}({params}) {{ {body} }}")
        if n not in web:
            c.append("#else")
            c.append(f"{out}{'' if out.endswith('*') else ' '}fdg_{n}({params}) {{ {'return 0; ' if result[0] else ''}}}")
            c.append("#endif")
        name = ident(n[2:])
        ret = f" -> {result[0]}" if result[0] else ""

        def header(name, swap=None):
            ps = ", ".join(f"{ident(p)}: {swap if swap and p in DATA and k[0] == 'ptr' else k[0]}" for p, k in cmd.params)
            return f'extern fn {name}({ps}){ret} = "fdg_{n}"'

        fd.append(header(name))
        if sum(p in DATA and k[0] == "ptr" for p, k in cmd.params) == 1:
            fd += [header(f"{name}_{v}", t) for v, t in VARIANTS.items()]
    table = [f"#define FDG_GL_COUNT {len(names)}",
             "// sorted: fdg_gl_index looks for a name by halves",
             "static const char *const fdg_gl_names[] = {" + ", ".join(f'"{n}"' for n in names) + "};",
             "enum { " + ", ".join(f"FDG_GL_{n[2:]}" for n in names) + " };",
             "#ifdef __EMSCRIPTEN__",
             "static const _Bool fdg_gl_web[] = {" + ", ".join("1" if n in web else "0" for n in names) + "};",
             "#define FDG_GL(name, result, params) gl##name",
             "#define FDG_GL_WEB(result, name, params) extern result name params;",
             "#else",
             "#define FDG_GL(name, result, params) ((result (GLAPI_ *) params)fdg_gl_fp[FDG_GL_##name])",
             "#define FDG_GL_WEB(result, name, params)",
             "#endif"]
    head = open(here + "/gl_head.c").read().replace("// @TABLE\n", "\n".join(table) + "\n")
    text = """
// ---- texts, by hand

FDG_GL_WEB(void, glShaderSource, (uint32_t, int32_t, void *, void *))
FDG_GL_WEB(void, glGetShaderInfoLog, (uint32_t, int32_t, void *, void *))
FDG_GL_WEB(void, glGetProgramInfoLog, (uint32_t, int32_t, void *, void *))
void fdg_gl_source_of_shader(int32_t shader, const char *text, int32_t n) {
    FDG_GL(ShaderSource, void, (uint32_t, int32_t, void *, void *))((uint32_t)shader, 1, (void *)&text, &n);
}
void fdg_gl_shader_log(int32_t shader, void *out, int32_t n) {
    FDG_GL(GetShaderInfoLog, void, (uint32_t, int32_t, void *, void *))((uint32_t)shader, n, 0, out);
}
void fdg_gl_program_log(int32_t program, void *out, int32_t n) {
    FDG_GL(GetProgramInfoLog, void, (uint32_t, int32_t, void *, void *))((uint32_t)program, n, 0, out);
}
"""
    os.makedirs(here + "/../std/gl/internal", exist_ok=True)
    shutil.copy(here + "/gl_core.fdg", here + "/../std/gl/internal/core.fdg")  # what the module keeps for itself
    mark = "// ---- generated by tools/glgen.py from gl.xml; do not edit below ----\n"
    open(here + "/../std/gl.c", "w").write(head + text + "\n" + mark + "\n".join(c) + "\n")
    open(here + "/../std/gl.fdg", "w").write(open(here + "/gl_head.fdg").read() + "\n" + mark + "\n" + "\n".join(fd) + "\n")
    print(f"{len(names) - len(left)} commands, {len(consts)} constants; without: {' '.join(sorted(set(left) - UNWRAPPED))}")


main()
