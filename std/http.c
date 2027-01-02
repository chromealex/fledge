// C side of the standard module `http` (std/http.fdg): an HTTP/1.1 client of its own (libcurl for SOCKS proxies and
// the rest, see "client: HTTP/1.1 of its own") and an HTTP/1.1 server.
// How threads and memory work: spec/concurrency.md. The server keeps one event loop per thread (kqueue on macOS,
// epoll on Linux, WSAPoll on Windows) and calls the handler on that thread; the request's memory is given back
// after the answer. libcurl is opened with dlopen when the first request that needs it is made, so programs without
// one need no libcurl.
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

#ifdef __APPLE__
#include <sys/event.h>
#include <sys/sysctl.h>
#elif !defined(_WIN32)
#include <sys/epoll.h>
#include <sys/eventfd.h>
#endif

// ---- the runtime, as std/*.c sees it (see the end of src/runtime.c) ----
char *tn_mark(void);
void tn_release(char *m);
void tn_module_map_free(void *m);
void tn_thread_new(void);
void tn_thread_lost(void);
void tn_thread_init(void);
void tn_thread_end(void);
const char *tn_guarded(void (*f)(void *), void *arg);
// coroutines and waiting, see "event loops of modules" there
enum { H_READ = 1, H_WRITE = 2 }; // TN_WAIT_READ, TN_WAIT_WRITE
int32_t tn_wait_fd(int64_t fd, int32_t want, int64_t ms);
int32_t tn_can_wait(void);
void *tn_loop_begin(void *u, int32_t (*watch)(void *, void *, int64_t, int32_t), void (*unwatch)(void *, void *, int64_t, int32_t), void (*wake)(void *));
void tn_loop_end(void);
int32_t tn_loop_run(void (*f)(void *), void *arg);
void tn_loop_event(void *co, int64_t fd, int32_t got, int32_t err);
int64_t tn_loop_turn(int64_t most);
void tn_loop_tidy(void);
int64_t tn_loop_asleep(void);
int32_t tn_loop_fds(void **at, int64_t *fd, int32_t *want);
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);
void *tn_module_map(void);
void tn_module_map_set(void *m, void *k, void *v);
int64_t tn_module_map_entry(void *m, int64_t i, void **k, void **v);
// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
int32_t tn_caps_limited(void);
void tn_cap_path(const char *path, int32_t how);
void tn_cap_net(const char *host, int32_t port, int32_t listen);
void tn_cap_url(const char *url, int32_t port);
int32_t tn_cap_url_ok(const char *url, int32_t port);
int32_t tn_cap_take_llm(void);

// A Fledge str: a 32-bit length, then the bytes.
static int32_t h_len(const void *s) { int32_t n; memcpy(&n, s, 4); return n; }
static const char *h_data(const void *s) { return (const char *)s + 4; }
static void *h_text(const char *s, size_t n) { return tn_module_text(s, (int64_t)n); }
char *tn_module_room_quiet(int64_t n);
void tn_module_room_end(char *p, int64_t k);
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

// On code that runs once per connection or message, where size counts more than speed (as FI_SMALL in std/inflate.c)
#ifdef __clang__
#define H_SMALL __attribute__((minsize))
#else
#define H_SMALL __attribute__((cold))
#endif
// ================================ client: libcurl ================================
// Numbers from curl/curl.h; they are part of libcurl's ABI and do not change.
enum {
    C_WRITEDATA = 10001, C_URL = 10002, C_READDATA = 10009, C_ERRORBUFFER = 10010, C_WRITEFUNCTION = 20011,
    C_READFUNCTION = 20012, C_POSTFIELDS = 10015, C_USERAGENT = 10018, C_LOW_SPEED_LIMIT = 19, C_LOW_SPEED_TIME = 20,
    C_HTTPHEADER = 10023, C_HEADERDATA = 10029, C_CUSTOMREQUEST = 10036, C_NOBODY = 44, C_UPLOAD = 46,
    C_FOLLOWLOCATION = 52, C_MAXREDIRS = 68, C_HEADERFUNCTION = 20079, C_HTTPGET = 80, C_NOSIGNAL = 99,
    C_ACCEPT_ENCODING = 10102, C_INFILESIZE_LARGE = 30115, C_USE_SSL = 119, C_POSTFIELDSIZE_LARGE = 30120,
    C_TIMEOUT_MS = 155, C_CONNECTTIMEOUT_MS = 156, C_USERNAME = 10173, C_PASSWORD = 10174, C_MAIL_FROM = 10186,
    C_MAIL_RCPT = 10187, C_BUFFERSIZE = 98, C_CAINFO = 10065, C_PROTOCOLS = 181, C_REDIR_PROTOCOLS = 182,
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
    int (*pause)(CURL *, int);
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
#elif defined(_WIN32)
        // curl.se's build, then MSYS2's and that of Git for Windows (on PATH in Git Bash), then Git's folder
        "libcurl-x64.dll", "libcurl-4.dll", "libcurl.dll", "C:\\Program Files\\Git\\mingw64\\bin\\libcurl-4.dll",
#else
        "libcurl.so.4", "libcurl-gnutls.so.4", "libcurl.so",
#endif
    };
    void *l = 0;
#ifdef __APPLE__
    // a program that links libcurl has it already: dlopen would also load the 260 libraries that the dynamic linker
    // put off at start, 3 MB more
    if (dlsym(RTLD_DEFAULT, "curl_easy_init")) l = RTLD_DEFAULT;
#endif
    for (size_t i = 0; i < sizeof names / sizeof *names && !l; i++) l = nc_dlopen(names[i]);
#ifdef _WIN32
    if (!l) { curl.error = "libcurl was not found: on Windows put libcurl-x64.dll (curl.se/windows) on PATH or next to the program; Git for Windows has one"; return; }
#else
    if (!l) { curl.error = "libcurl was not found: on macOS it is part of the system; on Linux: apt install libcurl4"; return; }
#endif
#define H_SYM(f, n) if (!(*(void **)&curl.f = nc_dlsym(l, n))) { curl.error = "libcurl is too old: http needs 7.66 or newer"; return; }
    H_SYM(global_init, "curl_global_init") H_SYM(easy_init, "curl_easy_init") H_SYM(setopt, "curl_easy_setopt")
    H_SYM(perform, "curl_easy_perform") H_SYM(getinfo, "curl_easy_getinfo") H_SYM(cleanup, "curl_easy_cleanup")
    H_SYM(reset, "curl_easy_reset") H_SYM(strerror, "curl_easy_strerror") H_SYM(slist_append, "curl_slist_append")
    H_SYM(slist_free_all, "curl_slist_free_all") H_SYM(multi_init, "curl_multi_init")
    H_SYM(pause, "curl_easy_pause") H_SYM(multi_add, "curl_multi_add_handle") H_SYM(multi_remove, "curl_multi_remove_handle")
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
    char *text;              // or: the bytes of a Fledge text for the whole body, when its length is known
    size_t text_n, text_cap;
    h_buf head;              // header lines of the last answer, "name: value\r\n"
    int status, done, result;
    int paused;              // a stream with enough data waiting takes no more until http.read
    char err[256];
    int limited, llm;        // capabilities are limited; the request is the llm module's (spec/permissions.md)
    char *denied;            // a redirect to a host that is not allowed, which stopped the transfer
    pthread_mutex_t lock;    // of a stream: one thread reads it at a time
    int closed;              // http.close came: what waits for data gives up
    struct hc_own *own;      // the request is made without libcurl: its connection and body
    int relay;               // a redirect went where only libcurl can go: it makes the request again
} h_call;
// the client of its own, further below
typedef struct hc_own hc_own;
static int hc_mine(const char *url);
static void *hc_send(void *r, int llm);
static int hc_open(h_call *c, void *r);
static int hc_pump(h_call *c);
static void hc_end(h_call *c);
// whether the request r goes to the client of its own
static int hc_takes(void *r) {
    char *u = h_dup(h_get(r, RQ_URL));
    int mine = u && hc_mine(u);
    free(u);
    return mine;
}
static __thread CURL *h_easy; // kept, so that connections to the same host are used again

#define H_PART (256 * 1024) // about the largest part of a stream that http.read gives
static size_t h_on_data(char *p, size_t size, size_t n, void *u) {
    h_call *c = u;
    if (c->multi && c->data.n >= H_PART) { c->paused = 1; return 0x10000001; } // CURL_WRITEFUNC_PAUSE: again later
    n *= size;
    if (c->text && c->text_n + n <= c->text_cap) {
        memcpy(c->text + c->text_n, p, n);
        c->text_n += n;
        return n;
    }
    if (c->text) { // more than the length said: on in the buffer
        if (!h_put(&c->data, c->text, c->text_n)) return 0;
        c->text = 0;
    }
    return h_put(&c->data, p, n) ? n : 0;
}
static int h_port(const char *url) { return strncasecmp(url, "https:", 6) == 0 ? 443 : 80; }
static size_t h_on_header(char *p, size_t size, size_t n, void *u) {
    h_call *c = u;
    n *= size;
    if (c->limited && !c->llm && n > 9 && strncasecmp(p, "location:", 9) == 0) {
        // a redirect is followed only to a host the program may reach
        size_t a = 9, z = n;
        while (a < z && (p[a] == ' ' || p[a] == '\t')) a++;
        while (z > a && (p[z - 1] == '\r' || p[z - 1] == '\n' || p[z - 1] == ' ')) z--;
        char *to = malloc(z - a + 1);
        if (!to) return 0;
        memcpy(to, p + a, z - a);
        to[z - a] = 0;
        int other = strstr(to, "://") || (to[0] == '/' && to[1] == '/');
        if (other && !tn_cap_url_ok(to, h_port(to))) { free(c->denied); c->denied = to; return 0; }
        free(to);
    }
    if (n >= 5 && memcmp(p, "HTTP/", 5) == 0) { // a new answer: after a redirect, or 100 Continue
        c->head.n = 0;
        if (c->text_n == 0) c->text = 0;
    } else if (!h_put(&c->head, p, n)) return 0;
    // room for the whole body at once, when its length is known (not for streams, whose parts are read early)
    if (!c->multi && n > 16 && strncasecmp(p, "content-length:", 15) == 0) {
        long long len = atoll(p + 15);
        // the body goes straight into the text that http.send gives back: one copy of it in memory, not two
        if (len > 0 && len < ((long long)1 << 31) && c->data.n == 0 && c->text_n == 0) {
            c->text = tn_module_room_quiet(len);
            c->text_cap = (size_t)len;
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
// After a transfer: a redirect that was not allowed stops the program, as the request itself would have.
static void h_check_denied(h_call *c) {
    if (!c->denied) return;
    char *to = c->denied;
    c->denied = 0;
    tn_cap_url(to, h_port(to));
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
    c->limited = tn_caps_limited();
    if (c->limited && !c->llm) tn_cap_url(c->url, h_port(c->url));
    curl.setopt(e, C_URL, c->url);
    if (c->limited) { // only HTTP: no file:// or other schemes around the checks, also not in redirects
        curl.setopt(e, C_PROTOCOLS, 3L);
        curl.setopt(e, C_REDIR_PROTOCOLS, 3L);
    }
    curl.setopt(e, C_NOSIGNAL, 1L);
    curl.setopt(e, C_FOLLOWLOCATION, 1L);
    curl.setopt(e, C_MAXREDIRS, 10L);
    curl.setopt(e, C_ACCEPT_ENCODING, ""); // gzip and the others that libcurl knows, unpacked
    curl.setopt(e, C_USERAGENT, "fledge-http/0.5");
    curl.setopt(e, C_BUFFERSIZE, 512L * 1024); // fewer calls of h_on_data for large bodies
    curl.setopt(e, C_ERRORBUFFER, c->err);
    const char *ca = getenv("SSL_CERT_FILE"); // other CAs to trust, as OpenSSL reads them too
    if (ca && *ca) curl.setopt(e, C_CAINFO, ca);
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
        if (memchr(h_data(k), '\r', (size_t)h_len(k)) || memchr(h_data(k), '\n', (size_t)h_len(k)) ||
            memchr(h_data(v), '\r', (size_t)h_len(v)) || memchr(h_data(v), '\n', (size_t)h_len(v)) ||
            memchr(h_data(k), 0, (size_t)h_len(k)) || memchr(h_data(v), 0, (size_t)h_len(v))) {
            snprintf(c->err, sizeof c->err, "a header with a line break or a zero byte: %.40s", h_data(k));
            return 0;
        }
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
    int llm = tn_cap_take_llm(); // first: a failure below must not leave it for the next request
    void *mine = hc_takes(r) ? hc_send(r, llm) : 0;
    if (mine) return mine;
    const char *why;
    if (!h_curl(&why)) return h_failed(why);
    if (!h_easy && !(h_easy = curl.easy_init())) return h_failed("libcurl could not start");
    curl.reset(h_easy);
    h_call c = {0};
    c.easy = h_easy;
    c.llm = llm;
    if (!h_prepare(&c, r, 0)) { h_call_free(&c); return h_failed(c.err); }
    nc_quiet q;
    nc_quiet_on(&q);
    int res = curl.perform(h_easy);
    nc_quiet_off(&q);
    h_check_denied(&c);
    void *out;
    if (res != 0) {
        char e[300];
        snprintf(e, sizeof e, "%s", c.err[0] ? c.err : curl.strerror(res));
        out = h_failed(e);
    } else {
        long code = 0;
        curl.getinfo(h_easy, CI_RESPONSE_CODE, &code);
        void *body;
        if (c.text) {
            tn_module_room_end(c.text, (int64_t)c.text_n);
            body = c.text - 4; // the text starts with its 32-bit length
        } else {
            body = h_text(c.data.p ? c.data.p : "", c.data.n);
        }
        out = h_response((int)code, h_header_map(&c.head), body, "");
    }
    h_call_free(&c);
    return out;
}

// Streams: http.open gives the status and headers, http.read the body in parts as they come. Several threads may use
// one stream: each call counts as a user, and the last one frees a closed stream. The id of a stream is its place and
// the number of its life (55 bits), so an old id never means a newer stream.
#define H_STREAMS 256
// kept: by http.keep, so the work that opened it does not close it when it is over
static struct { h_call *c; int64_t life; int users, kept; } h_streams[H_STREAMS];
static pthread_mutex_t h_streams_lock = PTHREAD_MUTEX_INITIALIZER;
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen);
void tn_work_closed(void *p, int64_t gen);
static void h_multi_end(h_call *c) { // it may still write: the goodbye of TLS
    if (c->own) { hc_end(c); return; }
    nc_quiet q;
    nc_quiet_on(&q);
    curl.multi_remove(c->multi, c->easy);
    curl.cleanup(c->easy);
    curl.multi_cleanup(c->multi);
    nc_quiet_off(&q);
}
// Runs the transfer until there is body data, or it ended. 0 when it ended.
static int h_pump(h_call *c) {
    if (c->own) return hc_pump(c);
    nc_quiet q;
    nc_quiet_on(&q);
    if (c->paused && c->data.n == 0) { c->paused = 0; curl.pause(c->easy, 0); } // CURLPAUSE_CONT
    while (!c->done && c->data.n == 0 && !__atomic_load_n(&c->closed, __ATOMIC_RELAXED)) {
        int running = 0, left;
        curl.multi_perform(c->multi, &running);
        CURLMsg *m;
        while ((m = curl.multi_info_read(c->multi, &left)))
            if (m->msg == CM_DONE) { c->done = 1; c->result = m->data.result; }
        if (!running) c->done = 1;
        if (!c->done && c->data.n == 0) curl.multi_poll(c->multi, 0, 0, 1000, 0);
    }
    nc_quiet_off(&q);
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
// the stream of an id for one call, which h_stream_put ends; 0 when it is closed
static h_call *h_stream_take(int64_t id) {
    int64_t i = id % H_STREAMS;
    if (id <= 0) return 0;
    pthread_mutex_lock(&h_streams_lock);
    h_call *c = h_streams[i].c;
    if (c && (h_streams[i].life != id / H_STREAMS || __atomic_load_n(&c->closed, __ATOMIC_RELAXED))) c = 0;
    if (c) h_streams[i].users++;
    pthread_mutex_unlock(&h_streams_lock);
    return c;
}
static void h_stream_put(int64_t id) {
    int64_t i = id % H_STREAMS;
    pthread_mutex_lock(&h_streams_lock);
    h_call *c = h_streams[i].c;
    if (--h_streams[i].users || !__atomic_load_n(&c->closed, __ATOMIC_RELAXED)) c = 0;
    else h_streams[i].c = 0;
    pthread_mutex_unlock(&h_streams_lock);
    if (!c) return;
    h_multi_end(c);
    pthread_mutex_destroy(&c->lock);
    h_call_free(c);
    free(c);
}
static void h_stream_end(int64_t id) {
    tn_work_closed((void *)(intptr_t)id, 0);
    h_call *c = h_stream_take(id);
    if (!c) return;
    __atomic_store_n(&c->closed, 1, __ATOMIC_RELAXED);
    h_stream_put(id);
}
// The work that opened the stream is over and did not close or keep it.
static void h_close_left(void *p, int64_t gen) {
    (void)gen;
    int64_t id = (int64_t)(intptr_t)p, i = id % H_STREAMS;
    pthread_mutex_lock(&h_streams_lock);
    int kept = h_streams[i].life == id / H_STREAMS && h_streams[i].kept;
    pthread_mutex_unlock(&h_streams_lock);
    if (!kept) h_stream_end(id);
}
void fdg_http_keep(int64_t id) {
    int64_t i = id % H_STREAMS;
    if (id <= 0) return;
    pthread_mutex_lock(&h_streams_lock);
    if (h_streams[i].life == id / H_STREAMS) h_streams[i].kept = 1;
    pthread_mutex_unlock(&h_streams_lock);
}
// a place in h_streams for c: its id, or 0 when all are taken
static int64_t h_stream_add(h_call *c) {
    int64_t id = 0;
    pthread_mutex_lock(&h_streams_lock);
    for (int64_t i = 1; i < H_STREAMS && !id; i++)
        if (!h_streams[i].c) { h_streams[i].c = c; h_streams[i].kept = 0; id = ++h_streams[i].life * H_STREAMS + i; }
    pthread_mutex_unlock(&h_streams_lock);
    if (id) tn_work_own(h_close_left, (void *)(intptr_t)id, 0);
    return id;
}
void *fdg_http_open(void *r) {
    int llm = tn_cap_take_llm(); // first: a failure below must not leave it for the next request
    if (hc_takes(r)) {
        h_call *c = calloc(1, sizeof *c);
        if (!c) return h_stream_struct(0, 0, 0, "out of memory");
        c->llm = llm;
        pthread_mutex_init(&c->lock, 0);
        int64_t id = 0;
        if (hc_open(c, r) && !(id = h_stream_add(c))) snprintf(c->err, sizeof c->err, "too many open streams: close them with http.close");
        if (!id) {
            h_check_denied(c);
            void *s = c->relay ? 0 : h_stream_struct(0, 0, 0, c->err);
            hc_end(c); pthread_mutex_destroy(&c->lock); h_call_free(c); free(c);
            if (s) return s;
        } else return h_stream_struct(id, c->status, h_header_map(&c->head), "");
    }
    const char *why;
    if (!h_curl(&why)) return h_stream_struct(0, 0, 0, why);
    h_call *c = calloc(1, sizeof *c);
    if (!c || !(c->easy = curl.easy_init()) || !(c->multi = curl.multi_init())) {
        if (c && c->easy) curl.cleanup(c->easy);
        free(c);
        return h_stream_struct(0, 0, 0, "libcurl could not start");
    }
    c->llm = llm;
    pthread_mutex_init(&c->lock, 0);
    if (!h_prepare(c, r, 1)) {
        void *s = h_stream_struct(0, 0, 0, c->err);
        curl.cleanup(c->easy); curl.multi_cleanup(c->multi); h_call_free(c); free(c);
        return s;
    }
    curl.multi_add(c->multi, c->easy);
    int64_t id = h_stream_add(c);
    if (!id) {
        h_multi_end(c); h_call_free(c); free(c);
        return h_stream_struct(0, 0, 0, "too many open streams: close them with http.close");
    }
    h_pump(c);
    h_check_denied(c);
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
// struct _Part { data: str }
void *fdg_http_read(int64_t id) {
    void *part = tn_module_struct(8);
    h_call *c = h_stream_take(id);
    if (!c) { h_set(part, 0, h_text("", 0)); return part; }
    pthread_mutex_lock(&c->lock);
    int some = h_pump(c);
    h_set(part, 0, some ? h_text(c->data.p, c->data.n) : h_text("", 0));
    c->data.n = 0;
    pthread_mutex_unlock(&c->lock);
    h_stream_put(id);
    return part;
}
// why the stream ended early, or ""
const char *fdg_http_stream_error(int64_t id) {
    static __thread char err[256];
    h_call *c = h_stream_take(id);
    err[0] = 0;
    if (!c) return err;
    pthread_mutex_lock(&c->lock);
    if (c->done && c->result) snprintf(err, sizeof err, "%s", c->err[0] ? c->err : curl.strerror(c->result));
    pthread_mutex_unlock(&c->lock);
    h_stream_put(id);
    return err;
}
void fdg_http_close(int64_t id) { h_stream_end(id); }

// ================================ mail: SMTP of its own (RFC 5321), TLS of std/http.c below ================================
H_SMALL static const char *m_send(const char *server, const char *user, const char *password, const char *from, h_buf *rcpt,
                          int nrcpt, h_buf *msg, int timeout_ms, char *err, size_t errn);
// The buffers of a message (text, recipients, sender, commands, body) stay with the thread for the next one: no malloc
// for each message, which on macOS dirties the pages of more and more of malloc's magazines as the thread moves.
static __thread h_buf m_tl[6];
H_SMALL static h_buf m_take(int i) { h_buf b = m_tl[i]; b.n = 0; m_tl[i] = (h_buf){0}; return b; }
H_SMALL static void m_give(h_buf *b, int i) {
    if (b->cap > (1 << 20)) { free(b->p); *b = (h_buf){0}; } // a large message does not stay
    free(m_tl[i].p); // another request of this thread may have left one there while this one waited
    m_tl[i] = *b;
}
H_SMALL static void h_b64(h_buf *o, const unsigned char *s, size_t n) {
    static const char t[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (size_t i = 0; i < n; i += 3) {
        uint32_t v = (uint32_t)s[i] << 16 | (i + 1 < n ? (uint32_t)s[i + 1] << 8 : 0) | (i + 2 < n ? s[i + 2] : 0);
        char q[4] = { t[v >> 18 & 63], t[v >> 12 & 63], i + 1 < n ? t[v >> 6 & 63] : '=', i + 2 < n ? t[v & 63] : '=' };
        h_put(o, q, 4);
    }
}
// a header value as is when it is short printable ASCII, else as words =?UTF-8?B?...?= (RFC 2047), one on each line: a
// word has at most 75 characters and whole UTF-8 characters
static void h_mail_word(h_buf *o, const char *s, size_t n) {
    int plain = n <= 200;
    for (size_t i = 0; i < n; i++) if ((unsigned char)s[i] < 32 || (unsigned char)s[i] > 126 || (s[i] == '=' && i + 1 < n && s[i + 1] == '?')) plain = 0;
    if (plain) { h_put(o, s, n); return; }
    for (size_t i = 0; i < n;) {
        size_t k = n - i > 42 ? 42 : n - i; // 77 characters with "Subject: "
        for (int j = 0; j < 3 && i + k < n && k > 1 && ((unsigned char)s[i + k] & 0xC0) == 0x80; j++) k--;
        if (i) h_puts(o, "\r\n ");
        h_puts(o, "=?UTF-8?B?");
        h_b64(o, (const unsigned char *)s + i, k);
        h_puts(o, "?=");
        i += k;
    }
}
// `a@b.c` or `Name <a@b.c>`: puts it into the header `o`, and the address alone, with a zero byte, into `adr`.
// "" or why it is no address
H_SMALL static const char *h_mail_address(h_buf *o, h_buf *adr, const char *s, size_t n) {
    static const char bad[] = "write an address as a@example.com or Name <a@example.com>";
    while (n && *s == ' ') { s++; n--; }
    while (n && s[n - 1] == ' ') n--;
    size_t name = 0, from = 0, to = n;
    if (n && s[n - 1] == '>') {
        for (from = n; from && s[from - 1] != '<';) from--;
        if (!from) return bad;
        to = n - 1;
        for (name = from - 1; name && s[name - 1] == ' ';) name--;
    }
    if (from == to) return bad;
    if (s[from] != '"') // "a b"@example.com may have anything in the quotes
        for (size_t i = from; i < to; i++) if ((unsigned char)s[i] <= 32 || strchr("<>,;", s[i])) return bad;
    if (name) {
        int ascii = 1, quote = 0, quoted = name > 1 && s[0] == '"' && s[name - 1] == '"';
        for (size_t i = 0; i < name; i++) {
            if ((unsigned char)s[i] > 126) ascii = 0;
            if (strchr("()<>[]:;@\\,.\"", s[i])) quote = 1;
        }
        if (ascii && quote && !quoted && name <= 200) {
            h_puts(o, "\"");
            for (size_t i = 0; i < name; i++) { if (s[i] == '"' || s[i] == '\\') h_puts(o, "\\"); h_put(o, s + i, 1); }
            h_puts(o, "\"");
        } else if (!ascii && quoted) h_mail_word(o, s + 1, name - 2);
        else h_mail_word(o, s, name);
        h_puts(o, " <");
    }
    h_put(o, s + from, to - from);
    if (name) h_puts(o, ">");
    h_put(adr, s + from, to - from);
    h_put(adr, "", 1);
    return "";
}
// Sends a text message from `from` to the addresses in `to`, one per line. Gives "" or why it failed.
H_SMALL const char *fdg_http_mail_send(const char *server, const char *user, const char *password, const char *from,
                               const char *to, const char *subject, const char *body, int32_t timeout_ms) {
    static __thread char err[320];
    tn_cap_url(server, strncasecmp(server, "smtps:", 6) == 0 ? 465 : 25);
    if (strncasecmp(server, "smtp://", 7) != 0 && strncasecmp(server, "smtps://", 8) != 0) return "the url must start with smtp:// or smtps://";
    for (const char *p = from; *p; p++) if (*p == '\r' || *p == '\n') return "the sender has a line break";
    h_buf m = m_take(0);
    char date[64];
    time_t now = time(0);
    struct tm g;
    nc_gmtime(now, &g);
    strftime(date, sizeof date, "%a, %d %b %Y %H:%M:%S +0000", &g);
    h_buf sender = m_take(2), who = m_take(4); // the address of the sender, and how the header shows it
    const char *wrong = h_mail_address(&who, &sender, from, strlen(from));
    if (*wrong) { m_give(&who, 4); m_give(&sender, 2); m_give(&m, 0); return wrong; }
    const char *host = strrchr(sender.p, '@');
    int64_t sec, nsec;
    nc_wall(&sec, &nsec);
    h_printf(&m, "Date: %s\r\nMessage-ID: <%lld.%lld.%d@", date, (long long)sec, (long long)nsec, nc_pid());
    h_puts(&m, host ? host + 1 : "fledge");
    h_puts(&m, ">\r\nFrom: ");
    h_put(&m, who.p, who.n);
    m_give(&who, 4);
    h_puts(&m, "\r\nTo: ");
    int first = 1, nrcpt = 0;
    h_buf rcpt = m_take(1); // the addresses, each ended by a zero byte
    for (const char *p = to; *p;) {
        const char *e = strchr(p, '\n');
        size_t n = e ? (size_t)(e - p) : strlen(p);
        if (n) {
            const char *no = n >= 512 ? "an address is too long" : memchr(p, '\r', n) ? "an address has a line break" : "";
            if (!first) h_puts(&m, ",\r\n "); // one on each line: a line may have 998 bytes
            if (!*no) no = h_mail_address(&m, &rcpt, p, n);
            if (*no) { m_give(&m, 0); m_give(&rcpt, 1); m_give(&sender, 2); return no; }
            first = 0;
            nrcpt++;
        }
        p += n + (e ? 1 : 0);
    }
    if (first) { m_give(&m, 0); m_give(&rcpt, 1); m_give(&sender, 2); return "the message has no recipient"; }
    h_puts(&m, "\r\nSubject: ");
    h_buf t = m_take(5);
    h_put(&t, subject, strlen(subject) + 1);
    for (char *p = t.p; p && *p; p++) if (*p == '\r' || *p == '\n') *p = ' ';
    h_mail_word(&m, t.p, t.n - 1);
    t.n = 0;
    size_t line = 0, longest = 0;
    for (const char *p = body; *p; p++) { // lines end in \r\n, also after a \r or a \n alone
        if (*p == '\r' || *p == '\n') {
            if (*p == '\r' && p[1] == '\n') p++;
            h_put(&t, "\r\n", 2);
            line = 0;
        } else {
            h_put(&t, p, 1);
            if (++line > longest) longest = line;
        }
    }
    if (line) h_put(&t, "\r\n", 2);
    // a line may have 998 bytes (RFC 5322 2.1.1): a text with a longer one goes in base64
    h_puts(&m, "\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: ");
    h_puts(&m, longest > 998 ? "base64\r\n\r\n" : "8bit\r\n\r\n");
    if (longest > 998) for (size_t i = 0; i < t.n; i += 57) {
        h_b64(&m, (const unsigned char *)t.p + i, t.n - i < 57 ? t.n - i : 57);
        h_puts(&m, "\r\n");
    }
    else if (t.n) h_put(&m, t.p, t.n);
    m_give(&t, 5);
    m_send(server, user, password, sender.p, &rcpt, nrcpt, &m, timeout_ms > 0 ? timeout_ms : 30000, err, sizeof err);
    m_give(&rcpt, 1);
    m_give(&sender, 2);
    m_give(&m, 0);
    return err;
}

// ================================ TLS: OpenSSL 3, opened with dlopen ================================
// Only the library does crypto; this is the glue. Also used by std/websocket.c (wss://), through the h_tls_*
// functions, which is why std/websocket.fdg uses http.
typedef struct ssl_st SSL;
typedef struct ssl_ctx_st SSL_CTX;
typedef struct ssl_method_st SSL_METHOD;
enum { TLS_WANT_READ = 2, TLS_WANT_WRITE = 3, TLS_SYSCALL = 5, TLS_ZERO_RETURN = 6 };
static struct {
    pthread_once_t once;
    char error[200];
    const SSL_METHOD *(*server_method)(void);
    const SSL_METHOD *(*client_method)(void);
    SSL_CTX *(*ctx_new)(const SSL_METHOD *);
    void (*ctx_free)(SSL_CTX *);
    long (*ctx_ctrl)(SSL_CTX *, int, long, void *);
    uint64_t (*ctx_set_options)(SSL_CTX *, uint64_t);
    int (*ctx_cipher_list)(SSL_CTX *, const char *);
    int (*ctx_cert_chain)(SSL_CTX *, const char *);
    int (*ctx_key_file)(SSL_CTX *, const char *, int);
    int (*ctx_check_key)(const SSL_CTX *);
    void (*ctx_alpn_cb)(SSL_CTX *, int (*)(SSL *, const unsigned char **, unsigned char *, const unsigned char *, unsigned, void *), void *);
    void (*ctx_set_verify)(SSL_CTX *, int, void *);
    int (*ctx_default_paths)(SSL_CTX *);
    int (*select_next_proto)(unsigned char **, unsigned char *, const unsigned char *, unsigned, const unsigned char *, unsigned);
    SSL *(*new_)(SSL_CTX *);
    void (*free_)(SSL *);
    int (*set_fd)(SSL *, int);
    void (*set_accept_state)(SSL *);
    void (*set_connect_state)(SSL *);
    int (*do_handshake)(SSL *);
    int (*read)(SSL *, void *, int);
    int (*write)(SSL *, const void *, int);
    int (*get_error)(const SSL *, int);
    int (*shutdown)(SSL *);
    long (*ctrl)(SSL *, int, long, void *);
    int (*set1_host)(SSL *, const char *);
    void *(*get0_param)(SSL *);
    int (*param_ip)(void *, const char *);
    int (*set_alpn_protos)(SSL *, const unsigned char *, unsigned);
    long (*verify_result)(const SSL *);
    const char *(*verify_string)(long);
    unsigned long (*err_get)(void);
    void (*err_string)(unsigned long, char *, size_t);
    void (*err_clear)(void);
} tls = { .once = PTHREAD_ONCE_INIT };

H_SMALL static void h_tls_open(void) {
    static const char *const names[][2] = {
#ifdef __APPLE__
        // not /usr/lib/libssl.dylib: that one is LibreSSL, and stops programs that open it
        { "/opt/homebrew/opt/openssl@3/lib/libssl.3.dylib", "/opt/homebrew/opt/openssl@3/lib/libcrypto.3.dylib" },
        { "/usr/local/opt/openssl@3/lib/libssl.3.dylib", "/usr/local/opt/openssl@3/lib/libcrypto.3.dylib" },
        { "libssl.3.dylib", "libcrypto.3.dylib" },
#elif defined(_WIN32) && defined(__aarch64__)
        { "libssl-3-arm64.dll", "libcrypto-3-arm64.dll" },
        { "libssl-4-arm64.dll", "libcrypto-4-arm64.dll" },
#elif defined(_WIN32)
        // on PATH (MSYS2, Git Bash, the installers of slproweb.com), else in the folders of Git and of OpenSSL
        { "libssl-3-x64.dll", "libcrypto-3-x64.dll" },
        { "C:\\Program Files\\Git\\mingw64\\bin\\libssl-3-x64.dll", "C:\\Program Files\\Git\\mingw64\\bin\\libcrypto-3-x64.dll" },
        { "C:\\Program Files\\OpenSSL-Win64\\bin\\libssl-3-x64.dll", "C:\\Program Files\\OpenSSL-Win64\\bin\\libcrypto-3-x64.dll" },
        { "C:\\Program Files\\OpenSSL\\bin\\libssl-3-x64.dll", "C:\\Program Files\\OpenSSL\\bin\\libcrypto-3-x64.dll" },
        { "libssl-4-x64.dll", "libcrypto-4-x64.dll" }, // OpenSSL 4, when there is no 3
#else
        { "libssl.so.3", "libcrypto.so.3" },
#endif
    };
    void *l = 0, *c = 0;
    for (size_t i = 0; i < sizeof names / sizeof *names && !l; i++) {
        c = nc_dlopen(names[i][1]);
        l = c ? nc_dlopen(names[i][0]) : 0;
    }
    if (!l) {
        snprintf(tls.error, sizeof tls.error, "OpenSSL 3 was not found: on macOS brew install openssl@3; on Linux apt install libssl3; on Windows put the matching libssl and libcrypto DLLs on PATH");
        return;
    }
#define T_SYM(h, f, n) if (!(*(void **)&tls.f = nc_dlsym(h, n))) { snprintf(tls.error, sizeof tls.error, "OpenSSL is too old: TLS needs 3.0 or newer (no %s)", n); return; }
    T_SYM(l, server_method, "TLS_server_method") T_SYM(l, client_method, "TLS_client_method") T_SYM(l, ctx_new, "SSL_CTX_new")
    T_SYM(l, ctx_free, "SSL_CTX_free") T_SYM(l, ctx_ctrl, "SSL_CTX_ctrl") T_SYM(l, ctx_set_options, "SSL_CTX_set_options")
    T_SYM(l, ctx_cipher_list, "SSL_CTX_set_cipher_list") T_SYM(l, ctx_cert_chain, "SSL_CTX_use_certificate_chain_file")
    T_SYM(l, ctx_key_file, "SSL_CTX_use_PrivateKey_file") T_SYM(l, ctx_check_key, "SSL_CTX_check_private_key")
    T_SYM(l, ctx_alpn_cb, "SSL_CTX_set_alpn_select_cb") T_SYM(l, ctx_set_verify, "SSL_CTX_set_verify")
    T_SYM(l, ctx_default_paths, "SSL_CTX_set_default_verify_paths") T_SYM(l, select_next_proto, "SSL_select_next_proto")
    T_SYM(l, new_, "SSL_new") T_SYM(l, free_, "SSL_free") T_SYM(l, set_fd, "SSL_set_fd") T_SYM(l, set_accept_state, "SSL_set_accept_state")
    T_SYM(l, set_connect_state, "SSL_set_connect_state") T_SYM(l, read, "SSL_read") T_SYM(l, write, "SSL_write")
    T_SYM(l, get_error, "SSL_get_error") T_SYM(l, shutdown, "SSL_shutdown") T_SYM(l, ctrl, "SSL_ctrl") T_SYM(l, set1_host, "SSL_set1_host") T_SYM(l, get0_param, "SSL_get0_param")
    T_SYM(c, param_ip, "X509_VERIFY_PARAM_set1_ip_asc")
    T_SYM(l, set_alpn_protos, "SSL_set_alpn_protos") T_SYM(l, do_handshake, "SSL_do_handshake") T_SYM(l, verify_result, "SSL_get_verify_result")
    T_SYM(c, verify_string, "X509_verify_cert_error_string") T_SYM(c, err_get, "ERR_get_error") T_SYM(c, err_string, "ERR_error_string_n")
    T_SYM(c, err_clear, "ERR_clear_error")
#undef T_SYM
}
// "" when OpenSSL is there, else why not
const char *h_tls_error(void) {
    pthread_once(&tls.once, h_tls_open);
    return tls.error;
}
// the last error of OpenSSL, after `what`
static void h_tls_why(char *err, size_t n, const char *what) {
    unsigned long e = tls.err_get();
    char s[160] = "";
    if (e) tls.err_string(e, s, sizeof s);
    snprintf(err, n, "%s%s%s", what, *s ? ": " : "", s);
    tls.err_clear();
}
static const unsigned char h_alpn[] = "\x08http/1.1";
static int h_alpn_select(SSL *s, const unsigned char **out, unsigned char *outn, const unsigned char *in, unsigned inn, void *u) {
    (void)s; (void)u;
    unsigned char *o;
    if (tls.select_next_proto(&o, outn, h_alpn, sizeof h_alpn - 1, in, inn) != 1) return 3; // SSL_TLSEXT_ERR_NOACK: go on without ALPN
    *out = o;
    return 0;
}
// A context for one side: TLS 1.2 or newer, forward-secret AEAD ciphers only, no compression or renegotiation.
// Server: certificate chain and key from PEM files. Client: checks the server against the system's CAs
// (SSL_CERT_FILE and SSL_CERT_DIR choose others). 0 and *err when it cannot be made.
H_SMALL void *h_tls_context(int server, const char *cert, const char *key, char *err, size_t errn) {
    const char *e = h_tls_error();
    if (*e) { snprintf(err, errn, "%s", e); return 0; }
    if (server) { tn_cap_path(cert, 0); tn_cap_path(key, 0); }
    SSL_CTX *c = tls.ctx_new(server ? tls.server_method() : tls.client_method());
    if (!c) { h_tls_why(err, errn, "cannot make a TLS context"); return 0; }
    tls.ctx_ctrl(c, 123, 0x0303, 0); // SSL_CTX_set_min_proto_version(c, TLS1_2_VERSION)
    // SSL_OP_NO_COMPRESSION, SSL_OP_CIPHER_SERVER_PREFERENCE, SSL_OP_NO_RENEGOTIATION
    tls.ctx_set_options(c, (1ull << 17) | (1ull << 22) | (1ull << 30));
    // SSL_CTX_set_mode: partial writes, a write buffer that may move, buffers given back while idle
    tls.ctx_ctrl(c, 33, 1 | 2 | 0x10, 0);
    if (!tls.ctx_cipher_list(c, "ECDHE+AESGCM:ECDHE+CHACHA20:!aNULL:!SHA1")) { h_tls_why(err, errn, "cipher list"); tls.ctx_free(c); return 0; }
    if (server) {
        if (tls.ctx_cert_chain(c, cert) != 1) { char w[300]; snprintf(w, sizeof w, "cannot use the certificate %s", cert); h_tls_why(err, errn, w); tls.ctx_free(c); return 0; }
        if (tls.ctx_key_file(c, key, 1) != 1) { char w[300]; snprintf(w, sizeof w, "cannot use the key %s", key); h_tls_why(err, errn, w); tls.ctx_free(c); return 0; }
        if (tls.ctx_check_key(c) != 1) { h_tls_why(err, errn, "the key does not belong to the certificate"); tls.ctx_free(c); return 0; }
        tls.ctx_alpn_cb(c, h_alpn_select, 0);
    } else {
        tls.ctx_set_verify(c, 1, 0); // SSL_VERIFY_PEER
        tls.ctx_default_paths(c);
    }
    tls.err_clear();
    return c;
}
void h_tls_context_free(void *c) { if (c) tls.ctx_free(c); }
// A TLS connection on the socket fd. Client: host for SNI and the name check of the certificate.
void *h_tls_new(void *ctx, int fd, const char *host) {
    SSL *s = tls.new_(ctx);
    if (!s) return 0;
    tls.set_fd(s, fd);
    if (host) {
        unsigned char ip[16];
        if (inet_pton(AF_INET, host, ip) == 1 || inet_pton(AF_INET6, host, ip) == 1) tls.param_ip(tls.get0_param(s), host); // no SNI for an address
        else {
            tls.ctrl(s, 55, 0, (void *)host); // SSL_set_tlsext_host_name
            tls.set1_host(s, host);
        }
        tls.set_alpn_protos(s, h_alpn, sizeof h_alpn - 1);
        tls.set_connect_state(s);
    } else tls.set_accept_state(s);
    return s;
}
// SSL_read and SSL_write: bytes moved; 0 at the end; -TLS_WANT_READ or -TLS_WANT_WRITE when the socket must
// be ready first; -1 on an error.
static int h_tls_result(SSL *s, int k) {
    if (k > 0) return k;
    int e = tls.get_error(s, k);
    tls.err_clear();
    if (e == TLS_WANT_READ || e == TLS_WANT_WRITE) return -e;
    if (e == TLS_ZERO_RETURN) return 0;
    return -1;
}
// OpenSSL writes with write(), also while it reads (handshake, new keys)
int h_tls_read(void *s, void *p, size_t n) {
    nc_quiet q;
    nc_quiet_on(&q);
    int k = h_tls_result(s, tls.read(s, p, n > (1u << 30) ? 1 << 30 : (int)n));
    nc_quiet_off(&q);
    return k;
}
int h_tls_write(void *s, const void *p, size_t n) {
    nc_quiet q;
    nc_quiet_on(&q);
    int k = h_tls_result(s, tls.write(s, p, n > (1u << 30) ? 1 << 30 : (int)n));
    nc_quiet_off(&q);
    return k;
}
// why the handshake of a client failed: the check of the certificate, or else OpenSSL's error
void h_tls_failed(void *s, char *err, size_t n) {
    long v = tls.verify_result(s);
    if (v != 0) snprintf(err, n, "TLS: the certificate of the server is not trusted: %s", tls.verify_string(v));
    else h_tls_why(err, n, "TLS handshake failed");
}
// a close_notify when `polite`, then frees it (the socket stays open)
void h_tls_free(void *s, int polite) {
    if (!s) return;
    nc_quiet q;
    nc_quiet_on(&q);
    if (polite) tls.shutdown(s);
    tls.free_(s);
    tls.err_clear();
    nc_quiet_off(&q);
}

// ================================ mail: the SMTP client ================================
// One connection for each thread is kept after a message, for the next one to the same server and login (RSET first).
typedef struct {
    int fd;
    void *ssl;
    char key[1024];          // url, user and password of the connection
    char *in;                // M_IN bytes: read but not used yet; 0 while the connection is only kept (m_rest)
    size_t at, n;
    int64_t deadline;        // in ms of tn_monotonic, for the present step
} m_conn;
#define M_IN 32768
static __thread m_conn *m_kept;
// the buffer of c, made for its first read; 0 and ENOMEM when there is no memory
static char *m_in(m_conn *c) {
    if (!c->in && !(c->in = malloc(M_IN))) errno = ENOMEM;
    return c->in;
}
// Before c is kept for later: each thread keeps some, so a buffer for each would add up. What was read is used up.
static void m_rest(m_conn *c) {
    free(c->in);
    c->in = 0;
    c->at = c->n = 0;
}
static void *m_tls_ctx;
static char m_tls_err[256];
static pthread_once_t m_tls_once = PTHREAD_ONCE_INIT;
static void m_tls_make(void) { m_tls_ctx = h_tls_context(0, 0, 0, m_tls_err, sizeof m_tls_err); }
int64_t tn_monotonic(void);
static int64_t m_ms(void) { return tn_monotonic() / 1000000; }
H_SMALL static void m_close(m_conn *c, int polite) {
    if (!c) return;
    if (c->ssl) h_tls_free(c->ssl, polite);
    if (c->fd >= 0) nc_close(c->fd);
    free(c->in);
    free(c);
}
// Waits until the socket can be read (-2) or written (-3); 0 when the time is up.
static int m_wait(m_conn *c, int want) {
    int64_t left = c->deadline - m_ms();
    if (left <= 0) return 0;
    return tn_wait_fd(c->fd, want == -3 ? H_WRITE : H_READ, left > 60000 ? 60000 : left) > 0 || m_ms() < c->deadline;
}
static int m_write(m_conn *c, const char *p, size_t n) {
    while (n) {
        ssize_t k = c->ssl ? h_tls_write(c->ssl, p, n) : nc_send(c->fd, p, n);
        if (k == -2 || k == -3 || (k < 0 && !c->ssl && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR))) {
            if (!m_wait(c, k == -2 ? -2 : -3)) return 0;
            continue;
        }
        if (k <= 0) return 0;
        p += k; n -= (size_t)k;
    }
    return 1;
}
static int m_puts(m_conn *c, const char *s) { return m_write(c, s, strlen(s)); }
// One line of the server without its \r\n, at most cap-1 bytes kept: 1, or 0 when it ended, failed or took too long.
static int m_line(m_conn *c, char *out, size_t cap) {
    size_t k = 0;
    for (;;) {
        while (c->at < c->n) {
            char ch = c->in[c->at++];
            if (ch == '\n') { if (k && out[k - 1] == '\r') k--; out[k] = 0; return 1; }
            if (k + 1 < cap) out[k++] = ch;
        }
        if (!m_in(c)) return 0;
        ssize_t r = c->ssl ? h_tls_read(c->ssl, c->in, M_IN) : nc_recv(c->fd, c->in, M_IN);
        if (r > 0) { c->at = 0; c->n = (size_t)r; continue; }
        if (r == -2 || r == -3 || (r < 0 && !c->ssl && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR))) {
            if (!m_wait(c, r == -3 ? -3 : -2)) return 0;
            continue;
        }
        return 0;
    }
}
// The reply to a command (all its lines): its code, or 0 when there was none. last: its last line; all: every line
// without the code, each ended by \n (the extensions of EHLO).
H_SMALL static int m_reply(m_conn *c, char *last, size_t lastn, h_buf *all) {
    char line[1024];
    for (;;) {
        if (!m_line(c, line, sizeof line)) { snprintf(last, lastn, "no answer from the server"); return 0; }
        if (strlen(line) < 3 || !isdigit((unsigned char)line[0])) continue;
        if (all) { h_puts(all, line + (strlen(line) > 4 ? 4 : 3)); h_put(all, "\n", 1); }
        if (line[3] != '-') { snprintf(last, lastn, "%s", line); return atoi(line); }
    }
}
// whether EHLO offered extension `name` (a word at the start of a line, case ignored); with args: the rest of the line
H_SMALL static int m_has(h_buf *ext, const char *name, const char **args) {
    size_t n = strlen(name);
    for (const char *p = ext->p; p && p < ext->p + ext->n;) {
        const char *e = memchr(p, '\n', (size_t)(ext->p + ext->n - p));
        if (!e) break;
        if ((size_t)(e - p) >= n && strncasecmp(p, name, n) == 0 && (p + n == e || p[n] == ' ' || p[n] == '=')) {
            if (args) *args = p + n;
            return 1;
        }
        p = e + 1;
    }
    return 0;
}
H_SMALL static int m_ehlo(m_conn *c, h_buf *ext, char *last, size_t lastn) {
    char host[256] = "localhost", cmd[300];
    if (gethostname(host, sizeof host) != 0 || !*host || strchr(host, ' ')) snprintf(host, sizeof host, "localhost");
    host[sizeof host - 1] = 0;
    snprintf(cmd, sizeof cmd, "EHLO %s\r\n", host);
    ext->n = 0;
    if (!m_puts(c, cmd)) { snprintf(last, lastn, "the connection ended"); return 0; }
    return m_reply(c, last, lastn, ext) == 250;
}
H_SMALL static int m_tls(m_conn *c, const char *host, char *err, size_t errn) {
    pthread_once(&m_tls_once, m_tls_make);
    if (!m_tls_ctx) { snprintf(err, errn, "%s", m_tls_err); return 0; }
    if (!(c->ssl = h_tls_new(m_tls_ctx, c->fd, host))) { snprintf(err, errn, "cannot start TLS"); return 0; }
    tls.set_alpn_protos(c->ssl, (const unsigned char *)"", 0); // no ALPN: that of HTTP means nothing to SMTP
    nc_nonblock(c->fd);
    for (;;) { // the handshake
        nc_quiet q;
        nc_quiet_on(&q);
        int k = h_tls_result(c->ssl, tls.do_handshake(c->ssl));
        nc_quiet_off(&q);
        if (k > 0) break;
        if ((k == -2 || k == -3) && m_wait(c, k)) continue;
        h_tls_failed(c->ssl, err, errn);
        return 0;
    }
    return 1;
}
// A connected socket to host and port (blocking, with timeout_ms for sending), or -1 and err
static int nc_dial(const char *host, const char *port, int timeout_ms, char *err, size_t errn) {
    nc_startup();
    struct addrinfo hints = { 0 }, *ai = 0;
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    int g = getaddrinfo(host, port, &hints, &ai);
    if (g != 0) { snprintf(err, errn, "cannot find the server %s: %s", host, gai_strerror(g)); return -1; }
    int fd = -1;
    char why[200] = "";
    for (struct addrinfo *a = ai; a && fd < 0; a = a->ai_next) fd = nc_connect(a, timeout_ms, why, sizeof why);
    freeaddrinfo(ai);
    if (fd < 0) { snprintf(err, errn, "cannot connect to %s:%s: %s", host, port, *why ? why : nc_error()); return -1; }
    nc_timeout(fd, SO_RCVTIMEO, timeout_ms);
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
#ifdef SO_NOSIGPIPE
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
    return fd;
}
// A new connection to the server of the url, greeted, with EHLO, TLS and login; 0 and err when it fails.
H_SMALL static m_conn *m_open(const char *url, const char *user, const char *password, int timeout_ms, char *err, size_t errn) {
    int tls_now = strncasecmp(url, "smtps://", 8) == 0;
    const char *p = url + (tls_now ? 8 : 7);
    char host[256], port[8];
    snprintf(port, sizeof port, "%s", tls_now ? "465" : "25");
    size_t hn;
    const char *hp = p;
    if (*p == '[') { const char *e = strchr(p, ']'); if (!e) { snprintf(err, errn, "a bad url: %s", url); return 0; } hp = p + 1; hn = (size_t)(e - hp); p = e + 1; }
    else { hn = strcspn(p, ":/?"); p += hn; }
    if (!hn || hn >= sizeof host) { snprintf(err, errn, "a bad url: %s", url); return 0; }
    memcpy(host, hp, hn); host[hn] = 0;
    if (*p == ':') { size_t k = strcspn(p + 1, "/?"); if (!k || k >= sizeof port) { snprintf(err, errn, "a bad url: %s", url); return 0; } memcpy(port, p + 1, k); port[k] = 0; }
    int fd = nc_dial(host, port, timeout_ms, err, errn);
    if (fd < 0) return 0;
    m_conn *c = calloc(1, sizeof *c);
    if (!c) { nc_close(fd); snprintf(err, errn, "out of memory"); return 0; }
    c->fd = fd;
    c->deadline = m_ms() + timeout_ms;
    h_buf ext = {0};
    char last[512];
    int ok = (!tls_now || m_tls(c, host, err, errn));
    if (ok && m_reply(c, last, sizeof last, 0) != 220) { snprintf(err, errn, "the server did not greet: %s", last); ok = 0; }
    if (ok && !m_ehlo(c, &ext, last, sizeof last)) { snprintf(err, errn, "EHLO: %s", last); ok = 0; }
    // smtp:// goes on in TLS when the server offers it (STARTTLS)
    if (ok && !c->ssl && m_has(&ext, "STARTTLS", 0)) {
        if (!m_puts(c, "STARTTLS\r\n") || m_reply(c, last, sizeof last, 0) != 220) { snprintf(err, errn, "STARTTLS: %s", last); ok = 0; }
        else if (!m_tls(c, host, err, errn)) ok = 0;
        else if (!m_ehlo(c, &ext, last, sizeof last)) { snprintf(err, errn, "EHLO: %s", last); ok = 0; }
    }
    if (ok && *user) {
        const char *mech = "";
        if (!m_has(&ext, "AUTH", &mech)) mech = "";
        h_buf b = {0}, cmd = {0};
        int plain = strstr(mech, "PLAIN") != 0 || strstr(mech, "plain") != 0, login = !plain && (strstr(mech, "LOGIN") || strstr(mech, "login"));
        if (plain) {
            h_put(&b, "", 1); h_puts(&b, user); h_put(&b, "", 1); h_puts(&b, password);
            h_puts(&cmd, "AUTH PLAIN ");
            h_b64(&cmd, (const unsigned char *)b.p, b.n);
            h_puts(&cmd, "\r\n");
            if (!m_write(c, cmd.p, cmd.n) || m_reply(c, last, sizeof last, 0) != 235) { snprintf(err, errn, "login failed: %s", last); ok = 0; }
        } else if (login) {
            h_puts(&cmd, "AUTH LOGIN\r\n");
            int r = m_write(c, cmd.p, cmd.n) ? m_reply(c, last, sizeof last, 0) : 0;
            if (r == 334) { cmd.n = 0; h_b64(&cmd, (const unsigned char *)user, strlen(user)); h_puts(&cmd, "\r\n"); r = m_write(c, cmd.p, cmd.n) ? m_reply(c, last, sizeof last, 0) : 0; }
            if (r == 334) { cmd.n = 0; h_b64(&cmd, (const unsigned char *)password, strlen(password)); h_puts(&cmd, "\r\n"); r = m_write(c, cmd.p, cmd.n) ? m_reply(c, last, sizeof last, 0) : 0; }
            if (r != 235) { snprintf(err, errn, "login failed: %s", last); ok = 0; }
        } else { snprintf(err, errn, "login failed: the server offers neither AUTH PLAIN nor AUTH LOGIN"); ok = 0; }
        if (b.p) { memset(b.p, 0, b.n); free(b.p); }
        if (cmd.p) { memset(cmd.p, 0, cmd.n); free(cmd.p); }
    }
    free(ext.p);
    if (!ok) { m_close(c, 0); return 0; }
    return c;
}
// the key of a kept connection: the same server and login
H_SMALL static void m_key(char *k, size_t n, const char *server, const char *user, const char *password) {
    snprintf(k, n, "%s\n%s\n%s", server, user, password);
}
H_SMALL static const char *m_send(const char *server, const char *user, const char *password, const char *from, h_buf *rcpt,
                          int nrcpt, h_buf *msg, int timeout_ms, char *err, size_t errn) {
    char key[1024], last[512];
    m_key(key, sizeof key, server, user, password);
    m_conn *c = m_kept;
    m_kept = 0;
    *err = 0;
    if (c && strcmp(c->key, key) != 0) { c->deadline = m_ms() + 1000; m_puts(c, "QUIT\r\n"); m_close(c, 1); c = 0; }
    if (c) { // a kept one may have been closed by the server meanwhile
        c->deadline = m_ms() + timeout_ms;
        if (!m_puts(c, "RSET\r\n") || m_reply(c, last, sizeof last, 0) != 250) { m_close(c, 0); c = 0; }
    }
    if (!c) {
        nc_quiet q;
        nc_quiet_on(&q);
        c = m_open(server, user, password, timeout_ms, err, errn);
        nc_quiet_off(&q);
        if (!c) return err;
        snprintf(c->key, sizeof c->key, "%s", key);
    }
    nc_quiet q;
    nc_quiet_on(&q);
    c->deadline = m_ms() + timeout_ms;
    h_buf cmd = m_take(3);
    int ok = 1;
    h_puts(&cmd, "MAIL FROM:<"); h_puts(&cmd, from); h_puts(&cmd, ">\r\n");
    if (!m_write(c, cmd.p, cmd.n) || m_reply(c, last, sizeof last, 0) != 250) { snprintf(err, errn, "the server refused the sender: %s", last); ok = 0; }
    const char *a = rcpt->p;
    for (int i = 0; ok && i < nrcpt; i++, a += strlen(a) + 1) {
        cmd.n = 0;
        h_puts(&cmd, "RCPT TO:<"); h_puts(&cmd, a); h_puts(&cmd, ">\r\n");
        int r = m_write(c, cmd.p, cmd.n) ? m_reply(c, last, sizeof last, 0) : 0;
        if (r != 250 && r != 251) { snprintf(err, errn, "the server refused the recipient %s: %s", a, last); ok = 0; }
    }
    if (ok && (!m_puts(c, "DATA\r\n") || m_reply(c, last, sizeof last, 0) != 354)) { snprintf(err, errn, "DATA: %s", last); ok = 0; }
    if (ok) { // a line that starts with a dot gets one more (RFC 5321 4.5.2); the message ends in \r\n
        cmd.n = 0;
        const char *p = msg->p, *end = msg->p + msg->n;
        while (p < end) {
            const char *e = memchr(p, '\n', (size_t)(end - p));
            size_t n = e ? (size_t)(e - p) + 1 : (size_t)(end - p);
            if (*p == '.') h_put(&cmd, ".", 1);
            h_put(&cmd, p, n);
            p += n;
        }
        h_puts(&cmd, ".\r\n");
        if (!m_write(c, cmd.p, cmd.n) || m_reply(c, last, sizeof last, 0) != 250) { snprintf(err, errn, "the server did not take the message: %s", last); ok = 0; }
    }
    m_give(&cmd, 3);
    nc_quiet_off(&q);
    // a refusal leaves the connection usable (RSET comes first next time); a broken one is closed
    if (ok || strcmp(last, "no answer from the server") != 0) {
        m_close(m_kept, 1); // of a handler that sent a message while this one waited
        if (c->at == c->n) m_rest(c);
        m_kept = c;
    }
    else m_close(c, 0);
    return err;
}

// ================================ client: HTTP/1.1 of its own ================================
// http.send and http.open speak HTTP/1.1 themselves to http:// URLs, and to https:// ones with OpenSSL: libcurl, which
// on macOS brings 260 libraries (4.6 MB) with it, is left for what this does not do: SOCKS and https:// proxies, other
// schemes, HTTPS without OpenSSL or on Windows (no store of certificates for it there), and every request when
// FLEDGE_HTTP_LIBCURL is set. Kept connections: a few for each thread, by scheme, host, port and proxy.
// Compressed answers (gzip, deflate) are unpacked with std/inflate.c.
void *fdg_inflate_new(int32_t format, int64_t limit);
void fdg_inflate_free(void *h);
int64_t fdg_inflate_step(void *h, const char *in, int64_t n, int64_t from, uint8_t *out, int64_t room, _Bool last);
int64_t fdg_inflate_used(void *h);
int32_t fdg_inflate_status(void *h);
const char *fdg_inflate_what(int32_t status);

typedef struct {
    int tls;
    char host[256], port[8];
    h_buf path;              // path and query, as sent
    h_buf auth;              // user:password of the URL in base64, or empty
} hc_url;
struct hc_own {
    m_conn *conn;
    int mode;                // of the body: 0 none, 1 Content-Length, 2 chunked, 3 up to the end of the connection
    int64_t left;            // of the body (1) or of the chunk (2)
    int chunk;               // 2: 0 a size line comes next, 1 in a chunk, 2 its \r\n comes next, 3 after the last
    int ended;               // the whole body was read: the connection can be used again
    int keep;                // the server keeps the connection
    void *inf;               // the decompressor of a gzip or deflate body
    char *raw;               // compressed bytes read and not decompressed yet: raw[raw_at..raw_n]
    size_t raw_at, raw_n;
    int raw_end;
    int ms;                  // stream: the longest silence
};

static int hc_hex(int c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1; }
static int hc_scheme(const char *url) { return strncasecmp(url, "http://", 7) == 0 ? 0 : strncasecmp(url, "https://", 8) == 0 ? 1 : -1; }
// 1 when the URL is http or https and well formed
static int hc_parse(const char *url, hc_url *u) {
    u->tls = hc_scheme(url);
    if (u->tls < 0) return 0;
    const char *a = url + (u->tls ? 8 : 7), *ae = a + strcspn(a, "/?#"), *at = 0;
    for (const char *q = a; q < ae; q++) if (*q == '@') at = q;
    u->auth.n = 0;
    if (at) { // user:password, %-decoded, for Basic
        h_buf raw = {0};
        for (const char *q = a; q < at; q++) {
            if (*q == '%' && at - q > 2 && hc_hex(q[1]) >= 0 && hc_hex(q[2]) >= 0) { char ch = (char)(hc_hex(q[1]) * 16 + hc_hex(q[2])); h_put(&raw, &ch, 1); q += 2; }
            else h_put(&raw, q, 1);
        }
        if (!raw.p || !memchr(raw.p, ':', raw.n)) h_put(&raw, ":", 1);
        h_b64(&u->auth, (const unsigned char *)raw.p, raw.n);
        if (raw.p) { memset(raw.p, 0, raw.n); free(raw.p); }
        a = at + 1;
    }
    const char *hp = a, *he, *rest;
    if (*a == '[') {
        if (!(he = memchr(a, ']', (size_t)(ae - a)))) return 0;
        hp = a + 1;
        rest = he + 1;
    } else {
        for (he = a; he < ae && *he != ':'; he++) {}
        rest = he;
    }
    size_t hn = (size_t)(he - hp);
    if (!hn || hn >= sizeof u->host) return 0;
    memcpy(u->host, hp, hn);
    u->host[hn] = 0;
    snprintf(u->port, sizeof u->port, "%s", u->tls ? "443" : "80");
    if (rest < ae) {
        if (*rest != ':') return 0;
        size_t k = (size_t)(ae - rest - 1);
        if (k) {
            if (k > 5) return 0;
            for (size_t i = 0; i < k; i++) if (!isdigit((unsigned char)rest[1 + i])) return 0;
            memcpy(u->port, rest + 1, k);
            u->port[k] = 0;
            if (atoi(u->port) < 1 || atoi(u->port) > 65535) return 0;
        }
    }
    // path and query without the fragment; bytes that cannot be in a request line are %-encoded
    u->path.n = 0;
    const char *s = ae, *se = s + strcspn(s, "#");
    if (s == se || *s != '/') h_put(&u->path, "/", 1);
    for (; s < se; s++) {
        unsigned char ch = (unsigned char)*s;
        if (ch <= 0x20 || ch >= 0x7f) { char e[4]; snprintf(e, sizeof e, "%%%02X", ch); h_put(&u->path, e, 3); }
        else h_put(&u->path, s, 1);
    }
    return 1;
}
static void hc_url_free(hc_url *u) {
    free(u->path.p);
    if (u->auth.p) { memset(u->auth.p, 0, u->auth.n); free(u->auth.p); }
    u->path = u->auth = (h_buf){0};
}
// ---- proxies: the same variables and rules as libcurl's
static const char *hc_env(const char *a, const char *b) {
    const char *v = getenv(a);
    if ((!v || !*v) && b) v = getenv(b);
    return v && *v ? v : 0;
}
// an address as 4 or 16 bytes: how many, or 0 when s is a name
static int hc_ip(const char *s, unsigned char ip[16]) { return inet_pton(AF_INET, s, ip) == 1 ? 4 : inet_pton(AF_INET6, s, ip) == 1 ? 16 : 0; }
// Whether no_proxy names the host: * is all; a name also stands for the names below it; an address may end in /BITS
H_SMALL static int hc_no_proxy(const char *host) {
    const char *l = hc_env("no_proxy", "NO_PROXY");
    unsigned char ip[16], net[16];
    int ipn = hc_ip(host, ip);
    size_t hn = strlen(host);
    if (!ipn && hn && host[hn - 1] == '.') hn--;
    while (l && *(l += strspn(l, ", \t"))) {
        size_t n = strcspn(l, ", \t");
        const char *t = l;
        l += n;
        if (n == 1 && *t == '*') return 1;
        if (ipn) {
            char a[64];
            if (n >= sizeof a) continue;
            memcpy(a, t, n);
            a[n] = 0;
            int bits = ipn * 8;
            char *slash = strchr(a, '/');
            if (slash) {
                *slash = 0;
                char *e;
                long v = strtol(slash + 1, &e, 10);
                if (!isdigit((unsigned char)slash[1]) || *e || v > bits) continue;
                bits = (int)v;
            }
            char *from = a, *end = a + strlen(a);
            if (*a == '[' && end[-1] == ']') { from++; end[-1] = 0; }
            if (hc_ip(from, net) != ipn || memcmp(ip, net, (size_t)bits / 8) != 0) continue;
            if (bits % 8 == 0 || ((ip[bits / 8] ^ net[bits / 8]) >> (8 - bits % 8)) == 0) return 1;
        } else {
            if (n && t[n - 1] == '.') n--;
            if (n && *t == '.') { t++; n--; }
            if (n && n <= hn && strncasecmp(host + hn - n, t, n) == 0 && (n == hn || host[hn - n - 1] == '.')) return 1;
        }
    }
    return 0;
}
// The proxy for the URL u: 0 none, 1 an http:// one, in p; -1 one that only libcurl can use
H_SMALL static int hc_proxy(const hc_url *u, hc_url *p) {
    // HTTP_PROXY is not read: in a CGI program it is the header `Proxy` of a request
    const char *v = u->tls ? hc_env("https_proxy", "HTTPS_PROXY") : hc_env("http_proxy", 0);
    if (!v) v = hc_env("all_proxy", "ALL_PROXY");
    if (!v || hc_no_proxy(u->host)) return 0;
    const char *a = strstr(v, "://");
    if (a && hc_scheme(v) != 0) return -1;
    a = a ? a + 3 : v;
    h_buf url = {0};
    int ok = h_puts(&url, "http://") && h_puts(&url, a) && h_put(&url, "", 1) && hc_parse(url.p, p);
    if (url.p) { memset(url.p, 0, url.n); free(url.p); }
    if (!ok) return -1;
    // without a port it is 1080, as libcurl has it
    const char *e = a + strcspn(a, "/?#"), *q = e;
    while (q > a && isdigit((unsigned char)q[-1])) q--;
    if (q == e || q == a || q[-1] != ':') snprintf(p->port, sizeof p->port, "1080");
    return 1;
}
// Whether this client takes the request, not libcurl
static int hc_mine(const char *url) {
    int https = hc_scheme(url);
    if (https < 0 || hc_env("FLEDGE_HTTP_LIBCURL", 0)) return 0;
    if (https) {
#ifdef _WIN32
        return 0;
#else
        pthread_once(&m_tls_once, m_tls_make);
        if (!m_tls_ctx) return 0;
#endif
    }
    hc_url u = {0}, p = {0};
    int mine = !hc_parse(url, &u) || hc_proxy(&u, &p) >= 0;
    hc_url_free(&u);
    hc_url_free(&p);
    return mine;
}

// Kept connections of a thread, for the next request to the same scheme, host and port
#define HC_KEPT 4
static __thread m_conn *hc_kept[HC_KEPT];
// whether a kept connection was closed by the server (or sent something unasked) while it waited
static int hc_gone(m_conn *c) {
    struct pollfd p = { 0 };
    p.fd = c->fd;
    p.events = POLLIN;
    if (nc_poll(&p, 1, 0) == 0) return 0;
    if (!c->ssl) return 1;
    char b[1];
    return h_tls_read(c->ssl, b, 1) != -2; // TLS 1.3 sends tickets after the handshake: those leave it waiting
}
static m_conn *hc_take(const char *key) {
    for (int i = 0; i < HC_KEPT; i++) {
        m_conn *c = hc_kept[i];
        if (!c || strcmp(c->key, key) != 0) continue;
        hc_kept[i] = 0;
        if (hc_gone(c)) { m_close(c, 0); continue; }
        return c;
    }
    return 0;
}
static void hc_give(m_conn *c) {
    if (c->at < c->n) { m_close(c, 0); return; } // more than the answer came
    m_rest(c); // empty: hc_read_head tells by it that a closed kept connection gave no byte of the next answer
    int i = 0;
    while (i < HC_KEPT && hc_kept[i]) i++;
    if (i == HC_KEPT) { m_close(hc_kept[0], 1); memmove(hc_kept, hc_kept + 1, (HC_KEPT - 1) * sizeof *hc_kept); i = HC_KEPT - 1; }
    hc_kept[i] = c;
}
// The end of the body of an answer: the connection is kept when all of it was read, else closed
static void hc_done(hc_own *o) {
    if (o->conn) {
        if (o->ended && o->keep) hc_give(o->conn);
        else m_close(o->conn, 0);
    }
    o->conn = 0;
    if (o->inf) fdg_inflate_free(o->inf);
    free(o->raw);
    o->inf = 0;
    o->raw = 0;
}

// Waits until the socket can be read (-2) or written (-3): 0 when the time is up or the stream was closed.
static int hc_wait(m_conn *c, int want, volatile int *closed) {
    for (;;) {
        if (closed && __atomic_load_n(closed, __ATOMIC_RELAXED)) return 0;
        int64_t left = c->deadline - m_ms();
        if (left <= 0) return 0;
        if (tn_wait_fd(c->fd, want == -3 ? H_WRITE : H_READ, left > 1000 ? 1000 : left) != 0) return 1; // also when it cannot be waited for: the next call tells why
    }
}
// Up to n bytes: those read before, else from the socket, straight into p when n is large. >0, 0 at the end, -1 on
// an error or when the time is up.
static int64_t hc_get(m_conn *c, char *p, size_t n, volatile int *closed) {
    if (c->at < c->n) {
        size_t k = c->n - c->at;
        if (k > n) k = n;
        memcpy(p, c->in + c->at, k);
        c->at += k;
        return (int64_t)k;
    }
    int direct = n >= M_IN;
    if (!direct && !m_in(c)) return -1;
    for (;;) {
        if (!c->ssl && !hc_wait(c, -2, closed)) return -1; // a plain socket blocks: it is read once it has bytes
        char *to = direct ? p : c->in;
        size_t cap = direct ? (n > (1u << 30) ? 1u << 30 : n) : M_IN;
        ssize_t r = c->ssl ? h_tls_read(c->ssl, to, cap) : nc_recv(c->fd, to, cap);
        if (r > 0) {
            if (direct) return (int64_t)r;
            c->at = 0;
            c->n = (size_t)r;
            return hc_get(c, p, n, closed);
        }
        if (r == 0) return 0;
        if (r == -2 || r == -3 || (r < 0 && !c->ssl && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR))) {
            if (!hc_wait(c, r == -3 ? -3 : -2, closed)) return -1;
            continue;
        }
        return -1;
    }
}
// One line without its \r\n into b: 1, or 0 when the connection ended or failed, or the line is over 64 KB
static int hc_line(m_conn *c, h_buf *b, volatile int *closed) {
    b->n = 0;
    for (;;) {
        if (c->at == c->n) {
            char one;
            int64_t k = hc_get(c, &one, 1, closed); // fills c->in
            if (k <= 0) return 0;
            c->at--;
        }
        char *s = c->in + c->at, *e = memchr(s, '\n', c->n - c->at);
        size_t k = e ? (size_t)(e - s) : c->n - c->at;
        if (b->n + k > 65536 || !h_put(b, s, k)) return 0;
        c->at += k + (e ? 1 : 0);
        if (e) {
            if (b->n && b->p[b->n - 1] == '\r') b->n--;
            return h_put(b, "", 1) && (b->n--, 1);
        }
    }
}

// The head of an answer: status and the header lines (into head, "name: value\r\n" each, as libcurl gives them).
typedef struct { int status, close, chunked, has_length, enc; int64_t length; h_buf loc; } hc_head;
// 1, or 0 with err; *nothing when the connection ended before the first byte (a kept one the server had closed)
static int hc_read_head(m_conn *c, h_buf *head, hc_head *h, volatile int *closed, int *nothing, char *err, size_t errn) {
    h_buf line = {0};
    *nothing = 0;
    for (int first = 1;; first = 0) {
        head->n = 0;
        h->status = h->close = h->chunked = h->has_length = h->enc = 0;
        h->length = 0;
        h->loc.n = 0;
        int got;
        while ((got = hc_line(c, &line, closed)) && line.n == 0) {} // empty lines before an answer are allowed
        if (!got) {
            *nothing = first && c->at == 0 && c->n == 0;
            snprintf(err, errn, closed && __atomic_load_n(closed, __ATOMIC_RELAXED) ? "the stream was closed" : m_ms() >= c->deadline ? "timed out" : "the server closed the connection without an answer");
            free(line.p);
            return 0;
        }
        if (line.n < 12 || strncmp(line.p, "HTTP/1.", 7) != 0 || line.p[8] != ' ' || !isdigit((unsigned char)line.p[9])) {
            snprintf(err, errn, "not an HTTP/1 answer: %.60s", line.p);
            free(line.p);
            return 0;
        }
        int minor = line.p[7] - '0', keep_alive = 0;
        h->status = atoi(line.p + 9);
        for (;;) {
            if (!hc_line(c, &line, closed)) { snprintf(err, errn, "the answer ended in its header"); free(line.p); return 0; }
            if (line.n == 0) break;
            if (head->n + line.n > (1 << 20)) { snprintf(err, errn, "the header of the answer is over 1 MB"); free(line.p); return 0; }
            h_put(head, line.p, line.n);
            h_put(head, "\r\n", 2);
            char *colon = memchr(line.p, ':', line.n);
            if (!colon) continue;
            size_t kn = (size_t)(colon - line.p);
            char *v = colon + 1;
            while (*v == ' ' || *v == '\t') v++;
#define HC_IS(name) (kn == sizeof name - 1 && strncasecmp(line.p, name, kn) == 0)
            if (HC_IS("content-length")) {
                char *e;
                long long n = strtoll(v, &e, 10);
                if (e == v || n < 0) { snprintf(err, errn, "a bad Content-Length: %.40s", v); free(line.p); return 0; }
                h->length = n;
                h->has_length = 1;
            } else if (HC_IS("transfer-encoding")) {
                for (char *q = v; *q; q++) if (strncasecmp(q, "chunked", 7) == 0) h->chunked = 1;
            } else if (HC_IS("connection")) {
                for (char *q = v; *q; q++) {
                    if (strncasecmp(q, "close", 5) == 0) h->close = 1;
                    if (strncasecmp(q, "keep-alive", 10) == 0) keep_alive = 1;
                }
            } else if (HC_IS("location")) {
                h->loc.n = 0;
                h_puts(&h->loc, v);
                while (h->loc.n && (h->loc.p[h->loc.n - 1] == ' ' || h->loc.p[h->loc.n - 1] == '\t')) h->loc.n--;
            } else if (HC_IS("content-encoding")) {
                h->enc = strcasecmp(v, "gzip") == 0 || strcasecmp(v, "x-gzip") == 0 ? 1 : strcasecmp(v, "deflate") == 0 ? 2 : 0;
            }
#undef HC_IS
        }
        if (minor == 0 && !keep_alive) h->close = 1;
        if (h->status >= 100 && h->status < 200 && h->status != 101) continue; // 100 Continue and the like
        free(line.p);
        return 1;
    }
}

// Bytes of the body as they came (still compressed): >0, 0 at its end, -1 on an error (err)
static int64_t hc_body_raw(hc_own *o, char *p, size_t n, volatile int *closed, char *err, size_t errn) {
    m_conn *c = o->conn;
    if (o->ended) return 0;
    int64_t k;
    switch (o->mode) {
    case 1:
        if (o->left == 0) break;
        k = hc_get(c, p, (size_t)o->left < n ? (size_t)o->left : n, closed);
        if (k <= 0) { snprintf(err, errn, k < 0 && !(closed && __atomic_load_n(closed, __ATOMIC_RELAXED)) && m_ms() >= c->deadline ? "timed out" : "the connection ended %lld bytes before the end of the answer", (long long)o->left); return -1; }
        o->left -= k;
        return k;
    case 2:
        for (;;) {
            h_buf line = {0};
            if (o->chunk == 1) {
                k = hc_get(c, p, (size_t)o->left < n ? (size_t)o->left : n, closed);
                if (k <= 0) { snprintf(err, errn, k < 0 && m_ms() >= c->deadline ? "timed out" : "the connection ended in a chunk of the answer"); return -1; }
                if ((o->left -= k) == 0) o->chunk = 2;
                return k;
            }
            int ok = hc_line(c, &line, closed);
            if (ok && o->chunk == 2) { // the \r\n after a chunk
                ok = line.n == 0;
                o->chunk = 0;
                free(line.p);
                if (ok) continue;
            } else if (ok && o->chunk == 0) {
                char *e;
                long long size = line.p ? strtoll(line.p, &e, 16) : -1;
                ok = line.p && e != line.p && size >= 0;
                free(line.p);
                line = (h_buf){0};
                if (ok && size > 0) { o->left = size; o->chunk = 1; continue; }
                if (ok) { // the last chunk, then trailers up to an empty line
                    while ((ok = hc_line(c, &line, closed)) && line.n) {}
                    free(line.p);
                    if (ok) { o->chunk = 3; break; }
                }
            } else free(line.p);
            snprintf(err, errn, m_ms() >= c->deadline ? "timed out" : "a bad chunk in the answer");
            return -1;
        }
        break;
    case 3:
        k = hc_get(c, p, n, closed);
        if (k < 0) { snprintf(err, errn, closed && __atomic_load_n(closed, __ATOMIC_RELAXED) ? "the stream was closed" : m_ms() >= c->deadline ? "timed out" : "the connection failed"); return -1; }
        if (k > 0) return k;
        break;
    default:
        break;
    }
    o->ended = 1;
    return 0;
}
// Bytes of the body, unpacked: >0, 0 at its end, -1 on an error (err)
#define HC_RAW (64 * 1024)
static int64_t hc_body(hc_own *o, char *p, size_t n, volatile int *closed, char *err, size_t errn) {
    if (!o->inf) return hc_body_raw(o, p, n, closed, err, errn);
    if (!o->raw && !(o->raw = malloc(HC_RAW))) { snprintf(err, errn, "out of memory"); return -1; }
    for (;;) {
        if (o->raw_at < o->raw_n || o->raw_end) {
            int64_t before = fdg_inflate_used(o->inf);
            int64_t w = fdg_inflate_step(o->inf, o->raw, (int64_t)o->raw_n, (int64_t)o->raw_at, (uint8_t *)p, (int64_t)n, o->raw_end);
            int64_t used = fdg_inflate_used(o->inf) - before;
            o->raw_at += (size_t)used;
            if (w > 0) return w;
            int st = fdg_inflate_status(o->inf);
            if (st > 2) { snprintf(err, errn, "the compressed answer is damaged: %s", fdg_inflate_what(st)); return -1; }
            if (o->raw_end) {
                if (st != 2) { snprintf(err, errn, "the compressed answer ended early"); return -1; }
                return 0;
            }
            if (o->raw_at < o->raw_n && !used) { snprintf(err, errn, "data after the end of the compressed answer"); return -1; }
        }
        if (o->raw_at == o->raw_n) o->raw_at = o->raw_n = 0;
        int64_t k = hc_body_raw(o, o->raw + o->raw_n, HC_RAW - o->raw_n, closed, err, errn);
        if (k < 0) return -1;
        if (k == 0) o->raw_end = 1;
        o->raw_n += (size_t)k;
    }
}

// host:port of u, without the port of the scheme unless `whole`
static void hc_host(h_buf *b, const hc_url *u, int whole) {
    int v6 = strchr(u->host, ':') != 0;
    if (v6) h_put(b, "[", 1);
    h_puts(b, u->host);
    if (v6) h_put(b, "]", 1);
    if (whole || strcmp(u->port, u->tls ? "443" : "80") != 0) { h_put(b, ":", 1); h_puts(b, u->port); }
}
static void hc_proxy_auth(h_buf *b, const hc_url *p) { h_puts(b, "Proxy-Authorization: Basic "); h_put(b, p->auth.p, p->auth.n); h_puts(b, "\r\n"); }
// Asks the proxy p at the other end of c for a tunnel to the host of u (CONNECT): 0 and err when it gives none
H_SMALL static int hc_tunnel(m_conn *c, const hc_url *u, const hc_url *p, volatile int *closed, char *err, size_t errn) {
    h_buf b = {0}, head = {0};
    hc_head h = {0};
    char why[160] = "the connection failed";
    int nothing;
    h_puts(&b, "CONNECT "); hc_host(&b, u, 1);
    h_puts(&b, " HTTP/1.1\r\nHost: "); hc_host(&b, u, 1);
    h_puts(&b, "\r\nUser-Agent: fledge-http/0.5\r\n");
    if (p->auth.n) hc_proxy_auth(&b, p);
    int ok = h_puts(&b, "\r\n") && m_write(c, b.p, b.n) && hc_read_head(c, &head, &h, closed, &nothing, why, sizeof why);
    if (ok && (h.status < 200 || h.status > 299)) {
        snprintf(why, sizeof why, "it gave no tunnel, status %d%s", h.status, h.status == 407 ? " (it wants user:password in its URL)" : "");
        ok = 0;
    }
    if (ok && c->at < c->n) { snprintf(why, sizeof why, "it sent data before the server could"); ok = 0; } // TLS would not see it
    if (ok) m_rest(c); // empty, as a new connection is
    else snprintf(err, errn, "the proxy %.80s:%s: %s", p->host, p->port, why);
    if (b.p) { memset(b.p, 0, b.n); free(b.p); }
    free(head.p); free(h.loc.p);
    return ok;
}

// The request line and header for one try; user's headers from the map hm, Authorization and Cookie left out when
// a redirect went to another host (libcurl does the same).
// via: the proxy that a request to http:// goes to, or 0; it gets the whole URL.
// *chunked: the program asked for Transfer-Encoding: chunked, so the body goes in a chunk, without Content-Length.
static int hc_request(h_buf *b, const char *method, const hc_url *u, const hc_url *via, void *hm, int64_t body_n, int other_host, int *chunked, char *err, size_t errn) {
    int has_host = 0, has_ua = 0, has_accept = 0, has_type = 0, has_len = 0, has_auth = 0, has_proxy_auth = 0;
    *chunked = 0;
    h_puts(b, method); h_put(b, " ", 1);
    if (via) { h_puts(b, "http://"); hc_host(b, u, 0); }
    h_put(b, u->path.p, u->path.n); h_puts(b, " HTTP/1.1\r\n");
    h_buf users = {0};
    void *k, *v;
    for (int64_t i = 0; hm && tn_module_map_entry(hm, i, &k, &v); i++) {
        const char *kp = h_data(k), *vp = h_data(v);
        size_t kn = (size_t)h_len(k), vn = (size_t)h_len(v);
        if (memchr(kp, '\r', kn) || memchr(kp, '\n', kn) || memchr(vp, '\r', vn) || memchr(vp, '\n', vn) || memchr(kp, ':', kn) || !kn ||
            memchr(kp, 0, kn) || memchr(vp, 0, vn)) {
            snprintf(err, errn, "a header with a line break, a zero byte, a colon in its name or no name: %.40s", kp);
            free(users.p);
            return 0;
        }
#define HC_IS(name) (kn == sizeof name - 1 && strncasecmp(kp, name, kn) == 0)
        if (other_host && (HC_IS("authorization") || HC_IS("cookie"))) continue;
        has_host |= HC_IS("host"); has_ua |= HC_IS("user-agent"); has_accept |= HC_IS("accept");
        has_type |= HC_IS("content-type"); has_len |= HC_IS("content-length"); has_auth |= HC_IS("authorization");
        has_proxy_auth |= HC_IS("proxy-authorization");
        if (HC_IS("transfer-encoding")) for (size_t j = 0; j + 7 <= vn; j++) if (strncasecmp(vp + j, "chunked", 7) == 0) *chunked = 1;
#undef HC_IS
        h_put(&users, kp, kn); h_put(&users, vn ? ": " : ":", vn ? 2 : 1); h_put(&users, vp, vn); h_put(&users, "\r\n", 2);
    }
    if (!has_host) {
        h_puts(b, "Host: ");
        hc_host(b, u, 0);
        h_puts(b, "\r\n");
    }
    if (!has_ua) h_puts(b, "User-Agent: fledge-http/0.5\r\n");
    if (!has_accept) h_puts(b, "Accept: */*\r\n");
    h_puts(b, "Accept-Encoding: gzip, deflate\r\n");
    if (u->auth.n && !has_auth && !other_host) { h_puts(b, "Authorization: Basic "); h_put(b, u->auth.p, u->auth.n); h_puts(b, "\r\n"); }
    if (via && via->auth.n && !has_proxy_auth) hc_proxy_auth(b, via);
    if (body_n && !has_type) h_puts(b, "Content-Type: application/octet-stream\r\n");
    if ((body_n || strcmp(method, "POST") == 0 || strcmp(method, "PUT") == 0 || strcmp(method, "PATCH") == 0) && !has_len && !*chunked) h_printf(b, "Content-Length: %lld\r\n", (long long)body_n);
    h_put(b, users.p, users.n);
    free(users.p);
    return h_puts(b, "\r\n");
}

// The Location of a redirect as a whole URL, from the URL it answered
static char *hc_resolve(const char *base, const char *loc) {
    h_buf b = {0};
    const char *s = loc;
    while (isalnum((unsigned char)*s) || *s == '+' || *s == '-' || *s == '.') s++;
    if (*s == ':' && s > loc) h_puts(&b, loc); // a scheme of its own
    else {
        const char *auth = strstr(base, "://");
        auth = auth ? auth + 3 : base;
        if (loc[0] == '/' && loc[1] == '/') { h_put(&b, base, (size_t)(auth - base - 2)); h_puts(&b, loc); }
        else {
            const char *path = auth + strcspn(auth, "/?#");
            h_put(&b, base, (size_t)(path - base));
            if (loc[0] == '/') h_puts(&b, loc);
            else {
                const char *end = path + strcspn(path, "?#"), *slash = end;
                while (slash > path && slash[-1] != '/') slash--;
                if (slash == path) h_put(&b, "/", 1);
                else h_put(&b, path, (size_t)(slash - path));
                if (loc[0] == '?') { h_put(&b, path, (size_t)(end - path)); }
                h_puts(&b, loc);
            }
        }
    }
    h_put(&b, "", 1);
    return b.p;
}

// Makes the request of c and reads the head of its answer, following redirects: o holds the connection and how the
// body comes. 0 and c->err on failure (c->denied: a redirect that was not allowed).
static int hc_exchange(h_call *c, void *r, hc_own *o, int stream, int ms) {
    void *hm = h_get(r, RQ_HEADERS);
    char *url = h_dup(h_get(r, RQ_URL)), *method = strdup(c->method);
    const char *body = c->body;
    int64_t body_n = c->body_n;
    int other_host = 0, ok = 0;
    char first_host[300] = "";
    int64_t deadline = m_ms() + ms;
    hc_url u = {0}, p = {0};
    h_buf req = {0};
    hc_head h = {0};
    o->ms = ms;
    for (int hops = 0; url && method; hops++) {
        if (!hc_parse(url, &u)) { snprintf(c->err, sizeof c->err, hc_scheme(url) < 0 ? "a redirect to a scheme other than http and https: %.100s" : "a bad URL: %.100s", url); break; }
        // Each redirect looks for its own proxy. Where only libcurl can go, it makes the request again from the start; one
        // that changes something is not sent twice.
        int proxy = hc_proxy(&u, &p);
        if (hops && (strcmp(c->method, "GET") == 0 || strcmp(c->method, "HEAD") == 0) && !hc_mine(url)) { c->relay = 1; break; }
        if (proxy < 0) { snprintf(c->err, sizeof c->err, "a redirect that needs a proxy other than http://: set FLEDGE_HTTP_LIBCURL=1 for %.100s", u.host); break; }
        const hc_url *via = proxy && !u.tls ? &p : 0;
        char key[sizeof ((m_conn *)0)->key];
        snprintf(key, sizeof key, "%d %s %s", u.tls, u.host, u.port);
        if (!*first_host) snprintf(first_host, sizeof first_host, "%s %s", u.host, u.port);
        else if (strncmp(first_host, key + 2, sizeof first_host) != 0) other_host = 1;
        if (proxy) { size_t kn = strlen(key); snprintf(key + kn, sizeof key - kn, " %s %s", p.host, p.port); }
        req.n = 0;
        int chunked;
        if (!hc_request(&req, method, &u, via, hm, body_n, other_host, &chunked, c->err, sizeof c->err)) break;
        if (chunked) { // the body as one chunk, then the last one
            if (body_n) { h_printf(&req, "%llx\r\n", (long long)body_n); h_put(&req, body, (size_t)body_n); h_puts(&req, "\r\n"); }
            h_puts(&req, "0\r\n\r\n");
        }
        size_t hlen = req.n;
        int64_t send_n = chunked ? 0 : body_n;
        int tries = 0, nothing = 0;
        m_conn *k = 0;
        for (;;) { // a kept connection that turns out closed is tried once more with a new one
            k = tries ? 0 : hc_take(key);
            int kept = k != 0;
            if (!k) {
                int left = (int)(deadline - m_ms());
                if (left <= 0) { snprintf(c->err, sizeof c->err, "timed out"); break; }
                char port[8];
                snprintf(port, sizeof port, "%s", proxy ? p.port : u.port);
                char why[200];
                int fd = nc_dial(proxy ? p.host : u.host, port, left, why, sizeof why);
                if (fd < 0) { snprintf(c->err, sizeof c->err, "%s%s", proxy ? "the proxy: " : "", why); break; }
                if (!(k = calloc(1, sizeof *k))) { nc_close(fd); snprintf(c->err, sizeof c->err, "out of memory"); break; }
                k->fd = fd;
                snprintf(k->key, sizeof k->key, "%s", key);
                k->deadline = deadline;
                if (u.tls && proxy && !hc_tunnel(k, &u, &p, &c->closed, c->err, sizeof c->err)) { m_close(k, 0); k = 0; break; }
                if (u.tls && !m_tls(k, u.host, c->err, sizeof c->err)) { m_close(k, 0); k = 0; break; }
            }
            k->deadline = stream ? m_ms() + ms : deadline;
            // header and a small body in one write: two would wait for each other (delayed ACK)
            if (send_n && send_n <= 65536 && req.n == hlen) h_put(&req, body, (size_t)send_n);
            int sent = m_write(k, req.p, req.n) && (req.n > hlen || !send_n || m_write(k, body, (size_t)send_n));
            if (sent && hc_read_head(k, &c->head, &h, &c->closed, &nothing, c->err, sizeof c->err)) break;
            m_close(k, 0);
            k = 0;
            if (!kept || (sent && !nothing) || tries++) { if (!sent) snprintf(c->err, sizeof c->err, "the connection failed while sending the request"); break; }
        }
        if (!k) break;
        o->conn = k;
        o->keep = !h.close;
        o->ended = 0;
        o->chunk = 0;
        int none = strcmp(method, "HEAD") == 0 || h.status == 204 || h.status == 304 || (h.status >= 100 && h.status < 200);
        o->mode = none ? 0 : h.chunked ? 2 : h.has_length ? 1 : 3;
        o->left = h.length;
        if (o->mode == 3) o->keep = 0;
        if (o->mode == 0 || (o->mode == 1 && o->left == 0)) o->ended = 1;
        int redirect = (h.status == 301 || h.status == 302 || h.status == 303 || h.status == 307 || h.status == 308) && h.loc.n;
        if (!redirect) { ok = 1; c->status = h.status; break; }
        if (hops == 10) { snprintf(c->err, sizeof c->err, "more than 10 redirects"); break; }
        h_put(&h.loc, "", 1);
        char *to = hc_resolve(url, h.loc.p);
        if (!to) { snprintf(c->err, sizeof c->err, "out of memory"); break; }
        if (c->limited && !c->llm && !tn_cap_url_ok(to, h_port(to))) { free(c->denied); c->denied = to; snprintf(c->err, sizeof c->err, "a redirect that is not allowed"); break; }
        // the body of the redirect is read when it is small, so the connection can be used again
        if (o->mode == 1 && o->left > 65536) o->keep = 0;
        else {
            char sink[4096];
            int64_t got;
            int64_t most = 65536;
            while (most > 0 && (got = hc_body_raw(o, sink, sizeof sink, &c->closed, c->err, sizeof c->err)) > 0) most -= got;
            if (most <= 0) o->keep = 0;
            c->err[0] = 0;
        }
        hc_done(o);
        if (h.status == 303 ? strcmp(method, "HEAD") != 0 : (h.status == 301 || h.status == 302) && strcmp(method, "POST") == 0) {
            free(method);
            method = strdup("GET");
            body = 0;
            body_n = 0;
        }
        free(url);
        url = to;
        hc_url_free(&u);
    }
    if (ok && !o->ended && h.enc) {
        o->inf = fdg_inflate_new(h.enc == 1 ? 2 : 3, 0);
        if (!o->inf) { snprintf(c->err, sizeof c->err, "out of memory"); ok = 0; }
    }
    if (!ok) hc_done(o);
    if (!url || !method) snprintf(c->err, sizeof c->err, "out of memory");
    free(url); free(method); free(req.p); free(h.loc.p);
    hc_url_free(&u);
    hc_url_free(&p);
    return ok;
}

// room for n more bytes at the end of b
static int hc_room(h_buf *b, size_t n) {
    if (b->cap - b->n >= n) return 1;
    size_t c = b->cap ? b->cap : 1024;
    while (c - b->n < n) c *= 2;
    char *q = realloc(b->p, c);
    if (!q) return 0;
    b->p = q;
    b->cap = c;
    return 1;
}
// The request of c as the module's (body, method in upper case, capability check), without libcurl
static int hc_prepare(h_call *c, void *r) {
    c->url = h_dup(h_get(r, RQ_URL));
    c->method = h_dup(h_get(r, RQ_METHOD));
    void *body = h_get(r, RQ_BODY);
    c->body_n = h_len(body);
    c->body = malloc((size_t)c->body_n + 1);
    if (!c->url || !c->method || !c->body) { snprintf(c->err, sizeof c->err, "out of memory"); return 0; }
    memcpy(c->body, h_data(body), (size_t)c->body_n);
    for (char *m = c->method; *m; m++) *m = (char)toupper((unsigned char)*m);
    c->limited = tn_caps_limited();
    if (c->limited && !c->llm) tn_cap_url(c->url, h_port(c->url));
    return 1;
}
static int hc_ms(void *r) {
    double t;
    memcpy(&t, (char *)r + RQ_TIMEOUT, 8);
    long ms = t > 0 ? (long)(t * 1000) : 30000;
    return ms < 1 ? 1 : ms > 2000000000 ? 2000000000 : (int)ms;
}

// 0: libcurl has to make the request (h_call.relay)
static void *hc_send(void *r, int llm) {
    h_call c = {0};
    hc_own o = {0};
    c.llm = llm;
    void *out = 0;
    nc_quiet q;
    nc_quiet_on(&q);
    if (hc_prepare(&c, r) && hc_exchange(&c, r, &o, 0, hc_ms(r))) {
        void *body = 0;
        int64_t got = 0;
        if (o.mode == 1 && !o.inf && o.left < ((int64_t)1 << 31)) {
            // the body goes straight into the text that http.send gives back
            char *t = tn_module_room_quiet(o.left);
            int64_t want = o.left;
            while (got < want) {
                int64_t k = hc_body(&o, t + got, (size_t)(want - got), &c.closed, c.err, sizeof c.err);
                if (k <= 0) break;
                got += k;
            }
            o.ended = got == want;
            tn_module_room_end(t, got);
            body = got == want ? t - 4 : 0; // the text starts with its 32-bit length
        } else {
            for (;;) {
                if (c.data.cap - c.data.n < HC_RAW && !hc_room(&c.data, HC_RAW)) { snprintf(c.err, sizeof c.err, "out of memory"); got = -1; break; }
                int64_t k = hc_body(&o, c.data.p + c.data.n, c.data.cap - c.data.n, &c.closed, c.err, sizeof c.err);
                if (k < 0) { got = -1; break; }
                if (k == 0) break;
                if (c.data.n + (size_t)k > ((size_t)1 << 31) - 1) { snprintf(c.err, sizeof c.err, "the answer is over 2 GB"); got = -1; break; }
                c.data.n += (size_t)k;
            }
            if (got == 0) body = h_text(c.data.p ? c.data.p : "", c.data.n);
        }
        if (body) out = h_response(c.status, h_header_map(&c.head), body, "");
    }
    hc_done(&o);
    nc_quiet_off(&q);
    h_check_denied(&c);
    if (!out && !c.relay) out = h_failed(c.err);
    h_call_free(&c);
    return out;
}

// http.open: the request and the head of its answer; the body comes with hc_pump
static int hc_open(h_call *c, void *r) {
    if (!(c->own = calloc(1, sizeof *c->own))) { snprintf(c->err, sizeof c->err, "out of memory"); return 0; }
    nc_quiet q;
    nc_quiet_on(&q);
    int ok = hc_prepare(c, r) && hc_exchange(c, r, c->own, 1, hc_ms(r));
    nc_quiet_off(&q);
    return ok;
}
// Reads the body of a stream until there is some, or it ended: 0 when it ended. A part is what came at once, up to
// H_PART bytes.
static int hc_pump(h_call *c) {
    hc_own *o = c->own;
    nc_quiet q;
    nc_quiet_on(&q);
    while (!c->done && c->data.n < H_PART && !__atomic_load_n(&c->closed, __ATOMIC_RELAXED)) {
        int more = o->conn && (o->conn->at < o->conn->n || (o->inf && o->raw_at < o->raw_n));
        if (c->data.n && !more) break;
        if (!o->conn || !hc_room(&c->data, HC_RAW)) {
            if (o->conn) { snprintf(c->err, sizeof c->err, "out of memory"); c->result = 1; }
            c->done = 1;
            break;
        }
        o->conn->deadline = m_ms() + o->ms; // the timeout of a stream is for silence
        size_t room = c->data.cap - c->data.n;
        if (room > H_PART) room = H_PART;
        int64_t k = hc_body(o, c->data.p + c->data.n, room, &c->closed, c->err, sizeof c->err);
        if (k > 0) { c->data.n += (size_t)k; continue; }
        if (k < 0 && !__atomic_load_n(&c->closed, __ATOMIC_RELAXED)) c->result = 1;
        c->done = 1;
        hc_done(o);
    }
    nc_quiet_off(&q);
    return c->data.n > 0;
}
static void hc_end(h_call *c) {
    if (!c->own) return;
    nc_quiet q;
    nc_quiet_on(&q);
    hc_done(c->own);
    nc_quiet_off(&q);
    free(c->own);
    c->own = 0;
}

// ================================ server ================================
#define H_MAX_HEAD (64 << 10)  // request line and headers
#define H_MAX_HEADS 100        // header lines
#define H_OUT_MAX (1 << 20)    // answers waiting to be sent: above this, no more requests are read
#define H_SWEEP_MS 1000
#define H_SPARE 32             // empty buffers that one thread keeps
#define H_LATE_MAX 256         // connections of one thread that got their last answer and still send (lingering)

// A Fledge function value (spec/functions.md): a closure whose first word is the code, which takes the closure
// and then the arguments. Here fn(Request) -> Response.
typedef void *h_handler;
#define H_CALL(f, r) ((void *(*)(void *, void *)) * (void **)(f))((f), (r))
enum { HC_IDLE, HC_HEAD, HC_BODY }; // what a connection waits for
typedef struct h_worker h_worker;
typedef struct h_conn {
    h_worker *w;
    int busy;               // a request of it runs, in a coroutine that may sleep: nobody else touches it
    int held;               // something came meanwhile, or no coroutine was free: not watched until it is served again
    int later;              // no coroutine was free
    int unlisted;           // held as h_watch saw it last: then it is not in epoll
    int fd, closing, lingering, eof, paused, want_write, tls_write, watched_write, watched_read; // eof: no TLS close_notify
    int phase, continued;   // phase: HC_*; continued: 100 Continue was sent for this request
    int64_t since, seen;    // ms: when the phase began; when bytes last came or went
    size_t scan;            // bytes of the request in c->in already searched for the end of the head
    size_t need;            // bytes the request needs before it is worth parsing again (Content-Length)
    size_t ck_r, ck_w;      // chunked body: bytes checked (at the start of a chunk line) and the length so far
    SSL *ssl;
    h_buf in, out;
    size_t out_at;
    struct h_conn *prev, *next; // next also in h_worker.dead
    struct h_conn *late_prev, *late_next; // while lingering
} h_conn;
typedef struct h_server h_server;
struct h_worker {
    h_server *srv;
    nc_thread t;
    int q;          // kqueue or epoll
#ifdef _WIN32
    struct pollfd *pf; // what WSAPoll waits for: the listening socket, the wake-up and the connections
    void **who;        // and for whom
    size_t pf_cap;
    int nudge[2];      // ends the wait of the loop from another thread (h_nudge)
#elif defined(__APPLE__)
    struct kevent chg[32]; // what coroutines wait for: told to kqueue with the next wait
    int nchg;
#else
    int nudge;         // eventfd
#endif
    int stopping, later; // later: how many connections have h_conn.later
    h_conn *dead;   // closed in this turn of the loop, freed at its end: events of it may still come
    h_conn *conns;  // all open connections of this thread
    h_conn *late, *late_last; // the lingering ones, the oldest first
    int late_n;
    h_buf spare[2][H_SPARE]; // empty buffers for h_conn.in [0] and .out [1] of any connection
    int nspare[2];
    char date[64];  // Date header, made once a second
    time_t date_at;
    int64_t now;    // ms, once per turn of the loop
};
struct h_server {
    int fd, port, threads, wake[2];
    int stop; // read and written with __atomic
    h_handler handler;
    h_worker *w;
    size_t max_body;
    int64_t head_ms, body_ms, idle_ms;
    SSL_CTX *tls;
};
#define H_SERVERS 64
static h_server *h_servers[H_SERVERS];
static pthread_mutex_t h_servers_lock = PTHREAD_MUTEX_INITIALIZER;

int64_t tn_monotonic(void); // the clock of the runtime, in nanoseconds
static int64_t h_ms(void) { return tn_monotonic() / 1000000; }
static void h_server_defaults(h_server *s) {
    s->max_body = 64 << 20;
    s->head_ms = 10000; s->body_ms = 30000; s->idle_ms = 60000;
}
static void h_conn_init(h_conn *c) { c->fd = -1; c->watched_read = 1; }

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
    nc_gmtime(now, &g);
    strftime(w->date, sizeof w->date, "%a, %d %b %Y %H:%M:%S GMT", &g);
    w->date_at = now;
}

// What one parsed request needs for the handler.
typedef struct {
    const char *method, *target, *body, *host;
    size_t method_n, target_n, body_n, host_n;
    const char *heads[H_MAX_HEADS][2];
    size_t head_n[H_MAX_HEADS][2];
    int nheads, close, http10, absolute, slash; // slash: "/" goes before the target
    h_handler handler;
    void *answer;     // the Response
    void *heads_map;  // the headers of the Request, freed after the answer
} h_req;

static int h_ieq(const char *a, size_t n, const char *b) { return strlen(b) == n && strncasecmp(a, b, n) == 0; }
static void h_call_handler(void *u) {
    h_req *q = u;
    void *r = tn_module_struct(RQ_SIZE);
    h_set(r, RQ_METHOD, h_text(q->method, q->method_n));
    const char *qm = memchr(q->target, '?', q->target_n);
    if (q->slash) {
        h_buf u = {0};
        h_put(&u, "/", 1);
        h_put(&u, q->target, q->target_n);
        h_set(r, RQ_URL, h_text(u.p, u.n));
        h_set(r, RQ_PATH, h_text("/", 1));
        free(u.p);
    } else {
        h_set(r, RQ_URL, h_text(q->target, q->target_n));
        h_set(r, RQ_PATH, h_text(q->target, qm ? (size_t)(qm - q->target) : q->target_n));
    }
    void *m = tn_module_map();
    char done[H_MAX_HEADS] = {0};
    int has_host = 0;
    for (int i = 0; i < q->nheads; i++) {
        if (done[i]) continue;
        char low[256];
        size_t kn = q->head_n[i][0] < sizeof low ? q->head_n[i][0] : sizeof low - 1;
        for (size_t j = 0; j < kn; j++) low[j] = (char)tolower((unsigned char)q->heads[i][0][j]);
        const char *v = q->heads[i][1];
        size_t vn = q->head_n[i][1];
        if (q->absolute && h_ieq(low, kn, "host")) { v = q->host; vn = q->host_n; has_host = 1; } // RFC 9112 3.2.2: the URL's host wins
        // a name that comes again: the values joined with ", " ("; " for cookie), as RFC 9110 5.3 allows
        h_buf joined = {0};
        for (int j = i + 1; j < q->nheads; j++) {
            if (q->head_n[j][0] != q->head_n[i][0] || strncasecmp(q->heads[j][0], q->heads[i][0], q->head_n[i][0]) != 0) continue;
            if (!joined.n) h_put(&joined, v, vn);
            if (h_ieq(low, kn, "cookie")) h_put(&joined, "; ", 2); else h_put(&joined, ", ", 2);
            h_put(&joined, q->heads[j][1], q->head_n[j][1]);
            done[j] = 1;
        }
        tn_module_map_set(m, h_text(low, kn), joined.n ? h_text(joined.p, joined.n) : h_text(v, vn));
        free(joined.p);
    }
    if (q->absolute && !has_host) tn_module_map_set(m, h_text("host", 4), h_text(q->host, q->host_n));
    h_set(r, RQ_HEADERS, m);
    h_set(r, RQ_BODY, h_text(q->body, q->body_n));
    q->heads_map = m;
    q->answer = H_CALL(q->handler, r);
}

// A connection has buffers only while something is in them: one that waits for its next request leaves them to the
// others of its thread (1024 open connections kept 16 MB). Those over 32 KB stay with it, for the next large body.
static void h_take(h_worker *w, h_buf *b, int out) {
    if (!b->p && w->nspare[out]) *b = w->spare[out][--w->nspare[out]];
}
static void h_leave(h_worker *w, h_buf *b, int out) {
    if (!b->p || b->n || (b->cap > 32768 && b->cap <= (1 << 20))) return;
    if (b->cap <= 32768 && w->nspare[out] < H_SPARE) w->spare[out][w->nspare[out]++] = *b;
    else free(b->p);
    *b = (h_buf){0};
}

static void h_simple(h_conn *c, h_worker *w, int status, const char *msg, int close) {
    h_date(w);
    h_take(w, &c->out, 1);
    h_printf(&c->out, "HTTP/1.1 %d %s\r\nDate: %s\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: %zu\r\n%s\r\n",
             status, h_reason(status), w->date, strlen(msg), close ? "Connection: close\r\n" : "");
    h_puts(&c->out, msg);
    if (close) c->closing = 1;
}

// tchar of RFC 9110 5.6.2: the characters of a header name or a method
static const unsigned char h_tchar[256] = {
    ['!'] = 1, ['#'] = 1, ['$'] = 1, ['%'] = 1, ['&'] = 1, ['\''] = 1, ['*'] = 1, ['+'] = 1, ['-'] = 1, ['.'] = 1, ['^'] = 1, ['_'] = 1,
    ['`'] = 1, ['|'] = 1, ['~'] = 1,
    ['0'] = 1, ['1'] = 1, ['2'] = 1, ['3'] = 1, ['4'] = 1, ['5'] = 1, ['6'] = 1, ['7'] = 1, ['8'] = 1, ['9'] = 1,
    ['a'] = 1, ['b'] = 1, ['c'] = 1, ['d'] = 1, ['e'] = 1, ['f'] = 1, ['g'] = 1, ['h'] = 1, ['i'] = 1, ['j'] = 1, ['k'] = 1, ['l'] = 1, ['m'] = 1,
    ['n'] = 1, ['o'] = 1, ['p'] = 1, ['q'] = 1, ['r'] = 1, ['s'] = 1, ['t'] = 1, ['u'] = 1, ['v'] = 1, ['w'] = 1, ['x'] = 1, ['y'] = 1, ['z'] = 1,
    ['A'] = 1, ['B'] = 1, ['C'] = 1, ['D'] = 1, ['E'] = 1, ['F'] = 1, ['G'] = 1, ['H'] = 1, ['I'] = 1, ['J'] = 1, ['K'] = 1, ['L'] = 1, ['M'] = 1,
    ['N'] = 1, ['O'] = 1, ['P'] = 1, ['Q'] = 1, ['R'] = 1, ['S'] = 1, ['T'] = 1, ['U'] = 1, ['V'] = 1, ['W'] = 1, ['X'] = 1, ['Y'] = 1, ['Z'] = 1,
};
static int h_token(const char *s, size_t n) {
    if (!n) return 0;
    for (size_t i = 0; i < n; i++) if (!h_tchar[(unsigned char)s[i]]) return 0;
    return 1;
}
// a field value: no control characters but tab (so no CR, LF or NUL: RFC 9110 5.5)
static int h_field_value(const char *s, size_t n) {
    for (size_t i = 0; i < n; i++) {
        unsigned char ch = (unsigned char)s[i];
        if ((ch < 0x20 && ch != '\t') || ch == 0x7f) return 0;
    }
    return 1;
}
// the characters of a host and port (RFC 3986 reg-name, IP literals, port)
static int h_host_ok(const char *s, size_t n) {
    for (size_t i = 0; i < n; i++) {
        unsigned char ch = (unsigned char)s[i];
        if (!(isalnum(ch) || strchr("-._~!$&'()*+,;=:[]%", ch)) || !ch) return 0;
    }
    return 1;
}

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
    h_take(w, &c->out, 1);
    h_printf(&c->out, "HTTP/1.1 %d %s\r\nDate: %s\r\n", status, h_reason(status), w->date);
    int has_type = 0;
    for (int64_t i = 0; tn_module_map_entry(hm, i, &k, &v); i++) {
        size_t kn = (size_t)h_len(k);
        const char *kd = h_data(k);
        if (h_ieq(kd, kn, "content-length") || h_ieq(kd, kn, "transfer-encoding") || h_ieq(kd, kn, "connection") || h_ieq(kd, kn, "date"))
            continue; // the server sets these
        if (h_ieq(kd, kn, "content-type")) has_type = 1;
        // a name of tchar and a value without CR, LF or NUL: else a value could start a header or an answer of its own
        if (!h_token(kd, kn) || !h_field_value(h_data(v), (size_t)h_len(v))) continue;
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

// Checks a chunked body in b[0..n) from st->ck_r on, and keeps how far it got, so that each byte is looked at
// once however the body comes. move: decodes it in place, from the start (only when all of it is there).
// The length of the body; -1 when more is needed; -2 when it is wrong; -3 when it is too large. Every limit is on
// what came so far, so the answer is the same however the bytes are cut (tests/pieces.sh).
#define H_CHUNK_LINE 4096      // a chunk's size and extensions, without CRLF
static long h_chunks(char *b, size_t n, size_t *ck_r, size_t *ck_w, size_t max, int move) {
    size_t r = *ck_r, w = *ck_w;
    for (;;) {
        // chunk-size [chunk-ext] CRLF; chunk-ext = *( BWS ";" ext ), any visible text, no CR, LF or NUL
        size_t s = r, size = 0;
        while (r < n && isxdigit((unsigned char)b[r])) {
            if (r - s >= 16) return -2;
            size = size * 16 + (size_t)(isdigit((unsigned char)b[r]) ? b[r] - '0' : (tolower((unsigned char)b[r]) - 'a' + 10));
            r++;
        }
        if (r >= n) return -1;
        if (r == s) return -2;
        size_t e = r;
        while (e < n && (b[e] == ' ' || b[e] == '\t')) if (e++ - s >= H_CHUNK_LINE) return -2;
        if (e < n && b[e] == ';') {
            while (e < n && b[e] != '\r') {
                unsigned char ch = (unsigned char)b[e];
                if ((ch < 0x20 && ch != '\t') || ch == 0x7f) return -2;
                if (e - s >= H_CHUNK_LINE) return -2;
                e++;
            }
        }
        if (e + 1 >= n) return -1;
        if (b[e] != '\r' || b[e + 1] != '\n') return -2;
        r = e + 2;
        if (size == 0) { // trailer fields, then an empty line; checked like headers, then dropped
            for (size_t t0 = r;;) {
                size_t le = r;
                while (le < n && b[le] != '\n') le++;
                if (le - t0 > H_MAX_HEAD) return -3;
                if (le >= n) return -1;
                if (le == r || b[le - 1] != '\r') return -2;
                if (le == r + 1) { *ck_r = le + 1; *ck_w = w; return (long)w; }
                const char *colon = memchr(b + r, ':', le - 1 - r);
                if (!colon || !h_token(b + r, (size_t)(colon - (b + r))) || !h_field_value(colon + 1, (size_t)(b + le - 1 - colon - 1))) return -2;
                r = le + 1;
            }
        }
        if (size > max || w + size > max) return -3;
        if (n - r < size + 2) return -1;
        if (b[r + size] != '\r' || b[r + size + 1] != '\n') return -2;
        if (move) memmove(b + w, b + r, size);
        w += size;
        r += size + 2;
        if (!move) { *ck_r = r; *ck_w = w; }
    }
}

// Handles the complete requests in c->in; leaves the rest for later.
static void h_requests(h_conn *c, h_worker *w) {
    h_server *srv = w->srv;
    size_t at = 0;
    while (!c->closing && at < c->in.n) {
        if (c->out.n - c->out_at > H_OUT_MAX) break; // the client does not read its answers: wait until it does
        char *p = c->in.p + at;
        size_t n = c->in.n - at;
        if (c->need > n) break; // a body still on its way
        // empty lines before a request are allowed (RFC 9112 2.2)
        size_t k = 0;
        while (k + 1 < n && p[k] == '\r' && p[k + 1] == '\n') k += 2;
        if (k) { at += k; c->scan = c->scan > k ? c->scan - k : 0; continue; }
        // the end of the head: CRLF CRLF; a bare LF or CR is an error below
        char *end = 0;
        for (size_t i = c->scan > 4 ? c->scan - 4 : 0; i + 3 < n;) {
            char *lf = memchr(p + i + 3, '\n', n - i - 3);
            if (!lf) break;
            i = (size_t)(lf - p) - 3;
            if (p[i] == '\r' && p[i + 1] == '\n' && p[i + 2] == '\r') { end = lf + 1; break; }
            i++;
        }
        if (!end) {
            c->scan = n;
            if (n > H_MAX_HEAD) h_simple(c, w, 431, "Request Header Fields Too Large\n", 1);
            else if (c->phase != HC_HEAD) { c->phase = HC_HEAD; c->since = w->now; }
            break;
        }
        size_t head = (size_t)(end - p);
        if (head > H_MAX_HEAD) { h_simple(c, w, 431, "Request Header Fields Too Large\n", 1); break; }
        h_req q = { .handler = srv->handler };
        // request line: method SP request-target SP HTTP/1.x CRLF, nothing else (RFC 9112 3)
        char *lf = memchr(p, '\n', head);
        if (lf == p) { h_simple(c, w, 400, "Bad Request\n", 1); break; }
        char *eol = lf - 1;
        char *sp1 = memchr(p, ' ', (size_t)(eol - p));
        char *sp2 = sp1 ? memchr(sp1 + 1, ' ', (size_t)(eol - sp1 - 1)) : 0;
        if (*eol != '\r' || !sp1 || !sp2 || !h_token(p, (size_t)(sp1 - p)) || sp2 == sp1 + 1 || eol - sp2 != 9 || memcmp(sp2 + 1, "HTTP/", 5) != 0 ||
            !isdigit((unsigned char)sp2[6]) || sp2[7] != '.' || !isdigit((unsigned char)sp2[8])) {
            h_simple(c, w, 400, "Bad Request\n", 1);
            break;
        }
        if (sp2[6] != '1') { h_simple(c, w, 505, "HTTP Version Not Supported\n", 1); break; }
        q.method = p; q.method_n = (size_t)(sp1 - p);
        q.target = sp1 + 1; q.target_n = (size_t)(sp2 - sp1 - 1);
        q.http10 = sp2[8] == '0'; // a higher minor version is 1.1 (RFC 9110 2.5)
        q.close = q.http10;
        int bad = 0;
        for (size_t i = 0; i < q.target_n; i++) if ((unsigned char)q.target[i] <= 0x20 || (unsigned char)q.target[i] >= 0x7f) bad = 1;
        // the forms of the target (RFC 9112 3.2): /path, an absolute URL, * for OPTIONS
        if (bad) {}
        else if (q.target[0] == '/') {}
        else if (q.target_n == 1 && q.target[0] == '*' && h_ieq(q.method, q.method_n, "OPTIONS")) {}
        else if ((q.target_n > 7 && strncasecmp(q.target, "http://", 7) == 0) || (q.target_n > 8 && strncasecmp(q.target, "https://", 8) == 0)) {
            const char *a = q.target + (q.target[4] == ':' ? 7 : 8), *te = q.target + q.target_n, *pe = a;
            while (pe < te && *pe != '/' && *pe != '?') pe++;
            if (pe == a || memchr(a, '@', (size_t)(pe - a)) || !h_host_ok(a, (size_t)(pe - a))) bad = 1;
            q.absolute = 1; q.host = a; q.host_n = (size_t)(pe - a);
            // the handler sees /path?query, as for any other request; "?q" alone becomes "/?q"
            q.target = pe; q.target_n = (size_t)(te - pe);
            q.slash = pe == te || *pe == '?';
        } else if (h_ieq(q.method, q.method_n, "CONNECT")) {
            h_simple(c, w, 501, "Not Implemented: CONNECT\n", 1);
            break;
        } else bad = 1;
        if (bad) { h_simple(c, w, 400, "Bad Request: target\n", 1); break; }
        size_t length = 0;
        int has_length = 0, chunked = 0, te = 0, expect = 0, hosts = 0, status = 0;
        for (char *l = eol + 2; l < end - 2 && !status;) {
            char *le = memchr(l, '\n', (size_t)(end - l)) - 1;
            if (*le != '\r') { status = 400; break; } // a bare LF
            if (*l == ' ' || *l == '\t') { status = 400; break; } // obs-fold (RFC 9112 5.2)
            char *colon = memchr(l, ':', (size_t)(le - l));
            if (!colon || !h_token(l, (size_t)(colon - l))) { status = 400; break; } // no space before the colon either
            const char *v = colon + 1, *ve = le;
            while (v < ve && (*v == ' ' || *v == '\t')) v++;
            while (ve > v && (ve[-1] == ' ' || ve[-1] == '\t')) ve--;
            size_t kn = (size_t)(colon - l), vn = (size_t)(ve - v);
            if (!h_field_value(v, vn)) { status = 400; break; }
            if (h_ieq(l, kn, "content-length")) {
                // 1*DIGIT; the same value again is allowed, another one is not (RFC 9112 6.3)
                size_t x = 0;
                if (!vn) status = 400;
                for (size_t i = 0; i < vn && !status; i++) {
                    if (!isdigit((unsigned char)v[i])) status = 400;
                    else if (x > ((size_t)1 << 50)) status = 413;
                    else x = x * 10 + (size_t)(v[i] - '0');
                }
                if (!status && has_length && x != length) status = 400;
                length = x; has_length = 1;
            } else if (h_ieq(l, kn, "transfer-encoding")) {
                // only "chunked", once, last (RFC 9112 6.1); another coding is 501
                for (size_t i = 0; i < vn && !status;) {
                    while (i < vn && (v[i] == ' ' || v[i] == '\t' || v[i] == ',')) i++;
                    size_t s = i;
                    while (i < vn && v[i] != ',') i++;
                    size_t e = i;
                    while (e > s && (v[e - 1] == ' ' || v[e - 1] == '\t')) e--;
                    if (e == s) continue;
                    te++;
                    if (h_ieq(v + s, e - s, "chunked")) { if (chunked) status = 400; chunked = te; }
                    else status = h_token(v + s, e - s) ? 501 : 400;
                }
                if (!status && !vn) status = 400;
            } else if (h_ieq(l, kn, "host")) {
                hosts++;
                if (!h_host_ok(v, vn)) status = 400;
                if (!q.absolute) { q.host = v; q.host_n = vn; }
            } else if (h_ieq(l, kn, "connection")) {
                if (h_has_token(v, vn, "close")) q.close = 1;
                else if (h_has_token(v, vn, "keep-alive")) q.close = 0;
            } else if (h_ieq(l, kn, "expect")) {
                if (h_ieq(v, vn, "100-continue")) expect = 1;
            }
            if (q.nheads == H_MAX_HEADS) { status = 431; break; }
            q.heads[q.nheads][0] = l; q.head_n[q.nheads][0] = kn;
            q.heads[q.nheads][1] = v; q.head_n[q.nheads][1] = vn;
            q.nheads++;
            l = le + 2;
        }
        // RFC 9112: one Host in HTTP/1.1 (3.2); chunked must be the last coding (6.1); Content-Length with
        // Transfer-Encoding (6.1), or Transfer-Encoding in HTTP/1.0 (6.1), is framing that cannot be trusted
        if (!status && (hosts > 1 || (hosts == 0 && !q.http10))) status = 400;
        if (!status && te && (chunked != te || has_length || q.http10)) status = 400;
        if (!status && length > srv->max_body) status = 413;
        if (status) {
            h_simple(c, w, status, status == 431 ? "Request Header Fields Too Large\n" : status == 413 ? "Content Too Large\n" :
                     status == 501 ? "Not Implemented: only chunked transfer encoding\n" : "Bad Request\n", 1);
            break;
        }
        if (c->phase != HC_BODY) { c->phase = HC_BODY; c->since = w->now; }
        c->scan = head; // the head is whole; it is parsed again when more of the body comes, but not searched
        int wait_continue = expect && !q.http10 && !c->continued;
        size_t used;
        if (chunked) {
            size_t r = c->ck_r, wn = c->ck_w;
            long body = h_chunks(end, n - head, &r, &wn, srv->max_body, 0);
            c->ck_r = r; c->ck_w = wn;
            if (body == -2) { h_simple(c, w, 400, "Bad Request: chunked body\n", 1); break; }
            // the bytes on the wire have a limit too: those that came so far, or all of the body's
            if (body == -3 || (body != -2 && (body == -1 ? n - head : c->ck_r) > srv->max_body * 2 + H_MAX_HEAD)) { h_simple(c, w, 413, "Content Too Large\n", 1); break; }
            if (body == -1) {
                if (wait_continue && n == head) { h_puts(&c->out, "HTTP/1.1 100 Continue\r\n\r\n"); c->continued = 1; }
                break;
            }
            size_t r0 = 0, w0 = 0;
            h_chunks(end, n - head, &r0, &w0, srv->max_body, 1);
            used = head + c->ck_r;
            q.body = end; q.body_n = (size_t)body;
        } else {
            if (n - head < length) {
                if (wait_continue && n == head) { h_puts(&c->out, "HTTP/1.1 100 Continue\r\n\r\n"); c->continued = 1; }
                c->need = head + length;
                break;
            }
            used = head + length;
            q.body = end; q.body_n = length;
        }
        c->scan = c->need = c->ck_r = c->ck_w = 0;
        c->continued = 0;
        c->phase = HC_IDLE;
        h_answer(c, w, &q);
        at += used;
    }
    if (at) {
        memmove(c->in.p, c->in.p + at, c->in.n - at);
        c->in.n -= at;
    }
    if (at && c->in.n == 0 && c->phase != HC_IDLE) { c->phase = HC_IDLE; c->scan = c->need = c->ck_r = c->ck_w = 0; }
}

// The connection was closed by the client: what is complete was answered, the rest is dropped.
static void h_eof(h_conn *c, h_worker *w) { (void)w; c->closing = 1; }

static int h_nonblock(int fd) { return nc_nonblock(fd); }
// Tells kqueue or epoll what c waits for (on Windows the loop reads watched_* before each WSAPoll): reading unless paused, writing while answers wait.
static void h_watch(h_worker *w, h_conn *c, int add) {
    int rd = !c->held && ((!c->paused && !c->closing) || c->lingering), wr = !c->held && (c->want_write || c->tls_write);
    if (!add && rd == c->watched_read && wr == c->watched_write && c->held == c->unlisted) return;
#ifdef __APPLE__
    struct kevent ev[2];
    int n = 0;
    if (add || rd != c->watched_read) EV_SET(&ev[n++], c->fd, EVFILT_READ, EV_ADD | (rd ? EV_ENABLE : EV_DISABLE), 0, 0, c);
    if (add || wr != c->watched_write) EV_SET(&ev[n++], c->fd, EVFILT_WRITE, EV_ADD | (wr ? EV_ENABLE : EV_DISABLE), 0, 0, c);
    kevent(w->q, ev, n, 0, 0, 0);
#elif defined(_WIN32)
    (void)w;
#else
    struct epoll_event ev = { .events = (rd ? EPOLLIN | EPOLLRDHUP : 0) | (wr ? EPOLLOUT : 0), .data.ptr = c };
    // epoll tells the end of a connection also without EPOLLIN, so one that is held is taken out
    epoll_ctl(w->q, c->held ? EPOLL_CTL_DEL : add || c->unlisted ? EPOLL_CTL_ADD : EPOLL_CTL_MOD, c->fd, &ev);
#endif
    c->unlisted = c->held;
    c->watched_read = rd; c->watched_write = wr;
}
static void h_conn_free(h_conn *c) {
    h_tls_free(c->ssl, !c->eof);
    if (c->fd >= 0) nc_close(c->fd); // also takes it out of kqueue and epoll
    free(c->in.p);
    free(c->out.p);
    free(c);
}
static void h_close(h_worker *w, h_conn *c) {
    if (c->prev) c->prev->next = c->next; else w->conns = c->next;
    if (c->next) c->next->prev = c->prev;
    if (c->lingering) {
        if (c->late_prev) c->late_prev->late_next = c->late_next; else w->late = c->late_next;
        if (c->late_next) c->late_next->late_prev = c->late_prev; else w->late_last = c->late_prev;
        w->late_n--;
    }
    if (c->later) w->later--;
    c->w = 0;
    c->next = w->dead;
    w->dead = c;
}
static void h_bury(h_worker *w) {
    for (h_conn *c = w->dead, *n; c; c = n) { n = c->next; h_conn_free(c); }
    w->dead = 0;
}
// Writes what is waiting. 0 when the connection is to be closed.
static int h_flush(h_worker *w, h_conn *c) {
    while (c->out_at < c->out.n) {
        ssize_t k;
        if (c->ssl) {
            k = h_tls_write(c->ssl, c->out.p + c->out_at, c->out.n - c->out_at);
            if (k == -TLS_WANT_WRITE || k == -TLS_WANT_READ) { errno = EAGAIN; k = -1; }
            else if (k <= 0) return 0;
        } else k = nc_send(c->fd, c->out.p + c->out_at, c->out.n - c->out_at);
        if (k > 0) { c->out_at += (size_t)k; c->seen = w->now; continue; }
        if (k < 0 && errno == EINTR) continue;
        if (k < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            c->want_write = 1;
            h_watch(w, c, 0);
            return 1;
        }
        return 0;
    }
    c->out.n = c->out_at = 0;
    if (c->out.cap > (1 << 20)) { free(c->out.p); c->out.p = 0; c->out.cap = 0; }
    c->want_write = 0;
    c->paused = 0; // all answers are out: read again (else a big answer sent at once left reading off for good)
    if (c->closing && !c->eof && !c->lingering && c->fd >= 0) {
        // the answer is out: stop sending, but read on for a moment, since closing with unread bytes would send
        // a reset, which can make the client lose the answer (RFC 9112 9.6)
        if (c->ssl) tls.shutdown(c->ssl);
        shutdown(c->fd, SHUT_WR);
        free(c->in.p);
        c->in = (h_buf){0};
        free(c->out.p);
        c->out = (h_buf){0};
        c->lingering = 1;
        c->late_prev = w->late_last;
        if (w->late_last) w->late_last->late_next = c; else w->late = c;
        w->late_last = c;
        w->late_n++;
        c->since = c->seen = w->now;
        c->paused = 0;
    }
    h_watch(w, c, 0);
    return !c->closing || c->lingering;
}
// Reads what came, answers the complete requests, writes the answers. 0 when the connection is to be closed.
static int h_serve_conn(h_worker *w, h_conn *c) {
    h_server *s = w->srv;
    int eof = 0;
    c->tls_write = 0;
    h_take(w, &c->in, 0);
    while (!c->closing) {
        if (c->out.n - c->out_at > H_OUT_MAX) break; // answers pile up: read again once they are sent
        if (c->in.cap - c->in.n < 16384) {
            size_t cap = c->in.cap ? c->in.cap * 2 : 16384, most = s->max_body * 2 + H_MAX_HEAD * 4;
            if (cap > most) cap = most; // above every limit of h_requests, which answers first
            if (cap - c->in.n < 16384) return 0;
            char *p = realloc(c->in.p, cap);
            if (!p) return 0;
            c->in.p = p; c->in.cap = cap;
        }
        ssize_t k;
        if (c->ssl) {
            k = h_tls_read(c->ssl, c->in.p + c->in.n, c->in.cap - c->in.n);
            if (k == -TLS_WANT_READ) break;
            if (k == -TLS_WANT_WRITE) { c->tls_write = 1; break; } // the handshake waits to send
            if (k <= 0) { eof = 1; if (k < 0) c->eof = 1; break; }
        } else {
            k = nc_recv(c->fd, c->in.p + c->in.n, c->in.cap - c->in.n);
            if (k < 0 && errno == EINTR) continue;
            if (k < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) break;
            if (k <= 0) { eof = 1; break; } // closed by the client, or an error
        }
        c->in.n += (size_t)k;
        c->seen = w->now;
        if (!c->ssl && (size_t)k < 16384) break; // a short read: the socket is empty (TLS reads until WANT_READ)
        if (c->in.n - c->scan > 4 * 16384) h_requests(c, w); // a long stream of requests: answer as it comes
    }
    h_requests(c, w);
    if (eof) h_eof(c, w);
    c->paused = c->out.n - c->out_at > H_OUT_MAX;
    if (!h_flush(w, c)) return 0;
    h_leave(w, &c->in, 0);
    h_leave(w, &c->out, 1);
    return 1;
}
// Reads and drops until the client closes, or the time is up (h_sweep). A function of its own, never inlined: with its
// buffer in the frame of h_job, every handler that waits had two pages of stack more (macOS).
static __attribute__((noinline)) int h_drop(h_conn *c, h_worker *w) {
    char b[16384];
    // at most 256 KB at once, so that a fast client does not hold the thread; what is left wakes it again
    for (int i = 0; i < 16; i++) {
        ssize_t k = c->ssl ? h_tls_read(c->ssl, b, sizeof b) : nc_recv(c->fd, b, sizeof b);
        if (k > 0) { c->seen = w->now; continue; }
        if (c->ssl ? (k == -TLS_WANT_READ) : (k < 0 && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR))) return 1;
        c->eof = 1;
        return 0;
    }
    return 1;
}
// Something happened on c. 0 when it is to be closed.
static int h_event(h_worker *w, h_conn *c) {
    if (c->out_at < c->out.n) {
        if (!h_flush(w, c)) return 0;
        if (c->out_at < c->out.n && c->out.n - c->out_at > H_OUT_MAX) return 1; // still full: wait for the client
    }
    if (c->lingering) return h_drop(c, w);
    if (c->closing) return c->out_at < c->out.n; // an error answer that is still being sent
    c->paused = 0;
    return h_serve_conn(w, c);
}
// The work of one event, in a coroutine: a handler that waits lets the other connections go on.
static void h_job(void *u) {
    h_conn *c = u;
    h_worker *w = c->w;
    int ok = h_event(w, c);
    c->busy = 0;
    if (!ok) { h_close(w, c); return; }
    if (c->held) { c->held = 0; h_watch(w, c, 0); } // level-triggered: what came meanwhile is told again
}
static void h_run(h_worker *w, h_conn *c) {
    if (c->busy || c->later) { // busy: it is served when the handler is done
        if (!c->held) { c->held = 1; h_watch(w, c, 0); }
        return;
    }
    c->busy = 1;
    if (tn_loop_run(h_job, c) >= 0) return;
    c->busy = 0;
    c->later = c->held = 1;
    w->later++;
    h_watch(w, c, 0);
}
// those that found no coroutine, once some have ended
static void h_run_later(h_worker *w) {
    for (h_conn *c = w->conns, *n; c && w->later; c = n) {
        n = c->next; // h_run may close c, and no other one
        if (!c->later) continue;
        c->later = 0; w->later--;
        c->busy = 1;
        if (tn_loop_run(h_job, c) >= 0) continue;
        c->busy = 0; c->later = 1; w->later++;
        return;
    }
}
// What a coroutine waits for (tn_loop_begin). Its events carry its address with the lowest bit set.
#define H_CO(co) ((void *)((uintptr_t)(co) | 1))
#ifdef __APPLE__
static void h_tell(h_worker *w) {
    struct timespec none = { 0, 0 };
    struct kevent ev[32]; // errors come here
    int n = w->nchg ? kevent(w->q, w->chg, w->nchg, ev, 32, &none) : 0;
    w->nchg = 0;
    for (int i = 0; i < n; i++) {
        if (!((uintptr_t)ev[i].udata & 1)) continue; // comes again: the others are level-triggered
        int err = ev[i].flags & EV_ERROR ? (int)ev[i].data : 0;
        tn_loop_event((void *)((uintptr_t)ev[i].udata & ~(uintptr_t)1), (int64_t)ev[i].ident, err ? -1 : ev[i].filter == EVFILT_WRITE ? H_WRITE : H_READ, err);
    }
}
static int32_t h_co_watch(void *u, void *co, int64_t fd, int32_t want) {
    h_worker *w = u;
    if (w->nchg + 2 > 32) h_tell(w);
    if (want & H_READ) EV_SET(&w->chg[w->nchg++], fd, EVFILT_READ, EV_ADD | EV_ONESHOT, 0, 0, H_CO(co));
    if (want & H_WRITE) EV_SET(&w->chg[w->nchg++], fd, EVFILT_WRITE, EV_ADD | EV_ONESHOT, 0, 0, H_CO(co));
    return 1;
}
static void h_co_unwatch(void *u, void *co, int64_t fd, int32_t want) {
    (void)co;
    h_worker *w = u;
    for (int i = 0; i < w->nchg; i++) if (w->chg[i].ident == (uintptr_t)fd) { h_tell(w); break; } // told first, then taken back
    for (int bit = H_READ; bit <= H_WRITE; bit++) {
        struct kevent ev;
        if (!(want & bit)) continue;
        EV_SET(&ev, fd, bit == H_READ ? EVFILT_READ : EVFILT_WRITE, EV_DELETE, 0, 0, 0);
        kevent(w->q, &ev, 1, 0, 0, 0);
    }
}
static void h_nudge(void *u) {
    struct kevent ev;
    EV_SET(&ev, 0, EVFILT_USER, 0, NOTE_TRIGGER, 0, ((h_worker *)u)->srv);
    kevent(((h_worker *)u)->q, &ev, 1, 0, 0, 0);
}
#elif defined(_WIN32)
static int32_t h_co_watch(void *u, void *co, int64_t fd, int32_t want) { (void)u; (void)co; (void)fd; (void)want; return 1; } // h_wsapoll asks for all of them
static void h_co_unwatch(void *u, void *co, int64_t fd, int32_t want) { (void)u; (void)co; (void)fd; (void)want; }
static void h_nudge(void *u) { nc_wake(((h_worker *)u)->nudge); }
#else
// An fd stays in epoll after its event, turned off by EPOLLONESHOT, so that the next wait needs one call; closing it
// takes it out.
static int32_t h_co_watch(void *u, void *co, int64_t fd, int32_t want) {
    h_worker *w = u;
    struct epoll_event ev = { .events = EPOLLONESHOT | (want & H_READ ? EPOLLIN | EPOLLRDHUP : 0) | (want & H_WRITE ? EPOLLOUT : 0), .data.ptr = H_CO(co) };
    return epoll_ctl(w->q, EPOLL_CTL_MOD, (int)fd, &ev) == 0 || (errno == ENOENT && epoll_ctl(w->q, EPOLL_CTL_ADD, (int)fd, &ev) == 0);
}
static void h_co_unwatch(void *u, void *co, int64_t fd, int32_t want) {
    (void)co; (void)want;
    struct epoll_event ev = {0};
    epoll_ctl(((h_worker *)u)->q, EPOLL_CTL_DEL, (int)fd, &ev);
}
static void h_nudge(void *u) {
    uint64_t one = 1;
    if (write(((h_worker *)u)->nudge, &one, sizeof one) < 0) {}
}
#endif
// Takes one new connection: the listening socket stays ready while more wait, so the other threads take theirs,
// and connections spread over the threads.
static void h_accept(h_worker *w) {
    int fd = (int)accept(w->srv->fd, 0, 0);
    if (fd < 0) return; // EAGAIN: another thread took it, or there is none
    h_conn *c = calloc(1, sizeof *c);
    if (!c || !h_nonblock(fd)) { free(c); nc_close(fd); return; }
    h_conn_init(c);
    c->w = w;
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
#ifdef SO_NOSIGPIPE
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
    c->fd = fd;
    if (w->srv->tls && !(c->ssl = h_tls_new(w->srv->tls, fd, 0))) { free(c); nc_close(fd); return; }
    c->seen = c->since = w->now;
    c->phase = HC_HEAD; // the first request, and the TLS handshake, have the header timeout
    c->next = w->conns;
    if (w->conns) w->conns->prev = c;
    w->conns = c;
    h_watch(w, c, 1);
}
// Closes connections that wait too long: for the rest of a head (header timeout, from its first byte), for more of
// a body (body timeout, of silence), for the next request or for the client to read (idle timeout).
static void h_sweep(h_worker *w) {
    h_server *s = w->srv;
    for (h_conn *c = w->conns, *n; c; c = n) {
        n = c->next;
        if (c->busy || c->later) continue; // a handler has all the time it wants
        // a client that still sends, as an upload that got a 413, reads the answer only after that
        if (c->lingering) { if (w->now - c->seen > 2000 || w->now - c->since > 30000) { c->eof = 1; h_close(w, c); } continue; }
        int late = c->phase == HC_HEAD ? w->now - c->since > s->head_ms : c->phase == HC_BODY ? w->now - c->seen > s->body_ms : 0;
        if (late && c->in.n == 0 && c->phase == HC_HEAD) { c->eof = 1; h_close(w, c); continue; } // nothing came: no answer
        if (late && !c->closing && c->out.n == c->out_at) {
            h_simple(c, w, 408, "Request Timeout\n", 1);
            if (!h_flush(w, c)) h_close(w, c);
            else c->seen = w->now; // it gets the idle timeout to read the 408
        } else if (w->now - c->seen > s->idle_ms) h_close(w, c);
    }
}
#ifdef _WIN32
// One wait of WSAPoll (level-triggered, as the server only reads and writes until it would block). Puts the ones
// that are ready in w->who: w for the listening socket, the server for the wake-up, else a connection.
static int h_wsapoll(h_worker *w, int ms) {
    h_server *s = w->srv;
    size_t need = 3 + (size_t)tn_loop_asleep();
    for (h_conn *c = w->conns; c; c = c->next) need++;
    if (need > w->pf_cap) {
        size_t cap = need * 2;
        struct pollfd *pf = realloc(w->pf, cap * sizeof *pf);
        if (pf) w->pf = pf;
        void **who = realloc(w->who, cap * sizeof *who);
        if (who) w->who = who;
        if (!pf || !who) { Sleep(10); return 0; }
        w->pf_cap = cap;
    }
    size_t n = 0;
    w->pf[n] = (struct pollfd){ (SOCKET)(intptr_t)w->nudge[0], POLLRDNORM, 0 }; w->who[n++] = w->nudge;
    if (!w->stopping) {
        w->pf[n] = (struct pollfd){ (SOCKET)(intptr_t)s->fd, POLLRDNORM, 0 }; w->who[n++] = w;
        w->pf[n] = (struct pollfd){ (SOCKET)(intptr_t)s->wake[0], POLLRDNORM, 0 }; w->who[n++] = s;
    }
    void *co = 0;
    int64_t fd;
    int32_t want;
    size_t first = n;
    while (tn_loop_fds(&co, &fd, &want)) {
        w->pf[n] = (struct pollfd){ (SOCKET)fd, (short)((want & H_READ ? POLLRDNORM : 0) | (want & H_WRITE ? POLLWRNORM : 0)), 0 };
        w->who[n++] = co;
    }
    size_t cos = n;
    for (h_conn *c = w->conns; c; c = c->next) {
        short ev = (short)((c->watched_read ? POLLRDNORM : 0) | (c->watched_write ? POLLWRNORM : 0));
        if (!ev) continue; // nothing to wait for, as with a filter that kqueue has turned off
        w->pf[n] = (struct pollfd){ (SOCKET)(intptr_t)c->fd, ev, 0 };
        w->who[n++] = c;
    }
    int k = nc_poll(w->pf, n, ms);
    if (k < 0) { Sleep(10); return 0; }
    int m = 0;
    for (size_t i = 0; i < n && k > 0; i++) {
        int e = w->pf[i].revents;
        if (!e) continue;
        k--;
        if (i < first || i >= cos) { w->who[m++] = w->who[i]; continue; }
        int asked = (w->pf[i].events & POLLRDNORM ? H_READ : 0) | (w->pf[i].events & POLLWRNORM ? H_WRITE : 0);
        int got = e & (POLLERR | POLLHUP) ? asked : (e & POLLRDNORM ? H_READ : 0) | (e & POLLWRNORM ? H_WRITE : 0);
        tn_loop_event(w->who[i], (int64_t)w->pf[i].fd, e & POLLNVAL ? -1 : got, EBADF);
    }
    return m;
}
#endif
static void *h_work(void *u) {
    h_worker *w = u;
    h_server *s = w->srv;
    tn_thread_init();
    nc_block_signals();
    w->now = h_ms();
    int64_t swept = w->now, wait = H_SWEEP_MS;
    tn_loop_begin(w, h_co_watch, h_co_unwatch, h_nudge); // without memory for it, handlers run on this stack
    for (;;) {
        if (!w->stopping && __atomic_load_n(&s->stop, __ATOMIC_ACQUIRE)) { // requests that run finish first
            w->stopping = 1;
#ifdef __APPLE__
            struct kevent off[2];
            EV_SET(&off[0], s->fd, EVFILT_READ, EV_DELETE, 0, 0, 0);
            EV_SET(&off[1], s->wake[0], EVFILT_READ, EV_DELETE, 0, 0, 0);
            kevent(w->q, off, 2, 0, 0, 0);
#elif !defined(_WIN32)
            struct epoll_event off = {0};
            epoll_ctl(w->q, EPOLL_CTL_DEL, s->fd, &off);
            epoll_ctl(w->q, EPOLL_CTL_DEL, s->wake[0], &off);
#endif
            for (h_conn *c = w->conns, *n; c; c = n) { n = c->next; if (!c->busy) h_close(w, c); }
            h_bury(w);
        }
        if (w->stopping && !tn_loop_asleep()) break;
#ifdef _WIN32
        int n = h_wsapoll(w, (int)wait);
        void **got = w->who; // after h_wsapoll, which may move it
#else
        void *got[64];
        int n;
#endif
#ifdef __APPLE__
        struct kevent ev[64];
        struct timespec t = { wait / 1000, wait % 1000 * 1000000L };
        n = kevent(w->q, w->chg, w->nchg, ev, 64, &t);
        w->nchg = 0;
        for (int i = 0; i < n; i++) {
            got[i] = ev[i].udata;
            if (!((uintptr_t)got[i] & 1)) continue;
            int err = ev[i].flags & EV_ERROR ? (int)ev[i].data : 0;
            tn_loop_event((void *)((uintptr_t)got[i] & ~(uintptr_t)1), (int64_t)ev[i].ident, err ? -1 : ev[i].filter == EVFILT_WRITE ? H_WRITE : H_READ, err);
            got[i] = 0;
        }
#elif defined(_WIN32)
#else
        struct epoll_event ev[64];
        n = epoll_wait(w->q, ev, 64, (int)wait);
        for (int i = 0; i < n; i++) {
            got[i] = ev[i].data.ptr;
            if (!((uintptr_t)got[i] & 1)) continue;
            uint32_t e = ev[i].events;
            tn_loop_event((void *)((uintptr_t)got[i] & ~(uintptr_t)1), -1, e & (EPOLLERR | EPOLLHUP) ? H_READ | H_WRITE : (e & (EPOLLIN | EPOLLRDHUP) ? H_READ : 0) | (e & EPOLLOUT ? H_WRITE : 0), 0);
            got[i] = 0;
        }
#endif
        w->now = h_ms();
        for (int i = 0; i < n && (w->stopping || !__atomic_load_n(&s->stop, __ATOMIC_ACQUIRE)); i++) {
            void *u2 = got[i];
            if (u2 == (void *)w) { h_accept(w); continue; }
            if (u2 == (void *)s || !u2) continue; // woken
#ifdef _WIN32
            if (u2 == (void *)w->nudge) { char b[64]; if (nc_recv(w->nudge[0], b, sizeof b) < 0) {} continue; }
#elif !defined(__APPLE__)
            if (u2 == (void *)&w->nudge) { uint64_t k; if (read(w->nudge, &k, sizeof k) < 0) {} continue; }
#endif
            h_conn *c = u2;
            if (c->w) h_run(w, c); // else closed before in this turn; kqueue gives each filter apart
        }
        wait = tn_loop_turn(H_SWEEP_MS);
        if (w->later) { h_run_later(w); wait = tn_loop_turn(H_SWEEP_MS); }
        if (w->now - swept >= H_SWEEP_MS) { h_sweep(w); tn_loop_tidy(); swept = w->now; }
        // The sweep can send more 408s.
        while (w->late_n > H_LATE_MAX) { h_conn *c = w->late; c->eof = 1; h_close(w, c); }
        h_bury(w);
    }
    while (w->conns) h_close(w, w->conns);
    h_bury(w);
    for (int o = 0; o < 2; o++) while (w->nspare[o]) free(w->spare[o][--w->nspare[o]].p);
    tn_loop_end();
#ifdef _WIN32
    free(w->pf); free(w->who);
#endif
    tn_thread_end();
    return 0;
}
static int h_threads(void) {
    const char *e = getenv("FLEDGE_HTTP_THREADS");
    int n = e ? atoi(e) : 0;
    if (n < 1) {
#ifdef __APPLE__
        size_t sz = sizeof n;
        if (sysctlbyname("hw.perflevel0.logicalcpu", &n, &sz, 0, 0) != 0 || n < 1) n = nc_cpus();
#else
        n = nc_cpus();
#endif
    }
    return n < 1 ? 1 : n > 256 ? 256 : n;
}
static void h_free_server(h_server *s) {
    if (s->fd >= 0) nc_close(s->fd);
    nc_wake_close(s->wake);
#ifndef _WIN32
    for (int i = 0; s->w && i < s->threads; i++) if (s->w[i].q >= 0) close(s->w[i].q);
#endif
#ifdef _WIN32
    for (int i = 0; s->w && i < s->threads; i++) nc_wake_close(s->w[i].nudge);
#elif !defined(__APPLE__)
    for (int i = 0; s->w && i < s->threads; i++) if (s->w[i].nudge >= 0) close(s->w[i].nudge);
#endif
    h_tls_context_free(s->tls);
    free(s->w);
    free(s);
}
// why the last http.start of this thread failed
static __thread char h_start_err[400];
const char *fdg_http_start_error(void) { return h_start_err; }
// struct Options { header_timeout: f64, body_timeout: f64, idle_timeout: f64, cert: str, key: str, threads: int, max_body: int }
enum { OP_HEAD = 0, OP_BODY = 8, OP_IDLE = 16, OP_CERT = 24, OP_KEY = 32, OP_THREADS = 40, OP_MAX_BODY = 44 };
static int64_t h_opt_ms(void *o, int off, int64_t dflt) {
    double t;
    memcpy(&t, (char *)o + off, 8);
    return t > 0 ? (int64_t)(t * 1000 + 0.5) : dflt;
}
// Starts a server on port (0: a free one) with its threads. The server's number, or 0 and h_start_err.
static int64_t h_start(int32_t port, h_handler handler, void *o) {
    tn_cap_net("*", port, 1);
    snprintf(h_start_err, sizeof h_start_err, "cannot serve on port %d", port);
    if (port < 0 || port > 65535) return 0;
    h_server *s = calloc(1, sizeof *s);
    if (!s) return 0;
    s->fd = -1; s->wake[0] = s->wake[1] = -1;
    s->handler = handler;
    h_server_defaults(s);
    int32_t threads = 0, max_body = 0;
    if (o) {
        s->head_ms = h_opt_ms(o, OP_HEAD, s->head_ms);
        s->body_ms = h_opt_ms(o, OP_BODY, s->body_ms);
        s->idle_ms = h_opt_ms(o, OP_IDLE, s->idle_ms);
        memcpy(&threads, (char *)o + OP_THREADS, 4);
        memcpy(&max_body, (char *)o + OP_MAX_BODY, 4);
        if (max_body > 0) s->max_body = (size_t)max_body;
        void *cert = h_get(o, OP_CERT), *key = h_get(o, OP_KEY);
        if (h_len(cert) || h_len(key)) {
            char *cs = h_dup(cert), *ks = h_dup(h_len(key) ? key : cert), err[300];
            s->tls = cs && ks ? h_tls_context(1, cs, ks, err, sizeof err) : 0;
            if (!s->tls) snprintf(h_start_err, sizeof h_start_err, "cannot serve TLS on port %d: %s", port, cs && ks ? err : "out of memory");
            free(cs); free(ks);
            if (!s->tls) { free(s); return 0; }
        }
    }
    s->threads = threads > 0 ? (threads > 256 ? 256 : threads) : h_threads();
    nc_startup();
    s->fd = (int)socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons((uint16_t)port), .sin_addr.s_addr = htonl(INADDR_ANY) };
    socklen_t al = sizeof a;
    if (s->fd < 0 || setsockopt(s->fd, SOL_SOCKET, NC_REUSE, (const char *)&one, sizeof one) != 0 || bind(s->fd, (struct sockaddr *)&a, sizeof a) != 0 ||
        listen(s->fd, 4096) != 0 || !h_nonblock(s->fd) || getsockname(s->fd, (struct sockaddr *)&a, &al) != 0 || !nc_wake_open(s->wake)) {
        snprintf(h_start_err, sizeof h_start_err, "cannot serve on port %d: %s", port, nc_error());
        h_free_server(s);
        return 0;
    }
    s->port = ntohs(a.sin_port);
    s->w = calloc((size_t)s->threads, sizeof *s->w);
    if (!s->w) { h_free_server(s); return 0; }
    for (int i = 0; i < s->threads; i++) {
        s->w[i].q = -1;
#ifdef _WIN32
        s->w[i].nudge[0] = s->w[i].nudge[1] = -1;
#elif !defined(__APPLE__)
        s->w[i].nudge = -1;
#endif
    }
    int64_t id = 0;
    pthread_mutex_lock(&h_servers_lock);
    for (int64_t i = 1; i < H_SERVERS && !id; i++) if (!h_servers[i]) { h_servers[i] = s; id = i; }
    pthread_mutex_unlock(&h_servers_lock);
    if (!id) { snprintf(h_start_err, sizeof h_start_err, "cannot serve on port %d: %d servers run already", port, H_SERVERS - 1); h_free_server(s); return 0; }
    int started = 0;
    for (int i = 0; i < s->threads; i++) {
        h_worker *w = &s->w[i];
        w->srv = s;
#ifdef __APPLE__
        w->q = kqueue();
        struct kevent ev[3];
        EV_SET(&ev[0], s->fd, EVFILT_READ, EV_ADD, 0, 0, w);
        EV_SET(&ev[1], s->wake[0], EVFILT_READ, EV_ADD, 0, 0, s);
        EV_SET(&ev[2], 0, EVFILT_USER, EV_ADD | EV_CLEAR, 0, 0, s);
        if (w->q < 0 || kevent(w->q, ev, 3, 0, 0, 0) != 0) break;
#elif !defined(_WIN32)
        w->q = epoll_create1(0);
        struct epoll_event e1 = { .events = EPOLLIN | EPOLLEXCLUSIVE, .data.ptr = w }, e2 = { .events = EPOLLIN, .data.ptr = s };
        if (w->q < 0 || epoll_ctl(w->q, EPOLL_CTL_ADD, s->fd, &e1) != 0 || epoll_ctl(w->q, EPOLL_CTL_ADD, s->wake[0], &e2) != 0) break;
        struct epoll_event e3 = { .events = EPOLLIN, .data.ptr = &w->nudge };
        if ((w->nudge = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC)) < 0 || epoll_ctl(w->q, EPOLL_CTL_ADD, w->nudge, &e3) != 0) break;
#else
        if (!nc_wake_open(w->nudge)) break;
#endif
        tn_thread_new();
        if (!nc_spawn(&w->t, h_work, w)) { tn_thread_lost(); break; }
        started++;
    }
    if (started < s->threads) {
        snprintf(h_start_err, sizeof h_start_err, "cannot serve on port %d: no threads", port);
        __atomic_store_n(&s->stop, 1, __ATOMIC_RELEASE);
        nc_wake(s->wake);
        for (int i = 0; i < started; i++) nc_join(s->w[i].t);
        pthread_mutex_lock(&h_servers_lock);
        h_servers[id] = 0;
        pthread_mutex_unlock(&h_servers_lock);
        h_free_server(s);
        return 0;
    }
    h_start_err[0] = 0;
    return id;
}
// A function value that crosses to the threads here is a copy in memory of its own (src/conc.rs), freed by its
// last user.
void tn_fn_drop(void *f);
int64_t fdg_http_start(int32_t port, h_handler handler, void *o) {
    int64_t id = h_start(port, handler, o);
    if (!id) tn_fn_drop(handler);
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
    __atomic_store_n(&s->stop, 1, __ATOMIC_RELEASE);
    nc_wake(s->wake);
    for (int i = 0; i < s->threads; i++) nc_join(s->w[i].t);
    tn_fn_drop(s->handler);
    h_free_server(s);
}
// http.serve: runs until the program ends. Gives why it could not start.
const char *fdg_http_serve(int32_t port, h_handler handler, void *o) {
    static char err[400];
    int64_t id = fdg_http_start(port, handler, o);
    if (!id) {
        snprintf(err, sizeof err, "%s", h_start_err);
        return err;
    }
    h_server *s = h_find(id);
    fflush(stdout);
    for (int i = 0; i < s->threads; i++) nc_join(s->w[i].t);
    return "";
}
