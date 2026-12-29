"""C that checks std/gl.fdg and std/gl.c against <GLES3/gl32.h>: the value of every constant that the header has, and
for every command that its type in std/gl.c takes the parameters of the header: the same sizes in the same order."""
import re
import sys

print("#include <stdint.h>\n#include <GLES3/gl32.h>")
for name, value in re.findall(r"^const (\w+)(?:: long)? = (-?\d+)$", open(sys.argv[1] + "/gl.fdg").read(), re.M):
    c = name if name.startswith("GL_") else "GL_" + name
    print(f"#ifdef {c}\n_Static_assert((int32_t){c} == (int32_t){value}, \"{c}\");\n#endif")
header = open("/usr/include/GLES3/gl32.h").read()
known = {n: p for n, p in re.findall(r"GL_APICALL [^;]*?GL_APIENTRY (gl\w+) \(([^;]*)\);", header)}
for n, params in re.findall(r"FDG_GL\((\w+), [\w *]+?, \(([^()]*)\)\)\(", open(sys.argv[1] + "/gl.c").read()):
    if "gl" + n not in known:
        continue
    want = [] if known["gl" + n] == "void" else [re.sub(r"\w+$", "", p.strip()) for p in known["gl" + n].split(",")]
    got = [] if params == "void" else [p.strip() for p in params.split(",")]
    assert len(want) == len(got), n
    for a, b in zip(want, got):
        print(f"_Static_assert(sizeof({a}) == sizeof({b}) && _Generic(({a})0, float: 1, default: 0) == _Generic(({b})0, float: 1, default: 0), \"{n}\");")
