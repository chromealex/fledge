# A frame loop in the manner of AIVERSE

Stage 20 of release-1.0-rev2/ROADMAP-1.0.md, first step: the skeleton of an engine frame in Fledge, not a port of
AIVERSE. It has a million entities, 10,000 of them scripted, systems that are jobs of a graph, simd in every
system, and the time and memory of each frame.

```
fledge build --release main.fdg -o aiverse
./aiverse 1000000 10000 600 60        # entities, scripted, frames, a line every 60 frames
fledge run --hot main.fdg 100000 10000 3600 60 60   # paced at 60 frames a second: edit scripts.fdg while it runs
```

| File | What it is |
|---|---|
| `world.fdg` | the components and the systems |
| `scripts.fdg` | the behaviours of the scripted entities, plain functions that hot reload replaces |
| `main.fdg` | builds the job graph and runs the frames, then prints one JSON line every N frames |
| `save.fdg` | saves the world to one binary file and loads it back, the decoding in `parallel for` |
| `probe.c` | nanosecond clock, resident and peak resident memory of the process (`link`, `extern fn`) |

- **Components.** Entities come in groups of 4, one lane each, as arrays of `simd.f64x4` (position, velocity) and
  `simd.i32x4` (hp, cell). So every system works on vectors, and a `parallel for` over the groups writes only its own
  item, which the compiler proves free of races.
- **Systems.** There are four jobs of one graph per frame, all of them `parallel for`.
  - `think` runs the scripts.
  - `move` integrates and wraps around the edges.
  - `grid` finds the cell of each entity in parallel, then counts each team per cell in a plain loop.
  - `fight` takes damage from the enemies in the cell and brings dead entities back elsewhere.
- **Determinism.** The same digest of the world on 1, 5 and 28 threads, in release builds and under `fledge run`.
- **Hot reload.** A change of `scripts.fdg` is taken on the next frame, and the world stays.
- **Save and load.** `./aiverse 100000 10000 300 60 0 world.bin` saves after 300 frames, and
  `./aiverse 0 0 300 60 0 - world.bin` loads that and runs 300 more. The digest at frame 600 is the same as for 600
  frames in one go. The file is a 32-byte header (`FDGW`, version, entities, scripted, frame) and 144 bytes for each
  group of 4. A short or foreign file is an error, not a crash. 100,000 entities make 3.6 MB, saved in 1.8 ms.

## Measured, 23 December, M3 Ultra under load from other work

| | 28 threads | 1 thread |
|---|---:|---:|
| frame, median | 1.8 ms | 6.4 ms |
| think (10k scripts) | 0.03 ms | 0.03 ms |
| move | 0.39 ms | 0.94 ms |
| grid | 0.86 ms | 2.9 ms |
| fight | 0.51 ms | 3.8 ms |
| resident memory over 1,200 frames | 42 MB, flat | 40 MB, flat |

## What the skeleton found

- **`grid`:** counting with `atomics` from 28 threads took 13.5 ms a frame. The 1M adds into 8,192 counters fight
  over cache lines. The plain counting loop takes 0.9 ms.
- **Memory growth, fixed in src/conc.rs on this branch:** memory grew by 0.75 MB a frame. A `parallel for` that stores
  a simd vector, a value struct, into an array from outside was taken to store memory there. So it kept the memory of
  its parts until the loop of frames ended. In compiled code a value struct is in place and holds none.
- **Fixed in branch claude/job-struct-keeps, waiting to land:** a job that captures a struct, such as
  `job(g, () => move(w))` with `w: World`, was taken to store memory into it. The runtime then keeps what all jobs of the graph make, until the loop of frames ends. That was another 40 KB a
  frame. The systems therefore take the component arrays.
- **Open:** a hot reload of this program lists the operators of `simd` as added functions each time. That is about 160
  of the 4,096 places of a run, and about 12 MB of memory a reload.
- **Fixed in main (c926b6b2):** a simd vector made outside `parallel for` and used in its body did not compile in
  release builds. The systems here still make their constants in the body.

## Next

Snapshots over a websocket, then a C++ host through embedding, then the debugger.
