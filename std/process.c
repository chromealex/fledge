// C side of the standard module `process` (std/process.fdg): running programs, environment, current folder.
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

typedef struct { char *d; size_t len, cap; } pbuf;
static _Thread_local pbuf p_out, p_err;
static _Thread_local char p_why[256];

static void p_add(pbuf *b, const char *s, size_t n) {
    if (b->len + n + 1 > b->cap) {
        size_t cap = b->cap ? b->cap : 4096;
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

const char *fdg_process_out(void) { return p_out.d ? p_out.d : ""; }
const char *fdg_process_err(void) { return p_err.d ? p_err.d : ""; }
int64_t fdg_process_out_len(void) { return (int64_t)p_out.len; }
const char *fdg_process_why(void) { return p_why; }

// Runs cmd with the arguments in args (n of them, each ended by a zero byte), feeding it input, and keeps what it
// writes to stdout and stderr. The exit code, 128 + the signal that ended it, or -1 if it could not start.
int32_t fdg_process_run(const char *cmd, const char *args, int32_t n, const char *input, int64_t in_len) {
    p_out.len = p_err.len = 0;
    p_add(&p_out, "", 0);
    p_add(&p_err, "", 0);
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
    if (pipe(in) || pipe(out) || pipe(err)) {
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
    pid_t pid;
    int r = posix_spawnp(&pid, cmd, &fa, 0, argv, environ);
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
    void (*old)(int) = signal(SIGPIPE, SIG_IGN);
    int64_t sent = 0;
    if (in_len == 0) {
        close(in[1]);
        in[1] = -1;
    } else {
        fcntl(in[1], F_SETFL, O_NONBLOCK);
    }
    char buf[65536];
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
            ssize_t m = read(out[0], buf, sizeof buf);
            if (m > 0) p_add(&p_out, buf, (size_t)m);
            else if (m == 0 || errno != EINTR) open_out = 0;
        }
        if (ie >= 0 && p[ie].revents) {
            ssize_t m = read(err[0], buf, sizeof buf);
            if (m > 0) p_add(&p_err, buf, (size_t)m);
            else if (m == 0 || errno != EINTR) open_err = 0;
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
    signal(SIGPIPE, old);
    if (in[1] >= 0) close(in[1]);
    close(out[0]);
    close(err[0]);
    int st = 0;
    while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {}
    if (WIFSIGNALED(st)) return 128 + WTERMSIG(st);
    return WEXITSTATUS(st);
}

int32_t fdg_process_has_env(const char *name) { return getenv(name) != 0; }
const char *fdg_process_env(const char *name) {
    const char *v = getenv(name);
    return v ? v : "";
}
int32_t fdg_process_set_env(const char *name, const char *value) { return setenv(name, value, 1) ? -1 : 0; }
int32_t fdg_process_unset_env(const char *name) { return unsetenv(name) ? -1 : 0; }
int32_t fdg_process_pid(void) { return (int32_t)getpid(); }

static _Thread_local char p_cwd[4096];
const char *fdg_process_cwd(void) { return getcwd(p_cwd, sizeof p_cwd) ? p_cwd : ""; }
int32_t fdg_process_cd(const char *dir) {
    if (chdir(dir)) {
        snprintf(p_why, sizeof p_why, "%s", strerror(errno));
        return -1;
    }
    return 0;
}
