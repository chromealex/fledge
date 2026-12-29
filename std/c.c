// C side of the standard module `c` (std/c.fdg): pointers that Fledge code holds as `ptr`.
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
// fdg: inline
// Copied into each unit of a release build that may call it (src/inline.rs); its state is in one place.
#if defined(FDG_HOME)
#define FDG_SHARED
#elif defined(TN_UNIT)
#define FDG_SHARED extern
#else
#define FDG_SHARED static
#endif

void *fdg_c_null(void) { return 0; }
_Bool fdg_c_is_null(const void *p) { return p == 0; }
// A NULL char * gives an empty text; the copy into a Fledge str is made by the caller.
const char *fdg_c_text(const char *p) { return p ? p : ""; }
void *fdg_c_alloc(int64_t n) { return calloc(n > 0 ? (size_t)n : 1, 1); }
void *fdg_c_offset(char *p, int64_t n) { return p + n; }
void *fdg_c_ptr_at(void **p, int64_t i) { return p[i]; }
uint32_t fdg_c_u32_at(const char *p, int64_t i) { uint32_t v; memcpy(&v, p + 4 * i, 4); return v; }
int64_t fdg_c_u64_at(const char *p, int64_t i) { int64_t v; memcpy(&v, p + 8 * i, 8); return v; }
float fdg_c_f32_at(const char *p, int64_t i) { float v; memcpy(&v, p + 4 * i, 4); return v; }
void fdg_c_set_u32_at(char *p, int64_t i, int64_t v) { uint32_t u = (uint32_t)v; memcpy(p + 4 * i, &u, 4); }
void fdg_c_set_f32_at(char *p, int64_t i, float v) { memcpy(p + 4 * i, &v, 4); }
void fdg_c_set_u64_at(char *p, int64_t i, int64_t v) { memcpy(p + 8 * i, &v, 8); }
void fdg_c_copy(void *to, const void *from, int64_t n) { if (n > 0) memcpy(to, from, (size_t)n); }
int32_t fdg_c_errno(void) { return errno; }
