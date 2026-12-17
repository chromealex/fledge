# Vendored C libraries

Small, widely used libraries that standard modules compile in (see std/README.md, `std/lib/*.c`).

| Folder | Version | License | Used by |
|---|---|---|---|
| `stb/stb_image.h` | 2.30, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `stb/stb_image_write.h` | 1.16, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `miniaudio/miniaudio.h` | 0.11.25, github.com/mackron/miniaudio | public domain or MIT-0, `miniaudio/LICENSE.txt` | `audio` |

The copy of miniaudio.h carries a small change in its Web Audio backend (ignores a rejected autoplay resume of a
closed context); that backend is only built for Emscripten, never by Fledge.
