# One Metal compute dispatch from UE5 on macOS

This optional example loads `libFledgeMetal.dylib` on a worker and sends Fledge source directly to
its compiler. The native library uses a separate Metal command queue. One buffer containing four floats
crosses the CPU boundary in each direction. No UObject, RHI resource or Unreal texture is shared.

Build the library from the same checkout using `editors/metal/build.sh` after `cargo build --release`.
Use a trusted dylib built for the architecture of the editor and signed as required by your host.
Copy both headers into a C++ module that depends on `Core`. The example is outside the plugin's
`Source` tree and nothing runs automatically. On macOS, include `FledgeMetalAsync.h`.

Store a `TFuture<FledgeMetalExample::FScaleResult> Pending` in the owning code. Start the job on an
explicit user action when no earlier request is pending.

```cpp
#if PLATFORM_MAC
const FString Source = TEXT(
    "@compute(4)\n"
    "fn scale(@builtin(global_invocation_id) id: uvec3, values: [float]) {\n"
    "    let i = int(id.x)\n"
    "    if i<4 { values[i] *= 2.0 }\n"
    "}\n");
Pending = FledgeMetalExample::ScaleAsync(
    TEXT("/absolute/path/to/target/metal/libFledgeMetal.dylib"), Source);
#endif
```

Poll from the game thread. Consume the future once.

```cpp
#if PLATFORM_MAC
if (Pending.IsValid() && Pending.IsReady())
{
    const FledgeMetalExample::FScaleResult Result = Pending.Get();
    Pending = TFuture<FledgeMetalExample::FScaleResult>();
    if (!Result.Error.IsEmpty())
    {
        UE_LOG(LogTemp, Error, TEXT("Fledge Metal failed: %s"), *Result.Error);
    }
    else
    {
        UE_LOG(LogTemp, Display, TEXT("scale = %g %g %g %g (cache hit %d)"),
            Result.Values[0], Result.Values[1], Result.Values[2], Result.Values[3],
            static_cast<int32>(Result.bReusedPipeline));
    }
}
#endif
```

Expect `2 4 6 8` and a cache hit on the second preparation. Both preparations use the same context.
Each new async request creates its own context. The blocking readback stays on the worker, which
destroys the context before releasing the library handle. Use only a trusted single-file kernel with
the same one-buffer contract and a group size of four. Before unloading or hot reloading the owning
module, stop accepting new requests and wait for any pending worker to finish.
