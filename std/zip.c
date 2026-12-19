// C side of the standard module `zip` (std/zip.fdg). zlib and libzip are called from Fledge with `extern fn`;
// this file only keeps the buffers of a zlib stream, whose struct Fledge cannot reach. Only the C library here.
#include <limits.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifndef _WIN32
#include <sys/stat.h>
#endif

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_path(const char *path, int32_t how);
// for zip_open and mkdir, which zip.fdg calls directly: may the program read (0) or write (1) path?
void fdg_zip_allow(const char *path, int32_t how) { tn_cap_path(path, how); }
// whether path is a symbolic link (never on Windows)
_Bool fdg_zip_is_link(const char *path) {
#ifdef _WIN32
    (void)path;
    return 0;
#else
    struct stat st;
    return lstat(path, &st) == 0 && S_ISLNK(st.st_mode);
#endif
}

// The public layout of zlib's z_stream (zlib.h), the same on every LP64 system.
typedef struct {
    const unsigned char *next_in;
    unsigned int avail_in;
    unsigned long total_in;
    unsigned char *next_out;
    unsigned int avail_out;
    unsigned long total_out;
    const char *msg;
    void *state;
    void *zalloc, *zfree, *opaque;
    int data_type;
    unsigned long adler, reserved;
} zp_zstream;

// A stream with a copy of its input and a growing output; the z_stream comes first, so zlib can take it.
typedef struct {
    zp_zstream z;
    unsigned char *in, *out;
    size_t in_n, cap, done; // done: input bytes given to zlib so far
} zp_stream;

int32_t fdg_zip_zsize(void) { return (int32_t)sizeof(zp_zstream); }

// A stream over a copy of data; out_guess: first size of the output buffer.
void *fdg_zip_stream(const char *data, int64_t n, int64_t out_guess) {
    if (n < 0 || (uint64_t)n > SIZE_MAX || (out_guess > 0 && (uint64_t)out_guess > SIZE_MAX)) return 0;
    zp_stream *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->in = malloc(n > 0 ? (size_t)n : 1);
    s->cap = out_guess > 64 ? (size_t)out_guess : 64;
    s->out = malloc(s->cap);
    if (!s->in || !s->out) { free(s->in); free(s->out); free(s); return 0; }
    if (n > 0) memcpy(s->in, data, (size_t)n);
    s->in_n = (size_t)n;
    s->z.next_in = s->in;
    s->z.next_out = s->out;
    return s;
}

// Before each deflate or inflate: feed the next part of the input and make room in the output.
// Returns 0 if memory ran out.
int32_t fdg_zip_room(zp_stream *s) {
    size_t used = (size_t)(s->z.next_out - s->out);
    if (used == s->cap) {
        if (s->cap > SIZE_MAX / 2) return 0;
        size_t cap = s->cap * 2;
        unsigned char *o = realloc(s->out, cap);
        if (!o) return 0;
        s->out = o;
        s->cap = cap;
        s->z.next_out = o + used;
    }
    size_t room = s->cap - used;
    s->z.avail_out = room > UINT_MAX ? UINT_MAX : (unsigned)room;
    if (s->z.avail_in == 0 && s->done < s->in_n) {
        size_t part = s->in_n - s->done;
        if (part > UINT_MAX) part = UINT_MAX;
        s->z.next_in = s->in + s->done;
        s->z.avail_in = (unsigned)part;
        s->done += part;
    }
    return 1;
}

// whether all input has gone to zlib
_Bool fdg_zip_fed(zp_stream *s) { return s->done >= s->in_n && s->z.avail_in == 0; }
int64_t fdg_zip_out_len(zp_stream *s) { return (int64_t)(s->z.next_out - s->out); }
void fdg_zip_out_copy(zp_stream *s, uint8_t *to) { memcpy(to, s->out, (size_t)(s->z.next_out - s->out)); }
const char *fdg_zip_msg(zp_stream *s) { return s->z.msg ? s->z.msg : ""; }
void fdg_zip_stream_free(zp_stream *s) {
    if (!s) return;
    free(s->in);
    free(s->out);
    free(s);
}

// A malloc copy of data, for libzip's zip_source_buffer, which frees it.
void *fdg_zip_copy(const char *data, int64_t n) {
    void *p = malloc(n > 0 ? (size_t)n : 1);
    if (p && n > 0) memcpy(p, data, (size_t)n);
    return p;
}

_Bool fdg_zip_is_null(const void *p) { return p == 0; }
