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
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <ucontext.h>

#ifndef TN
#define TN
#define TN_INLINE
#else
#define TN_INLINE TN __attribute__((always_inline)) inline
#endif

// No text or array is longer than INT32_MAX, so that its length is an int in Fledge.
typedef struct { int32_t len; char d[]; } tn_str;
typedef struct { int32_t len, cap; void *p; } tn_arr;

// How the items of an array are stored; `kind` below is a number from this list, as given by Ty::kind().
// The functions that end in _NAME work on items of that kind. Generated C calls them directly.
#define TN_INTS(X) X(i8, int8_t, 0) X(u8, uint8_t, 1) X(i16, int16_t, 2) X(u16, uint16_t, 3) \
    X(i32, int32_t, 4) X(u32, uint32_t, 5) X(i64, int64_t, 6) X(u64, uint64_t, 7)
#define TN_FLOATS(X) X(f32, float, 8) X(f64, double, 9)
#define TN_STR 10
typedef __int128 tn_i128 __attribute__((aligned(8)));
typedef unsigned __int128 tn_u128 __attribute__((aligned(8)));
#define TN_WIDE(X) X(i128, tn_i128, 11) X(u128, tn_u128, 12)
#define TN_I128_MIN ((tn_i128)((tn_u128)1 << 127))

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
            if (!u) { memcpy(out + k, "\xEF\xBF\xBD", 3); k += 3; }
            else { memcpy(out + k, s + i, (size_t)u); k += (size_t)u; i += u - 1; }
        }
    }
    out[k] = 0;
}

// In a program of several files, lines count through all of them. This table has a line of text for each file:
// the number of lines before it and its name in quotes. Generated code and the functions below know only the
// line, and its file is looked up here when there is an error.
static const char *tn_files;
TN void tn_set_files(const char *t) { tn_files = t; }
static void tn_place(void) {
    char *at = strstr(tn_err, "\"line\":"), *end; // quotes inside of texts have a backslash
    if (!tn_files || !at) return;
    long long line = strtoll(at + 7, &end, 10), first = 0;
    const char *name = 0;
    for (const char *p = tn_files; *p;) {
        char *q;
        long long n = strtoll(p, &q, 10);
        if (n >= line) break;
        first = n; name = q + 1;
        p = strchr(q, '\n') + 1;
    }
    char rest[sizeof tn_err], new[sizeof tn_err];
    strcpy(rest, end);
    if (!name) return;
    int k = snprintf(new, sizeof new, "\"file\":%.*s,\"line\":%lld%s", (int)(strchr(name, '\n') - name), name, line - first, rest);
    if (k < (int)(sizeof tn_err - (size_t)(at - tn_err))) memcpy(at, new, (size_t)k + 1);
}

__attribute__((noreturn, noinline, cold)) static void tn_raise(void) {
    tn_place();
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
    case 106: snprintf(m, sizeof m, "slice start %lld is out of range for end %lld", (long long)a, (long long)b); code = 6; break;
    case 7: snprintf(m, sizeof m, "chr needs a byte from 0 to 255, got %lld", (long long)a); break;
    case 10: snprintf(m, sizeof m, "out of memory"); break;
    case 17: case 117: {
        static const char *const names[] = { "i8", "u8", "i16", "u16", "int", "u32", "long", "u64" };
        snprintf(m, sizeof m, code == 17 ? "%lld does not fit in %s" : "%llu does not fit in %s", (long long)a, names[b]); code = 17; break;
    }
    case 217: snprintf(m, sizeof m, "int overflow: the result does not fit in 32 bits; use long"); code = 17; break;
    case 13: snprintf(m, sizeof m, "min or max of an empty array"); break;
    case 112: snprintf(m, sizeof m, "replace needs a text to look for that is not empty"); code = 12; break;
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
// Generated machine code stops with an illegal instruction when an int overflows and for other errors whose
// message needs no values. The compiler gives a table of these places, see trap_table in clif.rs.
typedef struct { char *start; uint32_t n, first; } tn_fn;
static const char *tn_traps;
TN void tn_set_traps(const char *t) { tn_traps = t; }
static void tn_ill(int s, siginfo_t *i, void *u) {
#if defined(__x86_64__)
    char *pc = (char *)((ucontext_t *)u)->uc_mcontext.gregs[REG_RIP];
#elif defined(__aarch64__)
    char *pc = (char *)((ucontext_t *)u)->uc_mcontext.pc;
#else
    char *pc = i->si_addr;
#endif
    int64_t n = 0;
    if (tn_traps) memcpy(&n, tn_traps, 8);
    const tn_fn *f = (const tn_fn *)(tn_traps + 8);
    const uint32_t *t = (const uint32_t *)(f + n);
    for (; n--; f++)
        for (uint32_t k = 0; pc >= f->start && k < f->n; k++) {
            const uint32_t *x = t + 2 * (f->first + k);
            if (pc == f->start + x[0]) tn_panic(x[1] >> 24, x[1] & 0xFFFFFF, 0, 0);
        }
    (void)i;
    signal(s, SIG_DFL); // not ours: happens again and kills the program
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
    sa.sa_sigaction = tn_ill; sa.sa_flags |= SA_SIGINFO;
    sigaction(SIGILL, &sa, 0);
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

static inline tn_str *tn_text(int64_t n) {
    if (__builtin_expect(n > INT32_MAX, 0)) tn_panic(10, 0, 0, 0);
    tn_str *r = tn_alloc(4 + n); r->len = (int32_t)n; return r;
}
static tn_str *tn_mk(const char *s, int64_t n) {
    tn_str *r = tn_text(n); if (n) memcpy(r->d, s, (size_t)n); return r;
}
TN tn_str *tn_concat(tn_str *a, tn_str *b) {
    tn_str *r = tn_text((int64_t)a->len + b->len);
    memcpy(r->d, a->d, (size_t)a->len); memcpy(r->d + a->len, b->d, (size_t)b->len); return r;
}
TN int64_t tn_streq(tn_str *a, tn_str *b) { return a->len == b->len && memcmp(a->d, b->d, (size_t)a->len) == 0; }
TN tn_str *tn_slice(tn_str *s, int64_t a, int64_t b, int64_t line) {
    if (b < 0 || b > s->len) tn_panic(6, line, b, s->len);
    if (a < 0 || a > b) tn_panic(106, line, a, b);
    return tn_mk(s->d + a, b - a);
}
TN tn_str *tn_chr(int64_t c, int64_t line) { if (c < 0 || c > 255) tn_panic(7, line, c, 0); char x = (char)c; return tn_mk(&x, 1); }

// word number i of names with spaces in between: the name of a variant
TN tn_str *tn_name(tn_str *names, int64_t i) {
    const char *s = names->d, *end = s + names->len;
    while (i--) s = (const char *)memchr(s, ' ', (size_t)(end - s)) + 1;
    const char *z = memchr(s, ' ', (size_t)(end - s));
    return tn_mk(s, (z ? z : end) - s);
}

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
TN tn_str *tn_str_u64(uint64_t x) { char b[32]; return tn_mk(b, sprintf(b, "%llu", (unsigned long long)x)); }
static int tn_fmt_128(char *b, tn_u128 x, int neg) {
    char t[40];
    int n = 0, k = 0;
    if (neg) { b[k++] = '-'; x = 0 - x; }
    do t[n++] = (char)('0' + (int)(x % 10)); while (x /= 10);
    while (n) b[k++] = t[--n];
    b[k] = 0;
    return k;
}
TN tn_str *tn_str_i128(tn_i128 x) { char b[48]; return tn_mk(b, tn_fmt_128(b, (tn_u128)x, x < 0)); }
TN tn_str *tn_str_u128(tn_u128 x) { char b[48]; return tn_mk(b, tn_fmt_128(b, x, 0)); }
// int(x) and long(x) of an i128 or u128 that does not fit
__attribute__((noreturn, noinline, cold)) TN void tn_no_fit(tn_u128 x, int64_t neg, int64_t kind, int64_t line) {
    char b[48];
    tn_fmt_128(b, x, (int)neg);
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R017\",\"message\":\"%s does not fit in %s\",\"line\":%lld}", b, kind == 4 ? "int" : "long", (long long)line);
    tn_raise();
}
// a map entry has 8 bytes for the value, so it points to one of these
TN tn_i128 *tn_box(tn_i128 x) { tn_i128 *p = tn_alloc(16); *p = x; return p; }
TN double tn_i128_f(tn_i128 x) { return (double)x; }
TN double tn_u128_f(tn_u128 x) { return (double)x; }
// op: 0 division, 1 remainder
TN tn_i128 tn_div_i128(tn_i128 a, tn_i128 b, int64_t op, int64_t line) {
    if (b == 0) tn_panic(2, line, 0, 0);
    if (b == -1 && a == TN_I128_MIN) tn_panic(3, line, 0, 0);
    return op ? a % b : a / b;
}
TN tn_u128 tn_div_u128(tn_u128 a, tn_u128 b, int64_t op, int64_t line) {
    if (b == 0) tn_panic(2, line, 0, 0);
    return op ? a % b : a / b;
}
TN tn_str *tn_str_float(double x) { char b[64]; return tn_mk(b, tn_fmt(b, x)); }
TN tn_str *tn_str_bool(int64_t x) { return x ? tn_mk("true", 4) : tn_mk("false", 5); }
TN void tn_print(tn_str *s) { fwrite(s->d, 1, (size_t)s->len, tn_o()); fputc('\n', tn_o()); }
TN void tn_print_int(int64_t x) { fprintf(tn_o(), "%lld\n", (long long)x); }
TN void tn_print_u64(uint64_t x) { fprintf(tn_o(), "%llu\n", (unsigned long long)x); }
TN void tn_print_float(double x) { char b[64]; tn_fmt(b, x); fprintf(tn_o(), "%s\n", b); }
TN void tn_print_bool(int64_t x) { fputs(x ? "true\n" : "false\n", tn_o()); }

TN tn_arr *tn_arr_new(int64_t n, int64_t size, int64_t line) {
    if (n < 0 || n > INT32_MAX) tn_panic(5, line, n, 0);
    tn_arr *a = tn_alloc(sizeof(tn_arr)); a->len = a->cap = (int32_t)n; a->p = 0;
    if (n) { a->p = malloc((size_t)(n * size)); if (!a->p) tn_panic(10, line, 0, 0); }
    return a;
}
__attribute__((noinline)) static tn_arr *tn_arr_fill_with(int64_t n, const void *x, int64_t size, int64_t line) {
    tn_arr *a = tn_arr_new(n, size, line);
    if (n) memcpy(a->p, x, (size_t)size);
    // copies what is there, up to 4 KB at a time
    for (int64_t k = size, end = n * size; k < end;) {
        int64_t m = k < 4096 ? k : 4096 / size * size;
        if (m > end - k) m = end - k;
        memcpy((char *)a->p + k, a->p, (size_t)m); k += m;
    }
    return a;
}
// array(n, value); x is the address of one item. Inlined, so that clang knows the length and can leave out checks.
TN_INLINE tn_arr *tn_arr_fill(int64_t n, const void *x, int64_t size, int64_t line) {
    uint64_t b[2] = { 0, 0 };
    memcpy(b, x, (size_t)size);
    if (n <= 0 || n > INT32_MAX || (b[0] | b[1])) return tn_arr_fill_with(n, x, size, line);
    tn_arr *a = tn_alloc(sizeof(tn_arr)); a->len = a->cap = (int32_t)n;
    a->p = calloc((size_t)n, (size_t)size); if (!a->p) tn_panic(10, line, 0, 0);
    return a;
}
__attribute__((noinline)) TN void tn_grow(tn_arr *a, int64_t size) {
    if (a->cap == INT32_MAX) tn_panic(10, 0, 0, 0);
    a->cap = a->cap > INT32_MAX / 2 ? INT32_MAX : a->cap ? a->cap * 2 : 8;
    a->p = realloc(a->p, (size_t)a->cap * (size_t)size);
    if (!a->p) tn_panic(10, 0, 0, 0);
}

// ---- program arguments, files, standard input, text to number, exit ----

// Error whose message is: before `text` after. Long text is shortened.
__attribute__((noreturn, noinline, cold)) static void tn_fail(int code, int64_t line, const char *before, tn_str *t, const char *after) {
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
    if (n > INT32_MAX) tn_panic(10, line, 0, 0);
    tn_str *q = realloc(r, 8 + n);
    if (q) r = q;
    r->len = (int32_t)n;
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

static int tn_space(char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; }
static void tn_trim(tn_str *s, const char **a, const char **z) {
    *a = s->d; *z = s->d + s->len;
    while (*a < *z && tn_space(**a)) ++*a;
    while (*a < *z && tn_space((*z)[-1])) --*z;
}
static const char *tn_digits(const char *a, const char *z) { while (a < z && *a >= '0' && *a <= '9') a++; return a; }
// both return 0 when fine, 1 when the text is not a number, 2 when out of range
// type: 0 int, 1 long, 2 u64
static int tn_scan_int(tn_str *s, int64_t type, int64_t *out) {
    const char *a, *z;
    tn_trim(s, &a, &z);
    int neg = a < z && *a == '-', big = 0;
    if (a < z && (*a == '-' || *a == '+')) a++;
    if (a == z || tn_digits(a, z) != z) return 1;
    uint64_t v = 0;
    for (; a < z; a++) big |= __builtin_mul_overflow(v, 10, &v) | __builtin_add_overflow(v, (uint64_t)(*a - '0'), &v);
    uint64_t most = type == 0 ? INT32_MAX : type == 1 ? INT64_MAX : UINT64_MAX;
    if (big || v > (neg ? type == 2 ? 0 : most + 1 : most)) return 2;
    *out = (int64_t)(neg ? 0 - v : v);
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
    char small[64], *b = small; // strtod needs a closing NUL
    size_t len = (size_t)(z - a);
    if (len >= sizeof small && !(b = malloc(len + 1))) tn_panic(10, line, 0, 0);
    memcpy(b, a, len); b[len] = 0;
    *out = strtod(b, 0);
    if (b != small) free(b);
    return *out - *out != 0 ? 2 : 0;
}
TN int64_t tn_parse_int(tn_str *s, int64_t type, int64_t line) {
    int64_t v = 0;
    int r = tn_scan_int(s, type, &v);
    if (r) {
        char why[32];
        sprintf(why, " is %s %s", r == 1 ? "not a valid" : "out of range for", type == 0 ? "int" : type == 1 ? "long" : "u64");
        tn_fail(15, line, "", s, why);
    }
    return v;
}
TN double tn_parse_float(tn_str *s, int64_t line) {
    double v = 0;
    int r = tn_scan_float(s, &v, line);
    if (r) tn_fail(15, line, "", s, r == 1 ? " is not a valid float" : " is out of range for float");
    return v;
}
TN int64_t tn_is_int(tn_str *s, int64_t type) { int64_t v; return tn_scan_int(s, type, &v) == 0; }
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
    for (int64_t i = 0; i < a->len; i++) n += (int64_t)v[i]->len + (i ? sep->len : 0);
    tn_str *r = tn_text(n);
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
#define TN_X(N, T, K) TN_SORT(tn_sort_##N, T, TN_LT)
TN_INTS(TN_X) TN_WIDE(TN_X)
#undef TN_X
#define TN_X(N, T, K) TN_SORT(tn_sort_##N, T, TN_LTF)
TN_FLOATS(TN_X)
#undef TN_X
TN_SORT(tn_sort_str, tn_str *, TN_LTS)
TN_SORT(tn_sort_by4, int32_t, TN_LTU)
TN_SORT(tn_sort_by8, int64_t, TN_LTU)
TN void tn_sort(tn_arr *a, int64_t kind) {
    switch (kind) {
#define TN_X(N, T, K) case K: tn_sort_##N(a->p, a->len, 0); break;
    TN_INTS(TN_X) TN_FLOATS(TN_X) TN_WIDE(TN_X)
#undef TN_X
    default: tn_sort_str(a->p, a->len, 0);
    }
}
// Sorts a copy, because f is Fledge code that may change the array. Items have 4 or 8 bytes.
TN void tn_sort_by(tn_arr *a, uint8_t (*f)(int64_t, int64_t), int64_t size) {
    int64_t n = a->len;
    if (n < 2) return;
    void *v = malloc((size_t)(n * size));
    if (!v) tn_panic(10, 0, 0, 0);
    memcpy(v, a->p, (size_t)(n * size));
    if (size == 4) tn_sort_by4(v, n, f); else tn_sort_by8(v, n, f);
    if (a->len < n) n = a->len;
    memcpy(a->p, v, (size_t)(n * size));
    free(v);
}

// Maps: entries in insertion order plus an open-addressing index with linear probing.
// Values are read and written only by generated code, with their own type.
typedef struct { int64_t key, val; } tn_ent;
typedef struct {
    int32_t len;   // live entries; first, like in arrays
    int64_t n;     // used entries, including removed ones
    int64_t cap;   // 0 or a power of two; the index has 2 * cap slots
    tn_ent *e;
    uint64_t *idx; // hash in the high half, entry number + 1 in the low half; 0 is free
    uint8_t *dead; // marks removed entries; null until one is needed
} tn_map;

__attribute__((noreturn, noinline, cold)) static void tn_no_key(int64_t k, int64_t s, int64_t line) {
    char b[1200];
    if (s == 1) {
        tn_str *x = (tn_str *)k;
        int64_t n = x->len;
        if (n > 180) for (n = 180; n > 0 && (x->d[n] & 0xC0) == 0x80;) n--;
        tn_json_str(b, sizeof b, x->d, n);
        if (n < x->len) strcat(b, "...");
    } else sprintf(b, s == 2 ? "%llu" : "%lld", (long long)k);
    const char *q = s == 1 ? "\\\"" : "";
    snprintf(tn_err, sizeof tn_err, "{\"code\":\"R011\",\"message\":\"key %s%s%s is not in the map\",\"line\":%lld}", q, b, q, (long long)line);
    tn_raise();
}
static inline uint64_t tn_mix(uint64_t a, uint64_t b) { unsigned __int128 r = (unsigned __int128)a * b; return (uint64_t)r ^ (uint64_t)(r >> 64); }
static inline uint32_t tn_hash(int64_t k, int64_t s) {
    const uint64_t c = 0x9E3779B97F4A7C15u;
    if (s != 1) { uint64_t x = (uint64_t)k; return (uint32_t)(((x ^ x >> 32) * c) >> 32); }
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
            if (q == k || (s == 1 && tn_streq((tn_str *)q, (tn_str *)k))) return (int64_t)i;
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
    if (cap > (int64_t)1 << 30) tn_panic(10, 0, 0, 0);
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
// s in these functions: 1 when keys are strings, 2 when they are u64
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
// integer or string i of p as a map key
static inline int64_t tn_get(const void *p, int64_t i, int64_t kind) {
    switch (kind) {
#define TN_X(N, T, K) case K: return (int64_t)((const T *)p)[i];
    TN_INTS(TN_X)
#undef TN_X
    default: return (int64_t)((tn_str *const *)p)[i];
    }
}
static inline int64_t tn_size(int64_t kind) { return kind < 2 ? 1 : kind < 4 ? 2 : kind < 6 || kind == 8 ? 4 : 8; }
TN tn_arr *tn_map_keys(tn_map *m, int64_t kind, int64_t line) {
    int64_t j = 0;
    tn_arr *a = tn_arr_new(m->len, tn_size(kind), line);
    for (int64_t i = 0; i < m->n; i++) {
        if (m->dead && m->dead[i]) continue;
        int64_t k = m->e[i].key;
        switch (kind) {
#define TN_X(N, T, K) case K: ((T *)a->p)[j++] = (T)k; break;
        TN_INTS(TN_X)
#undef TN_X
        default: ((tn_str **)a->p)[j++] = (tn_str *)k;
        }
    }
    return a;
}

// ---- more array and string functions ----

static inline double tn_f(int64_t bits) { double x; memcpy(&x, &bits, 8); return x; }
static inline int64_t tn_bits(double x) { int64_t b; memcpy(&b, &x, 8); return b; }
// op: 0 sum, 1 min, 2 max. The result is raw bits: a long, a u64 or a double.
#define TN_X(N, T, SUM, OUT, BITS) \
TN OUT tn_fold_##N(tn_arr *a, int64_t op, int64_t line) { \
    int64_t n = a->len; T *p = a->p; \
    if (op == 0) { SUM s = 0; for (int64_t i = 0; i < n; i++) s += (SUM)p[i]; return BITS(s); } \
    if (n == 0) tn_panic(13, line, 0, 0); \
    T r = p[0]; \
    if (op == 1) { for (int64_t i = 1; i < n; i++) r = p[i] < r ? p[i] : r; } \
    else for (int64_t i = 1; i < n; i++) r = p[i] > r ? p[i] : r; \
    return BITS(r); \
}
#define TN_Y(N, T, K) TN_X(N, T, uint64_t, int64_t, (int64_t))
TN_INTS(TN_Y)
#undef TN_Y
#define TN_Y(N, T, K) TN_X(N, T, tn_u128, T, (T))
TN_WIDE(TN_Y)
#undef TN_Y
#define TN_Y(N, T, K) TN_X(N, T, double, int64_t, tn_bits)
TN_FLOATS(TN_Y)
#undef TN_Y
#undef TN_X
TN int64_t tn_fold(tn_arr *a, int64_t op, int64_t kind, int64_t line) {
    switch (kind) {
#define TN_X(N, T, K) case K: return tn_fold_##N(a, op, line);
    TN_INTS(TN_X) TN_FLOATS(TN_X)
#undef TN_X
    default: __builtin_unreachable();
    }
}
TN tn_arr *tn_range(int64_t a, int64_t b, int64_t line) {
    int64_t n = b > a ? b - a : 0;
    tn_arr *r = tn_arr_new(n, 4, line);
    for (int32_t i = 0, *p = r->p; i < n; i++) p[i] = (int32_t)(a + i);
    return r;
}
// copies one item
static inline void tn_move(void *to, const void *from, int64_t size) {
    switch (size) {
    case 1: memcpy(to, from, 1); break;
    case 2: memcpy(to, from, 2); break;
    case 4: memcpy(to, from, 4); break;
    case 8: memcpy(to, from, 8); break;
    default: memcpy(to, from, 16);
    }
}
TN void tn_reverse(tn_arr *a, int64_t size) {
    char *p = a->p, *q = p + (int64_t)a->len * size, x[16];
    if (a->len > 1) while ((q -= size) > p) { tn_move(x, p, size); tn_move(p, q, size); tn_move(q, x, size); p += size; }
}
TN tn_arr *tn_unique(tn_arr *a, int64_t kind, int64_t line) {
    tn_map *m = tn_map_new(0);
    for (int64_t i = 0; i < a->len; i++) tn_map_put(m, tn_get(a->p, i, kind), kind == TN_STR);
    tn_arr *r = tn_map_keys(m, kind, line);
    free(m->e); free(m->idx);
    return r;
}
// x is raw bits: a long, a u64, a double or a string
#define TN_X(N, T, K) \
TN int64_t tn_contains_##N(tn_arr *a, int64_t x) { \
    T y = (T)x, *p = a->p; \
    if ((int64_t)y != x) return 0; \
    if (sizeof(T) == 1) return a->len && memchr(p, (int)x, (size_t)a->len); \
    for (int64_t i = 0; i < a->len; i++) if (p[i] == y) return 1; \
    return 0; \
}
TN_INTS(TN_X)
#undef TN_X
#define TN_X(N, T, K) \
TN int64_t tn_contains_##N(tn_arr *a, int64_t x) { \
    double y = tn_f(x); T *p = a->p; \
    for (int64_t i = 0; i < a->len; i++) if (p[i] == y) return 1; \
    return 0; \
}
TN_FLOATS(TN_X)
#undef TN_X
TN int64_t tn_contains_i128(tn_arr *a, tn_i128 x) {
    tn_i128 *p = a->p;
    for (int64_t i = 0; i < a->len; i++) if (p[i] == x) return 1;
    return 0;
}
TN int64_t tn_contains_str(tn_arr *a, int64_t x) {
    tn_str **p = a->p;
    for (int64_t i = 0; i < a->len; i++) if (tn_streq(p[i], (tn_str *)x)) return 1;
    return 0;
}
TN int64_t tn_contains(tn_arr *a, int64_t x, int64_t kind) {
    switch (kind) {
#define TN_X(N, T, K) case K: return tn_contains_##N(a, x);
    TN_INTS(TN_X) TN_FLOATS(TN_X)
#undef TN_X
    default: return tn_contains_str(a, x);
    }
}
TN tn_str *tn_replace(tn_str *s, tn_str *from, tn_str *to, int64_t line) {
    if (from->len == 0) tn_panic(112, line, 0, 0);
    int64_t n = 0, i = 0, k;
    for (; (k = tn_find_from(s, i, from)) >= 0; i = k + from->len) n++;
    if (!n) return s;
    tn_str *r = tn_text(s->len + n * ((int64_t)to->len - from->len));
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
    tn_str *r = tn_mk(s->d, s->len);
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

// sort_by with keys[i] as the key of a[i]: int, long, u64, float or str, stored as `kind`. An item has `size` bytes.
typedef struct { int64_t k, v; } tn_pair;
#define TN_KI(x, y) ((x).k < (y).k)
#define TN_KF(x, y) TN_LTF(tn_f((x).k), tn_f((y).k))
#define TN_KS(x, y) (tn_strcmp((tn_str *)(x).k, (tn_str *)(y).k) < 0)
TN_SORT(tn_sort_ki, tn_pair, TN_KI)
TN_SORT(tn_sort_kf, tn_pair, TN_KF)
TN_SORT(tn_sort_ks, tn_pair, TN_KS)
TN void tn_sort_keys(tn_arr *a, int64_t size, tn_arr *keys, int64_t kind) {
    int64_t n = a->len < keys->len ? a->len : keys->len; // the key function may have changed the array
    if (n < 2) return;
    tn_pair *v = malloc((size_t)n * sizeof *v);
    char *p = a->p, *old = 0; // an item that does not fit in a pair stays in a copy
    if (size > 8 && (old = malloc((size_t)(n * size)))) memcpy(old, p, (size_t)(n * size));
    if (!v || (size > 8 && !old)) tn_panic(10, 0, 0, 0);
    for (int64_t i = 0; i < n; i++) {
        v[i].k = kind == 9 ? tn_bits(((double *)keys->p)[i]) : tn_get(keys->p, i, kind);
        if (kind == 7) v[i].k ^= INT64_MIN; // the order of a u64 as one of a long
        if (old) v[i].v = i; else tn_move(&v[i].v, p + i * size, size);
    }
    if (kind == 9) tn_sort_kf(v, n, 0);
    else if (kind == TN_STR) tn_sort_ks(v, n, 0);
    else tn_sort_ki(v, n, 0);
    for (int64_t i = 0; i < n; i++) tn_move(p + i * size, old ? old + v[i].v * size : (char *)&v[i].v, size);
    free(v); free(old);
}

// sort_by with an inline (a, b) => bool. Generated code asks for the next pair and answers whether x comes
// before y, so the function needs no closure. It sorts a copy, because the function may change the array.
typedef struct { char *x, *y, *v, *t; tn_arr *a; int64_t size, n, w, l, m, r, e, k; } tn_sorter;
TN tn_sorter *tn_sorter_new(tn_arr *a, int64_t size) {
    tn_sorter *q = tn_alloc(sizeof *q);
    memset(q, 0, sizeof *q);
    q->a = a; q->n = a->len; q->w = 1; q->size = size;
    if (q->n < 2) return q;
    q->v = malloc((size_t)(q->n * size) * 2);
    if (!q->v) tn_panic(10, 0, 0, 0);
    q->t = q->v + q->n * size;
    memcpy(q->v, a->p, (size_t)(q->n * size));
    return q;
}
// merges v[l..m] and v[m..e] into t from k on; returns 0 when everything is sorted. x and y point to items.
TN int64_t tn_sorter_next(tn_sorter *q, int64_t yes) {
    int64_t z = q->size;
    if (q->n < 2) return 0;
    if (q->l < q->m) { // an answer is due; no branch on it, because it is hard to predict
        yes = yes != 0;
        tn_move(q->t + z * q->k++, q->v + z * (q->l + (q->r - q->l) * yes), z);
        q->r += yes; q->l += !yes;
    }
    for (;;) {
        if (q->l < q->m && q->r < q->e) { q->x = q->v + z * q->r; q->y = q->v + z * q->l; return 1; }
        while (q->l < q->m) tn_move(q->t + z * q->k++, q->v + z * q->l++, z);
        while (q->r < q->e) tn_move(q->t + z * q->k++, q->v + z * q->r++, z);
        if (q->e == q->n) {
            char *x = q->v; q->v = q->t; q->t = x;
            q->w *= 2; q->e = 0;
            if (q->w >= q->n) break;
        }
        q->l = q->k = q->e;
        q->m = q->r = q->l + q->w < q->n ? q->l + q->w : q->n;
        q->e = q->m + q->w < q->n ? q->m + q->w : q->n;
    }
    if (q->a->len < q->n) q->n = q->a->len;
    if (q->n) memcpy(q->a->p, q->v, (size_t)(q->n * z));
    free(q->v < q->t ? q->v : q->t);
    q->n = 0;
    return 0;
}
