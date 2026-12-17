# window workloads with Pillow's ImageDraw on an RGBA image; see draw.fdg. Pillow draws lines and circles by its
# own rules, so its checksum (a CRC here) differs.
import sys, zlib
from PIL import Image, ImageDraw

W, H = 1280, 720
work, frames = sys.argv[1], int(sys.argv[2])
img = Image.new("RGBA", (W, H))
d = ImageDraw.Draw(img)
sprite = Image.new("RGBA", (32, 32))
sprite.putdata([(x * 8, y * 8, 0x80, (x + y) * 4) for y in range(32) for x in range(32)])


def rgb(c):
    return ((c >> 16) & 255, (c >> 8) & 255, c & 255, 255)


for f in range(frames):
    d.rectangle((0, 0, W - 1, H - 1), fill=rgb(0x102030))
    if work == "shapes":
        for i in range(300):
            x, y = (i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20
            d.rectangle((x, y, x + 10 + i % 90 - 1, y + 8 + i % 60 - 1), fill=rgb(i * 0x10101 + f))
        for i in range(100):
            d.line(((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720), fill=rgb(0xFFFFFF - i))
        for i in range(50):
            x, y, r = (i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30
            d.ellipse((x - r, y - r, x + r, y + r), fill=rgb(0x00FF00 + i * 3))
    else:
        for i in range(400):
            img.paste(sprite, ((i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16), sprite)
print(zlib.crc32(img.tobytes()))
