# Stability in 1.x

The rules around this list (semver, deprecation, editions, codes, patch releases) are `fledge spec compatibility`.

**Stable** means: a program that `fledge check` accepts and that runs on 1.0 is accepted and gives the same
output on every 1.x release. Changing it needs 2.0. **Experimental** may change in a 1.x release; the
change is listed in the CHANGELOG, with a `fledge fix` rewrite where one is possible.

Stable in 1.x is only the core of the language (the owner, 22 Dec 2026): the syntax, types, statements, built-ins
and operators of SPEC.md and the pages marked stable below. The standard modules, the command line, the C ABI of
`@export`, packages, threads and everything else are experimental in 1.0; they become stable in a later 1.x release
when this list says so.

This page is the one list: the pages of experimental parts say so in their first line, and other documents point here.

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
| `compatibility` | stable | the rules of 1.x: versions, deprecation, editions, error codes |
| `licenses` | experimental | what a built program has to carry; the list grows with the modules |
| `errors` | stable | `T?`, `T!`, `?`, `??`, `fail`, `if let` |
| `functions` | stable | function values and inline functions |
| `short` | stable | scripts without `fn main`, `fn f(x: int) -> int = value`, `c ? a : b` |
| `streams` | stable | `for r in q` over a struct with `next(q) -> T?`, when `stop(q)` is called |
| `strings` | stable | `"..."`, `$"..."`, `@"..."` |
| `numbers` | stable | integer and float types, conversions, printing |
| `checked`, `unchecked` (in `numbers`) | experimental | local control of integer overflow |
| `generics` | stable | `fn f[T: ord]`, `struct Pair[A, B]` |
| `tools` | experimental | `check fix fmt test run build outline spec explain`, `--release`, `--interpret`, exit codes, `eval`, `repl`, `watch`, `init`, `doctor`, `completion`, `test --filter --in --list --coverage --lcov`, `--time`, `--emit-c` and `FLEDGE_*` variables |
| `lint` | experimental | the rules and codes FDG21xx of `fledge lint`, `// skip` |
| `profile` | experimental | `fledge profile`, its JSON, `fledge_set_profiling` and `fledge_profile_*` |
| `concurrency` | experimental | `parallel`, `spawn` and `wait`, channels, `mutex`, `atomic`, the rule for shared data |
| `freeze` (in `concurrency`) | experimental | values that all threads read without a copy |
| rings (in `concurrency`) | experimental | `ring`, `ring_write`, `ring_read` |
| atomic arrays (in `concurrency`) | experimental | `atomics` and the operations on one item |
| job graphs (in `concurrency`) | experimental | `graph`, `job`, `run` |
| `agents` | experimental | `context`, `query`, `api`, `impact`, `verify`, `mcp`, `fix --preview`, `spec --json`; their JSON may gain fields |
| `shaders` | experimental | GPU functions, vector and matrix types, targets |
| `editors` | experimental | `fledge lsp`, the VS Code extension and the TextMate grammar |
| `embedding` | experimental | libfledge C API (include/fledge.h) |
| `export` | experimental | `@export fn`, `@c struct`, `fledge build --lib`, debug libraries (FDG1031), `--prefix`; the C ABI has a number, now 1 |
| `memory` | experimental | how regions free memory; only "no collector, no pauses" is promised |
| `values` | stable | what is shared and what is copied, the order of evaluation. Which structs are kept as values may change; results never depend on it |
| `value struct` (in `values`) | experimental | structs that are copied |
| `wasm` | experimental | `--target wasm32-wasi` and `wasm32-browser`, the JS glue |
| `interop` | experimental | JavaScript from Fledge and back: `link "x.js"`, `@export fn` with `--target wasm32-browser` |
| `mobile` | experimental | `--target` for iOS and Android, libraries for apps (`--lib`, `--jni`, the browser) |
| `hot` | experimental | `fledge watch --hot`, `run --hot` and `fledge_reload`: what can be replaced while a program runs |
| `packages` | experimental | `fledge add`, `remove`, `update`, `fetch`, `vendor`, `hash`, `publish`, `yank`, `search`; fledge.toml and fledge.lock |
| `permissions` | experimental | `allow` lines, `--allow`, `fledge_allow`, capability names; FDG0018 and FDG1027 |
| `globals` | stable | module-level `var` and `let`, set before `main` and each test |
| `delete` | experimental | `delete x` frees a struct, array or map by hand; FDG0035, FDG0036, FDG1035 |
| `conditional` | experimental | `target.os`, `target.arch`, `feature("x")`, top-level `if`, `--feature` |
| `contracts` | experimental | `requires`, `ensures`, `invariant`, `--no-contracts`, `--contracts=all`; FDG0024, FDG1028 |
| `verify` | experimental | `@verify`, loop `invariant` and `decreases`, the z3 solver; FDG0033, FDG0034, FDG2112 |
| `debugging` | experimental | `build -g`, `--trace`, `fledge dap`, lldb formatters |
| `interfaces` | experimental | operators of your types (`fn +(a: Fixed, b: Fixed)`), `interface` and `impl`; native plugins add types when a program runs (`fledge bind --plugin`, provider ABI 1) |
| `bind` | experimental | `fledge bind`: Win32/COM bindings from Windows metadata, and what they look like |

## Standard modules

| Module | Status | Note |
|---|---|---|
| `audio` | experimental | device output |
| `c` | experimental | `extern fn`, `link`, pointer helpers |
| `cli` | experimental | |
| `collections` | experimental | |
| `com` | experimental | COM objects and C memory for `fledge bind` bindings; IUnknown calls work everywhere |
| `config` | experimental | |
| `crypto` | experimental | |
| `csv` | experimental | no `csv.read` into structs yet |
| `encoding` | experimental | |
| `fixed` | experimental | signed Q16.16 and Q32.32 values |
| `fs` | experimental | |
| `html` | experimental | |
| `http` | experimental | |
| `image` | experimental | |
| `inflate` | experimental | gzip, zlib and deflate in pieces and with a limit |
| `jobs` | experimental | |
| `js` | experimental | JavaScript objects, only with `--target wasm32-browser` |
| `json` | experimental | |
| `llm` | experimental | follows provider APIs |
| `log` | experimental | |
| `mail` | experimental | sending only |
| `math` | experimental | |
| `objc` | experimental | Objective-C on macOS and iOS: the type `objc.id` and its ownership, messages, blocks, classes of your own |
| `postgres` | experimental | |
| `process` | experimental | `process.shell` needs `/bin/sh` |
| `prop` | experimental | property tests: `prop.any(T)`, shrinking, `fledge test --seed`, `--cases`; `gen_` names are internal |
| `random` | experimental | the sequence of a seed may change, not that of `pcg` and `derive_seed` |
| `reflect` | experimental | type ids, field lists, binary encode and decode |
| `regex` | experimental | |
| `simd` | experimental | f64x2, f64x4, f32x4, f32x8, i64x2 and i32x4 with lanes as in spec/numbers.md |
| `sqlite` | experimental | |
| `terminal` | experimental | |
| `time` | experimental | |
| `unicode` | experimental | |
| `url` | experimental | |
| `vector` | experimental | shares its types with shaders |
| `vk` | experimental | Vulkan 1.0-1.3 bindings generated from vk.xml (tools/vkgen.py); window surfaces and swapchain |
| `webgl` | experimental | WebGL2 bindings generated from WebIDL (tools/webidl.py) |
| `webgpu` | experimental | WebGPU bindings generated from WebIDL (tools/webidl.py) |
| `websocket` | experimental | |
| `window` | experimental | `open_gpu` and `native` (Vulkan surfaces) newest |
| `zip` | experimental | |

## Experimental parts: what may change

Everywhere: the codes of errors keep their meaning, a change is in the CHANGELOG, and `fledge fix` rewrites what it can.

| Part | May change in 1.x | Stays |
|---|---|---|
| `tools` | flags, the experimental commands, the JSON of the commands (fields are added, not removed) | `check`, `run`, `build` and `test` keep their exit codes 0, 1, 2 and 101 |
| `licenses` | the list grows and changes with the modules | what a built program has to carry is listed here |
| `lint` | which rules there are, and what each one reports | `// skip` for a line; a lint never stops a build |
| `profile` | sampling, the JSON report and the C profiling functions | program output goes to stdout, the report to stderr |
| `concurrency` | names and arguments of the built-ins, which programs the compiler refuses, texts of errors | the goal is that no program that compiles has a data race; what goes to another thread is a copy |
| `freeze`, rings, atomic arrays (in `concurrency`) | names and arguments of the built-ins, limits | a frozen value cannot change |
| job graphs (in `concurrency`) | how a job is added and cancelled (task cancellation is planned for 1.1) | jobs that share data give the results of running them in the order in which they were added |
| `agents` | fields of the JSON, commands | `fledge mcp` only reads, and only inside its folder |
| `shaders` | built-in names, which targets a feature needs | one source for all targets; what a target cannot do is a compile error |
| `editors` | features and settings of the extension | the language server speaks LSP |
| `embedding` | functions and structs of include/fledge.h | a script cannot pass the limits of memory, steps and time that the host sets (a single built-in ends first) |
| `export` | the C ABI of `@export`: a change gives it a new number (ABI 2), and Fledge changes it only with a reason | a library reports its ABI number, and a host that checks it stops instead of calling wrongly |
| `memory` | when memory is freed, and how much is used | no collector, no pauses |
| `delete` | what else it can free, what a use after it finds in `run` and in release builds | a use after it never corrupts memory; without it a program costs nothing more |
| `value struct` (in `values`) | what a `value struct` may hold, and the warnings about copies | storing one makes a copy |
| `wasm`, `interop` | the JavaScript glue, names of the targets | what compiles gives the results of the other targets; what cannot work there (`spawn`) is a compile error |
| `mobile` | options of `build`, oldest systems, files of the projects | results are those of the other targets |
| `hot` | which changes can be taken over while a program runs | what cannot be taken over is reported, and the old code goes on |
| `packages` | the registry and its commands, new fields of the files | fledge.lock fixes the exact contents of every package |
| `permissions` | names of permissions, finer ones | a package that uses what it does not declare does not compile |
| `conditional` | more names under `target` | a part that is not chosen is not in the program |
| `checked`, `unchecked` (in `numbers`) | which integer operations accept these modes | bounds and division by zero still checked |
| `contracts` | more places where an invariant is checked, texts of messages | a false clause that is checked gives FDG1028; clauses change nothing |
| `verify` | what can be proved, the solver, its limits, texts of messages | a proved clause holds for every input; @verify changes nothing in a program that builds |
| `debugging` | what the debugger shows, format of `--trace` | a program gives the same output with and without `-g` |
| `interfaces` | which types may implement one; what a plugin method may take and give (provider ABI 1 itself stays) | a call reaches the function of the type that the value holds |
| `bind` | names and forms in generated files | a generated file is ordinary code: it keeps working until it is made again |

Modules: all are experimental in 1.0; functions may be added, renamed or take other arguments.

| Module | May change in 1.x | Stays |
|---|---|---|
| `audio`, `window` | names and options | a sound is f32 samples, a picture is RGBA |
| `vk`, `webgl`, `webgpu` | what the bindings hold as their sources grow | names follow the source |
| `com`, `objc` | how ownership of objects is written | an object that a value holds is released, and not before |
| `csv`, `mail`, `websocket` | names and options | the formats: RFC 4180, SMTP, RFC 6455 |
| `inflate` | names and options | a limit on the size holds |
| `postgres` | names and options | values go to the server as parameters, not as text of the query |
| `prop` | names, which cases are drawn | a failure names a seed that repeats it |
| `reflect` | names, the binary format | |
| `fixed` | constructor names | integer scaling, rounding toward zero and saturation |
| `js` | names | handles stay until they are released |
| `c` | the pointer helpers of `use c` | `extern fn` and `link` (SPEC.md) |
| `cli`, `collections`, `config`, `jobs`, `log`, `math`, `process`, `terminal`, `time`, `unicode` | names, arguments and options | |
| `crypto`, `encoding`, `fs`, `html`, `http`, `image`, `json`, `regex`, `sqlite`, `url`, `zip` | names, arguments and options | the formats, algorithms and protocols they read and write |
| `random` | names; the values of a seed in another minor release | a seed gives the same values in every mode and on every platform of one release |
| `llm` | follows the interfaces of the providers | a key goes only to the address of the provider, or to the `base_url` that you set |
| `vector` | names, shared with shaders | results are the same in every mode |
| `simd` | names | results are the same in every mode |
