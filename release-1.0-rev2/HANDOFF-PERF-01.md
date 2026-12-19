# Terminal progress optimization

Replace per-cell array construction and join with two homogeneous runs built by binary doubling. Preserve percentage and width semantics for ordinary valid widths; negative widths remain empty. No benchmark workload changes. Historical JIT loss 6.17x vs LuaJIT. Tests and measurements deferred; no speedup claimed. Memory roadmap remains open.
