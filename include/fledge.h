/* libfledge: run Fledge code inside a C program. See spec/embedding.md.
 * Build: cargo build --release, then link target/release/libfledge.a (and -lm; on Linux also -lpthread -ldl).
 * Programs run in the Fledge interpreter. One call runs at a time; calls from several threads wait for each other. */
#ifndef FLEDGE_H
#define FLEDGE_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct fledge_program fledge_program;

enum { FLEDGE_NONE, FLEDGE_INT, FLEDGE_FLOAT, FLEDGE_BOOL, FLEDGE_STR, FLEDGE_ERROR };

/* A value. int and long are FLEDGE_INT in i, f64 is f, bool is i (0 or 1).
 * A str is s with len bytes (len -1: up to the first 0 byte). A str that Fledge gives stays valid until the
 * next fledge_call on the same program. A host function gives FLEDGE_ERROR with a message in s to fail. */
typedef struct fledge_value {
    int32_t kind;
    int64_t i;
    double f;
    const char *s;
    int64_t len;
} fledge_value;

static inline fledge_value fledge_int(int64_t i) { fledge_value v = {FLEDGE_INT, i, 0, 0, 0}; return v; }
static inline fledge_value fledge_float(double f) { fledge_value v = {FLEDGE_FLOAT, 0, f, 0, 0}; return v; }
static inline fledge_value fledge_bool(int b) { fledge_value v = {FLEDGE_BOOL, b != 0, 0, 0, 0}; return v; }
static inline fledge_value fledge_str(const char *s) { fledge_value v = {FLEDGE_STR, 0, 0, s, -1}; return v; }
static inline fledge_value fledge_error(const char *message) { fledge_value v = {FLEDGE_ERROR, 0, 0, message, -1}; return v; }

/* A function of the host that Fledge code can call. */
typedef fledge_value (*fledge_host_fn)(void *user, const fledge_value *args, int32_t n);

typedef struct fledge_host_binding {
    const char *header;
    fledge_host_fn callback;
    void *user;
} fledge_host_binding;
/* Descriptors copied; callback and user context must remain valid until program
 * and its workers are quiescent and freed. No global callbacks are inherited. */
fledge_program *fledge_compile_with_hosts(const char *source, const char *caps,
    const fledge_host_binding *bindings, size_t count, char **error);

/* Add a host function for the programs compiled after this. header is its Fledge header, such as
 * "fn clamp(x: int, lo: int, hi: int) -> int"; it takes and gives int, long, f64, bool and str.
 * Gives 0, or 1 when the header is not one. */
int32_t fledge_host(const char *header, fledge_host_fn f, void *user);
/* EXPERIMENTAL (spec/permissions.md): what the programs compiled after this may do, such as
 * "net:api.example.com,read:./data", "all", or "none" (the start). Gives 0, or 1 and JSON in *error (free with
 * fledge_free_error; error may be NULL) when the list is not one. */
int32_t fledge_allow(const char *caps, char **error);

/* Compile source. Gives the program, or NULL and the errors as JSON in *error (as `fledge check` prints
 * them; free with fledge_free_error). error may be NULL. */
fledge_program *fledge_compile(const char *source, char **error);
/* Explicit capabilities, no registered host callbacks. Reload retains original grants and callbacks. */
fledge_program *fledge_compile_isolated(const char *source, const char *caps, char **error);

/* Call function name with n values and put its value in *result (may be NULL). Gives 0 when it worked,
 * 1 when there is no such function or the values do not fit it, 101 for a runtime error such as a failed
 * index or an unhandled error; then *error has the JSON, as `fledge run` prints it. */
int32_t fledge_call(fledge_program *p, const char *name, const fledge_value *args, int32_t n, fledge_value *result, char **error);

/* Same as fledge_call, but a successful string result is independently owned.
 * Free its s with fledge_free_string((char *)result.s, result.len).
 * Copying occurs before the call releases its runtime lock. The program must
 * remain alive throughout the call. Non-string results need no extra cleanup. */
int32_t fledge_call_owned(fledge_program *p, const char *name, const fledge_value *args, int32_t n, fledge_value *result, char **error);

/* EXPERIMENTAL: replace the functions of p with those of source, also while a call runs (from a host
 * function, or another thread): running calls finish with the old code, the next call of each function
 * runs the new one. Gives 0; 1 when source has errors (JSON in *error, as fledge_compile); 2 when the change
 * needs a new program, as when a struct or a function's header changed: *error is
 * {"ok":false,"restart":{"what":..,"name":..,"why":..}}. On 1 and 2 p stays as it was. See spec/hot.md. */
int32_t fledge_reload(fledge_program *p, const char *source, char **error);

/* Bytes of the caller's stack that calls may use (1 MB at first); deeper recursion stops with FDG1009.
 * May run concurrently with calls; each call snapshots its stack budget. */
void fledge_set_stack(fledge_program *p, uint64_t bytes);

/* Aggregate string argument bytes per call; UINT64_MAX disables (default).
 * Finite limits require explicit lengths for non-NULL strings. Not a heap limit. */
void fledge_set_input_limit(fledge_program *p, uint64_t bytes);
/* Maximum returned string bytes, excluding trailing NUL. Not stdout/stderr. */
void fledge_set_output_limit(fledge_program *p, uint64_t bytes);
/* Language print bytes including newline; UINT64_MAX unlimited. */
void fledge_set_print_budget(fledge_program *p, uint64_t bytes);
/* Native callback attempts per execution on calling thread. Zero denies. */
void fledge_set_host_budget(fledge_program *p, uint64_t calls);
uint64_t fledge_last_host_calls(fledge_program *p);
/* Optional weighted budget; UINT64_MAX disables. Costs array has count entries,
 * or NULL for unit costs. Costs are copied at compile time. */
void fledge_set_host_cost_budget(fledge_program *p, uint64_t units);
uint64_t fledge_last_host_cost(fledge_program *p);

/* Version 1 snapshot of last runtime execution, excluding argument/result
 * conversion. measured_flags: bit 0 allocation, bit 1 fuel (finite budgets only).
 * runtime_failed describes runtime execution, not final FFI return status. */
typedef struct fledge_execution_stats_v1 {
    uint64_t version, elapsed_ns, runtime_failed, host_calls;
    uint64_t host_cost, alloc_bytes, fuel_used, measured_flags;
} fledge_execution_stats_v1;
int32_t fledge_execution_stats(fledge_program *p, fledge_execution_stats_v1 *out);
/* Opt-in profiling independent of resource limits; calling thread only.
 * Counts dispatch/checkpoint attempts, admitted allocation and print requests. */
typedef struct fledge_profile_stats_v1 {
    uint64_t version, checkpoints, alloc_bytes, print_bytes;
} fledge_profile_stats_v1;
void fledge_set_profiling(fledge_program *p, int32_t enabled);
int32_t fledge_profile_stats(fledge_program *p, fledge_profile_stats_v1 *out);
/* Last profiled function entry counts by runtime slot. Returns required length;
 * NULL out queries length, otherwise copies up to capacity. */
size_t fledge_function_counts(fledge_program *p, uint64_t *out, size_t capacity);
/* Completed function timings by runtime slot; zero length when unavailable
 * or execution failed. Inclusive time includes descendants and profiling overhead. */
typedef struct fledge_function_time {
    uint64_t completed_calls, inclusive_ns, exclusive_ns;
} fledge_function_time;
size_t fledge_function_times(fledge_program *p, fledge_function_time *out, size_t capacity);
typedef struct fledge_call_edge {
    uint64_t caller, callee, calls, inclusive_ns;
} fledge_call_edge;
size_t fledge_call_edges(fledge_program *p, fledge_call_edge *out, size_t capacity);
/* Required bytes including NUL; copies only if capacity is sufficient. */
size_t fledge_profile_function_name(fledge_program *p, size_t slot, char *out, size_t capacity);
/* Folded stacks weighted in exclusive elapsed nanoseconds. Returns required
 * bytes including NUL, or zero when unavailable. No partial copies. */
size_t fledge_profile_folded(fledge_program *p, char *out, size_t capacity);
/* Sampled Speedscope JSON with exclusive nanosecond weights, not chronological.
 * Returns required bytes including NUL, or zero when unavailable. */
size_t fledge_profile_speedscope(fledge_program *p, char *out, size_t capacity);
/* Requires profiling enabled as well. Calling-thread function intervals and
 * completed spawn tasks at snapshot time; Chrome Trace JSON, fractional us. */
void fledge_set_trace_profiling(fledge_program *p, int32_t enabled);
size_t fledge_profile_chrome_trace(fledge_program *p, char *out, size_t capacity);
/* Tasks of the last profiled execution. State: 0 running, 1 done, 2 failed.
 * Running tasks have zero counters. Returns required record count. */
typedef struct fledge_task_profile {
    uint64_t id, parent, state, elapsed_ns, alloc_bytes, print_bytes;
} fledge_task_profile;
size_t fledge_profile_tasks(fledge_program *p, fledge_task_profile *out, size_t capacity);
/* Monotonic runtime clock, not wall time. Zero end for unfinished tasks.
 * Thread is a runtime-assigned worker identity, not an OS thread handle. */
typedef struct fledge_task_timeline {
    uint64_t id, parent, thread, state, start_ns, end_ns;
} fledge_task_timeline;
size_t fledge_profile_task_timeline(fledge_program *p, fledge_task_timeline *out, size_t capacity);
/* Completed spawn task VM/tree checkpoint counts, by task ID. */
typedef struct fledge_task_vm_profile {
    uint64_t id, checkpoints;
} fledge_task_vm_profile;
size_t fledge_profile_task_vm(fledge_program *p, fledge_task_vm_profile *out, size_t capacity);
/* Completed function intervals from spawn workers, by runtime slot. */
typedef struct fledge_worker_event {
    uint64_t task, thread, slot, start_ns, duration_ns, exclusive_ns;
} fledge_worker_event;
size_t fledge_profile_worker_events(fledge_program *p, fledge_worker_event *out, size_t capacity);
/* Discard completed worker event buffers for last session; returns task count.
 * Running tasks and already exported snapshots are unaffected. */
size_t fledge_profile_clear_worker_events(fledge_program *p);
/* Idle program only. out points to three uint64_t: completed calls,
 * inclusive ns, exclusive ns for structured helper functions. */
int32_t fledge_profile_group_totals(fledge_program *p, uint64_t *out);
fledge_program *fledge_compile_with_host_costs(const char *source, const char *caps,
    const fledge_host_binding *bindings, size_t count, const uint64_t *costs, char **error);

/* Experimental bytecode dispatch budget on calling thread; UINT64_MAX disables.
 * Does not bound tree interpreter, native functions, workers or wall time. */
void fledge_set_vm_fuel(fledge_program *p, uint64_t fuel);

/* Cooperative deadline in milliseconds, zero disables. Cancel affects an active
 * execution at its next checkpoint, not queued calls. Neither interrupts native
 * code, blocking I/O or worker threads. Keep p alive during all operations. */
void fledge_set_timeout(fledge_program *p, uint64_t milliseconds);

/* Cumulative arena and selected backing-storage requests on calling thread.
 * UINT64_MAX disables. Not a live heap or process memory limit; excludes
 * argument conversion, other allocators, native code and worker threads. */
void fledge_set_alloc_budget(fledge_program *p, uint64_t bytes);
/* Nonzero denies language spawn and parallel operations in subsequent calls.
 * Does not restrict host/native threads or already-running workers. */
void fledge_set_deny_workers(fledge_program *p, int32_t deny);

/* Version 1 resource policy. Apply only while idle, with no concurrent setters.
 * Not a security boundary; see limitations of individual setters. */
typedef struct fledge_sandbox_policy {
    uint64_t version, stack_bytes, input_bytes, output_bytes;
    uint64_t fuel, timeout_ms, alloc_bytes, deny_workers;
} fledge_sandbox_policy;
int32_t fledge_set_sandbox_policy(fledge_program *p, const fledge_sandbox_policy *policy);
/* Charged bytes of last execution with finite budget; zero for unlimited. */
uint64_t fledge_last_alloc_bytes(fledge_program *p);
void fledge_cancel(fledge_program *p);

/* Diagnostic count of retained function versions (including current code).
 * May grow on reload; NULL returns zero. Keep p alive during the call. */
uint64_t fledge_retained_versions(fledge_program *p);

/* The host must stop and join all users of p before freeing it. No calls, reloads,
 * stack updates or reads of borrowed result strings may overlap destruction.
 * Free exactly once; NULL is allowed. */
void fledge_free(fledge_program *p);
void fledge_free_error(char *error);

/* Copy a FLEDGE_STR with explicit nonnegative len into owned storage, preserving
 * embedded NUL bytes and adding a trailing NUL. NULL on invalid metadata or
 * allocation failure. Host must keep source valid throughout the copy, including
 * synchronizing against calls/free that could invalidate borrowed results.
 * Free exactly once with the original len; do not use free() or fledge_free_error(). */
char *fledge_copy_string(const fledge_value *value);
void fledge_free_string(char *s, int64_t len);

#ifdef __cplusplus
}
#endif
#endif
