// C side of the standard module `zip` (std/zip.fdg). libzip is called from Fledge with `extern fn`; this
// file gives it data that std/lib/deflate.c compressed, and makes gzip. Only the C library here.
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
// for zip_open and mkdir, which zip.fdg calls directly: may the program read (0) or write (1) path?
void fdg_zip_allow(const char *path, int32_t how) { tn_cap_path(path, how); }
// whether path is a link; on Windows every reparse point: symbolic links, junctions, mounted volumes, unknown kinds
_Bool fdg_zip_is_link(const char *path) {
#ifdef _WIN32
    DWORD a = GetFileAttributesA(path);
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_REPARSE_POINT);
#else
    struct stat st;
    return lstat(path, &st) == 0 && S_ISLNK(st.st_mode);
#endif
}

// std/lib/deflate.c and std/inflate.c
unsigned char *fdg_df_pack(const unsigned char *d, size_t n, int level, size_t head, size_t tail, size_t *len);
uint32_t fdg_inflate_crc(uint32_t crc, const uint8_t *p, int64_t n);

// Compressed data: gzip, or for an archive deflate data that libzip reads through fdg_zip_source.
typedef struct {
    unsigned char *p;
    size_t n, at; // at: bytes libzip has read
    uint64_t size; // before compression
    uint32_t crc;
} zp_packed;

// data[0..n) compressed, as gzip or bare; 0 if memory ran out
void *fdg_zip_pack(const char *data, int64_t n, _Bool gzip) {
    zp_packed *k = calloc(1, sizeof *k);
    if (!k) return 0;
    const unsigned char *d = (const unsigned char *)data;
    k->p = fdg_df_pack(d, (size_t)n, 6, gzip ? 10 : 0, gzip ? 8 : 0, &k->n);
    if (!k->p) {
        free(k);
        return 0;
    }
    k->size = (uint64_t)n;
    k->crc = fdg_inflate_crc(0, d, n);
    if (gzip) {
        static const unsigned char head[10] = { 0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255 }; // no time, any system
        memcpy(k->p, head, 10);
        unsigned char *t = k->p + k->n - 8;
        for (int i = 0; i < 4; i++) {
            t[i] = (unsigned char)(k->crc >> 8 * i);
            t[4 + i] = (unsigned char)(k->size >> 8 * i);
        }
    }
    return k;
}
int64_t fdg_zip_packed(zp_packed *k) { return (int64_t)k->n; }
void fdg_zip_drop(zp_packed *k) {
    free(k->p);
    free(k);
}
// the compressed data into to (fdg_zip_packed bytes); frees it
void fdg_zip_take(zp_packed *k, uint8_t *to) {
    memcpy(to, k->p, k->n);
    fdg_zip_drop(k);
}

// libzip's zip_stat, and the commands of a zip_source_callback (zip.h)
typedef struct {
    uint64_t valid;
    const char *name;
    uint64_t index, size, comp_size;
    int64_t mtime;
    uint32_t crc;
    uint16_t comp_method, encryption_method;
    uint32_t flags;
} zp_stat;
enum { ZP_OPEN, ZP_READ, ZP_CLOSE, ZP_STAT, ZP_ERROR, ZP_FREE, ZP_SUPPORTS = 14 };
static int64_t zp_source(void *user, void *data, uint64_t len, int cmd) {
    zp_packed *k = user;
    switch (cmd) {
    case ZP_OPEN: k->at = 0; return 0;
    case ZP_READ: {
        size_t n = k->n - k->at < len ? k->n - k->at : (size_t)len;
        memcpy(data, k->p + k->at, n);
        k->at += n;
        return (int64_t)n;
    }
    case ZP_CLOSE: return 0;
    case ZP_STAT: {
        zp_stat *s = data;
        if (len < sizeof *s) return -1;
        memset(s, 0, sizeof *s);
        s->valid = 4 | 8 | 32 | 64 | 128; // size, comp_size, crc, comp_method, encryption_method
        s->size = k->size;
        s->comp_size = k->n;
        s->crc = k->crc;
        s->comp_method = 8;
        return sizeof *s;
    }
    case ZP_ERROR: memset(data, 0, len < 8 ? (size_t)len : 8); return 8; // none of the above fails
    case ZP_FREE: fdg_zip_drop(k); return 0;
    case ZP_SUPPORTS: return 1 << ZP_OPEN | 1 << ZP_READ | 1 << ZP_CLOSE | 1 << ZP_STAT | 1 << ZP_ERROR | 1 << ZP_FREE | 1 << ZP_SUPPORTS;
    default: return -1;
    }
}
void *fdg_zip_source(void) { return (void *)(uintptr_t)zp_source; }

_Bool fdg_zip_is_null(const void *p) { return p == 0; }
