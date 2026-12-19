# Vendored C libraries

Small, widely used libraries that standard modules compile in (see std/README.md, `std/lib/*.c`).

| Folder | Version | License | Used by |
|---|---|---|---|
| `stb/stb_image.h` | 2.30, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `stb/stb_image_write.h` | 1.16, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `miniaudio/miniaudio.h` | 0.11.25, github.com/mackron/miniaudio | public domain or MIT-0, `miniaudio/LICENSE.txt` | `audio` |

Code outside this folder that is adapted from stb, under the same terms: `std/lib/jpeg.c` (the JPEG writer of
stb_image_write.h: tables, colour conversion, DCT, file layout; its bit writer and vectors are new) and the JPEG
part of `std/lib/stb.c` (the loops over MCUs and rows of stb_image.h, changed to keep three rows of MCUs).

The copy of miniaudio.h carries a small change in its Web Audio backend (ignores a rejected autoplay resume of a
closed context); that backend is only built for Emscripten, never by Fledge.

## WebIDL of browser APIs

Not compiled: tools/webidl.py reads them to generate std/webgl.{fdg,js} and std/webgpu.{fdg,js} (spec/interop.md).
Fetched 2026-12-18.

| File | Source | License |
|---|---|---|
| `webidl/webgl1.idl` | registry.khronos.org/webgl/specs/latest/1.0/webgl.idl | Khronos (MIT-style), in the file |
| `webidl/webgl2.idl` | registry.khronos.org/webgl/specs/latest/2.0/webgl2.idl | Khronos (MIT-style), in the file |
| `webidl/webgpu.idl` | github.com/w3c/webref, ed/idl/webgpu.idl (IDL extracted from the WebGPU editor's draft) | W3C Software and Document License, `webidl/LICENSE.w3c` |
