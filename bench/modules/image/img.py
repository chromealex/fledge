# image workloads with Pillow; see img.fdg. Pixels are RGBA as in Fledge.
import io, sys
from PIL import Image

work, folder = sys.argv[1], sys.argv[2]
img = Image.open(f"{folder}/{'big.png' if work == 'png-read' else 'big.jpg'}").convert("RGBA")
if work == "resize":
    s = img.resize((1000, 750), Image.BILINEAR)
    m = img.resize((2000, 1500), Image.BILINEAR)
    print(f"{s.width}x{s.height} {m.width}x{m.height}")
elif work == "png-write":
    out = io.BytesIO()
    img.save(out, "PNG")
    print("true" if out.tell() > 0 else "false")
elif work == "png-small":
    out = io.BytesIO()
    img.convert("RGB").save(out, "PNG", optimize=True)  # opaque: RGB, as Fledge writes it
    print(out.tell())
elif work == "jpeg-write":
    out = io.BytesIO()
    img.convert("RGB").save(out, "JPEG", quality=91, subsampling=0)
    print("true" if out.tell() > 0 else "false")
else:
    print(f"{img.width}x{img.height}")
