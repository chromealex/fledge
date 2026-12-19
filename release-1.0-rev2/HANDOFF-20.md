# Rev2 handoff 20 — allocation accounting

Extended cumulative budget to large array/string backing data, selected resize paths, temporary buffers and zero-filled large arrays. Added last charged bytes diagnostic for finite budget executions. Not live/peak memory; charges requested bytes, not actual mapped pages. Side arena chunks, worker threads, direct allocations elsewhere and host allocations remain outside coverage. Tests not run. Need audit error cleanup when budget fails between backing allocation and ownership registration; no complete sandbox claim. All changes on rev2.
