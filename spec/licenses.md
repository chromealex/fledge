# Licences: what a program built with Fledge has to carry

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Fledge is under the MIT licence. You may sell programs built with it and keep their source closed. Some of what
is compiled into a program asks that its notice goes along. Put the texts where users can find them: a file next
to the program, an "About" window, or the page of a web app.

Every built program (`build`, `build --release`, wasm, libfledge) contains Fledge's runtime, so it carries Fledge's
own notice: the file `LICENSE`. On top of that, by the modules it uses, also through another module:

| Uses | Contains | Has to carry |
|---|---|---|
| `image`, `window` | stb_image, stb_image_write | nothing: public domain, chosen over MIT |
| `image`, `window` | libdeflate (reads PNG files) | its MIT notice |
| `zip` (`zip.compress`) | libdeflate (makes gzip) | its MIT notice |
| `audio` | miniaudio | nothing: public domain, chosen over MIT-0 |
| `unicode` | tables from the Unicode Character Database | the Unicode licence |
| `gl` | bindings made from the OpenGL registry | the Apache 2.0 licence, `vendor/notices/opengl.txt` |
| `vk` | bindings made from the Vulkan registry | the Khronos notice (MIT) |
| `webgl` | bindings made from the WebGL specification | the Khronos notice (MIT-style) |
| `webgpu` | bindings made from the WebGPU specification | the W3C notice |
| `fledge bind` output | bindings made from Microsoft's Windows metadata | Microsoft's notice (MIT) |
| any other module | nothing of others that asks for a notice | nothing more |

The texts are in part 1 of `THIRD-PARTY-NOTICES`, which comes with every release archive and is installed to
`share/doc/fledge` with `LICENSE`. Carrying that whole file and `LICENSE` is always enough.

Libraries that a program loads or links from the system are not part of it: OpenSSL and libcurl (`http`, `mail`,
`websocket`, `llm`), libsodium (`crypto`), SQLite, libpq, zlib and libzip, SDL2 (`window`), and those of your own `link` lines.
If you ship copies of them with the program, their licences apply to the copies. Packages added with `fledge add`
are compiled in; look at their licences. On Windows a program also contains parts of the MinGW that built it.

A program that embeds libfledge with the compiler in it (include/fledge.h) also contains the Rust crates of parts 2
and 3: carry the whole file.

This page is a summary, not legal advice.
