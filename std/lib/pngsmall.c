// PNG files at the smallest size, for image.encode_small (std/image.c): every row with the filter that leaves the
// smallest numbers, then the deflate of libdeflate at level 12 (vendor/libdeflate, MIT), as many parts of rows at
// once as there are processors. Each part is a deflate stream of its own; they are joined into one bit by bit,
// without the bit that marks the last block in all but the last part. That bit is found by the inflate of the
// system's zlib stopping at each block (Z_BLOCK, as zlib's example gzjoin does). Without zlib (Windows), or with one
// processor, the image is one part. A part loses the matches into the part before it: parts have 1 MB of rows or
// more, so that this costs little.
// Part of the runtime library only, in its own object: only programs that call encode_small link it and the
// compressor of libdeflate.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "libdeflate/libdeflate.h" // the compressor is in std/lib/deflate_compress.c, the rest in std/lib/deflate.c
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#define fdg_small_dlopen(name) ((void *)LoadLibraryA(name))
#define fdg_small_dlsym(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#else
#include <dlfcn.h>
#include <pthread.h>
#include <unistd.h>
#define fdg_small_dlopen(name) dlopen(name, RTLD_NOW | RTLD_LOCAL)
#define fdg_small_dlsym(lib, name) dlsym(lib, name)
#endif

// zlib's z_stream; its layout is part of zlib's ABI
typedef struct {
    const uint8_t *next_in; unsigned avail_in; unsigned long total_in;
    uint8_t *next_out; unsigned avail_out; unsigned long total_out;
    const char *msg; void *state; void *zalloc, *zfree, *opaque;
    int data_type; unsigned long adler, reserved;
} fdg_small_zs;
static struct {
    int (*init2)(fdg_small_zs *, int, const char *, int);
    int (*inflate)(fdg_small_zs *, int);
    int (*end)(fdg_small_zs *);
} fdg_small_z;
static int fdg_small_zlib(void) {
    static int st;  // 0 not tried, 1 there, 2 missing
    int s = __atomic_load_n(&st, __ATOMIC_ACQUIRE);
    if (s) return s == 1;
    const char *names[] = { "libz.1.dylib", "/usr/lib/libz.1.dylib", "libz.so.1", "libz.so", "libz.dylib", "zlib1.dll" };
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        void *l = fdg_small_dlopen(names[i]);
        if (!l) continue;
        *(void **)&fdg_small_z.init2 = fdg_small_dlsym(l, "inflateInit2_");
        *(void **)&fdg_small_z.inflate = fdg_small_dlsym(l, "inflate");
        *(void **)&fdg_small_z.end = fdg_small_dlsym(l, "inflateEnd");
        if (fdg_small_z.init2 && fdg_small_z.inflate && fdg_small_z.end) break;
        memset(&fdg_small_z, 0, sizeof fdg_small_z);
    }
    __atomic_store_n(&st, fdg_small_z.init2 ? 1 : 2, __ATOMIC_RELEASE);
    return fdg_small_z.init2 != 0;
}

// the bit where the stream's last block starts into *last; returns the bit where the stream ends, 0 on failure
static size_t fdg_small_ends(const uint8_t *d, size_t n, size_t *last) {
    fdg_small_zs z;
    memset(&z, 0, sizeof z);
    if (n > 0xffffffffu || fdg_small_z.init2(&z, -15, "1.2.11", (int)sizeof z) != 0) return 0;
    uint8_t sink[1 << 15];
    z.next_in = d; z.avail_in = (unsigned)n;
    // zlib does not stop before the first block: a stream of one block has its last bit at 0
    size_t end = 0, at = n && d[0] & 1 ? 0 : (size_t)-1;
    for (;;) {
        z.next_out = sink; z.avail_out = sizeof sink;
        int r = fdg_small_z.inflate(&z, 5);  // Z_BLOCK
        size_t bit = (size_t)z.total_in * 8 - (size_t)(z.data_type & 7);
        if (r != 0) break;  // the end comes first, below
        // after the end of the last block, before zlib skips to the next byte: where the stream ends
        if ((z.data_type & 192) == 192) { end = bit; break; }
        // between blocks: the next header starts here, and its first bit says whether it is the last
        if (z.data_type & 128 && !(z.data_type & 64) && bit < n * 8 && d[bit >> 3] >> (bit & 7) & 1) at = bit;
    }
    fdg_small_z.end(&z);
    *last = at;
    return at == (size_t)-1 ? 0 : end;
}

typedef struct { const uint8_t *in; size_t n; uint8_t *out; size_t len; } fdg_small_part;
static void *fdg_small_run(void *a) {
    fdg_small_part *p = a;
    struct libdeflate_compressor *c = libdeflate_alloc_compressor(12);
    if (!c) return 0;
    size_t cap = libdeflate_deflate_compress_bound(c, p->n);
    p->out = malloc(cap);
    if (p->out) p->len = libdeflate_deflate_compress(c, p->in, p->n, p->out, cap);
    libdeflate_free_compressor(c);
    return 0;
}

// filter f of one row of n bytes, bpp a pixel, into out; returns the sum of the bytes as signed, without sign
static uint64_t fdg_small_filter(int f, const uint8_t *x, const uint8_t *prev, size_t n, size_t bpp, uint8_t *out) {
    uint64_t s = 0;
    for (size_t i = 0; i < n; i++) {
        int a = i >= bpp ? x[i - bpp] : 0, b = prev[i], c = i >= bpp ? prev[i - bpp] : 0, p;
        switch (f) {
        case 0: p = 0; break;
        case 1: p = a; break;
        case 2: p = b; break;
        case 3: p = (a + b) >> 1; break;
        default: {
            int pa = abs(b - c), pb = abs(a - c), pc = abs(a + b - 2 * c);
            p = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
        }
        }
        out[i] = (uint8_t)(x[i] - p);
        s += (uint64_t)abs((int8_t)out[i]);
    }
    return s;
}

// bits into a buffer with room enough, least significant first
typedef struct { uint8_t *p; size_t n; uint64_t bits; int nb; } fdg_small_bits;
static void fdg_small_put(fdg_small_bits *o, uint32_t v, int n) {
    o->bits |= (uint64_t)v << o->nb;
    o->nb += n;
    while (o->nb >= 8) { o->p[o->n++] = (uint8_t)o->bits; o->bits >>= 8; o->nb -= 8; }
}
static void fdg_small_be32(uint8_t *p, uint32_t v) { p[0] = (uint8_t)(v >> 24); p[1] = (uint8_t)(v >> 16); p[2] = (uint8_t)(v >> 8); p[3] = (uint8_t)v; }
static uint8_t *fdg_small_chunk(uint8_t *p, const char *type, const uint8_t *d, size_t n) {
    fdg_small_be32(p, (uint32_t)n);
    memcpy(p + 4, type, 4);
    if (n && d != p + 8) memmove(p + 8, d, n);
    fdg_small_be32(p + 8 + n, libdeflate_crc32(0, p + 4, n + 4));
    return p + 12 + n;
}

/* The bytes of a PNG file of w x h RGBA pixels at the smallest size (malloc'd, *len of them), or NULL. */
unsigned char *fdg_png_encode_small(const unsigned char *px, int w, int h, int64_t *len) {
    if (w <= 0 || h <= 0) return 0;
    int opaque = 1;
    for (size_t i = 0, n = (size_t)w * (size_t)h; i < n && opaque; i++) opaque = px[i * 4 + 3] == 255;
    size_t bpp = opaque ? 3 : 4, row = (size_t)w * bpp, size = (row + 1) * (size_t)h;
    uint8_t *d = malloc(size), *cur = malloc(row), *prev = calloc(row, 1), *tmp = malloc(row * 5), *out = 0;
    fdg_small_part *parts = 0;
    int np = 1;
    if (!d || !cur || !prev || !tmp) goto done;
    for (int y = 0; y < h; y++) {
        const uint8_t *x = px + (size_t)w * 4 * (size_t)y;
        if (opaque) for (int i = 0; i < w; i++) memcpy(cur + i * 3, x + i * 4, 3);
        else memcpy(cur, x, row);
        int best = 0;
        uint64_t bestc = UINT64_MAX;
        for (int k = 0; k < 5; k++) {
            uint64_t c = fdg_small_filter(k, cur, prev, row, bpp, tmp + row * (size_t)k);
            if (c < bestc) { bestc = c; best = k; }
        }
        uint8_t *r = d + (row + 1) * (size_t)y;
        r[0] = (uint8_t)best;
        memcpy(r + 1, tmp + row * (size_t)best, row);
        uint8_t *t = prev; prev = cur; cur = t;
    }
#ifndef _WIN32
    long cpus = sysconf(_SC_NPROCESSORS_ONLN);
    const char *th = getenv("FLEDGE_THREADS");
    if (th && atoi(th) > 0) cpus = atoi(th);
    long most = (long)(size >> 18);  // 256 KB of rows or more a part
    np = (int)(cpus < most ? cpus : most);
    if (np > 64) np = 64;
    if (np < 1 || !fdg_small_zlib()) np = 1;
#endif
    parts = calloc((size_t)np, sizeof *parts);
    if (!parts) goto done;
    for (int i = 0; i < np; i++) {
        size_t y0 = (size_t)h * (size_t)i / (size_t)np, y1 = (size_t)h * (size_t)(i + 1) / (size_t)np;
        parts[i].in = d + (row + 1) * y0;
        parts[i].n = (row + 1) * (y1 - y0);
    }
#ifndef _WIN32
    pthread_t t[64];
    int made = 1;
    for (; made < np; made++) if (pthread_create(&t[made], 0, fdg_small_run, &parts[made]) != 0) break;
    fdg_small_run(&parts[0]);
    for (int i = 1; i < made; i++) pthread_join(t[i], 0);
    for (int i = made; i < np; i++) fdg_small_run(&parts[i]);
#else
    fdg_small_run(&parts[0]);
#endif
    size_t all = 0;
    for (int i = 0; i < np; i++) {
        if (!parts[i].out || !parts[i].len) goto done;
        all += parts[i].len;
    }
    // the filtered rows are not needed after their Adler-32: freed before the file is made, which is as large
    uint32_t adler = libdeflate_adler32(1, d, size);
    free(d);
    d = 0;
    out = malloc(8 + 25 + 12 + 2 + all + 8 + 4 + 12);
    if (!out) goto done;
    static const uint8_t sig[8] = { 137, 'P', 'N', 'G', 13, 10, 26, 10 };
    memcpy(out, sig, 8);
    uint8_t ihdr[13] = { 0, 0, 0, 0, 0, 0, 0, 0, 8, opaque ? 2 : 6, 0, 0, 0 };
    fdg_small_be32(ihdr, (uint32_t)w);
    fdg_small_be32(ihdr + 4, (uint32_t)h);
    uint8_t *p = fdg_small_chunk(out + 8, "IHDR", ihdr, 13);
    // IDAT: the zlib header, the parts, Adler-32
    fdg_small_bits b = { p + 8, 0, 0, 0 };
    b.p[b.n++] = 0x78; b.p[b.n++] = 0xDA;
    for (int i = 0; i < np; i++) {
        const uint8_t *s = parts[i].out;
        size_t last = (size_t)-1, end = parts[i].len * 8;
        // the last part as it is (its padding ends the stream), when it starts at a byte
        if (i == np - 1 && b.nb == 0) { memcpy(b.p + b.n, s, parts[i].len); b.n += parts[i].len; break; }
        if (!(end = fdg_small_ends(s, parts[i].len, &last))) { free(out); out = 0; goto done; }
        if (i == np - 1) last = (size_t)-1;
        size_t k = 0;
        for (; k + 24 <= end; k += 24) {
            uint32_t v = (uint32_t)s[k / 8] | (uint32_t)s[k / 8 + 1] << 8 | (uint32_t)s[k / 8 + 2] << 16;
            if (last >= k && last < k + 24) v &= ~(1u << (last - k));
            fdg_small_put(&b, v, 24);
        }
        for (; k < end; k++) fdg_small_put(&b, k == last ? 0 : (uint32_t)(s[k >> 3] >> (k & 7) & 1), 1);
        free(parts[i].out);
        parts[i].out = 0;
    }
    if (b.nb) fdg_small_put(&b, 0, 8 - b.nb);
    fdg_small_be32(b.p + b.n, adler);
    b.n += 4;
    p = fdg_small_chunk(p, "IDAT", p + 8, b.n);
    p = fdg_small_chunk(p, "IEND", 0, 0);
    *len = (int64_t)(p - out);
done:
    if (parts) for (int i = 0; i < np; i++) free(parts[i].out);
    free(parts); free(d); free(cur); free(prev); free(tmp);
    return out;
}
