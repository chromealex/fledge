// C side of the standard module `websocket` (std/websocket.fdg): RFC 6455 over TCP or TLS (wss://), server and client.
// TLS is OpenSSL, through the h_tls_* functions of std/http.c (std/websocket.fdg uses http, so both are there).
// The server gives each connection a thread of its own, which runs the handler of the program for the whole life
// of the connection, so that it can wait in receive. See spec/concurrency.md.
// ---- sockets, threads and libraries on POSIX and on Windows (Winsock 2, WSAPoll) ----
// The same block is in std/http.c and std/websocket.c, which release builds paste into one file: hence the guard.
#ifndef FDG_NET_COMPAT
#define FDG_NET_COMPAT
#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <sys/types.h>
#ifndef pthread_mutex_lock // as in src/runtime.c, which defines them when it comes before
#define pthread_mutex_t SRWLOCK
#define PTHREAD_MUTEX_INITIALIZER SRWLOCK_INIT
#define pthread_mutex_lock AcquireSRWLockExclusive
#define pthread_mutex_unlock ReleaseSRWLockExclusive
#endif
#ifndef pthread_mutex_init
#define pthread_mutex_init(m, a) InitializeSRWLock(m)
#define pthread_mutex_destroy(m) ((void)(m))
#endif
#ifndef pthread_once
#define pthread_once_t INIT_ONCE
#define PTHREAD_ONCE_INIT INIT_ONCE_STATIC_INIT
static BOOL CALLBACK nc_once_run(PINIT_ONCE o, PVOID f, PVOID *c) { (void)o; (void)c; ((void (*)(void))(uintptr_t)f)(); return TRUE; }
#define pthread_once(o, f) InitOnceExecuteOnce((o), nc_once_run, (PVOID)(uintptr_t)(f), NULL)
#endif
#ifndef SHUT_WR
#define SHUT_WR SD_SEND
#endif
#define nc_poll(p, n, ms) WSAPoll((p), (ULONG)(n), (ms))
#define NC_REUSE SO_EXCLUSIVEADDRUSE // SO_REUSEADDR on Windows would let two servers take one port
typedef HANDLE nc_thread;
// Winsock needs WSAStartup before the first socket; it counts calls, so a second one does no harm
static __attribute__((unused)) void nc_startup(void) {
    static volatile LONG done;
    if (!done) { WSADATA d; WSAStartup(MAKEWORD(2, 2), &d); done = 1; }
}
static __attribute__((unused)) void nc_wall(int64_t *sec, int64_t *nsec) {
    FILETIME f;
    GetSystemTimeAsFileTime(&f); // 100 ns since 1601
    uint64_t t = ((uint64_t)f.dwHighDateTime << 32 | f.dwLowDateTime) - 116444736000000000ULL;
    *sec = (int64_t)(t / 10000000); *nsec = (int64_t)(t % 10000000) * 100;
}
static __attribute__((unused)) void nc_gmtime(time_t t, struct tm *g) { gmtime_s(g, &t); }
static __attribute__((unused)) int nc_pid(void) { return (int)GetCurrentProcessId(); }
// Sockets are kept in an int, as on POSIX: Windows gives handles that fit in 32 bits, and INVALID_SOCKET becomes -1.
static __attribute__((unused)) void nc_close(int fd) { closesocket((SOCKET)(intptr_t)fd); }
static __attribute__((unused)) int nc_nonblock(int fd) { u_long one = 1; return ioctlsocket((SOCKET)(intptr_t)fd, FIONBIO, &one) == 0; }
// errno for the last Winsock error, so that the code after it is the same as on POSIX
static __attribute__((unused)) void nc_errno(void) {
    int e = WSAGetLastError();
    errno = e == WSAEWOULDBLOCK ? EAGAIN : e == WSAEINTR ? EINTR : e == WSAECONNRESET ? ECONNRESET : EIO;
}
static __attribute__((unused)) ssize_t nc_recv(int fd, void *p, size_t n) {
    int k = recv((SOCKET)(intptr_t)fd, (char *)p, n > INT_MAX ? INT_MAX : (int)n, 0);
    if (k < 0) nc_errno();
    return k;
}
typedef int nc_quiet; // Windows has no SIGPIPE
static __attribute__((unused)) void nc_quiet_on(nc_quiet *q) { *q = 0; }
static __attribute__((unused)) void nc_quiet_off(nc_quiet *q) { (void)q; }
static __attribute__((unused)) ssize_t nc_send(int fd, const void *p, size_t n) {
    int k = send((SOCKET)(intptr_t)fd, (const char *)p, n > INT_MAX ? INT_MAX : (int)n, 0);
    if (k < 0) nc_errno();
    return k;
}
// SO_RCVTIMEO or SO_SNDTIMEO in ms; 0: none
static __attribute__((unused)) void nc_timeout(int fd, int opt, int ms) { DWORD d = (DWORD)ms; setsockopt((SOCKET)(intptr_t)fd, SOL_SOCKET, opt, (const char *)&d, sizeof d); }
// the text of the last socket error
static __attribute__((unused)) const char *nc_error(void) {
    static __thread char b[200];
    int e = WSAGetLastError();
    if (!FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS, 0, (DWORD)e, 0, b, sizeof b, 0)) snprintf(b, sizeof b, "socket error %d", e);
    for (size_t n = strlen(b); n && (b[n - 1] == '\n' || b[n - 1] == '\r' || b[n - 1] == '.'); n--) b[n - 1] = 0;
    return b;
}
// A wake-up for threads that wait in poll or select: w[0] can be read for good once nc_wake was called. Windows
// has no pipe that WSAPoll takes, so it is a UDP socket on 127.0.0.1 that sends to itself.
static __attribute__((unused)) int nc_wake_open(int w[2]) {
    SOCKET s = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) };
    if (s == INVALID_SOCKET) return 0;
    if (bind(s, (struct sockaddr *)&a, sizeof a) != 0) { closesocket(s); return 0; }
    w[0] = (int)s; w[1] = -1;
    return 1;
}
static __attribute__((unused)) void nc_wake(int w[2]) {
    struct sockaddr_in a;
    int al = sizeof a;
    if (getsockname((SOCKET)(intptr_t)w[0], (struct sockaddr *)&a, &al) == 0) sendto((SOCKET)(intptr_t)w[0], "x", 1, 0, (struct sockaddr *)&a, al);
}
static __attribute__((unused)) void nc_wake_close(int w[2]) { if (w[0] >= 0) nc_close(w[0]); w[0] = w[1] = -1; }
// a library: a name on the search path, or a full path, whose own libraries are then looked for next to it
static __attribute__((unused)) void *nc_dlopen(const char *name) { return (void *)LoadLibraryExA(name, 0, strchr(name, '\\') ? LOAD_WITH_ALTERED_SEARCH_PATH : 0); }
static __attribute__((unused)) void *nc_dlsym(void *l, const char *name) { return (void *)(uintptr_t)GetProcAddress((HMODULE)l, name); }
static __attribute__((unused)) int nc_cpus(void) { return (int)GetActiveProcessorCount(ALL_PROCESSOR_GROUPS); }
static __attribute__((unused)) void nc_block_signals(void) {} // Ctrl-C comes on a thread of its own on Windows
typedef struct { void *(*f)(void *); void *a; } nc_start;
static __attribute__((unused)) DWORD WINAPI nc_run(void *u) { nc_start s = *(nc_start *)u; free(u); s.f(s.a); return 0; }
static __attribute__((unused)) int nc_spawn(nc_thread *t, void *(*f)(void *), void *a) {
    nc_start *s = malloc(sizeof *s);
    if (!s) return 0;
    s->f = f; s->a = a;
    HANDLE h = CreateThread(0, (size_t)8 << 20, nc_run, s, STACK_SIZE_PARAM_IS_A_RESERVATION, 0);
    if (!h) { free(s); return 0; }
    if (t) *t = h; else CloseHandle(h);
    return 1;
}
static __attribute__((unused)) void nc_join(nc_thread t) { WaitForSingleObject(t, INFINITE); CloseHandle(t); }
#else
#include <arpa/inet.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <unistd.h>
#define nc_poll poll
#define NC_REUSE SO_REUSEADDR
typedef pthread_t nc_thread;
static __attribute__((unused)) void nc_startup(void) {}
static __attribute__((unused)) void nc_wall(int64_t *sec, int64_t *nsec) { struct timespec t; clock_gettime(CLOCK_REALTIME, &t); *sec = t.tv_sec; *nsec = t.tv_nsec; }
static __attribute__((unused)) void nc_gmtime(time_t t, struct tm *g) { gmtime_r(&t, g); }
static __attribute__((unused)) int nc_pid(void) { return (int)getpid(); }
static __attribute__((unused)) void nc_close(int fd) { close(fd); }
static __attribute__((unused)) int nc_nonblock(int fd) { int f = fcntl(fd, F_GETFL, 0); return f >= 0 && fcntl(fd, F_SETFL, f | O_NONBLOCK) == 0; }
static __attribute__((unused)) ssize_t nc_recv(int fd, void *p, size_t n) { return recv(fd, p, n, 0); }
static __attribute__((unused)) ssize_t nc_send(int fd, const void *p, size_t n) {
#ifdef MSG_NOSIGNAL
    return send(fd, p, n, MSG_NOSIGNAL);
#else
    return send(fd, p, n, 0);
#endif
}
// Around calls of libraries that may write to a connection: when the other side has closed it, the write fails, and
// SIGPIPE does not end the program. Only for this thread: the setting of the process belongs to the program or its host.
typedef struct { int on; sigset_t old; } nc_quiet;
#ifdef __APPLE__ // the sockets have SO_NOSIGPIPE, those of libcurl too
static __attribute__((unused)) void nc_quiet_on(nc_quiet *q) { q->on = 0; }
static __attribute__((unused)) void nc_quiet_off(nc_quiet *q) { (void)q; }
#else
static __attribute__((unused)) void nc_quiet_on(nc_quiet *q) {
    sigset_t s;
    sigemptyset(&s); sigaddset(&s, SIGPIPE);
    q->on = pthread_sigmask(SIG_BLOCK, &s, &q->old) == 0 && !sigismember(&q->old, SIGPIPE);
}
static __attribute__((unused)) void nc_quiet_off(nc_quiet *q) {
    if (!q->on) return;
    int e = errno;
    sigset_t s;
    sigemptyset(&s); sigaddset(&s, SIGPIPE);
    struct timespec now = { 0, 0 };
    while (sigtimedwait(&s, 0, &now) < 0 && errno == EINTR) {} // takes away the one that came meanwhile
    pthread_sigmask(SIG_SETMASK, &q->old, 0);
    errno = e;
}
#endif
static __attribute__((unused)) void nc_timeout(int fd, int opt, int ms) { struct timeval t = { ms / 1000, (ms % 1000) * 1000 }; setsockopt(fd, SOL_SOCKET, opt, &t, sizeof t); }
static __attribute__((unused)) const char *nc_error(void) { return strerror(errno); }
static __attribute__((unused)) int nc_wake_open(int w[2]) { return pipe(w) == 0; }
static __attribute__((unused)) void nc_wake(int w[2]) { if (write(w[1], "x", 1) < 0) {} }
static __attribute__((unused)) void nc_wake_close(int w[2]) { if (w[0] >= 0) { close(w[0]); close(w[1]); } w[0] = w[1] = -1; }
static __attribute__((unused)) void *nc_dlopen(const char *name) { return dlopen(name, RTLD_NOW | RTLD_LOCAL); }
static __attribute__((unused)) void *nc_dlsym(void *l, const char *name) { return dlsym(l, name); }
static __attribute__((unused)) int nc_cpus(void) { return (int)sysconf(_SC_NPROCESSORS_ONLN); }
// signals such as Ctrl-C go to the main thread
static __attribute__((unused)) void nc_block_signals(void) {
    sigset_t all;
    sigfillset(&all);
    sigdelset(&all, SIGSEGV); sigdelset(&all, SIGBUS); sigdelset(&all, SIGILL); sigdelset(&all, SIGFPE);
    pthread_sigmask(SIG_BLOCK, &all, 0);
}
// Starts f(a) on a thread with 8 MB of stack, like the main thread, for deep recursion in handlers. t: 0 for a
// thread that is not joined. 0 when it cannot start.
static __attribute__((unused)) int nc_spawn(nc_thread *t, void *(*f)(void *), void *a) {
    pthread_attr_t at;
    pthread_t tmp;
    pthread_attr_init(&at);
    pthread_attr_setstacksize(&at, (size_t)9 << 20);
    pthread_attr_setguardsize(&at, (size_t)1 << 20); // TN_GUARD in src/runtime.c
    if (!t) pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
    int ok = pthread_create(t ? t : &tmp, &at, f, a) == 0;
    pthread_attr_destroy(&at);
    return ok;
}
static __attribute__((unused)) void nc_join(nc_thread t) { pthread_join(t, 0); }
#endif
// A socket connected to address a (blocking, with ms for sending), or -1 and the reason in why
static __attribute__((unused)) int nc_connect(const struct addrinfo *a, int ms, char *why, size_t whyn) {
#ifdef _WIN32
    // Windows can refuse a connection for a moment with WSAENOBUFS, before anything was sent: no port or no memory is
    // free. Then it is tried again for up to 0.6 s.
    for (int wait = 5, left = ms;; wait *= 2) {
#endif
    int fd = (int)socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (fd < 0) return -1;
    nc_timeout(fd, SO_SNDTIMEO, ms);
    if (connect(fd, a->ai_addr, a->ai_addrlen) == 0) return fd;
#ifdef _WIN32
    int e = WSAGetLastError();
#endif
    snprintf(why, whyn, "%s", nc_error());
    nc_close(fd);
#ifdef _WIN32
    if (e != WSAENOBUFS || wait > 320 || (left -= wait) <= 0) return -1;
    Sleep((DWORD)wait);
    }
#else
    return -1;
#endif
}
#endif // FDG_NET_COMPAT

char *tn_mark(void);
void tn_release(char *m);
void tn_thread_new(void);
void tn_thread_lost(void);
void tn_thread_init(void);
void tn_thread_end(void);
const char *tn_guarded(void (*f)(void *), void *arg);
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);

#define W_MAX_MESSAGE (16 << 20)

// std/http.c
const char *h_tls_error(void);
void *h_tls_context(int server, const char *cert, const char *key, char *err, size_t errn);
// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_net(const char *host, int32_t port, int32_t listen);
void h_tls_context_free(void *c);
void *h_tls_new(void *ctx, int fd, const char *host);
int h_tls_read(void *s, void *p, size_t n);
int h_tls_write(void *s, const void *p, size_t n);
void h_tls_failed(void *s, char *err, size_t n);
void h_tls_free(void *s, int polite);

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
#elif defined(_WIN32)
    typedef BOOLEAN(WINAPI * w_gen)(PVOID, ULONG); // RtlGenRandom
    static w_gen gen;
    if (!gen) { HMODULE a = LoadLibraryA("advapi32.dll"); if (a) gen = (w_gen)(void (*)(void))GetProcAddress(a, "SystemFunction036"); }
    if (!gen || !gen(p, (ULONG)n)) for (size_t i = 0; i < n; i++) p[i] = (unsigned char)rand();
#else
    int fd = open("/dev/urandom", O_RDONLY);
    ssize_t k = fd >= 0 ? read(fd, p, n) : -1;
    if (fd >= 0) close(fd);
    if (k != (ssize_t)n) for (size_t i = 0; i < n; i++) p[i] = (unsigned char)rand();
#endif
}

// ---- sockets ----
// A connection: a socket, and its TLS state for wss://. With TLS the socket does not block, and `lock` keeps
// receive and send on two threads from using the TLS state at the same time.
typedef struct {
    int fd;
    void *ssl;
    pthread_mutex_t lock;
} w_io;
int64_t tn_monotonic(void); // the clock of the runtime, in nanoseconds
static int64_t w_ms(void) { return tn_monotonic() / 1000000; }
// Waits until io can go on after TLS asked for it (-2 read, -3 write). 0 when the time (ms, -1 none) is up.
static int w_wait(w_io *io, int want, int64_t deadline) {
    int ms = 1000; // also wakes now and then, in case the other thread took what this one waits for
    if (deadline >= 0) {
        int64_t left = deadline - w_ms();
        if (left <= 0) return 0;
        if (left < ms) ms = (int)left;
    }
    struct pollfd p = { 0 };
    p.fd = io->fd;
    p.events = (short)(want == -2 ? POLLIN : POLLOUT);
    nc_poll(&p, 1, ms);
    return 1;
}
// Reads up to n bytes: how many; 0 when the connection ended; -1 on an error or when timeout_ms (-1: none) passed.
static ssize_t w_recv(w_io *io, void *b, size_t n, int timeout_ms) {
    if (!io->ssl) {
        for (;;) {
            ssize_t k = nc_recv(io->fd, b, n);
            if (k < 0 && errno == EINTR) continue;
            return k;
        }
    }
    int64_t deadline = timeout_ms >= 0 ? w_ms() + timeout_ms : -1;
    for (;;) {
        pthread_mutex_lock(&io->lock);
        int k = h_tls_read(io->ssl, b, n);
        pthread_mutex_unlock(&io->lock);
        if (k >= 0) return k;
        if (k == -1 || !w_wait(io, k, deadline)) return -1;
    }
}
static int w_write_all(w_io *io, const unsigned char *p, size_t n) {
    while (n) {
        ssize_t k;
        if (io->ssl) {
            pthread_mutex_lock(&io->lock);
            k = h_tls_write(io->ssl, p, n);
            pthread_mutex_unlock(&io->lock);
            if (k == -2 || k == -3) { w_wait(io, (int)k, w_ms() + 30000); continue; }
        } else {
            k = nc_send(io->fd, p, n);
            if (k < 0 && errno == EINTR) continue;
        }
        if (k <= 0) return 0;
        p += k; n -= (size_t)k;
    }
    return 1;
}
static void w_io_close(w_io *io, int polite) {
    if (io->ssl) { pthread_mutex_lock(&io->lock); h_tls_free(io->ssl, polite); io->ssl = 0; pthread_mutex_unlock(&io->lock); }
    nc_close(io->fd);
    pthread_mutex_destroy(&io->lock);
}
static void w_io_init(w_io *io, int fd, void *ssl) {
    io->fd = fd; io->ssl = ssl;
    pthread_mutex_init(&io->lock, 0);
    if (ssl) nc_nonblock(fd);
}

typedef struct {
    w_io io;
    int client, closed;      // client: frames we send are masked
    pthread_mutex_t send_lock, receive_lock;
    int users, dropped;      // under w_lock: calls that use it now; it has ended, so the last one frees it
    unsigned char *buf;      // bytes read but not used yet
    size_t n, cap;
} w_sock;
#define W_SOCKS 65536
// The id of a socket is its place and the number of its life (47 bits), so an old id never means a newer socket.
static struct { w_sock *s; int64_t life; } w_socks[W_SOCKS];
static int64_t w_next = 1;
static pthread_mutex_t w_lock = PTHREAD_MUTEX_INITIALIZER;

static int64_t w_add(w_io *io, int client) {
    w_sock *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->io = *io; s->client = client;
    pthread_mutex_init(&s->send_lock, 0);
    pthread_mutex_init(&s->receive_lock, 0);
    int64_t id = 0;
    pthread_mutex_lock(&w_lock);
    for (int64_t k = 0; k < W_SOCKS - 1 && !id; k++) {
        int64_t i = (w_next + k) % (W_SOCKS - 1) + 1;
        if (!w_socks[i].s) { w_socks[i].s = s; id = ++w_socks[i].life * W_SOCKS + i; w_next = i + 1; }
    }
    pthread_mutex_unlock(&w_lock);
    if (!id) { free(s); return 0; }
    return id;
}
// the socket of an id for one call, which w_put ends; 0 when it has ended
static w_sock *w_get(int64_t id) {
    int64_t i = id % W_SOCKS;
    if (id <= 0) return 0;
    pthread_mutex_lock(&w_lock);
    w_sock *s = w_socks[i].s;
    if (s && (w_socks[i].life != id / W_SOCKS || s->dropped)) s = 0;
    if (s) s->users++;
    pthread_mutex_unlock(&w_lock);
    return s;
}
static void w_put(int64_t id, w_sock *s) {
    pthread_mutex_lock(&w_lock);
    int last = !--s->users && s->dropped;
    if (last) w_socks[id % W_SOCKS].s = 0;
    pthread_mutex_unlock(&w_lock);
    if (!last) return;
    w_io_close(&s->io, 1);
    pthread_mutex_destroy(&s->send_lock);
    pthread_mutex_destroy(&s->receive_lock);
    free(s->buf);
    free(s);
}
// Ends the socket, which this call has from w_get: other calls that wait for it wake up.
static void w_drop(w_sock *s) {
    pthread_mutex_lock(&w_lock);
    s->dropped = 1;
    if (s->users > 1) shutdown(s->io.fd, 2); // SHUT_RDWR, SD_BOTH
    pthread_mutex_unlock(&w_lock);
}
static int w_closed(w_sock *s) { return __atomic_load_n(&s->closed, __ATOMIC_RELAXED); }
static void w_set_closed(w_sock *s) { __atomic_store_n(&s->closed, 1, __ATOMIC_RELAXED); }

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
        ssize_t k = w_recv(&s->io, s->buf + s->n, s->cap - s->n, -1);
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
    int ok = 1;
    if (s->io.ssl) {
        if (n <= 16384) { // one TLS record
            unsigned char one[14 + 16384];
            memcpy(one, h, k);
            memcpy(one + k, p, n);
            ok = w_write_all(&s->io, one, k + n);
        } else ok = w_write_all(&s->io, h, k) && w_write_all(&s->io, p, n);
    } else {
#ifdef _WIN32
        WSABUF v[2] = { { (ULONG)k, (char *)h }, { (ULONG)n, (char *)p } };
        DWORD sent = 0;
        ssize_t w = WSASend((SOCKET)(intptr_t)s->io.fd, v, 2, &sent, 0, 0, 0) == 0 ? (ssize_t)sent : -1;
#else
        struct iovec v[2] = { { h, k }, { (void *)p, n } };
        struct msghdr m = { .msg_iov = v, .msg_iovlen = 2 };
#ifdef MSG_NOSIGNAL
        ssize_t w = sendmsg(s->io.fd, &m, MSG_NOSIGNAL);
#else
        ssize_t w = sendmsg(s->io.fd, &m, 0);
#endif
#endif
        if (w < 0) ok = 0;
        else if ((size_t)w < k) ok = w_write_all(&s->io, h + w, k - (size_t)w) && w_write_all(&s->io, p, n);
        else if ((size_t)w < k + n) ok = w_write_all(&s->io, p + (w - (ssize_t)k), k + n - (size_t)w);
    }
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
// Is p[..n] valid UTF-8 (RFC 3629: no surrogates, no longer forms, nothing above U+10FFFF)?
static int w_utf8(const unsigned char *p, size_t n) {
    for (size_t i = 0; i < n;) {
        uint64_t x;
        if (i + 8 <= n && (memcpy(&x, p + i, 8), !(x & 0x8080808080808080u))) { i += 8; continue; } // ASCII
        unsigned c = p[i];
        if (c < 0x80) { i++; continue; }
        size_t k = c >= 0xC2 && c <= 0xDF ? 1 : c >= 0xE0 && c <= 0xEF ? 2 : c >= 0xF0 && c <= 0xF4 ? 3 : 0;
        if (!k || n - i <= k) return 0;
        unsigned d = p[i + 1];
        if ((c == 0xE0 && d < 0xA0) || (c == 0xED && d > 0x9F) || (c == 0xF0 && d < 0x90) || (c == 0xF4 && d > 0x8F)) return 0;
        for (size_t j = 1; j <= k; j++) if ((p[i + j] & 0xC0) != 0x80) return 0;
        i += k + 1;
    }
    return 1;
}
// May a close frame carry this code (RFC 6455 7.4)? 1005, 1006 and 1015 are only for the program itself.
static int w_code_ok(int c) { return (c >= 1000 && c <= 1014 && c != 1004 && c != 1005 && c != 1006) || (c >= 3000 && c <= 4999); }
// Closes the connection with a code because of what came; `msg` is the message so far.
static void *w_refuse(w_sock *s, int code, unsigned char *msg, const char *error) {
    unsigned char c[2] = { (unsigned char)(code >> 8), (unsigned char)code };
    w_frame(s, 8, c, 2);
    w_set_closed(s);
    free(msg);
    return w_msg(0, 0, error);
}
// The next message, text or binary; error "closed" when the other side closed it.
static void *w_receive(w_sock *s) {
    if (w_closed(s)) return w_msg(0, 0, "closed");
    unsigned char *msg = 0;
    size_t len = 0;
    int started = 0, text = 0; // text: of a message in parts
    for (;;) {
        if (!w_fill(s, 2)) { w_set_closed(s); free(msg); return w_msg(0, 0, "closed"); }
        int fin = s->buf[0] & 0x80, op = s->buf[0] & 15, masked = s->buf[1] & 0x80;
        uint64_t n = s->buf[1] & 127;
        size_t head = 2;
        if (n == 126) { if (!w_fill(s, 4)) break; n = (uint64_t)s->buf[2] << 8 | s->buf[3]; head = 4; }
        else if (n == 127) { if (!w_fill(s, 10)) break; n = 0; for (int i = 0; i < 8; i++) n = n << 8 | s->buf[2 + i]; head = 10; }
        if (s->buf[0] & 0x70 || masked != (s->client ? 0 : 0x80) || (op >= 8 && (n > 125 || !fin))) return w_refuse(s, 1002, msg, "protocol error");
        if (n > W_MAX_MESSAGE || len + n > W_MAX_MESSAGE) return w_refuse(s, 1009, msg, "the message is larger than 16 MB");
        size_t mk = masked ? 4 : 0;
        if (!w_fill(s, head + mk + (size_t)n)) break;
        unsigned char *p = s->buf + head + mk;
        if (masked) w_mask(p, p, (size_t)n, s->buf + head);
        if (op == 9) { w_frame(s, 10, p, (size_t)n); w_used(s, head + mk + (size_t)n); continue; } // ping: pong
        if (op == 10) { w_used(s, head + mk + (size_t)n); continue; }
        if (op == 8) {
            if (n == 1 || (n >= 2 && !w_code_ok(p[0] << 8 | p[1]))) return w_refuse(s, 1002, msg, "protocol error");
            w_frame(s, 8, p, n >= 2 ? 2 : 0); // answer the close with its code
            w_set_closed(s);
            free(msg);
            return w_msg(0, 0, "closed");
        }
        if ((op == 0) != started || (op != 0 && op != 1 && op != 2)) return w_refuse(s, 1002, msg, "protocol error");
        if (op) text = op == 1;
        if (fin && !started) { // a message of one frame, the usual case: its text straight from the buffer
            if (text && !w_utf8(p, (size_t)n)) return w_refuse(s, 1007, msg, "the text is not UTF-8");
            void *r = w_msg(p, (size_t)n, "");
            w_used(s, head + mk + (size_t)n);
            return r;
        }
        unsigned char *m2 = realloc(msg, len + (size_t)n + 1);
        if (!m2) break;
        msg = m2;
        memcpy(msg + len, p, (size_t)n);
        len += (size_t)n;
        started = 1;
        w_used(s, head + mk + (size_t)n);
        if (fin) {
            if (text && !w_utf8(msg, len)) return w_refuse(s, 1007, msg, "the text is not UTF-8");
            void *r = w_msg(msg, len, "");
            free(msg);
            return r;
        }
    }
    w_set_closed(s);
    free(msg);
    return w_msg(0, 0, "closed");
}
void *fdg_websocket_receive(int64_t id) {
    w_sock *s = w_get(id);
    if (!s) return w_msg(0, 0, "closed");
    pthread_mutex_lock(&s->receive_lock);
    void *m = w_receive(s);
    pthread_mutex_unlock(&s->receive_lock);
    w_put(id, s);
    return m;
}
// Sends a text (binary 0) or binary message. "" or why not.
const char *fdg_websocket_send(int64_t id, const unsigned char *p, int32_t n, _Bool binary) {
    if (!binary && !w_utf8(p, (size_t)n)) return "the text is not UTF-8; send_bytes sends any bytes"; // the other side would close
    w_sock *s = w_get(id);
    if (!s) return "closed";
    int ok = !w_closed(s) && w_frame(s, binary ? 2 : 1, p, (size_t)n);
    w_put(id, s);
    return ok ? "" : "closed";
}
void fdg_websocket_close(int64_t id) {
    w_sock *s = w_get(id);
    if (!s) return;
    if (!w_closed(s)) { w_frame(s, 8, (const unsigned char *)"\x03\xe8", 2); w_set_closed(s); }
    if (s->client) {
        // wait a moment for the server's close, so that it does not see a reset
        nc_timeout(s->io.fd, SO_RCVTIMEO, 1000);
        if (!s->io.ssl) shutdown(s->io.fd, SHUT_WR);
        char b[256];
        int64_t end = w_ms() + 1000;
        while (w_ms() < end && w_recv(&s->io, b, sizeof b, 1000) > 0) {}
    }
    w_drop(s);
    w_put(id, s);
}
_Bool fdg_websocket_is_open(int64_t id) {
    w_sock *s = w_get(id);
    if (!s) return 0;
    _Bool open = !w_closed(s);
    w_put(id, s);
    return open;
}

// Reads an HTTP head (up to the empty line) from fd into b. Its length, or 0.
static size_t w_head(w_io *io, char *b, size_t cap, size_t *got, int timeout_ms) {
    size_t n = 0;
    int64_t end = w_ms() + timeout_ms;
    for (;;) {
        for (size_t i = 3; i < n; i++) if (memcmp(b + i - 3, "\r\n\r\n", 4) == 0) { *got = n; return i + 1; }
        if (n + 1 >= cap) return 0;
        int64_t left = end - w_ms();
        ssize_t k = left > 0 ? w_recv(io, b + n, cap - 1 - n, (int)left) : -1;
        if (k <= 0) return 0;
        n += (size_t)k;
        b[n] = 0;
        if (!(b[0] >= 'A' && b[0] <= 'Z')) return 0; // not HTTP: such as TLS to a plain server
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
typedef struct { int fd, port, stop, wake[2]; w_handler handler; nc_thread t; void *tls; } w_server;
#define W_SERVERS 64
static w_server *w_servers[W_SERVERS];
typedef struct { w_handler handler; int fd; void *tls; } w_conn;
typedef struct { w_handler handler; int64_t id; } w_call;
// A function value that crosses to the threads here is a copy in memory of its own (src/conc.rs), freed by its
// last user.
void tn_fn_keep(void *f);
void tn_fn_drop(void *f);
static void w_call_handler(void *u) {
    w_call *c = u;
    void *sock = tn_module_struct(8);
    memcpy(sock, &c->id, 8);
    ((void (*)(void *, void *)) * (void **)c->handler)(c->handler, sock);
}
static void w_block_signals(void) { nc_block_signals(); }
static void *w_serve_one(void *u) {
    w_conn c = *(w_conn *)u;
    free(u);
    tn_thread_init();
    w_block_signals();
    w_io io;
    void *ssl = c.tls ? h_tls_new(c.tls, c.fd, 0) : 0;
    if (c.tls && !ssl) { nc_close(c.fd); return 0; }
    w_io_init(&io, c.fd, ssl);
    if (!ssl) nc_timeout(c.fd, SO_RCVTIMEO, 10000);
    char head[8192], key[128], up[64], ver[16];
    size_t got = 0, n = w_head(&io, head, sizeof head, &got, 10000); // the TLS handshake and the head: 10 s
    int ok = n && strncmp(head, "GET ", 4) == 0 && w_header(head, n, "sec-websocket-key", key, sizeof key) &&
             w_header(head, n, "upgrade", up, sizeof up) && strcasecmp(up, "websocket") == 0;
    if (!ok) {
        static const char bad[] = "HTTP/1.1 400 Bad Request\r\nContent-Length: 28\r\nConnection: close\r\n\r\nexpected a websocket request";
        if (n) w_write_all(&io, (const unsigned char *)bad, sizeof bad - 1);
        w_io_close(&io, n != 0);
        return 0;
    }
    if (!w_header(head, n, "sec-websocket-version", ver, sizeof ver) || strcmp(ver, "13") != 0) {
        static const char bad[] = "HTTP/1.1 426 Upgrade Required\r\nSec-WebSocket-Version: 13\r\nContent-Length: 0\r\n\r\n";
        w_write_all(&io, (const unsigned char *)bad, sizeof bad - 1);
        w_io_close(&io, 1);
        return 0;
    }
    if (!ssl) nc_timeout(c.fd, SO_RCVTIMEO, 0);
    char acc[32], resp[256];
    w_accept_key(key, acc);
    int rn = snprintf(resp, sizeof resp, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: %s\r\n\r\n", acc);
    if (!w_write_all(&io, (const unsigned char *)resp, (size_t)rn)) { w_io_close(&io, 0); return 0; }
    int64_t id = w_add(&io, 0);
    if (!id) { w_io_close(&io, 1); return 0; }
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
    if (!w_closed(s)) { w_frame(s, 8, (const unsigned char *)(err ? "\x03\xf3" : "\x03\xe8"), 2); w_set_closed(s); } // 1011 or 1000
    if (!s->io.ssl) shutdown(s->io.fd, SHUT_WR);
    nc_timeout(s->io.fd, SO_RCVTIMEO, 1000);
    char b[256];
    int64_t end = w_ms() + 1000;
    while (w_ms() < end && w_recv(&s->io, b, sizeof b, 1000) > 0) {}
    w_drop(s);
    w_put(id, s);
    return 0;
}
static void *w_connection(void *u) {
    w_handler h = ((w_conn *)u)->handler;
    w_serve_one(u);
    tn_fn_drop(h);
    tn_thread_end();
    return 0;
}
static void *w_accepting(void *u) {
    w_server *s = u;
    w_block_signals();
    while (!__atomic_load_n(&s->stop, __ATOMIC_ACQUIRE)) {
        struct pollfd p[2] = { { 0 }, { 0 } };
        p[0].fd = s->fd; p[0].events = POLLIN;
        p[1].fd = s->wake[0]; p[1].events = POLLIN;
        if (nc_poll(p, 2, -1) <= 0 || __atomic_load_n(&s->stop, __ATOMIC_ACQUIRE) || !(p[0].revents & POLLIN)) continue;
        int fd = (int)accept(s->fd, 0, 0);
        if (fd < 0) continue;
        int one = 1;
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
#ifdef SO_NOSIGPIPE
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
        w_conn *c = malloc(sizeof *c);
        if (!c) { nc_close(fd); continue; }
        c->handler = s->handler; c->fd = fd; c->tls = s->tls;
        tn_fn_keep(c->handler); // open connections go on when the server stops
        tn_thread_new();
        if (!nc_spawn(0, w_connection, c)) { tn_thread_lost(); tn_fn_drop(c->handler); free(c); nc_close(fd); }
    }
    tn_thread_lost(); // it ran no Fledge code
    return 0;
}
static __thread char w_start_err[400];
const char *fdg_websocket_start_error(void) { return w_start_err; }
// Starts a server on port (0: a free one); TLS when cert is not "". Its number, or 0 and w_start_err.
static int64_t w_start(int32_t port, w_handler handler, const char *cert, const char *key) {
    tn_cap_net("*", port, 1);
    snprintf(w_start_err, sizeof w_start_err, "cannot serve on port %d", port);
    if (port < 0 || port > 65535) return 0;
    w_server *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->handler = handler;
    if (cert && *cert) {
        char err[300];
        if (!(s->tls = h_tls_context(1, cert, key && *key ? key : cert, err, sizeof err))) {
            snprintf(w_start_err, sizeof w_start_err, "cannot serve TLS on port %d: %s", port, err);
            free(s);
            return 0;
        }
    }
    nc_startup();
    s->fd = (int)socket(AF_INET, SOCK_STREAM, 0);
    s->wake[0] = s->wake[1] = -1;
    int one = 1;
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons((uint16_t)port), .sin_addr.s_addr = htonl(INADDR_ANY) };
    socklen_t al = sizeof a;
    if (s->fd < 0 || setsockopt(s->fd, SOL_SOCKET, NC_REUSE, (const char *)&one, sizeof one) != 0 || bind(s->fd, (struct sockaddr *)&a, sizeof a) != 0 ||
        listen(s->fd, 1024) != 0 || getsockname(s->fd, (struct sockaddr *)&a, &al) != 0 || !nc_wake_open(s->wake)) {
        snprintf(w_start_err, sizeof w_start_err, "cannot serve on port %d: %s", port, nc_error());
        if (s->fd >= 0) nc_close(s->fd);
        h_tls_context_free(s->tls);
        free(s);
        return 0;
    }
    s->port = ntohs(a.sin_port);
    int64_t id = 0;
    pthread_mutex_lock(&w_lock);
    for (int64_t i = 1; i < W_SERVERS && !id; i++) if (!w_servers[i]) { w_servers[i] = s; id = i; }
    pthread_mutex_unlock(&w_lock);
    // counted before it runs: `main` may wait for what a handler will send
    tn_thread_new();
    if (!id || !nc_spawn(&s->t, w_accepting, s)) {
        tn_thread_lost();
        if (id) { pthread_mutex_lock(&w_lock); w_servers[id] = 0; pthread_mutex_unlock(&w_lock); }
        nc_close(s->fd); nc_wake_close(s->wake); h_tls_context_free(s->tls); free(s);
        return 0;
    }
    w_start_err[0] = 0;
    return id;
}
int64_t fdg_websocket_start(int32_t port, w_handler handler, const char *cert, const char *key) {
    int64_t id = w_start(port, handler, cert, key);
    if (!id) tn_fn_drop(handler);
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
    __atomic_store_n(&s->stop, 1, __ATOMIC_RELEASE); // w_accepting reads it
    nc_wake(s->wake);
    nc_join(s->t);
    nc_close(s->fd); nc_wake_close(s->wake);
    tn_fn_drop(s->handler);
    // the context stays: connections that are still open use it
    free(s);
}
const char *fdg_websocket_serve(int32_t port, w_handler handler, const char *cert, const char *key) {
    static char err[400];
    int64_t id = fdg_websocket_start(port, handler, cert, key);
    if (!id) { snprintf(err, sizeof err, "%s", w_start_err); return err; }
    pthread_mutex_lock(&w_lock);
    w_server *s = w_servers[id];
    pthread_mutex_unlock(&w_lock);
    fflush(stdout);
    nc_join(s->t);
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
// one TLS context for all wss:// clients: it checks the server's certificate against the system's CAs
static void *w_tls_client;
static char w_tls_client_err[300];
static pthread_once_t w_tls_once = PTHREAD_ONCE_INIT;
static void w_client_ctx(void) { w_tls_client = h_tls_context(0, 0, 0, w_tls_client_err, sizeof w_tls_client_err); }
void *fdg_websocket_connect(const char *url, int32_t timeout_ms) {
    char host[256], path[2048] = "/", port[8] = "80";
    const char *p;
    int tls = 0;
    if (strncmp(url, "ws://", 5) == 0) p = url + 5;
    else if (strncmp(url, "wss://", 6) == 0) { p = url + 6; tls = 1; strcpy(port, "443"); }
    else return w_conn_result(0, "a websocket URL starts with ws:// or wss://");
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
    tn_cap_net(host, atoi(port), 0);
    if (*p) {
        if (strlen(p) + 2 >= sizeof path) return w_conn_result(0, "the URL is too long");
        snprintf(path, sizeof path, "%s%s", *p == '?' ? "/" : "", p);
    }
    for (const char *q = path; *q; q++) if (*q == '\r' || *q == '\n' || *q == ' ') return w_conn_result(0, "bad characters in the URL");
    nc_startup();
    struct addrinfo hints = { .ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM }, *ai = 0;
    int g = getaddrinfo(host, port, &hints, &ai);
    if (g != 0) return w_conn_result(0, gai_strerror(g));
    int fd = -1;
    int t = timeout_ms > 0 ? timeout_ms : 30000;
    char why[200] = "";
    for (struct addrinfo *a = ai; a && fd < 0; a = a->ai_next) fd = nc_connect(a, t, why, sizeof why);
    freeaddrinfo(ai);
    if (fd < 0) { char e[300]; snprintf(e, sizeof e, "cannot connect to %s:%s: %s", host, port, *why ? why : nc_error()); return w_conn_result(0, e); }
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
#ifdef SO_NOSIGPIPE
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
    nc_timeout(fd, SO_RCVTIMEO, t);
    w_io io;
    void *ssl = 0;
    if (tls) {
        pthread_once(&w_tls_once, w_client_ctx);
        if (!w_tls_client) { nc_close(fd); return w_conn_result(0, w_tls_client_err); }
        if (!(ssl = h_tls_new(w_tls_client, fd, host))) { nc_close(fd); return w_conn_result(0, "cannot start TLS"); }
    }
    w_io_init(&io, fd, ssl);
    int tmo = timeout_ms > 0 ? timeout_ms : 30000;
    unsigned char raw[16];
    char key[32], acc[32], req[2600], head[8192], got_acc[64];
    w_random(raw, 16);
    w_b64(raw, 16, key);
    w_accept_key(key, acc);
    int n = snprintf(req, sizeof req, "GET %s HTTP/1.1\r\nHost: %s:%s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n", path, host, port, key);
    size_t got = 0, hl = 0;
    if (!w_write_all(&io, (const unsigned char *)req, (size_t)n) || !(hl = w_head(&io, head, sizeof head, &got, tmo))) {
        char e[300] = "no answer to the handshake";
        if (ssl && !got) h_tls_failed(ssl, e, sizeof e);
        w_io_close(&io, 0);
        return w_conn_result(0, e);
    }
    if (strncmp(head, "HTTP/1.1 101", 12) != 0 || !w_header(head, hl, "sec-websocket-accept", got_acc, sizeof got_acc) || strcmp(got_acc, acc) != 0) {
        char e[120];
        snprintf(e, sizeof e, "the server refused the websocket: %.40s", head);
        char *cr = strchr(e, '\r');
        if (cr) *cr = 0;
        w_io_close(&io, 1);
        return w_conn_result(0, e);
    }
    nc_timeout(fd, SO_RCVTIMEO, 0); // receive waits as long as it takes
    int64_t id = w_add(&io, 1);
    if (!id) { w_io_close(&io, 1); return w_conn_result(0, "too many sockets"); }
    w_sock *s = w_get(id);
    if (got > hl) {
        s->buf = malloc(got - hl);
        if (s->buf) { memcpy(s->buf, head + hl, got - hl); s->n = s->cap = got - hl; }
    }
    w_put(id, s);
    return w_conn_result(id, "");
}
