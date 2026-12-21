// C side of the standard module `process` (std/process.fdg): running programs, environment, current folder.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;
#endif

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_need(int32_t kind, const char *what);
void tn_cap_env(const char *name);
void tn_cap_path(const char *path, int32_t how);

// What a program writes, kept in chunks of 1 MB: no copy of all of it whenever it doubles. The chunks of the last
// program are kept for the next one (p_spare): the system's malloc keeps freed memory in the process anyway, but would
// touch new pages for the next one.
typedef struct p_chunk { struct p_chunk *next; size_t len; char d[1 << 20]; } p_chunk;
typedef struct { p_chunk *first, *last; size_t len; } pbuf;
static _Thread_local pbuf p_out, p_err;
static _Thread_local p_chunk *p_spare;
static _Thread_local char p_why[256];

static void p_clear(pbuf *b) {
    for (p_chunk *c = b->first, *next; c; c = next) {
        next = c->next;
        c->next = p_spare;
        p_spare = c;
    }
    b->first = b->last = 0;
    b->len = 0;
}
// Room at the end of b, *n bytes of it; 0 if memory ran out.
static char *p_space(pbuf *b, size_t *n) {
    p_chunk *c = b->last;
    if (!c || c->len == sizeof c->d) {
        p_chunk *x = p_spare;
        if (x) p_spare = x->next;
        else if (!(x = malloc(sizeof *x))) return 0;
        x->next = 0;
        x->len = 0;
        if (c) c->next = x;
        else b->first = x;
        b->last = c = x;
    }
    *n = sizeof c->d - c->len;
    return c->d + c->len;
}
static void p_wrote(pbuf *b, size_t n) {
    b->last->len += n;
    b->len += n;
}
static void p_add(pbuf *b, const char *s, size_t n) {
    while (n) {
        size_t k;
        char *to = p_space(b, &k);
        if (!to) return;
        if (k > n) k = n;
        memcpy(to, s, k);
        p_wrote(b, k);
        s += k;
        n -= k;
    }
}
#ifndef _WIN32
// Reads from fd straight to the end of b.
static ssize_t p_read(pbuf *b, int fd) {
    size_t n;
    char *to = p_space(b, &n);
    if (!to) {
        errno = ENOMEM;
        return -1;
    }
    ssize_t m = read(fd, to, n);
    if (m > 0) p_wrote(b, (size_t)m);
    return m;
}
#endif

// What the program wrote, as a text that Fledge takes as it is (tn_module_room), zero bytes too.
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
static const char *p_text(pbuf *b) {
    char *t = tn_module_room((int64_t)b->len), *to = t;
    for (p_chunk *c = b->first; c; c = c->next) {
        memcpy(to, c->d, c->len);
        to += c->len;
    }
    tn_module_room_end(t, (int64_t)b->len);
    p_clear(b);
    return t;
}
const char *fdg_process_out(void) { return p_text(&p_out); }
const char *fdg_process_err(void) { return p_text(&p_err); }
int64_t fdg_process_out_len(void) { return (int64_t)p_out.len; }
const char *fdg_process_why(void) { return p_why; }

#ifdef _WIN32
// Windows: CreateProcessW with a command line quoted as CommandLineToArgvW reads it; one thread writes the input
// and one reads stderr while this one reads stdout. Text in and out is UTF-8.
static wchar_t *p_wide(const char *s) {
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, 0, 0);
    wchar_t *w = malloc((size_t)(n > 0 ? n : 1) * sizeof *w);
    if (w && MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n) <= 0) w[0] = 0;
    return w;
}
static char *p_utf8(const wchar_t *w, char *to, int cap) {
    if (WideCharToMultiByte(CP_UTF8, 0, w, -1, to, cap, 0, 0) <= 0) to[0] = 0;
    return to;
}
static void p_win_why(void) {
    DWORD e = GetLastError();
    if (e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND) snprintf(p_why, sizeof p_why, "%s", strerror(ENOENT));
    else if (!FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS, 0, e, 0, p_why, sizeof p_why, 0))
        snprintf(p_why, sizeof p_why, "Windows error %lu", (unsigned long)e);
    size_t n = strlen(p_why);
    while (n && (p_why[n - 1] == '\n' || p_why[n - 1] == '\r' || p_why[n - 1] == '.')) p_why[--n] = 0;
}
// the command line, one piece after another
typedef struct { char *d; size_t len, cap; } p_line;
static void p_line_add(p_line *b, const char *s, size_t n) {
    if (b->len + n + 1 > b->cap) {
        size_t cap = b->cap ? b->cap : 256;
        while (cap < b->len + n + 1) cap *= 2;
        char *d = realloc(b->d, cap);
        if (!d) return;
        b->d = d;
        b->cap = cap;
    }
    memcpy(b->d + b->len, s, n);
    b->len += n;
    b->d[b->len] = 0;
}
#define p_add p_line_add
// one argument, quoted when it needs it (the rules of CommandLineToArgvW)
static void p_quote(p_line *b, const char *a) {
    if (*a && !strpbrk(a, " \t\n\v\"")) { p_add(b, a, strlen(a)); return; }
    p_add(b, "\"", 1);
    for (const char *c = a;; c++) {
        size_t bs = 0;
        while (*c == '\\') { c++; bs++; }
        if (!*c) { for (size_t i = 0; i < bs * 2; i++) p_add(b, "\\", 1); break; }
        if (*c == '"') { for (size_t i = 0; i < bs * 2 + 1; i++) p_add(b, "\\", 1); }
        else for (size_t i = 0; i < bs; i++) p_add(b, "\\", 1);
        p_add(b, c, 1);
    }
    p_add(b, "\"", 1);
}
#undef p_add
typedef struct { HANDLE h; pbuf *to; const char *from; int64_t n; } p_pipe;
static DWORD WINAPI p_reader(void *u) {
    p_pipe *p = u;
    char buf[65536];
    DWORD k;
    while (ReadFile(p->h, buf, sizeof buf, &k, 0) && k) p_add(p->to, buf, k);
    return 0;
}
static DWORD WINAPI p_writer(void *u) {
    p_pipe *p = u;
    DWORD k;
    for (int64_t at = 0; at < p->n; at += k) {
        DWORD want = p->n - at > (1 << 20) ? (1 << 20) : (DWORD)(p->n - at);
        if (!WriteFile(p->h, p->from + at, want, &k, 0) || !k) break;
    }
    CloseHandle(p->h);
    return 0;
}
int32_t fdg_process_run(const char *cmd, const char *args, int32_t n, const char *input, int64_t in_len) {
    tn_cap_need('p', "run a program");
    p_clear(&p_out);
    p_clear(&p_err);
    p_why[0] = 0;
    p_line line = {0};
    p_quote(&line, cmd);
    const char *a = args;
    for (int32_t i = 0; i < n; i++) {
        p_line_add(&line, " ", 1);
        p_quote(&line, a);
        a += strlen(a) + 1;
    }
    wchar_t *wl = p_wide(line.d ? line.d : "");
    free(line.d);
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    HANDLE in_r, in_w, out_r, out_w, err_r, err_w;
    if (!wl || !CreatePipe(&in_r, &in_w, &sa, 0) || !CreatePipe(&out_r, &out_w, &sa, 0) || !CreatePipe(&err_r, &err_w, &sa, 0)) {
        p_win_why();
        free(wl);
        return -1;
    }
    SetHandleInformation(in_w, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(out_r, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(err_r, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOW si = { .cb = sizeof si, .dwFlags = STARTF_USESTDHANDLES, .hStdInput = in_r, .hStdOutput = out_w, .hStdError = err_w };
    PROCESS_INFORMATION pi;
    BOOL ok = CreateProcessW(0, wl, 0, 0, TRUE, CREATE_UNICODE_ENVIRONMENT, 0, 0, &si, &pi);
    if (!ok) p_win_why();
    free(wl);
    CloseHandle(in_r); CloseHandle(out_w); CloseHandle(err_w);
    if (!ok) { CloseHandle(in_w); CloseHandle(out_r); CloseHandle(err_r); return -1; }
    CloseHandle(pi.hThread);
    p_pipe pw = { in_w, 0, input, in_len }, pe = { err_r, &p_err, 0, 0 }, po = { out_r, &p_out, 0, 0 };
    HANDLE tw = CreateThread(0, 0, p_writer, &pw, 0, 0), te = CreateThread(0, 0, p_reader, &pe, 0, 0);
    if (!tw) CloseHandle(in_w);
    if (!te) p_reader(&pe); // no thread: read stderr first (may block a chatty child; rare)
    p_reader(&po);
    if (te) { WaitForSingleObject(te, INFINITE); CloseHandle(te); }
    if (tw) { WaitForSingleObject(tw, INFINITE); CloseHandle(tw); }
    CloseHandle(out_r); CloseHandle(err_r);
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    return (int32_t)code;
}

static _Thread_local char *p_env;
int32_t fdg_process_has_env(const char *name) {
    tn_cap_env(name);
    wchar_t *w = p_wide(name);
    DWORD n = w ? GetEnvironmentVariableW(w, 0, 0) : 0;
    int has = n > 0 || (w && GetLastError() != ERROR_ENVVAR_NOT_FOUND);
    free(w);
    return has;
}
const char *fdg_process_env(const char *name) {
    tn_cap_env(name);
    wchar_t *w = p_wide(name);
    DWORD n = w ? GetEnvironmentVariableW(w, 0, 0) : 0;
    wchar_t *v = n ? malloc(n * sizeof *v) : 0;
    free(p_env);
    p_env = 0;
    if (v && GetEnvironmentVariableW(w, v, n) < n) {
        int k = WideCharToMultiByte(CP_UTF8, 0, v, -1, 0, 0, 0, 0);
        if (k > 0 && (p_env = malloc((size_t)k))) p_utf8(v, p_env, k);
    }
    free(v);
    free(w);
    return p_env ? p_env : "";
}
// SetEnvironmentVariableW for children, _wputenv_s for getenv in this process
int32_t fdg_process_set_env(const char *name, const char *value) {
    tn_cap_env(name);
    wchar_t *n = p_wide(name), *v = p_wide(value);
    int ok = n && v && *n && !wcschr(n, L'=') && SetEnvironmentVariableW(n, v);
    if (ok) _wputenv_s(n, v); // an empty value takes it out of getenv's copy, but GetEnvironmentVariableW has it
    free(n); free(v);
    if (!ok) { errno = EINVAL; snprintf(p_why, sizeof p_why, "%s", strerror(errno)); }
    return ok ? 0 : -1;
}
int32_t fdg_process_unset_env(const char *name) {
    tn_cap_env(name);
    wchar_t *n = p_wide(name);
    int ok = n && *n && !wcschr(n, L'=');
    if (ok) { SetEnvironmentVariableW(n, 0); _wputenv_s(n, L""); }
    free(n);
    return ok ? 0 : -1;
}
int32_t fdg_process_pid(void) { return (int32_t)GetCurrentProcessId(); }

static _Thread_local char p_cwd[MAX_PATH * 4 * 3];
const char *fdg_process_cwd(void) {
    wchar_t w[MAX_PATH * 4];
    DWORD n = GetCurrentDirectoryW(MAX_PATH * 4, w);
    if (!n || n >= MAX_PATH * 4) return "";
    for (wchar_t *c = w; *c; c++) if (*c == L'\\') *c = L'/';
    return p_utf8(w, p_cwd, sizeof p_cwd);
}
int32_t fdg_process_cd(const char *dir) {
    tn_cap_path(dir, 0);
    wchar_t *w = p_wide(dir);
    int ok = w && SetCurrentDirectoryW(w);
    if (!ok) p_win_why();
    free(w);
    return ok ? 0 : -1;
}
#else
// A channel for stdout or stderr of the program, [0] to read: on macOS a pair of sockets with buffers of 1 MB, which
// takes the output of a program more than twice as fast as a pipe and its 64 KB (libuv, and so Node and Bun, do the
// same); else a pipe.
static int p_channel(int fd[2]) {
#ifdef __APPLE__
    if (!socketpair(AF_UNIX, SOCK_STREAM, 0, fd)) {
        int size = 1 << 20;
        setsockopt(fd[0], SOL_SOCKET, SO_RCVBUF, &size, sizeof size);
        setsockopt(fd[1], SOL_SOCKET, SO_SNDBUF, &size, sizeof size);
        return 0;
    }
#endif
    return pipe(fd);
}

// Runs cmd with the arguments in args (n of them, each ended by a zero byte), feeding it input, and keeps what it
// writes to stdout and stderr. The exit code, 128 + the signal that ended it, or -1 if it could not start.
int32_t fdg_process_run(const char *cmd, const char *args, int32_t n, const char *input, int64_t in_len) {
    tn_cap_need('p', "run a program");
    p_clear(&p_out);
    p_clear(&p_err);
    p_why[0] = 0;
    char **argv = calloc((size_t)n + 2, sizeof *argv);
    if (!argv) return -1;
    argv[0] = (char *)cmd;
    const char *a = args;
    for (int32_t i = 0; i < n; i++) {
        argv[i + 1] = (char *)a;
        a += strlen(a) + 1;
    }
    int in[2], out[2], err[2];
    if (pipe(in) || p_channel(out) || p_channel(err)) {
        snprintf(p_why, sizeof p_why, "%s", strerror(errno));
        free(argv);
        return -1;
    }
    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_adddup2(&fa, in[0], 0);
    posix_spawn_file_actions_adddup2(&fa, out[1], 1);
    posix_spawn_file_actions_adddup2(&fa, err[1], 2);
    int fds[6] = {in[0], in[1], out[0], out[1], err[0], err[1]};
    for (int i = 0; i < 6; i++) posix_spawn_file_actions_addclose(&fa, fds[i]);
    // the signals of a program that a shell starts: this thread may block them (those of servers do), or the program
    // may be one that ignores SIGPIPE
    posix_spawnattr_t at;
    sigset_t none, dfl;
    sigemptyset(&none);
    sigemptyset(&dfl); sigaddset(&dfl, SIGPIPE);
    posix_spawnattr_init(&at);
    posix_spawnattr_setsigmask(&at, &none);
    posix_spawnattr_setsigdefault(&at, &dfl);
    posix_spawnattr_setflags(&at, POSIX_SPAWN_SETSIGMASK | POSIX_SPAWN_SETSIGDEF);
    pid_t pid;
    int r = posix_spawnp(&pid, cmd, &fa, &at, argv, environ);
    posix_spawnattr_destroy(&at);
    posix_spawn_file_actions_destroy(&fa);
    free(argv);
    close(in[0]);
    close(out[1]);
    close(err[1]);
    if (r) {
        snprintf(p_why, sizeof p_why, "%s", strerror(r));
        close(in[1]);
        close(out[0]);
        close(err[0]);
        return -1;
    }
    // A program that ends before it has read its input must not end this one. Only this pipe or thread is concerned:
    // other threads may run programs at the same time.
#ifdef F_SETNOSIGPIPE
    fcntl(in[1], F_SETNOSIGPIPE, 1);
#else
    sigset_t was;
    int quiet = pthread_sigmask(SIG_BLOCK, &dfl, &was) == 0 && !sigismember(&was, SIGPIPE);
#endif
    int64_t sent = 0;
    if (in_len == 0) {
        close(in[1]);
        in[1] = -1;
    } else {
        fcntl(in[1], F_SETFL, O_NONBLOCK);
    }
    int open_out = 1, open_err = 1;
    while (open_out || open_err || in[1] >= 0) {
        struct pollfd p[3];
        int k = 0, io = -1, ie = -1, ii = -1;
        if (open_out) { io = k; p[k].fd = out[0]; p[k++].events = POLLIN; }
        if (open_err) { ie = k; p[k].fd = err[0]; p[k++].events = POLLIN; }
        if (in[1] >= 0) { ii = k; p[k].fd = in[1]; p[k++].events = POLLOUT; }
        if (poll(p, (nfds_t)k, -1) < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (io >= 0 && p[io].revents) {
            ssize_t m = p_read(&p_out, out[0]);
            if (m <= 0 && (m == 0 || errno != EINTR)) open_out = 0;
        }
        if (ie >= 0 && p[ie].revents) {
            ssize_t m = p_read(&p_err, err[0]);
            if (m <= 0 && (m == 0 || errno != EINTR)) open_err = 0;
        }
        if (ii >= 0 && p[ii].revents) {
            ssize_t m = write(in[1], input + sent, (size_t)(in_len - sent));
            if (m > 0) sent += m;
            if (sent >= in_len || (m < 0 && errno != EAGAIN && errno != EINTR)) {
                close(in[1]);
                in[1] = -1;
            }
        }
    }
#ifndef F_SETNOSIGPIPE
    if (quiet) {
        struct timespec now = { 0, 0 };
        while (sigtimedwait(&dfl, 0, &now) < 0 && errno == EINTR) {}
        pthread_sigmask(SIG_SETMASK, &was, 0);
    }
#endif
    if (in[1] >= 0) close(in[1]);
    close(out[0]);
    close(err[0]);
    int st = 0;
    while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {}
    if (WIFSIGNALED(st)) return 128 + WTERMSIG(st);
    return WEXITSTATUS(st);
}

int32_t fdg_process_has_env(const char *name) { tn_cap_env(name); return getenv(name) != 0; }
const char *fdg_process_env(const char *name) {
    tn_cap_env(name);
    const char *v = getenv(name);
    return v ? v : "";
}
int32_t fdg_process_set_env(const char *name, const char *value) { tn_cap_env(name); return setenv(name, value, 1) ? -1 : 0; }
int32_t fdg_process_unset_env(const char *name) { tn_cap_env(name); return unsetenv(name) ? -1 : 0; }
int32_t fdg_process_pid(void) { return (int32_t)getpid(); }

static _Thread_local char p_cwd[4096];
const char *fdg_process_cwd(void) { return getcwd(p_cwd, sizeof p_cwd) ? p_cwd : ""; }
int32_t fdg_process_cd(const char *dir) {
    tn_cap_path(dir, 0);
    if (chdir(dir)) {
        snprintf(p_why, sizeof p_why, "%s", strerror(errno));
        return -1;
    }
    return 0;
}
#endif // _WIN32
