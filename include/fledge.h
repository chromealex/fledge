/* libfledge: run Fledge code inside a C program. See spec/embedding.md.
 * Build: cargo build --release, then link target/release/libfledge.a (and -lm; on Linux also -lpthread -ldl).
 * Programs run in the Fledge interpreter, or as machine code (fledge_context_jit). One call runs at a time; calls
 * from several threads wait for each other, and a host function may call into Fledge again on its thread.
 * This C interface is experimental in Fledge 1.0 and planned to be stable in 1.1: until then names, layouts and behaviour
 * may change in any 1.x release (COMPATIBILITY.md).
 * A bad memory access, in C code that Fledge calls or by a bug in Fledge, ends the process like any native crash:
 * libfledge installs no handler for it. For isolation, run Fledge in a process of its own. */
#ifndef FLEDGE_H
#define FLEDGE_H
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct fledge_program fledge_program;
typedef struct fledge_context fledge_context;

enum { FLEDGE_NONE, FLEDGE_INT, FLEDGE_FLOAT, FLEDGE_BOOL, FLEDGE_STR, FLEDGE_ERROR, FLEDGE_STRUCT, FLEDGE_ARRAY, FLEDGE_HANDLE };

/* A value. int and long are FLEDGE_INT in i, f64 and f32 are f, bool is i (0 or 1).
 * A str is s with len bytes (len -1: up to the first 0 byte). A host function gives FLEDGE_ERROR with a message in
 * s to fail. EXPERIMENTAL: a host struct (fledge_type) is FLEDGE_STRUCT with its address in s; an array is
 * FLEDGE_ARRAY with len items at s: numbers and bools as C stores them, structs one after the other (i 0) or as
 * an array of their addresses (i 1), texts as const char * (i 1); a handle is FLEDGE_HANDLE with its id in i.
 * What the host gives is used in place: Fledge reads and writes the host's own structs and arrays.
 * What Fledge gives as a result is a copy that stays valid until the next call on the same program; what it gives
 * to a host function is its own memory, valid during that host function. */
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
static inline fledge_value fledge_none(void) { fledge_value v = {FLEDGE_NONE, 0, 0, 0, 0}; return v; }
static inline fledge_value fledge_struct(void *p) { fledge_value v = {FLEDGE_STRUCT, 0, 0, (const char *)p, 0}; return v; }
/* n items at p, one after the other (numbers, bools or structs) */
static inline fledge_value fledge_array(void *p, int64_t n) { fledge_value v = {FLEDGE_ARRAY, 0, 0, (const char *)p, n}; return v; }
/* n structs or texts by their addresses */
static inline fledge_value fledge_array_ptrs(void *const *p, int64_t n) { fledge_value v = {FLEDGE_ARRAY, 1, 0, (const char *)p, n}; return v; }

/* A function of the host that Fledge code can call. */
typedef fledge_value (*fledge_host_fn)(void *user, const fledge_value *args, int32_t n);

/* Add a host function for the programs compiled after this. header is its Fledge header, such as
 * "fn clamp(x: int, lo: int, hi: int) -> int"; it takes and gives int, long, f64, bool and str.
 * Gives 0, or 1 when the header is not one or f is NULL. */
int32_t fledge_host(const char *header, fledge_host_fn f, void *user);

/* Compile source. Gives the program, or NULL and the errors as JSON in *error (as `fledge check` prints
 * them; free with fledge_free_error). error may be NULL. */
fledge_program *fledge_compile(const char *source, char **error);

/* Call function name with n values and put its value in *result (may be NULL). Gives 0 when it worked,
 * 1 when there is no such function or the values do not fit it, 101 for a runtime error such as a failed
 * index or an unhandled error; then *error has the JSON, as `fledge run` prints it. */
int32_t fledge_call(fledge_program *p, const char *name, const fledge_value *args, int32_t n, fledge_value *result, char **error);

/* EXPERIMENTAL: fledge_call for a function that gives a str: *result has a copy that belongs to the host, also after
 * later calls and fledge_free. Free it with fledge_free_string(result.s, result.len). A struct or an array as the
 * result is refused with 1; other results are as from fledge_call. */
int32_t fledge_call_owned(fledge_program *p, const char *name, const fledge_value *args, int32_t n, fledge_value *result, char **error);
void fledge_free_string(const char *s, int64_t len);

/* EXPERIMENTAL: replace the functions of p with those of source, also while a call runs (from a host
 * function, or another thread): running calls finish with the old code, the next call of each function
 * runs the new one. Gives 0; 1 when source has errors (JSON in *error, as fledge_compile); 2 when the change
 * needs a new program, as when a struct or a function's header changed: *error is
 * {"ok":false,"restart":{"what":..,"name":..,"why":..}}. On 1 and 2 p stays as it was. See spec/hot.md. */
int32_t fledge_reload(fledge_program *p, const char *source, char **error);

/* Bytes of the caller's stack that calls may use (1 MB at first); deeper recursion stops with FDG1009. */
void fledge_set_stack(fledge_program *p, uint64_t bytes);

/* Free p and its machine code; free its coroutines before. A program that started a server stays in memory. */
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

/* EXPERIMENTAL: where calls of p spend their time (spec/profile.md): on (1) starts with an empty profile, off (0)
 * keeps it. Costs nothing when off. Gives 1 when it cannot: for machine code, or on this system. */
int32_t fledge_set_profiling(fledge_program *p, int32_t on);
/* The profile: one line per stack, "main;work;add 1200000" with nanoseconds; or the file of speedscope.app. Gives the
 * bytes it needs with the final 0, or 0 when there is none; copies only when capacity is enough. */
size_t fledge_profile_folded(fledge_program *p, char *out, size_t capacity);
size_t fledge_profile_speedscope(fledge_program *p, char *out, size_t capacity);

/* A context: host functions and capabilities of the programs compiled in it. A NULL context is the default one,
 * which fledge_host and fledge_compile use. Programs keep working after their context is freed. */
fledge_context *fledge_context_new(void);
void fledge_context_free(fledge_context *c);
int32_t fledge_context_host(fledge_context *c, const char *header, fledge_host_fn f, void *user);
fledge_program *fledge_context_compile(fledge_context *c, const char *source, char **error);
/* What the programs compiled in c (NULL: the default context) after this may do, such as
 * "net:api.example.com,read:./data", "all", or "none" (the start); spec/permissions.md has the names. Gives 0, or 1
 * and JSON in *error (free with fledge_free_error; error may be NULL) when the list is not one. */
int32_t fledge_allow(fledge_context *c, const char *caps, char **error);

/* EXPERIMENTAL: host types, C functions, machine code and coroutines (spec/embedding.md). */

/* A struct of the host for programs compiled in c from now on, such as "struct Unit { x: f32, z: f32, hp: int }",
 * with numbers and bools as fields. Fledge places the fields as C does, so the host's own struct is the value.
 * Gives its size, to compare with sizeof, or -1 when decl is not such a struct. */
int64_t fledge_type(fledge_context *c, const char *decl);
/* A handle type: Fledge sees struct NAME { handle: long }; dtor (may be NULL) gets the pointer of each handle of the
 * type when it ends. Gives 0, or 1 for a bad name. */
typedef void (*fledge_dtor)(void *p);
int32_t fledge_handle_type(fledge_context *c, const char *name, fledge_dtor dtor);
/* A handle for p that lives until fledge_handle_free; _temp: until the outermost call that runs now returns. */
fledge_value fledge_handle(const char *type, void *p);
fledge_value fledge_handle_temp(const char *type, void *p);
/* The pointer of a live handle of that type, else NULL (a freed or forged one). */
void *fledge_handle_get(fledge_value v, const char *type);
/* End a handle now: its destructor runs. */
void fledge_handle_free(fledge_value v);
/* A C function of the host that Fledge calls directly, with the types of an `extern fn` (spec/modules/c.md), such
 * as "fn set_pos(id: int, x: f64, z: f64)"; a host struct is passed as its address. Gives 0, or 1 for a bad header. */
int32_t fledge_extern(fledge_context *c, const char *header, const void *f);
/* Programs compiled in c from now on run as machine code (1) or in the interpreter (0, at first). Machine code
 * keeps the limits of memory and time, fledge_interrupt and capabilities, but not the limit of steps, and deep
 * recursion is not caught. Gives 0, or 1 when
 * this system cannot make machine code. FLEDGE_EMBED_JIT=1 in the environment turns it on for new contexts. */
int32_t fledge_context_jit(fledge_context *c, int32_t on);
/* 1 when p runs as machine code. */
int32_t fledge_is_jit(fledge_program *p);

/* A coroutine: a call that can stop in a host function and go on later, on a stack of its own.
 * Another thread may resume it. Only one thread at a time may use the same coroutine handle. */
typedef struct fledge_co fledge_co;
/* A coroutine that will call name with n values; texts are copied, host structs and arrays must stay. */
fledge_co *fledge_co_new(fledge_program *p, const char *name, const fledge_value *args, int32_t n, char **error);
/* Run it until it yields (2, the value of fledge_yield in *result) or ends (0, the value of the function);
 * 101 for a runtime error, 1 when it has ended before. in is what fledge_yield gives inside. */
int32_t fledge_co_resume(fledge_co *co, fledge_value in, fledge_value *result, char **error);
/* In a host function called by a coroutine: stop it, give v to fledge_co_resume; gives the next resume's in. */
fledge_value fledge_yield(fledge_value v);
/* 0 not started, 1 waits, 2 runs, 3 ended. */
int32_t fledge_co_status(fledge_co *co);
/* Free it; one that waits ends first with a runtime error in its fledge_yield. */
void fledge_co_free(fledge_co *co);

/* EXPERIMENTAL: the shader compiler at run time (spec/embedding.md, "Shaders at run time"). The functions below are
 * also in the small library libfledge_shader.a (tools/shaderlib), which has nothing else of this header. */

/* The text for `use NAME` in a shader: name is "NAME" or "NAME.fdg", with / for folders. */
typedef struct {
    const char *name;
    const char *source;
} fledge_shader_file;
/* Set all of it to zero first, then what you need; only target is needed. */
typedef struct {
    const char *target;   /* as `fledge shader --target`: "msl", "spirv", "hlsl", "hlsl50",
                           "hlsl30", "wgsl", "glsl", "webgl2", "gles310" */
    const char *entry;    /* only this entry point; NULL: all of them */
    const char *features; /* the names that feature("NAME") finds, with commas between them */
    const char *name;     /* the name of the source in errors; NULL: "shader.fdg" */
    const fledge_shader_file *files;
    int32_t file_count;
    int32_t entry_main; /* 1: the entry point of SPIR-V is called main, whatever entry says */
    int32_t resources;  /* 1: not the code, but its entry points and their resources, as JSON (spec/shaders.md) */
} fledge_shader_options;
/* Compiles Fledge source to shader code. Gives the text or the words of SPIR-V, 16 bytes aligned and with a zero byte
 * behind; *length, which may be NULL, does not count that byte. Gives NULL when it cannot, with JSON as `fledge check`
 * prints it in *error (may be NULL). Free both with fledge_shader_free. Reads no files and keeps nothing between
 * calls; any threads may call it at the same time. */
void *fledge_shader(const char *source, const fledge_shader_options *options, size_t *length, char **error);
void fledge_shader_free(void *p);

#ifdef __cplusplus
}
#endif
#endif
