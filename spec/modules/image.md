# image: PNG and JPEG pictures

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Read, write, scale, cut and combine pictures. Decoding and encoding come from stb_image (vendored); PNG files are
written by Fledge's own encoder, which looks for repeated parts only where a short trial finds them: 4 to 10 times as
fast as zlib at level 2 on photos, about 2 times on text and user interfaces. Files were at most 1.15 times as
large in our tests, often smaller. A picture without transparency is written as RGB, without alpha; reading it gives
the same RGBA pixels.

PNG files without transparency are inflated by libdeflate (vendored, MIT). A program that reads pictures
(`read`, `decode`) contains it, so when you give such a program to others, include libdeflate's MIT notice:
part 1 of `THIRD-PARTY-NOTICES` (`fledge spec licenses` lists what each module needs). stb is public domain and
asks for nothing.

```
struct Image { width: int, height: int, pixels: [u8] }
```

Pixels are RGBA, 4 bytes each, rows from the top: pixel (x, y) starts at `(y * width + x) * 4`.
Colours as one number are `0xRRGGBBAA` longs.

| Call | Result |
|---|---|
| `read(path)` | `Image!`: PNG, JPEG, BMP, GIF (first frame), TGA, PSD, HDR, PNM; always 4 channels. A pipe works too (`/dev/stdin`, up to 2 GB): it is read into memory first |
| `decode(data)` | `Image!` from the bytes of such a file |
| `write(path, img)` | `!`: PNG, JPEG (quality 90), BMP or TGA, by the ending of path |
| `encode(img, format, quality)` | `[u8]!`: format "png", "jpg", "bmp" or "tga"; quality 1 to 100 for JPEG |
| `encode_small(img)` | `[u8]!`: a PNG file at the smallest size: each row with its best filter, then libdeflate at level 12 on pieces of about 2 MB of rows, three at once (more for pictures over 168 MB; FLEDGE_THREADS sets how many), each thread with about 9 MB. The same file however many threads. Up to a fifth smaller than `encode(img, "png", 0)`, and smaller than Pillow with `optimize=True`; much slower than `encode` |
| `new(width, height, rgba)` | a picture of one colour; 0 is transparent black |
| `resize(img, width, height)` | scaled copy; shrinking averages every pixel it covers |
| `crop(img, x, y, width, height)` | copy of a part, cut to the picture |
| `gray(img)` | grey copy |
| `paste(img, src, x, y)` | draws src onto img, blending by the alpha of src |
| `get(img, x, y)`, `set(img, x, y, rgba)` | one pixel |

`width` and `height` must fit `pixels`: after a change of one of them, others of these functions stop with FDG1008.
Errors are texts such as `photo.png: Unable to open file`.

A JPEG file that is cut off in its image data gives a picture: the part that could be read, the rest grey; a
progressive one can be an error instead. A PNG file that is cut off is an error. Single frames of Motion JPEG, which have no Huffman tables, are read with the
standard ones.

```
use image

fn main() {
	let photo = image.read("photo.jpg")?
	let small = image.resize(photo, photo.width/4, photo.height/4)
	image.paste(small, image.new(16, 16, 0xFF000080), 0, 0)
	image.write("thumb.png", image.gray(small))?
	print(str(small.width)+"x"+str(small.height))
}
```
