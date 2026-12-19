# See pic.fdg. Pillow.
import io, statistics, sys, time
from PIL import Image

mode, path, n = sys.argv[1:4]
img = Image.open(path).convert("RGB" if mode.endswith(("rgb", "level")) else "RGBA")


def write(kind):
    out = io.BytesIO()
    if kind != "jpeg":
        img.save(out, "PNG")
    else:
        img.convert("RGB").save(out, "JPEG", quality=91, subsampling=0)
    return out.getvalue()


if mode.startswith("save-"):
    open(n, "wb").write(write(mode[5:]))
elif mode == "level":
    t = []
    for _ in range(int(n)):
        start, out = time.perf_counter(), io.BytesIO()
        img.save(out, "PNG", compress_level=int(sys.argv[4]))
        t.append(time.perf_counter() - start)
    print(len(out.getvalue()), statistics.median_high(t) * 1000)
elif mode == "read":
    for _ in range(1, int(n)):
        img = Image.open(path).convert("RGBA")
    print(f"{img.width}x{img.height}")
else:
    for _ in range(int(n)):
        out = write(mode)
    print(len(out))
