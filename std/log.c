// C side of the standard module `log` (std/log.fdg): where messages go, the lowest level, the time.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#ifndef pthread_mutex_lock // as in src/runtime.c, which defines them when it comes before
#define pthread_mutex_t SRWLOCK
#define PTHREAD_MUTEX_INITIALIZER SRWLOCK_INIT
#define pthread_mutex_lock AcquireSRWLockExclusive
#define pthread_mutex_unlock ReleaseSRWLockExclusive
#endif
#else
#include <pthread.h>
#endif

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);
#ifdef _WIN32
wchar_t *tn_wide(const char *path); // the runtime's: as UTF-16, 0 with errno if it is no UTF-8
#endif

// any thread may log or change these: log_fd under the lock, the others with atomics
static int log_fd = 2, log_min = 1, log_json = 0;
static pthread_mutex_t log_lock = PTHREAD_MUTEX_INITIALIZER;
static _Thread_local char log_why[256];

int32_t fdg_log_enabled(int32_t level) { return level >= __atomic_load_n(&log_min, __ATOMIC_RELAXED); }
void fdg_log_set_level(int32_t level) { __atomic_store_n(&log_min, level, __ATOMIC_RELAXED); }
void fdg_log_set_json(int32_t on) { __atomic_store_n(&log_json, on, __ATOMIC_RELAXED); }
int32_t fdg_log_is_json(void) { return __atomic_load_n(&log_json, __ATOMIC_RELAXED); }
const char *fdg_log_why(void) { return log_why; }

// Messages go to this file from now on, added at its end; "" means stderr again.
int32_t fdg_log_to(const char *path) {
    int fd = 2;
    if (*path) {
        tn_cap_path(path, 1);
#ifdef _WIN32
        wchar_t *w = tn_wide(path);
        fd = w ? _wopen(w, O_WRONLY | O_CREAT | O_APPEND | O_BINARY, 0644) : -1; // no \r before \n
        free(w);
#else
        fd = open(path, O_WRONLY | O_CREAT | O_APPEND, 0644);
#endif
        if (fd < 0) {
            snprintf(log_why, sizeof log_why, "%s", strerror(errno));
            return -1;
        }
    }
    pthread_mutex_lock(&log_lock);
    if (log_fd != 2) close(log_fd);
    log_fd = fd;
    pthread_mutex_unlock(&log_lock);
    return 0;
}

// The time now in UTC, as 2026-12-18T09:30:00.123Z.
static _Thread_local char log_now[32];
const char *fdg_log_time(void) {
    struct timeval tv;
    gettimeofday(&tv, 0);
    time_t s = tv.tv_sec;
    struct tm t;
#ifdef _WIN32
    gmtime_s(&t, &s);
#else
    gmtime_r(&s, &t);
#endif
    snprintf(log_now, sizeof log_now, "%04d-%02d-%02dT%02d:%02d:%02d.%03dZ", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday,
             t.tm_hour, t.tm_min, t.tm_sec, (int)(tv.tv_usec / 1000));
    return log_now;
}

// One whole line in one write, so that lines of several processes do not mix.
void fdg_log_line(const char *s, int64_t n) {
    pthread_mutex_lock(&log_lock);
    while (n > 0) {
        ssize_t k = write(log_fd, s, (size_t)n);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) break;
        s += k;
        n -= k;
    }
    pthread_mutex_unlock(&log_lock);
}
