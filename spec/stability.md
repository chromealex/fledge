# Stability in 1.x

The rules around this list (semver, deprecation, editions, codes, patch releases) are `fledge spec compatibility`.

**Stable** means: a program that `fledge check` accepts and that runs on 1.0 is accepted and gives the same
output on every 1.x release. Changing it needs 2.0. **Experimental** may change in a 1.x release; the
change is listed in the CHANGELOG, with a `fledge fix` rewrite where one is possible.

What may change in 1.x even when stable:

- New built-ins, module functions, types, warnings and error fixes. A function of yours with the name of a new
  built-in keeps replacing it. No new keywords: new words are contextual, like `parallel` and `spawn`.
- Error message texts and fixes. Codes keep their meaning; a code is never reused. JSON output may gain fields.
- Speed, memory use, binary size, what runs on several cores, and when memory is freed.
- Bugs: where the compiler or a mode differs from this spec, the spec wins.
- Public names in std that no `fledge spec` page documents (helpers that derived code calls, the `extern fn`
  declarations of sqlite, crypto, postgres, zip): they can be used, but may change or disappear in any release.
  Anything under an `internal/` folder is never covered.

## Language and tools

| Part | Status | Note |
|---|---|---|
| `SPEC.md` | stable | the whole core: syntax, types, statements, built-ins, operators, error codes |
| `compatibility` | stable | the rules of 1.x: versions, deprecation, editions, error codes, `@export` binaries |
| `licenses` | stable | what a built program has to carry; the list grows with the modules |
| `errors` | stable | `T?`, `T!`, `?`, `??`, `fail`, `if let` |
| `functions` | stable | function values and inline functions |
| `strings` | stable | `"..."`, `$"..."`, `@"..."` |
| `numbers` | stable | integer and float types, conversions, printing |
| `generics` | stable | `fn f[T: ord]`, `struct Pair[A, B]` |
| `tools` | stable | `check fix fmt test run build outline spec explain`, `--release`, `--interpret`, exit codes; `eval`, `repl`, `watch`, `init`, `doctor`, `completion`, `test --filter --in --list --coverage --lcov`, `--time`, `--emit-c` and `FLEDGE_*` variables are experimental |
| `lint` | experimental | the rules and codes FDG21xx of `fledge lint`, `// skip` |
| `concurrency` | experimental | `parallel`, `spawn`, channels, `mutex`, `atomic`, `freeze`, rings, job graphs; the no-data-race rule stays |
| `agents` | experimental | `context`, `query`, `api`, `impact`, `verify`, `mcp`, `fix --preview`, `spec --json`; their JSON may gain fields |
| `shaders` | experimental | GPU functions, vector and matrix types, targets |
| `editors` | experimental | `fledge lsp`, the VS Code extension and the TextMate grammar |
| `embedding` | experimental | libfledge C API (include/fledge.h) |
| `export` | experimental | `@export fn`, `@c struct`, `fledge build --lib`, debug libraries (FDG1031), `--prefix` |
| `memory` | experimental | how regions free memory; only "no collector, no pauses" is promised |
| `values` | experimental | `value struct`, and which structs are kept as values (results never depend on it). What is shared or copied and the order of evaluation belong to the core and are stable |
| `wasm` | experimental | `--target wasm32-wasi` and `wasm32-browser`, the JS glue |
| `interop` | experimental | JavaScript from Fledge and back: `link "x.js"`, `@export fn` with `--target wasm32-browser` |
| `mobile` | experimental | `--target` for iOS and Android, libraries for apps (`--lib`, `--jni`, the browser) |
| `hot` | experimental | `fledge watch --hot`, `run --hot` and `fledge_reload`: what can be replaced while a program runs |
| `packages` | experimental | `fledge add`, `remove`, `update`, `fetch`, `vendor`, `hash`, `publish`, `yank`, `search`; fledge.toml and fledge.lock |
| `permissions` | experimental | `allow` lines, `--allow`, `fledge_allow`, capability names; FDG0018 and FDG1027 |
| `globals` | experimental | module-level `var` and `let`, set before `main` and each test |
| `conditional` | experimental | `target.os`, `target.arch`, `feature("x")`, top-level `if`, `--feature` |
| `contracts` | experimental | `requires`, `ensures`, `invariant`, `--no-contracts`, `--contracts=all`; FDG0024, FDG1028 |
| `debugging` | experimental | `build -g`, `--trace`, `fledge dap`, lldb formatters |
| `interfaces` | experimental | operators of your types (`fn +(a: Fixed, b: Fixed)`), `interface` and `impl`; all types of an interface are known when the program is compiled, plugins are planned for 1.1 |
| `bind` | experimental | `fledge bind`: Win32/COM bindings from Windows metadata, and what they look like |

## Standard modules

| Module | Status | Note |
|---|---|---|
| `audio` | experimental | device output |
| `c` | stable | `extern fn`, `link`, pointer helpers |
| `cli` | stable | |
| `collections` | stable | |
| `com` | experimental | COM objects and C memory for `fledge bind` bindings; IUnknown calls work everywhere |
| `config` | stable | |
| `crypto` | stable | |
| `csv` | experimental | no `csv.read` into structs yet |
| `encoding` | stable | |
| `fs` | stable | |
| `html` | stable | |
| `http` | stable | |
| `image` | stable | |
| `inflate` | experimental | gzip, zlib and deflate in pieces and with a limit |
| `jobs` | stable | |
| `js` | experimental | JavaScript objects, only with `--target wasm32-browser` |
| `json` | stable | |
| `llm` | experimental | follows provider APIs |
| `log` | stable | |
| `mail` | experimental | sending only |
| `math` | stable | |
| `objc` | experimental | Objective-C on macOS and iOS: the type `objc.id` and its ownership, messages, blocks, classes of your own |
| `postgres` | experimental | |
| `process` | stable | `process.shell` needs `/bin/sh` |
| `prop` | experimental | property tests: `prop.any(T)`, shrinking, `fledge test --seed`, `--cases`; `gen_` names are internal |
| `random` | stable | the sequence of a seed may change |
| `reflect` | experimental | type ids, field lists, binary encode and decode |
| `regex` | stable | |
| `sqlite` | stable | |
| `terminal` | stable | |
| `time` | stable | |
| `unicode` | stable | |
| `url` | stable | |
| `vector` | experimental | shares its types with shaders |
| `vk` | experimental | Vulkan 1.0-1.3 bindings generated from vk.xml (tools/vkgen.py); window surfaces and swapchain |
| `webgl` | experimental | WebGL2 bindings generated from WebIDL (tools/webidl.py), only with `--target wasm32-browser` |
| `webgpu` | experimental | WebGPU bindings generated from WebIDL (tools/webidl.py), only with `--target wasm32-browser` |
| `websocket` | experimental | |
| `window` | experimental | `open_gpu` and `native` (Vulkan surfaces) newest |
| `zip` | stable | on Windows archives need libzip of MSYS2 |

## Systems

Systems: Windows x64 (MinGW), Linux x64 and arm64, macOS arm64 and x64. Phones and the browser: `fledge spec mobile`,
`fledge spec wasm`.

**Works** here means what a test shows on each of these systems: a program that uses the module and calls at least one of
its functions compiles, links and runs, with `run`, `build` and `build --release` (`tests/std_modules.sh`). It does not
say that every function was tried there. The module's own tests, which do more, also run on all of them, but for these:

| Module | Works on | Own tests run on |
|---|---|---|
| `js`, `webgl`, `webgpu` | the browser only; elsewhere the error FDG0017 | Linux x64, in Node and a headless Chromium |
| `objc` | macOS only; elsewhere the error FDG0009 | macOS |
| `postgres` | all | Linux, with a server; supported but not tested with a server on Windows and macOS |
| `com` | all | all; Direct3D 12 on Windows, on its software adapter |
| `vk` | all, with a Vulkan driver | Linux and Windows, on a software driver; macOS with MoltenVK by hand, not in each run |
| `zip` | all; archives need libzip (on Windows the one of MSYS2) | all |
| `audio`, `window` | all | all, without a sound card, a gamepad or a person at the window |
