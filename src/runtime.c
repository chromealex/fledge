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
#include <unistd.h>

#ifndef TN
#define TN
#endif

typedef struct { int64_t len; char d[]; } tn_str;
typedef struct { int64_t len, cap; void *p; } tn_arr;

static jmp_buf tn_jmp;
static int tn_catching = 0;
static char tn_err[4096];
static FILE *tn_out;
static FILE *tn_o(void) { return tn_out ? tn_out : stdout; }

static void tn_json_str(char *out, size_t cap, const char *s, int64_t n) {
    size_t k = 0;
    for (int64_t i = 0; i < n && k + 8 < cap; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == '"' || c == '\\') { out[k++] = '\\'; out[k++] = (char)c; }
        else if (c == '\n') { out[k++] = '\\'; out[k++] = 'n'; }
        else if (c < 32) k += (size_t)sprintf(out + k, "\\u%04x", c);
        else out[k++] = (char)c;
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
    char m[256];
    switch (code) {
    case 1: snprintf(m, sizeof m, "index %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 2: snprintf(m, sizeof m, "division by zero"); break;
    case 3: snprintf(m, sizeof m, "division overflow: smallest int divided by -1"); break;
    case 4: snprintf(m, sizeof m, "pop from an empty array"); break;
    case 5: snprintf(m, sizeof m, "array size %lld is negative or too large", (long long)a); break;
    case 6: snprintf(m, sizeof m, "slice end %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 7: snprintf(m, sizeof m, "chr needs a byte from 0 to 255, got %lld", (long long)a); break;
    case 10: snprintf(m, sizeof m, "out of memory"); break;
    case 12: snprintf(m, sizeof m, "split needs a separator that is not empty"); break;
    default: snprintf(m, sizeof m, "assertion failed"); break;
    }
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R%03d\",\"message\":\"%s\",\"line\":%lld}", (int)code, m, (long long)line);
    tn_raise();
}

__attribute__((noreturn, noinline, cold)) TN void tn_assert_cmp(int64_t line, tn_str *l, tn_str *r) {
    char a[1200], b[1200];
    tn_json_str(a, sizeof a, l->d, l->len);
    tn_json_str(b, sizeof b, r->d, r->len);
    snprintf(tn_err, sizeof tn_err,
             "{\"code\":\"R008\",\"message\":\"assertion failed\",\"line\":%lld,\"left\":\"%s\",\"right\":\"%s\"}",
             (long long)line, a, b);
    tn_raise();
}

static void tn_segv(int s) {
    (void)s;
    static const char m[] = "{\"ok\":false,\"runtime_error\":{\"code\":\"R009\",\"message\":\"stack overflow: recursion is too deep\"}}\n";
    ssize_t r = write(2, m, sizeof m - 1); (void)r;
    _exit(101);
}
TN void tn_init(void) {
    static char alt[65536];
    stack_t ss; memset(&ss, 0, sizeof ss);
    ss.ss_sp = alt; ss.ss_size = sizeof alt;
    sigaltstack(&ss, 0);
    struct sigaction sa; memset(&sa, 0, sizeof sa);
    sa.sa_handler = tn_segv; sa.sa_flags = SA_ONSTACK;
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

// Bump allocator. v0.1 never frees: memory goes back to the OS at exit.
static char *tn_cur, *tn_end;
TN void *tn_alloc(int64_t n) {
    n = (n + 7) & ~(int64_t)7;
    if (__builtin_expect(n > tn_end - tn_cur, 0)) {
        if (n > 1 << 16) { void *p = malloc((size_t)n); if (!p) tn_panic(10, 0, 0, 0); return p; }
        tn_cur = malloc(1 << 20);
        if (!tn_cur) tn_panic(10, 0, 0, 0);
        tn_end = tn_cur + (1 << 20);
    }
    void *p = tn_cur; tn_cur += n; return p;
}

static tn_str *tn_mk(const char *s, int64_t n) {
    tn_str *r = tn_alloc(8 + n); r->len = n; if (n) memcpy(r->d, s, (size_t)n); return r;
}
TN tn_str *tn_concat(tn_str *a, tn_str *b) {
    tn_str *r = tn_alloc(8 + a->len + b->len); r->len = a->len + b->len;
    memcpy(r->d, a->d, (size_t)a->len); memcpy(r->d + a->len, b->d, (size_t)b->len); return r;
}
TN int64_t tn_streq(tn_str *a, tn_str *b) { return a->len == b->len && memcmp(a->d, b->d, (size_t)a->len) == 0; }
TN tn_str *tn_slice(tn_str *s, int64_t a, int64_t b, int64_t line) {
    if (b < 0 || b > s->len) tn_panic(6, line, b, s->len);
    if (a < 0 || a > b) tn_panic(1, line, a, b);
    return tn_mk(s->d + a, b - a);
}
TN tn_str *tn_chr(int64_t c, int64_t line) { if (c < 0 || c > 255) tn_panic(7, line, c, 0); char x = (char)c; return tn_mk(&x, 1); }

static int tn_fmt(char *b, double x) {
    if (x != x) return sprintf(b, "nan");
    if (x - x != 0) return sprintf(b, x > 0 ? "inf" : "-inf");
    int n = 0;
    for (int p = 1; p <= 17; p++) { n = sprintf(b, "%.*g", p, x); if (strtod(b, 0) == x) break; }
    double ax = x < 0 ? -x : x;
    if (strchr(b, 'e') && ax >= 1 && ax < 1e15) n = sprintf(b, "%.0f", x);
    if (!strpbrk(b, ".e")) { b[n++] = '.'; b[n++] = '0'; b[n] = 0; }
    return n;
}
TN tn_str *tn_str_int(int64_t x) { char b[32]; return tn_mk(b, sprintf(b, "%lld", (long long)x)); }
TN tn_str *tn_str_float(double x) { char b[64]; return tn_mk(b, tn_fmt(b, x)); }
TN tn_str *tn_str_bool(int64_t x) { return x ? tn_mk("true", 4) : tn_mk("false", 5); }
TN void tn_print(tn_str *s) { fwrite(s->d, 1, (size_t)s->len, tn_o()); fputc('\n', tn_o()); }
TN void tn_print_int(int64_t x) { fprintf(tn_o(), "%lld\n", (long long)x); }
TN void tn_print_float(double x) { char b[64]; tn_fmt(b, x); fprintf(tn_o(), "%s\n", b); }
TN void tn_print_bool(int64_t x) { fputs(x ? "true\n" : "false\n", tn_o()); }

TN tn_arr *tn_arr_new(int64_t n, int64_t size, int64_t line) {
    if (n < 0 || n > ((int64_t)1 << 40)) tn_panic(5, line, n, 0);
    tn_arr *a = tn_alloc(sizeof(tn_arr)); a->len = a->cap = n; a->p = 0;
    if (n) { a->p = malloc((size_t)(n * size)); if (!a->p) tn_panic(10, line, 0, 0); }
    return a;
}
// array(n, value); value is passed as raw bits
TN tn_arr *tn_arr_fill(int64_t n, int64_t bits, int64_t size, int64_t line) {
    if (bits == 0 && n > 0 && n <= ((int64_t)1 << 40)) {
        tn_arr *a = tn_alloc(sizeof(tn_arr)); a->len = a->cap = n;
        a->p = calloc((size_t)n, (size_t)size); if (!a->p) tn_panic(10, line, 0, 0);
        return a;
    }
    tn_arr *a = tn_arr_new(n, size, line);
    if (size == 1) { if (n) memset(a->p, (int)bits, (size_t)n); }
    else for (int64_t i = 0; i < n; i++) memcpy((char *)a->p + i * 8, &bits, 8);
    return a;
}
__attribute__((noinline)) TN void tn_grow(tn_arr *a, int64_t size) {
    a->cap = a->cap ? a->cap * 2 : 8;
    a->p = realloc(a->p, (size_t)(a->cap * size));
    if (!a->p) tn_panic(10, 0, 0, 0);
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
        if (i) { memcpy(o, sep->d, (size_t)sep->len); o += sep->len; }
        memcpy(o, v[i]->d, (size_t)v[i]->len); o += v[i]->len;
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
    T *t = malloc((size_t)n * 8); T *a = v; T *b = t; \
    if (!t) tn_panic(10, 0, 0, 0); \
    for (int64_t w = 8; w < n; w *= 2) { \
        for (int64_t s = 0; s < n; s += 2 * w) { \
            int64_t l = s, m = s + w < n ? s + w : n, r = m, e = m + w < n ? m + w : n, k = s; \
            if (r < e && BEFORE(a[m], a[m - 1])) \
                while (l < m && r < e) { int c = BEFORE(a[r], a[l]); b[k++] = c ? a[r] : a[l]; r += c; l += !c; } \
            memcpy(b + k, a + l, (size_t)(m - l) * 8); k += m - l; \
            memcpy(b + k, a + r, (size_t)(e - r) * 8); \
        } \
        T *x = a; a = b; b = x; \
    } \
    if (a != v) memcpy(v, a, (size_t)n * 8); \
    free(t); \
}
#define TN_LT(a, b) ((a) < (b))
#define TN_LTF(a, b) ((a) < (b) || ((b) != (b) && (a) == (a)))
#define TN_LTS(a, b) (tn_strcmp(a, b) < 0)
#define TN_LTU(a, b) (f(a, b) != 0)
TN_SORT(tn_sort_i, int64_t, TN_LT)
TN_SORT(tn_sort_f, double, TN_LTF)
TN_SORT(tn_sort_s, tn_str *, TN_LTS)
TN_SORT(tn_sort_u, int64_t, TN_LTU)
// kind: 0 int, 1 float, 2 str
TN void tn_sort(tn_arr *a, int64_t kind) {
    if (kind == 0) tn_sort_i(a->p, a->len, 0);
    else if (kind == 1) tn_sort_f(a->p, a->len, 0);
    else tn_sort_s(a->p, a->len, 0);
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
    int64_t len;   // live entries; first, like in arrays
    int64_t n;     // used entries, including removed ones
    int64_t cap;   // 0 or a power of two; the index has 2 * cap slots
    tn_ent *e;
    uint64_t *idx; // hash in the high half, entry number + 1 in the low half; 0 is free
    uint8_t *dead; // marks removed entries; null until one is needed
} tn_map;

__attribute__((noreturn, noinline, cold)) static void tn_no_key(int64_t k, int64_t s, int64_t line) {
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
    for (; n >= 8; n -= 8, p += 8) { memcpy(&w, p, 8); h = tn_mix(h ^ w, c); }
    w = 0;
    for (int64_t i = 0; i < n; i++) w |= (uint64_t)(uint8_t)p[i] << (8 * i);
    h = tn_mix(h ^ w, c);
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
    m->e = realloc(m->e, (size_t)cap * sizeof(tn_ent));
    if (m->dead) {
        m->dead = realloc(m->dead, (size_t)cap);
        if (m->dead) memset(m->dead + m->cap, 0, (size_t)(cap - m->cap));
        else tn_panic(10, 0, 0, 0);
    }
    uint64_t *idx = calloc((size_t)cap * 2, 8), mask = (uint64_t)cap * 2 - 1;
    if (!m->e || !idx) tn_panic(10, 0, 0, 0);
    for (int64_t i = 0; i < m->cap * 2; i++) {
        uint64_t x = m->idx[i], j = x >> 32 & mask;
        if (!x) continue;
        while (idx[j]) j = (j + 1) & mask;
        idx[j] = x;
    }
    free(m->idx);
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
