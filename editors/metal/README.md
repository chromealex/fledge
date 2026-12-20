# Runtime compute on macOS

This experimental library embeds the Fledge compiler and feeds its Metal source to the system Metal compiler.
It creates a pipeline on the default device. A context remembers one working pipeline.
A byte-for-byte match of both source and entry skips both compilers. A failed edit leaves the previous pipeline usable.
Preload tickets use independent contexts and can opt into a disk cache.

Use trusted, self-contained UTF-8 Fledge source. Do not pass downloaded code. The compiler runs inside your process.
Use one compute entry with a single mutable float array at buffer 0, as in [scale.fdg](../shaders/scale.fdg).
Choose the group size from the kernel declaration. The total float count must be a positive multiple of it.
The caller must check the bindings and indexing of its kernel. The bridge does not validate them.

## Build and test

On a Mac with Metal, Rust and the Xcode command line tools, from the Fledge repository root, run

```sh
cargo build --release
bash editors/metal/build.sh
bash editors/metal/test.sh
bash editors/metal/test.sh --bench
```

Copy `target/metal/libFledgeMetal.dylib` into the host project for the same architecture.
The library exports the four functions in [runtime.h](runtime.h).
Keep a context across edits. Call prepare and run on a worker, one call at a time per context.
Free the context after the last operation finishes. See [Unity](../unity) for the C# binding.

This sample uses a separate command queue and waits for readback on the calling thread.
It copies floats in both directions. It does not share textures, render passes or pipeline objects with an engine.
Preparing a shader does not include execution. A fast cache hit does not measure frame time.

## Preparing variants before use

Call `fdg_metal_preload(source, entry, directory)` for each variant at load time.
It copies the strings and returns a ticket. A serial worker creates each context and prepares its pipeline.
Poll once per frame. Keep drawing with the previous ticket while the new one is pending.
Only replace the old ticket on success. A pending or failed ticket cannot dispatch.

| Poll status | Meaning |
|---|---|
| -1 | Work pending |
| 0 | Failed. The supplied error buffer has details |
| 1 | Compiled |
| 3 | Metal confirmed an archive hit |

Reuse a ready ticket for `fdg_metal_execute`. The float readback waits for the GPU.
Release each ticket once, even after an error. Releasing a queued ticket skips its work.
A job already running can finish safely. Before unloading the library, stop host calls,
release tickets and call `fdg_metal_drain()` outside the render loop.

## Disk cache

On macOS 11 or later pass a private absolute directory owned by the app user.
Use null or an empty string to disable persistence. The synchronous equivalent is
`fdg_metal_prepare_cached`. The cache key includes the source bytes, entry, library
build and image ID, OS version and GPU. Use a self-contained shader. The cache
conservatively skips sources that may refer to other files.

Each key has a Metal binary archive and a record with generated Metal text and
a checksum. On a hit the bridge skips Fledge translation. It still loads the MSL
library and asks Metal to create the pipeline with failure on an archive miss.
A missing, invalid or unusable pair falls back to compilation. The directory
must be trusted. A checksum detects accidental damage. It cannot authenticate files.
The app owns retention. Remove stale entries when no process is using this directory.

`bash editors/metal/test.sh --preload-bench` runs each of 15 kernels in four separate
processes. The first populates the archive and warms the driver. The other three rotate
between ordinary compilation, synchronous archive use and asynchronous preload.
Times exclude process startup. The readiness barrier waits off the frame path.
Only poll and execution remain on the critical path if the job is ready in time.
See [Unity's player test](../unity/Tests~/Player) for graphics shader timing.

## Measuring preparation

The test checks doubled and tripled GPU values, an invalid edit and reuse.
The optional benchmark reports wall time in milliseconds on the same device.
It records the first prepare separately. That call may benefit from the system cache.
Each round changes a multiplier, prepares the equivalent MSL once to warm the driver,
then rotates the order of three paths. One whole round warms the host before the 15 reported rounds.

- `msl_ms` builds a library and pipeline from an existing MSL string.
- `cli_metal_ms` launches the Fledge CLI for a local file, reads MSL and builds the library and pipeline.
- `in_process_ms` checks the Fledge source in memory and builds the library and pipeline through the bridge.
- `reuse_ms` is the mean of 1,000 lookups for the unchanged kernel in that round.

Readback verifies the result of each in-process change outside the timer.
These are warm-driver measurements of a tiny kernel. They do not predict cold driver or full engine performance.
