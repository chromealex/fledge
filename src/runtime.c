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
    if (a < 0 || a > b) tn_panic(106, line, a, b);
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
