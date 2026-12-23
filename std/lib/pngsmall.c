// PNG files at the smallest size, for image.encode_small (std/image.c): every row with the filter that leaves the
// smallest numbers, then the deflate of libdeflate at level 12 (vendor/libdeflate, MIT), on pieces of about 2 MB of
// rows, several at once. Each piece is a deflate stream of its own; they are joined into one bit by bit, without the
// bit that marks the last block in all but the last piece. That bit is found by the inflate of the system's zlib
// stopping at each block (Z_BLOCK, as zlib's example gzjoin does); without zlib the picture is one piece. A piece
// loses the matches into the piece before it, which costs little at 2 MB.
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
#include <sys/mman.h>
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

// Adler-32 of a followed by b, from those of each and the length of b (as zlib's adler32_combine)
static uint32_t fdg_small_adler2(uint32_t a, uint32_t b, size_t nb) {
    const uint32_t M = 65521;
    uint32_t r = (uint32_t)(nb % M), s1 = a & 0xffff, s2 = (uint32_t)(((uint64_t)r * s1) % M);
    uint32_t t1 = s1 + (b & 0xffff) + M - 1, t2 = (a >> 16) + (b >> 16) + M - r + s2;
    t1 %= M; t1 %= M; t2 %= M; t2 %= M;
    return t1 | (t2 << 16);
}

// The work of encode_small: the rows of the picture in pieces of about 2 MB once filtered, the same pieces whatever
// the number of threads (so the file is too). Each thread takes the next piece, filters its rows, notes their
// Adler-32 and compresses them with its own compressor (about 4.3 MB of state at level 12). The calling thread joins
// the pieces in order into the file as they come, and frees each: the filtered picture is never whole, and a
// piece waits only for those before it.
typedef struct {
    const uint8_t *px; int w, h, opaque;
    size_t bpp, row, rows;        // bytes a pixel and a row (without the filter byte), rows a piece
    int n;                        // pieces
    int next;                     // the next piece to take
    int joined;                   // pieces joined into the file
    // a piece stays in the buffer of its thread until it is joined (memory given back to malloc in pieces of a few
    // MB is not given back to the system)
    struct { const uint8_t *out; size_t len, in; uint32_t adler; int done; } *p;
#ifndef _WIN32
    pthread_mutex_t mu;
    pthread_cond_t cv;
#endif
} fdg_small_job;

static void fdg_small_rgb(const fdg_small_job *j, int y, uint8_t *to) {
    const uint8_t *x = j->px + (size_t)j->w * 4 * (size_t)y;
    if (j->opaque) for (int i = 0; i < j->w; i++) memcpy(to + i * 3, x + i * 4, 3);
    else memcpy(to, x, j->row);
}

// Memory of a thread's tools straight from the system and back to it when the thread ends: malloc keeps blocks of a
// few MB for later (macOS), and they would still count when the file is copied into the program's array.
static void *fdg_small_get(size_t n) {
#ifndef _WIN32
    size_t *p = mmap(0, n + 16, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    if (p == MAP_FAILED) return 0;
    p[0] = n + 16;
    return (char *)p + 16;
#else
    return malloc(n);
#endif
}
static void fdg_small_put_back(void *q) {
    if (!q) return;
#ifndef _WIN32
    size_t *p = (size_t *)((char *)q - 16);
    munmap(p, p[0]);
#else
    free(q);
#endif
}

// what a thread needs for its pieces: a compressor, the filtered rows and their deflate
typedef struct {
    struct libdeflate_compressor *c;
    uint8_t *d, *cur, *prev, *tmp, *buf;
    size_t cap;
} fdg_small_tools;
static int fdg_small_tools_new(fdg_small_tools *t, const fdg_small_job *j) {
    size_t row = j->row, most = (row + 1) * j->rows;
    struct libdeflate_options o;
    memset(&o, 0, sizeof o);
    o.sizeof_options = sizeof o;
    o.malloc_func = fdg_small_get;
    o.free_func = fdg_small_put_back;
    t->c = libdeflate_alloc_compressor_ex(12, &o);
    t->cap = t->c ? libdeflate_deflate_compress_bound(t->c, most) : 0;
    t->d = fdg_small_get(most); t->cur = fdg_small_get(row); t->prev = fdg_small_get(row);
    t->tmp = fdg_small_get(row * 5); t->buf = fdg_small_get(t->cap ? t->cap : 1);
    return t->c && t->d && t->cur && t->prev && t->tmp && t->buf;
}
static void fdg_small_tools_free(fdg_small_tools *t) {
    if (t->c) libdeflate_free_compressor(t->c);
    fdg_small_put_back(t->d); fdg_small_put_back(t->cur); fdg_small_put_back(t->prev);
    fdg_small_put_back(t->tmp); fdg_small_put_back(t->buf);
}

// piece k into t->buf, and its record into the job (out is 0 when it could not be made); with wait, until it is
// joined into the file, after which t->buf may hold the next piece
static void fdg_small_piece(fdg_small_job *j, int k, fdg_small_tools *t, int ready, int wait) {
    size_t row = j->row, bpp = j->bpp, len = 0, n = 0;
    uint32_t adler = 1;
    if (ready) {
        int y0 = (int)((size_t)k * j->rows);
        int y1 = (size_t)(k + 1) * j->rows < (size_t)j->h ? (int)((size_t)(k + 1) * j->rows) : j->h;
        uint8_t *cur = t->cur, *prev = t->prev;
        if (y0 > 0) fdg_small_rgb(j, y0 - 1, prev); else memset(prev, 0, row);
        for (int y = y0; y < y1; y++) {
            fdg_small_rgb(j, y, cur);
            int best = 0;
            uint64_t bestc = UINT64_MAX;
            for (int f = 0; f < 5; f++) {
                uint64_t sum = fdg_small_filter(f, cur, prev, row, bpp, t->tmp + row * (size_t)f);
                if (sum < bestc) { bestc = sum; best = f; }
            }
            uint8_t *r = t->d + (row + 1) * (size_t)(y - y0);
            r[0] = (uint8_t)best;
            memcpy(r + 1, t->tmp + row * (size_t)best, row);
            uint8_t *x = prev; prev = cur; cur = x;
        }
        n = (row + 1) * (size_t)(y1 - y0);
        len = libdeflate_deflate_compress(t->c, t->d, n, t->buf, t->cap);
        adler = libdeflate_adler32(1, t->d, n);
    }
#ifndef _WIN32
    pthread_mutex_lock(&j->mu);
#endif
    j->p[k].out = len ? t->buf : 0;
    j->p[k].len = len;
    j->p[k].in = n;
    j->p[k].adler = adler;
    j->p[k].done = 1;
#ifndef _WIN32
    pthread_cond_broadcast(&j->cv);
    while (wait && j->joined <= k) pthread_cond_wait(&j->cv, &j->mu);
    pthread_mutex_unlock(&j->mu);
#endif
}

static void *fdg_small_work(void *a) {
    fdg_small_job *j = a;
    fdg_small_tools t;
    int ready = fdg_small_tools_new(&t, j);
    for (;;) {
        int k = __atomic_fetch_add(&j->next, 1, __ATOMIC_RELAXED);
        if (k >= j->n) break;
        fdg_small_piece(j, k, &t, ready, 1);
    }
    fdg_small_tools_free(&t);
    return 0;
}

// piece s of n bytes into the stream b; the bit that marks its last block is cleared unless it is the last piece
static int fdg_small_join(fdg_small_bits *b, const uint8_t *s, size_t n, int final) {
    // the last piece as it is (its padding ends the stream), when it starts at a byte
    if (final && b->nb == 0) { memcpy(b->p + b->n, s, n); b->n += n; return 1; }
    size_t last = (size_t)-1, end = n * 8;
    if (!(end = fdg_small_ends(s, n, &last))) return 0;
    if (final) last = (size_t)-1;
    size_t k = 0;
    for (; k + 24 <= end; k += 24) {
        uint32_t v = (uint32_t)s[k / 8] | (uint32_t)s[k / 8 + 1] << 8 | (uint32_t)s[k / 8 + 2] << 16;
        if (last >= k && last < k + 24) v &= ~(1u << (last - k));
        fdg_small_put(b, v, 24);
    }
    for (; k < end; k++) fdg_small_put(b, k == last ? 0 : (uint32_t)(s[k >> 3] >> (k & 7) & 1), 1);
    return 1;
}

/* The bytes of a PNG file of w x h RGBA pixels at the smallest size (malloc'd, *len of them), or NULL. */
unsigned char *fdg_png_encode_small(const unsigned char *px, int w, int h, int64_t *len) {
    if (w <= 0 || h <= 0) return 0;
    fdg_small_job j;
    memset(&j, 0, sizeof j);
    j.px = px; j.w = w; j.h = h; j.opaque = 1;
    for (size_t i = 0, n = (size_t)w * (size_t)h; i < n && j.opaque; i++) j.opaque = px[i * 4 + 3] == 255;
    j.bpp = j.opaque ? 3 : 4;
    j.row = (size_t)w * j.bpp;
    size_t size = (j.row + 1) * (size_t)h;
    // pieces of 2 MB of filtered rows; without zlib, which finds where each piece's last block starts, one piece
    j.rows = fdg_small_zlib() ? ((size_t)2 << 20) / (j.row + 1) : (size_t)h;
    if (j.rows < 1) j.rows = 1;
    if (j.rows > (size_t)h) j.rows = (size_t)h;
    j.n = (int)(((size_t)h + j.rows - 1) / j.rows);
    j.p = calloc((size_t)j.n, sizeof *j.p);
    // the file: room for the most deflate can make; only the pages written take memory
    struct libdeflate_compressor *c0 = libdeflate_alloc_compressor(12);
    size_t room = c0 ? libdeflate_deflate_compress_bound(c0, size) + (size_t)j.n * 8 : 0;
    if (c0) libdeflate_free_compressor(c0);
    uint8_t *out = room ? malloc(8 + 25 + 12 + 2 + room + 4 + 12) : 0;
    if (!j.p || !out) { free(j.p); free(out); return 0; }
    // threads: FLEDGE_THREADS of them, or as many as processors with their memory (about 9 MB each) no more than a
    // fifth of the picture's pixels, and at least 3: on the photo of bench/modules/image 107 MB and 0.79 s (two
    // threads 103 MB and 1.5 s; Rust's image crate at Best 126 MB and 1.7 s, with load 14 on 23 December)
    int threads = 1;
#ifndef _WIN32
    long cpus = sysconf(_SC_NPROCESSORS_ONLN);
    const char *th = getenv("FLEDGE_THREADS");
    size_t most = (size_t)w * (size_t)h * 4 / ((size_t)42 << 20);
    if (most < 3) most = 3;
    threads = (int)((size_t)cpus < most ? (size_t)cpus : most);
    if (th && atoi(th) > 0) threads = atoi(th);
    if (threads > j.n) threads = j.n;
    if (threads > 64) threads = 64;
    if (threads < 1) threads = 1;
    pthread_mutex_init(&j.mu, 0);
    pthread_cond_init(&j.cv, 0);
    pthread_t t[64];
    int made = 0;
    for (; made < threads; made++) if (pthread_create(&t[made], 0, fdg_small_work, &j) != 0) break;
#else
    int made = 0;
#endif
    // without threads this one makes each piece just before it joins it
    fdg_small_tools alone;
    memset(&alone, 0, sizeof alone);
    int ready = made || fdg_small_tools_new(&alone, &j);
    static const uint8_t sig[8] = { 137, 'P', 'N', 'G', 13, 10, 26, 10 };
    memcpy(out, sig, 8);
    uint8_t ihdr[13] = { 0, 0, 0, 0, 0, 0, 0, 0, 8, j.opaque ? 2 : 6, 0, 0, 0 };
    fdg_small_be32(ihdr, (uint32_t)w);
    fdg_small_be32(ihdr + 4, (uint32_t)h);
    uint8_t *p = fdg_small_chunk(out + 8, "IHDR", ihdr, 13);
    // IDAT: the zlib header, the pieces, Adler-32
    fdg_small_bits b = { p + 8, 0, 0, 0 };
    b.p[b.n++] = 0x78; b.p[b.n++] = 0xDA;
    uint32_t adler = 1;
    int ok = 1;
    for (int k = 0; k < j.n; k++) {
        if (!made) fdg_small_piece(&j, k, &alone, ready, 0);
#ifndef _WIN32
        pthread_mutex_lock(&j.mu);
        while (!j.p[k].done) pthread_cond_wait(&j.cv, &j.mu);
        pthread_mutex_unlock(&j.mu);
#endif
        ok = ok && j.p[k].out && fdg_small_join(&b, j.p[k].out, j.p[k].len, k == j.n - 1);
        adler = fdg_small_adler2(adler, j.p[k].adler, j.p[k].in);
#ifndef _WIN32
        pthread_mutex_lock(&j.mu);
        j.joined = k + 1;
        pthread_cond_broadcast(&j.cv);
        pthread_mutex_unlock(&j.mu);
#endif
    }
    fdg_small_tools_free(&alone);
#ifndef _WIN32
    for (int i = 0; i < made; i++) pthread_join(t[i], 0);
    pthread_mutex_destroy(&j.mu);
    pthread_cond_destroy(&j.cv);
#endif
    free(j.p);
    if (!ok) { free(out); return 0; }
    if (b.nb) fdg_small_put(&b, 0, 8 - b.nb);
    fdg_small_be32(b.p + b.n, adler);
    b.n += 4;
    p = fdg_small_chunk(p, "IDAT", p + 8, b.n);
    p = fdg_small_chunk(p, "IEND", 0, 0);
    *len = (int64_t)(p - out);
    return out;
}
