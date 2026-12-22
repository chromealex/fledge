# Embedded Fledge against Lua 5.5 and LuaJIT

Typical game-script work through each engine's C API, one host (`host.c`) for all: `game.fdg` and `game.lua` do the
same, and every engine must give the same check value. Best of 5 runs, Apple M3, macOS, 2026-12-22; machine shared
with other jobs (two Unity editors took 1 to 2 cores). Run with `../job --bench python3 bench/embed/run.py 5`.

What is measured: the libfledge.a that a release gives C programs, made from `cargo build --release` by
`tools/embed_lib.sh` (on macOS the code that loading a script runs lies together in it, `tools/fledge.order`), linked
statically into `host.c`, as Lua 5.5 and LuaJIT are.

**Preliminary.** Single runs can be wrong by 50 to 120 ms, because macOS corrected the time during the
measurements ([why](../README.md#the-clock-of-macos)); the final run uses another clock.

What it shows. Script → C calls and work over host data are where Fledge wins: `fledge_extern` calls a C function
directly from machine code (8x LuaJIT), and entity updates and the diffusion field run 2-12x faster than LuaJIT and
4-30x faster than Lua. Fledge loses on calls from the host into the script (about 80 ns per `fledge_call` against
22 ns for Lua: a lock, arena mark/release, limits and thread-local state of the runtime per call), on string events
made of many short calls, on start-up
(Fledge checks the types of the script and compiles it: 0.6 ms, with machine code 2.2 ms, against 0.1 ms) and on memory
(4.6-5 MB, with machine code 7 MB, against 1.6-1.9 MB: most of it is pages of the compiler's own code that loading a
script runs, which the peak counts).

<!-- chart: embed_interpreters unit=" ms" title="Embedded interpreters: game-script work" -->
![Embedded interpreters: game-script work](../charts/embed_interpreters.svg)

| workload | Fledge interp | Lua 5.5 |
|---|---|---|
| script → host, 5M calls (fledge_value host function) | 🟢 **65.7** | 🔴 86.2 |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 🔴 102.9 | 🟢 **87.3** |
| host → script, 1M calls | 🔴 92.9 | 🟢 **21.9** |
| 10k entities × 100 ticks through host functions | 🟢 **120.1** | 🔴 136.5 |
| 10k entities × 100 ticks on the host's array in place | 58.6 | – |
| 1M string events (dispatch on the name, some text building) | 🔴 150.7 | 🟢 **100.4** |
| 64×64 diffusion field × 200 ticks | 🟢 **16.8** | 🔴 63.9 |
| start and load the script | 🔴 0.6 | 🟢 **0.1** |

<!-- chart: embed_compiled unit=" ms" title="Embedded compiled code: game-script work" -->
![Embedded compiled code: game-script work](../charts/embed_compiled.svg)

| workload | Fledge JIT | LuaJIT |
|---|---|---|
| script → host, 5M calls (fledge_value host function) | 43.1 | 43.3 |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 🟢 **5.4** | 🔴 43.2 |
| host → script, 1M calls | 🔴 77.4 | 🟢 **21.6** |
| 10k entities × 100 ticks through host functions | 🟢 **4.6** | 🔴 56.5 |
| 10k entities × 100 ticks on the host's array in place | 1.6 | – |
| 1M string events (dispatch on the name, some text building) | 🔴 118.4 | 🟢 **51.5** |
| 64×64 diffusion field × 200 ticks | 🟢 **1.9** | 🔴 4.1 |
| start and load the script | 🔴 2.2 | 🟢 **0.1** |

<!-- chart: embed_memory unit=" MB" title="Peak memory of the host process" -->
![Peak memory of the host process](../charts/embed_memory.svg)

| workload | Fledge interp | Fledge JIT | Lua 5.5 | LuaJIT |
|---|---|---|---|---|
| script → host, 5M calls (fledge_value host function) | 4.8 | 🔴 7.0 | 🟢 **1.6** | 1.8 |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 4.8 | 🔴 6.9 | 🟢 **1.6** | 1.8 |
| host → script, 1M calls | 4.8 | 🔴 7.0 | 🟢 **1.7** | 1.8 |
| 10k entities × 100 ticks through host functions | 4.8 | 🔴 7.1 | 🟢 **1.6** | 1.8 |
| 10k entities × 100 ticks on the host's array in place | 🟢 **6.4** | 🔴 7.4 | – | – |
| 1M string events (dispatch on the name, some text building) | 4.8 | 🔴 7.1 | 2.4 | 🟢 **1.9** |
| 64×64 diffusion field × 200 ticks | 5.2 | 🔴 7.1 | 🟢 **1.8** | 1.9 |
| start and load the script | 4.6 | 🔴 6.8 | 🟢 **1.6** | 🟢 **1.6** |

