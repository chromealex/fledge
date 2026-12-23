// Fuzzer of the request parser of the http server (std/http.c), without sockets.
// It includes std/http.c, stands in for the runtime, and feeds bytes to h_requests the way h_readable does:
// whole, one byte at a time, and in random parts. The answers must be the same however the bytes come
// (but for "100 Continue" and Date), every answer must be well formed, and ASan/UBSan must stay quiet.
// Apple clang has no libFuzzer, so this is a small coverage-guided mutator of its own
// (-fsanitize-coverage=trace-pc-guard): inputs that reach new code join the corpus.
// Build and run: tests/fuzz.sh (FUZZ_SECONDS=600 for a long run).
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <time.h>

// ---- the runtime, as small as the parser needs: everything lives until the end of one input ----
static void **arena;
static size_t arena_n, arena_cap;
static void *keep(void *p) {
    if (!p) abort();
    if (arena_n == arena_cap) { arena_cap = arena_cap ? arena_cap * 2 : 1024; arena = realloc(arena, arena_cap * sizeof *arena); }
    arena[arena_n++] = p;
    return p;
}
static void arena_free(void) { for (size_t i = 0; i < arena_n; i++) free(arena[i]); arena_n = 0; }
char *tn_mark(void) { return 0; }
void tn_release(char *m) { (void)m; }
void tn_thread_new(void) {}
void tn_thread_lost(void) {}
void tn_thread_init(void) {}
int32_t tn_stopped(void) { return 0; }
int32_t tn_stoppable(void) { return 0; }
int64_t tn_monotonic(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec; }
void tn_thread_end(void) {}
void tn_fn_keep(void *f) { (void)f; }
void tn_fn_drop(void *f) { (void)f; }
const char *tn_guarded(void (*f)(void *), void *arg) { f(arg); return 0; }
int32_t tn_wait_fd(int64_t fd, int32_t want, int64_t ms) { (void)fd; (void)want; (void)ms; abort(); }
void *tn_loop_begin(void *u, int32_t (*w)(void *, void *, int64_t, int32_t), void (*n)(void *, void *, int64_t, int32_t), void (*k)(void *)) { (void)u; (void)w; (void)n; (void)k; return 0; }
void tn_loop_end(void) {}
int32_t tn_loop_run(void (*f)(void *), void *arg) { f(arg); return 1; }
void tn_loop_event(void *co, int64_t fd, int32_t got, int32_t err) { (void)co; (void)fd; (void)got; (void)err; }
int64_t tn_loop_turn(int64_t most) { return most; }
void tn_loop_tidy(void) {}
int64_t tn_loop_asleep(void) { return 0; }
int32_t tn_loop_fds(void **at, int64_t *fd, int32_t *want) { (void)at; (void)fd; (void)want; return 0; }
// capabilities (spec/permissions.md): everything is allowed here
int32_t tn_caps_limited(void) { return 0; }
void tn_cap_path(const char *path, int32_t how) { (void)path; (void)how; }
void tn_cap_net(const char *host, int32_t port, int32_t listen) { (void)host; (void)port; (void)listen; }
void tn_cap_url(const char *url, int32_t port) { (void)url; (void)port; }
int32_t tn_cap_url_ok(const char *url, int32_t port) { (void)url; (void)port; return 1; }
int32_t tn_cap_take_llm(void) { return 0; }
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen) { (void)close; (void)p; (void)gen; return 0; }
void tn_work_closed(void *p, int64_t gen) { (void)p; (void)gen; }
// the client unpacks answers with std/inflate.c; the fuzzer feeds only the server
void *fdg_inflate_new(int32_t format, int64_t limit) { (void)format; (void)limit; return 0; }
void fdg_inflate_free(void *h) { (void)h; }
int64_t fdg_inflate_step(void *h, const char *in, int64_t n, int64_t from, uint8_t *out, int64_t room, _Bool last) { (void)h; (void)in; (void)n; (void)from; (void)out; (void)room; (void)last; return 0; }
int64_t fdg_inflate_used(void *h) { (void)h; return 0; }
int32_t fdg_inflate_status(void *h) { (void)h; return 3; }
const char *fdg_inflate_what(int32_t status) { (void)status; return ""; }
void *tn_module_text(const char *s, int64_t n) {
    if (n < 0 || n > (1 << 30)) abort();
    char *p = keep(malloc((size_t)n + 4));
    int32_t k = (int32_t)n;
    memcpy(p, &k, 4);
    if (n) memcpy(p + 4, s, (size_t)n);
    return p;
}
// for the client only, which the fuzzer does not reach
char *tn_module_room_quiet(int64_t n) { (void)n; abort(); }
void tn_module_room_end(char *p, int64_t k) { (void)p; (void)k; abort(); }
void *tn_module_struct(int64_t n) { return keep(calloc(1, (size_t)n)); }
typedef struct { void *k[256], *v[256]; int n; } fmap;
void *tn_module_map(void) { return keep(calloc(1, sizeof(fmap))); }
void tn_module_map_free(void *m) { (void)m; }
void tn_module_map_set(void *mp, void *k, void *v) {
    fmap *m = mp;
    for (int i = 0; i < m->n; i++) {
        int32_t a, b;
        memcpy(&a, m->k[i], 4); memcpy(&b, k, 4);
        if (a == b && memcmp((char *)m->k[i] + 4, (char *)k + 4, (size_t)a) == 0) { m->v[i] = v; return; }
    }
    if (m->n == 256) abort(); // more headers than the parser lets through
    m->k[m->n] = k; m->v[m->n] = v; m->n++;
}
int64_t tn_module_map_entry(void *mp, int64_t i, void **k, void **v) {
    fmap *m = mp;
    if (i >= m->n) return 0;
    *k = m->k[i]; *v = m->v[i];
    return 1;
}

#include "../../std/http.c"

// The handler: echoes what it got, so that the answers show what the parser saw.
static void *echo(void *clo, void *r) {
    (void)clo;
    char t[512];
    void *m = h_get(r, RQ_METHOD), *u = h_get(r, RQ_URL), *p = h_get(r, RQ_PATH), *b = h_get(r, RQ_BODY), *hm = h_get(r, RQ_HEADERS), *k, *v;
    size_t nh = 0, hb = 0;
    for (int64_t i = 0; tn_module_map_entry(hm, i, &k, &v); i++) {
        nh++; hb += (size_t)h_len(k) + (size_t)h_len(v);
        for (int32_t j = 0; j < h_len(k); j++) { char c = h_data(k)[j]; if (c >= 'A' && c <= 'Z') abort(); } // names are lower case
    }
    int n = snprintf(t, sizeof t, "%.*s|%.*s|%.*s|%d|%zu|%zu|%08x", h_len(m) > 60 ? 60 : h_len(m), h_data(m), h_len(u) > 60 ? 60 : h_len(u),
                     h_data(u), h_len(p) > 60 ? 60 : h_len(p), h_data(p), h_len(b), nh, hb, (unsigned)h_len(b) * 2654435761u);
    // a hash of the body, so that a body cut in the wrong place shows
    uint32_t hash = 2166136261u;
    for (int32_t i = 0; i < h_len(b); i++) hash = (hash ^ (unsigned char)h_data(b)[i]) * 16777619u;
    n += snprintf(t + n, sizeof t - (size_t)n, "|%08x", hash);
    void *a = tn_module_struct(24);
    void *ah = tn_module_map();
    if (h_len(m) == 4 && memcmp(h_data(m), "HEAD", 4) == 0) tn_module_map_set(ah, tn_module_text("x-head", 6), tn_module_text("1", 1));
    h_set(a, RS_HEADERS, ah);
    h_set(a, RS_BODY, tn_module_text(t, n));
    int32_t st = 200;
    memcpy((char *)a + RS_STATUS, &st, 4);
    return a;
}
static void *echo_closure[1] = { (void *)echo };

static h_server srv;
static h_worker wk;

// Gives the bytes to a new connection in parts of the sizes in `cuts` (0: all at once). The answers, without
// Date lines and 100 Continue, in out.
static void feed(const unsigned char *d, size_t n, const size_t *cuts, size_t ncuts, h_buf *out) {
    h_conn *c = calloc(1, sizeof *c);
    h_conn_init(c);
    size_t at = 0, ci = 0;
    while (at < n && !c->closing) {
        size_t k = ncuts ? cuts[ci++ % ncuts] : n - at;
        if (k == 0) k = 1;
        if (k > n - at) k = n - at;
        h_put(&c->in, d + at, k);
        at += k;
        h_requests(c, &wk);
        if (c->in.n > srv.max_body * 2 + H_MAX_HEAD * 4) abort(); // h_serve_conn closes such connections
        arena_free();
    }
    h_eof(c, &wk);
    arena_free();
    // drop Date lines and 100 Continue; then check that it is a row of whole answers
    const char *p = c->out.p ? c->out.p : "", *e = p + c->out.n;
    while (p < e) {
        if ((size_t)(e - p) >= 25 && memcmp(p, "HTTP/1.1 100 Continue\r\n\r\n", 25) == 0) { p += 25; continue; }
        if ((size_t)(e - p) < 12 || memcmp(p, "HTTP/1.1 ", 9) != 0) { fprintf(stderr, "not an answer: %.80s\n", p); abort(); }
        const char *he = 0;
        for (const char *q = p; q + 3 < e; q++) if (memcmp(q, "\r\n\r\n", 4) == 0) { he = q + 4; break; }
        if (!he) { fprintf(stderr, "answer without end of head\n"); abort(); }
        long len = -1;
        int head = 0;
        for (const char *l = p; l < he - 2;) {
            const char *le = memchr(l, '\n', (size_t)(he - l));
            if (strncmp(l, "Date: ", 6) != 0) h_put(out, l, (size_t)(le + 1 - l));
            if (strncmp(l, "Content-Length: ", 16) == 0) len = atol(l + 16);
            if (strncmp(l, "x-head: 1", 9) == 0) head = 1;
            l = le + 1;
        }
        h_put(out, "\r\n", 2);
        if (head) len = 0;
        if (len < 0 || he + len > e) { fprintf(stderr, "answer without its body\n"); abort(); }
        h_put(out, he, (size_t)len);
        p = he + len;
    }
    h_conn_free(c);
}

static uint64_t rng = 88172645463325252ull;
static uint64_t rnd(void) { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; return rng; }

// One input through all the ways of feeding it; aborts on a difference.
static void check(const unsigned char *d, size_t n) {
    h_buf whole = {0}, bytes = {0}, parts = {0};
    srv.max_body = n & 1 ? 100 : 64 << 20; // the 413 paths too
    feed(d, n, 0, 0, &whole);
    if (n <= 4096) {
        size_t one = 1;
        feed(d, n, &one, 1, &bytes);
        if (bytes.n != whole.n || (whole.n && memcmp(bytes.p, whole.p, whole.n) != 0)) {
            fprintf(stderr, "one byte at a time differs:\n--- whole\n%.*s\n--- bytes\n%.*s\n", (int)whole.n, whole.p, (int)bytes.n, bytes.p);
            abort();
        }
    }
    size_t cuts[3] = { 1 + rnd() % (n + 1), 1 + rnd() % 64, 1 + rnd() % (n + 1) };
    feed(d, n, cuts, 3, &parts);
    if (parts.n != whole.n || (whole.n && memcmp(parts.p, whole.p, whole.n) != 0)) {
        fprintf(stderr, "parts %zu %zu %zu differ:\n--- whole\n%.*s\n--- parts\n%.*s\n", cuts[0], cuts[1], cuts[2], (int)whole.n, whole.p, (int)parts.n, parts.p);
        abort();
    }
    free(whole.p); free(bytes.p); free(parts.p);
}

// ---- coverage: one flag per edge, set by -fsanitize-coverage=trace-pc-guard ----
static uint8_t *hit;
static uint32_t nguards;
static int newcov;
void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop) {
    if (start == stop || *start) return;
    for (uint32_t *g = start; g < stop; g++) *g = ++nguards;
    hit = realloc(hit, nguards + 1);
    memset(hit, 0, nguards + 1);
}
void __sanitizer_cov_trace_pc_guard(uint32_t *g) {
    if (!*g || !hit) return;
    if (!hit[*g]) { hit[*g] = 1; newcov++; }
}

static const char *const dict[] = {
    "\r\n", "\r\n\r\n", "\n", "\r", " ", "\t", ":", ";", ",", "\0", "0\r\n\r\n", "0\r\n", "ffffffffffffffff", "7fffffff",
    "Content-Length: ", "content-length:", "Transfer-Encoding: chunked\r\n", "Transfer-Encoding: ", "chunked", "gzip, chunked",
    "chunked, gzip", "Connection: close\r\n", "Connection: keep-alive\r\n", "Expect: 100-continue\r\n", "Host: a\r\n", "Host: ",
    "HTTP/1.0", "HTTP/1.1", "HTTP/1.7", "HTTP/2.0", "GET ", "POST ", "HEAD ", "OPTIONS * ", "CONNECT a:1 ", "http://x/a?b",
    "/a?b=1", "%00", "\x7f", "\xff", "1;a=b\r\nx\r\n", "4\r\nabcd\r\n", "X: a\r\n b\r\n", "999999999999999999999", "-1", "+5",
    "0x5", "1\r\n", "Trailer: x\r\n", "a b: c\r\n",
};
static const char *const seeds[] = {
    "GET / HTTP/1.1\r\nHost: a\r\n\r\n",
    "GET /a?b=1 HTTP/1.1\r\nHost: a\r\nX-A: 7\r\n\r\nGET /2 HTTP/1.1\r\nHost: a\r\n\r\n",
    "POST /p HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nhelloGET /n HTTP/1.1\r\nHost: a\r\n\r\n",
    "POST /c HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\nT: v\r\n\r\nGET / HTTP/1.1\r\nHost: a\r\n\r\n",
    "PUT /e HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\nhi",
    "GET /old HTTP/1.0\r\nConnection: keep-alive\r\n\r\nGET /old2 HTTP/1.0\r\n\r\n",
    "HEAD /h HTTP/1.1\r\nHost: a\r\n\r\n",
    "GET http://h:8/x?y HTTP/1.1\r\nHost: z\r\n\r\n",
    "OPTIONS * HTTP/1.1\r\nHost: a\r\n\r\n",
    "\r\n\r\nGET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\nGET /after HTTP/1.1\r\n\r\n",
};

typedef struct { unsigned char *p; size_t n; } input;
static input *corpus;
static size_t ncorpus;
static void add(const unsigned char *d, size_t n) {
    corpus = realloc(corpus, (ncorpus + 1) * sizeof *corpus);
    corpus[ncorpus].p = malloc(n ? n : 1);
    memcpy(corpus[ncorpus].p, d, n);
    corpus[ncorpus++].n = n;
}

static size_t mutate(unsigned char *d, size_t n, size_t cap) {
    int times = 1 + (int)(rnd() % 4);
    while (times--) {
        size_t at = n ? rnd() % (n + 1) : 0;
        switch (rnd() % 9) {
        case 0: if (n) d[rnd() % n] ^= (unsigned char)(1 << (rnd() % 8)); break;
        case 1: if (n) d[rnd() % n] = (unsigned char)rnd(); break;
        case 2: if (n > 1) { size_t k = 1 + rnd() % (n - at < 16 ? n - at + 1 : 16); if (at + k > n) k = n - at; memmove(d + at, d + at + k, n - at - k); n -= k; } break;
        case 3: case 4: case 5: { // a word of the dictionary
            const char *w = dict[rnd() % (sizeof dict / sizeof *dict)];
            size_t k = strlen(w) ? strlen(w) : 1;
            if (n + k > cap) break;
            memmove(d + at + k, d + at, n - at); memcpy(d + at, w, k); n += k;
            break;
        }
        case 6: { // a piece of another input
            input *o = &corpus[rnd() % ncorpus];
            if (!o->n) break;
            size_t s = rnd() % o->n, k = 1 + rnd() % (o->n - s);
            if (n + k > cap) break;
            memmove(d + at + k, d + at, n - at); memcpy(d + at, o->p + s, k); n += k;
            break;
        }
        case 7: { // a digit changed: lengths and chunk sizes
            for (size_t i = 0; i < n; i++) { size_t j = (at + i) % n; if (d[j] >= '0' && d[j] <= '9') { d[j] = (unsigned char)('0' + rnd() % 10); break; } }
            break;
        }
        case 8: { // a part repeated: many headers, many requests
            if (!n) break;
            size_t s = rnd() % n, k = 1 + rnd() % (n - s);
            int r = 1 + (int)(rnd() % 8);
            while (r-- && n + k <= cap) { memmove(d + at + k, d + at, n - at); memmove(d + at, d + s + (s >= at ? k : 0), k); n += k; }
            break;
        }
        }
    }
    return n;
}

// Inputs that are too big to mutate: limits of the head, of the number of headers, and of chunk sizes.
static void big_cases(void) {
    h_buf b = {0};
    h_puts(&b, "GET / HTTP/1.1\r\nHost: a\r\nX: ");
    for (int i = 0; i < 70000; i++) h_put(&b, "a", 1);
    h_puts(&b, "\r\n\r\n");
    check((unsigned char *)b.p, b.n);
    b.n = 0;
    h_puts(&b, "GET / HTTP/1.1\r\nHost: a\r\n");
    for (int i = 0; i < 300; i++) h_printf(&b, "X-%d: %d\r\n", i, i);
    h_puts(&b, "\r\n");
    check((unsigned char *)b.p, b.n);
    b.n = 0;
    h_puts(&b, "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n");
    for (int i = 0; i < 3000; i++) h_puts(&b, "1\r\nx\r\n");
    h_puts(&b, "0\r\n\r\n");
    check((unsigned char *)b.p, b.n);
    const char *odd[] = { "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffffff\r\n",
                          "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n10000000000000001\r\nx\r\n0\r\n\r\n",
                          "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 99999999999999999999999\r\n\r\n",
                          "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 67108865\r\n\r\n" };
    for (size_t i = 0; i < sizeof odd / sizeof *odd; i++) check((const unsigned char *)odd[i], strlen(odd[i]));
    free(b.p);
}

int main(int argc, char **argv) {
    double seconds = argc > 1 ? atof(argv[1]) : 5;
    if (argc > 2) rng = strtoull(argv[2], 0, 10) | 1;
    srv.handler = (h_handler)echo_closure;
    wk.srv = &srv;
    h_server_defaults(&srv);
    for (size_t i = 0; i < sizeof seeds / sizeof *seeds; i++) { add((const unsigned char *)seeds[i], strlen(seeds[i])); check(corpus[i].p, corpus[i].n); }
    big_cases();
    enum { CAP = 8192 };
    unsigned char *d = malloc(CAP);
    struct timespec t0, t1;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    long runs = 0;
    for (;; runs++) {
        if ((runs & 255) == 0) {
            clock_gettime(CLOCK_MONOTONIC, &t1);
            if ((double)(t1.tv_sec - t0.tv_sec) + (double)(t1.tv_nsec - t0.tv_nsec) / 1e9 > seconds) break;
        }
        input *base = &corpus[rnd() % ncorpus];
        memcpy(d, base->p, base->n);
        size_t n = mutate(d, base->n, CAP);
        newcov = 0;
        check(d, n);
        if (newcov) add(d, n);
    }
    uint32_t covered = 0;
    for (uint32_t i = 1; i <= nguards; i++) covered += hit[i];
    printf("fuzz: %ld inputs, corpus %zu, edges reached %u of %u\n", runs, ncorpus, covered, nguards);
    free(d); // LeakSanitizer on Linux checks at exit
    return 0;
}
