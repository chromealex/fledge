# Rev2 handoff 35 — call graph

Dynamic caller/callee edge map with completed calls and inclusive duration, sorted snapshot and C copy API. Captures function names at call entry and exposes caller-buffer lookup. No fixed graph size cap. Failed/unbalanced execution discards edges. Separate snapshots require idle program for coherent multi-query reads; concurrent reload may introduce unnamed/new slots. Aggregated edges cannot reconstruct exact flame stacks; JSON/Speedscope export and full path sampling pending. Tests deferred. All work on rev2.
