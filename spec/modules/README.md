# Modules

All modules below are built; each has its page, `fledge spec NAME`. In 1.0 they are experimental and may change in 1.x (`fledge spec stability`).
Names a page does not list are internal. How a module is made: std/README.md.

## Rules

- The core language (SPEC.md) stays small. Everything that not every program needs is a module: `use json`.
- A program pays only for what it uses, in tokens, compile time and size.
- One page per module, at most 600 tokens: what it is for, all functions, one example. `fledge spec json` prints it.
- Functions that can fail return `T!`. Missing values are `T?`. Only misuse that a check before the call
  avoids stops the program, as for built-ins (an index past the end, `random.int(a, b)` with a > b).
- Names that models know from other languages. One way to do each thing.
- A module needs a use in real programs, tests, and an owner before it is added.
- A file of the program, NAME.fdg, comes before the standard module NAME, with warning FDG2001; inside standard modules `use` always means a standard module. The file wins because an agent that wrote crypto.fdg and `use crypto` means its own file, and old programs keep working.
- The `use` line of a standard module may be left out, but not of `c`, `com`, `js`, `objc`, `vk`, `webgl` and `webgpu`,
  which work with C pointers. Permissions count the same without the line. Where the file uses the name for something of
  its own, such as a variable or a field `time`, that comes first and the module needs its line: `use time`, or `use time as t`.

## First: almost every program

| Module | For | Main calls |
|---|---|---|
| `json` | reading and writing JSON, also straight into structs | `json.parse(text)`, `json.read(User, text)`, `json.write(user)` |
| `time` | now, dates, durations, formats | `time.now()`, `time.parse(s, format)`, `time.format(t, format)`, `time.utc(t)`, `time.sleep(ms)` |
| `random` | random numbers, choice, shuffle; the same sequence for the same seed | `random.int(a, b)`, `random.pick(items)`, `random.shuffle(items)`, `random.seed(n)` |
| `fs` | folders, paths, copying, file details | `fs.list(dir)`, `fs.join(a, b)`, `fs.make_dir(path)`, `fs.remove(path)`, `fs.walk(dir)` |
| `process` | running programs, environment | `process.run(command, args)`, `process.shell(line)`, `process.env(name)` |
| `prop` | property tests (EXPERIMENTAL) | `prop.any([int])`, `prop.int(a, b)`, `prop.cases(n)` |
| `log` | messages with level and time, text or JSON lines | `log.info(text)`, `log.with(level, text, fields)` |
| `cli` | options and help for command-line programs | `cli.options(name, about)`, `cli.flag(...)`, `cli.parse(o)` |

## Second: services and web

| Module | For | Main calls |
|---|---|---|
| `http` | client and server | `http.get(url)`, `http.post(url, body, content_type)`, `http.serve(port, handler)` |
| `url` | parts, query strings, escaping | `url.parse(s)`, `url.encode(s)` |
| `html` | pages from templates, with safe escaping | `html.render(template, data)`, `html.escape(s)` |
| `sqlite` | database in a file | `sqlite.run(db, sql, values)`, `sqlite.rows(db, sql, values)` |
| `postgres` | database server, with a pool of connections | same calls as `sqlite` |
| `websocket` | live connections | `websocket.send(ws, text)`, `websocket.receive(ws)` |
| `crypto` | hashes, passwords, random tokens, signatures | `crypto.sha256(data)`, `crypto.hash_password(s)`, `crypto.token(n)` |
| `jobs` | work later or regularly | `jobs.every(seconds, task)`, `jobs.after(seconds, task)` |

## Third: data and text

| Module | For | Main calls |
|---|---|---|
| `regex` | patterns in text, in linear time | `regex.find(pattern, s)`, `regex.replace(pattern, s, to)` |
| `csv` | tables as text | `csv.parse(text)`, `csv.write(rows)` |
| `encoding` | base64, hex, bytes to numbers | `encoding.base64(data)`, `encoding.from_hex(s)`, `encoding.u32_le(n)` |
| `unicode` | characters, width, upper and lower case beyond ASCII, NFC | `unicode.chars(s)`, `unicode.upper(s)`, `unicode.nfc(s)` |
| `math` | sin, cos, pow, log, rounding, constants | `math.sin(x)`, `math.pow(x, y)`, `math.PI` |
| `simd` | vectors of 2 to 8 numbers for one instruction | `simd.f64x4(a, b, c, d)`, `v * 2.0`, `sum(v)`, `select(lt(a, b), a, b)` |
| `zip` | gzip, zip archives | `zip.compress(data)`, `zip.extract(path, dir)` |
| `config` | TOML and .env files | `config.read(Settings, path)` |
| `collections` | heap, queue, set, ordered map | `collections.set_of(items)`, `collections.heap_of(items)` |

## Later: special areas

| Module | For |
|---|---|
| `image` | reading, scaling and writing PNG and JPEG |
| `inflate` | decompressing gzip, zlib and deflate, in pieces and with a limit |
| `window` | window, keyboard, mouse, 2D drawing |
| `audio` | playing and recording |
| `vector` | vectors and matrices for graphics and games |
| `terminal` | colours, cursor, size, progress, key presses |
| `mail` | sending messages |
| `llm` | requests to language models, tools, streaming |
| `c` | calling libraries written in C |

## Order

1. `json`, `time`, `random`, `fs`, `process`, `math`: small, and most programs need some of them.
2. `c`: opens SQLite, TLS, image and audio libraries instead of writing them again.
3. `http`, `url`, `sqlite`, `crypto`, `log`.
4. The rest by demand.

Encryption and TLS always come from established C libraries, never from new code.

## System libraries

Modules for C libraries link those of the system. Fledge finds them through pkg-config, Homebrew (macOS) and
the usual folders (Linux); no headers are needed, only the library. Windows (MinGW-w64): `fledge run` loads NAME.dll,
libNAME.dll, libNAME-1.dll or NAME1.dll from PATH; builds link `-lNAME` (MSYS2: `pacman -S mingw-w64-x86_64-zlib`).

| Library | macOS | Debian, Ubuntu |
|---|---|---|
| zlib (`link "z"`) | part of macOS | zlib1g, always there |
| sqlite3 (`sqlite`) | part of macOS; newer: `brew install sqlite` | `apt install libsqlite3-0` (`libsqlite3-dev` for C) |
| libpq (`postgres`) | `brew install libpq` | `apt install libpq5` (`libpq-dev`); a server: `postgresql` |
| libzip (`zip`) | `brew install libzip` | `apt install libzip4` (`libzip-dev`) |
| libcurl (`http` client, `llm`, `mail`; opened when first used) | part of macOS | `apt install libcurl4` |
| libsodium (`crypto`) | `brew install libsodium` | `apt install libsodium23` (`libsodium-dev`) |
| SDL2, for `window.open` only (loaded then) | `brew install sdl2` (sdl2-compat on SDL3) | `apt install libsdl2-2.0-0` |

Vendored in `vendor/`, built into Fledge, nothing to install: stb_image 2.30, stb_image_write 1.16 and libdeflate 1.27 (`image`),
miniaudio 0.11.25 (`audio`; it loads CoreAudio, or ALSA or PulseAudio on Linux, when a device opens).

Windows: libcurl is `libcurl-x64.dll` (curl.se/windows) or `libcurl-4.dll` (MSYS2, Git for Windows) on PATH;
OpenSSL 3 uses `libssl-3-x64.dll` and `libcrypto-3-x64.dll` on x64, or `libssl-3-arm64.dll` and `libcrypto-3-arm64.dll`
on ARM64. Add their folder to PATH. On ARM64 the MSYS2 CLANGARM64 packages `mingw-w64-clang-aarch64-openssl`
and `mingw-w64-clang-aarch64-sqlite3` provide OpenSSL and SQLite respectively.

tests/data.sh skips the tests of a module whose library is missing, and starts a PostgreSQL server of its own
(initdb into a temporary folder, no root) when `initdb` and `pg_ctl` are installed.
