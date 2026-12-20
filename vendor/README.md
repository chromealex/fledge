# Vendored C libraries

A new folder here, a new crate or a source made from others' work also needs an entry in `notices/index.json` and
`python3 tools/notices.py`, which writes THIRD-PARTY-NOTICES for the release archives (tests/notices.sh checks it).

Small, widely used libraries that standard modules compile in (see std/README.md, `std/lib/*.c`).

| Folder | Version | License | Used by |
|---|---|---|---|
| `stb/stb_image.h` | 2.30, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `stb/stb_image_write.h` | 1.16, github.com/nothings/stb | public domain or MIT, `stb/LICENSE.txt` | `image` |
| `miniaudio/miniaudio.h` | 0.11.25, github.com/mackron/miniaudio | public domain or MIT-0, `miniaudio/LICENSE.txt` | `audio` |

Code outside this folder that is adapted from stb, under the same terms: `std/lib/jpeg.c` (the JPEG writer of
stb_image_write.h: tables, colour conversion, DCT, file layout; its bit writer and vectors are new) and the JPEG
part of `std/lib/stb.c` (the loops over MCUs and rows of stb_image.h, changed to keep three rows of MCUs; the decoder
of a block follows stb_image.h too, its bit reader and tables are new).

Our copy of stb_image.h skips the copy for an empty PNG IDAT chunk. The first such chunk has no buffer yet.

The copy of miniaudio.h carries a small change in its Web Audio backend (ignores a rejected autoplay resume of a
closed context); that backend is only built for Emscripten, never by Fledge.

## Windows metadata

Not in the repository: tools/winmd.sh fetches Windows.Win32.winmd from Microsoft's crate windows-bindgen 0.66.0
(github.com/microsoft/windows-rs, MIT OR Apache-2.0). Files that `fledge bind` made from it are: examples/d3d12/d3d.{fdg,c}
and tests/com/stream.{fdg,c}. Their licence text (MIT, copyright Microsoft Corporation) is `windows-bindgen/license-mit`.

## WebIDL of browser APIs

Not compiled: tools/webidl.py reads them to generate std/webgl.{fdg,js} and std/webgpu.{fdg,js} (spec/interop.md).
Fetched 2026-12-18.

| File | Source | License |
|---|---|---|
| `webidl/webgl1.idl` | registry.khronos.org/webgl/specs/latest/1.0/webgl.idl | Khronos (MIT-style), in the file |
| `webidl/webgl2.idl` | registry.khronos.org/webgl/specs/latest/2.0/webgl2.idl | Khronos (MIT-style), in the file |
| `webidl/webgpu.idl` | github.com/w3c/webref, ed/idl/webgpu.idl (IDL extracted from the WebGPU editor's draft) | W3C Software and Document License, `webidl/LICENSE.w3c` |
