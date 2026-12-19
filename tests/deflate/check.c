// Tests of std/lib/deflate.c (tests/deflate.sh). Build with -Istd/lib, std/lib/deflate.c, std/inflate.c and -lz, or with -DNO_ZLIB.
//   check fuzz SECONDS SEED   random inputs at random levels, all at once and through fdg_df_scan with a moving window,
//                             as the PNG writer uses it; zlib and std/inflate.c must both give the input back
//   check sum                 the CRC-32 of the output for fixed inputs: the same on every system
//   check file LEVEL FILE...  for each file its size, its name, and the sizes of zlib and ours
// Inputs and tokens are malloc blocks of their exact size, so that ASan sees every byte too far.
#include "deflate.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifndef NO_ZLIB
#include <zlib.h>
#endif

void *fdg_inflate_new(int32_t format, int64_t limit);
void fdg_inflate_free(void *h);
int32_t fdg_inflate_all(void *h, const char *in, int64_t n, uint8_t *out, int64_t cap);
int64_t fdg_inflate_made(void *h);
int64_t fdg_inflate_used(void *h);

static uint64_t seed;
static uint32_t rnd(uint32_t n) {
    seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
    return (uint32_t)((seed * 0x2545F4914F6CDD1Dull >> 32) * n >> 32);
}
static size_t size_of(size_t max) { // small ones often
    size_t n = rnd(4) ? rnd(1u << (1 + rnd(12))) : rnd(1u << (1 + rnd(19)));
    return n < max ? n : max;
}
// n bytes of mixed content
static void make(uint8_t *b, size_t n) {
    static const char text[] = "the search of the window for what was there before, {\"id\": 12, \"name\": \"user\"}\n";
    size_t i = 0;
    while (i < n) {
        size_t k = 1 + size_of(n - i - 1);
        if (k > n - i) k = n - i;
        uint32_t kind = rnd(9), letters = 1 + rnd(rnd(2) ? 4 : 256), base = rnd(256), far = i ? 1 + rnd(i < 70000 ? (uint32_t)i : 70000) : 0;
        size_t at = rnd(60);
        for (size_t j = 0; j < k; j++, i++) switch (kind) {
            case 0: b[i] = (uint8_t)(base + rnd(letters)); break;
            case 1: b[i] = (uint8_t)base; break;
            case 2: case 3: b[i] = far ? b[i - far] : 0; break;
            case 4: b[i] = far && rnd(40) ? b[i - far] : (uint8_t)rnd(256); break;
            case 5: b[i] = (uint8_t)text[(at + j) % (sizeof text - 1)]; break;
            case 6: b[i] = i >= letters && rnd(100) ? b[i - letters] : (uint8_t)rnd(256); break;
            case 7: b[i] = (uint8_t)(j & 3 ? j >> 8 * (3 - (j & 3)) : base); break;
            default: b[i] = j % 7 < 4 ? (uint8_t)"abcd"[j % 7] : (uint8_t)rnd(letters);
        }
    }
}
static void fail(const char *what, uint64_t from, size_t n, int level) {
    printf("FAILED: %s, seed %llu, %zu bytes, level %d\n", what, (unsigned long long)from, n, level);
    exit(1);
}
static void same(const fdg_df_buf *o, const uint8_t *d, size_t n, uint64_t from, int level, const char *how) {
    uint8_t *in = malloc(o->n ? o->n : 1), *out = malloc(n + 1);
    memcpy(in, o->p, o->n);
    int r;
#ifndef NO_ZLIB
    z_stream z;
    memset(&z, 0, sizeof z);
    inflateInit2(&z, -15);
    z.next_in = in; z.avail_in = (unsigned)o->n; z.next_out = out; z.avail_out = (unsigned)n + 1;
    r = inflate(&z, Z_FINISH);
    if (r != Z_STREAM_END || z.total_out != n || z.avail_in || memcmp(out, d, n)) fail(how, from, n, level);
    inflateEnd(&z);
#endif
    memset(out, 0x5a, n);
    void *h = fdg_inflate_new(0, -1);
    r = fdg_inflate_all(h, (const char *)in, (int64_t)o->n, out, (int64_t)n);
    if (fdg_inflate_made(h) != (int64_t)n || fdg_inflate_used(h) != (int64_t)o->n || memcmp(out, d, n)) { printf("status %d\n", r); fail("std/inflate.c", from, n, level); }
    fdg_inflate_free(h);
    free(in);
    free(out);
}
// blocks of the caller: groups of any size, some joined, the last 32 KB kept before the next, sometimes forgotten
static void pieces(const uint8_t *d, size_t n, uint64_t from, int level) {
    fdg_df_buf o = { 0 };
    size_t group = 1 + size_of(150000), at = 0, back = 0, tokens = 0, cap = 0;
    uint8_t *w = malloc(32768 + group);
    uint32_t *tok = 0;
    fdg_df *m = fdg_df_new(level, rnd(2) ? n : 0);
    fdg_df_stats sum, s;
    fdg_df_codes c;
    memset(&sum, 0, sizeof sum);
    if (!m) exit(1);
    do {
        size_t k = n - at < group ? n - at : group, done = 0;
        memcpy(w + 32768, d + at, k);
        if (!rnd(6)) { fdg_df_reset(m); back = 0; memset(w, 0xee, 32768); }
        while (done < k) {
            size_t part = rnd(2) ? k - done : 1 + rnd((uint32_t)(k - done)), symbols = rnd(3) ? SIZE_MAX : 1 + rnd(5000), need = tokens + part / 2 + 4;
            if (need > cap) { uint32_t *t = malloc(need * 4); if (tokens) memcpy(t, tok, tokens * 4); free(tok); tok = t; cap = need; }
            size_t got = fdg_df_scan(m, w + 32768 + done, part, part, symbols, tok + tokens, &s);
            if (!got || got > part || s.bytes != got || tokens + s.tokens > need) fail("fdg_df_scan", from, n, level);
            fdg_df_add(&sum, &s);
            tokens += s.tokens;
            done += got;
        }
        at += k;
        if (at == n || !rnd(3)) {
            size_t was = o.n * 8 + (size_t)o.nb;
            uint64_t bits = fdg_df_cost(&sum, &c);
            fdg_df_block(&o, tok, tokens, &c, at == n);
            if (o.n * 8 + (size_t)o.nb - was != bits) fail("fdg_df_cost", from, n, level);
            tokens = 0;
            memset(&sum, 0, sizeof sum);
        }
        size_t keep = back + k < 32768 ? back + k : 32768;
        memmove(w + 32768 - keep, w + 32768 + k - keep, keep);
        memset(w, 0xee, 32768 - keep);
        back = keep;
    } while (at < n);
    fdg_df_align(&o);
    same(&o, d, n, from, level, "pieces");
    free(o.p); free(w); free(tok);
    fdg_df_free(m);
}
static int fuzz(double seconds, uint64_t start) {
    time_t end = time(0) + (time_t)seconds;
    uint64_t cases = 0, bytes = 0;
    for (; time(0) < end; cases++) {
        uint64_t from = seed = (start << 32) + cases * 2 + 1;
        size_t n = size_of(1 << 19);
        uint8_t *d = malloc(n ? n : 1);
        make(d, n);
        int level = rnd(3) ? 6 : (int)rnd(10);
        fdg_df_buf o = { 0 };
        fdg_df_all(&o, d, n, level);
        if (o.bad || o.nb || o.n > n + 5 * (n / 65535 + 1) + 5) fail("size", from, n, level);
        same(&o, d, n, from, level, "all");
        free(o.p);
        pieces(d, n, from, 1 + (int)rnd(9));
        bytes += n;
        free(d);
    }
    printf("%llu cases, %llu bytes, all given back\n", (unsigned long long)cases, (unsigned long long)bytes);
    return 0;
}
static int sum(void) {
    uint32_t c = ~0u;
    unsigned long t = 0;
    uint8_t *d = malloc(300000);
    for (int i = 0; i < 400; i++) {
        seed = 77 + (uint64_t)i * 2;
        size_t n = size_of(300000);
        make(d, n);
        fdg_df_buf o = { 0 };
        fdg_df_all(&o, d, n, i % 4 ? 6 : 1 + i / 4 % 9);
        for (size_t k = 0; k < o.n; k++) {
            c ^= o.p[k];
            for (int b = 0; b < 8; b++) c = c >> 1 ^ (c & 1 ? 0xEDB88320u : 0);
        }
        t += (unsigned long)o.n;
        free(o.p);
    }
    printf("%08lx %lu\n", (unsigned long)(uint32_t)~c, t);
    free(d);
    return 0;
}
static uint8_t *load(FILE *f, size_t *n) {
    size_t cap = 1 << 20, k;
    uint8_t *b = malloc(cap);
    *n = 0;
    while ((k = fread(b + *n, 1, cap - *n, f))) if ((*n += k) == cap) b = realloc(b, cap *= 2);
    return b;
}
int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "fuzz")) return fuzz(atof(argv[2]), strtoull(argv[3], 0, 10));
    if (argc == 2 && !strcmp(argv[1], "sum")) return sum();
    if (argc >= 3 && !strcmp(argv[1], "file")) {
        for (int i = 3; i < argc; i++) {
            FILE *f = fopen(argv[i], "rb");
            if (!f) return 1;
            size_t n;
            uint8_t *d = load(f, &n);
            fclose(f);
            unsigned long k = 6; // what zlib adds to deflate
#ifndef NO_ZLIB
            k = compressBound(n);
            uint8_t *u = malloc(k);
            compress2(u, &k, d, n, atoi(argv[2]));
            free(u);
#endif
            fdg_df_buf o = { 0 };
            fdg_df_all(&o, d, n, atoi(argv[2]));
            same(&o, d, n, 0, atoi(argv[2]), argv[i]);
            printf("%zu %s %lu %zu\n", n, argv[i], k - 6, o.n);
            free(d); free(o.p);
        }
        return 0;
    }
    fprintf(stderr, "check fuzz SECONDS SEED | sum | file LEVEL FILE...\n");
    return 2;
}
