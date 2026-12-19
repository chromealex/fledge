# AIVERSE in Fledge: what the language lacks

Question: what would Fledge need so that the AIVERSE engine (C++20) could move from C++ to Fledge, and how far
could such a move go?

Sources, both read on 2026-12-18:

- AIVERSE `origin/main` at `4f8862a36c` ("Record the final 1099-test Mac pass for the combined main update").
  The local checkout of another session was in the middle of a merge, so every count here was read from git
  objects of `origin/main` (`git ls-tree`, `git cat-file`, `git grep`). Nothing in the AIVERSE folder was
  changed, built or run. Read: AGENTS.md, CLAUDE.md, README.md, CMakeLists.txt, docs/agents/lighting.md and the
  source files named below.
- Fledge integration branch at `5491614` (SPEC.md, spec/*.md, spec/modules/*.md, std/, README.md,
  RELEASE-1.0.md), plus the branches in progress listed in fledge-wt/QUEUE.md: shaders-real (`10187bd`),
  value-structs (`995db96`), contracts (`8809921`), and the uncommitted work of hot-reload, embed-limits,
  permissions, wasm and packages.

How to check the numbers again: `tools/count.py` (lines per file), `tools/feat.py` (subsystem and C++ feature
counts, written to `features.tsv`) and `tools/shader.py` (shader text in C++ raw strings, written to
`shaders.txt`). Each one takes `REPO REV` as arguments, for example `python3 tools/feat.py $AIVERSE origin/main`.
They count with regexes. The results are good for orders of magnitude, but they are not parses.

## Summary

- AIVERSE has about **1.02 million lines of its own C/C++/Objective-C++** outside the tests. The tests add
  0.28 million more lines of C++. Then there are 123k lines of Python tools, 56k lines of TypeScript/TSX (Studio
  web), 5.7k of Java and 3.6k of Lua. Vendored third-party code is another **1.03 million lines**.
- Fledge already has several features that fit the engine well. Its value vectors and matrices are the same on
  the CPU and in shaders. One shader body runs on the CPU and also compiles to MSL, SPIR-V, WGSL and HLSL, which
  is exactly the engine's "GPU twin" rule. Fledge also has `parallel for`, which matches `WorkerPool::parallelFor`,
  plus `T!` errors in place of exceptions, monomorphised generics, closures, a C FFI and an embeddable
  interpreter that could replace Lua.
- **Five gaps block anything beyond the scripting layer:**
  1. **Memory of long-lived, changing state.** Today a value replaced in a long-lived array or map is never freed.
  2. **User types with operators and interfaces.** The engine has `Fixed`/`Real`, with about 10k uses, and an RHI
     `Device` with 175 virtuals.
  3. **Libraries and cross-compilation.** AIVERSE ships iOS, Android (NDK), Web, Windows, macOS and Linux builds,
     and Fledge would need to produce libraries for each.
  4. **C interop at engine scale.** This means structs by value, arrays of structs in C layout, and exported
     functions.
  5. **GPU features in shaders.** Atomics, depth/compare samplers, texture arrays, image formats, ray queries and
     a GLSL ES target are all missing.
- If Fledge gets those features, a realistic end state is **about 85-90% of the engine's own code in Fledge**.
  RHI backends, platform glue (Objective-C++, JNI, Win32) and all third-party libraries would stay in C/C++
  behind a C ABI. The phases below reach about 1%, 22%, 45% and 85-90%.

## 1. AIVERSE inventory

### Size

| Part | Files | Lines |
|---|---:|---:|
| own C/C++/ObjC++, outside tests | 5,072 | 1,016,582 |
| of which `engine/` (all languages) | 3,577 tracked files | 699,004 |
| tests (C/C++/ObjC++) | 1,355 | 276,067 |
| Python (tools, importers, renderbench, site) | 771 | 123,252 |
| TypeScript/TSX (mostly apps/studio-web) | 416 | ~56,000 |
| Java (Android) | 19 | 5,748 |
| Lua (UI logic, examples) | 57 | 3,602 |
| third_party (vendored, all code files) | 2,042 C/C++ files | 1,053,654 |

The vendored libraries, by lines: spirv-tools 225k, glslang 114k, miniaudio 101k, RmlUi 84k, Dear ImGui 78k,
zstd 76k, box3d 75k, vorbis 62k, opus 56k, ufbx 39k, spirv-headers 34k, Vulkan headers 30k, Lua 29k, SMAA 15k,
stb 13k, xatlas 10k, meshoptimizer 6k and monocypher 3k. The CMake files also link Assimp and OpenEXR
(`find_package`), OpenXR, SQLite, and these Apple frameworks: Metal, QuartzCore, AVFoundation, AudioToolbox,
CoreHaptics, GameController, ARKit, Speech, VideoToolbox, UIKit and Cocoa. The "~65k C/C++ files" figure seen
before includes untracked build trees. Git tracks about 8.5k C/C++ files.

### Subsystems and the C++ they use

The table counts regex hits in the subsystem's C/C++/ObjC++ files. Columns:

- template: `template<`
- metaprog: `if constexpr`, `enable_if`, `requires`, `std::variant`, `decltype` and similar
- virtual
- opover: operator overloads
- dtor: destructors
- lambda
- std::function
- exception: `try`/`throw`/`catch`
- atomic: `std::atomic` and `memory_order`
- threads: `std::thread`, `mutex`, `condition_variable`
- macro: `#define`
- simd: SSE, NEON and wasm intrinsics
- union
- placement/alloc: placement new, `alignas`, custom allocators
- objc_lines: lines in `.mm` files
- jni: `JNIEnv`
- fixedpoint: `Fixed*` names

The full table, with more columns, is in `features.tsv`. GI was split from the rest of the renderer by file name
(`Gi*`, `LumaWeave*`, probes, surfels and so on).

| subsystem | files | lines | template | metaprog | virtual | opover | dtor | lambda | std::function | exception | atomic | threads | macro | simd | union | placement/alloc | objc_lines | jni | fixedpoint |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| editor/Studio (+MCP ops) | 629 | 153,029 | 60 | 253 | 64 | 86 | 117 | 2,882 | 150 | 6,531 | 57 | 332 | 178 | 0 | 0 | 2 | 2,813 | 0 | 11 |
| render: passes/frame | 662 | 149,334 | 172 | 203 | 144 | 214 | 102 | 1,520 | 149 | 1,365 | 126 | 90 | 50 | 0 | 22 | 61 | 0 | 0 | 22 |
| game core/ECS | 356 | 86,184 | 263 | 214 | 14 | 155 | 34 | 1,450 | 74 | 741 | 13 | 29 | 43 | 4 | 6 | 3 | 0 | 0 | 403 |
| tools/examples/demos/games/plugins (C++) | 386 | 74,085 | 47 | 94 | 21 | 12 | 10 | 948 | 37 | 1,174 | 10 | 36 | 41 | 2 | 0 | 1 | 2,110 | 7 | 52 |
| world/terrain/water/weather/roads | 401 | 69,175 | 101 | 90 | 1 | 101 | 21 | 957 | 171 | 1,885 | 21 | 34 | 7 | 0 | 4 | 7 | 0 | 0 | 85 |
| animation/View/Spine | 213 | 60,603 | 71 | 117 | 3 | 52 | 34 | 795 | 157 | 1,038 | 23 | 5 | 24 | 0 | 1 | 8 | 0 | 0 | 25 |
| mechanics libraries (`libraries/`) | 452 | 60,283 | 261 | 109 | 5 | 142 | 6 | 872 | 10 | 677 | 27 | 11 | 19 | 186 | 6 | 17 | 0 | 0 | 180 |
| render: GI (LumaWeave, Gi*) | 379 | 37,199 | 73 | 40 | 8 | 72 | 108 | 378 | 17 | 219 | 26 | 0 | 594 | 0 | 9 | 186 | 0 | 0 | 7 |
| VFX (SpectraFX) | 152 | 34,607 | 53 | 134 | 0 | 41 | 20 | 254 | 48 | 32 | 63 | 0 | 54 | 0 | 3 | 26 | 0 | 0 | 8 |
| mechanics/AI/meta/buildings (engine) | 218 | 32,912 | 102 | 70 | 7 | 66 | 8 | 456 | 69 | 314 | 1 | 41 | 0 | 0 | 3 | 0 | 0 | 0 | 56 |
| apps: client/server/viewers | 128 | 31,758 | 18 | 18 | 26 | 13 | 44 | 601 | 57 | 370 | 2 | 31 | 4 | 0 | 0 | 0 | 22 | 0 | 2 |
| gfx RHI (Metal/Vulkan/GL/D3D/WebGPU/CPU) | 79 | 29,825 | 27 | 45 | 275 | 30 | 36 | 193 | 26 | 33 | 98 | 49 | 138 | 0 | 1 | 9 | 5,063 | 0 | 15 |
| networking/services | 146 | 26,777 | 26 | 11 | 54 | 27 | 81 | 172 | 145 | 65 | 4 | 26 | 13 | 0 | 0 | 4 | 0 | 47 | 7 |
| render: shader text headers | 79 | 21,552 | 0 | 6 | 9 | 0 | 0 | 29 | 0 | 18 | 0 | 0 | 242 | 0 | 3 | 4 | 0 | 0 | 3 |
| spatial/GPU queries | 126 | 19,521 | 168 | 15 | 7 | 42 | 1 | 229 | 3 | 144 | 31 | 0 | 115 | 127 | 20 | 63 | 0 | 0 | 16 |
| audio/voice/video | 106 | 19,252 | 10 | 0 | 72 | 25 | 58 | 243 | 25 | 36 | 38 | 116 | 20 | 0 | 0 | 9 | 201 | 0 | 1 |
| platform layer | 108 | 17,873 | 14 | 4 | 13 | 18 | 12 | 133 | 38 | 59 | 5 | 81 | 12 | 6 | 0 | 1 | 1,585 | 82 | 3 |
| navigation | 59 | 17,103 | 75 | 21 | 0 | 17 | 1 | 335 | 11 | 34 | 0 | 0 | 10 | 21 | 1 | 18 | 0 | 0 | 47 |
| digital humans (VIVID) | 94 | 16,479 | 3 | 24 | 0 | 14 | 5 | 203 | 4 | 345 | 3 | 0 | 1 | 0 | 1 | 8 | 0 | 0 | 1 |
| physics/destruction/cloth/fluid | 80 | 14,174 | 102 | 25 | 0 | 17 | 12 | 198 | 10 | 71 | 11 | 1 | 63 | 0 | 2 | 14 | 0 | 0 | 18 |
| toolkit (archon/voxel) | 46 | 13,026 | 7 | 18 | 7 | 18 | 4 | 204 | 1 | 187 | 0 | 10 | 0 | 0 | 0 | 0 | 0 | 0 | 7 |
| assets/packaging/bake | 64 | 11,380 | 2 | 2 | 9 | 7 | 12 | 87 | 25 | 63 | 11 | 29 | 19 | 0 | 2 | 6 | 175 | 13 | 2 |
| runtime UI/markup/i18n | 59 | 8,468 | 3 | 0 | 0 | 9 | 8 | 65 | 12 | 31 | 0 | 13 | 9 | 0 | 0 | 1 | 0 | 0 | 1 |
| scripting/mods/livepatch | 34 | 6,130 | 3 | 15 | 10 | 3 | 5 | 52 | 71 | 171 | 0 | 10 | 3 | 0 | 0 | 0 | 0 | 0 | 6 |
| neural (own ONNX reader) | 14 | 5,597 | 45 | 1 | 0 | 2 | 3 | 38 | 1 | 28 | 0 | 0 | 10 | 0 | 0 | 2 | 0 | 0 | 2 |

Across the whole repo (engine, apps, libraries, platform), library use counts are:

| Library | Uses |
|---|---:|
| `std::vector<` | 16,111 |
| `std::map<` | 2,168 |
| `std::optional` | 2,156 |
| `std::span` | 1,741 |
| `std::string_view` | 1,269 |
| `std::filesystem` | 1,174 |
| `std::chrono` | 844 |
| `std::any` | 220 |
| `std::unordered_map` | 165 |
| `dynamic_cast` | 19 |
| `typeid` | 13 |
| `std::variant` | 6 |

Coroutines are not used at all: `co_await`, `co_yield` and `co_return` have 0 hits. JSON goes through the
engine's own `engine/data/Json.h`, which 330+ files include.

What the C++ looks like in practice:

- **ECS** (`engine/core/ECS.h`, 773 lines): typed component pools behind `IPool`, with
  `template<class T> componentTypeId()` from a function-local static. It has variadic views
  (`template<class First, class... Rest, class Fn>`), `typeid(T).name()` for access audits, and change tracking
  per component type. The simulation is "one authority, deterministic ticks" (AGENTS.md).
- **Numbers** (`engine/core/Fixed.h`): `Fixed` is Q47.16 in an `int64` with 38 operator overloads. `Real` is
  `Fixed` or a double-backed `FloatReal`, chosen by the build-time macro `AIVERSE_NUMERIC_FLOAT`
  (`NumericMode.h`). `Fixed` and `Real` have about 10k uses in engine/ and libraries/. `FixedMatrix<N>` and
  `FixedLU<N>` take the size as a template parameter.
- **RHI** (`engine/gfx/Gfx.h`, 1,576 lines): `class Device` has 175 virtuals, with backends in
  `metal/GfxMetal.mm` (Objective-C++, 5,063 lines), `vulkan/*`, `gl/GfxGL.cpp`, `d3d/*`, `webgpu/GfxWebGPU.cpp`
  and `cpu/GfxCpu.cpp`.
- **Workers** (`engine/core/WorkerPool.h`): fork-join `parallelFor`, `parallelForRanges` and `runOnThreads`.
  The pool is owned by a host and is never global. The first worker exception is rethrown on the caller.
- **SIMD**: there are few explicit intrinsics. `libraries/include/aiverselib/algorithms/GridSimd.h`,
  `engine/spatial/SpatialSimd.h`, `engine/nav/GridStepMasks.h` and `NoiseSimd.h` use SSE2, NEON and wasm SIMD.
  Bulk work goes to the GPU instead ("GPU twin for every computational algorithm", AGENTS.md).
- **Platform**: `.mm` files hold 20.5k lines (Metal, Studio `apps/studio-native/mac/Main.mm`, iOS/macOS
  layers). JNI is in `engine/platform/android/PlatformAndroid.cpp`, plus 5.7k lines of Java. Web goes through
  emscripten (`engine/platform/web/PlatformWeb.cpp`).
- **Scripting**: Lua (vendored, C) lives in `apps/client/ClientScript.cpp`, `engine/game/ScriptApi.cpp`
  (1,795 lines of bindings), `apps/editor/windows/StudioLuaExtensions.h` and `engine/net/online/OnlineLua.cpp`.
  `lua_State` appears in 63 files. Live patching is in `engine/livepatch/` (3.7k lines), mods in
  `engine/mods/`.
- **MCP**: `tools/mcp/main.cpp` is a 439-line stdio server. Every tool is an editor operation in
  `apps/editor/core/Workspace.cpp` and its ops files (editor core: 45.5k lines), forwarded to a running editor
  over localhost when one exists. The README advertises about 190 tools.
- **Physics**: the solver is box3d (vendored C), wrapped by `engine/physics/World.cpp` and `Scene.cpp`. Fluid
  (`engine/fluid/Liqua*.h`), destruction (`engine/destruction/Destruction.h`) and cloth are the engine's own code.
- **Editor UI**: Dear ImGui (C++) in 97 files; the runtime UI uses RmlUi (C++) in 22 files. Studio web is React
  (TSX) and is not part of this question.

### Shaders

Shaders are C++ raw strings. Two dialects are written by hand:

- **GLSL ES 3.00 bodies for the RHI.** At run time they become GLSL 4.50 (`engine/gfx/vulkan/VkGlslText.h`) and
  then SPIR-V through glslang (`VkShaderCompiler.h`). The GL/GLES/WebGL2 path uses them as they are. The WebGPU
  backend uses WGSL made offline (`engine/gfx/webgpu/WgslPack.h`, `tools/webgpu/wgsl_pack.py`).
- **MSL for Metal**, wrapped in `AIVERSE_MSL_SOURCE(...)` (`engine/gfx/MetalShaderSource.h`) so that non-Apple
  release builds can drop it.

GPU twins (`engine/spatial/GpuComputeKernel.h`) write one body in a GLSL/MSL common subset and use macro preludes
for both: `ATOMIC_ADD/MIN/MAX`, `OUT(T)`, bit casts, and exact 64-bit integers emulated as `uvec2` in GLSL
(`I64`, `i64mul`, ...).

`tools/shader.py` counts **1,040 shader text blocks with about 33k lines**: 325 MSL blocks with 9.7k lines and
715 GLSL blocks with 23.5k lines. Shaders built by joining plain `"..."` literals are not counted. Other counts:
`kernel void` 191, MSL `vertex`/`fragment` functions 72/75, GLSL `void main(` 378. By place: engine/render 22.9k
lines, engine/fx 3.2k, engine/view 1.8k, engine/spatial 1.6k, libraries 0.7k, animation 0.6k, gfx 0.5k, fluid
0.4k, VIVID 0.4k.

Update, December 2026, by `python3 tools/coverage.py REPO REV FLEDGE`:
**1,034 of the 1,039 blocks use only features that Fledge shaders have** (AIVERSE dd994f3cd2; the count differs a little from
commit to commit). The counts are regular expressions on the text: "covered" means that nothing a block names is missing, not
that the block is ported. The check by ports is below.
The table further down, the first survey, was not complete: a second look at the grammar of the blocks found more, and most
of that is there now: an automatic mip level (111 blocks), arrays in uniform blocks (55, `[T; N]` and `@uniform(n)`) and in
storage structs (12), a depth written by a fragment shader (10), samples with gradients or a bias (9), tables of textures (7,
EXPERIMENTAL).

| Missing | Blocks |
|---|---:|
| pointers in buffers (`buffer_reference`, MSL pointers in structs) | 3 |
| draws encoded on the GPU (Metal) | 2 |

Other things must be written differently but can be: lane-wise comparisons (150 blocks), `isnan` and `isfinite` (81),
written parameters (28), helper functions that read or write a buffer (at least 17: only an entry point takes buffers, so
their accesses move there), push constants (15, a uniform buffer in Fledge).

Pointers in buffers and draws encoded on the GPU stay out of 1.0. What to do with the five blocks that use them (the general
rewrites: spec/shaders.md, "What GPU code cannot do"):

| Block | What to do | Change in the engine |
|---|---|---|
| engine/render/RtDeform.cpp (GLSL) | port the variant with one buffer and offsets that the same source already has (`AIVERSE_DEFORM_STORAGE_SOURCE`); its Metal twin works the same way | none in the shader interface: that variant's bindings |
| engine/render/RtGeometryShaders.h (two blocks: GLSL, MSL) | one shared buffer with offsets, as tests/shaders/bigbuffer.fdg | put the vertices and indices of all ray-traced meshes into one buffer, and their offsets into the instance records in place of the addresses; today each mesh has its own buffers |
| engine/gfx/metal/GfxMetal.mm, per-draw materials (MSL) | write `draw_indexed_args`, as tests/shaders/culldraws.fdg; find the material by first_instance and its textures in a texture table | put the material records of all draws into one buffer and their textures into one table, in place of buffers bound for each draw. Today the block is off unless `AIVERSE_GPU_ENCODED_ICB=1`, with at most 256 draws |
| engine/gfx/metal/GfxMetal.mm, `encode_runs` (MSL) | keep it in MSL, beside the Fledge shaders: [Together with hand-written MSL](../../spec/shaders.md#together-with-hand-written-msl) | none. With `draw_indexed_args` the CPU would encode a call for each draw on Metal, up to 65,536, which this block is there to avoid |

This is from reading the code; nothing was run inside AIVERSE.

For Direct3D: AIVERSE has no DXC step. Its Direct3D backend (engine/gfx/d3d/GfxDirect3D.cpp) gives HLSL text to FXC
(`D3DCompile`) at run time, as `vs_4_0`/`ps_4_0` for Direct3D 11 and `vs_3_0`/`ps_3_0` for Direct3D 9, with the entry points
`vs_main` and `ps_main`. Fledge's HLSL is for DXC and shader model 6.0 and up, so ported shaders need a Direct3D 12 backend
and DXC with the options in the first lines of the HLSL. `-HV 2018` is one of them: without it DXC reads HLSL 2021 and refuses
some shaders.

**Proof by ports.** 62 covered blocks were drawn at random before anyone looked at them, none was swapped, and all 62 are
ported in full, with the code around them that a fragment of a shader needs. `python3 tools/ports.py` has the numbers of the
blocks and the seeds, validates the ports, and prints this (the ports stay outside this repository, as AIVERSE is not public):

| | Blocks |
|---|---:|
| drawn (12, then 50 to have 60; two of the 12 had a changed comment and are counted too) | 62 |
| ported; Metal's compiler, spirv-val, naga (WGSL) and glslang (GLSL ES, HLSL) accept the port; HLSL is checked with glslang only | 62 |
| of these run beside the original on Metal with the same input | 23 |
| of these with code written in place, because a helper of the original reads an array | 6 |
| blocks that needed a missing feature | 0 |

DXC is not installed on the Mac where the ports are, and the ports do not leave it. So every built-in function, type and statement
that they use is also in a sample of `tests/shaders`, and Windows CI compiles all samples with DXC. Of the 23 blocks run beside
their originals, 13 are compute and 10 draw a picture. Every kind of feature is among them: atomics, workgroup memory and
barriers, image writes, integer bits, derivatives, discard, instances, f16, shadow samplers, samples with gradients, depth output.
The inputs are made for the comparison and are not scenes of the engine. Most values are equal to the bit; the largest difference
is 4e-5 of the value, and 5e-4 in one picture of a volume.

**Tables of textures** (EXPERIMENTAL) came after the draw, so none of their 7 blocks is among the 62. Two of them were chosen and
ported whole, with the code they call: the occlusion test in a table of 4 depth levels (181), the only one of the 7 that does not use
the engine's material lookup, and the nearest hit of a ray with that lookup's alpha test (418). Beside the originals on Metal all
values are equal to the bit: for 181 a first pass and a retest after the camera moved (1,000 draws, 320 of them with packed
instances), for 418 16,384 rays in a scene of 24 instances with 12 textures of different sizes. The whole material lookup, which six
blocks use, is also compared, through a kernel made for the test: 98,304 values, the largest difference 2e-7 of the value. In 418
the vertices come from shared buffers with offsets, as in the table above, and not through addresses. Both are valid as MSL
and SPIR-V; the HLSL of 181 is checked with glslang, that of 418 with nothing, as glslang does not know ray queries. Tables were not
run on D3D12, and WGSL and GLSL ES have none. The other five blocks are not ported. Together with the draw: 1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original.

The ports found faults in the compiler, all fixed with tests: names that are reserved words of a target, a variable with
the name of a function, `inversesqrt` and `faceforward` in WGSL, a u32 index of an
atomic, and an f16 between the stages, which MSL did not interpolate (found by the comparison with an original). What a port writes differently: vertex
inputs are parameters instead of a struct, `select` or `if` stand for `?:` and `switch`, an interpolated float for a flat
one, and a new value of an atomic minus the addend for its old one.

**For 1.1: helpers that take buffers.** Only entry points take arrays (spec/shaders.md), so code that reads one moves
from the helper into the entry point. That concerns 6 of the 62 ports: three read buffers, two an array of a uniform, one
keeps a local array. Four only put the code in another place. Two repeat it: in one 109 of 452 lines are copies, in the other 10 of 258.
A text search over all blocks finds at least 17 with a helper that takes a buffer.

The table below is the state before that work.

| Feature (blocks that use it) | Count | Fledge shaders today (integration) | shaders-real branch |
|---|---:|---|---|
| compute | 348 | yes | yes |
| image store / texture write | 51 | `image2d` rgba32float only | same |
| atomics | 46 | no | no |
| `discard` | 59 | no | no |
| half / mediump | 45 | no (`f16` absent) | no |
| shadow/compare samplers, `depth2d` | 39 | no | no |
| derivatives (`dFdx`, `fwidth`) | 26 | no | no |
| texture arrays, cube maps, 3D textures | 26 | no | cube maps only |
| threadgroup/shared memory | 23 | no | yes (`@workgroup(n)`) |
| indirect draw/dispatch arguments | 20 | no | no |
| instancing (`instance_id`) | 19 | yes (`instance_index`) | yes |
| ray queries (Metal `intersector`, `GL_EXT_ray_query`) | 14 | no | no |
| barriers | 13 | no | yes |
| subgroups / `simd_*` | a few files | no | yes |
| mesh shader (`[[mesh]]` in `ModelShaders.h`) | 1 | no | no |
| 64-bit integers (fixed point in twins) | 2 + `I64` emulation | no (`long` banned on GPU) | no |
| MRT (more than one color output) | 2 | yes (struct of `@location`) | yes |
| tile/imageblock, framebuffer fetch | 0 found (11 files mention `tile_`) | no | no |
| Metal indirect command buffers (`MetalIndirectSlots.h`) | 1 file | host side, not a shader feature | – |
| Metal ray tracing / Vulkan RT (`MetalRayTracing.h`, `VkRayTracing.cpp`) | host + 14 shaders | no | no |
| target GLSL ES 3.00 / 3.10 (GL, GLES, WebGL2) | every RHI shader | no: targets are msl, wgsl, spirv, hlsl | no |

## 2. Subsystem by subsystem: what Fledge has, what it lacks, size of the gap

Gap size is the language/runtime/tooling work needed before the subsystem can be written in Fledge, not the
porting work itself. S is days, M is weeks, L is one to three months, XL is more than that, or open research.

| Subsystem (own lines) | Has in Fledge | Lacks | Gap |
|---|---|---|---|
| gfx RHI backends (29.8k, 5.1k ObjC++) | `extern fn`, `ptr` handles, `link` | Objective-C, C structs by value, unions/`pNext` chains, interfaces (`Device` has 175 virtuals). Little value in porting: it is a thin layer over vendor APIs | XL (keep in C++/ObjC++) |
| render passes/frame (149k: `Prisma.cpp`, `Renderer3D.h`, `GeometryScene.cpp`) | vec/mat value types, generics, closures, `parallel for`, `T!` | lifetime of long-lived GPU resource caches (gap A), destructors or `defer` for GPU handles, interfaces, zero-copy upload of struct arrays (gap D), conditional compilation for tiers/backends (gap H) | L |
| GI (37k: `LumaWeave*`, `GiGpu*`, `GiMainGpuBridge.h`) | compute shaders, CPU twin of the same body | ray queries, atomics, image formats, shadow samplers in shaders; 594 macros (shader preludes) | L |
| shader text (33k lines in raw strings) | `fledge shader` to msl/spirv/wgsl/hlsl, CPU run of the same functions, layout check (FDG0014) | see the table above; GLSL ES target; 64-bit integer emulation for fixed-point twins | L |
| spatial / GPU twins (19.5k: `GpuRadixSort.h`, `GpuPlocBuild.h`, `GpuMortonBvhBuild.h`, `GpuNeighborGrid.h`) | the twin model itself (one body, CPU and GPU) | shader atomics, I64 helpers on the GPU, explicit SIMD on the CPU (`SpatialSimd.h`) | M |
| game core / ECS (86k: `ECS.h`, `Simulation.cpp`, `Replay.cpp`, `GameCore.cpp`, `Traffic.cpp`) | structs, enums with payloads, generics, maps, `hash` the same in every run, 32-bit int overflow checks | user number types with operators for `Fixed`/`Real` (gap B), type ids / reflection / variadic views for heterogeneous component pools (gap E), a build-time type switch (`Real`), freeing replaced components (gap A) | L |
| mechanics libraries (60k, 452 header-only files) | generics with `ord`/`num`/`key`/`eq`, value structs inline in arrays | user-defined constraints (traits), const generics (`FixedMatrix<N>`), explicit SIMD (`GridSimd.h`), operators on user types | M–L |
| engine mechanics/AI/meta/buildings (33k) | as above; `json.read` into structs for data | as above | M |
| navigation (17k: `NavMesh.h`, `GpuGridPathQueries.h`, `SphereNavigation.h`) | generics, collections (heap, deque) | shader atomics for the GPU twin; array/str views (`std::span`) without copies | M |
| physics glue (14k) and box3d (75k C) | C FFI to box3d's C API | structs by value (`b3Vec3`, body defs) in `extern fn` (gap D) | S (glue) / keep solver in C |
| animation/View/Spine (61k: `render/Animation.h`, `view/game/GameView.cpp`) | mat4/quat (as vec4) values, `vector.slerp`, `parallel for` | fixed-size arrays in structs (`float w[kMaxMorphTargets]` in `NodePose`), zero-copy palettes to the GPU | M |
| digital humans VIVID (16.5k: `HumanGroom.cpp`, `MetaHumanAdapter.cpp`, `ScalpSkinning.h`) | the same; exceptions map to `T!` | MSL text to shader functions (derivatives, half) | M |
| world/terrain/water/weather/roads (69k: `WorldScene.cpp`, `TerraWeave*`, `Nereid*`, `roads/RoadView.cpp`) | as for game core | streaming worlds: data loaded and dropped while the program runs (gap A) | L |
| VFX SpectraFX (34.6k: `SpectraGpuParticles.cpp`, `SpectraGpuShaders.h`) | compute shaders | GPU atomics (63 hits on the CPU side, particle counters on the GPU), indirect arguments | M–L |
| networking/services (26.8k: `net/Socket.cpp`, `net/lockstep`, `net/replica/ReplicaServer.cpp`) | `http`, `websocket` modules, threads, channels | UDP sockets module; JNI-backed services stay native | M |
| audio/voice/video (19k: `AudioEngine.cpp`, `AudioMixer.cpp`) | `audio` module (also vendored miniaudio) | a real-time-safe callback (no allocation, no copies on a device thread), shared ring buffers (gap F) | M |
| platform (17.9k, 1.6k ObjC++, 5.7k Java) | – | stays native: Objective-C, JNI, Win32, emscripten | keep in C/ObjC/Java |
| editor/Studio + MCP ops (153k) | `json` derive, `http`/`websocket` servers, `process`, `fs`, threads | Dear ImGui and RmlUi are C++ (need a C shim such as cimgui), ObjC in `mac/Main.mm`, 6.5k exception sites (map to `T!`, mechanical) | M (ops, MCP) / L (UI) |
| MCP server (`tools/mcp/main.cpp`, 439 lines) | json, http, process, stdio | nothing essential | S |
| assets/packaging/bake (11.4k) + 24.7k Python importers | `zip`, `image`, `fs`, `encoding` | C shims for ufbx (C), meshoptimizer (C API), xatlas (C++), zstd (C), Assimp/OpenEXR (C++) | S–M |
| runtime UI/markup/i18n (8.5k) on RmlUi | `unicode` module | RmlUi C shim | M |
| scripting: Lua (3.6k scripts, `ScriptApi.cpp` 1.8k), livepatch (3.7k), mods | embedding API (`fledge_compile`, `fledge_call`, `fledge_host`); in flight: hot reload (`fledge_reload`), limits (memory, steps, time, interrupt), capabilities (`fledge_allow`), wasm | struct/array values across the API (only int/f64/bool/str today), machine code for embedded programs (interpreter only, 5–20x slower than compiled), host functions that call back into Fledge, more than one call at a time (gap G) | M |
| neural (5.6k, own ONNX reader) | `[f32]`, `parallel for`, compute shaders | explicit SIMD, half floats | S–M |
| tests (276k) | `test` blocks, `fledge test` JSON; in flight: proptest, snapshot, contracts | GPU tests need the real device (CPU runs of shaders cover the logic) | S |

## 3. Interop: what stays native, what is ported

**Stays in C/C++/ObjC/Java behind a C ABI** (about 5% of the own code plus all vendored code):

- **All third-party libraries.** box3d, miniaudio, zstd, Lua (until it is replaced), opus, vorbis, ufbx, stb and
  monocypher are C and can be called directly. Dear ImGui, RmlUi, glslang, spirv-tools, meshoptimizer, xatlas,
  Assimp and OpenEXR are C++ and each needs a thin C shim (cimgui exists; glslang ships
  `glslang_c_interface`).
- **RHI backends** `engine/gfx/{metal,vulkan,gl,d3d,webgpu}` (29.8k). Each one should be exposed as one
  C header of handles and plain-data commands. The 175-virtual `Device` becomes a table of C functions that Fledge
  calls through `extern fn`.
- **Platform layers**: iOS/macOS Objective-C++, Android JNI and Java, Win32, emscripten (17.9k + 5.7k Java).
  Their entry points (`main`, `android_main`, app delegates) stay native and call into Fledge.

**Ported**: game core, ECS, mechanics, navigation, world, animation, VFX logic, GI and render orchestration,
editor operations, MCP, tools, and the shaders (into Fledge shader functions, once the shader gaps close).

**What interop needs on the Fledge side, beyond today's `extern fn`** (spec/modules/c.md):

1. **Structs by value and C-layout arrays of structs.** Today "Structs by value ... are not possible", and value
   structs may not be parameters of an `extern fn` (spec/values.md). Engine APIs pass `float3`, `mat4`, vertex
   structs and descriptor structs, so this needs a `@c` layout attribute and `[T]` passed as `T*` for such
   structs.
2. **Exported functions with the C ABI** (`export fn`) and a generated C header, so that C++ hosts, Objective-C
   delegates and JNI can call compiled Fledge. Today the only way in is the interpreter embedding API.
3. **Callbacks.** Compiled Fledge can already hand a function value to C, which may call it from any thread.
   Missing are a callback type with a plain C signature (for C libraries that take `void (*)(void*)` plus user
   data) and callbacks from interpreted code ("`fledge run --interpret` cannot give one to C").
4. **No direct C++ classes, Objective-C or JNI.** These go through C shims, and a header-to-`extern fn`
   generator (bindgen-like) would cut the hand work: AIVERSE's C headers for the RHI and platform would be a few
   hundred functions.
5. **Static/shared library output and cross-compilation.** One Fledge library is linked into the Xcode app, the
   Gradle `.so`, the emscripten build and the Windows `.exe`; see gap C.

**Status on claude/c-export (2026-12-18):** points 1, 2 and 5 exist there for host builds: `@c struct`,
`[T]` as `T*`, `@export fn`, `fledge build --release --lib static|shared` with a header, and `--prefix NAME_`
for the C names (spec/export.md). One rule matters for every C++ call site: a str, array or function value
that a call gives is freed when the call after the next one on that thread starts. Engine code that caches such
a result (a member, a map, a frame-to-frame cache) must copy it or call `X_keep()`:

```c
fl_str name = scene_name(id);    // kept in a member of a C++ object
tick(dt);
tick(dt);
draw_label(name);                // wrong: freed when the second tick began
fl_str kept = scene_name(id);
scene_keep();                    // right: stays until scene_thread_end()
```

Host tests should link the debug library (`fledge build --lib`, also `--asan`): it stops `draw_label` with
FDG1031, which names `scene_name` and `scene_keep()`, and poisons the expired memory (or protects its pages).

## 4. Performance-critical paths

| Path | In AIVERSE | Is Fledge enough? |
|---|---|---|
| Command encoding | `GfxMetal.mm`, `VkDraw.cpp`, `MetalIndirectSlots.h` (ICB), CPU multi-draw-indirect (`docs/agents/render-resources.md`) | Keep in C++/ObjC++. Fledge would call it with batched commands, one `extern fn` per pass and not per draw. Each `str` argument is copied (spec/modules/c.md), and arrays pass a pointer without a copy. |
| GI | GPU compute/RT (`LumaWeave*`, `GiGpu*`); the CPU fallback is bounded | The shader side decides. Atomics, ray queries, image formats and shadow samplers are missing (table in section 1). The CPU orchestration is ordinary code. |
| Skinning | joint palettes on the CPU (`render/Animation.h: paletteMatrices`, baked clips), GPU skinning in model and VIVID shaders (`ScalpSkinning.h`, `SculptGpu*`) | mat4 is a value type. Value structs are now inline in arrays (spec/values.md), with particles 200k x 100 at 0.024 s against C's 0.025 s (bench/modules, vector). On the value-structs branch, `points` is still 0.213 s against C's 0.088 s. A palette still needs a copy to `[f32]` before it can go to the GPU (gap D). |
| Physics | box3d (C) | Stays in C. Fledge only owns the ECS glue. |
| Particles, spatial, nav GPU twins | compute + atomics | Fledge's "the same function runs on the CPU and the GPU" is the engine's GPU twin rule. It lacks atomics and I64 on the GPU. |
| Worker parallelism | `WorkerPool::parallelFor` | `parallel for` with slots and long sums maps directly. Missing: `parallelForRanges` with grain control, sharing big read-only data without copies, and atomic arrays (gap F). |
| SIMD hot loops | `GridSimd.h`, `SpatialSimd.h`, `NoiseSimd.h` | Clang autovectorises release C, but there are no explicit SIMD types (`f32x4`, `u8x16`, masks). The runtime has hand-written NEON/SSE only in its own string code. Small gap: few AIVERSE files need it. |
| Determinism | Q47.16 `int64` fixed point, own RNG, checksums across 4 OSes | `int`/`long`/`i128` integers with defined overflow behaviour and `hash` the same in every run fit well. Missing: a fixed-point type with operators, and a deterministic math library (port it). Float `math.sin` calls libm, which differs between platforms. |
| Memory | per-system pools, `std::vector` reuse, streaming caches | Regions free loop rounds and functions without a GC. But "a value stored into a long-lived container stays as long as the container, also when a later store replaces it", and "texts of more than 64 KB ... are freed only at exit" (spec/memory.md). A game that runs for hours and streams the world would keep growing (gap A). |
| Build | CMake, 8.5k lines, incremental per file | Fledge checks the whole program. The largest Fledge program so far is about 3k lines (bench/big: 400 ms optimised build, 344 ms after a change in one file). Nobody has measured how this scales to 1M lines (gap I). |

**Shaders, in short:** `fledge shader` covers ordinary compute, vertex and fragment work: math, buffers, 2D
textures and samplers, MRT and instancing. With the shaders-real branch it also covers workgroup memory, barriers,
subgroups, bit casts, cube maps, `sample_level` and `gather`. That is perhaps half of AIVERSE's ~1,040 shader
blocks. This is an estimate: no block was translated. Before the rest can move, Fledge needs atomics (46 blocks
and every particle/BVH/sort twin), `discard`, derivatives, depth/compare samplers, texture arrays and 3D
textures, image formats other than rgba32float, `f16`, indirect arguments, 64-bit integers or their emulation,
ray queries (14), mesh shaders (1) and a GLSL ES 3.00/3.10 target for GL/GLES/WebGL2. naga already has a GLSL
backend, so that target is mostly plumbing.

## 5. What to add, in order

| # | Feature | Why AIVERSE needs it | Effort |
|---:|---|---|---|
| 1 | **A. Reclaiming long-lived state.** Free a value when it is replaced in, or removed from, a long-lived array, map or struct. Options: ownership of container items, region-per-container, or explicit arenas (`region` handles a program makes and drops). Free big texts too, and give external resources (GPU handles, files) a `defer`/drop hook. | Entities and components come and go every tick; world, texture and VT streaming; an editor session lasting hours. Today memory only grows. The memory-footprint branch frees on resize, which helps but does not cover replacement. | XL |
| 2 | **C. Library output and targets.** `fledge build --lib` (static `.a`, shared `.so`/`.dll`, xcframework); `--target` for iOS arm64, Android arm64/x86_64 (NDK clang), wasm32 (claude/wasm in progress), Windows x64 (done); conditional C runtime parts per target. | AIVERSE ships 6 platforms. An engine in Fledge has to link into Xcode, Gradle, emscripten and MSVC builds. | L |
| 3 | **D. C interop at engine scale.** `@c` structs by value, `[T]` of such structs as `T*`, `export fn` plus a generated header, plain C callback types, a C-header-to-`extern fn` generator. | RHI, box3d, miniaudio, ImGui/RmlUi shims, platform entry points, zero-copy GPU uploads. | L |
| 4 | **B. User types with operators and interfaces.** Operators on user structs (or `num`/`ord` instances for user types), user-defined constraints (traits) usable as generic bounds, interface values (a struct of functions with dynamic dispatch, written once), and a type alias chosen at build time (`type Real = Fixed`). | `Fixed`/`Real` (about 10k uses, 38 operators), RHI `Device`, audio and network backends, 172–263 templates per core subsystem. | L |
| 5 | **Shader gaps.** Atomics on buffers and workgroup memory, `discard`, derivatives, depth/compare samplers, texture arrays/3D, storage image formats (rgba8, rgba16f, r32ui), `f16`, indirect argument structs, a GLSL ES target, 64-bit integer emulation, later ray queries and mesh shaders. Build on shaders-real. | 1,040 shader blocks; GPU twins; GI; particles. | L |
| 6 | **E. Reflection and ECS support.** Field lists, type ids and binary serialisation made by the compiler, extending today's `json` derive (src/derive.rs); a generated ECS world (one pool per component) instead of variadic templates; snapshot/diff/hash per component. | `ECS.h` pools and views, `SaveFormat.h`, `SnapshotDelta.h`, `PersistentEcs.h`, replication, MCP inspection of components. | M–L |
| 7 | **I. Compiler scale.** Separate checking and compilation per module, interface files or an outline cache, parallel checking with generics (QUEUE notes that generics disable it today), and a measured scale test at 100k and 1M lines. | 1M lines of own code. Edit-compile time is what agents feel most. | L |
| 8 | **F. Shared-memory concurrency.** Immutable shared values without deep copies (frozen arrays), moving into channels, atomic arrays and 32-bit atomics, `parallel for` with grain control, a real-time-safe callback mode (no allocation, no locks). | Render/stream/audio threads, job budgets (`GpuBackgroundWorkBudget.h`), `VirtualTextureDiskQueue.h`, miniaudio callbacks. | L |
| 9 | **H. Conditional compilation and compile-time evaluation.** `when target.os == "ios" { ... }` items, build flags (`numeric = "fixed"`), `const` tables computed by functions at compile time. | 1.6k `#define`s in own code, `AIVERSE_NUMERIC_FLOAT`, `AIVERSE_STRIP_FOREIGN_SHADERS`, `constexpr` tables. | M |
| 10 | **G. Embedding for scripts and mods.** Structs and arrays across the API (or handles), compiled code in embedded programs (JIT through Cranelift), host functions that may call back, several programs/threads at once. In flight: hot reload, limits and capabilities. | Replace Lua (`ScriptApi.cpp`, `ClientScript.cpp`, `StudioLuaExtensions.h`, `OnlineLua.cpp`) and run sandboxed mods. | M |
| 11 | **Data layout.** Fixed-size arrays in structs (`[f32; 8]`), wrapping `u32` arithmetic (u32 is storage-only today and reads as a long), `sizeof`/`offsetof`, packed vertex formats (u8x4, half). | `NodePose`, vertex streams, 32-bit hashes/PCG, GPU uploads. | M |
| 12 | **Views without copies.** `str` and array slices that share memory (`x[a..b]` copies today). | 3k uses of `std::span`/`string_view`; QUEUE already lists "split copies every line". | M |
| 13 | **Explicit SIMD types.** `f32x4`, `i32x4`, `u8x16`, masks, lowered to NEON/SSE/wasm-simd. | `GridSimd.h`, `SpatialSimd.h`, `NoiseSimd.h`, neural ops. | M |
| 14 | **Debugging and profiling.** DWARF lines mapped to `.fdg` for lldb/Xcode/Android Studio, named shader functions in GPU captures, Instruments/Perfetto markers. | Daily engine work. | M |
| 15 | **Modules for engine I/O.** UDP sockets, file watching, memory-mapped files, gamepad and haptics through the platform C shims. | Lockstep/replica networking, hot reload of assets. | S–M |

The in-flight branches cover parts of rows 2 (wasm), 5 (shaders-real), 10 (hot-reload, embed-limits,
permissions) and test tooling (contracts, proptest, snapshot). The package manager (claude/packages) would let
the AIVERSE C shims and Fledge libraries be shared as packages. None of the branches touch rows 1, 3, 4, 6, 7
or 9.

## 6. Migration plan

The fractions are of the 1.02M lines of own non-test C/C++/ObjC++. They assume the gaps listed for each phase
are closed first. Line counts come from the subsystem table. Each phase keeps the engine shippable: Fledge code
links into the existing CMake builds through the C ABI, and the C++ it replaces is removed only after its tests
pass in Fledge.

| Phase | What moves | Needs first | Own lines moved | Fledge share after |
|---|---|---|---:|---:|
| 0. Groundwork | C ABI headers for the RHI, platform and box3d; Fledge library output; a Fledge build step in CMake; scale test of the compiler | gaps C, D (core), I (measure) | – | 0% |
| 1. Scripting | Lua scripts and bindings (`ScriptApi.cpp`), mods, livepatch, the MCP stdio server; new gameplay rules written in Fledge | gap G; in-flight hot reload/limits/capabilities | ~10k (+3.6k Lua) | ~1% |
| 2. Game logic | `libraries/` (60k), engine mechanics/AI/meta/buildings (33k), game core and ECS (86k), navigation CPU side (17k), network protocol logic (27k, sockets stay native) | gaps A, B, E, H, 11, 12 | ~220k | ~22% |
| 3. Tools and editor | editor ops and the MCP registry (`apps/editor/core`), Studio host logic, C++ tools (74k), client/server apps (32k), toolkit, asset bake and packaging, runtime UI logic; ImGui/RmlUi/ObjC behind shims | gap D (shims), F (partly), 14 | ~230k of 292k (the rest is UI/ObjC glue) | ~45% |
| 4. Engine core | render orchestration (149k) and GI (37k) CPU side, world/terrain/water/roads (69k), animation/View (61k), VIVID (16k), VFX (35k), spatial (20k), physics glue (14k), audio mixing (19k), neural (6k); shaders (33k lines) into Fledge shader functions | gaps A, F, 5, 13 and all of the above | ~430k | ~85–90% |
| Stays native | RHI backends (30k), platform layers (18k + Java), UI/ObjC shims, all third_party | – | ~50k + 1.03M vendored | – |

The phases are ordered by risk. Phases 1 and 2 only need the language to be good at plain data and rules, which
is Fledge's strength. Phase 4 depends on the memory model and the shader features. Those are the two items most
likely to change the estimate. If gap A ends up needing explicit ownership or reference counts in user code, the
effort for phases 2–4 grows a lot. The tests (276k lines) move with the code they cover.

Not measured, and worth doing before committing to phase 2:

1. Port one mechanics library (for example a `libraries/include/aiverselib` grid algorithm with its test) and
   one GPU twin (`engine/spatial/GpuRadixSort.h`), then compare speed and tokens with the C++.
2. Run a 10-minute simulated game loop in Fledge that adds and removes entities, and watch peak memory. This shows
   gap A in numbers.
3. Generate a 100k-line Fledge program and time `fledge check`, a debug build and a release build.
