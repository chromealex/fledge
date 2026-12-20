# Runtime compute on macOS

This experimental library embeds the Fledge compiler and feeds its Metal source to the system Metal compiler.
It creates a pipeline on the default device. A context remembers one working pipeline.
A byte-for-byte match of both source and entry skips both compilers. A failed edit leaves the previous pipeline usable.
There is no disk cache.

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
