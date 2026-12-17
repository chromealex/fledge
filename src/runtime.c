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
            if (!u) { memcpy(out + k, "\\ufffd", 6); k += 6; }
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
    char m[256];
    switch (code) {
    case 1: snprintf(m, sizeof m, "index %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 2: snprintf(m, sizeof m, "division by zero"); break;
    case 3: snprintf(m, sizeof m, "division overflow: smallest int divided by -1"); break;
    case 4: snprintf(m, sizeof m, "pop from an empty array"); break;
    case 5: snprintf(m, sizeof m, "array size %lld is negative or too large", (long long)a); break;
    case 6: snprintf(m, sizeof m, "slice end %lld is out of range for length %lld", (long long)a, (long long)b); break;
    case 11: snprintf(m, sizeof m, "slice start %lld is out of range for end %lld", (long long)a, (long long)b); code = 6; break;
    case 7: snprintf(m, sizeof m, "chr needs a byte from 0 to 255, got %lld", (long long)a); break;
    case 10: snprintf(m, sizeof m, "out of memory"); break;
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

static char tn_buf[1 << 16]; // buffer of stdout
#define TN_R009 "{\"code\":\"R009\",\"message\":\"stack overflow: recursion is too deep\"}"
static void tn_segv(int s) {
    (void)s;
    if (tn_catching) { memcpy(tn_err, TN_R009, sizeof TN_R009); longjmp(tn_jmp, 1); }
    // stdio is not safe here, so write what the program has printed so far by hand
    size_t n = __fpending(stdout), k = 0;
    while (k < n) { ssize_t w = write(1, tn_buf + k, n - k); if (w <= 0) break; k += (size_t)w; }
    static const char m[] = "{\"ok\":false,\"runtime_error\":" TN_R009 "}\n";
    ssize_t r = write(2, m, sizeof m - 1); (void)r;
    _exit(101);
}
TN void tn_init(void) {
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
    if (a < 0 || a > b) tn_panic(11, line, a, b);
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
