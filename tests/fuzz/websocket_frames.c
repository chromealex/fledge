// Fuzzer of the frame reader of std/websocket.c (fdg_websocket_receive), under ASan/UBSan, without a network:
// the bytes go into one end of a socketpair, the server side of a connection reads them. Frames are made
// (lengths of 7, 16 and 64 bits, masks, fragments, control frames) and then mutated. What is sent back must be
// frames too. Built and run by tests/fuzz.sh.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifndef _WIN32
#include <sys/socket.h>
#include <unistd.h>
#endif

// ---- the runtime and std/http.c, as far as websocket.c needs them ----
static void *kept[4096];
static int nkept;
// tests/run.sh shows the lines of a failed script that have FAIL
static void stop(const char *what, int err) { fprintf(stderr, "FAIL %s, error %d\n", what, err); abort(); }
static void *keep(void *p) { if (!p || nkept == 4096) stop("no memory, or more than 4096 blocks for one input", 0); kept[nkept++] = p; return p; }
static void drop_all(void) { while (nkept) free(kept[--nkept]); }
char *tn_mark(void) { return 0; }
void tn_release(char *m) { (void)m; }
void tn_thread_new(void) {}
void tn_thread_lost(void) {}
void tn_thread_init(void) {}
int64_t tn_monotonic(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec; }
void tn_thread_end(void) {}
void tn_fn_keep(void *f) { (void)f; }
void tn_fn_drop(void *f) { (void)f; }
const char *tn_guarded(void (*f)(void *), void *arg) { f(arg); return 0; }
void tn_cap_net(const char *host, int32_t port, int32_t listen) { (void)host; (void)port; (void)listen; } // allows all
void *tn_module_text(const char *s, int64_t n) {
    char *p = keep(malloc((size_t)n + 4));
    int32_t k = (int32_t)n;
    memcpy(p, &k, 4);
    if (n) memcpy(p + 4, s, (size_t)n);
    return p;
}
void *tn_module_struct(int64_t n) { return keep(calloc(1, (size_t)n)); }
const char *h_tls_error(void) { return "no TLS in the fuzzer"; }
void *h_tls_context(int server, const char *cert, const char *key, char *err, size_t errn) { (void)server; (void)cert; (void)key; snprintf(err, errn, "no"); return 0; }
void h_tls_context_free(void *c) { (void)c; }
void *h_tls_new(void *ctx, int fd, const char *host) { (void)ctx; (void)fd; (void)host; return 0; }
int h_tls_read(void *s, void *p, size_t n) { (void)s; (void)p; (void)n; return -1; }
int h_tls_write(void *s, const void *p, size_t n) { (void)s; (void)p; (void)n; return -1; }
void h_tls_failed(void *s, char *err, size_t n) { (void)s; snprintf(err, n, "no"); }
void h_tls_free(void *s, int polite) { (void)s; (void)polite; }

#include "../../std/websocket.c"

#ifdef _WIN32
// Windows has no socketpair: two ends of a TCP connection on 127.0.0.1
static int socketpair(int domain, int type, int proto, int sv[2]) {
    (void)domain; (void)type; (void)proto;
    nc_startup();
    SOCKET l = socket(AF_INET, SOCK_STREAM, 0), a = INVALID_SOCKET, b = INVALID_SOCKET;
    struct sockaddr_in in = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) };
    int al = sizeof in;
    if (l != INVALID_SOCKET && bind(l, (struct sockaddr *)&in, sizeof in) == 0 && listen(l, 1) == 0 && getsockname(l, (struct sockaddr *)&in, &al) == 0 &&
        (a = socket(AF_INET, SOCK_STREAM, 0)) != INVALID_SOCKET && connect(a, (struct sockaddr *)&in, sizeof in) == 0) b = accept(l, 0, 0);
    int err = b == INVALID_SOCKET ? WSAGetLastError() : 0;
    if (l != INVALID_SOCKET) closesocket(l);
    if (b == INVALID_SOCKET) { if (a != INVALID_SOCKET) closesocket(a); WSASetLastError(err); return -1; }
    sv[0] = (int)a; sv[1] = (int)b;
    return 0;
}
// Each input takes a connection, and Windows keeps the port of about every second one for two minutes: a fast machine, or a
// second run at once, uses all 16384 of them up
static int sock_err(void) { return WSAGetLastError(); }
static int no_ports(int err) { return err == WSAEADDRINUSE || err == WSAENOBUFS; }
#define write(fd, p, n) nc_send((fd), (p), (n))
#define read(fd, p, n) nc_recv((fd), (p), (n))
#define close(fd) nc_close(fd)
#else
static int sock_err(void) { return errno; }
static int no_ports(int err) { (void)err; return 0; }
#endif

static uint64_t rng = 88172645463325252ull;
static uint64_t rnd(void) { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; return rng; }

// a frame from a client: masked unless `unmasked`
static size_t frame(unsigned char *o, int fin, int op, const unsigned char *p, size_t n, int unmasked, int wide) {
    size_t k = 0;
    o[k++] = (unsigned char)((fin ? 0x80 : 0) | op);
    unsigned char m = unmasked ? 0 : 0x80;
    if (n < 126 && !wide) o[k++] = (unsigned char)(m | n);
    else if (n < 65536 && wide != 2) { o[k++] = m | 126; o[k++] = (unsigned char)(n >> 8); o[k++] = (unsigned char)n; }
    else { o[k++] = m | 127; for (int i = 7; i >= 0; i--) o[k++] = (unsigned char)((uint64_t)n >> (8 * i)); }
    unsigned char key[4] = { (unsigned char)rnd(), (unsigned char)rnd(), (unsigned char)rnd(), (unsigned char)rnd() };
    if (!unmasked) { memcpy(o + k, key, 4); k += 4; }
    for (size_t i = 0; i < n; i++) o[k + i] = unmasked ? p[i] : p[i] ^ key[i & 3];
    return k + n;
}

// Gives the bytes to the server side of a connection and reads messages until it is closed. 0: there is no port left
static int run(const unsigned char *d, size_t n) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) {
        int err = sock_err();
        if (no_ports(err)) return 0;
        stop("no pair of sockets", err);
    }
    int big = 1 << 22;
    setsockopt(sv[0], SOL_SOCKET, SO_SNDBUF, (const char *)&big, sizeof big);
    setsockopt(sv[1], SOL_SOCKET, SO_RCVBUF, (const char *)&big, sizeof big);
    setsockopt(sv[1], SOL_SOCKET, SO_SNDBUF, (const char *)&big, sizeof big);
    if (n && write(sv[0], d, n) != (ssize_t)n) stop("the input does not go into the socket", sock_err());
    shutdown(sv[0], SHUT_WR);
    w_io io;
    w_io_init(&io, sv[1], 0);
    int64_t id = w_add(&io, 0);
    if (!id) stop("w_add takes no socket", 0);
    for (int i = 0; i < 10000; i++) {
        void *m = fdg_websocket_receive(id);
        void *e;
        memcpy(&e, (char *)m + 8, 8);
        int32_t en;
        memcpy(&en, e, 4);
        drop_all();
        if (en) break; // closed, or a protocol error
    }
    w_sock *s = w_get(id);
    if (!s) stop("w_get has no socket", 0);
    w_drop(s);
    w_put(id, s);
    // what the server sent back: whole unmasked frames
    unsigned char back[65536];
    ssize_t k = read(sv[0], back, sizeof back);
    for (ssize_t at = 0; k > 0 && at < k;) {
        if (k - at < 2 || (back[at + 1] & 0x80)) stop("bad frame back", 0);
        size_t len = back[at + 1] & 127, h = 2;
        if (len == 126) { len = (size_t)back[at + 2] << 8 | back[at + 3]; h = 4; }
        else if (len == 127) break; // pongs are at most 125 bytes; nothing larger comes back
        at += (ssize_t)(h + len);
    }
    close(sv[0]);
    return 1;
}

int main(int argc, char **argv) {
    double seconds = argc > 1 ? atof(argv[1]) : 5;
    if (argc > 2) rng = strtoull(argv[2], 0, 10) | 1;
    enum { CAP = 1 << 18 };
    unsigned char *d = malloc(CAP), *pay = malloc(70000);
    for (int i = 0; i < 70000; i++) pay[i] = (unsigned char)rnd();
    int64_t t0 = tn_monotonic();
    int ports = 1;
    long runs = 0;
    for (;; runs++) {
        if ((runs & 63) == 0 && (double)(tn_monotonic() - t0) / 1e9 > seconds) break;
        // a row of frames
        size_t n = 0;
        int frames = 1 + (int)(rnd() % 6);
        for (int f = 0; f < frames; f++) {
            static const size_t sizes[] = { 0, 1, 2, 125, 126, 127, 200, 65535, 65536, 66000 };
            size_t len = sizes[rnd() % 10];
            int op = (int)(rnd() % 4 == 0 ? rnd() % 16 : (int[]){ 0, 1, 2, 8, 9, 10 }[rnd() % 6]);
            if (n + len + 14 > 100000) break; // what a socketpair takes at once
            n += frame(d + n, (int)(rnd() % 4 != 0), op, pay, len, rnd() % 16 == 0, (int)(rnd() % 8 == 0 ? 1 + rnd() % 2 : 0));
        }
        // mutations
        int times = (int)(rnd() % 4);
        while (times-- && n) {
            size_t at = rnd() % n;
            switch (rnd() % 4) {
            case 0: d[at] ^= (unsigned char)(1 << (rnd() % 8)); break;
            case 1: d[at] = (unsigned char)rnd(); break;
            case 2: n = at; break; // cut short
            case 3: if (at + 1 < n) d[at + 1] = 0xff; break; // a huge length
            }
        }
        if (!run(d, n)) {
            if (!runs) stop("no port left for the first input", 0);
            ports = 0;
            break;
        }
    }
    free(d); free(pay);
    printf("fuzz websocket: %ld inputs%s\n", runs, ports ? "" : " (no port left)");
    return 0;
}
