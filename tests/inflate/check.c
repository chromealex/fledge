// Tests of std/inflate.c (tests/inflate.sh). Build with -DINFLATE_C='"std/inflate.c"', -lz except with -DNO_ZLIB, and
// -DFI_PORTABLE for the code without vector instructions.
//   check cases FILE           the hand-made streams of cases.txt, all at once and in tiny pieces
//   check sums                 the checksums against zlib's
//   check fuzz SECONDS SEED    random, mutated and synthetic streams against zlib, all at once and streaming
//   check corpus DIR N SEED    writes N such streams for the reference decoder: DIR/k.FORMAT, and DIR/k.out when zlib
//                              takes it
//   check speed FILE...        times against zlib: each whole file, and cut into many small inputs
// Inputs and outputs end where a page without access begins, at every alignment; with ASan they are malloc blocks of
// their exact size.
#include INFLATE_C
// the runtime's room for a text (src/runtime.c), which fdg_inflate_text fills; not used here
char *tn_module_room(int64_t n) { char *p = malloc((size_t)n + 1); if (p) p[n] = 0; return p; }
void tn_module_room_end(char *p, int64_t k) { p[k] = 0; }
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <time.h>
#ifndef NO_ZLIB
#include <zlib.h>
#endif
#ifndef _WIN32
#include <sys/mman.h>
#endif

#if defined(__SANITIZE_ADDRESS__)
#define ASAN 1
#elif defined(__has_feature)
#if __has_feature(address_sanitizer)
#define ASAN 1
#endif
#endif

// n bytes that end where memory without access begins: place k of 5. Until the next call for the same place.
enum { ROOM = 100 << 20 };
static uint8_t *place(int k, size_t n) {
#if defined(_WIN32) || defined(ASAN)
    static uint8_t *p[5];
    free(p[k]);
    return p[k] = malloc(n ? n : 1);
#else
    static uint8_t *end[5];
    if (!end[k]) {
        uint8_t *p = mmap(0, ROOM + 65536, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
        if (p == MAP_FAILED || mprotect(p + ROOM, 65536, PROT_NONE)) abort();
        end[k] = p + ROOM;
    }
    if (n > ROOM) abort();
    return end[k] - n;
#endif
}

static int hexv(int c) {
    return c <= '9' ? c - '0' : c - 'a' + 10;
}
static size_t hex(const char *s, uint8_t *b) {
    size_t n = 0;
    if (*s == '-') return 0;
    for (; s[0] && s[1]; s += 2) b[n++] = hexv(s[0]) * 16 + hexv(s[1]);
    return n;
}
static int run_cases(const char *name) {
    static char line[300000];
    static uint8_t in[70000], want[70000];
    FILE *f = fopen(name, "r");
    if (!f) return 1;
    int bad = 0, n = 0;
    while (fgets(line, sizeof line, f)) {
        if (*line == '#') continue;
        line[strcspn(line, "\n")] = 0;
        char *a = strchr(line, '|') + 1, *w = strchr(a, '|');
        *w++ = 0;
        char *nm = strchr(w, '|');
        *nm++ = 0;
        int fmt = atoi(line);
        size_t k = hex(a, in), l = 0;
        int ok = !strncmp(w, "ok ", 3);
        if (ok) l = hex(w + 3, want);
        n++;
        for (int mode = 0; mode < 40; mode++) {
            uint8_t *i2 = malloc(k ? k : 1), out[1000];
            memcpy(i2, in, k);
            void *h = fdg_inflate_new(fmt, 0);
            int r;
            size_t got = 0, at = 0;
            if (mode == 0) {
                uint8_t *o = malloc(l ? l : 1);
                r = fdg_inflate_all(h, (char *)i2, k, o, l);
                got = fdg_inflate_made(h);
                if (ok && memcmp(o, want, l)) got = ~0u;
                if (!ok && r == FI_OUT) r = fdg_inflate_all(h, (char *)i2, k, memcpy(out, o, 0), 1000);
                free(o);
            } else {
                int ci = mode < 20 ? 1 : mode - 18, co = mode < 20 ? mode : mode % 3 + 1;
                uint8_t o[64];
                for (;;) {
                    size_t m = k - at < (size_t)ci ? k - at : (size_t)ci;
                    size_t u = fdg_inflate_used(h);
                    int64_t g = fdg_inflate_step(h, (char *)i2 + at, m, 0, o, co, at + m == k);
                    if (ok && (got + g > l || memcmp(want + got, o, g))) got = 1u << 30;
                    got += g;
                    at += fdg_inflate_used(h) - u;
                    r = fdg_inflate_status(h);
                    if (r > 2 || (r == 2 && at == k)) break;
                }
            }
            if (ok ? (r != FI_END || got != l) : strcmp(fdg_inflate_what(r), w)) {
                printf("FAIL %s (mode %d): %d %s, %zu bytes\n", nm, mode, r, fdg_inflate_what(r), got);
                bad = 1;
                break;
            }
            fdg_inflate_free(h);
            free(i2);
        }
    }
    printf("%d cases\n", n);
    return bad;
}

#ifndef NO_ZLIB
static uint64_t rs;
static uint32_t rnd(void) {
    rs ^= rs << 13;
    rs ^= rs >> 7;
    rs ^= rs << 17;
    return (uint32_t)(rs * 0x2545F4914F6CDD1DULL >> 32);
}
#define R(n) (rnd() % (uint32_t)(n))
static long cases, okc, bad;
static long hist[32];
// zlib as zip.decompress uses it. Returns 0 ok, 1 error
static int ref1(const uint8_t *in, size_t n, int fmt, uint8_t **po, size_t *pl, size_t *used, size_t max, size_t cap) {
    int wb = fmt == 0 ? -15 : fmt == 1 ? 15 : fmt == 2 ? 31 : 47;
    z_stream z = {0};
    if (inflateInit2(&z, wb) != 0) abort();
    size_t l = 0;
    uint8_t *o = malloc(cap);
    z.next_in = (void *)in;
    z.avail_in = n;
    int res = 1;
    for (;;) {
        if (cap == l) {
            cap *= 2;
            o = realloc(o, cap);
        }
        z.next_out = o + l;
        z.avail_out = cap - l;
        int r = inflate(&z, Z_NO_FLUSH);
        l = cap - z.avail_out;
        if (l > max) {
            res = 2;
            break;
        }
        if (r == Z_STREAM_END) {
            if (!z.avail_in || !fmt) {
                res = 0;
                break;
            }
            const uint8_t *ni = z.next_in;
            unsigned a = z.avail_in;
            inflateEnd(&z);
            memset(&z, 0, sizeof z);
            inflateInit2(&z, wb);
            z.next_in = (void *)ni;
            z.avail_in = a;
            continue;
        }
        if (r == Z_BUF_ERROR && !z.avail_in && z.avail_out) break;
        if (r != Z_OK && r != Z_BUF_ERROR) break;
    }
    *used = n - z.avail_in;
    inflateEnd(&z);
    *po = o;
    *pl = l;
    return res;
}
// Apple's zlib 1.2.12 takes distances that reach before the start of the data when the output comes in pieces, so it
// is asked again with all the room at once
static int ref(const uint8_t *in, size_t n, int fmt, uint8_t **po, size_t *pl, size_t *used, size_t max) {
    int r = ref1(in, n, fmt, po, pl, used, max, n * 4 + 64);
    if (r == 0 && *pl >= n * 4 + 64) {
        size_t c = *pl + 300;
        free(*po);
        r = ref1(in, n, fmt, po, pl, used, max, c);
    }
    return r;
}
static const uint8_t *now_in; // the stream of this case, for stopped()
static size_t now_n;
static int now_fmt;
static const char *now_at = "start";
static char now_what[300]; // what zlib and std/inflate.c said
// the name of a saved stream, and the whole of it in hex when it is short
static void show(const char *f, const uint8_t *in, size_t n) {
    printf("  saved as %s", f);
    if (n <= 1500) {
        printf(": ");
        for (size_t i = 0; i < n; i++) printf("%02x", in[i]);
    }
    puts("");
    fflush(stdout);
}
// The checker stops here by a signal or a call of zlib that fails: says where and keeps the stream.
static void stopped(int sig) {
    signal(sig, SIG_DFL);
    printf("STOPPED by signal %d in: %s, case=%ld fmt=%d n=%zu\n", sig, now_at, cases, now_fmt, now_n);
    fflush(stdout);
    FILE *p = now_in ? fopen("crash-stopped.bin", "wb") : 0;
    if (p) {
        fwrite(now_in, 1, now_n, p);
        fclose(p);
        show("crash-stopped.bin", now_in, now_n);
    }
    raise(sig);
}
static void save(const uint8_t *in, size_t n, int fmt, const char *why) {
    char f[200];
    snprintf(f, 200, "crash-%s-%d-%ld.bin", why, fmt, cases);
    FILE *p = fopen(f, "wb");
    fwrite(in, 1, n, p);
    fclose(p);
    printf("MISMATCH %s fmt=%d n=%zu case=%ld: %s\n", why, fmt, n, cases, now_what);
    show(f, in, n);
    if (++bad > 20) exit(1);
}
static const char *corpus; // the folder for `check corpus`

static void check(const uint8_t *src, size_t n, int fmt) {
    uint8_t *in = place(0, n), *zo;
    if (n) memcpy(in, src, n);
    size_t zl, zu;
    now_in = in; now_n = n; now_fmt = fmt; now_at = "zlib's inflate";
    int zr = ref(in, n, fmt, &zo, &zl, &zu, corpus ? 300000 : 64u << 20);
    if (zr == 2) {
        free(zo);
        return;
    }
    if (zr == 0 && fmt == 0 && zu < n && corpus) zr = 1; // the reference decoder wants nothing after the end
    cases++;
    if (!zr) okc++;
    if (corpus) {
        char f[600];
        snprintf(f, sizeof f, "%s/%ld.%d", corpus, cases, fmt);
        FILE *p = fopen(f, "wb");
        fwrite(in, 1, n, p);
        fclose(p);
        if (!zr) {
            snprintf(f, sizeof f, "%s/%ld.out", corpus, cases);
            p = fopen(f, "wb");
            fwrite(zo, 1, zl, p);
            fclose(p);
        }
        free(zo);
        return;
    }
    // all at once, with room that grows
    now_at = "fdg_inflate_all";
    int64_t cap = R(3) ? fdg_inflate_guess((char *)in, n) : R(400);
    if (cap > 80 << 20) cap = 80 << 20;
    int k = 1, r;
    uint8_t *o = place(k, cap);
    void *h = fdg_inflate_new(fmt, 0);
    while ((r = fdg_inflate_all(h, (char *)in, n, o, cap)) == FI_OUT) {
        cap += 1 + R(cap + 100);
        uint8_t *q = place(3 - k, cap);
        memcpy(q, o, fdg_inflate_made(h));
        o = q;
        k = 3 - k;
    }
    size_t l = fdg_inflate_made(h);
    hist[r]++;
    snprintf(now_what, sizeof now_what, "zlib %s, %zu bytes out of %zu; ours status %d, %zu out of %zu", zr ? "refuses" : "takes", zl, zu, r, l, (size_t)fdg_inflate_used(h));
    if ((r == FI_END) != (zr == 0))
        save(in, n, fmt, "oneshot-status");
    else if (!zr && (l != zl || memcmp(o, zo, l)))
        save(in, n, fmt, "oneshot-bytes");
    else if (!zr && (size_t)fdg_inflate_used(h) != zu)
        save(in, n, fmt, "oneshot-used");
    fdg_inflate_free(h);
    if (!zr && zl > 1 && !R(8)) { // a limit below the size, and one of exactly the size
        for (int exact = 0; exact < 2; exact++) {
            h = fdg_inflate_new(fmt, exact ? zl : zl - 1 - (R(2) ? 0 : R(zl - 1)));
            int a = fdg_inflate_all(h, (char *)in, n, place(1, zl), zl);
            if (a != (exact ? FI_END : FI_LIMIT)) save(in, n, fmt, "limit");
            fdg_inflate_free(h);
        }
    }
    // streaming, with pieces of input and output of any size
    now_at = "fdg_inflate_step";
    size_t ci = R(4) == 0 ? 1 : 1 + R(R(2) ? 20 : 70000), co = R(4) == 0 ? 1 : 1 + R(R(2) ? 300 : 200000);
    if ((ci < 8 || co < 8) && (n > 200000 || zl > 200000)) ci = co = 5000;
    int vary = R(2), st, same = 1, spin = 0;
    h = fdg_inflate_new(fmt, 0);
    size_t at = 0, got = 0;
    for (;;) {
        size_t m = vary ? 1 + R(ci) : ci, room = vary ? 1 + R(co) : co;
        if (m > n - at) m = n - at;
        uint8_t *c = place(3, m), *w = place(4, room);
        if (m) memcpy(c, in + at, m);
        size_t before = fdg_inflate_used(h);
        int64_t g = fdg_inflate_step(h, (char *)c, m, 0, w, room, at + m == n);
        if (g < 0 || (size_t)g > room) save(in, n, fmt, "stream-range");
        if (!zr && (got + g > zl || memcmp(zo + got, w, g))) same = 0;
        got += g;
        size_t took = fdg_inflate_used(h) - before;
        at += took;
        st = fdg_inflate_status(h);
        if (st > FI_END || !same || (st == FI_END && (at == n || !fmt))) break;
        spin = g || took ? 0 : spin + 1;
        if (spin > 3) {
            save(in, n, fmt, "stream-stuck");
            break;
        }
    }
    size_t k0 = strlen(now_what);
    snprintf(now_what + k0, sizeof now_what - k0, "; in pieces of %zu into %zu: status %d, %zu out of %zu%s", ci, co, st, got, (size_t)fdg_inflate_used(h), same ? "" : ", other bytes");
    if ((st == FI_END) != (zr == 0) || !same || (zr ? st != r : got != zl || (size_t)fdg_inflate_used(h) != zu))
        save(in, n, fmt, "stream");
    fdg_inflate_free(h);
    free(zo);
    now_in = 0;
}
static size_t text(uint8_t *b, size_t n) {
    int kind = R(7);
    static const char *w[] = {"the ", "GET /api/items", " HTTP/1.1\" 200 ", "{\"id\":", "fn main() {\n",
                              "\t",   "0000",           "let x = "};
    size_t i = 0;
    int d = 1 + R(40);
    while (i < n) {
        switch (kind) {
        case 0:
            b[i++] = rnd();
            break;
        case 1:
            b[i++] = 0;
            break;
        case 2:
            b[i] = i < (size_t)d ? rnd() : b[i - d];
            i++;
            break;
        case 3: {
            const char *s = w[R(8)];
            while (*s && i < n) b[i++] = *s++;
            break;
        }
        case 4:
            b[i++] = 'a' + (R(4) & R(4));
            break;
        case 5:
            if (i > 300 && R(3)) {
                size_t q = 1 + R(i < 32768 ? i : 32768), l = 3 + R(256);
                while (l-- && i < n) {
                    b[i] = b[i - q];
                    i++;
                }
            } else
                b[i++] = rnd();
            break;
        default: {
            int z = __builtin_clz(rnd() | 1);
            b[i++] = z * 7 + (z > 3 ? R(1 << (z > 7 ? 7 : z)) : 0);
        }
        }
    }
    return n;
}
// zlib before 1.2.12 (Ubuntu 22.04 has 1.2.11) can read outside its memory after deflateParams has changed the level
// from or to 0.
static int old_zlib(void) {
    int a = 0, b = 0, c = 0;
    sscanf(zlibVersion(), "%d.%d.%d", &a, &b, &c);
    return a * 10000 + b * 100 + c < 10212;
}
static size_t pack(uint8_t *out, size_t cap, const uint8_t *in, size_t n, int fmt) {
    now_at = "zlib's deflate";
    int wb = 9 + R(7);
    wb = fmt == 0 ? -wb : fmt == 1 ? wb : wb + 16;
    z_stream z = {0};
    int strat = R(5);
    int level = R(10);
    if (deflateInit2(&z, level, 8, wb, 1 + R(9), strat) != 0) {
        memset(&z, 0, sizeof z);
        level = 6;
        if (deflateInit2(&z, 6, 8, fmt == 0 ? -15 : fmt == 1 ? 15 : 31, 8, 0)) abort();
    }
    gz_header gh = {0};
    uint8_t ex[70];
    if (fmt == 2 && !R(3)) {
        memset(ex, 7, 70);
        gh.extra = R(2) ? ex : 0;
        gh.extra_len = R(70);
        gh.name = R(2) ? (Bytef *)"name.txt" : 0;
        gh.comment = R(2) ? (Bytef *)"hello" : 0;
        gh.hcrc = R(2);
        deflateSetHeader(&z, &gh);
    }
    z.next_in = (void *)in;
    z.next_out = out;
    z.avail_out = cap;
    size_t left = n;
    while (left) {
        size_t k = R(3) ? left : 1 + R(left);
        z.avail_in = k;
        deflate(&z, R(4) ? 0 : 1 + R(3));
        left -= k - z.avail_in;
        if (!R(6)) {
            int to = R(10), s = R(5);
            if (old_zlib() && (!level != !to)) continue;
            deflateParams(&z, to, s);
            level = to;
        }
    }
    z.avail_in = 0;
    int r = deflate(&z, Z_FINISH);
    if (r != Z_STREAM_END) {
        printf("zlib's deflate returns %d (%s), %lu bytes in, %lu out\n", r, z.msg ? z.msg : "", z.total_in, z.total_out);
        abort();
    }
    size_t made = z.total_out;
    deflateEnd(&z);
    now_at = "making a stream";
    return made;
}
// ---- deflate written bit by bit, with odd but also wrong codes
static uint8_t *wb;
static size_t wn;
static void put(uint32_t v, int k) {
    for (int i = 0; i < k; i++, wn++)
        if (v >> i & 1) wb[wn >> 3] |= 1 << (wn & 7);
}
static void huff(const uint8_t *l, int n, uint16_t *c) {
    int code = 0;
    for (int k = 1; k < 16; k++) {
        for (int i = 0; i < n; i++)
            if (l[i] == k) {
                int r = 0;
                for (int j = 0; j < k; j++) r |= (code >> j & 1) << (k - 1 - j);
                c[i] = r;
                code++;
            }
        code <<= 1;
    }
}
static void lens(uint8_t *l, int n, int max) { // random complete code by splitting leaves
    int q[320], m = 1;
    q[0] = 0;
    int want = 2 + R(n - 1);
    while (m < want) {
        int i = R(m);
        if (R(3) == 0)
            for (int j = 0; j < 8; j++) {
                int t = R(m);
                if (q[t] > q[i] && q[t] < max) i = t;
            }
        if (q[i] >= max) {
            if (!R(50)) break;
            continue;
        }
        q[i]++;
        q[m++] = q[i];
    }
    memset(l, 0, n);
    for (int i = 0; i < m; i++) {
        int p = R(n);
        while (l[p]) p = (p + 1) % n;
        l[p] = q[i];
    }
}
static size_t synth(uint8_t *b, size_t cap) {
    memset(b, 0, cap);
    wb = b;
    wn = 0;
    int blocks = 1 + R(4);
    long made = 0;
    for (int k = 0; k < blocks; k++) {
        put(k == blocks - 1, 1);
        int ty = R(8);
        if (ty == 0) {
            put(0, 2);
            wn = (wn + 7) & ~(size_t)7;
            int n = R(50);
            put(n, 16);
            put(~n & 0xffff, 16);
            while (n--) put(rnd(), 8), made++;
            continue;
        }
        uint8_t l[320];
        uint16_t c[288] = {0}, dc[32] = {0};
        int nl = 288, nd = 32;
        if (ty < 3) {
            put(1, 2);
            for (int i = 0; i < 288; i++) l[i] = i < 144 ? 8 : i < 256 ? 9 : i < 280 ? 7 : 8;
            memset(l + 288, 5, 32);
        } else {
            put(2, 2);
            nl = 257 + R(30);
            nd = 1 + R(30);
            lens(l, nl, 15);
            if (!l[256]) {
                int i = 0;
                while (!l[i]) i++;
                l[256] = l[i];
                l[i] = 0;
            }
            if (nd == 1 || !R(6)) {
                memset(l + nl, 0, nd);
                if (R(3)) l[nl + R(nd)] = 1;
            } else
                lens(l + nl, nd, 15);
            if (!R(12)) l[R(nl + nd)] = R(16); // often wrong
            put(nl - 257, 5);
            put(nd - 1, 5);
            uint8_t cl[19];
            uint16_t cc[19] = {0};
            for (int i = 0; i < 19; i++) cl[i] = i < 13 ? 4 : 5;
            for (int i = 0; i < 19; i++) cl[i] = i < 13 ? 4 : 5;
            huff(cl, 19, cc);
            put(15, 4);
            for (int i = 0; i < 19; i++) put(cl[fi_order[i]], 3);
            for (int i = 0; i < nl + nd;) {
                int run = 1;
                while (i + run < nl + nd && l[i + run] == l[i]) run++;
                if (!l[i] && run >= 11 && R(4)) {
                    if (run > 138) run = 138;
                    put(cc[18], cl[18]);
                    put(run - 11, 7);
                    i += run;
                } else if (!l[i] && run >= 3 && R(4)) {
                    if (run > 10) run = 10;
                    put(cc[17], cl[17]);
                    put(run - 3, 3);
                    i += run;
                } else if (i && l[i] == l[i - 1] && run >= 3 && R(4)) {
                    if (run > 6) run = 6;
                    put(cc[16], cl[16]);
                    put(run - 3, 2);
                    i += run;
                } else {
                    put(cc[l[i]], cl[l[i]]);
                    i++;
                }
            }
        }
        uint8_t ll[288] = {0}, dl[32] = {0};
        memcpy(ll, l, nl);
        memcpy(dl, l + nl, nd);
        huff(ll, 288, c);
        huff(dl, 32, dc);
        int n = R(R(2) ? 20 : 3000);
        for (int i = 0; i < n; i++) {
            int s = R(nl);
            if (s == 256 || !ll[s]) continue;
            if (s < 256) {
                put(c[s], ll[s]);
                made++;
                continue;
            }
            if (s > 285 && R(40)) continue;
            int x = s < 286 ? fi_lextra[s - 257] : 0, xv = rnd() & ((1 << x) - 1);
            int len = s < 286 ? fi_lbase[s - 257] + xv : 0;
            int d = R(nd), t = 0;
            while (!dl[d] && t++ < 40) d = R(nd);
            if (!dl[d] && R(30)) continue;
            int dx = d < 4 || d > 29 ? 0 : d / 2 - 1;
            uint32_t dv = rnd() & ((1u << dx) - 1);
            long dist = d < 30 ? fi_dbase[d] + dv : 0;
            if ((d > 29 || dist > made) && R(200)) continue;
            put(c[s], ll[s]);
            put(xv, x);
            put(dc[d], dl[d]);
            put(dv, dx);
            made += len;
        }
        put(c[256], ll[256]);
    }
    return (wn + 7) / 8;
}
static size_t mutate(uint8_t *b, size_t n, size_t cap) {
    int k = 1 + R(4);
    while (k-- && n) {
        switch (R(6)) {
        case 0:
        case 1:
            b[R(n)] ^= 1 << R(8);
            break;
        case 2:
            b[R(n < 40 ? n : 40)] = rnd();
            break;
        case 3:
            n = R(n);
            break;
        case 4:
            if (n < cap) {
                size_t p = R(n);
                memmove(b + p + 1, b + p, n - p);
                b[p] = rnd();
                n++;
            }
            break;
        case 5: {
            size_t p = R(n);
            memmove(b + p, b + p + 1, n - p - 1);
            n--;
        }
        }
    }
    return n;
}
static int run_fuzz(double secs, long most, const char *seed) {
    printf("seed %s, zlib %s (built for %s), compiler %s\n", seed, zlibVersion(), ZLIB_VERSION, __VERSION__);
    fflush(stdout);
#ifndef ASAN
    signal(SIGSEGV, stopped);
#ifdef SIGBUS
    signal(SIGBUS, stopped);
#endif
    signal(SIGILL, stopped);
    signal(SIGFPE, stopped);
#endif
    signal(SIGABRT, stopped);
    rs = strtoull(seed, 0, 10) * 0x9E3779B97F4A7C15ULL | 1;
    for (int i = 0; i < 20; i++) rnd();
    time_t t0 = time(0), tp = t0;
    size_t cap = 8u << 20;
    uint8_t *raw = malloc(cap), *pk = malloc(cap);
    while (time(0) - t0 < secs && cases < most) {
        if (time(0) - tp > 600) {
            tp = time(0);
            printf("%ld cases %ld valid\n", cases, okc);
            fflush(stdout);
        }
        int fmt = R(4), what = R(10);
        size_t n = 0;
        if (what < 4) {
            int f = fmt == 3 ? 1 + R(2) : fmt;
            int members = fmt == 0 || R(4) ? 1 : 1 + R(4);
            for (int m = 0; m < members; m++) {
                int sz = R(5);
                size_t rn = R(sz == 0 ? 20 : sz < 3 ? 3000 : sz == 3 ? 70000 : R(10) ? 100000 : 1500000);
                text(raw, rn);
                n += pack(pk + n, cap - n, raw, rn, f);
            }
            if (R(2))
                n = mutate(pk, n, cap);
            else if (!R(10)) {
                int j = 1 + R(12);
                while (j--) pk[n++] = R(2) ? 0 : rnd();
            }
        } else if (what < 8) {
            size_t h = 0;
            uint8_t *d = pk;
            if (fmt) { // a right trailer, so that only the stream decides
                n = synth(raw, 400000);
                uint8_t *o;
                size_t l, u;
                int e = ref(raw, n, 0, &o, &l, &u, 64u << 20);
                int gz = fmt == 2 || (fmt == 3 && R(2));
                if (gz) {
                    memcpy(d, "\x1f\x8b\x08\0\0\0\0\0\0\3", 10);
                    h = 10;
                } else {
                    d[0] = 0x78;
                    d[1] = 0x9c;
                    h = 2;
                }
                memcpy(d + h, raw, n);
                h += n;
                if (!e) {
                    uint32_t q = gz ? crc32(0, o, l) : adler32(1, o, l);
                    if (gz) {
                        memcpy(d + h, &q, 4);
                        uint32_t w = l;
                        memcpy(d + h + 4, &w, 4);
                        h += 8;
                    } else {
                        for (int i = 0; i < 4; i++) d[h + i] = q >> (24 - 8 * i);
                        h += 4;
                    }
                }
                free(o);
                n = h;
            } else
                n = synth(pk, 400000);
            if (!R(4)) n = mutate(pk, n, cap);
        } else {
            n = R(R(2) ? 30 : 600);
            for (size_t i = 0; i < n; i++) pk[i] = rnd();
            if (fmt && n > 12 && R(8)) {
                if (fmt == 1 || R(2)) {
                    pk[0] = 0x78;
                    pk[1] = 0x9c;
                } else
                    memcpy(pk, "\x1f\x8b\x08\0\0\0\0\0\0\3", 10);
            }
            size_t o = fmt == 0 ? 0 : pk[0] == 0x78 ? 2 : 10;
            if (n > o && R(2)) pk[o] = (pk[o] & ~6) | 4 | (pk[o] & 1);
        }
        check(pk, n, fmt);
    }
    printf("done %ld cases %ld valid %ld mismatches; statuses:", cases, okc, bad);
    for (int i = 0; i <= FI_MEMORY; i++) printf(" %d:%ld", i, hist[i]);
    puts("");
    free(raw);
    free(pk);
    return bad != 0;
}
static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec * 1e-9;
}
static int run_speed(int c, char **v) {
    for (int f = 2; f < c; f++) {
        FILE *fp = fopen(v[f], "rb");
        if (!fp) {
            printf("no file %s\n", v[f]);
            return 1;
        }
        fseek(fp, 0, 2);
        size_t n = ftell(fp);
        rewind(fp);
        uint8_t *raw = malloc(n);
        fread(raw, 1, n, fp);
        fclose(fp);
        size_t sz[] = {100, 300, 1000, 3000, 10000, 30000, 100000, n};
        for (int q = 0; q < 8; q++) {
            size_t k = sz[q], m = n / k;
            if (m > 4000) m = 4000;
            uint8_t **pk = malloc(m * 8);
            size_t *pn = malloc(m * 8);
            for (size_t i = 0; i < m; i++) {
                pk[i] = malloc(k + k / 8 + 100);
                z_stream z = {0};
                deflateInit2(&z, 6, 8, 31, 8, 0);
                z.next_in = raw + i * k;
                z.avail_in = k;
                z.next_out = pk[i];
                z.avail_out = k + k / 8 + 100;
                deflate(&z, Z_FINISH);
                pn[i] = z.total_out;
                deflateEnd(&z);
            }
            uint8_t *o = malloc(k);
            double bm = 1e9, bt = 1e9;
            for (int r = 0; r < 9; r++) {
                double a = now();
                for (size_t i = 0; i < m; i++) {
                    void *h = fdg_inflate_new(3, 0);
                    if (fdg_inflate_all(h, (char *)pk[i], pn[i], o, k) != 2 || memcmp(o, raw + i * k, 16)) {
                        puts("BAD");
                        return 1;
                    }
                    fdg_inflate_free(h);
                }
                double b = now();
                for (size_t i = 0; i < m; i++) {
                    z_stream z = {0};
                    inflateInit2(&z, 47);
                    z.next_in = pk[i];
                    z.avail_in = pn[i];
                    z.next_out = o;
                    z.avail_out = k;
                    if (inflate(&z, 0) != 1) puts("z");
                    inflateEnd(&z);
                }
                double d = now();
                if (b - a < bm) bm = b - a;
                if (d - b < bt) bt = d - b;
            }
            printf("%-10s %6zu x %4zu: mine %8.2f us  zlib %8.2f us  %.2fx\n", strrchr(v[f], '/') + 1, k, m,
                   bm / m * 1e6, bt / m * 1e6, bt / bm);
            for (size_t i = 0; i < m; i++) free(pk[i]);
            free(pk);
            free(pn);
            free(o);
        }
        free(raw);
    }
    return 0;
}
static int run_sums(void) {
    size_t N = 65536;
    uint8_t *b = malloc(N + 9);
    for (size_t i = 0; i < N + 9; i++) b[i] = i * 2654435761u >> 24;
    for (int k = 0; k < 4; k++) {
        double best = 1e9;
        uint32_t x = 0;
        for (int i = 0; i < 2000; i++) {
            double a = now();
            uint32_t r = k == 0   ? fi_crc(0, b, N)
                         : k == 1 ? crc32(0, b, N)
                         : k == 2 ? fi_adler(1, b, N)
                                  : adler32(1, b, N);
            double d = now() - a;
            x = r;
            if (d < best) best = d;
        }
        printf("%s %08x %.1f GB/s\n", (char *[]){"crc", "zcrc", "adler", "zadler"}[k], x, N / best / 1e9);
    }
    for (int n = 0; n < 3000; n++)
        for (int o = 0; o < 3; o++)
            if (fi_crc(n, b + o, n) != crc32(n, b + o, n) || fi_adler(n, b + o, n) != adler32(n, b + o, n)) {
                printf("FAIL checksum of %d bytes\n", n);
                return 1;
            }
    free(b);
    return 0;
}
#endif

int main(int c, char **v) {
    if (c == 3 && !strcmp(v[1], "cases")) return run_cases(v[2]);
#ifndef NO_ZLIB
    if (c == 2 && !strcmp(v[1], "sums")) return run_sums();
    if (c == 4 && !strcmp(v[1], "fuzz")) return run_fuzz(atof(v[2]), LONG_MAX, v[3]);
    if (c == 5 && !strcmp(v[1], "corpus")) {
        corpus = v[2];
        return run_fuzz(1e9, atol(v[3]), v[4]);
    }
    if (c >= 3 && !strcmp(v[1], "speed")) return run_speed(c, v);
#endif
    fprintf(stderr, "see the first lines of check.c\n");
    return 2;
}
