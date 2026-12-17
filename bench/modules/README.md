# Benchmarks of the standard modules

Each module has a folder here with 2–4 typical workloads, written in Fledge, Rust (a Cargo project of its own,
built with `--release`), C where natural, and Python for reference. `bench.py` in the folder builds and runs them,
checks that all print the same, and prints the tables below. Shared code: `common.py`.

```
python3 bench/run.py --modules          # all modules
python3 bench/run.py --modules c 7      # one module, median of 7 runs
```

Columns: `fledge --release` is `fledge build --release`, `fledge` is `fledge build`, `fledge run` compiles in
memory and runs (its time includes compiling). 🟢 best in row, 🔴 worst in row; values within 3% (or within
run-to-run noise) of each other count as a tie. Run benchmarks when `uptime` shows a load below ~16.

## c

Call overhead of a trivial C function. `add`: `s = add(s, i)` with `int64_t add(int64_t, int64_t)`, 300M times.
`text`: a 13-byte text to `int64_t text_len(const char *)`, 50M times. add.c is compiled on its own, so no
version can inline it. Fledge copies a text for C, because C wants a zero byte at its end (on the stack below 64
bytes); C passes its pointer; Rust makes a `CString` per call; Python uses ctypes, with fewer calls, scaled up.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load about 13 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10.
### Run time, seconds

<!-- chart: c-run-time unit=" s" title="c: Run time" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Run time](../charts/c-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add, 300M calls | 🟢 **0.259** | 🟢 **0.261** | 0.349 | 🟢 **0.262** | 🟢 **0.263** | 🔴 116 |
| text, 50M calls | 🟢 **0.284** | 0.64 | 0.678 | 🟢 **0.282** | 1.64 | 🔴 10.4 |

### Time per call, nanoseconds (the loop included)

<!-- chart: c-per-call unit=" ns" title="c: Time per call" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Time per call](../charts/c-per-call.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add | 🟢 **0.86** | 🟢 **0.87** | 1.16 | 🟢 **0.87** | 🟢 **0.88** | 🔴 385.69 |
| text | 🟢 **5.68** | 12.79 | 13.57 | 🟢 **5.65** | 32.83 | 🔴 207.20 |

### Peak memory, MB

<!-- chart: c-memory unit=" MB" title="c: Peak memory" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Peak memory](../charts/c-memory.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add | 🟢 **1.2** | 🟢 **1.2** | 4.5 | 🟢 **1.2** | 1.4 | 🔴 9.6 |
| text | 🟢 **1.2** | 🟢 **1.2** | 4.5 | 🟢 **1.2** | 2.2 | 🔴 9.4 |

### Size of the program, KB

<!-- chart: c-size unit=" KB" title="c: Size of the program" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Size of the program](../charts/c-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| calls | 51 | 126 | 🟢 **33** | 🔴 444 |

### Size of the source: lines / tokens

<!-- chart: c-source unit="" title="c: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Size of the source](../charts/c-source.svg)

| | fledge --release | c | rust | python |
|---|---:|---:|---:|---:|
| lines | 19 | 17 | 🔴 22 | 🟢 **13** |
| tokens | 🟢 **120** | 172 | 🔴 221 | 143 |

A call from Fledge costs what it costs from C and Rust: about 1 ns, in a loop that waits for each result.
`fledge build` and `fledge run` call a runtime function to copy each text; `fledge --release` copies it inline.

## regex

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs. A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate; Python re. ips: count IPv4 addresses with \b; captures: sum a group over 5xx lines; replace: mask e-mails; ignorecase: count (?i)timeout|refused.

Fledge passes the text to C once per call (a copy with a zero byte), and builds a `regex.Match` for each match;
the engine alone (std/regex.c, called from C) takes captures 0.15, ignorecase 0.08, ips 0.10, replace 0.17 s. Rust and PCRE2 find literals
inside the pattern (`@example.com`) with SIMD, which this engine does only for prefixes. url and html have
no benchmark: they work on short texts.

### Run time, seconds

<!-- chart: regex-time unit=" s" title="regex: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: run time](../charts/regex-time.svg)

| | fledge --release | fledge | rust | c | python |
|---|---:|---:|---:|---:|---:|
| captures | 🔴 0.2 | 🔴 0.197 | 0.052 | 🟢 **0.0364** | 0.156 |
| ignorecase | 0.116 | 0.117 | 🟢 **0.0402** | 0.0697 | 🔴 1.67 |
| ips | 0.154 | 0.154 | 🟢 **0.103** | 0.144 | 🔴 1.25 |
| replace | 0.221 | 0.223 | 🟢 **0.0865** | 0.155 | 🔴 2.28 |

### Peak memory, MB

<!-- chart: regex-memory unit=" MB" title="regex: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: peak memory](../charts/regex-memory.svg)

| | fledge --release | fledge | rust | c | python |
|---|---:|---:|---:|---:|---:|
| captures | 🔴 226.6 | 🔴 226.6 | 🟢 **99.5** | 🟢 **98.1** | 202.5 |
| ignorecase | 🔴 215.5 | 🔴 215.6 | 🟢 **99.1** | 🟢 **98.1** | 🔴 213.1 |
| ips | 🔴 303.5 | 🔴 303.5 | 🟢 **99.5** | 🟢 **98.1** | 253.5 |
| replace | 🔴 414.5 | 🔴 414.6 | 🟢 **189.6** | 🟢 **188.5** | 344.2 |

### Size of the program, KB

<!-- chart: regex-size unit=" KB" title="regex: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: program size](../charts/regex-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 87 | 160 | 🔴 1731 | 🟢 **34** |
| ignorecase | 86 | 160 | 🔴 1730 | 🟢 **34** |
| ips | 86 | 160 | 🔴 1729 | 🟢 **33** |
| replace | 87 | 160 | 🔴 1732 | 🟢 **33** |

### Size of the source: lines / tokens

| | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| captures | 10 / 99 | 12 / 165 | 35 / 332 | 7 / 82 |
| ignorecase | 5 / 49 | 7 / 109 | 33 / 290 | 3 / 49 |
| ips | 5 / 89 | 7 / 140 | 33 / 330 | 3 / 80 |
| replace | 5 / 58 | 7 / 116 | 30 / 300 | 3 / 56 |


## csv

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs. A table of 1M rows, 50 MB (gen.py), some fields quoted. Rust: the csv crate (with serde for read); Python: csv. read: into structs; parse: into rows of texts; write: 1M rows to text; stream: a file row by row.

csv.read into structs needs `csv.read(Row, text)`, which waits for the code that json.read makes
(claude/modules-io); until then it has no Fledge column. stream: Fledge keeps the memory of every row, because
the reader is changed in the loop and the compiler does not free what it may still hold.

### Run time, seconds

<!-- chart: csv-time unit=" s" title="csv: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: run time](../charts/csv-time.svg)

| | fledge --release | fledge | rust | python |
|---|---:|---:|---:|---:|
| parse | 🟢 **0.121** | 0.171 | 0.26 | 🔴 2.12 |
| read | – | – | 🟢 **0.323** | 🔴 2.47 |
| stream | 🟢 **0.145** | 0.201 | 0.199 | 🔴 0.686 |
| write | 🟢 **0.122** | 0.226 | 0.145 | 🔴 0.636 |

### Peak memory, MB

<!-- chart: csv-memory unit=" MB" title="csv: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: peak memory](../charts/csv-memory.svg)

| | fledge --release | fledge | rust | python |
|---|---:|---:|---:|---:|
| parse | 272.7 | 271.8 | 🟢 **259.6** | 🔴 525.5 |
| read | – | – | 🟢 **268.4** | 🔴 494.5 |
| stream | 🔴 326.9 | 🔴 326.9 | 🟢 **2.2** | 10.3 |
| write | 255.2 | 🔴 269.7 | 🟢 **31.0** | 76.7 |

### Size of the program, KB

<!-- chart: csv-size unit=" KB" title="csv: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: program size](../charts/csv-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **54** | 143 | 🔴 467 |
| read | – | – | 503 |
| stream | 🟢 **53** | 143 | 🔴 466 |
| write | 🟢 **52** | 144 | 🔴 463 |

### Size of the source: lines / tokens

| | fledge | rust | python |
|---|---:|---:|---:|
| parse | 5 / 66 | 8 / 169 | 4 / 65 |
| read | – | 21 / 252 | 15 / 177 |
| stream | 16 / 98 | 11 / 135 | 9 / 71 |
| write | 10 / 151 | 13 / 216 | 9 / 163 |

## vector

`particles`: 200k particles, 100 steps: add, scale, normalize, dot and a bounce per particle and step.
`transform`: each frame a model matrix from a quaternion, a camera (`look_at`) and a projection, then 1M points
projected; 100 frames. C uses structs passed by value, Rust glam's f64 types (`DVec3`, `DMat4`), Python a small
class. Fledge, C and Rust print the same numbers. Python ran 1/50 of the steps, scaled up.

A Fledge struct is shared, not a value, so every `add3` makes a new one. The temporaries of a loop round are
freed with it, but `pos[i] = p` would keep each new vector: 3.2 GB here. `vector.set3(pos[i], p)` copies into the
old one instead (22 MB). The rest of the gap to C and glam in `particles` is making those temporaries;
`transform`, where they stay in registers, is within 1.3 times of C.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load 14 to 17 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10, Pillow 12.3, numpy 2.2.
### Run time, seconds

<!-- chart: vector-run-time unit=" s" title="vector: Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![vector: Run time, seconds](../charts/vector-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust glam | python |
|---|---:|---:|---:|---:|---:|---:|
| particles, 200k x 100 | 0.247 | 0.692 | 0.701 | 🟢 **0.052** | 0.06 | 🔴 44.2 |
| transform, 1000k x 100 | 0.23 | 0.824 | 0.853 | 0.182 | 🟢 **0.151** | 🔴 75.1 |

### Peak memory, MB

<!-- chart: vector-memory unit=" MB" title="vector: Peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![vector: Peak memory, MB](../charts/vector-memory.svg)

| | fledge --release | fledge | fledge run | c | rust glam | python |
|---|---:|---:|---:|---:|---:|---:|
| particles | 22.0 | 22.0 | 30.0 | 🟢 **10.3** | 🟢 **10.6** | 🔴 74.1 |
| transform | 32.8 | 32.8 | 41.1 | 🟢 **24.1** | 🟢 **24.3** | 🔴 177.7 |

### Size of the program, KB

<!-- chart: vector-size unit=" KB" title="vector: Size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![vector: Size of the program, KB](../charts/vector-size.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| vec | 68 | 144 | 🟢 **33** | 🔴 444 |

### Size of the source

<!-- chart: vector-source unit="" title="vector: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![vector: Size of the source](../charts/vector-source.svg)

| | fledge --release | c | rust glam | python |
|---|---:|---:|---:|---:|
| lines | 60 | 🔴 95 | 🟢 **44** | 65 |
| tokens | 🟢 **784** | 🔴 2037 | 🟢 **799** | 1488 |

## image

A 4000 x 3000 picture with gradients, stripes and noise (gen.fdg), as PNG (30 MB) and JPEG (5 MB). `resize`,
`png-write` and `jpeg-write` read the JPEG first, so they include a `jpeg-read`. Fledge uses stb_image and
stb_image_write, its own resize (triangle filter) and the system's zlib for PNG; `c stb` is stb as it comes;
Rust is the image crate (png, zune-jpeg); Python is Pillow. All work on RGBA pixels.

The PNG files differ: Fledge (zlib level 2) 26.5 MB, Pillow 24.8 MB, the image crate (fast mode) 31.9 MB,
plain stb 36 MB. Reading is half as fast as Rust's decoders: stb decodes more slowly, and Fledge copies the
pixels once more into its array, which also costs memory. C has no `resize`: stb_image_resize2 is not vendored.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load 14 to 17 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10, Pillow 12.3, numpy 2.2.
### Run time, seconds

<!-- chart: image-run-time unit=" s" title="image: Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![image: Run time, seconds](../charts/image-run-time.svg)

| | fledge --release | fledge | fledge run | c stb | rust image | python pillow |
|---|---:|---:|---:|---:|---:|---:|
| png-read | 🔴 0.241 | 0.22 | 🔴 0.243 | 0.232 | 🟢 **0.11** | 0.21 |
| jpeg-read | 🔴 0.107 | 0.106 | 🔴 0.11 | 0.1 | 🟢 **0.053** | 0.0968 |
| resize | 0.156 | 0.157 | 0.158 | – | 🟢 **0.142** | 🔴 0.179 |
| png-write | 0.752 | 0.757 | 0.763 | 🔴 1.83 | 🟢 **0.128** | 0.911 |
| jpeg-write | 0.234 | 🔴 0.237 | 🔴 0.242 | 0.227 | 0.218 | 🟢 **0.14** |

### Peak memory, MB

<!-- chart: image-memory unit=" MB" title="image: Peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![image: Peak memory, MB](../charts/image-memory.svg)

| | fledge --release | fledge | fledge run | c stb | rust image | python pillow |
|---|---:|---:|---:|---:|---:|---:|
| png-read | 160 | 160 | 🔴 166 | 114 | 🟢 **94** | 109 |
| jpeg-read | 110 | 110 | 🔴 116 | 🟢 **64** | 88 | 109 |
| resize | 🟢 **148** | 🟢 **148** | 154 | – | 🔴 239 | 🟢 **149** |
| png-write | 164 | 164 | 170 | 🔴 193 | 126 | 🟢 **120** |
| jpeg-write | 120 | 120 | 🔴 126 | 🟢 **69** | 93 | 116 |

### Size of the program, KB

<!-- chart: image-size unit=" KB" title="image: Size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![image: Size of the program, KB](../charts/image-size.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| img | 🟢 **212** | 286 | 🟢 **208** | 🔴 1242 |

### Size of the source

<!-- chart: image-source unit="" title="image: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![image: Size of the source](../charts/image-source.svg)

| | fledge --release | c stb | rust image | python pillow |
|---|---:|---:|---:|---:|
| lines | 22 | 🔴 33 | 27 | 🟢 **18** |
| tokens | 264 | 🔴 446 | 414 | 🟢 **256** |

## audio

`tones`: 1000 one-second tones (sine, square, saw, triangle) made and summed. `mix`: 48000 one-second sounds
placed into a 60-second stereo track at 44.1 kHz, then halved. C and Rust are plain loops over f32 (Rust's audio
crates play sound but leave mixing to such loops); Python is numpy, whose sums round differently, so it is not
compared; it ran 1/10 of `mix`, scaled up.

The Fledge program is large because miniaudio comes with the module, though this program plays nothing.
`tones` keeps 189 MB: each tone is a big array, and the runtime does not free big arrays at the end of a
loop round (only small blocks), so all 1000 stay until the end.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load 14 to 17 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10, Pillow 12.3, numpy 2.2.
### Run time, seconds

<!-- chart: audio-run-time unit=" s" title="audio: Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![audio: Run time, seconds](../charts/audio-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust | python numpy |
|---|---:|---:|---:|---:|---:|---:|
| tones, 1000 | 0.185 | 0.179 | 0.178 | 🟢 **0.162** | 🟢 **0.16** | 🔴 0.523 |
| mix, 48000 | 0.429 | 0.429 | 0.431 | 0.428 | 🟢 **0.396** | 🔴 4.49 |

### Peak memory, MB

<!-- chart: audio-memory unit=" MB" title="audio: Peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![audio: Peak memory, MB](../charts/audio-memory.svg)

| | fledge --release | fledge | fledge run | c | rust | python numpy |
|---|---:|---:|---:|---:|---:|---:|
| tones | 189.0 | 189.1 | 🔴 195.0 | 🟢 **1.4** | 5.5 | 54.2 |
| mix | 🟢 **22.9** | 🟢 **23.0** | 28.9 | 🟢 **22.8** | 🟢 **23.0** | 🔴 51.1 |

### Size of the program, KB

<!-- chart: audio-size unit=" KB" title="audio: Size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![audio: Size of the program, KB](../charts/audio-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| snd | 601 | 🔴 693 | 🟢 **33** | 444 |

### Size of the source

<!-- chart: audio-source unit="" title="audio: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![audio: Size of the source](../charts/audio-source.svg)

| | fledge --release | c | rust | python numpy |
|---|---:|---:|---:|---:|
| lines | 31 | 🔴 56 | 51 | 🟢 **24** |
| tokens | 🟢 **301** | 🔴 675 | 604 | 387 |

## window

Drawing into a 1280 x 720 framebuffer offscreen, 1000 frames. `shapes`: clear, 300 rectangles, 100 lines and
50 filled circles a frame. `sprites`: clear and 400 sprites of 32 x 32 with alpha a frame. C and Rust draw by
the same rules in plain loops (minifb or pixels only show such a buffer); Python is Pillow's ImageDraw, which
draws by its own rules and is not compared; it ran 1/10 of the frames, scaled up.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load 14 to 17 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10, Pillow 12.3, numpy 2.2.
### Run time, seconds

<!-- chart: window-run-time unit=" s" title="window: Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![window: Run time, seconds](../charts/window-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust | python pillow |
|---|---:|---:|---:|---:|---:|---:|
| shapes, 1000 frames | 0.285 | 0.289 | 0.289 | 🟢 **0.229** | 🟢 **0.227** | 🔴 1.13 |
| sprites, 1000 frames | 0.828 | 🟢 **0.786** | 🟢 **0.782** | 0.845 | 0.89 | 🔴 1.75 |

### Time per frame, ms

<!-- chart: window-per-frame unit=" ms" title="window: Time per frame, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![window: Time per frame, ms](../charts/window-per-frame.svg)

| | fledge --release | fledge | fledge run | c | rust | python pillow |
|---|---:|---:|---:|---:|---:|---:|
| shapes | 0.29 | 0.29 | 0.29 | 🟢 **0.23** | 🟢 **0.23** | 🔴 1.13 |
| sprites | 0.83 | 🟢 **0.79** | 🟢 **0.78** | 0.84 | 0.89 | 🔴 1.75 |

### Peak memory, MB

<!-- chart: window-memory unit=" MB" title="window: Peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![window: Peak memory, MB](../charts/window-memory.svg)

| | fledge --release | fledge | fledge run | c | rust | python pillow |
|---|---:|---:|---:|---:|---:|---:|
| shapes | 6.2 | 6.2 | 12.2 | 🟢 **4.7** | 4.9 | 🔴 27.8 |
| sprites | 5.3 | 5.4 | 12.0 | 🟢 **4.7** | 4.9 | 🔴 28.0 |

### Size of the program, KB

<!-- chart: window-size unit=" KB" title="window: Size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![window: Size of the program, KB](../charts/window-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| draw | 212 | 304 | 🟢 **33** | 🔴 443 |

### Size of the source

<!-- chart: window-source unit="" title="window: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![window: Size of the source](../charts/window-source.svg)

| | fledge --release | c | rust | python pillow |
|---|---:|---:|---:|---:|
| lines | 36 | 77 | 🔴 111 | 🟢 **25** |
| tokens | 🟢 **391** | 🔴 1309 | 🔴 1342 | 471 |

## terminal

`style`: 1M texts made bold green and a number on blue, then the codes stripped again and the bytes counted.
`progress`: 1M progress bars of 40 cells. C uses snprintf, Rust the colored and strip-ansi-escapes crates,
Python f-strings and a regex.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load 14 to 17 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10, Pillow 12.3, numpy 2.2.
### Run time, seconds

<!-- chart: terminal-run-time unit=" s" title="terminal: Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![terminal: Run time, seconds](../charts/terminal-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust colored | python |
|---|---:|---:|---:|---:|---:|---:|
| style, 1M | 0.191 | 0.27 | 0.287 | 🟢 **0.112** | 🔴 1.29 | 0.776 |
| progress, 1M | 0.193 | 0.214 | 0.22 | 🟢 **0.0931** | 0.183 | 🔴 0.548 |

### Peak memory, MB

<!-- chart: terminal-memory unit=" MB" title="terminal: Peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![terminal: Peak memory, MB](../charts/terminal-memory.svg)

| | fledge --release | fledge | fledge run | c | rust colored | python |
|---|---:|---:|---:|---:|---:|---:|
| style | 🟢 **1.2** | 🟢 **1.2** | 7.8 | 🟢 **1.2** | 3.1 | 🔴 10.4 |
| progress | 🟢 **1.2** | 🟢 **1.2** | 7.6 | 🟢 **1.2** | 2.2 | 🔴 8.8 |

### Size of the program, KB

<!-- chart: terminal-size unit=" KB" title="terminal: Size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![terminal: Size of the program, KB](../charts/terminal-size.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| term | 70 | 144 | 🟢 **33** | 🔴 468 |

### Size of the source

<!-- chart: terminal-source unit="" title="terminal: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![terminal: Size of the source](../charts/terminal-source.svg)

| | fledge --release | c | rust colored | python |
|---|---:|---:|---:|---:|
| lines | 16 | 🔴 33 | 19 | 🟢 **13** |
| tokens | 🟢 **134** | 🔴 378 | 283 | 203 |
