#!/usr/bin/env python3
"""Makes what tests/asm/shim.c includes: simd.h (the "simd" block of src/runtime.c after prelude.h) and the part_*.c
files, copies of the product's C with fdg_ and FDG_PNG_ renamed, so that they can be linked next to Fledge's own runtime library.
Usage: parts.py ROOT OUT. ROOT is a checkout of the repository; files that it lacks are left out."""
import os, re, sys

root, out = sys.argv[1:3]
here = os.path.dirname(os.path.abspath(__file__))


def read(*p):
    return open(os.path.join(root, *p), encoding="utf-8").read()


def write(name, text):
    with open(os.path.join(out, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def renamed(text, to="shf_"):
    return re.sub(r"\bFDG_PNG_", to.upper() + "PNG_", re.sub(r"\bfdg_", to, text))


runtime = read("src", "runtime.c")
m = re.search(r"^// ---- simd begin.*?^// ---- simd end", runtime, re.S | re.M)
write("simd.h", open(os.path.join(here, "prelude.h")).read() + m.group(0) + "\n")
write("part_encoding.c", renamed(read("std", "encoding.c")))
if os.path.exists(os.path.join(root, "std", "crypto.c")):
    # Newer modules cache CPU features with the runtime's one-time initialization.
    once = re.search(r"^TN [^\n]*int tn_once_first\(.*?^TN void tn_once_end[^\n]*", runtime, re.M | re.S)
    write("part_crypto.c", (once.group(0) + "\n" if once else "") + renamed(read("std", "crypto.c")))
if os.path.exists(os.path.join(root, "std", "lib", "jpeg.c")):
    write("part_jpeg.c", renamed(read("std", "lib", "jpeg.c")))
if os.path.exists(os.path.join(root, "std", "lib", "png.c")):
    write("part_png.c", renamed(read("std", "lib", "png.c")))
    write("part_png_c.c", renamed(read("std", "lib", "png.c"), "shg_"))
if os.path.exists(os.path.join(root, "std", "inflate.c")):
    write("part_inflate.c", renamed(read("std", "inflate.c")))
image = read("std", "image.c")
m = re.search(r"^typedef struct \{[^}]*\} fdg_image_kernel;.*?^// Rows are scaled", image, re.S | re.M)
if "fdg_image_resize_row" in image:  # only the scaling of a row: the rest needs the runtime
    write("part_image.c", renamed(m.group(0)) + "\n")
audio = read("std", "audio.c")
m = re.search(r"^typedef float fdg_audio_f4.*?^void fdg_audio_mix\(.*?^\}", audio, re.S | re.M)
if m:  # only the mixing: the rest needs the runtime and miniaudio
    write("part_audio.c", renamed(m.group(0)) + "\n")
write("part_stb.h", read("vendor", "stb", "stb_image.h"))
writer = read("vendor", "stb", "stb_image_write.h")
if "fdg_png_subtract" in writer:  # a version with vector code of Fledge's in it
    write("part_stbw.h", renamed(writer, "shw_"))
