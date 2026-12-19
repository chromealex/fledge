# Embedded Fledge against Lua 5.5 and LuaJIT

Typical game-script work through each engine's C API, one host (`host.c`) for all: `game.fdg` and `game.lua` do the
same, and every engine must give the same check value. Best of 5 runs, Apple M3, macOS, 2026-12-18; machine shared
with other jobs (load 11-21). Run with `../job --bench python3 bench/embed/run.py 5`.

**Preliminary.** Single runs can be wrong by 50 to 120 ms, because macOS corrected the time during the
measurements ([why](../README.md#the-clock-of-macos)); the final run uses another clock.

What it shows. Script → C calls and work over host data are where Fledge wins: `fledge_extern` calls a C function
directly from machine code (8x LuaJIT), and entity updates and the diffusion field run 2-12x faster than LuaJIT and
4-30x faster than Lua. Fledge loses on calls from the host into the script (about 80 ns per `fledge_call` against
22 ns for Lua: a lock, arena mark/release, limits and thread-local state of the runtime per call), on calls through
generic `fledge_value` host functions, on string events made of many short calls, on start-up (machine code
compiles the script: 2 ms) and on memory (the runtime's arena and, with machine code, Cranelift: 4-11 MB against
2 MB).

<!-- chart: embed_interpreters unit=" ms" title="Embedded interpreters: game-script work" -->
![Embedded interpreters: game-script work](../charts/embed_interpreters.svg)

| workload | Fledge interp | Lua 5.5 |
|---|---|---|
| script → host, 5M calls (fledge_value host function) | 🔴 93.9 | 🟢 **87.8** |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 86.0 | 87.5 |
| host → script, 1M calls | 🔴 88.7 | 🟢 **22.3** |
| 10k entities × 100 ticks through host functions | 🟢 **110.2** | 🔴 136.4 |
| 10k entities × 100 ticks on the host's array in place | 58.0 | – |
| 1M string events (dispatch on the name, some text building) | 🔴 152.2 | 🟢 **99.7** |
| 64×64 diffusion field × 200 ticks | 🟢 **17.9** | 🔴 65.1 |
| start and load the script | 🔴 0.5 | 🟢 **0.1** |

<!-- chart: embed_compiled unit=" ms" title="Embedded compiled code: game-script work" -->
![Embedded compiled code: game-script work](../charts/embed_compiled.svg)

| workload | Fledge JIT | LuaJIT |
|---|---|---|
| script → host, 5M calls (fledge_value host function) | 🔴 71.0 | 🟢 **43.0** |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 🟢 **5.6** | 🔴 43.2 |
| host → script, 1M calls | 🔴 80.8 | 🟢 **21.4** |
| 10k entities × 100 ticks through host functions | 🟢 **4.6** | 🔴 56.7 |
| 10k entities × 100 ticks on the host's array in place | 1.6 | – |
| 1M string events (dispatch on the name, some text building) | 🔴 132.0 | 🟢 **52.5** |
| 64×64 diffusion field × 200 ticks | 🟢 **2.0** | 🔴 4.2 |
| start and load the script | 🔴 2.2 | 🟢 **0.1** |

<!-- chart: embed_memory unit=" MB" title="Peak memory of the host process" -->
![Peak memory of the host process](../charts/embed_memory.svg)

| workload | Fledge interp | Fledge JIT | Lua 5.5 | LuaJIT |
|---|---|---|---|---|
| script → host, 5M calls (fledge_value host function) | 4.4 | 🔴 11.4 | 🟢 **1.6** | 1.8 |
| script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 4.4 | 🔴 11.5 | 🟢 **1.6** | 1.8 |
| host → script, 1M calls | 4.4 | 🔴 11.1 | 🟢 **1.6** | 1.8 |
| 10k entities × 100 ticks through host functions | 4.4 | 🔴 11.4 | 🟢 **1.6** | 1.8 |
| 10k entities × 100 ticks on the host's array in place | 🟢 **4.5** | 🔴 11.3 | – | – |
| 1M string events (dispatch on the name, some text building) | 4.6 | 🔴 11.5 | 🟢 **1.9** | 🟢 **1.9** |
| 64×64 diffusion field × 200 ticks | 4.4 | 🔴 11.4 | 🟢 **1.8** | 1.9 |
| start and load the script | 4.3 | 🔴 10.4 | 🟢 **1.6** | 🟢 **1.6** |

