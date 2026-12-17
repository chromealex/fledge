// Fledge runtime. Linked into the compiler (fledge run/test), into `fledge build`
// binaries, and pasted into the C file that `fledge build --release` compiles.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <stdio_ext.h>
#include <unistd.h>
#include <float.h>
#include <pthread.h>
#include <sched.h>
#include <time.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>

#ifndef TN
#define TN
#endif

#define TN_LIKELY(x) __builtin_expect(!!(x), 1)
#define TN_COLD __attribute__((noinline, cold))
// Lengths have a type of their own, so that C compilers know that storing an int in an array does not change them.
typedef long long tn_len;
typedef struct { tn_len len; char d[]; } tn_str;
typedef struct { tn_len len, cap; void *p; } tn_arr;

static jmp_buf tn_jmp;
static int tn_catching = 0;
static char tn_err[4096];
// Set while this thread works on a part of a parallel loop. An error there only ends the part:
// the loop then runs again from the start on the main thread, which reports the first error.
static __thread jmp_buf *tn_part;
#define TN_IN_PART() do { if (tn_part) longjmp(*tn_part, 1); } while (0)
static FILE *tn_out;
static FILE *tn_o(void) { return tn_out ? tn_out : stdout; }

/* Length of the valid UTF-8 character at s, or 0. */
static int tn_utf8(const unsigned char *s, int64_t n) {
    int k = s[0] >= 0xc2 && s[0] <= 0xdf ? 2 : (s[0] & 0xf0) == 0xe0 ? 3 : s[0] >= 0xf0 && s[0] <= 0xf4 ? 4 : 0;
    if (k > n) return 0;
    for (int i = 1; i < k; i++) if ((s[i] & 0xc0) != 0x80) return 0;
    if ((s[0] == 0xe0 && s[1] < 0xa0) || (s[0] == 0xed && s[1] > 0x9f) || (s[0] == 0xf0 && s[1] < 0x90) || (s[0] == 0xf4 && s[1] > 0x8f)) return 0;
    return k;
}
static void tn_json_str(char *out, size_t cap, const char *s, int64_t n) {
    size_t k = 0;
    for (int64_t i = 0; i < n && k + 8 < cap; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == '"' || c == '\\') { out[k++] = '\\'; out[k++] = (char)c; }
        else if (c == '\n') { out[k++] = '\\'; out[k++] = 'n'; }
        else if (c < 32) k += (size_t)sprintf(out + k, "\\u%04x", c);
        else if (c < 128) out[k++] = (char)c;
        else {
            int u = tn_utf8((const unsigned char *)s + i, n - i); // JSON must stay valid UTF-8
            if (!u) { memcpy(out + k, "\xEF\xBF\xBD", 3); k += 3; }
            else { memcpy(out + k, s + i, (size_t)u); k += (size_t)u; i += u - 1; }
        }
    }
    out[k] = 0;
}

__attribute__((noreturn, noinline, cold)) static void tn_raise(void) {
    if (tn_catching) longjmp(tn_jmp, 1);
    fflush(tn_o());
    fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s}\n", tn_err);
    exit(101);
}

__attribute__((noreturn, noinline, cold)) TN void tn_panic(int64_t code, int64_t line, int64_t a, int64_t b) {
    TN_IN_PART();
    char m[256];
    switch (code) {
    case 1: snprintf(m, sizeof m, "index %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 2: snprintf(m, sizeof m, "division by zero"); break;
    case 3: snprintf(m, sizeof m, "division overflow: smallest int divided by -1"); break;
    case 4: snprintf(m, sizeof m, "pop from an empty array"); break;
    case 5: snprintf(m, sizeof m, "array size %lld is negative or too large", (long long)a); break;
    case 6: snprintf(m, sizeof m, "slice end %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 106: snprintf(m, sizeof m, "slice start %lld is out of range for end %lld", (long long)a, (long long)b); code = 6; break;
    case 7: snprintf(m, sizeof m, "chr needs a byte from 0 to 255, got %lld", (long long)a); break;
    case 10: snprintf(m, sizeof m, "out of memory"); break;
    case 13: snprintf(m, sizeof m, "min or max of an empty array"); break;
    case 112: snprintf(m, sizeof m, "replace needs a text to look for that is not empty"); code = 12; break;
    case 12: snprintf(m, sizeof m, "split needs a separator that is not empty"); break;
    default: snprintf(m, sizeof m, "assertion failed"); break;
    }
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R%03d\",\"message\":\"%s\",\"line\":%lld}", (int)code, m, (long long)line);
    tn_raise();
}

__attribute__((noreturn, noinline, cold)) TN void tn_assert_cmp(int64_t line, tn_str *l, tn_str *r) {
    TN_IN_PART();
    char a[1200], b[1200];
    tn_json_str(a, sizeof a, l->d, l->len);
    tn_json_str(b, sizeof b, r->d, r->len);
    snprintf(tn_err, sizeof tn_err,
             "{\"code\":\"R008\",\"message\":\"assertion failed\",\"line\":%lld,\"left\":\"%s\",\"right\":\"%s\"}",
             (long long)line, a, b);
    tn_raise();
}

static char tn_buf[1 << 16]; // buffer of stdout
#define TN_R009 "{\"code\":\"R009\",\"message\":\"stack overflow: recursion is too deep\"}"
static void tn_segv(int s) {
    (void)s;
    TN_IN_PART();
    if (tn_catching) { memcpy(tn_err, TN_R009, sizeof TN_R009); longjmp(tn_jmp, 1); }
    // stdio is not safe here, so write what the program has printed so far by hand
    size_t n = __fpending(stdout), k = 0;
    while (k < n) { ssize_t w = write(1, tn_buf + k, n - k); if (w <= 0) break; k += (size_t)w; }
    static const char m[] = "{\"ok\":false,\"runtime_error\":" TN_R009 "}\n";
    ssize_t r = write(2, m, sizeof m - 1); (void)r;
    _exit(101);
}
static void tn_bytes_init(void);
TN void tn_init(void) {
    tn_bytes_init();
    setvbuf(stdout, tn_buf, isatty(1) ? _IOLBF : _IOFBF, sizeof tn_buf);
    static char alt[65536];
    stack_t ss; memset(&ss, 0, sizeof ss);
    ss.ss_sp = alt; ss.ss_size = sizeof alt;
    sigaltstack(&ss, 0);
    struct sigaction sa; memset(&sa, 0, sizeof sa);
    sa.sa_handler = tn_segv; sa.sa_flags = SA_ONSTACK | SA_NODEFER; // NODEFER: a test may overflow after another did
    sigaction(SIGSEGV, &sa, 0);
    sigaction(SIGBUS, &sa, 0);
}

TN const char *tn_try(void (*f)(void)) {
    tn_out = stderr; // keep stdout clean for the JSON report
    tn_catching = 1;
    const char *volatile r = 0;
    if (setjmp(tn_jmp) == 0) f(); else r = tn_err;
    tn_catching = 0;
    fflush(stderr);
    return r;
}
TN void tn_flush(void) { fflush(tn_o()); }

// Bump allocator, one per thread. Nothing is freed by itself, but the compiler finds loops and functions after
// which nothing made in them can be reached any more, and then goes back to a mark set before.
#define TN_BIG ((size_t)1 << 21) // blocks from this size on come from mmap, in huge pages where the OS allows them
#define TN_SMALL 4096            // array data up to this size comes from the bump allocator
static size_t tn_round(size_t n) { return (n + TN_BIG - 1) & ~(TN_BIG - 1); }
// zeroed memory, or null
__attribute__((malloc)) static void *tn_big(size_t n) {
    n = tn_round(n);
    char *p = mmap(0, n + TN_BIG, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) return 0;
    size_t skip = tn_round((size_t)p) - (size_t)p;
    if (skip) munmap(p, skip);
    if (skip < TN_BIG) munmap(p + skip + n, TN_BIG - skip);
#ifdef MADV_HUGEPAGE
    madvise(p + skip, n, MADV_HUGEPAGE);
#endif
    return p + skip;
}
typedef struct tn_chunk { struct tn_chunk *before; char *end; } tn_chunk;
static __thread char *tn_cur, *tn_end;
static __thread tn_chunk *tn_now_chunk, *tn_spare;
TN_COLD static void *tn_alloc_slow(int64_t n) {
    if (n > 1 << 16) {
        void *p = (size_t)n < TN_BIG ? malloc((size_t)n) : tn_big((size_t)n);
        if (!p) tn_panic(10, 0, 0, 0);
        return p;
    }
    tn_chunk *c = tn_spare;
    if (c) tn_spare = c->before;
    else {
        size_t size = tn_now_chunk ? (size_t)32 << 20 : (size_t)1 << 20;
        c = tn_now_chunk ? tn_big(size) : malloc(size);
        if (!c) c = malloc(size = (size_t)1 << 17);
        if (!c) tn_panic(10, 0, 0, 0);
        c->end = (char *)c + size;
    }
    c->before = tn_now_chunk;
    tn_now_chunk = c;
    char *p = (char *)(c + 1);
    tn_cur = p + n;
    tn_end = c->end;
    return p;
}
// tn_release(m) frees everything this thread allocated since m = tn_mark(), except large blocks.
TN char *tn_mark(void) { return tn_cur; }
TN_COLD static void tn_release_slow(char *m) {
    while (tn_now_chunk && !(m > (char *)tn_now_chunk && m <= tn_now_chunk->end)) {
        tn_chunk *c = tn_now_chunk;
        tn_now_chunk = c->before;
        c->before = tn_spare;
        tn_spare = c;
    }
    tn_cur = tn_now_chunk ? m : 0;
    tn_end = tn_now_chunk ? tn_now_chunk->end : 0;
}
TN void tn_release(char *m) {
    if (TN_LIKELY(m > (char *)tn_now_chunk && m <= tn_end && tn_now_chunk)) tn_cur = m; else tn_release_slow(m);
}
__attribute__((malloc)) TN void *tn_alloc(int64_t n) {
    n = (n + 7) & ~(int64_t)7;
    if (TN_LIKELY(n <= tn_end - tn_cur)) { void *p = tn_cur; tn_cur += n; return p; }
    return tn_alloc_slow(n);
}
// Data of arrays and of strings that still grow. `n` and `old` are sizes in bytes; panics when there is no memory.
static void *tn_data(size_t n, int64_t line) {
    if (n <= TN_SMALL) return tn_alloc((int64_t)n);
    void *p = n < TN_BIG ? malloc(n) : tn_big(n);
    if (!p) tn_panic(10, line, 0, 0);
    return p;
}
static void *tn_resize(void *p, size_t old, size_t n) {
    void *q;
    if (old >= TN_BIG && n >= TN_BIG) {
        if (tn_round(old) == tn_round(n)) return p;
        q = tn_big(n); // a place for the old pages, so that they stay aligned
        if (q) q = mremap(p, tn_round(old), tn_round(n), MREMAP_MAYMOVE | MREMAP_FIXED, q);
        if (!q || q == MAP_FAILED) tn_panic(10, 0, 0, 0);
        return q;
    }
    if (old > TN_SMALL && old < TN_BIG && n > TN_SMALL && n < TN_BIG) {
        q = realloc(p, n);
        if (!q) tn_panic(10, 0, 0, 0);
        return q;
    }
    q = tn_data(n, 0);
    memcpy(q, p, old < n ? old : n);
    if (old > TN_SMALL) { if (old < TN_BIG) free(p); else munmap(p, tn_round(old)); }
    return q;
}
// memory for a while
static void *tn_tmp(size_t n) {
    void *p = n < TN_BIG ? malloc(n) : tn_big(n);
    if (!p) tn_panic(10, 0, 0, 0);
    return p;
}
static void tn_tmp_free(void *p, size_t n) { if (n < TN_BIG) free(p); else munmap(p, tn_round(n)); }

// memcpy and equality that are quick for a few bytes
static inline void tn_cp(char *to, const char *s, int64_t n) {
    if (n > 16) { memcpy(to, s, (size_t)n); return; }
    if (n >= 8) { uint64_t a, b; memcpy(&a, s, 8); memcpy(&b, s + n - 8, 8); memcpy(to, &a, 8); memcpy(to + n - 8, &b, 8); return; }
    if (n >= 4) { uint32_t a, b; memcpy(&a, s, 4); memcpy(&b, s + n - 4, 4); memcpy(to, &a, 4); memcpy(to + n - 4, &b, 4); return; }
    if (n > 0) { char a = s[0], b = s[n >> 1], c = s[n - 1]; to[0] = a; to[n >> 1] = b; to[n - 1] = c; }
}
static inline uint64_t tn_u64(const char *s) { uint64_t x; memcpy(&x, s, 8); return x; }
// up to 8 bytes at s as a number; different texts of one length give different numbers
static inline uint64_t tn_few(const char *s, int64_t n) {
    if (n >= 4) { uint32_t a, b; memcpy(&a, s, 4); memcpy(&b, s + n - 4, 4); return (uint64_t)a << 32 | b; }
    return n ? (uint64_t)(uint8_t)s[0] << 16 | (uint64_t)(uint8_t)s[n >> 1] << 8 | (uint8_t)s[n - 1] : 0;
}
static inline int tn_same(const char *a, const char *b, int64_t n) {
    if (n <= 8) return tn_few(a, n) == tn_few(b, n);
    if (n > 32) return memcmp(a, b, (size_t)n) == 0;
    for (int64_t i = 0; i < n - 8; i += 8) if (tn_u64(a + i) != tn_u64(b + i)) return 0;
    return tn_u64(a + n - 8) == tn_u64(b + n - 8);
}

static struct { tn_len len; char d[8]; } tn_bytes[257]; // every text of one byte, and the empty one; set by tn_init
static void tn_bytes_init(void) { for (int i = 0; i < 256; i++) { tn_bytes[i].len = 1; tn_bytes[i].d[0] = (char)i; } }
static tn_str *tn_mk(const char *s, int64_t n) {
    if (n <= 1) return (tn_str *)&tn_bytes[n ? (uint8_t)*s : 256];
    tn_str *r = tn_alloc(8 + n); r->len = n; tn_cp(r->d, s, n); return r;
}
TN tn_str *tn_concat(tn_str *a, tn_str *b) {
    tn_str *r = tn_alloc(8 + a->len + b->len); r->len = a->len + b->len;
    tn_cp(r->d, a->d, a->len); tn_cp(r->d + a->len, b->d, b->len); return r;
}
// a + b + ... in one step
TN tn_str *tn_concat_n(tn_str **v, int64_t n) {
    int64_t len = 0;
    for (int64_t i = 0; i < n; i++) len += v[i]->len;
    tn_str *r = tn_alloc(8 + len);
    r->len = len;
    char *o = r->d;
    for (int64_t i = 0; i < n; i++) { tn_cp(o, v[i]->d, v[i]->len); o += v[i]->len; }
    return r;
}
// s += x for a variable. With `own` nothing else refers to the text of s: it came from this function, and the
// variable was not used as a value since. Such a text has free space behind it, and its capacity stands before it.
TN_COLD static tn_str *tn_append_slow(tn_str *s, int64_t own, tn_str *x) {
    int64_t n = s->len, k = x->len, need = n + k;
    size_t cap = (size_t)(need < 16 ? 24 : own ? 2 * need : need + need / 8);
    tn_len *b;
    if (own) { // x may be s itself
        tn_len *p = (tn_len *)s - 1;
        int self = x == s;
        b = tn_resize(p, (size_t)*p + 16, cap + 16);
        if (self) x = (tn_str *)(b + 1);
    } else {
        b = tn_data(cap + 16, 0);
        tn_cp((char *)(b + 2), s->d, n);
    }
    *b = (tn_len)cap;
    tn_str *r = (tn_str *)(b + 1);
    tn_cp(r->d + n, x->d, k);
    r->len = need;
    return r;
}
TN tn_str *tn_append(tn_str *s, int64_t own, tn_str *x) {
    int64_t n = s->len, k = x->len;
    if (!own || n + k > ((tn_len *)s)[-1]) return tn_append_slow(s, own, x);
    tn_cp(s->d + n, x->d, k);
    s->len = n + k;
    return s;
}
TN int64_t tn_streq(tn_str *a, tn_str *b) { return a->len == b->len && tn_same(a->d, b->d, a->len); }
TN tn_str *tn_slice(tn_str *s, int64_t a, int64_t b, int64_t line) {
    if (b < 0 || b > s->len) tn_panic(6, line, b, s->len);
    if (a < 0 || a > b) tn_panic(106, line, a, b);
    return tn_mk(s->d + a, b - a);
}
TN tn_str *tn_chr(int64_t c, int64_t line) { if (c < 0 || c > 255) tn_panic(7, line, c, 0); return (tn_str *)&tn_bytes[c]; }

// Digits of x at b, without a closing NUL; returns how many.
static int tn_digits_of(char *b, uint64_t x) {
    static const char two[] = "00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";
    char t[20];
    int k = 20;
    while (x >= 100) { k -= 2; memcpy(t + k, two + 2 * (x % 100), 2); x /= 100; }
    if (x >= 10) { k -= 2; memcpy(t + k, two + 2 * x, 2); } else t[--k] = (char)('0' + x);
    memcpy(b, t + k, (size_t)(20 - k));
    return 20 - k;
}
static int tn_fmt_int(char *b, int64_t x) {
    if (x >= 0) return tn_digits_of(b, (uint64_t)x);
    *b = '-';
    return 1 + tn_digits_of(b + 1, 0 - (uint64_t)x);
}
static const double tn_p10[] = { 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22 };
// The fewest digits of x > 0 that read back as x, as an int, and the decimal exponent of that int.
// `printf` with 1 to 17 digits gives the same; it is used where the quick way is not certain.
static uint64_t tn_shortest(double x, int *ex) {
    int e2;
    double f = frexp(x, &e2);
    if (e2 > -20 && e2 < 70) {
        int e = (int)((e2 - 1) * 0.30103 + 64) - 64; // x is about 10^e
        // any text of 15 digits comes back from a double unchanged, so if one reads back as x, it has all the digits
        int k = 14 - e;
        double g = k < 0 ? x / tn_p10[-k] : k > 22 ? 0 : x * tn_p10[k];
        if (g >= 1e15 && k > 0) { k--; g = x * tn_p10[k]; }
        uint64_t n = (uint64_t)(g + 0.5);
        if (n && n < 1000000000000000u && k <= 22 && (k < 0 ? (double)n * tn_p10[-k] : (double)n / tn_p10[k]) == x) {
            while (n % 10 == 0) { n /= 10; k--; }
            *ex = -k;
            return n;
        }
#if LDBL_MANT_DIG >= 64
        // 16 digits if they are closer to x than half the gap to the next double, else 17
        for (int d = 16; f != 0.5 && d <= 17; d++) {
            k = d - 1 - e;
            for (;; k--) {
                if (k > 27 || k < -22) goto slow;
                long double p = k < 0 ? 1.0L / tn_p10[-k] : k > 22 ? (long double)tn_p10[22] * tn_p10[k - 22] : tn_p10[k];
                long double v = k < 0 ? x / (long double)tn_p10[-k] : x * p, top = d == 16 ? 1e16L : 1e17L;
                if (v >= top) continue;
                if (v < top / 10) goto slow;
                n = (uint64_t)v;
                long double r = v - n, half = ldexpl(p, e2 - 54), sure = 0.02L;
                if (r > 0.5L - sure && r < 0.5L + sure) goto slow;
                if (r > 0.5L) { n++; r = 1 - r; }
                if (d == 16 && r > half - sure && r < half + sure) goto slow;
                if (d == 16 && r > half) break; // 17 digits
                if (n % 10 == 0 || n >= top) goto slow;
                *ex = -k;
                return n;
            }
        }
#endif
    }
#if LDBL_MANT_DIG >= 64
slow:
#endif
    for (int p = x < DBL_MIN ? 0 : 14;; p++) {
        char b[40];
        sprintf(b, "%.*e", p, x);
        if (p < 16 && strtod(b, 0) != x) continue;
        uint64_t n = (uint64_t)(b[0] - '0');
        for (int i = 2; i < p + 2; i++) n = n * 10 + (uint64_t)(b[i] - '0');
        *ex = atoi(strchr(b, 'e') + 1) - p;
        while (n % 10 == 0) { n /= 10; ++*ex; }
        return n;
    }
}
static int tn_fmt(char *b, double x) {
    if (x != x) return sprintf(b, "nan");
    if (x - x != 0) return sprintf(b, x > 0 ? "inf" : "-inf");
    char *o = b, d[24];
    if (signbit(x)) { *o++ = '-'; x = -x; }
    if (x == 0) { memcpy(o, "0.0", 4); return (int)(o + 3 - b); }
    int ex, p = tn_digits_of(d, tn_shortest(x, &ex)), e = ex + p - 1; // x is d[0].d[1]... * 10^e
    if (e < -4 || (e >= p && e >= 15)) { // like %g, but whole numbers below 1e15 get all their digits
        *o++ = d[0];
        if (p > 1) { *o++ = '.'; memcpy(o, d + 1, (size_t)p - 1); o += p - 1; }
        o += sprintf(o, "e%c%02d", e < 0 ? '-' : '+', abs(e));
    } else if (e < 0) {
        memcpy(o, "0.0000", 6); o += 1 - e; memcpy(o, d, (size_t)p); o += p;
    } else if (e < p - 1) {
        memcpy(o, d, (size_t)e + 1); o += e + 1; *o++ = '.';
        memcpy(o, d + e + 1, (size_t)(p - e - 1)); o += p - e - 1;
    } else {
        memcpy(o, d, (size_t)p); o += p;
        for (int i = p; i <= e; i++) *o++ = '0';
        *o++ = '.'; *o++ = '0';
    }
    *o = 0;
    return (int)(o - b);
}
TN tn_str *tn_str_int(int64_t x) { char b[32]; return tn_mk(b, tn_fmt_int(b, x)); }
// the same in memory of the caller, for a text that is copied at once
TN tn_str *tn_str_int_at(char *b, int64_t x) { tn_str *r = (tn_str *)b; r->len = tn_fmt_int(r->d, x); return r; }
TN tn_str *tn_str_float(double x) { char b[64]; return tn_mk(b, tn_fmt(b, x)); }
TN tn_str *tn_str_float_at(char *b, double x) { tn_str *r = (tn_str *)b; r->len = tn_fmt(r->d, x); return r; }
static const struct { tn_len len; char d[8]; } tn_bools[] = { { 5, "false" }, { 4, "true" } };
TN tn_str *tn_str_bool(int64_t x) { return (tn_str *)&tn_bools[x != 0]; }
TN void tn_print(tn_str *s) { FILE *o = tn_o(); fwrite_unlocked(s->d, 1, (size_t)s->len, o); putc_unlocked('\n', o); }
static void tn_put(char *b, int n) { b[n] = '\n'; fwrite_unlocked(b, 1, (size_t)n + 1, tn_o()); }
TN void tn_print_int(int64_t x) { char b[32]; tn_put(b, tn_fmt_int(b, x)); }
TN void tn_print_float(double x) { char b[64]; tn_put(b, tn_fmt(b, x)); }
TN void tn_print_bool(int64_t x) { fputs(x ? "true\n" : "false\n", tn_o()); }

TN tn_arr *tn_arr_new(int64_t n, int64_t size, int64_t line) {
    if (n < 0 || n > ((int64_t)1 << 40)) tn_panic(5, line, n, 0);
    int64_t b = n * size, in = b <= TN_SMALL ? b : 0; // a small array is one block
    tn_arr *a = tn_alloc((int64_t)sizeof(tn_arr) + in);
    a->len = a->cap = n;
    a->p = in ? a + 1 : n ? tn_data((size_t)b, line) : 0;
    return a;
}
// array(n, value); value is passed as raw bits
TN tn_arr *tn_arr_fill(int64_t n, int64_t bits, int64_t size, int64_t line) {
    if (bits == 0 && n * size > TN_SMALL && n <= ((int64_t)1 << 40)) {
        size_t b = (size_t)(n * size);
        tn_arr *a = tn_alloc(sizeof(tn_arr)); a->len = a->cap = n;
        a->p = b < TN_BIG ? calloc(1, b) : tn_big(b); // the same source as in tn_data
        if (!a->p) tn_panic(10, line, 0, 0);
        return a;
    }
    tn_arr *a = tn_arr_new(n, size, line);
    if (size == 1) { if (n) memset(a->p, (int)bits, (size_t)n); }
    else for (int64_t i = 0; i < n; i++) memcpy((char *)a->p + i * 8, &bits, 8);
    return a;
}
// whether c + i is an index for all i from a to b-1
__attribute__((unused)) static inline int tn_fits(int64_t c, int64_t a, int64_t b, int64_t len) {
    int64_t x, y;
    return !__builtin_add_overflow(c, a, &x) && !__builtin_add_overflow(c, b, &y) && x >= 0 && y <= len;
}
__attribute__((noinline)) TN void tn_grow(tn_arr *a, int64_t size) {
    int64_t old = a->cap, cap = old ? old * 2 : 4;
    a->p = old ? tn_resize(a->p, (size_t)(old * size), (size_t)(cap * size)) : tn_data((size_t)(cap * size), 0);
    a->cap = cap;
}

// ---- program arguments, files, standard input, text to number, exit ----

// Error whose message is: before `text` after. Long text is shortened.
__attribute__((noreturn, noinline, cold)) static void tn_fail(int code, int64_t line, const char *before, tn_str *t, const char *after) {
    TN_IN_PART();
    char js[3200];
    int64_t n = t->len;
    if (n > 500) for (n = 500; n > 496 && (t->d[n] & 0xc0) == 0x80;) n--; // do not cut a character in half
    tn_json_str(js, sizeof js - 4, t->d, n);
    if (n < t->len) strcat(js, "...");
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R%03d\",\"message\":\"%s`%s`%s\",\"line\":%lld}", code, before, js, after, (long long)line);
    tn_raise();
}

static int tn_argc;
static char **tn_argv;
TN void tn_set_args(int argc, char **argv) { if (argc > 0) { tn_argc = argc - 1; tn_argv = argv + 1; } }
TN tn_arr *tn_args(void) {
    tn_arr *a = tn_arr_new(tn_argc, 8, 0);
    for (int i = 0; i < tn_argc; i++) ((tn_str **)a->p)[i] = tn_mk(tn_argv[i], (int64_t)strlen(tn_argv[i]));
    return a;
}

// Everything left in fd, or 0 with errno set. Closes fd unless it is standard input.
static tn_str *tn_slurp(int fd, int64_t line) {
    struct stat st;
    size_t n = 0, cap = 4096;
    if (fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_size > 0) cap = (size_t)st.st_size + 1; // +1 to see the end without growing
    tn_str *r = malloc(8 + cap);
    ssize_t k = 0;
    while (r && (k = read(fd, r->d + n, cap - n)) > 0) {
        n += (size_t)k;
        if (n == cap) {
            tn_str *q = realloc(r, 8 + (cap *= 2));
            if (!q) free(r);
            r = q;
        }
    }
    int e = errno;
    if (fd != 0) close(fd);
    if (!r) tn_panic(10, line, 0, 0);
    if (k < 0) { free(r); errno = e; return 0; }
    tn_str *q = realloc(r, 8 + n);
    if (q) r = q;
    r->len = (int64_t)n;
    return r;
}
TN tn_str *tn_read_input(int64_t line) {
    static tn_str *all; // kept, so that a second call gives the same text
    if (!all) all = tn_slurp(0, line);
    if (!all && errno == EBADF) all = tn_mk("", 0); // started without standard input
    if (!all) {
        snprintf(tn_err, sizeof tn_err, "{\"code\":\"R014\",\"message\":\"cannot read standard input: %s\",\"line\":%lld}", strerror(errno), (long long)line);
        tn_raise();
    }
    return all;
}

// path as a C string; the caller frees it
static char *tn_path(tn_str *p, const char *what, int64_t line) {
    if (memchr(p->d, 0, (size_t)p->len)) tn_fail(14, line, what, p, ": the path contains a NUL byte");
    char *s = malloc((size_t)p->len + 1);
    if (!s) tn_panic(10, line, 0, 0);
    memcpy(s, p->d, (size_t)p->len); s[p->len] = 0;
    return s;
}
__attribute__((noreturn, noinline, cold)) static void tn_io_fail(const char *what, tn_str *p, int64_t line) {
    char why[128];
    snprintf(why, sizeof why, ": %s", strerror(errno));
    tn_fail(14, line, what, p, why);
}
TN tn_str *tn_read_file(tn_str *p, int64_t line) {
    char *s = tn_path(p, "cannot read ", line);
    int fd = open(s, O_RDONLY | O_CLOEXEC);
    free(s);
    tn_str *r = fd < 0 ? 0 : tn_slurp(fd, line);
    if (!r) tn_io_fail("cannot read ", p, line);
    return r;
}
TN void tn_write_file(tn_str *p, tn_str *t, int64_t line) {
    char *s = tn_path(p, "cannot write ", line);
    int fd = open(s, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0666);
    free(s);
    if (fd < 0) tn_io_fail("cannot write ", p, line);
    for (int64_t n = 0; n < t->len;) {
        ssize_t k = write(fd, t->d + n, (size_t)(t->len - n));
        if (k < 0) { int e = errno; close(fd); errno = e; tn_io_fail("cannot write ", p, line); }
        n += k;
    }
    if (close(fd) != 0) tn_io_fail("cannot write ", p, line);
}
TN int64_t tn_file_exists(tn_str *p, int64_t line) {
    char *s = tn_path(p, "cannot check ", line);
    struct stat st;
    int r = stat(s, &st);
    free(s);
    return r == 0 && !S_ISDIR(st.st_mode);
}

static inline double tn_f(int64_t bits) { double x; memcpy(&x, &bits, 8); return x; }
static inline int64_t tn_bits(double x) { int64_t b; memcpy(&b, &x, 8); return b; }
static int tn_space(char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; }
static void tn_trim(tn_str *s, const char **a, const char **z) {
    *a = s->d; *z = s->d + s->len;
    while (*a < *z && tn_space(**a)) ++*a;
    while (*a < *z && tn_space((*z)[-1])) --*z;
}
static const char *tn_digits(const char *a, const char *z) { while (a < z && *a >= '0' && *a <= '9') a++; return a; }
// both return 0 when fine, 1 when the text is not a number, 2 when out of range
static int tn_scan_int(tn_str *s, int64_t *out) {
    const char *a, *z;
    tn_trim(s, &a, &z);
    int neg = a < z && *a == '-', big = 0;
    if (a < z && (*a == '-' || *a == '+')) a++;
    if (a == z || tn_digits(a, z) != z) return 1;
    if (z - a <= 18) { // cannot be out of range
        uint64_t u = 0;
        for (; a < z; a++) u = u * 10 + (uint64_t)(*a - '0');
        *out = neg ? -(int64_t)u : (int64_t)u;
        return 0;
    }
    int64_t v = 0; // counts down, because the smallest int has no positive twin
    for (; a < z; a++) big |= __builtin_mul_overflow(v, 10, &v) | __builtin_sub_overflow(v, *a - '0', &v);
    if (big || (!neg && v == INT64_MIN)) return 2;
    *out = neg ? v : -v;
    return 0;
}
static int tn_scan_float(tn_str *s, double *out, int64_t line) {
    const char *a, *z;
    tn_trim(s, &a, &z);
    const char *p = a;
    if (p < z && (*p == '-' || *p == '+')) p++;
    const char *q = tn_digits(p, z);
    int64_t n = q - p;
    if (q < z && *q == '.') { p = q + 1; q = tn_digits(p, z); n += q - p; }
    if (n == 0) return 1;
    if (q < z && (*q == 'e' || *q == 'E')) {
        p = q + 1;
        if (p < z && (*p == '-' || *p == '+')) p++;
        q = tn_digits(p, z);
        if (q == p) return 1;
    }
    if (q != z) return 1;
    if (n <= 15 && z - a <= n + 2) { // no exponent: an exact int divided by an exact power of ten rounds only once
        double v = 0;
        int dot = 0, k = 0;
        for (p = a; p < z; p++) {
            if (*p == '.') dot = 1;
            else if (*p >= '0') { v = v * 10 + (*p - '0'); k += dot; }
        }
        v /= tn_p10[k];
        *out = *a == '-' ? -v : v;
        return 0;
    }
    char small[64], *b = small; // strtod needs a closing NUL
    size_t len = (size_t)(z - a);
    if (len >= sizeof small && !(b = malloc(len + 1))) tn_panic(10, line, 0, 0);
    memcpy(b, a, len); b[len] = 0;
    *out = strtod(b, 0);
    if (b != small) free(b);
    return *out - *out != 0 ? 2 : 0;
}
TN int64_t tn_parse_int(tn_str *s, int64_t line) {
    int64_t v = 0;
    int r = tn_scan_int(s, &v);
    if (r) tn_fail(15, line, "", s, r == 1 ? " is not a valid int" : " is out of range for int");
    return v;
}
TN double tn_parse_float(tn_str *s, int64_t line) {
    double v = 0;
    int r = tn_scan_float(s, &v, line);
    if (r) tn_fail(15, line, "", s, r == 1 ? " is not a valid float" : " is out of range for float");
    return v;
}
TN int64_t tn_is_int(tn_str *s) { int64_t v; return tn_scan_int(s, &v) == 0; }
TN int64_t tn_is_float(tn_str *s, int64_t line) { double v; return tn_scan_float(s, &v, line) == 0; }

__attribute__((noreturn)) TN void tn_exit(int64_t code, int64_t line) {
    if (tn_catching) {
        snprintf(tn_err, sizeof tn_err, "{\"code\":\"R016\",\"message\":\"exit(%lld) was called inside a test\",\"line\":%lld}", (long long)code, (long long)line);
        tn_raise();
    }
    tn_flush();
    exit(code < 0 || code > 255 ? 255 : (int)code); // the system keeps only the low byte, and 256 must not look like success
}
TN int64_t tn_strcmp(tn_str *a, tn_str *b) {
    int c = memcmp(a->d, b->d, (size_t)(a->len < b->len ? a->len : b->len));
    return c ? c : (a->len > b->len) - (a->len < b->len);
}
static int64_t tn_find_from(tn_str *s, int64_t i, tn_str *x) {
    if (x->len == 0) return i;
    char *p = x->len == 1 ? memchr(s->d + i, x->d[0], (size_t)(s->len - i)) : memmem(s->d + i, (size_t)(s->len - i), x->d, (size_t)x->len);
    return p ? p - s->d : -1;
}
TN int64_t tn_find(tn_str *s, tn_str *x) { return tn_find_from(s, 0, x); }
TN tn_arr *tn_split(tn_str *s, tn_str *sep, int64_t line) {
    if (sep->len == 0) tn_panic(12, line, 0, 0);
    tn_arr *a = tn_arr_new(0, 8, line);
    for (int64_t i = 0;;) {
        int64_t k = tn_find_from(s, i, sep), e = k < 0 ? s->len : k;
        if (a->len == a->cap) tn_grow(a, 8);
        ((tn_str **)a->p)[a->len++] = tn_mk(s->d + i, e - i);
        if (k < 0) return a;
        i = k + sep->len;
    }
}
TN tn_str *tn_join(tn_arr *a, tn_str *sep) {
    tn_str **v = a->p;
    int64_t n = 0;
    for (int64_t i = 0; i < a->len; i++) n += v[i]->len + (i ? sep->len : 0);
    tn_str *r = tn_alloc(8 + n); r->len = n;
    char *o = r->d;
    for (int64_t i = 0; i < a->len; i++) {
        if (i) { tn_cp(o, sep->d, sep->len); o += sep->len; }
        tn_cp(o, v[i]->d, v[i]->len); o += v[i]->len;
    }
    return r;
}

// Stable merge sort: insertion sort on short runs, then merging between v and t.
#define TN_SORT(NAME, T, BEFORE) \
static void NAME(T *v, int64_t n, uint8_t (*f)(int64_t, int64_t)) { \
    (void)f; int64_t i = 1; \
    while (i < n && !BEFORE(v[i], v[i - 1])) i++; \
    if (i >= n) return; \
    for (int64_t s = 0; s < n; s += 8) \
        for (i = s + 1; i < n && i < s + 8; i++) { \
            T x = v[i]; int64_t j = i; \
            for (; j > s && BEFORE(x, v[j - 1]); j--) v[j] = v[j - 1]; \
            v[j] = x; \
        } \
    T *t = malloc((size_t)n * sizeof(T)); T *a = v; T *b = t; \
    if (!t) tn_panic(10, 0, 0, 0); \
    for (int64_t w = 8; w < n; w *= 2) { \
        for (int64_t s = 0; s < n; s += 2 * w) { \
            int64_t l = s, m = s + w < n ? s + w : n, r = m, e = m + w < n ? m + w : n, k = s; \
            if (r < e && BEFORE(a[m], a[m - 1])) \
                while (l < m && r < e) { int c = BEFORE(a[r], a[l]); b[k++] = c ? a[r] : a[l]; r += c; l += !c; } \
            memcpy(b + k, a + l, (size_t)(m - l) * sizeof(T)); k += m - l; \
            memcpy(b + k, a + r, (size_t)(e - r) * sizeof(T)); \
        } \
        T *x = a; a = b; b = x; \
    } \
    if (a != v) memcpy(v, a, (size_t)n * sizeof(T)); \
    free(t); \
}
#define TN_LT(a, b) ((a) < (b))
#define TN_LTF(a, b) ((a) < (b) || ((b) != (b) && (a) == (a)))
#define TN_LTS(a, b) (tn_strcmp(a, b) < 0)
#define TN_LTU(a, b) (f(a, b) != 0)
TN_SORT(tn_sort_f, double, TN_LTF)
TN_SORT(tn_sort_u, int64_t, TN_LTU)

// ---- parallel loops ----
// A loop is cut into parts, which the main thread and a few helpers take one after the other. Only loops without
// effects run this way, so a part that fails can be forgotten: tn_par returns 0 and the caller runs the loop again
// in order. The helpers start with the first long loop. FLEDGE_THREADS sets the number of threads; 1 is no helpers.

// Runs items lo to hi-1 and adds what it finds to *acc. `base` is the first item of the part.
typedef void tn_work(void *ctx, int64_t lo, int64_t hi, int64_t *acc, int64_t base);
#define TN_PARTS 64
// FIRST: later parts are not needed once *acc is not 0. AWAY: an item may take forever and another may fail. Then the
// main thread only waits, so that it can report the failure.
enum { TN_PAR_ALL, TN_PAR_FIRST, TN_PAR_AWAY };
static struct {
    pthread_mutex_t lock;
    pthread_cond_t go, ended;
    int threads, helpers, busy; // threads: 0 is not known yet; busy: helpers that work now
    uint64_t job;
    // the job
    tn_work *f;
    _Alignas(16) char ctx[1024];
    int64_t lo[TN_PARTS + 1], acc[TN_PARTS], grain;
    int parts, mode, failed;
    int next, stop;             // atomic. Parts from `stop` on are not needed.
    unsigned char ready[TN_PARTS];
    int64_t *done, one;         // results: acc, or the address of `one` when the main thread did everything at once
} tn_pool = { .lock = PTHREAD_MUTEX_INITIALIZER, .go = PTHREAD_COND_INITIALIZER, .ended = PTHREAD_COND_INITIALIZER };

static int tn_threads(void) {
    if (!tn_pool.threads) {
        const char *e = getenv("FLEDGE_THREADS");
        cpu_set_t set;
        int n = e ? atoi(e) : sched_getaffinity(0, sizeof set, &set) == 0 ? CPU_COUNT(&set) : 1;
        tn_pool.threads = n < 1 ? 1 : n > 16 ? 16 : n;
    }
    return tn_pool.threads;
}
static void tn_part_run(int p) {
    __typeof__(tn_pool) *q = &tn_pool;
    jmp_buf j;
    volatile int cut = 0, bad = 0;
    tn_part = &j;
    if (setjmp(j) == 0) {
        for (int64_t i = q->lo[p], e = q->lo[p + 1]; i < e && p < __atomic_load_n(&q->stop, __ATOMIC_RELAXED); i += q->grain) {
            q->f(q->ctx, i, e - i < q->grain ? e : i + q->grain, &q->acc[p], q->lo[p]);
            if (q->mode & TN_PAR_FIRST && q->acc[p]) { cut = 1; break; }
        }
    } else { cut = 1; bad = 1; }
    tn_part = 0;
    pthread_mutex_lock(&q->lock);
    q->ready[p] = 1;
    if (cut && p < q->stop) { __atomic_store_n(&q->stop, p + 1, __ATOMIC_RELAXED); q->failed = bad; }
    pthread_cond_signal(&q->ended);
    pthread_mutex_unlock(&q->lock);
}
static void tn_part_loop(void) {
    for (int p; (p = __atomic_fetch_add(&tn_pool.next, 1, __ATOMIC_RELAXED)) < tn_pool.parts;) tn_part_run(p);
}
static void *tn_helper(void *alt) {
    int spare = *(int *)alt; // runs only instead of the main thread
    stack_t ss; memset(&ss, 0, sizeof ss);
    ss.ss_sp = alt; ss.ss_size = 65536;
    sigaltstack(&ss, 0);
    uint64_t seen = 0;
    pthread_mutex_lock(&tn_pool.lock);
    for (;;) {
        while (tn_pool.job == seen) pthread_cond_wait(&tn_pool.go, &tn_pool.lock);
        seen = tn_pool.job;
        if (spare && !(tn_pool.mode & TN_PAR_AWAY)) continue;
        tn_pool.busy++;
        pthread_mutex_unlock(&tn_pool.lock);
        tn_part_loop();
        pthread_mutex_lock(&tn_pool.lock);
        tn_pool.busy--;
        pthread_cond_signal(&tn_pool.ended);
    }
    return 0;
}
// Prepares a job. Returns 0 when it cannot run in parallel. Then lo[] and parts are set, and tn_par_go runs it.
static int tn_par_open(tn_work *f, void *ctx, size_t size, int mode) {
    if (tn_part || tn_threads() < 2 || size > sizeof tn_pool.ctx) return 0;
    if (!tn_pool.helpers) {
        pthread_attr_t at;
        struct rlimit r;
        size_t stack = getrlimit(RLIMIT_STACK, &r) == 0 && r.rlim_cur != RLIM_INFINITY && r.rlim_cur > 1 << 20 ? (size_t)r.rlim_cur : (size_t)8 << 20;
        pthread_attr_init(&at);
        pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
        pthread_attr_setstacksize(&at, (stack + 65535) & ~(size_t)65535);
        for (int i = 0; i < tn_pool.threads; i++) {
            pthread_t t;
            int *alt = malloc(65536);
            if (alt) *alt = i == 0;
            if (!alt || pthread_create(&t, &at, tn_helper, alt) != 0) { free(alt); break; }
            tn_pool.helpers++;
        }
        pthread_attr_destroy(&at);
        if (!tn_pool.helpers) { tn_pool.threads = 1; return 0; }
    }
    pthread_mutex_lock(&tn_pool.lock);
    while (tn_pool.busy) {
        // After an error (caught by a test) helpers may still be in an endless loop.
        if (tn_pool.failed) { pthread_mutex_unlock(&tn_pool.lock); return 0; }
        pthread_cond_wait(&tn_pool.ended, &tn_pool.lock);
    }
    tn_pool.f = f;
    memcpy(tn_pool.ctx, ctx, size);
    memset(tn_pool.acc, 0, sizeof tn_pool.acc);
    memset(tn_pool.ready, 0, sizeof tn_pool.ready);
    tn_pool.mode = mode;
    tn_pool.failed = tn_pool.next = 0;
    tn_pool.grain = INT64_MAX / 2; // more than any loop has, and safe to add
    tn_pool.parts = 0;
    tn_pool.stop = TN_PARTS;
    return 1;
}
static int64_t tn_par_go(void) {
    tn_pool.job++;
    pthread_cond_broadcast(&tn_pool.go);
    pthread_mutex_unlock(&tn_pool.lock);
    if (!(tn_pool.mode & TN_PAR_AWAY)) tn_part_loop();
    pthread_mutex_lock(&tn_pool.lock);
    for (int p = 0; p < tn_pool.parts && p < tn_pool.stop;) // stop may become smaller meanwhile
        if (tn_pool.ready[p]) p++; else pthread_cond_wait(&tn_pool.ended, &tn_pool.lock);
    while (!tn_pool.failed && tn_pool.busy) pthread_cond_wait(&tn_pool.ended, &tn_pool.lock); // parts after `stop`
    int ok = !tn_pool.failed;
    pthread_mutex_unlock(&tn_pool.lock);
    return ok;
}
static int64_t tn_now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000000LL + t.tv_nsec; }
// Runs n items in parallel if that pays. `cost` is about the time of one item in quarters of a nanosecond, or 0
// when it is not known; then the first items are timed. After 1, tn_pool.acc[] holds the results of the parts.
__attribute__((unused)) static int64_t tn_par(tn_work *f, void *ctx, int64_t size, int64_t n, int64_t cost, int64_t mode) {
    const int64_t worth = 400000; // ns: a loop that takes less runs on one thread
    if (cost ? n < worth * 4 / cost : n < 2) return 0;
    if (tn_part || tn_threads() < 2) return 0;
    int64_t at = 0, acc = 0, rest = worth; // rest: time that is left
    if (!cost || mode & TN_PAR_FIRST) { // the first items, on this thread
        int64_t step = cost ? 200000 / cost + 1 : 1, start = tn_now(), t;
        jmp_buf j;
        tn_part = &j;
        if (setjmp(j)) { tn_part = 0; return 0; }
        do {
            int64_t to = n - at < step ? n : at + step;
            f(ctx, at, to, &acc, 0);
            at = to;
            step *= 2;
            t = tn_now() - start;
        } while (!cost && at < n && t < 50000);
        tn_part = 0;
        if (!cost) cost = t * 4 / at + 1;
        rest = cost / 4 * (n - at);
    }
    if (at == n || (mode & TN_PAR_FIRST && acc)) { tn_pool.one = acc; tn_pool.done = &tn_pool.one; return 1; }
    if (rest < worth) return 0; // no more than 50 us are lost
    if (!tn_par_open(f, ctx, (size_t)size, (int)mode)) return 0;
    int parts = 4 * tn_pool.threads, p = at > 0;
    if (parts > TN_PARTS - 1) parts = TN_PARTS - 1;
    if (parts > n - at) parts = (int)(n - at);
    for (int i = 0; i <= parts; i++) tn_pool.lo[p + i] = i == parts ? n : at + (int64_t)((double)(n - at) * i / parts);
    tn_pool.lo[0] = 0;
    tn_pool.parts = p + parts;
    tn_pool.grain = 200000 / cost + 1;
    if (p) { tn_pool.acc[0] = acc; tn_pool.ready[0] = 1; tn_pool.next = 1; }
    tn_pool.done = tn_pool.acc;
    return tn_par_go();
}
static int64_t tn_par_sum(void) {
    if (tn_pool.done == &tn_pool.one) return tn_pool.one;
    uint64_t r = 0;
    for (int p = 0; p < tn_pool.parts; p++) r += (uint64_t)tn_pool.acc[p];
    return (int64_t)r;
}
__attribute__((unused)) static int64_t tn_par_any(void) { return tn_par_sum() != 0; }
// The parts of a filter wrote acc[p] items from lo[p] on. Closes the gaps and returns how many there are.
__attribute__((unused)) static int64_t tn_par_pack(void *data, int64_t size) {
    if (tn_pool.done == &tn_pool.one) return tn_pool.one;
    int64_t n = 0;
    for (int p = 0; p < tn_pool.parts; p++) {
        if (n != tn_pool.lo[p]) memmove((char *)data + n * size, (char *)data + tn_pool.lo[p] * size, (size_t)(tn_pool.acc[p] * size));
        n += tn_pool.acc[p];
    }
    return n;
}

// ---- sort ----
// Ints, floats and the first bytes of strings become unsigned keys. Many keys are sorted by digits (radix sort),
// few by merging; both are stable. Long arrays are sorted in pieces on several threads, then merged.

typedef struct { uint64_t k; int64_t v; } tn_pair; // v: the value, or what the string comparison needs to find the text
#define TN_LTP(a, b) ((a).k < (b).k)
#define TN_KEY(x) (x)
#define TN_KEYP(x) ((x).k)
TN_SORT(tn_merge_k, uint64_t, TN_LT)
TN_SORT(tn_merge_p, tn_pair, TN_LTP)
// sorts v; t is as long as v
#define TN_RADIX(NAME, T, KEY, MERGE) \
static void NAME(T *v, T *t, int64_t n) { \
    uint64_t lo = UINT64_MAX, hi = 0, last = 0; \
    int64_t down = 0; \
    for (int64_t i = 0; i < n; i++) { uint64_t k = KEY(v[i]); lo = k < lo ? k : lo; hi = k > hi ? k : hi; down += k < last; last = k; } \
    if (!down) return; \
    int bits = 64 - __builtin_clzll(hi - lo), passes = (bits + 10) / 11, w = (bits + passes - 1) / passes; \
    if (n < 200 || n < 150 * passes) { MERGE(v, n, 0); return; } \
    uint32_t c[2048]; \
    T *a = v, *b = t; \
    for (int p = 0; p < passes; p++) { \
        uint64_t mask = ((uint64_t)1 << w) - 1; \
        int sh = p * w; \
        memset(c, 0, ((size_t)1 << w) * sizeof *c); \
        for (int64_t i = 0; i < n; i++) c[(KEY(a[i]) - lo) >> sh & mask]++; \
        uint32_t sum = 0; \
        for (uint64_t d = 0; d <= mask; d++) { uint32_t x = c[d]; c[d] = sum; sum += x; } \
        for (int64_t i = 0; i < n; i++) b[c[(KEY(a[i]) - lo) >> sh & mask]++] = a[i]; \
        T *x = a; a = b; b = x; \
    } \
    if (a != v) memcpy(v, a, (size_t)n * sizeof(T)); \
}
TN_RADIX(tn_radix_k, uint64_t, TN_KEY, tn_merge_k)
TN_RADIX(tn_radix_p, tn_pair, TN_KEYP, tn_merge_p)

// string behind a pair: keys[v], or v itself when there are no keys
#define TN_TEXT(x) (keys ? keys[(x).v] : (tn_str *)(x).v)
// 8 bytes of a text from `at` on as a number that sorts like them; zeros after its end
static inline uint64_t tn_prefix(tn_str *s, int64_t at) {
    int64_t n = s->len - at;
    uint64_t x = 0;
    if (n >= 8) memcpy(&x, s->d + at, 8);
    else for (int64_t i = 0; i < n; i++) x |= (uint64_t)(uint8_t)s->d[at + i] << (8 * i);
    return __builtin_bswap64(x);
}
// v is sorted by k, which holds the prefix at `at`; everything before is equal. Sorts the texts with equal k.
static void tn_sort_text(tn_pair *v, tn_pair *t, int64_t n, tn_str **keys, int64_t at) {
    for (int64_t i = 0, e; i < n; i = e) {
        for (e = i + 1; e < n && v[e].k == v[i].k;) e++;
        if (e - i < 2) continue;
        int64_t shortest = INT64_MAX, longest = 0;
        for (int64_t j = i; j < e; j++) {
            int64_t l = TN_TEXT(v[j])->len;
            shortest = l < shortest ? l : shortest; longest = l > longest ? l : longest;
        }
        if (shortest == longest && longest <= at + 8) continue; // all equal
        uint64_t k = v[i].k;
        if (shortest > at + 8 && at < 64) {
            for (int64_t j = i; j < e; j++) v[j].k = tn_prefix(TN_TEXT(v[j]), at + 8);
            tn_radix_p(v + i, t + i, e - i);
            tn_sort_text(v + i, t + i, e - i, keys, at + 8);
            for (int64_t j = i; j < e; j++) v[j].k = k;
        } else { // merge sort: t is free here
            tn_pair *a = v + i, *b = t + i;
            int64_t m = e - i;
            for (int64_t w = 1; w < m; w *= 2) {
                for (int64_t s = 0; s < m; s += 2 * w) {
                    int64_t l = s, z = s + w < m ? s + w : m, r = z, q = z + w < m ? z + w : m, o = s;
                    while (l < z && r < q) b[o++] = tn_strcmp(TN_TEXT(a[r]), TN_TEXT(a[l])) < 0 ? a[r++] : a[l++];
                    while (l < z) b[o++] = a[l++];
                    while (r < q) b[o++] = a[r++];
                }
                tn_pair *x = a; a = b; b = x;
            }
            if (a != v + i) memcpy(v + i, a, (size_t)m * sizeof *a);
        }
    }
}

typedef struct {
    int64_t kind, n, width; // kind: 0 and 1 pairs by k, 2 pairs by text, 3 keys only
    void *v, *t;
    void *from;             // unsorted: keys of `kind`
    int64_t *vals;          // what belongs to them, or null
    tn_str **keys;
    int64_t at;             // all texts are equal before this byte
    int64_t *cut;           // where the parts of step 3 start
    int tasks;
} tn_sort_job;
static inline uint64_t tn_float_key(double x) {
    uint64_t b;
    if (x != x) return UINT64_MAX; // NaN last
    x += 0.0; // -0.0 equals 0.0
    memcpy(&b, &x, 8);
    return b >> 63 ? ~b : b | (uint64_t)1 << 63;
}
// step 1: turn a piece into pairs and sort it
static void tn_sort_piece(void *ctx, int64_t p, int64_t e, int64_t *acc, int64_t base) {
    (void)acc; (void)base; (void)e;
    tn_sort_job *q = ctx;
    int64_t lo = q->n * p / q->tasks, hi = q->n * (p + 1) / q->tasks;
    const char *from = q->from;
    if (q->kind == 3) {
        uint64_t *v = q->v;
        for (int64_t i = lo; i < hi; i++) { int64_t x; memcpy(&x, from + 8 * i, 8); v[i] = (uint64_t)x ^ (uint64_t)1 << 63; }
        tn_radix_k(v + lo, (uint64_t *)q->t + lo, hi - lo);
        return;
    }
    tn_pair *v = q->v;
    for (int64_t i = lo; i < hi; i++) {
        int64_t x;
        memcpy(&x, from + 8 * i, 8);
        if (q->kind == 2) { v[i].k = tn_prefix((tn_str *)x, q->at); v[i].v = q->keys ? i : x; }
        else { v[i].k = q->kind == 1 ? tn_float_key(tn_f(x)) : (uint64_t)x ^ (uint64_t)1 << 63; v[i].v = q->vals ? q->vals[i] : x; }
    }
    tn_radix_p(v + lo, (tn_pair *)q->t + lo, hi - lo);
}
// Step 2: part p of merging pieces of `width` from v to t. Where a part starts in both pieces is found by bisection.
#define TN_MERGE(NAME, T, BEFORE) \
static int64_t NAME##_split(T *l, int64_t nl, T *r, int64_t nr, int64_t k) { \
    int64_t a = k > nr ? k - nr : 0, b = k < nl ? k : nl; \
    while (a < b) { int64_t m = a + (b - a) / 2; if (BEFORE(r[k - m - 1], l[m])) b = m; else a = m + 1; } \
    return a; \
} \
static void NAME(tn_sort_job *q, int64_t lo, int64_t mid, int64_t hi, int64_t from, int64_t to) { \
    T *v = q->v, *o = (T *)q->t + lo, *l = v + lo, *r = v + mid; \
    int64_t nl = mid - lo, nr = hi - mid; \
    int64_t i = NAME##_split(l, nl, r, nr, from), ie = NAME##_split(l, nl, r, nr, to), j = from - i, je = to - ie; \
    int64_t k = from; \
    while (i < ie && j < je) { int c = BEFORE(r[j], l[i]); o[k++] = c ? r[j] : l[i]; j += c; i += !c; } \
    while (i < ie) o[k++] = l[i++]; \
    while (j < je) o[k++] = r[j++]; \
}
TN_MERGE(tn_join_k, uint64_t, TN_LT)
TN_MERGE(tn_join_p, tn_pair, TN_LTP)
static void tn_sort_merge(void *ctx, int64_t p, int64_t e, int64_t *acc, int64_t base) {
    (void)acc; (void)base; (void)e;
    tn_sort_job *q = ctx;
    int64_t w = q->width, g = p / (2 * w) * 2 * w; // this group of 2w pieces has 2w tasks
    int64_t lo = q->n * g / q->tasks, mid = q->n * (g + w) / q->tasks, hi = q->n * (g + 2 * w) / q->tasks;
    int64_t from = (hi - lo) * (p - g) / (2 * w), to = (hi - lo) * (p - g + 1) / (2 * w);
    if (q->kind == 3) tn_join_k(q, lo, mid, hi, from, to);
    else tn_join_p(q, lo, mid, hi, from, to);
}
// step 3, for strings: order the texts whose k is equal
static void tn_sort_rest(void *ctx, int64_t p, int64_t e, int64_t *acc, int64_t base) {
    (void)acc; (void)base; (void)e;
    tn_sort_job *q = ctx;
    int64_t lo = q->cut[p], n = q->cut[p + 1] - lo;
    tn_sort_text((tn_pair *)q->v + lo, (tn_pair *)q->t + lo, n, q->keys, q->at);
}
static void tn_sort_step(tn_sort_job *q, tn_work *f) {
    if (q->tasks > 1 && tn_par_open(f, q, sizeof *q, TN_PAR_ALL)) {
        tn_pool.parts = q->tasks;
        for (int i = 0; i <= q->tasks; i++) tn_pool.lo[i] = i;
        if (tn_par_go()) return;
    }
    for (int i = 0; i < q->tasks; i++) f(q, i, i + 1, 0, 0);
}
static void tn_sort_all(tn_sort_job *q) {
    q->tasks = 1;
    if (q->kind == 2) {
        tn_str **s = q->from, *a = s[0];
        int64_t at = a->len;
        for (int64_t i = 1; i < q->n && at; i++) {
            int64_t l = at < s[i]->len ? at : s[i]->len, k = 0;
            while (k + 8 <= l && tn_u64(a->d + k) == tn_u64(s[i]->d + k)) k += 8;
            while (k < l && a->d[k] == s[i]->d[k]) k++;
            at = k;
        }
        q->at = at;
    }
    if (q->n >= (q->kind == 3 ? 200000 : q->kind == 2 ? 20000 : 100000))
        while (q->tasks * 2 <= tn_threads()) q->tasks *= 2;
    tn_sort_step(q, tn_sort_piece);
    for (q->width = 1; q->width < q->tasks; q->width *= 2) {
        tn_sort_step(q, tn_sort_merge);
        void *x = q->v; q->v = q->t; q->t = x;
    }
    if (q->kind == 2) {
        if (q->tasks > 1) q->tasks = q->tasks * 4 > TN_PARTS ? TN_PARTS : q->tasks * 4;
        int64_t cut[TN_PARTS + 1];
        tn_pair *v = q->v;
        for (int p = 0; p <= q->tasks; p++) { // equal k stay together
            int64_t i = q->n * p / q->tasks;
            while (i > 0 && i < q->n && v[i].k == v[i - 1].k) i++;
            cut[p] = i;
        }
        q->cut = cut;
        tn_sort_step(q, tn_sort_rest);
    }
}
// kind: 0 int, 1 float, 2 str
TN void tn_sort(tn_arr *a, int64_t kind) {
    int64_t n = a->len;
    if (n < 2) return;
    if (kind == 1) { // keys do not tell -0.0 from 0.0, nor one NaN from another
        double *p = a->p;
        int odd = 0;
        for (int64_t i = 0; i < n; i++) odd |= p[i] != p[i] || (p[i] == 0 && signbit(p[i]));
        if (odd || n < 200) { tn_sort_f(p, n, 0); return; }
        for (int64_t i = 0; i < n; i++) { uint64_t k = tn_float_key(p[i]) ^ (uint64_t)1 << 63; memcpy(&p[i], &k, 8); }
    }
    size_t size = (size_t)n * 2 * (kind == 2 ? sizeof(tn_pair) : 8);
    char *m = tn_tmp(size);
    tn_sort_job q = { .kind = kind == 2 ? 2 : 3, .n = n, .v = m, .t = m + size / 2, .from = a->p };
    tn_sort_all(&q);
    char *out = a->p;
    if (kind == 2) { tn_pair *v = q.v; for (int64_t i = 0; i < n; i++) memcpy(out + 8 * i, &v[i].v, 8); }
    else {
        uint64_t *v = q.v;
        for (int64_t i = 0; i < n; i++) {
            uint64_t k = v[i];
            if (kind == 0) k ^= (uint64_t)1 << 63; else k = k >> 63 ? k ^ (uint64_t)1 << 63 : ~k;
            memcpy(out + 8 * i, &k, 8);
        }
    }
    tn_tmp_free(m, size);
}
// Sorts a copy, because f is Fledge code that may change the array.
TN void tn_sort_by(tn_arr *a, uint8_t (*f)(int64_t, int64_t)) {
    int64_t n = a->len;
    if (n < 2) return;
    int64_t *v = malloc((size_t)n * 8);
    if (!v) tn_panic(10, 0, 0, 0);
    memcpy(v, a->p, (size_t)n * 8);
    tn_sort_u(v, n, f);
    if (a->len < n) n = a->len;
    memcpy(a->p, v, (size_t)n * 8);
    free(v);
}

// Maps: entries in insertion order plus an open-addressing index with linear probing.
// Values are read and written only by generated code, with their own type.
typedef struct { int64_t key, val; } tn_ent;
typedef struct {
    tn_len len;    // live entries; first, like in arrays
    int64_t n;     // used entries, including removed ones
    int64_t cap;   // 0 or a power of two; the index has 2 * cap slots
    tn_ent *e;
    uint64_t *idx; // hash in the high half, entry number + 1 in the low half; 0 is free
    uint8_t *dead; // marks removed entries; null until one is needed
} tn_map;

__attribute__((noreturn, noinline, cold)) static void tn_no_key(int64_t k, int64_t s, int64_t line) {
    TN_IN_PART();
    char b[1200];
    if (s) {
        tn_str *x = (tn_str *)k;
        int64_t n = x->len;
        if (n > 180) for (n = 180; n > 0 && (x->d[n] & 0xC0) == 0x80;) n--;
        tn_json_str(b, sizeof b, x->d, n);
        if (n < x->len) strcat(b, "...");
    } else sprintf(b, "%lld", (long long)k);
    const char *q = s ? "\\\"" : "";
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R011\",\"message\":\"key %s%s%s is not in the map\",\"line\":%lld}", q, b, q, (long long)line);
    tn_raise();
}
static inline uint64_t tn_mix(uint64_t a, uint64_t b) { unsigned __int128 r = (unsigned __int128)a * b; return (uint64_t)r ^ (uint64_t)(r >> 64); }
static inline uint32_t tn_hash(int64_t k, int64_t s) {
    const uint64_t c = 0x9E3779B97F4A7C15u;
    if (!s) { uint64_t x = (uint64_t)k; return (uint32_t)(((x ^ x >> 32) * c) >> 32); }
    tn_str *x = (tn_str *)k;
    const char *p = x->d;
    int64_t n = x->len;
    uint64_t h = tn_mix((uint64_t)n ^ 0xD6E8FEB86659FD93u, c), w;
    for (; n > 8; n -= 8, p += 8) { memcpy(&w, p, 8); h = tn_mix(h ^ w, c); }
    h = tn_mix(h ^ tn_few(p, n), c);
    return (uint32_t)(h ^ h >> 32);
}
// index slot of a key, or ~slot of the free place for it
static inline int64_t tn_probe(tn_map *m, int64_t k, int64_t s, uint32_t h) {
    uint64_t mask = (uint64_t)m->cap * 2 - 1, i = h & mask, x;
    for (; (x = m->idx[i]); i = (i + 1) & mask)
        if ((uint32_t)(x >> 32) == h) {
            int64_t q = m->e[(uint32_t)x - 1].key;
            if (q == k || (s && tn_streq((tn_str *)q, (tn_str *)k))) return (int64_t)i;
        }
    return ~(int64_t)i;
}
__attribute__((noinline)) static void tn_map_grow(tn_map *m, int64_t cap) {
    if (m->n - m->len > m->n / 4) { // many removed entries: close the gaps instead
        uint32_t *to = malloc((size_t)m->n * 4);
        if (!to) tn_panic(10, 0, 0, 0);
        int64_t j = 0;
        for (int64_t i = 0; i < m->n; i++)
            if (!m->dead[i]) { to[i] = (uint32_t)j; memmove(&m->e[j++], &m->e[i], sizeof(tn_ent)); }
        for (int64_t i = 0; i < m->cap * 2; i++)
            if (m->idx[i]) m->idx[i] = (m->idx[i] >> 32 << 32) | (to[(uint32_t)m->idx[i] - 1] + 1u);
        memset(m->dead, 0, (size_t)m->n);
        m->n = j;
        free(to);
        return;
    }
    if (cap > (int64_t)1 << 31) tn_panic(10, 0, 0, 0);
    size_t size = (size_t)cap * sizeof(tn_ent), old = (size_t)m->cap * sizeof(tn_ent); // of the entries, and of the index
    m->e = old ? tn_resize(m->e, old, size) : tn_data(size, 0);
    if (m->dead) {
        m->dead = realloc(m->dead, (size_t)cap);
        if (m->dead) memset(m->dead + m->cap, 0, (size_t)(cap - m->cap));
        else tn_panic(10, 0, 0, 0);
    }
    uint64_t *idx = size < TN_BIG ? calloc(1, size) : tn_big(size), mask = (uint64_t)cap * 2 - 1;
    if (!idx) tn_panic(10, 0, 0, 0);
    for (int64_t i = 0; i < m->cap * 2; i++) {
        uint64_t x = m->idx[i], j = x >> 32 & mask;
        if (!x) continue;
        while (idx[j]) j = (j + 1) & mask;
        idx[j] = x;
    }
    if (old) tn_tmp_free(m->idx, old);
    m->idx = idx;
    m->cap = cap;
}
// s in these functions: 1 when keys are strings
TN tn_map *tn_map_new(int64_t n) {
    tn_map *m = tn_alloc(sizeof(tn_map));
    memset(m, 0, sizeof *m);
    int64_t cap = 8;
    while (cap < n) cap *= 2;
    if (n) tn_map_grow(m, cap);
    return m;
}
// address of the value, or null
TN void *tn_map_find(tn_map *m, int64_t k, int64_t s) {
    if (!m->len) return 0;
    int64_t i = tn_probe(m, k, s, tn_hash(k, s));
    return i < 0 ? 0 : &m->e[(uint32_t)m->idx[i] - 1].val;
}
TN void *tn_map_at(tn_map *m, int64_t k, int64_t s, int64_t line) {
    void *p = tn_map_find(m, k, s);
    if (__builtin_expect(!p, 0)) tn_no_key(k, s, line);
    return p;
}
// like find, but adds a missing key; the caller stores the value at once
TN void *tn_map_put(tn_map *m, int64_t k, int64_t s) {
    uint32_t h = tn_hash(k, s);
    int64_t i = -1;
    if (m->cap) {
        i = tn_probe(m, k, s, h);
        if (i >= 0) return &m->e[(uint32_t)m->idx[i] - 1].val;
    }
    if (m->n == m->cap) {
        tn_map_grow(m, m->cap ? m->cap * 2 : 8);
        i = tn_probe(m, k, s, h);
    }
    tn_ent *e = &m->e[m->n++];
    m->idx[~i] = (uint64_t)h << 32 | (uint64_t)m->n;
    m->len++;
    e->key = k;
    return &e->val;
}
TN void tn_map_del(tn_map *m, int64_t k, int64_t s) {
    if (!m->len) return;
    int64_t at = tn_probe(m, k, s, tn_hash(k, s));
    if (at < 0) return;
    uint64_t mask = (uint64_t)m->cap * 2 - 1, i = (uint64_t)at, x;
    int64_t e = (int64_t)(uint32_t)m->idx[i] - 1;
    // move later entries of the probe chain back, so that no marker is needed
    for (uint64_t j = (i + 1) & mask; (x = m->idx[j]); j = (j + 1) & mask)
        if (((j - (x >> 32)) & mask) >= ((j - i) & mask)) { m->idx[i] = x; i = j; }
    m->idx[i] = 0;
    m->len--;
    if (e < m->n - 1) {
        if (!m->dead) m->dead = calloc((size_t)m->cap, 1);
        if (!m->dead) tn_panic(10, 0, 0, 0);
        m->dead[e] = 1;
        return;
    }
    m->n--;
    while (m->dead && m->n && m->dead[m->n - 1]) m->dead[--m->n] = 0;
}
TN tn_arr *tn_map_keys(tn_map *m, int64_t line) {
    tn_arr *a = tn_arr_new(m->len, 8, line);
    int64_t j = 0;
    for (int64_t i = 0; i < m->n; i++)
        if (!m->dead || !m->dead[i]) memcpy((char *)a->p + 8 * j++, &m->e[i].key, 8);
    return a;
}

// ---- more array and string functions ----

TN void tn_push(tn_arr *a, int64_t bits, int64_t size) {
    if (a->len == a->cap) tn_grow(a, size);
    if (size == 1) ((uint8_t *)a->p)[a->len++] = (uint8_t)bits;
    else memcpy((char *)a->p + 8 * a->len++, &bits, 8);
}
// op: 0 sum, 2 min, 4 max; 1 more for float. The result is raw bits.
TN int64_t tn_fold(tn_arr *a, int64_t op, int64_t line) {
    int64_t n = a->len;
    if (op > 1 && n == 0) tn_panic(13, line, 0, 0);
    if (op & 1) {
        double *p = a->p, r = op > 1 ? p[0] : 0;
        if (op == 1) for (int64_t i = 0; i < n; i++) r += p[i];
        else if (op == 3) { for (int64_t i = 1; i < n; i++) r = p[i] < r ? p[i] : r; }
        else for (int64_t i = 1; i < n; i++) r = p[i] > r ? p[i] : r;
        return tn_bits(r);
    }
    int64_t *p = a->p, r = op > 1 ? p[0] : 0;
    if (op == 0) { uint64_t s = 0; for (int64_t i = 0; i < n; i++) s += (uint64_t)p[i]; r = (int64_t)s; }
    else if (op == 2) { for (int64_t i = 1; i < n; i++) r = p[i] < r ? p[i] : r; }
    else for (int64_t i = 1; i < n; i++) r = p[i] > r ? p[i] : r;
    return r;
}
TN int64_t tn_range_len(int64_t a, int64_t b, int64_t line) {
    uint64_t n = b > a ? (uint64_t)b - (uint64_t)a : 0;
    if (n > (uint64_t)1 << 40) tn_panic(5, line, n > INT64_MAX ? INT64_MAX : (int64_t)n, 0);
    return (int64_t)n;
}
TN tn_arr *tn_range(int64_t a, int64_t b, int64_t line) {
    int64_t n = tn_range_len(a, b, line);
    tn_arr *r = tn_arr_new(n, 8, line);
    for (int64_t i = 0, *p = r->p; i < n; i++) p[i] = a + i;
    return r;
}
TN void tn_reverse(tn_arr *a, int64_t size) {
    char *p = a->p;
    for (int64_t i = 0, j = a->len - 1; i < j; i++, j--) {
        if (size == 1) { char x = p[i]; p[i] = p[j]; p[j] = x; }
        else { int64_t x, y; memcpy(&x, p + 8 * i, 8); memcpy(&y, p + 8 * j, 8); memcpy(p + 8 * i, &y, 8); memcpy(p + 8 * j, &x, 8); }
    }
}
TN tn_arr *tn_unique(tn_arr *a, int64_t s, int64_t line) {
    tn_map *m = tn_map_new(0);
    for (int64_t i = 0; i < a->len; i++) {
        int64_t k;
        memcpy(&k, (char *)a->p + 8 * i, 8);
        tn_map_put(m, k, s);
    }
    tn_arr *r = tn_map_keys(m, line);
    if (m->cap) {
        tn_tmp_free(m->idx, (size_t)m->cap * 16);
        if (m->cap * 16 > TN_SMALL) tn_tmp_free(m->e, (size_t)m->cap * 16);
    }
    return r;
}
// kind: 0 int, 1 float, 2 str, 3 bool; x is raw bits
TN int64_t tn_contains(tn_arr *a, int64_t x, int64_t kind) {
    int64_t n = a->len;
    if (kind == 0) { for (int64_t i = 0, *p = a->p; i < n; i++) if (p[i] == x) return 1; }
    else if (kind == 1) { double f = tn_f(x), *p = a->p; for (int64_t i = 0; i < n; i++) if (p[i] == f) return 1; }
    else if (kind == 2) { tn_str **p = a->p; for (int64_t i = 0; i < n; i++) if (tn_streq(p[i], (tn_str *)x)) return 1; }
    else return n && memchr(a->p, (int)x, (size_t)n);
    return 0;
}
TN tn_str *tn_replace(tn_str *s, tn_str *from, tn_str *to, int64_t line) {
    if (from->len == 0) tn_panic(112, line, 0, 0);
    int64_t n = 0, i = 0, k;
    for (; (k = tn_find_from(s, i, from)) >= 0; i = k + from->len) n++;
    if (!n) return s;
    tn_str *r = tn_alloc(8 + s->len + n * (to->len - from->len));
    r->len = s->len + n * (to->len - from->len);
    char *o = r->d;
    for (i = 0; (k = tn_find_from(s, i, from)) >= 0; i = k + from->len) {
        memcpy(o, s->d + i, (size_t)(k - i)); o += k - i;
        memcpy(o, to->d, (size_t)to->len); o += to->len;
    }
    memcpy(o, s->d + i, (size_t)(s->len - i));
    return r;
}
TN tn_str *tn_strip(tn_str *s) { const char *a, *z; tn_trim(s, &a, &z); return z - a == s->len ? s : tn_mk(a, z - a); }
TN tn_str *tn_case(tn_str *s, int64_t up) {
    tn_str *r = tn_alloc(8 + s->len);
    r->len = s->len;
    tn_cp(r->d, s->d, s->len);
    char a = up ? 'a' : 'A';
    for (int64_t i = 0; i < r->len; i++) if ((unsigned char)(r->d[i] - a) < 26) r->d[i] ^= 32;
    return r;
}
TN int64_t tn_starts(tn_str *s, tn_str *p) { return p->len <= s->len && memcmp(s->d, p->d, (size_t)p->len) == 0; }
TN int64_t tn_ends(tn_str *s, tn_str *p) { return p->len <= s->len && memcmp(s->d + s->len - p->len, p->d, (size_t)p->len) == 0; }
TN tn_arr *tn_arr_copy(tn_arr *a, int64_t size, int64_t line) {
    tn_arr *r = tn_arr_new(a->len, size, line);
    if (a->len) memcpy(r->p, a->p, (size_t)(a->len * size));
    return r;
}
TN tn_map *tn_map_copy(tn_map *m, int64_t s) {
    tn_map *r = tn_map_new(m->len);
    for (int64_t i = 0; i < m->n; i++)
        if (!m->dead || !m->dead[i]) { void *p = tn_map_put(r, m->e[i].key, s); memcpy(p, &m->e[i].val, 8); }
    return r;
}

// sort_by with keys[i] as the key of a[i]; kind as in tn_sort
TN void tn_sort_keys(tn_arr *a, tn_arr *keys, int64_t kind) {
    int64_t n = a->len < keys->len ? a->len : keys->len; // the key function may have changed the array
    if (n < 2) return;
    size_t size = (size_t)n * 2 * sizeof(tn_pair);
    char *m = tn_tmp(size);
    tn_sort_job q = { .kind = kind, .n = n, .v = m, .t = m + size / 2, .from = keys->p, .vals = a->p, .keys = kind == 2 ? keys->p : 0 };
    tn_sort_all(&q);
    tn_pair *v = q.v;
    char *out = a->p;
    if (kind == 2) {
        int64_t *t = q.t; // a place for the values in their old order
        memcpy(t, out, (size_t)n * 8);
        for (int64_t i = 0; i < n; i++) v[i].v = t[v[i].v];
    }
    for (int64_t i = 0; i < n; i++) memcpy(out + 8 * i, &v[i].v, 8);
    tn_tmp_free(m, size);
}

// sort_by with a pure (a, b) => bool in generated C. LESS(c, x, y) compares the same pairs in the same order as
// tn_sorter below, so errors and contradictory functions give the same result. With `par`, which is for functions
// that cannot fail, pieces are sorted by helpers; the pieces are the ones the order has anyway.
#define TN_SORT_BY(NAME, T, C, LESS) \
typedef T NAME##_t; \
typedef struct { C c; NAME##_t *v, *t; int64_t n, w, z; } NAME##_job; \
static void NAME##_run(NAME##_job *q, int64_t lo, int64_t hi, int64_t w, int64_t z) { \
    for (; w < z; w *= 2) { \
        NAME##_t *v = q->v, *t = q->t; \
        for (int64_t s = lo; s < hi; s += 2 * w) { \
            int64_t l = s, m = s + w < hi ? s + w : hi, r = m, e = m + w < hi ? m + w : hi, k = s; \
            while (l < m && r < e) { NAME##_t a = v[r], b = v[l]; int y = LESS(&q->c, a, b) != 0; t[k++] = y ? a : b; r += y; l += !y; } \
            while (l < m) t[k++] = v[l++]; \
            while (r < e) t[k++] = v[r++]; \
        } \
        q->v = t; q->t = v; \
    } \
} \
static void NAME##_part(void *c, int64_t i, int64_t e, int64_t *acc, int64_t base) { \
    (void)acc; (void)base; (void)e; \
    NAME##_job q = *(NAME##_job *)c; \
    int64_t hi = (i + 1) * q.z; \
    NAME##_run(&q, i * q.z, hi < q.n ? hi : q.n, q.w, q.z); \
} \
static void NAME(C *c, tn_arr *a, int par) { \
    int64_t n = a->len; \
    if (n < 2) return; \
    size_t size = (size_t)n * 2 * sizeof(NAME##_t); \
    NAME##_t *m = tn_tmp(size); \
    NAME##_job q = { .c = *c, .v = m, .t = m + n, .n = n, .w = 1, .z = 1 }; \
    memcpy(m, a->p, (size_t)n * sizeof *m); \
    if (par && n >= 20000 && tn_threads() > 1) { \
        int64_t steps = 0; \
        while (q.z * 16 < n || steps % 2) { q.z *= 2; steps++; } /* an even number of steps leaves the result in v */ \
        while (q.z < n && tn_par_open(NAME##_part, &q, sizeof q, TN_PAR_ALL)) { \
            tn_pool.parts = (int)((n + q.z - 1) / q.z); \
            for (int i = 0; i <= tn_pool.parts; i++) tn_pool.lo[i] = i; \
            tn_par_go(); \
            q.w = q.z; \
            q.z *= 4; \
        } \
        q.z = q.w; \
    } \
    NAME##_run(&q, 0, n, q.z, n); \
    memcpy(a->p, q.v, (size_t)n * sizeof *m); \
    tn_tmp_free(m, size); \
}

// sort_by with an inline (a, b) => bool. Generated code asks for the next pair and answers whether x comes
// before y, so the function needs no closure. It sorts a copy, because the function may change the array.
typedef struct { int64_t x, y; tn_arr *a; int64_t *v, *t, n, w, l, m, r, e, k; } tn_sorter;
TN tn_sorter *tn_sorter_new(tn_arr *a) {
    tn_sorter *q = tn_alloc(sizeof *q);
    memset(q, 0, sizeof *q);
    q->a = a; q->n = a->len; q->w = 1;
    if (q->n < 2) return q;
    q->v = malloc((size_t)q->n * 16);
    if (!q->v) tn_panic(10, 0, 0, 0);
    q->t = q->v + q->n;
    memcpy(q->v, a->p, (size_t)q->n * 8);
    return q;
}
// merges v[l..m] and v[m..e] into t from k on; returns 0 when everything is sorted
TN int64_t tn_sorter_next(tn_sorter *q, int64_t yes) {
    if (q->n < 2) return 0;
    if (q->l < q->m) { // an answer is due; no branch on it, because it is hard to predict
        yes = yes != 0;
        q->t[q->k++] = q->v[q->l + (q->r - q->l) * yes];
        q->r += yes; q->l += !yes;
    }
    for (;;) {
        if (q->l < q->m && q->r < q->e) { q->x = q->v[q->r]; q->y = q->v[q->l]; return 1; }
        while (q->l < q->m) q->t[q->k++] = q->v[q->l++];
        while (q->r < q->e) q->t[q->k++] = q->v[q->r++];
        if (q->e == q->n) {
            int64_t *x = q->v; q->v = q->t; q->t = x;
            q->w *= 2; q->e = 0;
            if (q->w >= q->n) break;
        }
        q->l = q->k = q->e;
        q->m = q->r = q->l + q->w < q->n ? q->l + q->w : q->n;
        q->e = q->m + q->w < q->n ? q->m + q->w : q->n;
    }
    if (q->a->len < q->n) q->n = q->a->len;
    memcpy(q->a->p, q->v, (size_t)q->n * 8);
    free(q->v < q->t ? q->v : q->t);
    q->n = 0;
    return 0;
}
