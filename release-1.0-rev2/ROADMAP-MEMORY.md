# Universal memory optimization — rev2

Goal: competitive RSS, speed and binary size without manual lifetimes, mandatory annotations, arbitrary limits or benchmark-specific behavior. Preserve semantics and safety. Baseline HEAD 4498a9e5. Historical RSS targets (MB): CSV 307.5→1.7; PostgreSQL 323→4.11; time 88.2→1.3; SQLite 138→4.27; HTTP 140→5; CLI 89.6→3.5; config 653.2→36.2; LLM 105.9→12.8. Targets are aspirations, not measurements.

## Escape analysis
- [ ] 72: Arena audit
- [ ] 73: Lifetime graph
- [ ] 74: Aliases
- [ ] 75: Nested references
- [ ] 76: Interprocedural effects
- [ ] 77: Returns
- [ ] 78: Globals
- [ ] 79: Closures
- [ ] 80: Generics
- [ ] 81: FFI and unknown calls
- [ ] 82: Concurrency

## Regions
- [ ] 83: Region inference
- [ ] 84: Nested arenas
- [ ] 85: Function cleanup
- [ ] 86: Loop cleanup
- [ ] 87: Conditional cleanup
- [ ] 88: Promotion
- [ ] 89: Object graphs
- [ ] 90: Cycles
- [ ] 91: Error and early return
- [ ] 92: Block reuse
- [ ] 93: OS memory return

## Allocation
- [ ] 94: Stack allocation
- [ ] 95: Scalar replacement
- [ ] 96: Temporary structs
- [ ] 97: Copy elimination
- [ ] 98: Zero-copy strings
- [ ] 99: Zero-copy arrays
- [ ] 100: Small strings
- [ ] 101: Small arrays
- [ ] 102: Buffer reuse
- [ ] 103: Alignment
- [ ] 104: Large allocations
- [ ] 105: Metadata

## Integration
- [ ] 106: AOT
- [ ] 107: JIT
- [ ] 108: VM
- [ ] 109: Interpreter
- [ ] 110: Concurrency
- [ ] 111: Hot reload
- [ ] 112: Embedding
- [ ] 113: FFI
- [ ] 114: Wasm
- [ ] 115: Profiler

## Library
- [x] 116: CSV: stream reads 1,000,000 rows (50 MB) in 1.6 MB peak, release build on main 0b4f242a (23 Dec 2026); bench/modules/README.md csv-memory: 1.4-1.5 MB against Rust's 2.0. parse holds all rows by its nature (250.8 MB, Rust 259.5)
- [ ] 117: JSON
- [ ] 118: SQLite
- [ ] 119: PostgreSQL
- [ ] 120: Time
- [ ] 121: HTTP
- [ ] 122: WebSocket
- [ ] 123: LLM
- [ ] 124: Regex
- [ ] 125: CLI
- [ ] 126: Config
- [ ] 127: FS
- [ ] 128: Collections
- [ ] 129: PNG/JPEG
- [ ] 130: ZIP

## Acceptance
- [ ] 131: Safety audit
- [ ] 132: Dangling references
- [ ] 133: Cycles
- [ ] 134: Concurrency
- [ ] 135: ASan
- [ ] 136: UBSan
- [ ] 137: TSan
- [ ] 138: 24h differential fuzz
- [ ] 139: Memory benchmarks
- [ ] 140: Speed benchmarks
- [ ] 141: Size benchmarks
- [ ] 142: AIVERSE
- [ ] 143: Final acceptance

Each stage requires a commit and handoff. Implementation first, comprehensive testing later; no stage is validated without evidence. Do not change benchmark workloads. Keep rev2 as the sole development branch. Promotion must preserve identity, aliases and graph lifetime; unknown effects block unsafe reclamation.
