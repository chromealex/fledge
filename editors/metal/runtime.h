#pragma once
#ifdef __cplusplus
extern "C" {
#endif
// One owner per context. Serialize prepare, run and free, including calls on worker threads.
void *fdg_metal_create(void);
void fdg_metal_free(void *ctx);
// Trusted single-file source. Return 1 on successful build, 2 on reuse, 0 on failure.
int fdg_metal_prepare(void *ctx, const char *source, const char *entry, char *error, int capacity);
// One mutable float buffer at index zero. Blocks until readback. Return 1 on success.
int fdg_metal_run(void *ctx, float *values, int count, int groupSize);
// A trusted absolute directory enables a device-specific binary archive.
// As prepare above, plus 3 on a verified archive hit. Cache errors fall back to compilation.
int fdg_metal_prepare_cached(void *ctx, const char *source, const char *entry, const char *directory,
                             char *error, int capacity);
// Each ticket owns one pipeline. Keep tickets for the variants the game will need.
void *fdg_metal_preload(const char *source, const char *entry, const char *directory);
// -1 pending, 0 failed, 1 compiled, 3 archive hit. Do not spin on the render thread.
int fdg_metal_poll(void *ticket, char *error, int capacity);
// Does not wait for compilation. GPU readback is synchronous.
int fdg_metal_execute(void *ticket, float *values, int count, int groupSize);
// Release once, after the last poll or execute. May be called while compiling.
void fdg_metal_release(void *ticket);
// Before unloading, stop making requests, release all tickets and drain the worker queue.
void fdg_metal_drain(void);
#ifdef __cplusplus
}
#endif
