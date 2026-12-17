// C side of the standard module `websocket` (std/websocket.fdg): RFC 6455 over plain TCP, server and client.
// The server gives each connection a thread of its own, which runs the handler of the program for the whole life
// of the connection, so that it can wait in receive. See spec/concurrency.md.
#ifdef _WIN32
// Windows: not ported yet (sockets and threads); every call fails with this message.
#include <stdint.h>
#include <string.h>
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);
static const char w_no[] = "the websocket module is not available on Windows yet";
// struct _Msg { data: str, error: str } and struct _Conn { _id: long, error: str }
static void *w_pair(void *a, const char *error) {
    void *m = tn_module_struct(16), *e = tn_module_text(error, (int64_t)strlen(error));
    memcpy(m, &a, 8);
    memcpy((char *)m + 8, &e, 8);
    return m;
}
void *fdg_websocket_receive(int64_t id) { (void)id; return w_pair(tn_module_text("", 0), "closed"); }
const char *fdg_websocket_send(int64_t id, const unsigned char *p, int32_t n, _Bool binary) { (void)id; (void)p; (void)n; (void)binary; return w_no; }
void fdg_websocket_close(int64_t id) { (void)id; }
_Bool fdg_websocket_is_open(int64_t id) { (void)id; return 0; }
int64_t fdg_websocket_start(int32_t port, void *handler) { (void)port; (void)handler; return 0; }
int32_t fdg_websocket_port(int64_t id) { (void)id; return 0; }
void fdg_websocket_stop(int64_t id) { (void)id; }
const char *fdg_websocket_serve(int32_t port, void *handler) { (void)port; (void)handler; return w_no; }
void *fdg_websocket_connect(const char *url, int32_t timeout_ms) { (void)url; (void)timeout_ms; return w_pair(0, w_no); }
#else
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

char *tn_mark(void);
void tn_release(char *m);
void tn_thread_init(void);
const char *tn_guarded(void (*f)(void *), void *arg);
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);

#define W_MAX_MESSAGE (16 << 20)

// ---- SHA-1 and base64, only for the handshake (Sec-WebSocket-Accept) ----
static void w_sha1(const unsigned char *m, size_t n, unsigned char out[20]) {
    uint32_t h[5] = { 0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0 };
    size_t total = ((n + 8) / 64 + 1) * 64;
    unsigned char *b = calloc(total, 1);
    if (!b) { memset(out, 0, 20); return; }
    memcpy(b, m, n);
    b[n] = 0x80;
    uint64_t bits = (uint64_t)n * 8;
    for (int i = 0; i < 8; i++) b[total - 1 - i] = (unsigned char)(bits >> (8 * i));
    for (size_t c = 0; c < total; c += 64) {
        uint32_t w[80];
        for (int i = 0; i < 16; i++) w[i] = (uint32_t)b[c + 4 * i] << 24 | (uint32_t)b[c + 4 * i + 1] << 16 | (uint32_t)b[c + 4 * i + 2] << 8 | b[c + 4 * i + 3];
        for (int i = 16; i < 80; i++) { uint32_t x = w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]; w[i] = x << 1 | x >> 31; }
        uint32_t a = h[0], bb = h[1], cc = h[2], d = h[3], e = h[4];
        for (int i = 0; i < 80; i++) {
            uint32_t f, k;
            if (i < 20) { f = (bb & cc) | (~bb & d); k = 0x5A827999; }
            else if (i < 40) { f = bb ^ cc ^ d; k = 0x6ED9EBA1; }
            else if (i < 60) { f = (bb & cc) | (bb & d) | (cc & d); k = 0x8F1BBCDC; }
            else { f = bb ^ cc ^ d; k = 0xCA62C1D6; }
            uint32_t t = (a << 5 | a >> 27) + f + e + k + w[i];
            e = d; d = cc; cc = bb << 30 | bb >> 2; bb = a; a = t;
        }
        h[0] += a; h[1] += bb; h[2] += cc; h[3] += d; h[4] += e;
    }
    free(b);
    for (int i = 0; i < 5; i++) for (int j = 0; j < 4; j++) out[4 * i + j] = (unsigned char)(h[i] >> (24 - 8 * j));
}
static void w_b64(const unsigned char *s, size_t n, char *o) {
    static const char t[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (size_t i = 0; i < n; i += 3) {
        uint32_t v = (uint32_t)s[i] << 16 | (i + 1 < n ? (uint32_t)s[i + 1] << 8 : 0) | (i + 2 < n ? s[i + 2] : 0);
        *o++ = t[v >> 18 & 63]; *o++ = t[v >> 12 & 63];
        *o++ = i + 1 < n ? t[v >> 6 & 63] : '='; *o++ = i + 2 < n ? t[v & 63] : '=';
    }
    *o = 0;
}
static void w_accept_key(const char *key, char out[32]) {
    char buf[128];
    snprintf(buf, sizeof buf, "%s258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key);
    unsigned char d[20];
    w_sha1((const unsigned char *)buf, strlen(buf), d);
    w_b64(d, 20, out);
}
static void w_random(unsigned char *p, size_t n) {
#ifdef __APPLE__
    arc4random_buf(p, n);
#else
    int fd = open("/dev/urandom", O_RDONLY);
    ssize_t k = fd >= 0 ? read(fd, p, n) : -1;
    if (fd >= 0) close(fd);
    if (k != (ssize_t)n) for (size_t i = 0; i < n; i++) p[i] = (unsigned char)rand();
#endif
}

// ---- sockets ----
typedef struct {
    int fd, client, closed;  // client: frames we send are masked
    pthread_mutex_t send_lock;
    unsigned char *buf;      // bytes read but not used yet
    size_t n, cap;
} w_sock;
#define W_SOCKS 65536
static w_sock *w_socks[W_SOCKS];
static int64_t w_next = 1;
static pthread_mutex_t w_lock = PTHREAD_MUTEX_INITIALIZER;

static int64_t w_add(int fd, int client) {
    w_sock *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->fd = fd; s->client = client;
    pthread_mutex_init(&s->send_lock, 0);
    int64_t id = 0;
    pthread_mutex_lock(&w_lock);
    for (int64_t k = 0; k < W_SOCKS - 1 && !id; k++) {
        int64_t i = (w_next + k) % (W_SOCKS - 1) + 1;
        if (!w_socks[i]) { w_socks[i] = s; id = i; w_next = i + 1; }
    }
    pthread_mutex_unlock(&w_lock);
    if (!id) { free(s); return 0; }
    return id;
}
static w_sock *w_get(int64_t id) {
    pthread_mutex_lock(&w_lock);
    w_sock *s = id > 0 && id < W_SOCKS ? w_socks[id] : 0;
    pthread_mutex_unlock(&w_lock);
    return s;
}
static void w_drop(int64_t id) {
    pthread_mutex_lock(&w_lock);
    w_sock *s = id > 0 && id < W_SOCKS ? w_socks[id] : 0;
    if (s) w_socks[id] = 0;
    pthread_mutex_unlock(&w_lock);
    if (!s) return;
    close(s->fd);
    pthread_mutex_destroy(&s->send_lock);
    free(s->buf);
    free(s);
}

static int w_write_all(int fd, const unsigned char *p, size_t n) {
    while (n) {
#ifdef MSG_NOSIGNAL
        ssize_t k = send(fd, p, n, MSG_NOSIGNAL);
#else
        ssize_t k = send(fd, p, n, 0);
#endif
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return 0;
        p += k; n -= (size_t)k;
    }
    return 1;
}
// Makes sure that s->buf holds n bytes. 0 when the connection ended first.
static int w_fill(w_sock *s, size_t n) {
    while (s->n < n) {
        if (s->cap < n) {
            size_t c = s->cap ? s->cap : 4096;
            while (c < n) c *= 2;
            unsigned char *b = realloc(s->buf, c);
            if (!b) return 0;
            s->buf = b; s->cap = c;
        }
        ssize_t k = recv(s->fd, s->buf + s->n, s->cap - s->n, 0);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return 0;
        s->n += (size_t)k;
    }
    return 1;
}
static void w_used(w_sock *s, size_t n) { memmove(s->buf, s->buf + n, s->n - n); s->n -= n; }
// to[i] = p[i] ^ key[i % 4], eight bytes at a time
static void w_mask(unsigned char *to, const unsigned char *p, size_t n, const unsigned char key[4]) {
    uint64_t k8;
    unsigned char kk[8] = { key[0], key[1], key[2], key[3], key[0], key[1], key[2], key[3] };
    memcpy(&k8, kk, 8);
    size_t i = 0;
    for (; i + 8 <= n; i += 8) { uint64_t x; memcpy(&x, p + i, 8); x ^= k8; memcpy(to + i, &x, 8); }
    for (; i < n; i++) to[i] = p[i] ^ key[i & 3];
}
static int w_frame(w_sock *s, int op, const unsigned char *p, size_t n) {
    unsigned char h[14];
    size_t k = 0;
    h[k++] = (unsigned char)(0x80 | op);
    unsigned char m = s->client ? 0x80 : 0;
    if (n < 126) h[k++] = (unsigned char)(m | n);
    else if (n < 65536) { h[k++] = m | 126; h[k++] = (unsigned char)(n >> 8); h[k++] = (unsigned char)n; }
    else { h[k++] = m | 127; for (int i = 7; i >= 0; i--) h[k++] = (unsigned char)((uint64_t)n >> (8 * i)); }
    unsigned char *masked = 0;
    if (s->client) {
        unsigned char key[4];
        w_random(key, 4);
        memcpy(h + k, key, 4); k += 4;
        masked = malloc(n ? n : 1);
        if (!masked) return 0;
        w_mask(masked, p, n, key);
        p = masked;
    }
    pthread_mutex_lock(&s->send_lock);
    // header and payload in one call: one packet for small messages
    struct iovec v[2] = { { h, k }, { (void *)p, n } };
    int ok = 1;
    ssize_t w = writev(s->fd, v, 2);
    if (w < 0) ok = 0;
    else if ((size_t)w < k) ok = w_write_all(s->fd, h + w, k - (size_t)w) && w_write_all(s->fd, p, n);
    else if ((size_t)w < k + n) ok = w_write_all(s->fd, p + (w - (ssize_t)k), k + n - (size_t)w);
    pthread_mutex_unlock(&s->send_lock);
    free(masked);
    return ok;
}

// struct _Msg { data: str, error: str }
static void *w_msg(const void *data, size_t n, const char *error) {
    void *m = tn_module_struct(16);
    void *d = tn_module_text(data ? data : "", (int64_t)n), *e = tn_module_text(error, (int64_t)strlen(error));
    memcpy(m, &d, 8);
    memcpy((char *)m + 8, &e, 8);
    return m;
}
// The next message, text or binary; error "closed" when the other side closed it.
void *fdg_websocket_receive(int64_t id) {
    w_sock *s = w_get(id);
    if (!s || s->closed) return w_msg(0, 0, "closed");
    unsigned char *msg = 0;
    size_t len = 0;
    int started = 0;
    for (;;) {
        if (!w_fill(s, 2)) { s->closed = 1; free(msg); return w_msg(0, 0, "closed"); }
        int fin = s->buf[0] & 0x80, op = s->buf[0] & 15, masked = s->buf[1] & 0x80;
        uint64_t n = s->buf[1] & 127;
        size_t head = 2;
        if (n == 126) { if (!w_fill(s, 4)) break; n = (uint64_t)s->buf[2] << 8 | s->buf[3]; head = 4; }
        else if (n == 127) { if (!w_fill(s, 10)) break; n = 0; for (int i = 0; i < 8; i++) n = n << 8 | s->buf[2 + i]; head = 10; }
        if (s->buf[0] & 0x70 || masked != (s->client ? 0 : 0x80) || n > W_MAX_MESSAGE || len + n > W_MAX_MESSAGE ||
            (op >= 8 && (n > 125 || !fin))) {
            w_frame(s, 8, (const unsigned char *)"\x03\xea", 2); // 1002: protocol error
            s->closed = 1;
            free(msg);
            return w_msg(0, 0, "protocol error");
        }
        size_t mk = masked ? 4 : 0;
        if (!w_fill(s, head + mk + (size_t)n)) break;
        unsigned char *p = s->buf + head + mk;
        if (masked) w_mask(p, p, (size_t)n, s->buf + head);
        if (op == 9) { w_frame(s, 10, p, (size_t)n); w_used(s, head + mk + (size_t)n); continue; } // ping: pong
        if (op == 10) { w_used(s, head + mk + (size_t)n); continue; }
        if (op == 8) {
            w_frame(s, 8, p, n >= 2 ? 2 : 0); // answer the close with its code
            s->closed = 1;
            free(msg);
            return w_msg(0, 0, "closed");
        }
        if ((op == 0) != started || (op != 0 && op != 1 && op != 2)) {
            w_frame(s, 8, (const unsigned char *)"\x03\xea", 2);
            s->closed = 1;
            free(msg);
            return w_msg(0, 0, "protocol error");
        }
        unsigned char *m2 = realloc(msg, len + (size_t)n + 1);
        if (!m2) break;
        msg = m2;
        memcpy(msg + len, p, (size_t)n);
        len += (size_t)n;
        started = 1;
        w_used(s, head + mk + (size_t)n);
        if (fin) {
            void *r = w_msg(msg, len, "");
            free(msg);
            return r;
        }
    }
    s->closed = 1;
    free(msg);
    return w_msg(0, 0, "closed");
}
// Sends a text (binary 0) or binary message. "" or why not.
const char *fdg_websocket_send(int64_t id, const unsigned char *p, int32_t n, _Bool binary) {
    w_sock *s = w_get(id);
    if (!s || s->closed) return "closed";
    return w_frame(s, binary ? 2 : 1, p, (size_t)n) ? "" : "closed";
}
void fdg_websocket_close(int64_t id) {
    w_sock *s = w_get(id);
    if (s && !s->closed) { w_frame(s, 8, (const unsigned char *)"\x03\xe8", 2); s->closed = 1; }
    if (s && s->client) {
        // wait a moment for the server's close, so that it does not see a reset
        struct timeval t = { 1, 0 };
        setsockopt(s->fd, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
        shutdown(s->fd, SHUT_WR);
        char b[256];
        while (recv(s->fd, b, sizeof b, 0) > 0) {}
    }
    w_drop(id);
}
_Bool fdg_websocket_is_open(int64_t id) { w_sock *s = w_get(id); return s && !s->closed; }

// Reads an HTTP head (up to the empty line) from fd into b. Its length, or 0.
static size_t w_head(int fd, char *b, size_t cap, size_t *got) {
    size_t n = 0;
    for (;;) {
        for (size_t i = 3; i < n; i++) if (memcmp(b + i - 3, "\r\n\r\n", 4) == 0) { *got = n; return i + 1; }
        if (n + 1 >= cap) return 0;
        ssize_t k = recv(fd, b + n, cap - 1 - n, 0);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return 0;
        n += (size_t)k;
        b[n] = 0;
    }
}
// value of header `name` in the head h, copied to out
static int w_header(const char *h, size_t n, const char *name, char *out, size_t cap) {
    size_t kn = strlen(name);
    for (const char *l = memchr(h, '\n', n); l && l < h + n; l = memchr(l, '\n', (size_t)(h + n - l))) {
        l++;
        if (l + kn < h + n && strncasecmp(l, name, kn) == 0 && l[kn] == ':') {
            const char *v = l + kn + 1, *e = memchr(v, '\r', (size_t)(h + n - v));
            while (v < e && (*v == ' ' || *v == '\t')) v++;
            size_t vn = (size_t)(e - v);
            if (!e || vn >= cap) return 0;
            memcpy(out, v, vn);
            out[vn] = 0;
            return 1;
        }
    }
    return 0;
}

// ---- server ----
typedef void *w_handler; // a Fledge function value fn(Socket): the code is the first word, and takes the closure
typedef struct { int fd, port, stop, wake[2]; w_handler handler; pthread_t t; } w_server;
#define W_SERVERS 64
static w_server *w_servers[W_SERVERS];
typedef struct { w_handler handler; int fd; } w_conn;
typedef struct { w_handler handler; int64_t id; } w_call;
static void w_call_handler(void *u) {
    w_call *c = u;
    void *sock = tn_module_struct(8);
    memcpy(sock, &c->id, 8);
    ((void (*)(void *, void *)) * (void **)c->handler)(c->handler, sock);
}
static void w_block_signals(void) {
    sigset_t all;
    sigfillset(&all);
    sigdelset(&all, SIGSEGV); sigdelset(&all, SIGBUS); sigdelset(&all, SIGILL); sigdelset(&all, SIGFPE);
    pthread_sigmask(SIG_BLOCK, &all, 0);
}
static void *w_connection(void *u) {
    w_conn c = *(w_conn *)u;
    free(u);
    tn_thread_init();
    w_block_signals();
    char head[8192], key[128], up[64], ver[16];
    size_t got = 0, n = w_head(c.fd, head, sizeof head, &got);
    int ok = n && strncmp(head, "GET ", 4) == 0 && w_header(head, n, "sec-websocket-key", key, sizeof key) &&
             w_header(head, n, "upgrade", up, sizeof up) && strcasecmp(up, "websocket") == 0;
    if (!ok) {
        static const char bad[] = "HTTP/1.1 400 Bad Request\r\nContent-Length: 28\r\nConnection: close\r\n\r\nexpected a websocket request";
        w_write_all(c.fd, (const unsigned char *)bad, sizeof bad - 1);
        close(c.fd);
        return 0;
    }
    if (!w_header(head, n, "sec-websocket-version", ver, sizeof ver) || strcmp(ver, "13") != 0) {
        static const char bad[] = "HTTP/1.1 426 Upgrade Required\r\nSec-WebSocket-Version: 13\r\nContent-Length: 0\r\n\r\n";
        w_write_all(c.fd, (const unsigned char *)bad, sizeof bad - 1);
        close(c.fd);
        return 0;
    }
    char acc[32], resp[256];
    w_accept_key(key, acc);
    int rn = snprintf(resp, sizeof resp, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: %s\r\n\r\n", acc);
    if (!w_write_all(c.fd, (const unsigned char *)resp, (size_t)rn)) { close(c.fd); return 0; }
    int64_t id = w_add(c.fd, 0);
    if (!id) { close(c.fd); return 0; }
    w_sock *s = w_get(id);
    if (got > n) { // frames that came with the head
        s->buf = malloc(got - n);
        if (s->buf) { memcpy(s->buf, head + n, got - n); s->n = s->cap = got - n; }
    }
    w_call call = { c.handler, id };
    char *mark = tn_mark();
    const char *err = tn_guarded(w_call_handler, &call);
    if (err) fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s,\"websocket\":true}\n", err);
    tn_release(mark);
    if (!s->closed) { w_frame(s, 8, (const unsigned char *)(err ? "\x03\xf3" : "\x03\xe8"), 2); s->closed = 1; } // 1011 or 1000
    shutdown(s->fd, SHUT_WR);
    struct timeval t = { 1, 0 };
    setsockopt(s->fd, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
    char b[256];
    while (recv(s->fd, b, sizeof b, 0) > 0) {}
    w_drop(id);
    return 0;
}
static void *w_accepting(void *u) {
    w_server *s = u;
    w_block_signals();
    pthread_attr_t at;
    pthread_attr_init(&at);
    pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&at, (size_t)8 << 20);
    while (!s->stop) {
        fd_set r;
        FD_ZERO(&r);
        FD_SET(s->fd, &r);
        FD_SET(s->wake[0], &r);
        int mx = s->fd > s->wake[0] ? s->fd : s->wake[0];
        if (select(mx + 1, &r, 0, 0, 0) <= 0 || s->stop) continue;
        int fd = accept(s->fd, 0, 0);
        if (fd < 0) continue;
        int one = 1;
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
#ifdef SO_NOSIGPIPE
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
        w_conn *c = malloc(sizeof *c);
        pthread_t t;
        if (!c) { close(fd); continue; }
        c->handler = s->handler; c->fd = fd;
        if (pthread_create(&t, &at, w_connection, c) != 0) { free(c); close(fd); }
    }
    pthread_attr_destroy(&at);
    return 0;
}
int64_t fdg_websocket_start(int32_t port, w_handler handler) {
    if (port < 0 || port > 65535) return 0;
    w_server *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->handler = handler;
    s->fd = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons((uint16_t)port), .sin_addr.s_addr = htonl(INADDR_ANY) };
    socklen_t al = sizeof a;
    if (s->fd < 0 || setsockopt(s->fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one) != 0 || bind(s->fd, (struct sockaddr *)&a, sizeof a) != 0 ||
        listen(s->fd, 1024) != 0 || getsockname(s->fd, (struct sockaddr *)&a, &al) != 0 || pipe(s->wake) != 0) {
        if (s->fd >= 0) close(s->fd);
        free(s);
        return 0;
    }
    s->port = ntohs(a.sin_port);
    int64_t id = 0;
    pthread_mutex_lock(&w_lock);
    for (int64_t i = 1; i < W_SERVERS && !id; i++) if (!w_servers[i]) { w_servers[i] = s; id = i; }
    pthread_mutex_unlock(&w_lock);
    if (!id || pthread_create(&s->t, 0, w_accepting, s) != 0) {
        if (id) { pthread_mutex_lock(&w_lock); w_servers[id] = 0; pthread_mutex_unlock(&w_lock); }
        close(s->fd); close(s->wake[0]); close(s->wake[1]); free(s);
        return 0;
    }
    return id;
}
int32_t fdg_websocket_port(int64_t id) {
    pthread_mutex_lock(&w_lock);
    w_server *s = id > 0 && id < W_SERVERS ? w_servers[id] : 0;
    pthread_mutex_unlock(&w_lock);
    return s ? s->port : 0;
}
// Stops taking new connections; open ones go on until their handlers return.
void fdg_websocket_stop(int64_t id) {
    pthread_mutex_lock(&w_lock);
    w_server *s = id > 0 && id < W_SERVERS ? w_servers[id] : 0;
    if (s) w_servers[id] = 0;
    pthread_mutex_unlock(&w_lock);
    if (!s) return;
    s->stop = 1;
    if (write(s->wake[1], "x", 1) < 0) {}
    pthread_join(s->t, 0);
    close(s->fd); close(s->wake[0]); close(s->wake[1]);
    free(s);
}
const char *fdg_websocket_serve(int32_t port, w_handler handler) {
    static char err[160];
    int64_t id = fdg_websocket_start(port, handler);
    if (!id) { snprintf(err, sizeof err, "cannot serve on port %d: %s", port, errno ? strerror(errno) : "no thread"); return err; }
    pthread_mutex_lock(&w_lock);
    w_server *s = w_servers[id];
    pthread_mutex_unlock(&w_lock);
    fflush(stdout);
    pthread_join(s->t, 0);
    return "";
}

// ---- client ----
// struct _Conn { _id: long, error: str }
static void *w_conn_result(int64_t id, const char *error) {
    void *r = tn_module_struct(16);
    void *e = tn_module_text(error, (int64_t)strlen(error));
    memcpy(r, &id, 8);
    memcpy((char *)r + 8, &e, 8);
    return r;
}
void *fdg_websocket_connect(const char *url, int32_t timeout_ms) {
    char host[256], path[2048] = "/", port[8] = "80";
    const char *p;
    if (strncmp(url, "ws://", 5) == 0) p = url + 5;
    else if (strncmp(url, "wss://", 6) == 0) return w_conn_result(0, "wss:// (TLS) is not supported yet: use ws:// behind a proxy");
    else return w_conn_result(0, "a websocket URL starts with ws://");
    size_t hn = strcspn(p, ":/?");
    if (!hn || hn >= sizeof host) return w_conn_result(0, "no host in the URL");
    memcpy(host, p, hn); host[hn] = 0;
    p += hn;
    if (*p == ':') {
        size_t pn = strcspn(++p, "/?");
        if (!pn || pn >= sizeof port) return w_conn_result(0, "bad port in the URL");
        memcpy(port, p, pn); port[pn] = 0;
        p += pn;
    }
    if (*p) {
        if (strlen(p) + 2 >= sizeof path) return w_conn_result(0, "the URL is too long");
        snprintf(path, sizeof path, "%s%s", *p == '?' ? "/" : "", p);
    }
    for (const char *q = path; *q; q++) if (*q == '\r' || *q == '\n' || *q == ' ') return w_conn_result(0, "bad characters in the URL");
    struct addrinfo hints = { .ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM }, *ai = 0;
    int g = getaddrinfo(host, port, &hints, &ai);
    if (g != 0) return w_conn_result(0, gai_strerror(g));
    int fd = -1;
    struct timeval t = { (timeout_ms > 0 ? timeout_ms : 30000) / 1000, ((timeout_ms > 0 ? timeout_ms : 30000) % 1000) * 1000 };
    for (struct addrinfo *a = ai; a && fd < 0; a = a->ai_next) {
        fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (fd < 0) continue;
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &t, sizeof t);
        if (connect(fd, a->ai_addr, a->ai_addrlen) != 0) { close(fd); fd = -1; }
    }
    freeaddrinfo(ai);
    if (fd < 0) { char e[200]; snprintf(e, sizeof e, "cannot connect to %s:%s: %s", host, port, strerror(errno)); return w_conn_result(0, e); }
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
#ifdef SO_NOSIGPIPE
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
    unsigned char raw[16];
    char key[32], acc[32], req[2600], head[8192], got_acc[64];
    w_random(raw, 16);
    w_b64(raw, 16, key);
    w_accept_key(key, acc);
    int n = snprintf(req, sizeof req, "GET %s HTTP/1.1\r\nHost: %s:%s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n", path, host, port, key);
    size_t got = 0, hl;
    if (!w_write_all(fd, (const unsigned char *)req, (size_t)n) || !(hl = w_head(fd, head, sizeof head, &got))) { close(fd); return w_conn_result(0, "no answer to the handshake"); }
    if (strncmp(head, "HTTP/1.1 101", 12) != 0 || !w_header(head, hl, "sec-websocket-accept", got_acc, sizeof got_acc) || strcmp(got_acc, acc) != 0) {
        char e[120];
        snprintf(e, sizeof e, "the server refused the websocket: %.40s", head);
        char *cr = strchr(e, '\r');
        if (cr) *cr = 0;
        close(fd);
        return w_conn_result(0, e);
    }
    struct timeval none = { 0, 0 };
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &none, sizeof none); // receive waits as long as it takes
    int64_t id = w_add(fd, 1);
    if (!id) { close(fd); return w_conn_result(0, "too many sockets"); }
    w_sock *s = w_get(id);
    if (got > hl) {
        s->buf = malloc(got - hl);
        if (s->buf) { memcpy(s->buf, head + hl, got - hl); s->n = s->cap = got - hl; }
    }
    return w_conn_result(id, "");
}
#endif // _WIN32
