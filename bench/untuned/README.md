# Inputs that nobody tuned for

The tables of `bench/modules` use one generated file per module, and the code was made fast while looking at it. Here
the modules whose speed depends on the data (zip, image, json, csv, regex) run on many clearly different files, each
also in a small version that a fresh process handles once. All languages read the same files; outputs are compared.

```
python3 bench/untuned/bench.py gz-pack 5 --min          # gz-unpack, png-read, png-write, jpeg-read, jpeg-write,
python3 bench/untuned/bench.py json 5 --only=nested     # json, csv, regex
python3 bench/untuned/bench.py png-level 5              # PNG size and write time side by side, other levels too
python3 bench/untuned/bench.py size                     # sizes of gzip, PNG and JPEG, each read back and compared
```

The first run makes our files (`data.py`, `images.c`: fixed seeds, the same bytes everywhere) and unpacks the standard
sets from `$UNTUNED_CORPORA`. `SHA256SUMS` has the checksum of every file and archive; another one stops the run.
Programs: `gz`, `pic`, `walk` (JSON), `cells` (CSV), and those of `bench/modules/regex`.

Sizes are in [SIZES.md](SIZES.md). Run times follow when the modules are finished.

## Inputs

| Set | Files | Size | From | Licence or terms |
|---|---|---:|---|---|
| ours, gzip | source, docs, records, dna, base64, random, zeros | 23 MB | `data.py`; source and docs are this repository at 80dd7e70 | that of this repository |
| ours, JSON, CSV, regex | 3, 3 and 4 kinds | 106 MB | `data.py` | that of this repository |
| ours, pictures | see `images.c`; 1600x1200 and 96x96, PNG and JPEG | 8 MB | `images.c` | that of this repository |
| Canterbury | 11 files | 2.8 MB | https://corpus.canterbury.ac.nz/resources/cantrbry.zip | not stated |
| Silesia | 12 files | 212 MB | https://mattmahoney.net/dc/silesia.zip | not stated |
| Kodak | kodim01 to kodim24, 768x512 | 15 MB | https://r0k.us/graphics/kodak/kodak/kodimNN.png | not stated formally; the page understands them as released by Kodak "for unrestricted usage" |

Silesia comes from a mirror, as the official server did not answer, and we have no checksum from its authors. The twelve
files match the MD5 sums that the mirror lists. The sets are not in this repository: put them into
`$UNTUNED_CORPORA/canterbury/cantrbry.zip`, `silesia/silesia.zip` and `kodak/kodimNN.png`.

JPEG is written at quality 91, where all of them keep the full resolution of colour (4:4:4); Pillow needs an option
for it. At 90 they differ: Fledge, stb and Pillow halve it (4:2:0), the image crate and GD do not, which is less work
and a smaller file for the first three at a lower PSNR. `bench.py size` stops when a file is not 4:4:4.

The PNG writer was tuned on six generated kinds of pictures (interface, photo, diagram, sprites, gradient, tiles), on
every third Kodak picture (01, 04, .. 22) and on pictures of its author's that are not here. Five generated kinds
(`held_out.h`: scan, dither, heatmap, night, terminal) and the other 16 Kodak pictures were kept back until c522784c;
the tables show both groups apart. The results led to the next version (adc90f41, RGB for opaque pictures), so for that
one only a third group is unseen: photos that come with macOS, read from `$UNTUNED_PHOTOS`. They are Apple's, not here.

| Pictures | May be used for tuning |
|---|---|
| generated: interface, photo, diagram, sprites, gradient, tiles | yes |
| Kodak 01, 04, 07, 10, 13, 16, 19, 22 | yes |
| generated: scan, dither, heatmap, night, terminal (`held_out.h`) | no, only to measure a finished version |
| the other 16 Kodak pictures | no, only to measure a finished version |
| the 31 photos of macOS | no, none of them, and those who tune are not told which they are |
Opaque pictures are written twice: from the same RGBA data by all, and with RGB data for the others, which is what
counts. Fledge's pictures are always RGBA, so it gets that both times, and writes RGB when nothing is transparent.
