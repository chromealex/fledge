// C side of the standard module `zip` (std/zip.fdg). zlib and libzip are called from Fledge with `extern fn`;
// this file only keeps the buffers of a zlib stream, whose struct Fledge cannot reach. Only the C library here.
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <sys/stat.h>
#endif

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_path(const char *path, int32_t how);
// for zip_open and mkdir: may the program read (0) or write (1) path?
void fdg_zip_allow(const char *path, int32_t how) { tn_cap_path(path, how); }
#ifdef _WIN32
wchar_t *tn_wide(const char *path); // the runtime's: as UTF-16, 0 if it is no UTF-8
#endif
// whether path is a link; on Windows every reparse point: symbolic links, junctions, mounted volumes, unknown kinds
_Bool fdg_zip_is_link(const char *path) {
#ifdef _WIN32
    wchar_t *w = tn_wide(path);
    DWORD a = w ? GetFileAttributesW(w) : INVALID_FILE_ATTRIBUTES, e = w ? GetLastError() : ERROR_INVALID_NAME;
    free(w);
    if (a != INVALID_FILE_ATTRIBUTES) return (a & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
    return e != ERROR_FILE_NOT_FOUND && e != ERROR_PATH_NOT_FOUND; // what cannot be looked at may be one
#else
    struct stat st;
    return lstat(path, &st) == 0 && S_ISLNK(st.st_mode);
#endif
}
// 0 if the folder was made
int32_t fdg_zip_mkdir(const char *path) {
#ifdef _WIN32
    wchar_t *w = tn_wide(path);
    int32_t r = w && CreateDirectoryW(w, 0) ? 0 : -1;
    free(w);
    return r;
#else
    return mkdir(path, 0755);
#endif
}
// Windows: a name that no file can have there, or a part that ends in a dot or a space, which Windows drops, or that is
// the name of a device
_Bool fdg_zip_odd(const char *name) {
#ifdef _WIN32
    static const char *const devices[] = {"con", "prn", "aux", "nul", "conin$", "conout$", "com", "lpt"};
    for (const char *p = name; *p; p++)
        if ((unsigned char)*p < 32 || strchr("<>\"|?*", *p)) return 1;
    for (const char *p = name; *p;) {
        size_t n = strcspn(p, "/");
        if (n && (p[n - 1] == ' ' || (p[n - 1] == '.' && n > 1))) return 1; // "." itself is fine
        size_t stem = 0;
        while (stem < n && p[stem] != '.') stem++;
        while (stem && p[stem - 1] == ' ') stem--;
        for (int i = 0; i < 8; i++) {
            size_t d = strlen(devices[i]);
            if (stem >= d && _strnicmp(p, devices[i], d) == 0) {
                if (i < 6 ? stem == d : stem == d + 1 && p[d] >= '0' && p[d] <= '9') return 1;
                // COM and LPT with a superscript 1, 2 or 3
                if (i >= 6 && stem == d + 2 && (unsigned char)p[d] == 0xC2 && strchr("\xB9\xB2\xB3", p[d + 1])) return 1;
            }
        }
        p += n;
        if (*p) p++;
    }
#else
    (void)name;
#endif
    return 0;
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

// A compression stream: input goes through a small buffer, as C may not keep the address of a text between calls.
// The output goes straight into a text as large as zlib's deflateBound can be (tn_module_room), which Fledge then
// takes without a copy; only the pages that are written take memory. The z_stream comes first, so zlib can take it.
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
typedef struct {
    zp_zstream z;
    char *out;
    int64_t given; // input bytes given to zlib
    unsigned char in[65536];
} zp_stream;

int32_t fdg_zip_zsize(void) { return (int32_t)sizeof(zp_zstream); }

void *fdg_zip_stream(void) {
    zp_stream *s = malloc(sizeof *s);
    if (s) memset(s, 0, offsetof(zp_stream, in));
    return s;
}

// After deflateInit2_ and before the first deflate: the text for the output of n bytes of input. Its size is zlib's
// bound for any settings with the gzip header (deflateBound), at most what a text can hold.
void fdg_zip_out_room(zp_stream *s, int64_t n) {
    int64_t most = INT32_MAX - 8, cap = n + ((n + 7) >> 3) + ((n + 63) >> 6) + 5 + 18;
    if (n > most || cap > most) cap = most;
    s->out = tn_module_room(cap);
    s->z.next_out = (unsigned char *)s->out;
    s->z.avail_out = (unsigned)cap;
}

// Before each call of deflate: the next part of data[0..n) if zlib has used the last one. Returns 0 if the output
// has no more room (over 2 GB), 2 once all input is given, else 1.
int32_t fdg_zip_feed(zp_stream *s, const char *data, int64_t n) {
    if (s->z.avail_in == 0 && s->given < n) {
        size_t part = n - s->given < (int64_t)sizeof s->in ? (size_t)(n - s->given) : sizeof s->in;
        memcpy(s->in, data + s->given, part);
        s->z.next_in = s->in;
        s->z.avail_in = (unsigned)part;
        s->given += (int64_t)part;
    }
    if (s->z.avail_out == 0) return 0;
    return s->given < n ? 1 : 2;
}

// The output, as the text that fdg_zip_out_room made.
const char *fdg_zip_out_text(zp_stream *s) {
    tn_module_room_end(s->out, (int64_t)((char *)s->z.next_out - s->out));
    return s->out;
}
// Room for a text of n bytes that C fills (zip_fread), then fdg_zip_room_text gives it to Fledge without a copy.
void *fdg_zip_room(int64_t n) { return tn_module_room(n); }
const char *fdg_zip_room_text(char *p, int64_t n) {
    tn_module_room_end(p, n);
    return p;
}
// zip.compress of a whole text with the compressor of libdeflate (std/lib/deflate_compress.c), 2.3 times as fast as
// zlib at level 6 and 7% smaller; 0 if it is out of memory or the output is over 2 GB, and zlib does it.
#ifndef __wasm__
struct libdeflate_compressor;
struct libdeflate_compressor *libdeflate_alloc_compressor(int level);
size_t libdeflate_gzip_compress_bound(struct libdeflate_compressor *c, size_t n);
size_t libdeflate_gzip_compress(struct libdeflate_compressor *c, const void *in, size_t n, void *out, size_t room);
void libdeflate_free_compressor(struct libdeflate_compressor *c);
#endif
// room for the output of n bytes; 0: use zlib
int64_t fdg_zip_gzip_room(int64_t n) {
#ifndef __wasm__
    size_t room = libdeflate_gzip_compress_bound(NULL, (size_t)n);
    return room <= INT32_MAX - 8 ? (int64_t)room : 0;
#else
    (void)n;
    return 0;
#endif
}
// data[0..n) as gzip at `level` into out[0..room); its size, or 0: use zlib
int64_t fdg_zip_gzip(const char *data, int64_t n, int32_t level, char *out, int64_t room) {
#ifndef __wasm__
    struct libdeflate_compressor *c = libdeflate_alloc_compressor(level);
    if (!c) return 0;
    size_t k = libdeflate_gzip_compress(c, data, (size_t)n, out, (size_t)room);
    libdeflate_free_compressor(c);
    return (int64_t)k;
#else
    (void)data; (void)n; (void)level; (void)out; (void)room;
    return 0;
#endif
}
const char *fdg_zip_msg(zp_stream *s) { return s->z.msg ? s->z.msg : ""; }
void fdg_zip_stream_free(zp_stream *s) { free(s); }

// A copy of data for libzip's zip_source_buffer, which reads it up to zip_close; fdg_zip_drop frees all copies after that.
// libzip does not free them itself: on Windows its DLL may use another C library, with a heap of its own.
typedef union zp_kept { union zp_kept *next; max_align_t a; } zp_kept;
static _Thread_local zp_kept *zp_copies;
void *fdg_zip_copy(const char *data, int64_t n) {
    zp_kept *k = malloc(sizeof *k + (n > 0 ? (size_t)n : 1));
    if (!k) return 0;
    k->next = zp_copies;
    zp_copies = k;
    if (n > 0) memcpy(k + 1, data, (size_t)n);
    return k + 1;
}
void fdg_zip_drop(void) {
    while (zp_copies) {
        zp_kept *next = zp_copies->next;
        free(zp_copies);
        zp_copies = next;
    }
}

// the bytes of a text where they are (a text with its length comes in place), for zip_source_buffer in zip.write
void *fdg_zip_in_place(const char *data, int64_t n) { (void)n; return (void *)data; }
_Bool fdg_zip_is_null(const void *p) { return p == 0; }
