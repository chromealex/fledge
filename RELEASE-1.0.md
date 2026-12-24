# Fledge 1.0: release criteria

> **The plan in force is [release-1.0-rev2/](release-1.0-rev2/RELEASE-1.0.md)** (Revision 2, confirmed by the owner on
> 19 Dec). It contains everything below plus 24 acceptance stages. This file becomes a pointer to it once merge batch 3
> and rev2 are in main; until then, tick boxes there, not here.

1.0 ships when every box below is checked. A row in a benchmark table that Fledge still loses does not block
1.0; a regression (something that got slower, bigger or wrong compared with the previous merge) does.

## Must have

- [ ] **CI green** on all four platforms (Linux x64, Linux arm64, macOS arm64, Windows x64) on the release commit,
      including the net, data, llm, threads and memory suites.
- [x] **Windows networking**: http, websocket, mail (and so llm) work on Windows and run in CI (branch
      claude/windows-net).
- [ ] **No known miscompiles**: the differential fuzzer (JIT, release C build, bytecode VM, closure interpreter
      give the same output) runs at least 24 hours in total over all modules with nothing new; every finding is
      fixed and kept as a test (claude/hardening). The http and websocket fuzzers run clean too.
- [ ] **Spec frozen**: SPEC.md and spec/*.md match the implementation; every feature is marked stable or
      experimental; stable features don't change without a 2.0 (claude/spec-freeze).
- [ ] **Docs complete**: spec pages, module pages, migration pages for agents (`fledge spec from-<lang>`,
      claude/docs-from), error code list (every FDG code has a page), README install section.
- [ ] **Release builds**: `fledge --version` prints 1.0.0; a release workflow builds macOS arm64 and x64,
      Linux x64 and arm64, Windows x64 archives with SHA-256 checksums (claude/release-eng).
- [ ] **Install works from scratch** on each platform: `curl | sh` installer, PowerShell installer, Homebrew
      formula draft; checked on clean CI runners, then `fledge run`, `fledge test` and `fledge build --release` on a
      hello-world project.
- [ ] **Editor support**: VS Code extension with highlighting and `fledge lsp` (diagnostics, go to definition,
      hover with types, fixes as code actions, format on save); TextMate grammar for other editors
      (claude/editor).
- [ ] **CHANGELOG** for 1.0.
- [ ] **No benchmark regressions** against the clean full run (claude/bench-full).

## Also in 1.0 (owner, 18 Dec)

- [ ] **Value structs** (`value struct`, copy on assignment, flat fields; claude/mutable-value-structs).
- [ ] **Interfaces and operators** (`interface`/`impl`, closed-set dispatch, operator functions, bounds; claude/interfaces).
- [ ] **C API** `@export` + `--lib`, with debug checks for stale results, `--prefix`, `@c` (claude/c-export).
- [ ] **Debugger**: `build -g`, `--trace`, `fledge dap`, lldb formatters (claude/debugger).
- [ ] **Script embedding** replacing Lua, with limits and hot reload (claude/script-embedding, claude/embed-limits).
- [ ] **ECS concurrency**: freeze, atomics, ring, job graph (claude/ecs-concurrency).
- [ ] **Targets**: iOS, Android, Web (claude/mobile-web, claude/wasm, claude/js-interop).
- [ ] **Graphics**: Vulkan in a window, Metal via objc, D3D12 via COM, WebGL2/WebGPU, GLES shaders
      (claude/vk-window, claude/objc-interop, claude/com-interop, claude/js-interop, claude/shaders-gles).
- [ ] **Scale**: 100k and 1M-line projects (claude/compiler-scale).
- [ ] **Memory**: the memory-footprint work that is measured and passing tonight (claude/memory-footprint).
- [ ] **Benchmarks**: multithreaded tables for all languages, C#/Java/Kotlin/Go/Swift/Zig columns, Slang and
      rust-gpu in the shader tables (claude/bench-parallel, claude/bench-langs, claude/shaders-slang).
- [ ] **Final tuning** that is measured and passing tonight (claude/final-tuning).

- [ ] **Website on GitHub Pages**: std docs with search, generated from the code (/docs), and a playground that runs
      Fledge in the browser with no server (/play) (claude/site).
- [ ] **COMPATIBILITY.md**: what 1.0 promises not to break (language, std, CLI, FDG codes), what is experimental,
      editions, deprecation (claude/release-extras).
- [ ] **Reproducible benchmarks**: `bench/reproduce.sh` regenerates the tables and charts on any machine (claude/release-extras).
- [ ] **Signed and notarized macOS binaries** (Developer ID, hardened runtime). Windows stays unsigned (the owner, 18 Dec).

## Also in 1.0 (owner, 18 Dec, 13:43 UTC): tag waits for these

- [ ] **First place in every benchmark table** (bench/LOSSES.md; a goal, not a condition of the tag since the owner's decision
      of 22 Dec: rows still lost go to 1.1 with a reason). Honest wins only: no benchmark-specific
      code, no weaker checks; a tie inside the tolerance counts. A row that can't be won honestly (hardware limit, hand
      asm) is reported with the reason, not faked.
- [ ] **Memory below C and Rust everywhere** (bench/LOSSES.md: 130 peak-memory rows): streaming APIs for csv, sqlite
      and regex (row and match iterators), zero-copy strings, smaller runtime.
- [ ] **Program and source size** (bench/LOSSES.md: 100 size rows), with the same rules.
- [ ] **Full Metal**: Objective-C interop on x86-64 macOS too, automatic ownership (no manual retain/release),
      selector calls as fast as Objective-C.
- [ ] **AIVERSE shaders**: every feature they need exists, except five places left out (pointers in GPU buffers, draws
  encoded on the GPU; rewrites are documented). Proof: 60 blocks drawn at random before anybody looks at them are ported,
  compile and validate; about ten are also drawn and compared with the original. The rest is ported when AIVERSE moves to
  Fledge, after 1.0.
  On 19 Dec 1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original
  (62 drawn at random, 2 chosen for texture tables; HLSL with glslang only, one not at all: experiments/aiverse/README.md).
  Texture tables are EXPERIMENTAL; on D3D12 they run on WARP in CI since 24 Dec (tests/shaders/dxc.sh: tables, tablefrag).

## Explicitly after 1.0

- **1.1: plugins.** Interface values dispatched through vtables, so plugins and dynamic libraries can add
  implementations (the owner, 18 Dec). 1.0 dispatches over the program's closed set and keeps the layout of
  interface values opaque, so 1.1 adds vtables without breaking source code.
- **After 1.0: porting AIVERSE** to Fledge (the owner, 18 Dec). Estimates are in experiments/aiverse/README.md.
- Token-saving syntax proposals (claude/tokens): each needs the owner's decision; additive ones can land in 1.x,
  anything breaking waits for 2.0.
- Official submissions to public benchmarks (TechEmpower, Benchmarks Game).
- Package registry / remote dependencies, editors other than VS Code (beyond the TextMate grammar).
- Windows code signing (no certificate).

## Release itself

Tagging v1.0.0 and publishing the GitHub release need the owner's approval; everything up to that is prepared on
branches and merged into the integration branch.

- [ ] A complete rehearsal, `gh workflow run release.yml --ref main -f draft=false`, is green on the frozen commit. It
  publishes nothing. One more after each group of big landings; not daily, because the Mac jobs are scarce. CI tests
  the binary of a release only on the oldest Linux, the rehearsal tests it on every system.

The run of release.yml for the tag builds every archive again, so the files of the draft are not those that were tried
before. Before anyone publishes, `tools/release_evidence.py check EVIDENCE.json --tag v1.0.0` must pass: all `build` and
`install` jobs of the run for the tag are green, and the tag has the commit and the version that were checked.
Records that CI keeps as artifacts (such as evidence-install-windows-arm64 of ci.yml) need no copying by hand: an
item `{"kind": "run", "record": R, "from": {"run": N, "artifact": A}}` downloads A of run N with `gh` into .ci/ next
to EVIDENCE.json, after checking that run N is of the checked commit.

### The website stops being a preview (release day, before the tag)

1. Set `PREVIEW = False` in tools/site.py, as the last commit before the tag: it removes the preview notice from every
   page and the words that the installers have nothing to download. release.yml refuses the tag v1.0.0 without it, and
   item 24.5 of release-1.0-rev2/ACCEPTANCE.json asks for it.
2. Publish the release soon after. Each push to main deploys the website, so from this commit until the draft is
   published it shows installers that do not work yet.

### macOS signing and notarization (release day, on the owner's Mac)

CI (release.yml) builds every archive **unsigned** and makes a draft release. The two macOS archives are then
signed and notarized on the Mac whose login keychain holds "Developer ID Application" of team 2CGDESX4ZX, and
replace the unsigned ones in the draft. Windows stays unsigned.

1. Once: `xcrun notarytool store-credentials fledge-notary --apple-id APPLE_ID --team-id 2CGDESX4ZX` (it asks
   for an app-specific password from appleid.apple.com and keeps it in the keychain; the script never sees it).
2. After the tag's release.yml run has made the draft: `gh release download v1.0.0 --dir dist` (all archives and
   their `.sha256`, so SHA256SUMS covers every platform).
3. `tools/sign_macos.sh --dry-run dist/fledge-*-apple-darwin.tar.gz` prints every command; then the same without
   `--dry-run`. Per archive it signs the binary with the hardened runtime, a secure timestamp and
   tools/fledge.entitlements (JIT memory for `run`/`test`, loading of Homebrew and `link` libraries; without them
   the hardened runtime kills `fledge run`), checks it (`codesign --verify --strict`, team, timestamp,
   `fledge run` of a hello world), submits a zip of it with `xcrun notarytool submit --keychain-profile
   fledge-notary --wait`, packs it into the tar.gz again, writes its `.sha256` and SHA256SUMS. The unsigned archives
   move to dist/unsigned/.
4. `gh release upload v1.0.0 dist/fledge-*-apple-darwin.tar.gz dist/fledge-*-apple-darwin.tar.gz.sha256
   dist/SHA256SUMS --clobber`, then the owner reviews and publishes the draft.

A bare binary in a tar.gz cannot be stapled (only apps, pkg and dmg can): Gatekeeper looks the notarization up
online when the binary first runs. curl, install.sh and Homebrew set no quarantine flag, so nothing is checked
there; a browser download is checked and passes once notarized. `spctl -a -t install` applies to pkg and dmg, so
the script checks signatures with `codesign` and the result of notarytool instead.
