// C side of the standard module `http` (std/http.fdg): a client on libcurl and an HTTP/1.1 server.
// How threads and memory work: spec/concurrency.md. The server keeps one event loop per thread (kqueue on macOS,
// epoll on Linux) and calls the handler on that thread; the request's memory is given back after the answer.
// libcurl is opened with dlopen when the first request is made, so programs without one need no libcurl.
#ifdef _WIN32
// Windows: not ported yet (the server needs sockets with IOCP or select, the client libcurl through LoadLibrary).
// Every call fails with this message, so that programs that use the module still build.
#include <stdint.h>
#include <string.h>
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);
void *tn_module_map(void);
static const char h_no[] = "the http module is not available on Windows yet";
static void h_set(void *o, int off, void *p) { memcpy((char *)o + off, &p, 8); }
static void *h_no_text(void) { return tn_module_text(h_no, (int64_t)strlen(h_no)); }
// struct _Reply { status: int, headers: {str: str}, body: str, error: str }: headers 0, body 8, error 16, status 24
void *fdg_http_send(void *r) {
    (void)r;
    void *o = tn_module_struct(28);
    h_set(o, 0, tn_module_map()); h_set(o, 8, tn_module_text("", 0)); h_set(o, 16, h_no_text());
    return o;
}
// struct _Opened { _id: long, status: int, headers: {str: str}, error: str }: _id 0, headers 8, error 16, status 24
void *fdg_http_open(void *r) {
    (void)r;
    void *o = tn_module_struct(28);
    h_set(o, 8, tn_module_map()); h_set(o, 16, h_no_text());
    return o;
}
void *fdg_http_read(int64_t id) { (void)id; void *o = tn_module_struct(8); h_set(o, 0, tn_module_text("", 0)); return o; }
const char *fdg_http_stream_error(int64_t id) { (void)id; return h_no; }
void fdg_http_close(int64_t id) { (void)id; }
int64_t fdg_http_start(int32_t port, void *handler) { (void)port; (void)handler; return 0; }
int32_t fdg_http_port(int64_t id) { (void)id; return 0; }
void fdg_http_stop(int64_t id) { (void)id; }
const char *fdg_http_serve(int32_t port, void *handler) { (void)port; (void)handler; return h_no; }
const char *fdg_http_mail_send(const char *server, const char *user, const char *password, const char *from,
                               const char *to, const char *subject, const char *body, int32_t timeout_ms) {
    (void)server; (void)user; (void)password; (void)from; (void)to; (void)subject; (void)body; (void)timeout_ms;
    return "the mail module is not available on Windows yet";
}
#else
#include <ctype.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <arpa/inet.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>
#ifdef __APPLE__
#include <sys/event.h>
#include <sys/sysctl.h>
#else
#include <sys/epoll.h>
#endif

// ---- the runtime, as std/*.c sees it (see the end of src/runtime.c) ----
char *tn_mark(void);
void tn_release(char *m);
void tn_module_map_free(void *m);
void tn_thread_init(void);
const char *tn_guarded(void (*f)(void *), void *arg);
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);
void *tn_module_map(void);
void tn_module_map_set(void *m, void *k, void *v);
int64_t tn_module_map_entry(void *m, int64_t i, void **k, void **v);

// A Fledge str: a 32-bit length, then the bytes.
static int32_t h_len(const void *s) { int32_t n; memcpy(&n, s, 4); return n; }
static const char *h_data(const void *s) { return (const char *)s + 4; }
static void *h_text(const char *s, size_t n) { return tn_module_text(s, (int64_t)n); }
static void *h_cstr_text(const char *s) { return h_text(s, strlen(s)); }
// zero-terminated copy, from malloc
static char *h_dup(const void *s) {
    int32_t n = h_len(s);
    char *p = malloc((size_t)n + 1);
    if (!p) return 0;
    memcpy(p, h_data(s), (size_t)n);
    p[n] = 0;
    return p;
}

// Fields of the structs of std/http.fdg, where Layout::new in src/ast.rs puts them: fields of 8 bytes in the
// order written, then smaller ones. tests/net/ok/http_test.fdg breaks when this goes wrong.
// struct Request { method: str, url: str, path: str, headers: {str: str}, body: str, timeout: float }
enum { RQ_METHOD = 0, RQ_URL = 8, RQ_PATH = 16, RQ_HEADERS = 24, RQ_BODY = 32, RQ_TIMEOUT = 40, RQ_SIZE = 48 };
// struct Response { status: int, headers: {str: str}, body: str }
enum { RS_HEADERS = 0, RS_BODY = 8, RS_STATUS = 16 };
// struct _Reply { status: int, headers: {str: str}, body: str, error: str }
enum { RP_HEADERS = 0, RP_BODY = 8, RP_ERROR = 16, RP_STATUS = 24, RP_SIZE = 28 };
static void *h_get(void *o, int off) { void *p; memcpy(&p, (char *)o + off, 8); return p; }
static void h_set(void *o, int off, void *p) { memcpy((char *)o + off, &p, 8); }

// A growing buffer.
typedef struct { char *p; size_t n, cap; } h_buf;
static int h_put(h_buf *b, const void *s, size_t n) {
    if (b->n + n > b->cap) {
        size_t c = b->cap ? b->cap : 1024;
        while (c < b->n + n) c *= 2;
        char *q = realloc(b->p, c);
        if (!q) return 0;
        b->p = q; b->cap = c;
    }
    if (n) memcpy(b->p + b->n, s, n);
    b->n += n;
    return 1;
}
static int h_puts(h_buf *b, const char *s) { return h_put(b, s, strlen(s)); }
static int h_printf(h_buf *b, const char *f, ...) {
    char t[256];
    va_list a;
    va_start(a, f);
    int n = vsnprintf(t, sizeof t, f, a);
    va_end(a);
    return n >= 0 && (size_t)n < sizeof t && h_put(b, t, (size_t)n);
}

// ================================ client: libcurl ================================
// Numbers from curl/curl.h; they are part of libcurl's ABI and do not change.
enum {
    C_WRITEDATA = 10001, C_URL = 10002, C_READDATA = 10009, C_ERRORBUFFER = 10010, C_WRITEFUNCTION = 20011,
    C_READFUNCTION = 20012, C_POSTFIELDS = 10015, C_USERAGENT = 10018, C_LOW_SPEED_LIMIT = 19, C_LOW_SPEED_TIME = 20,
    C_HTTPHEADER = 10023, C_HEADERDATA = 10029, C_CUSTOMREQUEST = 10036, C_NOBODY = 44, C_UPLOAD = 46,
    C_FOLLOWLOCATION = 52, C_MAXREDIRS = 68, C_HEADERFUNCTION = 20079, C_HTTPGET = 80, C_NOSIGNAL = 99,
    C_ACCEPT_ENCODING = 10102, C_INFILESIZE_LARGE = 30115, C_USE_SSL = 119, C_POSTFIELDSIZE_LARGE = 30120,
    C_TIMEOUT_MS = 155, C_CONNECTTIMEOUT_MS = 156, C_USERNAME = 10173, C_PASSWORD = 10174, C_MAIL_FROM = 10186,
    C_MAIL_RCPT = 10187, C_BUFFERSIZE = 98,
    CI_RESPONSE_CODE = 0x200000 + 2,
    CM_DONE = 1,
};
typedef void CURL;
typedef void CURLM;
struct curl_slist;
typedef struct { int msg; CURL *easy; union { void *whatever; int result; } data; } CURLMsg;
static struct {
    pthread_once_t once;
    const char *error;
    int (*global_init)(long);
    CURL *(*easy_init)(void);
    int (*setopt)(CURL *, int, ...);
    int (*perform)(CURL *);
    int (*getinfo)(CURL *, int, ...);
    void (*cleanup)(CURL *);
    void (*reset)(CURL *);
    const char *(*strerror)(int);
    struct curl_slist *(*slist_append)(struct curl_slist *, const char *);
    void (*slist_free_all)(struct curl_slist *);
    CURLM *(*multi_init)(void);
    int (*multi_add)(CURLM *, CURL *);
    int (*multi_remove)(CURLM *, CURL *);
    int (*multi_perform)(CURLM *, int *);
    int (*multi_poll)(CURLM *, void *, unsigned, int, int *);
    CURLMsg *(*multi_info_read)(CURLM *, int *);
    int (*multi_cleanup)(CURLM *);
} curl = { .once = PTHREAD_ONCE_INIT };

static void h_curl_open(void) {
    static const char *const names[] = {
#ifdef __APPLE__
        "/usr/lib/libcurl.4.dylib", "libcurl.4.dylib", "libcurl.dylib",
#else
        "libcurl.so.4", "libcurl-gnutls.so.4", "libcurl.so",
#endif
    };
    void *l = 0;
    for (size_t i = 0; i < sizeof names / sizeof *names && !l; i++) l = dlopen(names[i], RTLD_NOW | RTLD_LOCAL);
    if (!l) { curl.error = "libcurl was not found: on macOS it is part of the system; on Linux: apt install libcurl4"; return; }
#define H_SYM(f, n) if (!(*(void **)&curl.f = dlsym(l, n))) { curl.error = "libcurl is too old: http needs 7.66 or newer"; return; }
    H_SYM(global_init, "curl_global_init") H_SYM(easy_init, "curl_easy_init") H_SYM(setopt, "curl_easy_setopt")
    H_SYM(perform, "curl_easy_perform") H_SYM(getinfo, "curl_easy_getinfo") H_SYM(cleanup, "curl_easy_cleanup")
    H_SYM(reset, "curl_easy_reset") H_SYM(strerror, "curl_easy_strerror") H_SYM(slist_append, "curl_slist_append")
    H_SYM(slist_free_all, "curl_slist_free_all") H_SYM(multi_init, "curl_multi_init")
    H_SYM(multi_add, "curl_multi_add_handle") H_SYM(multi_remove, "curl_multi_remove_handle")
    H_SYM(multi_perform, "curl_multi_perform") H_SYM(multi_poll, "curl_multi_poll")
    H_SYM(multi_info_read, "curl_multi_info_read") H_SYM(multi_cleanup, "curl_multi_cleanup")
#undef H_SYM
    if (curl.global_init(3) != 0) curl.error = "libcurl could not start";
}
// libcurl, or null and the reason in *why
static int h_curl(const char **why) {
    pthread_once(&curl.once, h_curl_open);
    *why = curl.error;
    return !curl.error;
}

// One request in flight: what comes back, and what it needs until the end.
typedef struct {
    CURL *easy;
    CURLM *multi;            // for a stream
    struct curl_slist *hs;
    char *url, *method, *body;
    int32_t body_n;
    h_buf data;              // body so far (for a stream: not read yet)
    h_buf head;              // header lines of the last answer, "name: value\r\n"
    int status, done, result;
    char err[256];
} h_call;
static __thread CURL *h_easy; // kept, so that connections to the same host are used again

static size_t h_on_data(char *p, size_t size, size_t n, void *u) {
    h_call *c = u;
    return h_put(&c->data, p, size * n) ? size * n : 0;
}
static size_t h_on_header(char *p, size_t size, size_t n, void *u) {
    h_call *c = u;
    n *= size;
    if (n >= 5 && memcmp(p, "HTTP/", 5) == 0) c->head.n = 0; // a new answer: after a redirect, or 100 Continue
    else if (!h_put(&c->head, p, n)) return 0;
    // room for the whole body at once, when its length is known (not for streams, whose parts are read early)
    if (!c->multi && n > 16 && strncasecmp(p, "content-length:", 15) == 0) {
        long long len = atoll(p + 15);
        if (len > 0 && len < ((long long)1 << 31) && (size_t)len > c->data.cap) {
            char *q = realloc(c->data.p, (size_t)len + 1);
            if (q) { c->data.p = q; c->data.cap = (size_t)len + 1; }
        }
    }
    return n;
}
static void h_call_free(h_call *c) {
    if (c->hs) curl.slist_free_all(c->hs);
    free(c->url); free(c->method); free(c->body);
    free(c->data.p); free(c->head.p);
    c->hs = 0; c->url = c->method = c->body = 0; c->data.p = c->head.p = 0;
}
// Sets up c->easy for the Request r. 0 and c->err on failure.
static int h_prepare(h_call *c, void *r, int stream) {
    c->url = h_dup(h_get(r, RQ_URL));
    c->method = h_dup(h_get(r, RQ_METHOD));
    void *body = h_get(r, RQ_BODY), *hm = h_get(r, RQ_HEADERS);
    c->body_n = h_len(body);
    c->body = malloc((size_t)c->body_n + 1);
    if (!c->url || !c->method || !c->body) { snprintf(c->err, sizeof c->err, "out of memory"); return 0; }
    memcpy(c->body, h_data(body), (size_t)c->body_n);
    for (char *m = c->method; *m; m++) *m = (char)toupper((unsigned char)*m);
    CURL *e = c->easy;
    curl.setopt(e, C_URL, c->url);
    curl.setopt(e, C_NOSIGNAL, 1L);
    curl.setopt(e, C_FOLLOWLOCATION, 1L);
    curl.setopt(e, C_MAXREDIRS, 10L);
    curl.setopt(e, C_ACCEPT_ENCODING, ""); // gzip and the others that libcurl knows, unpacked
    curl.setopt(e, C_USERAGENT, "fledge-http/0.5");
    curl.setopt(e, C_BUFFERSIZE, 512L * 1024); // fewer calls of h_on_data for large bodies
    curl.setopt(e, C_ERRORBUFFER, c->err);
    curl.setopt(e, C_WRITEFUNCTION, h_on_data);
    curl.setopt(e, C_WRITEDATA, c);
    curl.setopt(e, C_HEADERFUNCTION, h_on_header);
    curl.setopt(e, C_HEADERDATA, c);
    double t;
    memcpy(&t, (char *)r + RQ_TIMEOUT, 8);
    long ms = t > 0 ? (long)(t * 1000) : 30000;
    if (ms < 1) ms = 1;
    curl.setopt(e, C_CONNECTTIMEOUT_MS, ms);
    if (stream) { // a stream may last long: the timeout is for silence
        curl.setopt(e, C_LOW_SPEED_LIMIT, 1L);
        curl.setopt(e, C_LOW_SPEED_TIME, (ms + 999) / 1000);
    } else curl.setopt(e, C_TIMEOUT_MS, ms);
    if (strcmp(c->method, "GET") == 0) curl.setopt(e, C_HTTPGET, 1L);
    else if (strcmp(c->method, "HEAD") == 0) curl.setopt(e, C_NOBODY, 1L);
    else {
        curl.setopt(e, C_CUSTOMREQUEST, c->method);
        if (c->body_n || strcmp(c->method, "POST") == 0 || strcmp(c->method, "PUT") == 0 || strcmp(c->method, "PATCH") == 0) {
            curl.setopt(e, C_POSTFIELDSIZE_LARGE, (int64_t)c->body_n);
            curl.setopt(e, C_POSTFIELDS, c->body);
        }
    }
    void *k, *v;
    int has_type = 0;
    for (int64_t i = 0; tn_module_map_entry(hm, i, &k, &v); i++) {
        h_buf line = {0};
        if (h_len(k) == 12 && strncasecmp(h_data(k), "content-type", 12) == 0) has_type = 1;
        int ok = h_put(&line, h_data(k), (size_t)h_len(k)) && h_put(&line, h_len(v) ? ": " : ";", h_len(v) ? 2 : 1) &&
                 h_put(&line, h_data(v), (size_t)h_len(v)) && h_put(&line, "", 1);
        struct curl_slist *n = ok ? curl.slist_append(c->hs, line.p) : 0;
        free(line.p);
        if (!n) { snprintf(c->err, sizeof c->err, "out of memory"); return 0; }
        c->hs = n;
    }
    if (!has_type && c->body_n) c->hs = curl.slist_append(c->hs, "Content-Type: application/octet-stream");
    curl.setopt(e, C_HTTPHEADER, c->hs);
    curl.setopt(e, C_ERRORBUFFER, c->err);
    return 1;
}
// header lines into a {str: str} map with names in lower case; repeated headers are joined with ", "
static void *h_header_map(const h_buf *b) {
    void *m = tn_module_map();
    size_t i = 0;
    while (i < b->n) {
        size_t e = i;
        while (e < b->n && b->p[e] != '\n') e++;
        size_t z = e;
        while (z > i && (b->p[z - 1] == '\r' || b->p[z - 1] == '\n')) z--;
        const char *colon = memchr(b->p + i, ':', z - i);
        if (colon) {
            size_t kn = (size_t)(colon - (b->p + i));
            char *low = malloc(kn + 1);
            if (low) {
                for (size_t j = 0; j < kn; j++) low[j] = (char)tolower((unsigned char)b->p[i + j]);
                const char *v = colon + 1, *ve = b->p + z;
                while (v < ve && (*v == ' ' || *v == '\t')) v++;
                void *key = h_text(low, kn), *old = 0, *ok, *ov;
                for (int64_t j = 0; tn_module_map_entry(m, j, &ok, &ov); j++)
                    if (h_len(ok) == (int32_t)kn && memcmp(h_data(ok), low, kn) == 0) { old = ov; break; }
                if (old) {
                    h_buf j = {0};
                    h_put(&j, h_data(old), (size_t)h_len(old)); h_put(&j, ", ", 2); h_put(&j, v, (size_t)(ve - v));
                    tn_module_map_set(m, key, h_text(j.p ? j.p : "", j.n));
                    free(j.p);
                } else tn_module_map_set(m, key, h_text(v, (size_t)(ve - v)));
                free(low);
            }
        }
        i = e + 1;
    }
    return m;
}
static void *h_response(int status, void *headers, void *body, const char *error) {
    void *r = tn_module_struct(RP_SIZE);
    int32_t s = status;
    memcpy((char *)r + RP_STATUS, &s, 4);
    h_set(r, RP_HEADERS, headers ? headers : tn_module_map());
    h_set(r, RP_BODY, body ? body : h_text("", 0));
    h_set(r, RP_ERROR, h_cstr_text(error ? error : ""));
    return r;
}
static void *h_failed(const char *why) { return h_response(0, 0, 0, why && *why ? why : "request failed"); }

// http.send(r): the whole answer
void *fdg_http_send(void *r) {
    const char *why;
    if (!h_curl(&why)) return h_failed(why);
    if (!h_easy && !(h_easy = curl.easy_init())) return h_failed("libcurl could not start");
    curl.reset(h_easy);
    h_call c = {0};
    c.easy = h_easy;
    if (!h_prepare(&c, r, 0)) { h_call_free(&c); return h_failed(c.err); }
    int res = curl.perform(h_easy);
    void *out;
    if (res != 0) {
        char e[300];
        snprintf(e, sizeof e, "%s", c.err[0] ? c.err : curl.strerror(res));
        out = h_failed(e);
    } else {
        long code = 0;
        curl.getinfo(h_easy, CI_RESPONSE_CODE, &code);
        out = h_response((int)code, h_header_map(&c.head), h_text(c.data.p ? c.data.p : "", c.data.n), "");
    }
    h_call_free(&c);
    return out;
}

// Streams: http.open gives the status and headers, http.read the body in parts as they come.
#define H_STREAMS 256
static h_call *h_streams[H_STREAMS];
static pthread_mutex_t h_streams_lock = PTHREAD_MUTEX_INITIALIZER;
// Runs the transfer until there is body data, or it ended. 0 when it ended.
static int h_pump(h_call *c) {
    while (!c->done && c->data.n == 0) {
        int running = 0, left;
        curl.multi_perform(c->multi, &running);
        CURLMsg *m;
        while ((m = curl.multi_info_read(c->multi, &left)))
            if (m->msg == CM_DONE) { c->done = 1; c->result = m->data.result; }
        if (!running) c->done = 1;
        if (!c->done && c->data.n == 0) curl.multi_poll(c->multi, 0, 0, 1000, 0);
    }
    return c->data.n > 0;
}
// struct _Opened { _id: long, status: int, headers: {str: str}, error: str }: _id 0, headers 8, error 16, status 24
enum { ST_ID = 0, ST_HEADERS = 8, ST_ERROR = 16, ST_STATUS = 24, ST_SIZE = 28 };
static void *h_stream_struct(int64_t id, int status, void *headers, const char *error) {
    void *s = tn_module_struct(ST_SIZE);
    memcpy(s, &id, 8);
    int32_t st = status;
    memcpy((char *)s + ST_STATUS, &st, 4);
    h_set(s, ST_HEADERS, headers ? headers : tn_module_map());
    h_set(s, ST_ERROR, h_cstr_text(error ? error : ""));
    return s;
}
static void h_stream_end(int64_t id) {
    pthread_mutex_lock(&h_streams_lock);
    h_call *c = id > 0 && id < H_STREAMS ? h_streams[id] : 0;
    if (c) h_streams[id] = 0;
    pthread_mutex_unlock(&h_streams_lock);
    if (!c) return;
    curl.multi_remove(c->multi, c->easy);
    curl.cleanup(c->easy);
    curl.multi_cleanup(c->multi);
    h_call_free(c);
    free(c);
}
void *fdg_http_open(void *r) {
    const char *why;
    if (!h_curl(&why)) return h_stream_struct(0, 0, 0, why);
    h_call *c = calloc(1, sizeof *c);
    if (!c || !(c->easy = curl.easy_init()) || !(c->multi = curl.multi_init())) {
        if (c && c->easy) curl.cleanup(c->easy);
        free(c);
        return h_stream_struct(0, 0, 0, "libcurl could not start");
    }
    if (!h_prepare(c, r, 1)) {
        void *s = h_stream_struct(0, 0, 0, c->err);
        curl.cleanup(c->easy); curl.multi_cleanup(c->multi); h_call_free(c); free(c);
        return s;
    }
    curl.multi_add(c->multi, c->easy);
    int64_t id = 0;
    pthread_mutex_lock(&h_streams_lock);
    for (int64_t i = 1; i < H_STREAMS && !id; i++) if (!h_streams[i]) { h_streams[i] = c; id = i; }
    pthread_mutex_unlock(&h_streams_lock);
    if (!id) {
        curl.multi_remove(c->multi, c->easy); curl.cleanup(c->easy); curl.multi_cleanup(c->multi); h_call_free(c); free(c);
        return h_stream_struct(0, 0, 0, "too many open streams: close them with http.close");
    }
    h_pump(c);
    if (c->done && c->result != 0) {
        char e[300];
        snprintf(e, sizeof e, "%s", c->err[0] ? c->err : curl.strerror(c->result));
        h_stream_end(id);
        return h_stream_struct(0, 0, 0, e);
    }
    long code = 0;
    curl.getinfo(c->easy, CI_RESPONSE_CODE, &code);
    return h_stream_struct(id, (int)code, h_header_map(&c->head), "");
}
static h_call *h_stream(int64_t id) {
    pthread_mutex_lock(&h_streams_lock);
    h_call *c = id > 0 && id < H_STREAMS ? h_streams[id] : 0;
    pthread_mutex_unlock(&h_streams_lock);
    return c;
}
// struct _Part { data: str }
void *fdg_http_read(int64_t id) {
    void *part = tn_module_struct(8);
    h_call *c = h_stream(id);
    if (!c || !h_pump(c)) { h_set(part, 0, h_text("", 0)); return part; }
    h_set(part, 0, h_text(c->data.p, c->data.n));
    c->data.n = 0;
    return part;
}
// why the stream ended early, or ""
const char *fdg_http_stream_error(int64_t id) {
    h_call *c = h_stream(id);
    if (!c || !c->done || c->result == 0) return "";
    return c->err[0] ? c->err : curl.strerror(c->result);
}
void fdg_http_close(int64_t id) { h_stream_end(id); }

// ================================ mail: SMTP through libcurl ================================
typedef struct { const char *p; size_t n, at; } h_src;
static size_t h_on_read(char *to, size_t size, size_t n, void *u) {
    h_src *s = u;
    size_t k = size * n < s->n - s->at ? size * n : s->n - s->at;
    memcpy(to, s->p + s->at, k);
    s->at += k;
    return k;
}
static void h_b64(h_buf *o, const unsigned char *s, size_t n) {
    static const char t[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (size_t i = 0; i < n; i += 3) {
        uint32_t v = (uint32_t)s[i] << 16 | (i + 1 < n ? (uint32_t)s[i + 1] << 8 : 0) | (i + 2 < n ? s[i + 2] : 0);
        char q[4] = { t[v >> 18 & 63], t[v >> 12 & 63], i + 1 < n ? t[v >> 6 & 63] : '=', i + 2 < n ? t[v & 63] : '=' };
        h_put(o, q, 4);
    }
}
// a header value as is when it is printable ASCII, else as =?UTF-8?B?...?= (RFC 2047)
static void h_mail_word(h_buf *o, const char *s) {
    int plain = 1;
    for (const char *p = s; *p; p++) if ((unsigned char)*p < 32 || (unsigned char)*p > 126) plain = 0;
    if (plain) { h_puts(o, s); return; }
    h_puts(o, "=?UTF-8?B?");
    h_b64(o, (const unsigned char *)s, strlen(s));
    h_puts(o, "?=");
}
// Sends a text message from `from` to the addresses in `to`, one per line. Gives "" or why it failed.
const char *fdg_http_mail_send(const char *server, const char *user, const char *password, const char *from,
                               const char *to, const char *subject, const char *body, int32_t timeout_ms) {
    static __thread char err[320];
    const char *why;
    if (!h_curl(&why)) return why;
    for (const char *p = from; *p; p++) if (*p == '\r' || *p == '\n') return "the sender has a line break";
    h_buf m = {0};
    char date[64], id[96];
    time_t now = time(0);
    struct tm g;
    gmtime_r(&now, &g);
    strftime(date, sizeof date, "%a, %d %b %Y %H:%M:%S +0000", &g);
    const char *host = strchr(from, '@');
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    snprintf(id, sizeof id, "<%lld.%ld.%d@%s>", (long long)ts.tv_sec, ts.tv_nsec, (int)getpid(), host ? host + 1 : "fledge");
    h_printf(&m, "Date: %s\r\nMessage-ID: %s\r\nFrom: ", date, id);
    h_puts(&m, from);
    h_puts(&m, "\r\nTo: ");
    int first = 1;
    struct curl_slist *rcpt = 0;
    for (const char *p = to; *p;) {
        const char *e = strchr(p, '\n');
        size_t n = e ? (size_t)(e - p) : strlen(p);
        if (n) {
            char a[512];
            if (n >= sizeof a) { free(m.p); curl.slist_free_all(rcpt); return "an address is too long"; }
            memcpy(a, p, n); a[n] = 0;
            if (strchr(a, '\r')) { free(m.p); curl.slist_free_all(rcpt); return "an address has a line break"; }
            if (!first) h_puts(&m, ", ");
            h_puts(&m, a);
            first = 0;
            rcpt = curl.slist_append(rcpt, a);
        }
        p += n + (e ? 1 : 0);
    }
    if (first) { free(m.p); return "the message has no recipient"; }
    h_puts(&m, "\r\nSubject: ");
    char *subj = strdup(subject);
    for (char *p = subj; p && *p; p++) if (*p == '\r' || *p == '\n') *p = ' ';
    h_mail_word(&m, subj ? subj : "");
    free(subj);
    h_puts(&m, "\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n");
    for (const char *p = body; *p; p++) { // lines end in \r\n
        if (*p == '\n' && (p == body || p[-1] != '\r')) h_put(&m, "\r", 1);
        h_put(&m, p, 1);
    }
    if (m.n < 2 || memcmp(m.p + m.n - 2, "\r\n", 2) != 0) h_puts(&m, "\r\n");
    // a handle of its own, kept: libcurl then sends the next message over the same connection
    static __thread CURL *mail_easy;
    if (!mail_easy && !(mail_easy = curl.easy_init())) { free(m.p); curl.slist_free_all(rcpt); return "libcurl could not start"; }
    CURL *e = mail_easy;
    curl.reset(e);
    char eb[256] = "";
    h_src src = { m.p, m.n, 0 };
    curl.setopt(e, C_URL, server);
    curl.setopt(e, C_NOSIGNAL, 1L);
    curl.setopt(e, C_ERRORBUFFER, eb);
    if (*user) { curl.setopt(e, C_USERNAME, user); curl.setopt(e, C_PASSWORD, password); }
    // smtps:// is TLS from the start; smtp:// uses STARTTLS when the server offers it
    curl.setopt(e, C_USE_SSL, 1L);
    curl.setopt(e, C_MAIL_FROM, from);
    curl.setopt(e, C_MAIL_RCPT, rcpt);
    curl.setopt(e, C_READFUNCTION, h_on_read);
    curl.setopt(e, C_READDATA, &src);
    curl.setopt(e, C_UPLOAD, 1L);
    curl.setopt(e, C_INFILESIZE_LARGE, (int64_t)src.n);
    curl.setopt(e, C_TIMEOUT_MS, (long)(timeout_ms > 0 ? timeout_ms : 30000));
    int res = curl.perform(e);
    snprintf(err, sizeof err, "%s", res == 0 ? "" : eb[0] ? eb : curl.strerror(res));
    curl.slist_free_all(rcpt);
    free(m.p);
    return err;
}

// ================================ server ================================
#define H_MAX_HEAD (64 << 10)
#define H_MAX_BODY (64 << 20)
#define H_IDLE 60 // seconds a connection may wait in the middle of a request, or between requests

// A Fledge function value (spec/functions.md): a closure whose first word is the code, which takes the closure
// and then the arguments. Here fn(Request) -> Response.
typedef void *h_handler;
#define H_CALL(f, r) ((void *(*)(void *, void *)) * (void **)(f))((f), (r))
typedef struct h_conn {
    int fd, want_write, closing;
    time_t seen;
    h_buf in, out;
    size_t out_at;
    struct h_conn *prev, *next;
} h_conn;
typedef struct h_server h_server;
typedef struct {
    h_server *srv;
    pthread_t t;
    int q;          // kqueue or epoll
    h_conn *conns;  // all open connections of this thread
    char date[64];  // Date header, made once a second
    time_t date_at;
} h_worker;
struct h_server {
    int fd, port, threads, wake[2];
    volatile int stop;
    h_handler handler;
    h_worker *w;
};
#define H_SERVERS 64
static h_server *h_servers[H_SERVERS];
static pthread_mutex_t h_servers_lock = PTHREAD_MUTEX_INITIALIZER;

static const char *h_reason(int s) {
    switch (s) {
    case 100: return "Continue"; case 101: return "Switching Protocols";
    case 200: return "OK"; case 201: return "Created"; case 202: return "Accepted"; case 204: return "No Content";
    case 206: return "Partial Content";
    case 301: return "Moved Permanently"; case 302: return "Found"; case 303: return "See Other"; case 304: return "Not Modified";
    case 307: return "Temporary Redirect"; case 308: return "Permanent Redirect";
    case 400: return "Bad Request"; case 401: return "Unauthorized"; case 403: return "Forbidden"; case 404: return "Not Found";
    case 405: return "Method Not Allowed"; case 408: return "Request Timeout"; case 409: return "Conflict"; case 410: return "Gone";
    case 411: return "Length Required"; case 413: return "Content Too Large"; case 415: return "Unsupported Media Type";
    case 422: return "Unprocessable Content"; case 429: return "Too Many Requests"; case 431: return "Request Header Fields Too Large";
    case 500: return "Internal Server Error"; case 501: return "Not Implemented"; case 502: return "Bad Gateway";
    case 503: return "Service Unavailable"; case 504: return "Gateway Timeout"; case 505: return "HTTP Version Not Supported";
    default: return s < 200 ? "Info" : s < 300 ? "OK" : s < 400 ? "Redirect" : s < 500 ? "Client Error" : "Server Error";
    }
}

static void h_date(h_worker *w) {
    time_t now = time(0);
    if (now == w->date_at) return;
    struct tm g;
    gmtime_r(&now, &g);
    strftime(w->date, sizeof w->date, "%a, %d %b %Y %H:%M:%S GMT", &g);
    w->date_at = now;
}

// What one parsed request needs for the handler.
typedef struct {
    const char *method, *target, *body;
    size_t method_n, target_n, body_n;
    const char *heads[100][2];
    size_t head_n[100][2];
    int nheads, close, http10;
    h_handler handler;
    void *answer;     // the Response
    void *heads_map;  // the headers of the Request, freed after the answer
} h_req;

static void h_call_handler(void *u) {
    h_req *q = u;
    void *r = tn_module_struct(RQ_SIZE);
    h_set(r, RQ_METHOD, h_text(q->method, q->method_n));
    h_set(r, RQ_URL, h_text(q->target, q->target_n));
    const char *qm = memchr(q->target, '?', q->target_n);
    h_set(r, RQ_PATH, h_text(q->target, qm ? (size_t)(qm - q->target) : q->target_n));
    void *m = tn_module_map();
    for (int i = 0; i < q->nheads; i++) {
        char low[256];
        size_t kn = q->head_n[i][0] < sizeof low ? q->head_n[i][0] : sizeof low - 1;
        for (size_t j = 0; j < kn; j++) low[j] = (char)tolower((unsigned char)q->heads[i][0][j]);
        tn_module_map_set(m, h_text(low, kn), h_text(q->heads[i][1], q->head_n[i][1]));
    }
    h_set(r, RQ_HEADERS, m);
    h_set(r, RQ_BODY, h_text(q->body, q->body_n));
    q->heads_map = m;
    q->answer = H_CALL(q->handler, r);
}

static void h_simple(h_conn *c, h_worker *w, int status, const char *msg, int close) {
    h_date(w);
    h_printf(&c->out, "HTTP/1.1 %d %s\r\nDate: %s\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: %zu\r\n%s\r\n",
             status, h_reason(status), w->date, strlen(msg), close ? "Connection: close\r\n" : "");
    h_puts(&c->out, msg);
    if (close) c->closing = 1;
}

// Writes the answer of the handler for q to c->out.
static void h_answer(h_conn *c, h_worker *w, h_req *q) {
    char *mark = tn_mark();
    q->heads_map = 0;
    const char *err = tn_guarded(h_call_handler, q);
    if (err) {
        if (q->heads_map) tn_module_map_free(q->heads_map);
        fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s,\"request\":\"%.*s %.*s\"}\n", err, (int)q->method_n, q->method,
                (int)(q->target_n > 200 ? 200 : q->target_n), q->target);
        tn_release(mark);
        h_simple(c, w, 500, "Internal Server Error\n", q->close);
        return;
    }
    void *r = q->answer;
    int32_t status;
    memcpy(&status, (char *)r + RS_STATUS, 4);
    if (status < 100 || status > 999) status = 500;
    void *hm = h_get(r, RS_HEADERS), *body = h_get(r, RS_BODY), *k, *v;
    h_date(w);
    h_printf(&c->out, "HTTP/1.1 %d %s\r\nDate: %s\r\n", status, h_reason(status), w->date);
    int has_type = 0;
    for (int64_t i = 0; tn_module_map_entry(hm, i, &k, &v); i++) {
        size_t kn = (size_t)h_len(k);
        const char *kd = h_data(k);
        if ((kn == 14 && strncasecmp(kd, "content-length", 14) == 0) || (kn == 17 && strncasecmp(kd, "transfer-encoding", 17) == 0) ||
            (kn == 10 && strncasecmp(kd, "connection", 10) == 0) || (kn == 4 && strncasecmp(kd, "date", 4) == 0))
            continue; // the server sets these
        if (kn == 12 && strncasecmp(kd, "content-type", 12) == 0) has_type = 1;
        // no line breaks in a header: they would let a value start a header or an answer of its own
        if (memchr(kd, '\n', kn) || memchr(kd, '\r', kn) || memchr(h_data(v), '\n', (size_t)h_len(v)) || memchr(h_data(v), '\r', (size_t)h_len(v)))
            continue;
        h_put(&c->out, kd, kn); h_put(&c->out, ": ", 2); h_put(&c->out, h_data(v), (size_t)h_len(v)); h_put(&c->out, "\r\n", 2);
    }
    int nobody = status < 200 || status == 204 || status == 304;
    if (!has_type && !nobody) h_puts(&c->out, "Content-Type: text/plain; charset=utf-8\r\n");
    if (!nobody) h_printf(&c->out, "Content-Length: %d\r\n", h_len(body));
    if (q->close) h_puts(&c->out, "Connection: close\r\n");
    else if (q->http10) h_puts(&c->out, "Connection: keep-alive\r\n");
    h_put(&c->out, "\r\n", 2);
    int head = q->method_n == 4 && memcmp(q->method, "HEAD", 4) == 0;
    if (!nobody && !head) h_put(&c->out, h_data(body), (size_t)h_len(body));
    if (hm != q->heads_map) tn_module_map_free(hm); // the handler may answer with the headers it got
    tn_module_map_free(q->heads_map);
    tn_release(mark);
    if (q->close) c->closing = 1;
}

static int h_ieq(const char *a, size_t n, const char *b) { return strlen(b) == n && strncasecmp(a, b, n) == 0; }
// does the comma-separated value v have the token t
static int h_has_token(const char *v, size_t n, const char *t) {
    size_t tn = strlen(t);
    for (size_t i = 0; i < n;) {
        while (i < n && (v[i] == ' ' || v[i] == '\t' || v[i] == ',')) i++;
        size_t s = i;
        while (i < n && v[i] != ',') i++;
        size_t e = i;
        while (e > s && (v[e - 1] == ' ' || v[e - 1] == '\t')) e--;
        if (e - s == tn && strncasecmp(v + s, t, tn) == 0) return 1;
    }
    return 0;
}

// Decodes a chunked body in place, from b[0..n), if `move`; else only checks it (nothing moves before it is complete). The length of the body, -1 when more is needed, -2 when it is wrong.
// *used: bytes that the chunks took, with the trailer.
static long h_unchunk(char *b, size_t n, size_t *used, int move) {
    size_t r = 0, w = 0;
    for (;;) {
        size_t s = r, size = 0;
        int digits = 0;
        while (r < n && isxdigit((unsigned char)b[r])) {
            if (size > H_MAX_BODY) return -2;
            size = size * 16 + (size_t)(isdigit((unsigned char)b[r]) ? b[r] - '0' : (tolower((unsigned char)b[r]) - 'a' + 10));
            r++; digits++;
        }
        while (r < n && b[r] != '\n') r++; // chunk extensions
        if (r >= n) return -1;
        if (!digits || (r - s > 1024)) return -2;
        r++;
        if (size == 0) { // trailer lines, then an empty line
            for (;;) {
                size_t e = r;
                while (e < n && b[e] != '\n') e++;
                if (e >= n) return -1;
                int empty = e == r || (e == r + 1 && b[r] == '\r');
                r = e + 1;
                if (empty) { *used = r; return (long)w; }
            }
        }
        if (w + size > H_MAX_BODY) return -2;
        if (n - r < size + 1) return -1;
        if (move) memmove(b + w, b + r, size);
        w += size; r += size;
        if (r < n && b[r] == '\r') r++;
        if (r >= n) return -1;
        if (b[r] != '\n') return -2;
        r++;
    }
}

// Handles the complete requests in c->in. 0 when the connection is to be closed at once.
static void h_requests(h_conn *c, h_worker *w) {
    size_t at = 0;
    while (!c->closing && at < c->in.n) {
        char *p = c->in.p + at;
        size_t n = c->in.n - at;
        while (n >= 2 && p[0] == '\r' && p[1] == '\n') { p += 2; n -= 2; at += 2; } // empty lines before a request are allowed
        char *end = 0;
        for (size_t i = 3; i < n; i++) if (p[i] == '\n' && p[i - 1] == '\r' && p[i - 2] == '\n' && p[i - 3] == '\r') { end = p + i + 1; break; }
        if (!end) {
            if (n > H_MAX_HEAD) h_simple(c, w, 431, "Request Header Fields Too Large\n", 1);
            break;
        }
        if (end - p > H_MAX_HEAD) { h_simple(c, w, 431, "Request Header Fields Too Large\n", 1); break; }
        h_req q = { .handler = w->srv->handler };
        // request line: METHOD SP target SP HTTP/1.x
        char *sp1 = memchr(p, ' ', (size_t)(end - p)), *eol = memchr(p, '\r', (size_t)(end - p));
        char *sp2 = sp1 ? memchr(sp1 + 1, ' ', (size_t)(eol - sp1 - 1)) : 0;
        if (!sp1 || !sp2 || sp1 == p || sp2 == sp1 + 1 || eol - sp2 != 9 || memcmp(sp2 + 1, "HTTP/1.", 7) != 0) {
            h_simple(c, w, 400, "Bad Request\n", 1);
            break;
        }
        if (sp2[8] != '0' && sp2[8] != '1') { h_simple(c, w, 505, "HTTP Version Not Supported\n", 1); break; }
        q.method = p; q.method_n = (size_t)(sp1 - p);
        q.target = sp1 + 1; q.target_n = (size_t)(sp2 - sp1 - 1);
        q.http10 = sp2[8] == '0';
        q.close = q.http10;
        long length = 0;
        int chunked = 0, expect = 0, bad = 0;
        for (char *l = eol + 2; l < end - 2 && !bad;) {
            char *le = memchr(l, '\r', (size_t)(end - l));
            char *colon = memchr(l, ':', (size_t)(le - l));
            if (!colon || colon == l || *l == ' ' || *l == '\t' || le[1] != '\n') { bad = 1; break; }
            const char *v = colon + 1, *ve = le;
            while (v < ve && (*v == ' ' || *v == '\t')) v++;
            while (ve > v && (ve[-1] == ' ' || ve[-1] == '\t')) ve--;
            size_t kn = (size_t)(colon - l), vn = (size_t)(ve - v);
            for (size_t i = 0; i < kn; i++) if (l[i] == ' ' || l[i] == '\t') bad = 1;
            if (h_ieq(l, kn, "content-length")) {
                char *e2;
                errno = 0;
                long x = vn ? strtol(v, &e2, 10) : -1;
                if (x < 0 || errno || e2 != ve || (length && x != length)) bad = 1;
                else length = x;
            } else if (h_ieq(l, kn, "transfer-encoding")) {
                if (h_has_token(v, vn, "chunked")) chunked = 1; else bad = 2;
            } else if (h_ieq(l, kn, "connection")) {
                if (h_has_token(v, vn, "close")) q.close = 1;
                else if (h_has_token(v, vn, "keep-alive")) q.close = 0;
            } else if (h_ieq(l, kn, "expect")) {
                if (h_ieq(v, vn, "100-continue")) expect = 1;
            }
            if (q.nheads < 100) {
                q.heads[q.nheads][0] = l; q.head_n[q.nheads][0] = kn;
                q.heads[q.nheads][1] = v; q.head_n[q.nheads][1] = vn;
                q.nheads++;
            } else bad = 3;
            l = le + 2;
        }
        if (bad || (chunked && length)) {
            if (bad == 2) h_simple(c, w, 501, "Not Implemented: only chunked transfer encoding\n", 1);
            else if (bad == 3) h_simple(c, w, 431, "Request Header Fields Too Large\n", 1);
            else h_simple(c, w, 400, "Bad Request\n", 1);
            break;
        }
        if (length > H_MAX_BODY) { h_simple(c, w, 413, "Content Too Large\n", 1); break; }
        size_t head = (size_t)(end - p);
        if (chunked) {
            size_t used = 0;
            long body = h_unchunk(end, n - head, &used, 0);
            if (body >= 0) h_unchunk(end, n - head, &used, 1);
            if (body == -2) { h_simple(c, w, 400, "Bad Request: chunked body\n", 1); break; }
            if (body == -1) {
                if (n - head > H_MAX_BODY + (H_MAX_BODY >> 4)) { h_simple(c, w, 413, "Content Too Large\n", 1); break; }
                if (expect && n == head) h_puts(&c->out, "HTTP/1.1 100 Continue\r\n\r\n");
                break;
            }
            q.body = end; q.body_n = (size_t)body;
            h_answer(c, w, &q);
            // what the chunks took cannot be parsed again: drop it now
            at += head + used;
            continue;
        }
        if (n - head < (size_t)length) {
            if (expect && n == head) h_puts(&c->out, "HTTP/1.1 100 Continue\r\n\r\n");
            break;
        }
        q.body = end; q.body_n = (size_t)length;
        h_answer(c, w, &q);
        at += head + (size_t)length;
    }
    if (at) {
        memmove(c->in.p, c->in.p + at, c->in.n - at);
        c->in.n -= at;
    }
}

static int h_nonblock(int fd) { int f = fcntl(fd, F_GETFL, 0); return f >= 0 && fcntl(fd, F_SETFL, f | O_NONBLOCK) == 0; }
static void h_watch(h_worker *w, int fd, int write, void *u, int add) {
#ifdef __APPLE__
    struct kevent ev[2];
    int n = 0;
    if (add) EV_SET(&ev[n++], fd, EVFILT_READ, EV_ADD, 0, 0, u);
    EV_SET(&ev[n++], fd, EVFILT_WRITE, write ? EV_ADD | EV_ENABLE : (add ? EV_ADD | EV_DISABLE : EV_DISABLE), 0, 0, u);
    kevent(w->q, ev, n, 0, 0, 0);
#else
    struct epoll_event ev = { .events = EPOLLIN | EPOLLRDHUP | (write ? EPOLLOUT : 0), .data.ptr = u };
    epoll_ctl(w->q, add ? EPOLL_CTL_ADD : EPOLL_CTL_MOD, fd, &ev);
#endif
}
static void h_close(h_worker *w, h_conn *c) {
    close(c->fd); // also takes it out of kqueue and epoll
    if (c->prev) c->prev->next = c->next; else w->conns = c->next;
    if (c->next) c->next->prev = c->prev;
    free(c->in.p);
    free(c->out.p);
    free(c);
}
// Writes what is waiting. 0 when the connection is gone.
static int h_flush(h_worker *w, h_conn *c) {
    while (c->out_at < c->out.n) {
#ifdef MSG_NOSIGNAL
        ssize_t k = send(c->fd, c->out.p + c->out_at, c->out.n - c->out_at, MSG_NOSIGNAL);
#else
        ssize_t k = send(c->fd, c->out.p + c->out_at, c->out.n - c->out_at, 0);
#endif
        if (k > 0) { c->out_at += (size_t)k; continue; }
        if (k < 0 && errno == EINTR) continue;
        if (k < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (!c->want_write) { c->want_write = 1; h_watch(w, c->fd, 1, c, 0); }
            return 1;
        }
        return 0;
    }
    c->out.n = c->out_at = 0;
    if (c->out.cap > (1 << 20)) { free(c->out.p); c->out.p = 0; c->out.cap = 0; }
    if (c->want_write) { c->want_write = 0; h_watch(w, c->fd, 0, c, 0); }
    return !c->closing;
}
static void h_readable(h_worker *w, h_conn *c) {
    for (;;) {
        if (c->out.n > (4 << 20)) break; // the client does not read its answers: wait until it does
        if (c->in.cap - c->in.n < 16384) {
            size_t cap = c->in.cap ? c->in.cap * 2 : 16384;
            if (cap > (size_t)H_MAX_BODY * 2 + H_MAX_HEAD) { h_close(w, c); return; }
            char *p = realloc(c->in.p, cap);
            if (!p) { h_close(w, c); return; }
            c->in.p = p; c->in.cap = cap;
        }
        ssize_t k = recv(c->fd, c->in.p + c->in.n, c->in.cap - c->in.n, 0);
        if (k > 0) {
            c->in.n += (size_t)k;
            c->seen = time(0);
            if ((size_t)k < 16384) break;
            continue;
        }
        if (k < 0 && errno == EINTR) continue;
        if (k < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) break;
        h_close(w, c); // closed by the client, or an error
        return;
    }
    h_requests(c, w);
    if (!h_flush(w, c)) { h_close(w, c); return; }
    if (c->in.n == 0 && c->in.cap > (1 << 20)) { free(c->in.p); c->in.p = 0; c->in.cap = 0; }
}
// Takes one new connection: the listening socket stays ready while more wait, so the other threads take theirs,
// and connections spread over the threads.
static void h_accept(h_worker *w) {
    for (int once = 0; !once; once = 1) {
        int fd = accept(w->srv->fd, 0, 0);
        if (fd < 0) return; // EAGAIN: another thread took it, or there is none
        h_conn *c = calloc(1, sizeof *c);
        if (!c || !h_nonblock(fd)) { free(c); close(fd); continue; }
        int one = 1;
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
#ifdef SO_NOSIGPIPE
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
        c->fd = fd;
        c->seen = time(0);
        c->next = w->conns;
        if (w->conns) w->conns->prev = c;
        w->conns = c;
        h_watch(w, fd, 0, c, 1);
    }
}
static void h_sweep(h_worker *w) {
    time_t now = time(0);
    for (h_conn *c = w->conns, *n; c; c = n) {
        n = c->next;
        if (now - c->seen > H_IDLE) h_close(w, c);
    }
}
static void *h_work(void *u) {
    h_worker *w = u;
    h_server *s = w->srv;
    tn_thread_init();
    sigset_t all;
    sigfillset(&all);
    sigdelset(&all, SIGSEGV); sigdelset(&all, SIGBUS); sigdelset(&all, SIGILL); sigdelset(&all, SIGFPE);
    pthread_sigmask(SIG_BLOCK, &all, 0); // signals such as Ctrl-C go to the main thread
    time_t swept = time(0);
    while (!s->stop) {
#ifdef __APPLE__
        struct kevent ev[64];
        struct timespec t = { 1, 0 };
        int n = kevent(w->q, 0, 0, ev, 64, &t);
        for (int i = 0; i < n && !s->stop; i++) {
            void *u2 = ev[i].udata;
            if (u2 == (void *)w) { h_accept(w); continue; }
            if (u2 == (void *)s) continue; // woken to stop
            h_conn *c = u2;
            if (ev[i].filter == EVFILT_WRITE) { if (!h_flush(w, c)) { h_close(w, c); continue; } if (c->in.n) h_readable(w, c); }
            else h_readable(w, c);
            // a closed connection may come again in this batch: kqueue drops its events when it is closed, but
            // the array was filled before; mark by checking that it is still listed
            for (int j = i + 1; j < n; j++) if (ev[j].udata == u2) {
                int alive = 0;
                for (h_conn *x = w->conns; x && !alive; x = x->next) alive = x == c;
                if (!alive) ev[j].udata = (void *)s;
            }
        }
#else
        struct epoll_event ev[64];
        int n = epoll_wait(w->q, ev, 64, 1000);
        for (int i = 0; i < n && !s->stop; i++) {
            void *u2 = ev[i].data.ptr;
            if (u2 == (void *)w) { h_accept(w); continue; }
            if (u2 == (void *)s) continue;
            h_conn *c = u2;
            int gone = 0;
            if (ev[i].events & EPOLLOUT) { if (!h_flush(w, c)) { h_close(w, c); gone = 1; } }
            if (!gone && (ev[i].events & (EPOLLIN | EPOLLRDHUP | EPOLLHUP | EPOLLERR))) h_readable(w, c);
            else if (!gone && c->in.n && !c->want_write) h_readable(w, c);
            if (!gone) {
                int alive = 0;
                for (h_conn *x = w->conns; x && !alive; x = x->next) alive = x == c;
                if (!alive) for (int j = i + 1; j < n; j++) if (ev[j].data.ptr == u2) ev[j].data.ptr = (void *)s;
            } else for (int j = i + 1; j < n; j++) if (ev[j].data.ptr == u2) ev[j].data.ptr = (void *)s;
        }
#endif
        if (time(0) - swept >= 5) { h_sweep(w); swept = time(0); }
    }
    while (w->conns) h_close(w, w->conns);
    return 0;
}
static int h_threads(void) {
    const char *e = getenv("FLEDGE_HTTP_THREADS");
    int n = e ? atoi(e) : 0;
    if (n < 1) {
#ifdef __APPLE__
        size_t sz = sizeof n;
        if (sysctlbyname("hw.perflevel0.logicalcpu", &n, &sz, 0, 0) != 0 || n < 1) n = (int)sysconf(_SC_NPROCESSORS_ONLN);
#else
        n = (int)sysconf(_SC_NPROCESSORS_ONLN);
#endif
    }
    return n < 1 ? 1 : n > 256 ? 256 : n;
}
static void h_free_server(h_server *s) {
    if (s->fd >= 0) close(s->fd);
    if (s->wake[0] >= 0) { close(s->wake[0]); close(s->wake[1]); }
    for (int i = 0; s->w && i < s->threads; i++) if (s->w[i].q >= 0) close(s->w[i].q);
    free(s->w);
    free(s);
}
// Starts a server on port (0: a free one) with its threads. The server's number, or 0 when the port cannot be used.
int64_t fdg_http_start(int32_t port, h_handler handler) {
    if (port < 0 || port > 65535) return 0;
    h_server *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->fd = -1; s->wake[0] = s->wake[1] = -1;
    s->handler = handler;
    s->threads = h_threads();
    s->fd = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons((uint16_t)port), .sin_addr.s_addr = htonl(INADDR_ANY) };
    socklen_t al = sizeof a;
    if (s->fd < 0 || setsockopt(s->fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one) != 0 || bind(s->fd, (struct sockaddr *)&a, sizeof a) != 0 ||
        listen(s->fd, 4096) != 0 || !h_nonblock(s->fd) || getsockname(s->fd, (struct sockaddr *)&a, &al) != 0 || pipe(s->wake) != 0) {
        h_free_server(s);
        return 0;
    }
    s->port = ntohs(a.sin_port);
    s->w = calloc((size_t)s->threads, sizeof *s->w);
    if (!s->w) { h_free_server(s); return 0; }
    for (int i = 0; i < s->threads; i++) s->w[i].q = -1;
    int64_t id = 0;
    pthread_mutex_lock(&h_servers_lock);
    for (int64_t i = 1; i < H_SERVERS && !id; i++) if (!h_servers[i]) { h_servers[i] = s; id = i; }
    pthread_mutex_unlock(&h_servers_lock);
    if (!id) { h_free_server(s); return 0; }
    pthread_attr_t at;
    pthread_attr_init(&at);
    pthread_attr_setstacksize(&at, (size_t)8 << 20); // like the main thread, for deep recursion in handlers
    int started = 0;
    for (int i = 0; i < s->threads; i++) {
        h_worker *w = &s->w[i];
        w->srv = s;
#ifdef __APPLE__
        w->q = kqueue();
        struct kevent ev[2];
        EV_SET(&ev[0], s->fd, EVFILT_READ, EV_ADD, 0, 0, w);
        EV_SET(&ev[1], s->wake[0], EVFILT_READ, EV_ADD, 0, 0, s);
        if (w->q < 0 || kevent(w->q, ev, 2, 0, 0, 0) != 0) break;
#else
        w->q = epoll_create1(0);
        struct epoll_event e1 = { .events = EPOLLIN | EPOLLEXCLUSIVE, .data.ptr = w }, e2 = { .events = EPOLLIN, .data.ptr = s };
        if (w->q < 0 || epoll_ctl(w->q, EPOLL_CTL_ADD, s->fd, &e1) != 0 || epoll_ctl(w->q, EPOLL_CTL_ADD, s->wake[0], &e2) != 0) break;
#endif
        if (pthread_create(&w->t, &at, h_work, w) != 0) break;
        started++;
    }
    pthread_attr_destroy(&at);
    if (started < s->threads) {
        s->stop = 1;
        if (write(s->wake[1], "x", 1) < 0) {}
        for (int i = 0; i < started; i++) pthread_join(s->w[i].t, 0);
        pthread_mutex_lock(&h_servers_lock);
        h_servers[id] = 0;
        pthread_mutex_unlock(&h_servers_lock);
        h_free_server(s);
        return 0;
    }
    return id;
}
static h_server *h_find(int64_t id) {
    pthread_mutex_lock(&h_servers_lock);
    h_server *s = id > 0 && id < H_SERVERS ? h_servers[id] : 0;
    pthread_mutex_unlock(&h_servers_lock);
    return s;
}
int32_t fdg_http_port(int64_t id) { h_server *s = h_find(id); return s ? s->port : 0; }
// Stops the server: open connections are closed; requests being answered finish first.
void fdg_http_stop(int64_t id) {
    pthread_mutex_lock(&h_servers_lock);
    h_server *s = id > 0 && id < H_SERVERS ? h_servers[id] : 0;
    if (s) h_servers[id] = 0;
    pthread_mutex_unlock(&h_servers_lock);
    if (!s) return;
    s->stop = 1;
    if (write(s->wake[1], "x", 1) < 0) {}
    for (int i = 0; i < s->threads; i++) pthread_join(s->w[i].t, 0);
    h_free_server(s);
}
// http.serve: runs until the program ends. Gives why it could not start.
const char *fdg_http_serve(int32_t port, h_handler handler) {
    static char err[160];
    int64_t id = fdg_http_start(port, handler);
    if (!id) {
        snprintf(err, sizeof err, "cannot serve on port %d: %s", port, errno ? strerror(errno) : "no threads");
        return err;
    }
    h_server *s = h_find(id);
    fflush(stdout);
    for (int i = 0; i < s->threads; i++) pthread_join(s->w[i].t, 0);
    return "";
}
#endif // _WIN32
