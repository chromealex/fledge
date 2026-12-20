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
#ifdef __cplusplus
}
#endif
