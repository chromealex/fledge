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
typedef struct fledge_context fledge_context;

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

/* Add a host function for the programs compiled after this. header is its Fledge header, such as
 * "fn clamp(x: int, lo: int, hi: int) -> int"; it takes and gives int, long, f64, bool and str.
 * Gives 0, or 1 when the header is not one. */
int32_t fledge_host(const char *header, fledge_host_fn f, void *user);

/* Compile source. Gives the program, or NULL and the errors as JSON in *error (as `fledge check` prints
 * them; free with fledge_free_error). error may be NULL. */
fledge_program *fledge_compile(const char *source, char **error);

/* Call function name with n values and put its value in *result (may be NULL). Gives 0 when it worked,
 * 1 when there is no such function or the values do not fit it, 101 for a runtime error such as a failed
 * index or an unhandled error; then *error has the JSON, as `fledge run` prints it. */
int32_t fledge_call(fledge_program *p, const char *name, const fledge_value *args, int32_t n, fledge_value *result, char **error);

/* EXPERIMENTAL: replace the functions of p with those of source, also while a call runs (from a host
 * function, or another thread): running calls finish with the old code, the next call of each function
 * runs the new one. Gives 0; 1 when source has errors (JSON in *error, as fledge_compile); 2 when the change
 * needs a new program, as when a struct or a function's header changed: *error is
 * {"ok":false,"restart":{"what":..,"name":..,"why":..}}. On 1 and 2 p stays as it was. See spec/hot.md. */
int32_t fledge_reload(fledge_program *p, const char *source, char **error);

/* Bytes of the caller's stack that calls may use (1 MB at first); deeper recursion stops with FDG1009. */
void fledge_set_stack(fledge_program *p, uint64_t bytes);

void fledge_free(fledge_program *p);
void fledge_free_error(char *error);

/* EXPERIMENTAL: limits and sandboxing (spec/embedding.md). 0 means no limit; each limit counts per call. */

/* Bytes of memory that a call may hold; more stops it with FDG1023, and all it made is freed. */
void fledge_set_memory(fledge_program *p, uint64_t bytes);
/* Steps that a call may take: each call of a function and each round of a loop is one. More stops it with
 * FDG1024, at the same place in every run with the same values. */
void fledge_set_steps(fledge_program *p, uint64_t steps);
/* Microseconds that a call may run; longer stops it with FDG1025. */
void fledge_set_time(fledge_program *p, uint64_t microseconds);
/* Steps that the last call took; 0 when it counted none. Calls count steps only with a limit of steps or time,
 * or after fledge_set_interruptible: else they run at full speed. */
uint64_t fledge_steps(fledge_program *p);
/* Whether fledge_interrupt can stop the calls of p (0 at first); they then count steps. */
void fledge_set_interruptible(fledge_program *p, int32_t on);
/* From any thread: stop the call of p that runs now with FDG1026. Does nothing when none runs, or when the call
 * counts no steps. */
void fledge_interrupt(fledge_program *p);

/* A context: host functions and capabilities of the programs compiled in it. A NULL context is the default one,
 * which fledge_host and fledge_compile use. Programs keep working after their context is freed. */
fledge_context *fledge_context_new(void);
void fledge_context_free(fledge_context *c);
int32_t fledge_context_host(fledge_context *c, const char *header, fledge_host_fn f, void *user);
fledge_program *fledge_context_compile(fledge_context *c, const char *source, char **error);
/* Grant capabilities to the programs compiled in c from now on: names such as "fs,net" of fs (files), net,
 * process (other programs, terminal, standard input, sleep), env (environment variables), ffi (C code); "all".
 * Without them a program that uses one stops with FDG1027. Gives 0, or 1 for an unknown name. */
int32_t fledge_allow(fledge_context *c, const char *names);

#ifdef __cplusplus
}
#endif
#endif
